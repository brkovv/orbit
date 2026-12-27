use std::{
    cell::{Cell, RefCell},
    io::Write,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        mpsc::{channel, RecvTimeoutError, Sender},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::*,
    System::LibraryLoader::*,
    UI::{
        Input::{KeyboardAndMouse::*, XboxController::*, *},
        WindowsAndMessaging::*,
    },
};
pub const A: u16 = 4096;
pub const B: u16 = 8192;
pub const X: u16 = 16384;
pub const Y: u16 = 32768;
#[derive(Default, Copy, Clone)]
pub struct State {
    pub k: u16,
    pub x: f32,
    pub y: f32,
    /// Правый стик: вниз и вправо
    pub z: f32,
    pub w: f32,
    pub ps: bool,
}
thread_local! {static SONY_LAST:Cell<Option<Instant>>=const{Cell::new(None)};static SONY:Cell<Option<(Instant,State)>>=const{Cell::new(None)};static DEVICE:Cell<(usize,bool)>=const{Cell::new((0,false))};}
pub unsafe fn register(h: HWND) {
    let _ = RegisterRawInputDevices(
        &[RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 5,
            dwFlags: RIDEV_INPUTSINK,
            hwndTarget: h,
        }],
        size_of::<RAWINPUTDEVICE>() as u32,
    );
}
/// Нажатие кнопки PS или Xbox
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Guide {
    Short,
    Long,
}
/// Заряд геймпада. rough: известна только ступень, без процентов
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Power {
    pub pct: u8,
    pub charging: bool,
    pub rough: bool,
}
impl Power {
    pub fn text(self) -> String {
        match (self.rough, self.pct) {
            (false, p) => format!("{p}%"),
            (_, 0..=10) => "Почти сел".into(),
            (_, 11..=30) => "Мало".into(),
            (_, 31..=70) => "Средний".into(),
            _ => "Полный".into(),
        }
    }
    pub fn low(self) -> bool {
        self.pct <= if self.rough { 10 } else { 15 } && !self.charging
    }
}
const HOLD: Duration = Duration::from_millis(600);
#[derive(Default)]
struct Keys {
    /// Отдельно DualSense и XInput: когда нажата и засчитано ли удержание
    down: [Option<(Instant, bool)>; 2],
    out: Vec<Guide>,
    last: Option<Instant>,
}
impl Keys {
    fn feed(&mut self, from: usize, on: bool, now: Instant) {
        match (self.down[from], on) {
            (None, true) => self.down[from] = Some((now, false)),
            (Some((_, long)), false) => {
                self.down[from] = None;
                if !long {
                    self.push(Guide::Short, now)
                }
            }
            _ => {}
        }
    }
    fn push(&mut self, g: Guide, now: Instant) {
        // Steam показывает один геймпад дважды: второе такое же нажатие не считается
        if self.last.is_none_or(|t| now - t > Duration::from_millis(250)) {
            self.out.push(g);
        }
        self.last = Some(now)
    }
    fn next(&mut self, now: Instant) -> Option<Guide> {
        for i in 0..2 {
            if let Some((t, false)) = self.down[i] {
                if now - t >= HOLD {
                    self.down[i] = Some((t, true));
                    self.push(Guide::Long, now)
                }
            }
        }
        (!self.out.is_empty()).then(|| self.out.remove(0))
    }
}
thread_local! {
    static KEYS: RefCell<Keys> = RefCell::default();
    static CHARGE: Cell<Option<(Instant, Power)>> = const { Cell::new(None) };
}
pub fn guide() -> Option<Guide> {
    KEYS.with(|k| k.borrow_mut().next(Instant::now()))
}
/// Кнопка сейчас удерживается: пора опрашивать чаще
pub fn holding() -> bool {
    KEYS.with(|k| k.borrow().down.iter().any(Option::is_some))
}
fn charge(b: &[u8]) -> Option<Power> {
    let s = *b.get(match (b.first()?, b.len()) {
        (1, 64) => 53,
        (49, _) => 54,
        _ => return None,
    })?;
    let pct = ((s & 15) * 10 + 5).min(100);
    match s >> 4 {
        0 => Some(Power { pct, charging: false, rough: false }),
        1 => Some(Power { pct, charging: true, rough: false }),
        2 => Some(Power { pct: 100, charging: true, rough: false }),
        _ => None,
    }
}
fn home_key(b: &[u8]) -> bool {
    let i = match (b.first(), b.len()) {
        (Some(49), _) => 11,
        (_, 10 | 78) => 7,
        _ => 10,
    };
    b.get(i).is_some_and(|v| v & 1 != 0)
}
pub fn power() -> Option<Power> {
    if let Some((_, p)) = CHARGE.with(Cell::get).filter(|c| c.0.elapsed().as_secs() < 3) {
        return Some(p);
    }
    let mut b = XINPUT_BATTERY_INFORMATION::default();
    let ok = unsafe { XInputGetBatteryInformation(SLOT.load(Relaxed), BATTERY_DEVTYPE_GAMEPAD, &mut b) } == 0;
    // 2 и 3 — батарейки и аккумулятор; по проводу заряд неизвестен
    (ok && matches!(b.BatteryType.0, 2 | 3)).then(|| Power {
        pct: [5, 25, 60, 100][(b.BatteryLevel.0 as usize).min(3)],
        charging: false,
        rough: true,
    })
}

// ---------- вибрация ----------
static SLOT: AtomicU32 = AtomicU32::new(0);
/// Кому отправлять толчок. Steam показывает DualSense ещё и как второй геймпад, и нажатие может
/// первым прийти оттуда, поэтому живой DualSense получает толчок в любом случае.
static SONY_USED: AtomicBool = AtomicBool::new(false);
static XBOX_USED: AtomicBool = AtomicBool::new(false);
/// Путь к DualSense и подключён ли он по Bluetooth
static WIRE: Mutex<Option<(String, bool)>> = Mutex::new(None);

fn crc(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |c, b| (0..8).fold(c ^ *b as u32, |c, _| if c & 1 != 0 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }))
}
/// power: None возвращает вибрацию игре, Some(0.) останавливает мотор, но оставляет его готовым
fn report(bt: bool, power: Option<f32>, seq: u8) -> Vec<u8> {
    let v = (power.unwrap_or(0.).clamp(0., 1.) * 255.) as u8;
    let flag = if power.is_some() { 3 } else { 0 };
    if !bt {
        let mut b = vec![0u8; 48];
        b[..5].copy_from_slice(&[2, flag, 0, v, v]);
        return b;
    }
    let mut b = vec![0u8; 79];
    // номер в старших битах обязан меняться: повтор с тем же номером геймпад вправе пропустить
    b[..8].copy_from_slice(&[0xa2, 0x31, seq << 4, 0x10, flag, 0, v, v]);
    seal(b)
}
/// Подпись отчёта для Bluetooth
fn seal(mut b: Vec<u8>) -> Vec<u8> {
    let c = crc(&b[..75]);
    b[75..].copy_from_slice(&c.to_le_bytes());
    b.remove(0);
    b
}
/// Отчёт, который меняет только цвет подсветки. first — выключить синюю заставку геймпада.
fn glow(bt: bool, c: [u8; 3], seq: u8, first: bool) -> Vec<u8> {
    let (mut b, at) = if bt { (vec![0u8; 79], 4) } else { (vec![0u8; 48], 1) };
    if bt {
        b[..4].copy_from_slice(&[0xa2, 0x31, seq << 4, 0x10])
    } else {
        b[0] = 2
    }
    b[at + 1] = 4;
    if first {
        b[at + 38] = 2;
        b[at + 41] = 2
    }
    b[at + 44..at + 47].copy_from_slice(&c);
    if bt { seal(b) } else { b }
}
/// Цвет обложки для подсветки: насыщеннее, но не слепит
pub fn vivid(c: u32) -> u32 {
    let v = [c >> 16 & 255, c >> 8 & 255, c & 255].map(|x| x as f32);
    let (lo, hi) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
    if hi < 12. {
        return 0x303840;
    }
    v.map(|x| ((x - lo * 0.75) / (hi - lo * 0.75) * 190.) as u32).iter().fold(0, |a, x| a << 8 | x)
}
/// Подсветка DualSense. Вызывается только из меню: в игре цветом управляет игра.
pub fn light(c: u32) {
    let _ = line().send(Job::Light(c));
}
enum Job {
    Buzz(f32, u64),
    Light(u32),
}
fn line() -> Sender<Job> {
    static TX: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    TX.get_or_init(|| Mutex::new(motor())).lock().unwrap().clone()
}
fn step(a: [u8; 3], b: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|n| {
        let d = b[n] as i32 - a[n] as i32;
        (a[n] as i32 + if d.abs() < 6 { d } else { d / 5 + d.signum() }) as u8
    })
}
#[derive(Default)]
struct Motor {
    seq: u8,
    file: Option<(String, std::fs::File)>,
}
impl Motor {
    fn sony(&mut self, power: Option<f32>) -> bool {
        self.write(|bt, seq| report(bt, power, seq))
    }
    fn light(&mut self, c: [u8; 3], first: bool) -> bool {
        if std::env::var_os("ORBIT_TEST").is_some() {
            let f = std::fs::OpenOptions::new().create(true).append(true).open(crate::catalog::dir().join("light.txt"));
            return f.and_then(|mut f| writeln!(f, "{c:?}")).is_ok();
        }
        SONY_USED.load(Relaxed) && self.write(|bt, seq| glow(bt, c, seq, first))
    }
    fn write(&mut self, make: impl Fn(bool, u8) -> Vec<u8>) -> bool {
        let Some((path, bt)) = WIRE.lock().unwrap().clone() else { return false };
        for _ in 0..2 {
            if self.file.as_ref().is_none_or(|f| f.0 != path) {
                self.file = std::fs::OpenOptions::new().write(true).open(&path).ok().map(|f| (path.clone(), f))
            }
            let Some((_, f)) = &mut self.file else { return false };
            self.seq = (self.seq + 1) & 15;
            if f.write_all(&make(bt, self.seq)).is_ok() {
                return true;
            }
            // геймпад переподключился: открываем заново
            self.file = None
        }
        false
    }
    fn set(&mut self, power: Option<f32>) -> bool {
        if let Some(dir) = std::env::var_os("ORBIT_TEST").map(|_| crate::catalog::dir()) {
            // проверка: вместо мотора запись в файл
            let f = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("rumble.txt"));
            return f.and_then(|mut f| writeln!(f, "{power:?}")).is_ok();
        }
        let mut ok = false;
        if SONY_USED.load(Relaxed) {
            ok = self.sony(power)
        }
        if XBOX_USED.load(Relaxed) {
            let v = (power.unwrap_or(0.) * 65535.) as u16;
            let m = XINPUT_VIBRATION { wLeftMotorSpeed: v, wRightMotorSpeed: v };
            ok |= unsafe { XInputSetState(SLOT.load(Relaxed), &m) == 0 }
        }
        ok
    }
}
/// Короткий толчок. Отправляется в стороне, чтобы не задерживать кадр.
pub fn buzz(power: f32, ms: u64) {
    let _ = line().send(Job::Buzz(power, ms));
}
fn motor() -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    std::thread::spawn(move || {
        let mut m = Motor::default();
        let mut ready = false;
        let (mut want, mut shown) = (None::<[u8; 3]>, None::<[u8; 3]>);
        loop {
            let fade = want.is_some() && want != shown;
            // пока листают меню, геймпад остаётся в режиме вибрации: переключение съедало короткие толчки
            let got = if fade {
                rx.recv_timeout(Duration::from_millis(16))
            } else if ready {
                rx.recv_timeout(Duration::from_millis(1500))
            } else {
                rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
            };
            match got {
                Ok(Job::Buzz(v, ms)) => {
                    if m.set(Some(v)) {
                        ready = true;
                        std::thread::sleep(Duration::from_millis(ms));
                        m.set(Some(0.));
                        // пауза, чтобы следующий толчок ощущался отдельно
                        std::thread::sleep(Duration::from_millis(16));
                    }
                }
                Ok(Job::Light(c)) => want = Some([(c >> 16) as u8, (c >> 8) as u8, c as u8]),
                Err(RecvTimeoutError::Timeout) if fade => {
                    // цвет перетекает, а не прыгает
                    let to = want.unwrap();
                    let c = shown.map_or(to, |a| step(a, to));
                    if m.light(c, shown.is_none()) {
                        shown = Some(c)
                    } else {
                        (want, shown) = (None, None)
                    }
                    if want == shown && !ready {
                        m.file = None
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    m.set(None);
                    m.file = None;
                    ready = false
                }
                Err(_) => return,
            }
        }
    });
    tx
}

fn decode(b: &[u8]) -> Option<State> {
    if b.len() < 10 || !matches!(b[0], 1 | 49) {
        return None;
    }
    let o = if b[0] == 49 { 2 } else { 1 };
    let i = o + if o == 1 && (b.len() == 10 || b.len() == 78) {
        4
    } else {
        7
    };
    let a = (*b.get(i)?) as u16;
    let m = (*b.get(i + 1)?) as u16;
    let mut k = [1, 9, 8, 10, 2, 6, 4, 5, 0, 0, 0, 0, 0, 0, 0, 0][(a & 15) as usize]
        | ((m & 15) << 8)
        | (m & 192);
    // у DualSense сначала Create, потом Options, а у Xbox наоборот: Menu = 16, View = 32
    for (bit, key) in [(16, 32), (32, 16)] {
        if m & bit != 0 {
            k |= key
        }
    }
    for (bit, key) in [(16, X), (32, A), (64, B), (128, Y)] {
        if a & bit != 0 {
            k |= key
        }
    }
    let axis = |n: usize| (b[o + n] as f32 - 127.5) / 127.5;
    Some(State {
        k,
        x: axis(0),
        y: axis(1),
        z: axis(3),
        w: axis(2),
        ps: true,
    })
}
pub unsafe fn raw(l: LPARAM) {
    let mut buf = [0u8; 1024];
    let mut len = 1024;
    let got = GetRawInputData(
        HRAWINPUT(l.0 as _),
        RID_INPUT,
        Some(buf.as_mut_ptr().cast()),
        &mut len,
        24,
    );
    if !(42..=1024).contains(&got) || buf[0] != 2 {
        return;
    }
    let d = usize::from_le_bytes(buf[8..16].try_into().unwrap());
    let yes = DEVICE.with(|c| {
        if c.get().0 != d {
            let mut n = 32;
            let mut info = [0u32; 8];
            info[0] = 32;
            let _ = GetRawInputDeviceInfoW(
                Some(HANDLE(d as _)),
                RIDI_DEVICEINFO,
                Some(info.as_mut_ptr().cast()),
                &mut n,
            );
            let ours = info[2] == 0x54c && matches!(info[3], 0xce6 | 0xdf2);
            if ours {
                let mut name = [0u16; 512];
                let mut n = 512;
                let got = GetRawInputDeviceInfoW(Some(HANDLE(d as _)), RIDI_DEVICENAME, Some(name.as_mut_ptr().cast()), &mut n);
                let path = String::from_utf16_lossy(&name[..(got as usize).min(512)]);
                *WIRE.lock().unwrap() = (got != u32::MAX).then(|| (path.trim_end_matches('\0').to_string(), false));
            }
            c.set((d, ours))
        }
        c.get().1
    });
    if !yes {
        return;
    }
    let n = u32::from_le_bytes(buf[24..28].try_into().unwrap()) as usize;
    if n + 32 <= got as usize {
        let b = &buf[32..32 + n];
        if let Some(s) = decode(b) {
            let now = Instant::now();
            KEYS.with(|k| k.borrow_mut().feed(0, home_key(b), now));
            if let Some(p) = charge(b) {
                CHARGE.with(|c| c.set(Some((now, p))))
            }
            if b[0] == 49 {
                if let Some(w) = WIRE.lock().unwrap().as_mut() {
                    w.1 = true
                }
            }
            SONY.with(|c| c.set(Some((Instant::now(), s))));
        }
    }
}
/// Состояние вместе с кнопкой Xbox: обычная функция её не показывает
unsafe fn xinput(i: u32, s: &mut XINPUT_STATE) -> Option<bool> {
    type Get = unsafe extern "system" fn(u32, *mut [u32; 5]) -> u32;
    static GET: OnceLock<Option<Get>> = OnceLock::new();
    let get = GET.get_or_init(|| {
        let m = LoadLibraryW(windows::core::w!("xinput1_4.dll")).ok()?;
        GetProcAddress(m, windows::core::PCSTR(100 as *const u8)).map(|f| std::mem::transmute(f))
    });
    let Some(get) = get else {
        return (XInputGetState(i, s) == 0).then_some(false);
    };
    let mut b = [0u32; 5];
    if get(i, &mut b) != 0 {
        return None;
    }
    *s = std::ptr::read_unaligned(b.as_ptr().cast());
    let on = s.Gamepad.wButtons.0 & 0x400 != 0;
    s.Gamepad.wButtons.0 &= !0x400;
    Some(on)
}
pub fn poll() -> State {
    let ps = SONY
        .with(|c| c.get())
        .filter(|x| x.0.elapsed().as_millis() < 700)
        .map(|v| v.1);
    if ps.is_some_and(|s| s.k != 0 || s.x.abs() + s.y.abs() + s.z.abs() + s.w.abs() > 0.4) {
        SONY_USED.store(true, Relaxed);
        XBOX_USED.store(false, Relaxed);
        SONY_LAST.with(|c| c.set(Some(Instant::now())));
        return ps.unwrap();
    }
    let mut s = XINPUT_STATE::default();
    // Avoid repeated driver calls on empty slots. Active pads still poll every frame.
    thread_local! { static ABSENT: Cell<[Option<Instant>; 4]> = const { Cell::new([None; 4]) }; }
    let mut absent = ABSENT.with(Cell::get);
    for i in 0..4 {
        if absent[i].is_some_and(|t| t.elapsed().as_millis() < 800) {
            continue;
        }
        let Some(guide) = (unsafe { xinput(i as u32, &mut s) }) else {
            absent[i] = Some(Instant::now());
            ABSENT.with(|c| c.set(absent));
            continue;
        };
        {
            KEYS.with(|k| k.borrow_mut().feed(1, guide, Instant::now()));
            let p = s.Gamepad;
            let xb = State {
                k: p.wButtons.0
                    | if p.bLeftTrigger > 90 { 1024 } else { 0 }
                    | if p.bRightTrigger > 90 { 2048 } else { 0 },
                x: p.sThumbLX as f32 / 32768.,
                y: -(p.sThumbLY as f32) / 32768.,
                z: -(p.sThumbRY as f32) / 32768.,
                w: p.sThumbRX as f32 / 32768.,
                ps: false,
            };
            if xb.k != 0 || xb.x.abs() + xb.y.abs() + xb.z.abs() + xb.w.abs() > 0.4 {
                SLOT.store(i as u32, Relaxed);
                XBOX_USED.store(true, Relaxed);
                if ps.is_none() || SONY_LAST.with(Cell::get).is_none_or(|t| t.elapsed().as_secs() > 60) {
                    SONY_USED.store(false, Relaxed)
                }
                return xb;
            }
            if ps.is_none() {
                return xb;
            }
        }
    }
    ps.unwrap_or_default()
}
impl State {
    pub fn nav(self) -> u16 {
        self.k
            | if self.x < -0.56 {
                4
            } else if self.x > 0.56 {
                8
            } else {
                0
            }
            | if self.y < -0.56 {
                1
            } else if self.y > 0.56 {
                2
            } else {
                0
            }
    }
}
pub unsafe fn tap(key: u8, m: u8) {
    if m != 0 {
        keybd_event(m, 0, KEYBD_EVENT_FLAGS(0), 0)
    }
    keybd_event(key, 0, KEYBD_EVENT_FLAGS(0), 0);
    keybd_event(key, 0, KEYEVENTF_KEYUP, 0);
    if m != 0 {
        keybd_event(m, 0, KEYEVENTF_KEYUP, 0)
    }
}
pub unsafe fn release(held: &mut bool) {
    if *held {
        mouse_event(MOUSEEVENTF_LEFTUP, 0, 0, 0, 0);
        *held = false
    }
}
/// Стик двигает курсор. true — просят экранную клавиатуру.
pub unsafe fn pointer(s: State, hit: u16, held: &mut bool, scroll: &mut u64, ms: u64) -> bool {
    let axis = |v: f32| {
        (v.signum()
            * ((v.abs() - 0.14).max(0.) / 0.86).powf(1.7)
            * if s.k & 1024 != 0 { 6. } else { 22. })
        .round() as i32
    };
    let (x, y) = (axis(s.x), axis(s.y));
    if x != 0 || y != 0 {
        mouse_event(MOUSEEVENTF_MOVE, x, y, 0, 0)
    }
    if s.z.abs() > 0.31 && *scroll < ms {
        mouse_event(MOUSEEVENTF_WHEEL, 0, 0, -120 * s.z.signum() as i32, 0);
        *scroll = ms + 160 - (105. * s.z.abs()) as u64;
    }
    if hit & A != 0 {
        mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
        *held = true
    }
    if s.k & A == 0 {
        release(held)
    }
    if hit & B != 0 {
        mouse_event(MOUSEEVENTF_RIGHTDOWN | MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0)
    }
    if hit & X != 0 {
        tap(9, 18)
    }
    for (bit, key, m) in [
        (64, 76, 17),
        (128, 27, 0),
        (256, 37, 18),
        (512, 39, 18),
        (2048, 13, 0),
        (1, 38, 0),
        (2, 40, 0),
        (4, 37, 0),
        (8, 39, 0),
    ] {
        if hit & bit != 0 {
            tap(key, m)
        }
    }
    hit & Y != 0
}
pub unsafe fn home(h: HWND) {
    // окно зависшей или приостановленной программы не должно задержать нас
    if IsIconic(h).as_bool() {
        let _ = ShowWindowAsync(h, SW_RESTORE);
    } else {
        let _ = ShowWindowAsync(h, SW_SHOW);
    }
    // Windows отдаёт передний план только после ввода: пустое отпускание Alt снимает запрет
    keybd_event(18, 0, KEYEVENTF_KEYUP, 0);
    let _ = SetForegroundWindow(h);
    let _ = BringWindowToTop(h);
}
#[test]
fn reports() {
    for n in [10, 64, 78] {
        let mut b = vec![127u8; n];
        b[0] = if n == 78 { 49 } else { 1 };
        let off = if n == 10 {
            5
        } else if n == 64 {
            8
        } else {
            9
        };
        b[off] = 0x22;
        b[off + 1] = 0x30;
        assert_eq!(decode(&b).unwrap().nav(), A | 8 | 48);
        // Create открывает быстрые настройки (View), Options — поиск (Menu)
        b[off + 1] = 0x10;
        assert_eq!(decode(&b).unwrap().k & 48, 32);
        b[off + 1] = 0x20;
        assert_eq!(decode(&b).unwrap().k & 48, 16)
    }
}

#[test]
fn guide_and_charge() {
    let t = Instant::now();
    let at = |ms| t + Duration::from_millis(ms);
    let mut k = Keys::default();
    // короткое нажатие, продублированное вторым устройством
    k.feed(0, true, at(0));
    k.feed(1, true, at(10));
    k.feed(0, false, at(90));
    k.feed(1, false, at(110));
    assert_eq!((k.next(at(120)), k.next(at(121))), (Some(Guide::Short), None));
    // удержание срабатывает один раз и не превращается в короткое
    k.feed(0, true, at(1000));
    assert_eq!(k.next(at(1300)), None);
    assert_eq!(k.next(at(1700)), Some(Guide::Long));
    k.feed(0, false, at(2500));
    assert_eq!(k.next(at(2600)), None);
    for (len, id, key, bat) in [(64, 1, 10, Some(53)), (78, 49, 11, Some(54)), (10, 1, 7, None)] {
        let mut b = vec![0u8; len];
        b[0] = id;
        assert!(!home_key(&b));
        b[key] = 0b1101;
        assert!(home_key(&b));
        if let Some(i) = bat {
            b[i] = 0x07;
            assert_eq!(charge(&b).unwrap(), Power { pct: 75, charging: false, rough: false });
            b[i] = 0x20;
            assert!(charge(&b).unwrap().charging);
        } else {
            assert_eq!(charge(&b), None)
        }
    }
    assert_eq!(crc(b"123456789"), 0xcbf4_3926);
    let b = report(true, Some(0.5), 5);
    assert_eq!((b.len(), b[0], b[1], b[3], b[5]), (78, 0x31, 0x50, 3, 127));
    assert_eq!((report(false, None, 1)[..4]).to_vec(), [2, 0, 0, 0]);
    assert_eq!((report(false, Some(0.), 1)[..4]).to_vec(), [2, 3, 0, 0]);
    // подсветка не трогает моторы
    let (u, b) = (glow(false, [1, 2, 3], 0, true), glow(true, [1, 2, 3], 5, false));
    assert_eq!((u.len(), &u[..5], &u[45..48], u[39], u[42]), (48, &[2, 0, 4, 0, 0][..], &[1, 2, 3][..], 2, 2));
    assert_eq!((b.len(), &b[..6], &b[47..50], b[41]), (78, &[0x31, 0x50, 0x10, 0, 4, 0][..], &[1, 2, 3][..], 0));
    let (mut c, mut n) = ([0, 200, 9], 0);
    while c != [255, 0, 10] {
        c = step(c, [255, 0, 10]);
        n += 1
    }
    assert!((8..30).contains(&n) && vivid(0x808080) == 0xbebebe && vivid(0) == 0x303840 && vivid(0x7f2020) >> 16 == 190);
}
/// На подключённом DualSense: кнопки, заряд и слабый толчок. Запускается вручную.
#[test]
#[ignore]
fn real_pad() {
    unsafe {
        let h = CreateWindowExW(Default::default(), windows::core::w!("Static"), None, WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
        register(h);
        let t = Instant::now();
        let mut n = 0;
        while t.elapsed().as_millis() < 1500 {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_INPUT {
                    n += 1;
                    raw(m.lParam)
                }
                DispatchMessageW(&m);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut found = vec![];
        for i in 0..4 {
            let mut s = XINPUT_STATE::default();
            if xinput(i, &mut s).is_some() {
                found.push(i)
            }
        }
        println!("отчётов {n}, DualSense {:?}, заряд {:?}, XInput {found:?}", WIRE.lock().unwrap().as_ref().map(|w| w.1), power());
        SONY_USED.store(WIRE.lock().unwrap().is_some(), Relaxed);
        let mut m = Motor::default();
        for _ in 0..3 {
            println!("толчок {}", m.set(Some(0.4)));
            std::thread::sleep(Duration::from_millis(40));
            println!("стоп {}", m.set(Some(0.)));
            std::thread::sleep(Duration::from_millis(150));
        }
        println!("вернуть {}", m.set(None));
    }
}
/// На подключённом DualSense: подсветка плавно проходит три цвета. Запускается вручную.
#[test]
#[ignore]
fn real_light() {
    unsafe {
        let cls = windows::core::w!("OrbitLightTest");
        unsafe extern "system" fn p(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_INPUT {
                raw(l)
            }
            DefWindowProcW(h, m, w, l)
        }
        let i: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        RegisterClassW(&WNDCLASSW { hInstance: i, lpszClassName: cls, lpfnWndProc: Some(p), ..Default::default() });
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), cls, None, WS_POPUP, 0, 0, 1, 1, None, None, Some(i), None).unwrap();
        register(h);
        let wait = |ms: u64| {
            let t = Instant::now();
            while t.elapsed().as_millis() < ms as u128 {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                std::thread::sleep(Duration::from_millis(4))
            }
        };
        wait(600);
        let Some((path, bt)) = WIRE.lock().unwrap().clone() else { panic!("DualSense не отвечает: нажмите на нём кнопку") };
        SONY_USED.store(true, Relaxed);
        let mut m = Motor::default();
        for (n, c) in [[190, 20, 20], [20, 190, 40], [20, 60, 190]].into_iter().enumerate() {
            assert!(m.light(c, n == 0));
            wait(700)
        }
        println!("подсветка принята, Bluetooth: {bt}, путь известен: {}", !path.is_empty())
    }
}
