//! Когда будить консоль, когда подключаться снова и когда сдаться.
use std::time::{Duration, Instant};

#[derive(PartialEq, Debug)]
pub enum Do { Wait, Wake, Dial, Stop(&'static str) }
/// Что видно в сети: консоли нет, спит или включена.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sight { Nothing, Asleep, Awake }
pub struct Retry { pub wake: bool, /// Консоль отвечает «занято».
    pub busy: bool, /// Ещё ни разу не подключились: ждать долго незачем.
    pub first: bool, since: Instant, next: Instant, poke: Instant, tries: u32, asleep: Option<Instant> }
impl Retry {
    pub fn new(wake: bool, now: Instant) -> Retry { Retry { wake, busy: false, first: false, since: now, next: now + Duration::from_millis(if wake { 0 } else { 400 }), poke: now, tries: 0, asleep: None } }
    /// Попытка не удалась: следующая — чуть позже.
    pub fn failed(&mut self, now: Instant) { self.tries += 1; self.next = now + Duration::from_millis((500 * self.tries as u64).min(3000)) }
    pub fn step(&mut self, see: Sight, now: Instant) -> Do {
        let gone = now.duration_since(self.since);
        if self.busy && gone > Duration::from_secs(90) { return Do::Stop("PS5 отвечает, что дистанционная игра занята. Закройте её на другом устройстве или выключите дистанционный режим на консоли") }
        if self.wake {
            if gone > Duration::from_secs(75) { return Do::Stop(if see == Sight::Awake { "Консоль проснулась, но не принимает подключение. Попробуйте ещё раз" } else { "Консоль не проснулась. На PS5 должно быть включено: Настройки → Система → Энергосбережение → Функции, доступные в режиме покоя → Включение PS5 из сети" }) }
            if see == Sight::Awake { return if now >= self.next { Do::Dial } else { Do::Wait } }
            if now >= self.poke { self.poke = now + Duration::from_secs(3); return Do::Wake }
            return Do::Wait;
        }
        if self.first && !self.busy && gone > Duration::from_secs(40) { return Do::Stop("PS5 не открывает дистанционную игру. Подождите минуту и попробуйте ещё раз") }
        if gone > Duration::from_secs(90) { return Do::Stop("Связь с консолью так и не восстановилась") }
        // спит несколько секунд подряд — значит, её выключили, а не сеть пропала
        if see == Sight::Asleep { if now.duration_since(*self.asleep.get_or_insert(now)) > Duration::from_secs(4) { return Do::Stop("Консоль ушла в режим покоя") } return Do::Wait }
        self.asleep = None;
        if now >= self.next { Do::Dial } else { Do::Wait }
    }
}
#[test]
fn wakes_then_dials() {
    let t = Instant::now(); let at = |ms| t + Duration::from_millis(ms);
    let mut r = Retry::new(true, t);
    assert_eq!([r.step(Sight::Asleep, at(0)), r.step(Sight::Asleep, at(1000)), r.step(Sight::Nothing, at(3100)), r.step(Sight::Awake, at(9000))], [Do::Wake, Do::Wait, Do::Wake, Do::Dial]);
    r.failed(at(9500)); // только проснулась и ещё не готова
    assert_eq!([r.step(Sight::Awake, at(9700)), r.step(Sight::Awake, at(10100))], [Do::Wait, Do::Dial]);
    assert!(matches!(r.step(Sight::Asleep, at(80000)), Do::Stop(_)));
}
#[test]
fn first_try_is_not_the_last() {
    // после отключения консоль отвечает «занято», потом просто не открывает поток, потом пускает
    let t = Instant::now(); let at = |s| t + Duration::from_secs(s);
    let mut r = Retry::new(false, t);
    (r.first, r.busy) = (true, true); r.failed(t);
    assert_eq!(r.step(Sight::Awake, at(50)), Do::Dial);
    assert!(matches!(r.step(Sight::Awake, at(91)), Do::Stop(_)));
    r.busy = false;
    assert_eq!(r.step(Sight::Awake, at(30)), Do::Dial);
    assert!(matches!(r.step(Sight::Awake, at(41)), Do::Stop(_)));
}
#[test]
fn comes_back_after_loss() {
    let t = Instant::now(); let at = |ms| t + Duration::from_millis(ms);
    let mut r = Retry::new(false, t);
    assert_eq!([r.step(Sight::Awake, at(100)), r.step(Sight::Nothing, at(500))], [Do::Wait, Do::Dial]);
    for _ in 0..20 { r.failed(at(10000)) }
    assert_eq!([r.step(Sight::Awake, at(12900)), r.step(Sight::Awake, at(13100))], [Do::Wait, Do::Dial]);
    assert!(matches!(r.step(Sight::Awake, at(91000)), Do::Stop(_)));
    let mut r = Retry::new(false, t);
    assert_eq!(r.step(Sight::Asleep, at(500)), Do::Wait);
    assert_eq!(r.step(Sight::Asleep, at(5000)), Do::Stop("Консоль ушла в режим покоя"));
}
