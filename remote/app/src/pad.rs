//! Геймпад и клавиатура: DualSense читается напрямую, остальные — через XInput. Отдельный поток, чтобы кнопки не ждали картинку.
use crate::feel;
use crate::stream::{Buttons, Link};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::UI::Input::XboxController::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::WindowsAndMessaging::*;

// номер бита = порядок в CODES
pub const CROSS: u32 = 1; pub const CIRCLE: u32 = 2; pub const SQUARE: u32 = 4; pub const TRIANGLE: u32 = 8;
pub const LEFT: u32 = 16; pub const RIGHT: u32 = 32; pub const UP: u32 = 64; pub const DOWN: u32 = 128;
pub const L1: u32 = 256; pub const R1: u32 = 512; pub const L3: u32 = 1024; pub const R3: u32 = 2048;
pub const OPTIONS: u32 = 4096; pub const SHARE: u32 = 8192; pub const TOUCH: u32 = 16384; pub const PS: u32 = 32768;
const CODES: [u8; 16] = [0x88, 0x89, 0x8a, 0x8b, 0x82, 0x83, 0x80, 0x81, 0x84, 0x85, 0x8f, 0x90, 0x8c, 0x8d, 0x91, 0x8e];

#[derive(Clone, PartialEq, Debug)]
pub struct Pad { pub k: u32, pub l2: u8, pub r2: u8, pub stick: [i16; 4], pub touch: [Option<(u8, u16, u16)>; 2], pub gyro: [f32; 3], pub accel: [f32; 3], pub turn: [f32; 4] }
impl Default for Pad { fn default() -> Pad { Pad { k: 0, l2: 0, r2: 0, stick: [0; 4], touch: [None; 2], gyro: [0.0; 3], accel: [0.0, 1.0, 0.0], turn: [0.0, 0.0, 0.0, 1.0] } } }
impl Pad {
    /// События с прошлого раза: сперва отпускания, затем касания и нажатия.
    pub fn events(&self, old: &Pad) -> Vec<Vec<u8>> {
        let mut o = vec![];
        for (i, c) in CODES.iter().enumerate() {
            if old.k >> i & 1 == 1 && self.k >> i & 1 == 0 { o.push(if *c >= 0x8c { vec![0x80, *c] } else { vec![0x80, *c, 0] }) }
        }
        let mut t = vec![];
        for i in 0..2 {
            let ev = |down: bool, (id, x, y): (u8, u16, u16)| vec![if down { 0xd0 } else { 0xc0 }, id & 0x7f, (x >> 4) as u8, ((x & 15) << 4) as u8 | (y >> 8) as u8, y as u8];
            match (old.touch[i], self.touch[i]) {
                (Some(a), b) if b.map(|b| b.0) != Some(a.0) => t.push(ev(false, a)),
                (a, Some(b)) if a != Some(b) => t.push(ev(true, b)),
                _ => {}
            }
        }
        let mut press = vec![];
        for (i, c) in CODES.iter().enumerate() {
            if self.k >> i & 1 == 1 && old.k >> i & 1 == 0 { press.push(if *c >= 0x8c { vec![0x80, c | 0x20] } else { vec![0x80, *c, 0xff] }) }
        }
        o.extend(t); o.extend(press);
        if self.l2 != old.l2 { o.push(vec![0x80, 0x86, self.l2]) }
        if self.r2 != old.r2 { o.push(vec![0x80, 0x87, self.r2]) }
        o
    }
    pub fn same_motion(&self, b: &Pad) -> bool { self.stick == b.stick && self.gyro == b.gyro && self.accel == b.accel && self.turn == b.turn }
    pub fn state(&self) -> [u8; 28] {
        let mut o = [0u8; 28];
        o[0] = 0xa0;
        let put = |o: &mut [u8; 28], at: usize, v: f32, m: f32| o[at..at + 2].copy_from_slice(&(((v.clamp(-m, m) + m) / (2.0 * m) * 65535.0) as u16).to_le_bytes());
        for i in 0..3 { put(&mut o, 1 + i * 2, self.gyro[i], 30.0); put(&mut o, 7 + i * 2, self.accel[i], 5.0) }
        o[13..17].copy_from_slice(&quat(&self.turn).to_le_bytes());
        for i in 0..4 { o[17 + i * 2..19 + i * 2].copy_from_slice(&self.stick[i].to_be_bytes()) }
        o[27] = 1;
        o
    }
}
fn quat(q: &[f32; 4]) -> u32 {
    let top = (1..4).fold(0, |a, i| if q[i].abs() > q[a].abs() { i } else { a });
    let mut r = (q[top] < 0.0) as u32 | (top as u32) << 1;
    let h = std::f32::consts::FRAC_1_SQRT_2;
    for i in 0..3 { r |= (((q[if i < top { i } else { i + 1 }].clamp(-h, h) + h) * 511.0 / (2.0 * h)) as u32) << (3 + i * 9) }
    r
}
/// Наклон геймпада по датчикам (фильтр Мэджвика).
struct Tilt { q: [f32; 4], n: u32, at: Option<Instant> }
impl Tilt {
    fn new() -> Tilt { let h = std::f32::consts::FRAC_1_SQRT_2; Tilt { q: [h, h, 0.0, 0.0], n: 0, at: None } }
    fn step(&mut self, g: [f32; 3], a: [f32; 3]) -> [f32; 4] {
        let dt = self.at.replace(Instant::now()).map(|t| t.elapsed().as_secs_f32().min(0.05)).unwrap_or(0.0);
        let beta = if self.n < 30 { self.n += 1; 20.0 } else { 0.05 };
        let [w, x, y, z] = self.q;
        let mut d = [0.5 * (-x * g[0] - y * g[1] - z * g[2]), 0.5 * (w * g[0] + y * g[2] - z * g[1]), 0.5 * (w * g[1] - x * g[2] + z * g[0]), 0.5 * (w * g[2] + x * g[1] - y * g[0])];
        let n = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        if n > 0.0 {
            let [ax, ay, az] = a.map(|v| v / n);
            let f = [2.0 * (x * z - w * y) - ax, 2.0 * (w * x + y * z) - ay, 2.0 * (0.5 - x * x - y * y) - az];
            let s = [-2.0 * y * f[0] + 2.0 * x * f[1], 2.0 * z * f[0] + 2.0 * w * f[1] - 4.0 * x * f[2], -2.0 * w * f[0] + 2.0 * z * f[1] - 4.0 * y * f[2], 2.0 * x * f[0] + 2.0 * y * f[1]];
            let m = s.iter().map(|v| v * v).sum::<f32>().sqrt();
            if m > 1e-3 { for i in 0..4 { d[i] -= beta * s[i] / m } }
        }
        for i in 0..4 { self.q[i] += d[i] * dt }
        let m = self.q.iter().map(|v| v * v).sum::<f32>().sqrt();
        for v in &mut self.q { *v /= m }
        // повернуть обратно на 90° вокруг x и отдать как x, y, z, w
        let h = std::f32::consts::FRAC_1_SQRT_2;
        let [w, x, y, z] = self.q;
        [h * x - h * w, h * y - h * z, h * z + h * y, h * w + h * x]
    }
}

/// Отчёт DualSense по USB (1) и Bluetooth (49).
pub fn sony(b: &[u8]) -> Option<Pad> {
    let o = match b.first()? { 1 => 1, 49 => 2, _ => return None };
    let short = o == 1 && (b.len() == 10 || b.len() == 78);
    let i = o + if short { 4 } else { 7 };
    if b.len() < i + 3 { return None }
    let (a, m, s) = (b[i] as u32, b[i + 1] as u32, b[i + 2] as u32);
    let mut k = [UP, UP | RIGHT, RIGHT, RIGHT | DOWN, DOWN, DOWN | LEFT, LEFT, LEFT | UP, 0, 0, 0, 0, 0, 0, 0, 0][(a & 15) as usize];
    for (v, bit, key) in [(a, 16, SQUARE), (a, 32, CROSS), (a, 64, CIRCLE), (a, 128, TRIANGLE), (m, 1, L1), (m, 2, R1), (m, 16, SHARE), (m, 32, OPTIONS), (m, 64, L3), (m, 128, R3), (s, 1, PS), (s, 2, TOUCH)] {
        if v & bit != 0 { k |= key }
    }
    let axis = |v: u8| ((v as i32 * 257) - 32768) as i16;
    let dead = |v: i16| if v.unsigned_abs() < 1100 { 0 } else { v };
    let mut p = Pad { k, stick: std::array::from_fn(|n| dead(axis(b[o + n]))), ..Pad::default() };
    if short { if b.len() >= 10 { p.l2 = b[8]; p.r2 = b[9] } return Some(p) }
    p.l2 = b[o + 4]; p.r2 = b[o + 5];
    if b.len() >= o + 40 {
        let v = |at: usize| i16::from_le_bytes([b[o + at], b[o + at + 1]]) as f32;
        p.gyro = std::array::from_fn(|n| v(15 + n * 2) * (2000.0 / 32768.0f32).to_radians());
        p.accel = std::array::from_fn(|n| v(21 + n * 2) / 8192.0);
        for n in 0..2 {
            let t = &b[o + 32 + n * 4..];
            if t[0] & 0x80 == 0 { p.touch[n] = Some((t[0] & 0x7f, t[1] as u16 | (t[2] as u16 & 15) << 8, (t[2] >> 4) as u16 | (t[3] as u16) << 4)) }
        }
    }
    Some(p)
}
fn xbox(g: &XINPUT_GAMEPAD, guide: bool) -> Pad {
    let b = g.wButtons.0;
    let mut k = if guide { PS } else { 0 };
    for (bit, key) in [(0x1000, CROSS), (0x2000, CIRCLE), (0x4000, SQUARE), (0x8000, TRIANGLE), (1, UP), (2, DOWN), (4, LEFT), (8, RIGHT), (0x100, L1), (0x200, R1), (0x40, L3), (0x80, R3), (0x10, OPTIONS), (0x20, TOUCH)] {
        if b & bit != 0 { k |= key }
    }
    let d = |v: i16| if v.unsigned_abs() < 5500 { 0 } else { v };
    Pad { k, l2: g.bLeftTrigger, r2: g.bRightTrigger, stick: [d(g.sThumbLX), d(g.sThumbLY).saturating_neg(), d(g.sThumbRX), d(g.sThumbRY).saturating_neg()], ..Pad::default() }
}

/// Нажатое на клавиатуре (меню и простые игры). Заполняет окно программы.
pub static KEYS: AtomicU32 = AtomicU32::new(0);
/// Кнопки уходят в консоль, только пока окно впереди и меню закрыто.
pub static LIVE: AtomicBool = AtomicBool::new(false);
/// Последнее состояние — для меню программы.
pub static NOW: Mutex<Option<Pad>> = Mutex::new(None);
pub fn now() -> Pad { NOW.lock().unwrap().clone().unwrap_or_default() }

struct Read { sony: Option<(Instant, Pad)>, tilt: Tilt, dev: (usize, bool), xb: Option<Pad>, slot: Option<u32>, look: Instant }
thread_local! { static READ: RefCell<Read> = RefCell::new(Read { sony: None, tilt: Tilt::new(), dev: (0, false), xb: None, slot: None, look: Instant::now() }); }

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_INPUT { READ.with(|r| raw(&mut r.borrow_mut(), lp)); }
    DefWindowProcW(h, m, wp, lp)
}
unsafe fn raw(r: &mut Read, lp: LPARAM) {
    let mut b = [0u64; 128];
    let mut len = 1024;
    let got = GetRawInputData(HRAWINPUT(lp.0 as _), RID_INPUT, Some(b.as_mut_ptr().cast()), &mut len, 24);
    let b = std::slice::from_raw_parts(b.as_ptr() as *const u8, 1024);
    if !(42..=1024).contains(&got) || b[0] != 2 { return }
    let d = usize::from_le_bytes(b[8..16].try_into().unwrap());
    if r.dev.0 != d {
        let mut info = [0u32; 8]; info[0] = 32;
        let mut n = 32;
        GetRawInputDeviceInfoW(Some(HANDLE(d as _)), RIDI_DEVICEINFO, Some(info.as_mut_ptr().cast()), &mut n);
        r.dev = (d, info[2] == 0x54c && matches!(info[3], 0xce6 | 0xdf2));
        if r.dev.1 {
            let mut name = [0u16; 512]; let mut n = 512;
            let got = GetRawInputDeviceInfoW(Some(HANDLE(d as _)), RIDI_DEVICENAME, Some(name.as_mut_ptr().cast()), &mut n);
            *feel::PAD.lock().unwrap() = (got != u32::MAX).then(|| (String::from_utf16_lossy(&name).trim_end_matches('\0').to_string(), false));
        }
    }
    if !r.dev.1 { return }
    let n = u32::from_le_bytes(b[24..28].try_into().unwrap()) as usize;
    if n + 32 > got as usize { return }
    if let Some(mut p) = sony(&b[32..32 + n]) {
        feel::alive();
        if b[32] == 49 || matches!(n, 10 | 78) { if let Some(w) = feel::PAD.lock().unwrap().as_mut() { w.1 = true } }
        if p.accel != [0.0, 1.0, 0.0] { p.turn = r.tilt.step(p.gyro, p.accel) }
        r.sony = Some((Instant::now(), p));
    }
}
unsafe fn xinput(i: u32) -> Option<Pad> {
    type Get = unsafe extern "system" fn(u32, *mut [u32; 5]) -> u32;
    thread_local! { static GET: Option<Get> = unsafe { LoadLibraryW(w!("xinput1_4.dll")).ok().and_then(|m| GetProcAddress(m, windows::core::PCSTR(100 as *const u8))).map(|f| std::mem::transmute(f)) }; }
    let mut b = [0u32; 5];
    if GET.with(|g| match g { Some(g) => g(i, &mut b), None => XInputGetState(i, b.as_mut_ptr().cast()) }) != 0 { return None }
    let s: XINPUT_STATE = std::ptr::read_unaligned(b.as_ptr().cast());
    Some(xbox(&s.Gamepad, s.Gamepad.wButtons.0 & 0x400 != 0))
}
/// Create + Options открывает меню программы, Create + треугольник забирает Orbit: он переводит геймпад на второй экран.
/// Чтобы игра не увидела этих нажатий, Create придерживается на 0,15 с.
pub static MENU: AtomicBool = AtomicBool::new(false);
#[derive(Default)]
struct Chord { from: Option<Instant>, used: bool, pulse: Option<Instant> }
impl Chord {
    fn pass(&mut self, k: u32, now: Instant) -> u32 {
        let mut o = k & !SHARE;
        if k & SHARE != 0 {
            let t = *self.from.get_or_insert(now);
            if k & OPTIONS != 0 && !self.used { self.used = true; MENU.store(true, Relaxed) }
            if k & TRIANGLE != 0 { self.used = true }
            if self.used { return o & !(OPTIONS | TRIANGLE) }
            if now.duration_since(t) > Duration::from_millis(150) { o |= SHARE }
        } else {
            // короткое нажатие отдаём игре после отпускания
            if let Some(t) = self.from.take() { if !self.used && now.duration_since(t) <= Duration::from_millis(150) { self.pulse = Some(now) } }
            if self.used { if k & (OPTIONS | TRIANGLE) != 0 { return o & !(OPTIONS | TRIANGLE) } self.used = false }
            if self.pulse.is_some_and(|p| now.duration_since(p) < Duration::from_millis(60)) { o |= SHARE } else { self.pulse = None }
        }
        o
    }
}

/// Поток чтения и отправки: DualSense — сразу по приходу отчёта, Xbox — каждые 2 мс.
pub fn start(link: Arc<Mutex<Option<Arc<Link>>>>) {
    std::thread::spawn(move || unsafe {
        use windows::Win32::System::Threading::*;
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let inst = GetModuleHandleW(None).unwrap_or_default();
        let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: w!("OrbitPlayPad"), ..Default::default() };
        RegisterClassW(&c);
        let Ok(h) = CreateWindowExW(Default::default(), w!("OrbitPlayPad"), None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(inst.into()), None) else { return };
        let _ = RegisterRawInputDevices(&[RAWINPUTDEVICE { usUsagePage: 1, usUsage: 5, dwFlags: RIDEV_INPUTSINK, hwndTarget: h }], size_of::<RAWINPUTDEVICE>() as u32);
        let mut chord = Chord::default();
        let mut buttons: Option<(usize, Buttons)> = None;
        loop {
            MsgWaitForMultipleObjects(None, false, 2, QS_ALLINPUT);
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { DispatchMessageW(&m); }
            let p = READ.with(|r| {
                let r = &mut *r.borrow_mut();
                // Steam показывает DualSense ещё и как Xbox: настоящий главнее
                if let Some((t, p)) = &r.sony { if t.elapsed() < Duration::from_millis(700) { return p.clone() } }
                r.xb = r.slot.and_then(|i| xinput(i));
                if r.xb.is_none() {
                    r.slot = None;
                    if r.look.elapsed() > Duration::from_millis(500) { r.look = Instant::now(); r.slot = (0..4).find(|i| xinput(*i).is_some()) }
                }
                r.xb.clone().unwrap_or_default()
            });
            let mut p = p;
            p.k |= KEYS.load(Relaxed);
            p.k = chord.pass(p.k, Instant::now());
            *NOW.lock().unwrap() = Some(p.clone());
            let Some(l) = link.lock().unwrap().clone() else { buttons = None; continue };
            let mut out = l.out.lock().unwrap();
            let Some(o) = out.as_mut() else { continue };
            let id = Arc::as_ptr(&l) as usize;
            if buttons.as_ref().map(|b| b.0) != Some(id) { buttons = Some((id, Buttons::new())) }
            let idle = Pad::default();
            buttons.as_mut().unwrap().1.send(if LIVE.load(Relaxed) { &p } else { &idle }, o);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn events_like_reference() {
        let idle = Pad::default();
        let mut p = idle.clone();
        p.k = TOUCH; p.touch[0] = Some((1, 100, 200));
        let on = p.events(&idle);
        assert_eq!(on, [vec![0xd0, 1, 6, 0x40, 200], vec![0x80, 0xb1]]);
        // отпустили всё разом: сперва щелчок, затем палец
        assert_eq!(idle.events(&p), [vec![0x80, 0x91], vec![0xc0, 1, 6, 0x40, 200]]);
        let q = Pad { k: CROSS | L3, l2: 77, ..idle.clone() };
        assert_eq!(q.events(&idle), [vec![0x80, 0x88, 0xff], vec![0x80, 0xaf], vec![0x80, 0x86, 77]]);
        assert_eq!(idle.events(&q), [vec![0x80, 0x88, 0], vec![0x80, 0x8f], vec![0x80, 0x86, 0]]);
        let s = idle.state();
        assert_eq!((s[0], s[27], u16::from_le_bytes([s[1], s[2]]), u16::from_le_bytes([s[9], s[10]])), (0xa0, 1, 32767, 39321));
    }
    #[test]
    fn menu_chord() {
        let (mut c, t) = (Chord::default(), Instant::now());
        let at = |ms| t + Duration::from_millis(ms);
        assert_eq!(c.pass(SHARE, at(0)), 0);
        assert_eq!(c.pass(SHARE | OPTIONS, at(100)), 0);
        assert!(MENU.swap(false, Relaxed));
        assert_eq!((c.pass(OPTIONS, at(200)), c.pass(0, at(210)), c.pass(OPTIONS, at(300))), (0, 0, OPTIONS));
        assert_eq!((c.pass(SHARE, at(400)), c.pass(SHARE, at(560))), (0, SHARE)); // долгое Create
        c.pass(0, at(600));
        assert_eq!((c.pass(SHARE, at(700)), c.pass(0, at(750)), c.pass(0, at(900))), (0, SHARE, 0)); // короткое
        // Create + треугольник — переход на второй экран, консоль его не видит
        assert_eq!((c.pass(SHARE, at(1000)), c.pass(SHARE | TRIANGLE, at(1200)), c.pass(TRIANGLE, at(1250)), c.pass(0, at(1300)), c.pass(TRIANGLE, at(1400))), (0, 0, 0, 0, TRIANGLE));
        assert!(!MENU.swap(false, Relaxed));
    }
    #[test]
    fn dualsense_report() {
        let mut b = [0u8; 64];
        b[0] = 1; b[1..5].copy_from_slice(&[0, 128, 255, 128]); b[5] = 9; b[8] = 0x20 | 8; b[9] = 0x20; b[10] = 1;
        b[33] = 5; b[34] = 0x80; b[35] = 0x27; b[36] = 0x10; b[37] = 0x80;
        let p = sony(&b).unwrap();
        assert_eq!((p.k, p.l2, p.stick), (CROSS | OPTIONS | PS, 9, [-32768, 0, 32767, 0]));
        assert_eq!(p.touch, [Some((5, 0x780, 0x102)), None]);
    }
}
