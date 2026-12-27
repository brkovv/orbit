//! Отдача геймпада: вибрация, тонкая вибрация DualSense и упругие курки.
//! Консоль присылает её вместе с игрой. DualSense получает всё, геймпад Xbox — только вибрацию.
//! Если DualSense подключён прямо к PS5, на компьютере его нет, и здесь ничего не происходит.
use crate::sound::Ring;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::XboxController::*;

pub enum Job {
    /// Обычная вибрация: сильный и слабый моторы.
    Rumble(u8, u8),
    /// Правый и левый курок: вид действия и его настройки.
    Triggers([u8; 11], [u8; 11]),
    /// Сила вибрации и курков, выбранная в настройках самой консоли.
    Power(u8, u8),
    /// Тонкая вибрация: 3000 отсчётов в секунду, левая и правая сторона.
    Wave(Vec<[i16; 2]>),
    /// Всё вернуть в покой.
    Rest(Option<SyncSender<()>>),
}
/// Сила из настроек программы: 0 — выключена, 2 — как задумано игрой.
pub static SHAKE: AtomicU32 = AtomicU32::new(2);
pub static TRIGGERS: AtomicBool = AtomicBool::new(true);
/// Подключённый к компьютеру DualSense: путь и по Bluetooth ли он. Заполняет чтение геймпада.
pub static PAD: Mutex<Option<(String, bool)>> = Mutex::new(None);
/// Когда с него последний раз приходили кнопки (мс от запуска).
static SEEN: AtomicU32 = AtomicU32::new(0);
static TX: OnceLock<Sender<Job>> = OnceLock::new();
#[cfg(any(test, feature = "mock"))]
pub static HEARD: Mutex<Vec<String>> = Mutex::new(vec![]);

fn clock() -> u32 { static T: OnceLock<Instant> = OnceLock::new(); T.get_or_init(Instant::now).elapsed().as_millis() as u32 + 1 }
pub fn alive() { SEEN.store(clock(), Relaxed) }
fn sony_here() -> bool { let s = SEEN.load(Relaxed); s != 0 && clock().wrapping_sub(s) < 1500 }

pub fn send(j: Job) {
    #[cfg(any(test, feature = "mock"))]
    { let t = match &j { Job::Rumble(a, b) => format!("вибрация {a} {b}"), Job::Triggers(r, l) => format!("курки {:?} {:?}", &r[..4], &l[..4]), Job::Power(a, b) => format!("сила {a} {b}"), Job::Wave(w) => format!("волна {} {:?}", w.len(), w[0]), Job::Rest(_) => "покой".into() };
      let mut h = HEARD.lock().unwrap(); if h.len() < 4000 { h.push(t) } }
    if let Some(t) = TX.get() { let _ = t.send(j); }
}
/// Успокоить геймпад и дождаться этого: перед закрытием программы.
pub fn rest() { let (t, r) = sync_channel(1); send(Job::Rest(Some(t))); if TX.get().is_some() { let _ = r.recv_timeout(Duration::from_millis(250)); } }

/// Разбор служебных сообщений потока. 7 — вибрация, 9 — настройки геймпада, 11 — курки.
pub fn message(kind: u8, b: &[u8]) -> Option<Job> {
    match kind {
        7 if b.len() >= 3 => Some(Job::Rumble(b[1], b[2])),
        9 if b.len() == 0x19 => Some(Job::Power(b[20], b[21])),
        9 if b.len() == 0x11 => Some(Job::Power(b[12], b[13])),
        11 if b.len() >= 25 => {
            let side = |k: u8, d: &[u8]| { let mut o = [0u8; 11]; o[0] = k; o[1..].copy_from_slice(d); o };
            Some(Job::Triggers(side(b[2], &b[15..25]), side(b[1], &b[5..15])))
        }
        _ => None,
    }
}
pub fn wave(b: &[u8]) -> Job { Job::Wave(b.chunks_exact(4).map(|c| [i16::from_le_bytes([c[0], c[1]]), i16::from_le_bytes([c[2], c[3]])]).collect()) }

fn crc(d: &[u8]) -> u32 { !d.iter().fold(!0u32, |c, b| (0..8).fold(c ^ *b as u32, |c, _| if c & 1 != 0 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 })) }
/// Что должно быть на геймпаде сейчас. None — этого не касаемся.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Want { motors: Option<[u8; 2]>, triggers: Option<([u8; 11], [u8; 11])>, power: u8 }
const LOOSE: [u8; 11] = [5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
fn report(w: &Want, bt: bool, seq: u8) -> Vec<u8> {
    let (mut b, at) = if bt { (vec![0u8; 79], 4) } else { (vec![0u8; 48], 1) };
    if bt { b[..4].copy_from_slice(&[0xa2, 0x31, seq << 4, 0x10]) } else { b[0] = 2 }
    let c = &mut b[at..];
    // без этих двух битов геймпад слушает тонкую вибрацию из звукового канала
    if let Some([strong, weak]) = w.motors { c[0] |= 3; c[2] = weak; c[3] = strong }
    if let Some((r, l)) = &w.triggers { c[0] |= 0xc; c[1] |= 0x40; c[10..21].copy_from_slice(r); c[21..32].copy_from_slice(l); c[36] = w.power }
    if bt { let s = crc(&b[..75]); b[75..].copy_from_slice(&s.to_le_bytes()); b.remove(0); }
    b
}
/// Ослабление в понятиях геймпада по выбору на консоли: 0 — выключено, 1 — сильно, 2 — средне, 3 — слабо.
fn weaker(shake: u8, trig: u8) -> u8 { [0xf, 0, 2, 3][shake.min(3) as usize] | [0xf0, 0, 0x60, 0x90][trig.min(3) as usize] }

struct Core { rumble: [u8; 2], trig: Option<([u8; 11], [u8; 11])>, power: (u8, u8), wave: [f32; 2], felt: Instant }
impl Core {
    fn new() -> Core { Core { rumble: [0; 2], trig: None, power: (1, 1), wave: [0.0; 2], felt: Instant::now() } }
    fn take(&mut self, j: &Job) {
        match j {
            Job::Rumble(l, r) => self.rumble = [*l, *r],
            Job::Triggers(r, l) => self.trig = Some((*r, *l)),
            Job::Power(a, b) => self.power = (*a, *b),
            Job::Wave(w) if !w.is_empty() => {
                // без звукового канала (Bluetooth, Xbox) волну превращаем в силу моторов
                for s in 0..2 {
                    let m = w.iter().map(|v| (v[s] as f32).abs()).sum::<f32>() / w.len() as f32 * 2.0 / 257.0;
                    let m = if m < 0.6 { 0.0 } else { m.max(2.0) };
                    self.wave[s] = m.max(self.wave[s] * 0.6);
                }
                self.felt = Instant::now();
            }
            Job::Wave(_) => {}
            Job::Rest(_) => *self = Core::new(),
        }
    }
    fn gain(shake: u32) -> f32 { [0.0, 0.5, 1.0, 1.6][shake.min(3) as usize] }
    /// Моторы сейчас; fine — волна уходит в звуковой канал и моторам не нужна.
    fn motors(&self, shake: u32, fine: bool) -> [u8; 2] {
        let wave = if fine || self.power.0 == 0 || self.felt.elapsed() > Duration::from_millis(120) { [0.0; 2] } else { self.wave };
        std::array::from_fn(|i| ((self.rumble[i] as f32).max(wave[i]) * Core::gain(shake)).min(255.0) as u8)
    }
    fn want(&self, live: bool, shake: u32, triggers: bool, fine: bool) -> Want {
        let m = if live { self.motors(shake, fine) } else { [0; 2] };
        let t = self.trig.map(|t| if live && triggers && self.power.1 != 0 { t } else { (LOOSE, LOOSE) });
        Want { motors: (m != [0; 2]).then_some(m), triggers: t, power: if t.is_some() { weaker(self.power.0, self.power.1) } else { 0 } }
    }
}

struct Wire { seq: u8, file: Option<(String, std::fs::File)>, last: Want, back: Instant }
impl Wire {
    fn put(&mut self, w: Want) {
        // геймпад пропал: когда вернётся, отправим всё заново
        if !sony_here() { self.file = None; self.last = Want::default(); return }
        if w == self.last { return }
        let Some((path, bt)) = PAD.lock().unwrap().clone() else { return };
        if self.file.as_ref().is_none_or(|f| f.0 != path) {
            if self.back.elapsed() < Duration::from_millis(500) { return }
            self.back = Instant::now();
            let f = std::fs::OpenOptions::new().write(true).open(&path);
            crate::journal::note(match &f { Ok(_) => format!("DualSense: вибрация и курки по {}", if bt { "Bluetooth" } else { "проводу" }), Err(e) => format!("DualSense не открылся для вибрации: {e}") });
            self.file = f.ok().map(|f| (path, f));
        }
        let Some((_, f)) = &mut self.file else { return };
        let mut all = vec![w];
        // моторы останавливаем явным нулём и только потом отдаём геймпад тонкой вибрации
        if w.motors.is_none() && self.last.motors.is_some() { all.insert(0, Want { motors: Some([0; 2]), ..w }) }
        for w in all { self.seq = (self.seq + 1) & 15; if let Err(e) = f.write_all(&report(&w, bt, self.seq)) { crate::journal::note(format!("DualSense не принял вибрацию: {e}")); self.file = None; return } }
        self.last = w;
    }
}

/// live — окно впереди, меню закрыто: иначе геймпад должен молчать.
pub fn start(live: &'static AtomicBool) {
    let (tx, rx) = channel();
    if TX.set(tx).is_err() { return }
    let fine: Arc<Fine> = Arc::new(Fine { ring: Mutex::new(Ring::new()), on: AtomicBool::new(false), near: AtomicU32::new(0) });
    { let f = fine.clone(); std::thread::spawn(move || f.run()); }
    std::thread::spawn(move || run(rx, live, fine));
}
fn run(rx: Receiver<Job>, live: &AtomicBool, fine: Arc<Fine>) {
    let (mut c, mut w) = (Core::new(), Wire { seq: 0, file: None, last: Want::default(), back: Instant::now() - Duration::from_secs(1) });
    let (mut xb, mut up) = ([0u8; 2], Upsample::default());
    loop {
        let busy = w.last.motors.is_some() || xb != [0; 2] || c.trig.is_some();
        let mut done = vec![];
        match rx.recv_timeout(Duration::from_millis(if busy { 15 } else { 200 })) {
            Ok(j) => { let mut j = Some(j); while let Some(x) = j.take() {
                c.take(&x);
                match x {
                    Job::Wave(v) => {
                        fine.near.store(clock(), Relaxed);
                        let k = if live.load(Relaxed) && c.power.0 != 0 { Core::gain(SHAKE.load(Relaxed)) * [1.0, 1.0, 0.6, 0.35][c.power.0.min(3) as usize] } else { 0.0 };
                        if fine.on.load(Relaxed) { fine.ring.lock().unwrap().put(&up.run(&v, k), 2) }
                    }
                    Job::Rest(t) => done.extend(t),
                    _ => {}
                }
                j = rx.try_recv().ok();
            } }
            Err(RecvTimeoutError::Timeout) => {}
            Err(_) => return,
        }
        let (on, shake) = (live.load(Relaxed), SHAKE.load(Relaxed));
        let sony = sony_here();
        w.put(c.want(on, shake, TRIGGERS.load(Relaxed), fine.on.load(Relaxed)));
        // Steam показывает DualSense ещё и как Xbox: двойной вибрации не нужно
        let m = if on && !sony { c.motors(shake, false) } else { [0; 2] };
        if m != xb { xb = m; for i in 0..4 { unsafe { XInputSetState(i, &XINPUT_VIBRATION { wLeftMotorSpeed: m[0] as u16 * 257, wRightMotorSpeed: m[1] as u16 * 257 }); } } }
        for t in done { let _ = t.send(()); }
    }
}
/// 3000 → 48000 отсчётов в секунду, плавно между точками.
#[derive(Default)]
struct Upsample { last: [f32; 2] }
impl Upsample {
    fn run(&mut self, v: &[[i16; 2]], k: f32) -> Vec<f32> {
        let mut o = Vec::with_capacity(v.len() * 32);
        for s in v {
            let to = s.map(|x| (x as f32 / 32768.0 * k).clamp(-1.0, 1.0));
            for i in 1..=16 { let t = i as f32 / 16.0; for n in 0..2 { o.push(self.last[n] + (to[n] - self.last[n]) * t) } }
            self.last = to;
        }
        o
    }
}

/// Тонкая вибрация по проводу: у DualSense это третий и четвёртый каналы его звукового устройства.
struct Fine { ring: Mutex<Ring>, on: AtomicBool, near: AtomicU32 }
impl Fine {
    fn run(&self) { unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut task = 0;
        let _ = AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task);
        loop {
            std::thread::sleep(Duration::from_millis(500));
            let wired = PAD.lock().unwrap().as_ref().is_some_and(|p| !p.1) && sony_here();
            if wired && self.wanted() { let _ = self.play(); self.on.store(false, Relaxed); std::thread::sleep(Duration::from_secs(2)); }
        }
    } }
    /// Игра присылала волну недавно: иначе звуковое устройство геймпада не держим.
    fn wanted(&self) -> bool { let n = self.near.load(Relaxed); n != 0 && clock().wrapping_sub(n) < 10_000 }
    unsafe fn play(&self) -> Result<()> {
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let all = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let key = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
        let dev = (0..all.GetCount()?).filter_map(|i| all.Item(i).ok()).find(|d| {
            d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&key)).is_ok_and(|v| { let n = v.to_string(); n.contains("DualSense") || n.contains("Wireless Controller") })
        }).ok_or(Error::from(E_NOTIMPL))?;
        let c: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let (rate, ch, bits) = ((*f).nSamplesPerSec, (*f).nChannels as usize, (*f).wBitsPerSample);
        let r = if rate == 48000 && ch >= 4 && bits == 32 { c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK, 200_000, 0, f, None) } else { Err(E_NOTIMPL.into()) };
        CoTaskMemFree(Some(f as _));
        r?;
        let ev = CreateEventW(None, false, false, None)?;
        c.SetEventHandle(ev)?;
        let r: IAudioRenderClient = c.GetService()?;
        let size = c.GetBufferSize()?;
        c.Start()?;
        *self.ring.lock().unwrap() = Ring::new();
        self.on.store(true, Relaxed);
        crate::journal::note("тонкая вибрация DualSense включена");
        let mut buf = vec![];
        let end = loop {
            WaitForSingleObject(ev, 200);
            if !sony_here() || !self.wanted() { break Ok(()) }
            let n = match c.GetCurrentPadding() { Ok(p) => size - p, Err(e) => break Err(e) };
            if n == 0 { continue }
            buf.resize(n as usize, [0.0f32; 2]);
            self.ring.lock().unwrap().take(&mut buf);
            let p = match r.GetBuffer(n) { Ok(p) => p as *mut f32, Err(e) => break Err(e) };
            for (o, s) in std::slice::from_raw_parts_mut(p, n as usize * ch).chunks_exact_mut(ch).zip(&buf) { o.fill(0.0); o[2] = s[0]; o[3] = s[1] }
            if let Err(e) = r.ReleaseBuffer(n, 0) { break Err(e) }
        };
        let _ = c.Stop();
        let _ = CloseHandle(ev);
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn messages() {
        let mut b = vec![0u8; 25];
        (b[1], b[2]) = (0x21, 0x26);
        for i in 0..20 { b[5 + i] = i as u8 + 1 }
        let Some(Job::Triggers(r, l)) = message(11, &b) else { panic!() };
        assert_eq!((r, l), ([0x26, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20], [0x21, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]));
        assert!(matches!(message(7, &[0, 9, 8]), Some(Job::Rumble(9, 8))) && message(7, &[0, 9]).is_none() && message(11, &b[..24]).is_none());
        let mut p = vec![0u8; 0x19]; (p[20], p[21]) = (3, 2);
        assert!(matches!(message(9, &p), Some(Job::Power(3, 2))));
    }
    #[test]
    fn reports() {
        let (r, l) = ([0x26, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10], [0x21, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9]);
        let w = Want { motors: Some([200, 50]), triggers: Some((r, l)), power: 0x63 };
        let u = report(&w, false, 0);
        assert_eq!((u.len(), &u[..5], &u[11..22], &u[22..33], u[37]), (48, &[2u8, 0xf, 0x40, 50, 200][..], &r[..], &l[..], 0x63));
        let b = report(&w, true, 3);
        assert_eq!((b.len(), &b[..7]), (78, &[0x31u8, 0x30, 0x10, 0xf, 0x40, 50, 200][..]));
        let mut s = vec![0xa2]; s.extend_from_slice(&b[..74]);
        assert_eq!(b[74..], crc(&s).to_le_bytes());
        // ничего не нужно — ничего и не трогаем
        assert!(report(&Want::default(), false, 0)[1..].iter().all(|v| *v == 0));
    }
    #[test]
    fn quiet_when_needed() {
        let mut c = Core::new();
        assert_eq!(c.want(true, 2, true, false), Want::default());
        c.take(&Job::Rumble(100, 40));
        c.take(&Job::Triggers([0x21; 11], [0x26; 11]));
        let on = c.want(true, 2, true, true);
        assert_eq!((on.motors, on.triggers, on.power), (Some([100, 40]), Some(([0x21; 11], [0x26; 11])), 0));
        // меню открыто, вибрация выключена, курки выключены
        assert_eq!(c.want(false, 2, true, true), Want { motors: None, triggers: Some((LOOSE, LOOSE)), power: 0 });
        assert_eq!((c.want(true, 0, true, true).motors, c.want(true, 2, false, true).triggers), (None, Some((LOOSE, LOOSE))));
        assert_eq!(c.want(true, 3, true, true).motors, Some([160, 64]));
        // на консоли выбрано «выключено» для курков
        c.take(&Job::Power(1, 0));
        assert_eq!(c.want(true, 2, true, true).triggers, Some((LOOSE, LOOSE)));
        c.take(&Job::Rest(None));
        assert_eq!(c.want(true, 2, true, true), Want::default());
        // тонкая вибрация без звукового канала идёт в моторы
        c.take(&Job::Wave(vec![[8000, -200]; 30]));
        let m = c.want(true, 2, true, false).motors.unwrap();
        assert!((55..70).contains(&m[0]) && (1..5).contains(&m[1]), "{m:?}");
        assert_eq!(c.want(true, 2, true, true).motors, None);
    }
    #[test]
    fn smooth_wave() {
        let mut u = Upsample::default();
        let o = u.run(&[[16384, 0], [16384, -16384]], 1.0);
        assert_eq!((o.len(), o[30], o[62], o[63]), (64, 0.5, 0.5, -0.5));
        assert!(o.chunks(2).collect::<Vec<_>>().windows(2).all(|w| (w[1][0] - w[0][0]).abs() < 0.05));
    }
}
