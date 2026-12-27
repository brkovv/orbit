//! Запуск игры без выхода на рабочий стол: Orbit остаётся на экране и ждёт окно игры,
//! а окна Steam и других лаунчеров показывает поверх себя.
use crate::{catalog::Entry, pad, steam, system::{self, Win}};
use std::time::{Duration, Instant};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::GetForegroundWindow};

#[derive(PartialEq, Debug)]
pub enum Step {
    Wait,
    /// Окно готово, Orbit можно убрать из-под него
    Done(isize),
    Fail(&'static str),
}
pub struct Start {
    pub id: String,
    pub game: bool,
    pub app: u32,
    /// Открыта страница настроек или установка: экрана запуска нет
    pub quiet: bool,
    at: Instant,
    check: Instant,
    known: Vec<isize>,
    raised: Vec<isize>,
    /// Окно и с какого времени оно подходит
    ready: Option<(isize, Instant)>,
    /// Когда появилось первое окно самой игры
    first: Option<Instant>,
    ran: bool,
    gone: Option<Instant>,
}
/// Окна, которые бывают нужны до игры
fn launcher(path: &str) -> bool {
    let exe = path.rsplit('\\').next().unwrap_or_default();
    let list = [
        "steam.exe", "steamwebhelper.exe", "epicgameslauncher.exe", "epicwebhelper.exe", "eadesktop.exe", "ealauncher.exe", "origin.exe", "upc.exe", "ubisoftconnect.exe",
        "uplaywebcore.exe", "battle.net.exe", "galaxyclient.exe", "socialclubhelper.exe", "xboxpcapp.exe", "playgtav.exe", "bethesda.net_launcher.exe", "2klauncher.exe",
    ];
    list.contains(&exe) || exe.contains("launcher") || exe.contains("setup") || exe.contains("redist") || exe.contains("crashhandler")
}
impl Start {
    pub fn new(id: &str, game: bool, app: u32, quiet: bool) -> Self {
        let now = Instant::now();
        let known = system::wins(&[]).into_iter().map(|w| w.h).collect();
        Self { id: id.into(), game, app, quiet, at: now, check: now, known, raised: vec![], ready: None, first: None, ran: false, gone: None }
    }
    /// Вызывается каждый кадр, сами окна проверяются пять раз в секунду
    pub fn step(&mut self, orbit: HWND, lib: &[Entry]) -> Step {
        if self.check.elapsed().as_millis() < 200 {
            return Step::Wait;
        }
        self.check = Instant::now();
        let front = unsafe { GetForegroundWindow() }.0 as isize;
        let run = self.app > 0 && steam::running() == self.app;
        self.decide(system::wins(lib), front, orbit.0 as isize, lib, run, Instant::now(), |h| unsafe { pad::home(HWND(h as _)) })
    }
    /// Надпись под названием
    pub fn word(&self) -> &'static str {
        match (self.app > 0, self.ran || self.first.is_some(), self.at.elapsed().as_secs()) {
            (_, _, 45..) => "Запуск идёт дольше обычного…",
            (_, true, _) => "Загружаем…",
            (true, _, 3..) => "Ждём Steam…",
            _ => "Запускаем…",
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn decide(&mut self, wins: Vec<Win>, front: isize, orbit: isize, lib: &[Entry], run: bool, now: Instant, mut raise: impl FnMut(isize)) -> Step {
        let age = now - self.at;
        let id = self.id.clone();
        let mine = |w: &Win| w.entry.is_some_and(|i| lib[i].id == id);
        if self.quiet {
            // ждём, пока впереди окажется открытое окно
            if front != orbit && wins.iter().any(|w| w.h == front) {
                return self.hold(front, now, 400);
            }
            self.lift(&wins, front, orbit, lib, now, &mut raise);
            return if age > Duration::from_secs(20) { Step::Fail("") } else { Step::Wait };
        }
        if wins.iter().any(mine) {
            self.first.get_or_insert(now);
        }
        let late = self.first.is_some_and(|t| now - t > Duration::from_secs(30));
        let good = |w: &&Win| {
            if w.small {
                return false;
            }
            if mine(w) {
                // маленькое окно в папке игры — чаще всего её собственный лаунчер
                return !self.game || w.share >= 0.45 && !launcher(&w.path) || late;
            }
            let fresh = !self.known.contains(&w.h) && w.h == front;
            fresh && (!self.game && age > Duration::from_secs(1) || w.share >= 0.95 && !launcher(&w.path))
        };
        let best = wins.iter().filter(good).max_by(|a, b| (mine(a), a.share).partial_cmp(&(mine(b), b.share)).unwrap()).map(|w| w.h);
        if let Some(h) = best {
            return self.hold(h, now, 600);
        }
        self.ready = None;
        // программа уже была открыта и просто вышла вперёд
        if !self.game && front != orbit && wins.iter().any(|w| w.h == front) && age > Duration::from_secs(3) {
            return Step::Done(front);
        }
        self.lift(&wins, front, orbit, lib, now, &mut raise);
        if run {
            self.ran = true;
            self.gone = None
        } else if self.ran && !wins.iter().any(mine) && now - *self.gone.get_or_insert(now) > Duration::from_secs(5) {
            return Step::Fail("Игра закрылась, не успев открыться");
        }
        // пока впереди окно лаунчера, время не ограничено: там может идти обновление
        if age > Duration::from_secs(120) && front == orbit && !run {
            return Step::Fail("Окно так и не появилось. Попробуйте ещё раз");
        }
        Step::Wait
    }
    fn hold(&mut self, h: isize, now: Instant, ms: u64) -> Step {
        if self.ready.is_none_or(|r| r.0 != h) {
            self.ready = Some((h, now))
        }
        if now - self.ready.unwrap().1 >= Duration::from_millis(ms) { Step::Done(h) } else { Step::Wait }
    }
    /// Окно лаунчера, оставшееся под Orbit, один раз поднимаем наверх
    fn lift(&mut self, wins: &[Win], front: isize, orbit: isize, lib: &[Entry], now: Instant, raise: &mut impl FnMut(isize)) {
        if front != orbit || now - self.at < Duration::from_millis(600) {
            return;
        }
        let w = wins.iter().find(|w| {
            let own = w.entry.is_some_and(|i| lib[i].id == self.id);
            !w.small && !self.known.contains(&w.h) && !self.raised.contains(&w.h) && (own || launcher(&w.path))
        });
        if let Some(w) = w {
            self.raised.push(w.h);
            raise(w.h)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    const ORBIT: isize = 1;
    fn win(h: isize, path: &str, entry: Option<usize>, share: f32) -> Win {
        Win { h, path: path.into(), entry, share, small: false }
    }
    fn start(game: bool, app: u32) -> Start {
        let at = Instant::now();
        Start { id: "g".into(), game, app, quiet: false, at, check: at, known: vec![7], raised: vec![], ready: None, first: None, ran: false, gone: None }
    }
    #[test]
    fn a_game_starts_through_its_launchers() {
        let lib = [Entry { id: "g".into(), game: true, ..Default::default() }];
        let mut s = start(true, 5);
        let t = s.at;
        let at = |ms| t + Duration::from_millis(ms);
        let mut up = vec![];
        let chat = win(7, r"c:\chat.exe", None, 0.3);
        // окно Steam появилось под Orbit: поднимаем один раз, старые и чужие окна не трогаем
        for ms in [100, 800, 1000, 1200] {
            let w = vec![chat.clone(), win(8, r"d:\steam\steamwebhelper.exe", None, 0.1), win(9, r"c:\other.exe", None, 0.2)];
            assert_eq!(s.decide(w, ORBIT, ORBIT, &lib, false, at(ms), |h| up.push(h)), Step::Wait);
        }
        assert_eq!(up, [8]);
        // собственный лаунчер игры — ещё не игра
        let own = win(10, r"d:\g\launcher.exe", Some(0), 0.3);
        assert_eq!(s.decide(vec![own.clone()], 10, ORBIT, &lib, true, at(5000), |_| ()), Step::Wait);
        assert_eq!(s.decide(vec![own.clone()], 10, ORBIT, &lib, true, at(9000), |_| ()), Step::Wait);
        // большое окно должно продержаться, а не мелькнуть
        let game = win(11, r"d:\g\game.exe", Some(0), 1.);
        assert_eq!(s.decide(vec![own.clone(), game.clone()], 11, ORBIT, &lib, true, at(10000), |_| ()), Step::Wait);
        assert_eq!(s.decide(vec![own], 10, ORBIT, &lib, true, at(10300), |_| ()), Step::Wait);
        assert_eq!(s.decide(vec![game.clone()], 11, ORBIT, &lib, true, at(11000), |_| ()), Step::Wait);
        assert_eq!(s.decide(vec![game], 11, ORBIT, &lib, true, at(11700), |_| ()), Step::Done(11));
    }
    #[test]
    fn failures_and_programs() {
        let lib = [Entry { id: "g".into(), ..Default::default() }];
        let mut s = start(true, 5);
        let t = s.at;
        let at = |s| t + Duration::from_secs(s);
        let mut go = |run, sec| s.decide(vec![], ORBIT, ORBIT, &lib, run, at(sec), |_| ());
        assert_eq!((go(true, 5), go(false, 6), go(false, 9)), (Step::Wait, Step::Wait, Step::Wait));
        assert!(matches!(go(false, 12), Step::Fail(_)));
        let mut s = start(true, 0);
        assert_eq!(s.decide(vec![], ORBIT, ORBIT, &lib, false, at(100), |_| ()), Step::Wait);
        assert!(matches!(s.decide(vec![], ORBIT, ORBIT, &lib, false, at(121), |_| ()), Step::Fail(_)));
        // обновление в лаунчере может идти долго
        let mut s = start(true, 0);
        assert_eq!(s.decide(vec![win(8, "steam.exe", None, 0.2)], 8, ORBIT, &lib, false, at(400), |_| ()), Step::Wait);
        // программе достаточно любого своего окна
        let mut s = start(false, 0);
        let w = || vec![win(12, r"c:\p.exe", Some(0), 0.1)];
        assert_eq!(s.decide(w(), 12, ORBIT, &lib, false, at(1), |_| ()), Step::Wait);
        assert_eq!(s.decide(w(), 12, ORBIT, &lib, false, at(2), |_| ()), Step::Done(12));
        // игра в маленьком окне всё-таки засчитывается, но не сразу
        let mut s = start(true, 0);
        for (sec, done) in [(5, false), (20, false), (36, false), (37, true)] {
            let r = s.decide(w(), 12, ORBIT, &lib, false, at(sec), |_| ());
            assert_eq!(r == Step::Done(12), done, "{sec}")
        }
    }
}
