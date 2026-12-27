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
    /// Программа, которую открыли не сами, а через Планировщик: её окно узнаём по пути
    pub exe: String,
    /// Сколько ждать окно, если экрана запуска нет
    pub wait: Duration,
    /// «Только Orbit»: окна лаунчеров остаются под меню
    pub solo: bool,
    /// Когда такое окно заметили
    seen: Vec<(isize, Instant)>,
}
/// Сколько ждать, прежде чем показать окно: столько же не живёт обычное «Подготовка к запуску»
const PATIENCE: Duration = Duration::from_secs(12);
/// Страницы настроек открываются сразу, а закрытый лаунчер просыпается долго
const QUIET: Duration = Duration::from_secs(20);
const SLOW: Duration = Duration::from_secs(120);
/// В собственном лаунчере игры почти всегда надо нажать «Играть»
const OWN: Duration = Duration::from_secs(5);
/// Не даёт чужим окнам выходить поверх меню, когда их никто не звал
#[derive(Default)]
pub struct Guard {
    /// Меню только что было впереди
    was: bool,
    put: Vec<(isize, u8)>,
}
impl Guard {
    /// true — вернуть Orbit вперёд. quiet — мышь и клавиатуру не трогали, окно вышло само
    pub fn look(&mut self, orbit: isize, front: isize, quiet: bool, wins: impl FnOnce() -> Vec<Win>, lib: &[Entry]) -> bool {
        if front == orbit {
            self.was = true;
            return false;
        }
        // 0: Windows показывает свой защищённый экран или ещё переключает окна
        if front == 0 || !std::mem::take(&mut self.was) || !quiet {
            return false;
        }
        let Some(w) = wins().into_iter().find(|w| w.h == front) else { return false };
        // окна Windows и сами игры не трогаем
        if w.path.contains("\\windows\\") || w.path.ends_with("\\orbit.exe") || w.entry.is_some_and(|i| lib[i].game) {
            return false;
        }
        let n = match self.put.iter_mut().find(|p| p.0 == front) {
            Some(p) => p,
            None => {
                self.put.push((front, 0));
                self.put.last_mut().unwrap()
            }
        };
        n.1 += 1;
        // настойчивому окну, видимо, нужен ответ
        n.1 <= 2
    }
    pub fn rest(&mut self) {
        self.was = false
    }
}
/// Окна, которые бывают нужны до игры
pub fn launcher(path: &str) -> bool {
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
        Self { id: id.into(), game, app, quiet, at: now, check: now, known, raised: vec![], ready: None, first: None, ran: false, gone: None, exe: String::new(), wait: QUIET, solo: false, seen: vec![] }
    }
    /// Окно лаунчера для установки игры
    pub fn store() -> Self {
        Self { wait: SLOW, ..Self::new("", false, 0, true) }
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
        let exe = self.exe.clone();
        let mine = |w: &Win| w.entry.is_some_and(|i| lib[i].id == id) || !exe.is_empty() && w.path == exe;
        if self.quiet {
            // ждём, пока впереди окажется открытое окно
            if front != orbit && wins.iter().any(|w| w.h == front) {
                return self.hold(front, now, 400);
            }
            self.lift(&wins, front, orbit, lib, now, &mut raise);
            return if age > self.wait { Step::Fail(if self.wait > QUIET { "Лаунчер так и не открыл окно. Попробуйте ещё раз" } else { "" }) } else { Step::Wait };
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
        if self.solo {
            for w in wins.iter().filter(|w| !w.small) {
                if !self.seen.iter().any(|s| s.0 == w.h) {
                    self.seen.push((w.h, now))
                }
            }
            // лаунчер вышел вперёд сам: возвращаем меню, а окно покажем, если оно не исчезнет
            let up = wins.iter().find(|w| w.h == front && !w.small && !self.raised.contains(&w.h));
            let up = up.is_some_and(|w| launcher(&w.path) || w.entry.is_some_and(|i| lib[i].id == self.id && lib[i].game));
            if up {
                raise(orbit);
                return;
            }
        }
        if front != orbit || now - self.at < Duration::from_millis(600) {
            return;
        }
        let w = wins.iter().find(|w| {
            let own = w.entry.is_some_and(|i| lib[i].id == self.id);
            let ripe = !self.solo || self.seen.iter().any(|s| s.0 == w.h && now - s.1 >= if own { OWN } else { PATIENCE });
            ripe && !w.small && !self.known.contains(&w.h) && !self.raised.contains(&w.h) && (own || launcher(&w.path))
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
        Start { id: "g".into(), game, app, quiet: false, at, check: at, known: vec![7], raised: vec![], ready: None, first: None, ran: false, gone: None, exe: String::new(), wait: QUIET, solo: false, seen: vec![] }
    }
    #[test]
    fn launchers_stay_under_orbit() {
        let lib = [Entry { id: "g".into(), game: true, ..Default::default() }];
        let mut s = start(true, 5);
        s.solo = true;
        let t = s.at;
        let at = |ms| t + Duration::from_millis(ms);
        let mut up = vec![];
        let steam = win(8, r"d:\steam\steamwebhelper.exe", None, 0.1);
        // окно Steam вышло вперёд: сразу возвращаемся
        assert_eq!(s.decide(vec![steam.clone()], 8, ORBIT, &lib, false, at(200), |h| up.push(h)), Step::Wait);
        assert_eq!(up, [ORBIT]);
        // несколько секунд лежит под меню
        for ms in [1000, 5000, 11000] {
            s.decide(vec![steam.clone()], ORBIT, ORBIT, &lib, false, at(ms), |h| up.push(h));
        }
        assert_eq!(up, [ORBIT]);
        // не исчезло: Steam о чём-то спрашивает. После этого его уже не прячем
        s.decide(vec![steam.clone()], ORBIT, ORBIT, &lib, false, at(12300), |h| up.push(h));
        s.decide(vec![steam.clone()], 8, ORBIT, &lib, false, at(12500), |h| up.push(h));
        assert_eq!(up, [ORBIT, 8]);
        // сама игра проходит как обычно
        let game = win(11, r"d:\g\game.exe", Some(0), 1.);
        assert_eq!(s.decide(vec![game.clone()], 11, ORBIT, &lib, true, at(13000), |_| ()), Step::Wait);
        assert_eq!(s.decide(vec![game], 11, ORBIT, &lib, true, at(13700), |_| ()), Step::Done(11));
    }
    #[test]
    fn strangers_do_not_cover_the_menu() {
        let lib = [Entry { id: "g".into(), game: true, ..Default::default() }];
        let all = || vec![win(8, r"c:\news\steam.exe", None, 0.3), win(9, r"c:\windows\system32\credui.exe", None, 0.2), win(11, r"d:\g\game.exe", Some(0), 1.)];
        let mut g = Guard::default();
        let mut go = |front, quiet| g.look(ORBIT, front, quiet, all, &lib);
        // меню не было впереди: человек уже в другой программе
        assert!(!go(8, true));
        go(ORBIT, true);
        assert!(go(8, true) && !go(8, true));
        // сам переключился мышью или клавиатурой
        go(ORBIT, true);
        assert!(!go(8, false));
        // окно Windows, защищённый экран и игра
        for h in [9, 0, 11] {
            go(ORBIT, true);
            assert!(!go(h, true), "{h}")
        }
        // третий раз подряд уступаем
        go(ORBIT, true);
        assert!(go(8, true));
        go(ORBIT, true);
        assert!(!go(8, true));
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
        // программа с правами администратора открылась под меню и сама вперёд не вышла
        let mut s = start(false, 0);
        s.exe = r"c:\program files\a\a.exe".into();
        let a = || vec![win(13, r"c:\program files\a\a.exe", None, 0.2)];
        assert_eq!(s.decide(a(), ORBIT, ORBIT, &lib, false, at(1), |_| ()), Step::Wait);
        assert_eq!(s.decide(a(), ORBIT, ORBIT, &lib, false, at(2), |_| ()), Step::Done(13));
        // игра в маленьком окне всё-таки засчитывается, но не сразу
        let mut s = start(true, 0);
        for (sec, done) in [(5, false), (20, false), (36, false), (37, true)] {
            let r = s.decide(w(), 12, ORBIT, &lib, false, at(sec), |_| ());
            assert_eq!(r == Step::Done(12), done, "{sec}")
        }
    }
}
