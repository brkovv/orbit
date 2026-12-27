//! Показатели компьютера: видеокарта через NVML, процессор через Windows. Температуру процессора передаёт heat.rs.
use crate::gfx::*;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::Duration,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Direct2D::ID2D1Bitmap1,
        System::{LibraryLoader::*, Threading::GetSystemTimes},
        UI::WindowsAndMessaging::*,
    },
};

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Now {
    /// Температура и загрузка видеокарты
    pub gpu: Option<(u32, u32)>,
    /// Занятая видеопамять и вся, МБ
    pub vram: Option<(u32, u32)>,
    pub cpu: Option<u32>,
    /// Температура процессора или причина, почему её нет
    pub heat: Option<std::result::Result<u32, u32>>,
}
impl Now {
    pub fn warm(&self) -> Option<u32> {
        self.heat.and_then(|h| h.ok())
    }
}
/// С этой температуры процессора число красное
pub const HOT: u32 = 95;
type Dev = *mut std::ffi::c_void;
struct Nv {
    dev: Dev,
    temp: unsafe extern "C" fn(Dev, u32, *mut u32) -> u32,
    load: unsafe extern "C" fn(Dev, *mut [u32; 2]) -> u32,
    mem: unsafe extern "C" fn(Dev, *mut [u64; 3]) -> u32,
    end: unsafe extern "C" fn() -> u32,
}
impl Nv {
    unsafe fn open() -> Option<Self> {
        // только системная папка: библиотека с таким именем рядом с программой не подхватится
        let m = LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let f = |n: PCSTR| GetProcAddress(m, n);
        let init: unsafe extern "C" fn() -> u32 = std::mem::transmute(f(s!("nvmlInit_v2"))?);
        let get: unsafe extern "C" fn(u32, *mut Dev) -> u32 = std::mem::transmute(f(s!("nvmlDeviceGetHandleByIndex_v2"))?);
        let mut v = Self {
            dev: std::ptr::null_mut(),
            temp: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(f(s!("nvmlDeviceGetTemperature"))?),
            load: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(f(s!("nvmlDeviceGetUtilizationRates"))?),
            mem: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(f(s!("nvmlDeviceGetMemoryInfo"))?),
            end: std::mem::transmute::<unsafe extern "system" fn() -> isize, _>(f(s!("nvmlShutdown"))?),
        };
        if init() != 0 {
            return None;
        }
        if get(0, &mut v.dev) != 0 {
            (v.end)();
            return None;
        }
        Some(v)
    }
    unsafe fn read(&self, n: &mut Now) {
        let (mut t, mut u, mut m) = (0, [0u32; 2], [0u64; 3]);
        n.gpu = ((self.temp)(self.dev, 0, &mut t) == 0 && (self.load)(self.dev, &mut u) == 0).then_some((t, u[0]));
        n.vram = ((self.mem)(self.dev, &mut m) == 0).then_some(((m[2] >> 20) as u32, (m[0] >> 20) as u32));
    }
}
/// Время простоя и всё время процессора
unsafe fn ticks() -> Option<(u64, u64)> {
    let mut t = [FILETIME::default(); 3];
    let [a, b, c] = &mut t;
    GetSystemTimes(Some(a), Some(b), Some(c)).ok()?;
    let v = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    Some((v(t[0]), v(t[1]) + v(t[2])))
}
fn busy(a: (u64, u64), b: (u64, u64)) -> Option<u32> {
    let (idle, all) = (b.0.saturating_sub(a.0), b.1.saturating_sub(a.1));
    (all > 0).then(|| 100 - (idle * 100 / all).min(100) as u32)
}
/// Опрашивает раз в секунду, пока жив
pub struct Meter {
    stop: Arc<AtomicBool>,
    now: Arc<Mutex<Now>>,
}
impl Meter {
    pub fn new(warm: bool) -> Self {
        let (stop, now) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(Now::default())));
        let (s, n) = (stop.clone(), now.clone());
        std::thread::spawn(move || unsafe {
            let nv = Nv::open();
            let mut was = ticks();
            let mut heat = warm.then(crate::heat::Heat::new).flatten();
            // первое число нужно быстро, дальше достаточно раза в секунду
            let mut nap = 250;
            while !s.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(nap));
                nap = 1000;
                let mut v = Now::default();
                if let Some(d) = &nv {
                    d.read(&mut v)
                }
                let t = ticks();
                v.cpu = was.zip(t).and_then(|(a, b)| busy(a, b));
                was = t;
                v.heat = heat.as_mut().map(|h| h.read());
                *n.lock().unwrap() = v
            }
            if let Some(d) = nv {
                (d.end)();
            }
        });
        Self { stop, now }
    }
    pub fn now(&self) -> Now {
        *self.now.lock().unwrap()
    }
}
impl Drop for Meter {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed)
    }
}
/// Подписи: «FPS 118», «Видеокарта 64°  97%»…
pub fn words(n: Now, fps: u32, short: bool) -> Vec<(String, bool)> {
    let mut v = vec![];
    if fps > 0 {
        v.push((format!("FPS {fps}"), false))
    }
    if let Some((t, l)) = n.gpu {
        v.push((format!("{} {t}°  {l}%", if short { "ГП" } else { "Видеокарта" }), t >= 85))
    }
    if let Some((a, b)) = n.vram.filter(|_| !short) {
        v.push((format!("Видеопамять {:.1} из {:.0} ГБ", a as f32 / 1024., b as f32 / 1024.), a * 100 > b * 95))
    }
    if let Some(c) = n.cpu {
        let t = n.warm();
        let name = if short { "ЦП" } else { "Процессор" };
        v.push((t.map_or_else(|| format!("{name} {c}%"), |t| format!("{name} {t}°  {c}%")), t.is_some_and(|t| t >= HOT)))
    }
    v
}

/// Маленькая плашка в углу поверх игры
#[derive(Default)]
pub struct Badge {
    h: HWND,
    pic: Option<ID2D1Bitmap1>,
    was: Vec<(String, bool)>,
}
const BW: f32 = 480.;
const BH: f32 = 44.;
unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_NCHITTEST {
        return LRESULT(-1);
    }
    DefWindowProcW(h, m, w, l)
}
impl Badge {
    pub fn show(&mut self, g: &mut G, v: Vec<(String, bool)>) -> Result<()> {
        if v == self.was && self.pic.is_some() || v.is_empty() {
            return Ok(());
        }
        unsafe {
            let m = crate::multi::front().unwrap_or_default();
            let k = (m.h as f32 / H).max(0.6);
            if self.h.is_invalid() {
                let inst: HINSTANCE = GetModuleHandleW(None)?.into();
                RegisterClassW(&WNDCLASSW { hInstance: inst, lpszClassName: w!("OrbitMeter"), lpfnWndProc: Some(plain), ..Default::default() });
                self.h = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    w!("OrbitMeter"),
                    w!("Orbit — показатели"),
                    WS_POPUP,
                    (12. * k) as i32,
                    (12. * k) as i32,
                    (BW * k) as i32,
                    (BH * k) as i32,
                    None,
                    None,
                    Some(inst),
                    None,
                )?;
                // в снимки экрана плашка не попадает
                let _ = SetWindowDisplayAffinity(self.h, WDA_EXCLUDEFROMCAPTURE);
            }
            let first = self.pic.is_none();
            if first {
                self.pic = Some(g.offscreen((BW * k) as u32, (BH * k) as u32)?)
            }
            let s = self.pic.clone().unwrap();
            g.begin(&s, BW * k, BH * k, None);
            g.raw_scale(k);
            let w: f32 = v.iter().map(|x| g.width(&x.0, 18., 650) + 22.).sum();
            g.rect(r(0., 0., (w + 14.).min(BW), BH), 14., C(0x05070c, 0.72));
            let mut x = 18.;
            for (t, hot) in &v {
                x += g.text(t, x, BH / 2., 18., 650, if *hot { C(0xff6a5c, 1.) } else { WHITE }, BW, Al::L) + 22.
            }
            g.end()?;
            let (px, w, h) = g.read(&s)?;
            crate::toast::show(self.h, &px, w as i32, h as i32)?;
            if first {
                let _ = ShowWindow(self.h, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), m.x + (12. * k) as i32, m.y + (12. * k) as i32, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        self.was = v;
        Ok(())
    }
    pub fn hide(&mut self) {
        if self.pic.take().is_some() {
            self.was.clear();
            unsafe {
                let _ = ShowWindow(self.h, SW_HIDE);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn load_and_words() {
        assert_eq!(busy((100, 200), (150, 400)), Some(75));
        assert_eq!(busy((5, 5), (5, 5)), None);
        let n = Now { gpu: Some((88, 97)), vram: Some((6144, 12288)), cpu: Some(35), heat: None };
        let warm = |t| words(Now { heat: Some(t), ..n }, 0, true).pop().unwrap();
        assert_eq!((warm(Ok(47)), warm(Ok(97)), warm(Err(3))), (("ЦП 47°  35%".into(), false), ("ЦП 97°  35%".into(), true), ("ЦП 35%".into(), false)));
        let v = words(n, 118, true);
        assert_eq!(v.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["FPS 118", "ГП 88°  97%", "ЦП 35%"]);
        assert!(v[1].1 && words(Now::default(), 0, false).is_empty());
    }
    #[test]
    #[ignore]
    fn real_meter() {
        let m = Meter::new(false);
        std::thread::sleep(Duration::from_millis(1600));
        println!("{:?}", m.now())
    }
}
