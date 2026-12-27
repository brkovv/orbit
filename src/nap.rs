//! Таймер сна: через заданное время или когда докачаются игры.
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
#[derive(Clone, Copy, PartialEq, Debug)]
enum When {
    Off,
    At(Instant),
    Loads,
}
struct Nap {
    when: When,
    step: usize,
    told: bool,
}
static NAP: Mutex<Nap> = Mutex::new(Nap { when: When::Off, step: 0, told: false });
/// За сколько до сна предупреждать
const WARN: Duration = Duration::from_secs(60);
#[derive(PartialEq, Debug)]
pub enum Ring {
    Warn,
    Sleep,
}
impl Nap {
    fn turn(&mut self, d: i32, loading: bool, now: Instant) {
        let n = if loading { 5 } else { 4 };
        self.step = (self.step as i32 + d).rem_euclid(n) as usize;
        self.told = false;
        self.when = match self.step {
            0 => When::Off,
            4 => When::Loads,
            k => When::At(now + Duration::from_secs([0, 1800, 3600, 7200][k])),
        }
    }
    fn tick(&mut self, loading: bool, now: Instant) -> Option<Ring> {
        if self.when == When::Loads && !loading {
            self.when = When::At(now + WARN)
        }
        let When::At(t) = self.when else { return None };
        if now >= t {
            (self.when, self.step, self.told) = (When::Off, 0, false);
            return Some(Ring::Sleep);
        }
        if t - now <= WARN && !self.told {
            self.told = true;
            return Some(Ring::Warn);
        }
        None
    }
    fn text(&self, now: Instant) -> String {
        match self.when {
            When::Off => "Выключен".into(),
            When::Loads => "Когда докачается".into(),
            When::At(t) => {
                let m = (t.saturating_duration_since(now).as_secs() + 59) / 60;
                if m >= 60 { format!("Через {} ч {:02} мин", m / 60, m % 60) } else { format!("Через {m} мин") }
            }
        }
    }
}
/// Следующее значение по кругу; «когда докачается» есть, только пока что-то качается
pub fn turn(d: i32, loading: bool) {
    NAP.lock().unwrap().turn(d, loading, Instant::now())
}
pub fn text() -> String {
    NAP.lock().unwrap().text(Instant::now())
}
pub fn tick(loading: bool) -> Option<Ring> {
    NAP.lock().unwrap().tick(loading, Instant::now())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sleeps_once_and_warns_before() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let mut n = Nap { when: When::Off, step: 0, told: false };
        assert_eq!(n.tick(false, t), None);
        n.turn(1, false, t);
        assert_eq!(n.text(t), "Через 30 мин");
        assert_eq!((n.tick(false, at(1700)), n.tick(false, at(1741)), n.tick(false, at(1750))), (None, Some(Ring::Warn), None));
        assert_eq!((n.tick(false, at(1801)), n.tick(false, at(1802))), (Some(Ring::Sleep), None));
        // без загрузок вариант «когда докачается» пропускается
        for _ in 0..4 {
            n.turn(1, false, t)
        }
        assert_eq!(n.when, When::Off);
        n.turn(-1, true, t);
        assert_eq!(n.when, When::Loads);
        assert_eq!(n.tick(true, at(9000)), None);
        // докачалось: ещё минута на то, чтобы передумать
        assert_eq!(n.tick(false, at(9001)), Some(Ring::Warn));
        assert_eq!(n.tick(false, at(9062)), Some(Ring::Sleep));
    }
}
