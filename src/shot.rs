//! Снимки экрана игры: по кнопке и временный последний кадр для «Продолжить».
use crate::{
    catalog::{dir, files},
    load::save_jpg,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering::Relaxed},
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, *},
            Gdi::*,
        },
        System::Com::*,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

#[link(name = "winmm", kind = "raw-dylib")]
extern "system" {
    fn timeBeginPeriod(ms: u32) -> u32;
    fn timeEndPeriod(ms: u32) -> u32;
}
/// Точки BGRA, ширина, высота
pub type Px = (Vec<u8>, u32, u32);

/// Копия экрана через видеокарту: так видны и игры, которые обычный снимок показывает чёрными
struct Eye {
    d: ID3D11Device,
    c: ID3D11DeviceContext,
    out: IDXGIOutput1,
    at: RECT,
    mon: isize,
    /// Открыт всё время, пока считаются кадры: второй раз Windows его не даст
    dup: Option<IDXGIOutputDuplication>,
    frames: u32,
    /// Последний кадр: пока идёт запись, снимки берутся отсюда
    keep: Option<ID3D11Texture2D>,
}
impl Eye {
    unsafe fn open(mon: HMONITOR) -> Result<Self> {
        let f: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut a = 0;
        while let Ok(ad) = f.EnumAdapters1(a) {
            a += 1;
            let mut o = 0;
            while let Ok(out) = ad.EnumOutputs(o) {
                o += 1;
                let i = out.GetDesc()?;
                if i.Monitor != mon {
                    continue;
                }
                let (mut d, mut c) = (None, None);
                D3D11CreateDevice(&ad, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, Some(&mut c))?;
                let (Some(d), Some(c)) = (d, c) else { return Err(E_FAIL.into()) };
                return Ok(Self { d, c, out: out.cast()?, at: i.DesktopCoordinates, mon: mon.0 as isize, dup: None, frames: 0, keep: None });
            }
        }
        Err(E_FAIL.into())
    }
    /// Забирает свежий кадр в свою текстуру; если нового нет, остаётся прежний
    unsafe fn pull(&mut self) -> Result<()> {
        if self.dup.is_none() {
            self.dup = Some(self.out.DuplicateOutput(&self.d)?)
        }
        let dup = self.dup.clone().unwrap();
        let (mut i, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
        match dup.AcquireNextFrame(0, &mut i, &mut res) {
            Ok(()) => {}
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(()),
            Err(e) => return Err(e),
        }
        let got = res.ok_or(Error::from(E_FAIL)).and_then(|r| {
            let t: ID3D11Texture2D = r.cast()?;
            let mut d = D3D11_TEXTURE2D_DESC::default();
            t.GetDesc(&mut d);
            if self.keep.is_none() {
                (d.Usage, d.BindFlags, d.MiscFlags, d.CPUAccessFlags) = (D3D11_USAGE_DEFAULT, (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32, 0, 0);
                self.d.CreateTexture2D(&d, None, Some(&mut self.keep))?;
            }
            self.c.CopyResource(self.keep.as_ref().ok_or(Error::from(E_FAIL))?, &t);
            Ok(())
        });
        dup.ReleaseFrame()?;
        self.frames += i.AccumulatedFrames;
        got
    }
    unsafe fn size(&self) -> Option<(u32, u32)> {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        self.keep.as_ref()?.GetDesc(&mut d);
        Some((d.Width, d.Height))
    }
    /// Сколько кадров показано с прошлого вызова
    unsafe fn count(&mut self) -> Result<u32> {
        if self.dup.is_none() {
            self.dup = Some(self.out.DuplicateOutput(&self.d)?)
        }
        let dup = self.dup.as_ref().unwrap();
        let (mut i, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
        match dup.AcquireNextFrame(0, &mut i, &mut res) {
            Ok(()) => {
                dup.ReleaseFrame()?;
                self.frames += i.AccumulatedFrames
            }
            Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => {}
            Err(e) => return Err(e),
        }
        Ok(std::mem::take(&mut self.frames))
    }
    unsafe fn frame(&mut self) -> Result<Px> {
        if self.keep.is_some() {
            self.pull()?;
            return self.read(self.keep.as_ref().unwrap());
        }
        let dup = match &self.dup {
            Some(d) => d.clone(),
            None => self.out.DuplicateOutput(&self.d)?,
        };
        let mut best = None;
        // первый кадр бывает пустым: ждём настоящий, но недолго
        for n in 0..4 {
            let (mut i, mut res) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match dup.AcquireNextFrame(if n == 0 { 300 } else { 60 }, &mut i, &mut res) {
                Ok(()) => {}
                Err(_) if best.is_some() => break,
                Err(e) => return Err(e),
            }
            let px = res.ok_or(Error::from(E_FAIL)).and_then(|r| self.read(&r.cast()?));
            dup.ReleaseFrame()?;
            self.frames += i.AccumulatedFrames;
            best = Some(px?);
            if i.LastPresentTime != 0 {
                break;
            }
        }
        best.ok_or(E_FAIL.into())
    }
    unsafe fn read(&self, t: &ID3D11Texture2D) -> Result<Px> {
        let mut i = D3D11_TEXTURE2D_DESC::default();
        t.GetDesc(&mut i);
        if i.Format != DXGI_FORMAT_B8G8R8A8_UNORM {
            return Err(E_FAIL.into());
        }
        (i.Usage, i.BindFlags, i.MiscFlags) = (D3D11_USAGE_STAGING, 0, 0);
        i.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        let mut s = None;
        self.d.CreateTexture2D(&i, None, Some(&mut s))?;
        let s = s.ok_or(Error::from(E_FAIL))?;
        self.c.CopyResource(&s, t);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        self.c.Map(&s, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let line = i.Width as usize * 4;
        let mut px = Vec::with_capacity(line * i.Height as usize);
        for y in 0..i.Height as usize {
            px.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), line))
        }
        self.c.Unmap(&s, 0);
        Ok((px, i.Width, i.Height))
    }
}
/// Вырезает окно из снимка всего экрана
fn crop(p: Px, x: i32, y: i32, w: i32, h: i32) -> Option<Px> {
    let (x0, y0) = (x.max(0), y.max(0));
    let (x1, y1) = ((x + w).min(p.1 as i32), (y + h).min(p.2 as i32));
    if x1 - x0 < 64 || y1 - y0 < 64 {
        return None;
    }
    if (x0, y0, x1, y1) == (0, 0, p.1 as i32, p.2 as i32) {
        return Some(p);
    }
    let mut out = Vec::with_capacity(((x1 - x0) * (y1 - y0) * 4) as usize);
    for y in y0..y1 {
        let a = (y as usize * p.1 as usize + x0 as usize) * 4;
        out.extend_from_slice(&p.0[a..a + (x1 - x0) as usize * 4])
    }
    Some((out, (x1 - x0) as u32, (y1 - y0) as u32))
}
/// Чёрный экран загрузки сохранять незачем
fn dark(p: &Px) -> bool {
    let (mut sum, mut n) = (0u64, 0u64);
    for c in p.0.chunks_exact(4).step_by(97) {
        sum += c[0] as u64 + c[1] as u64 + c[2] as u64;
        n += 3
    }
    sum < n * 4
}
/// Уменьшает в целое число раз усреднением
fn shrink(p: Px, max: u32) -> Px {
    let k = p.1.div_ceil(max).max(1) as usize;
    if k == 1 {
        return p;
    }
    let (w, h) = (p.1 as usize / k, p.2 as usize / k);
    let mut out = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            for c in 0..4 {
                let mut s = 0usize;
                for dy in 0..k {
                    for dx in 0..k {
                        s += p.0[((y * k + dy) * p.1 as usize + x * k + dx) * 4 + c] as usize
                    }
                }
                out.push((s / (k * k)) as u8)
            }
        }
    }
    (out, w as u32, h as u32)
}
unsafe fn grab(eye: &mut Option<Eye>, h: HWND) -> Option<Px> {
    let mon = MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY);
    if eye.as_ref().is_none_or(|e| e.mon != mon.0 as isize) {
        *eye = Eye::open(mon).ok()
    }
    let e = eye.as_mut()?;
    let got = e.frame();
    let at = e.at;
    let Ok(px) = got else {
        // экран сменил режим: в следующий раз откроем заново
        *eye = None;
        return None;
    };
    let (mut c, mut p) = (RECT::default(), POINT::default());
    GetClientRect(h, &mut c).ok()?;
    let _ = ClientToScreen(h, &mut p);
    crop(px, p.x - at.left, p.y - at.top, c.right, c.bottom)
}

enum Job {
    /// Временный кадр игры с таким номером в библиотеке
    Last(isize, String),
    /// Снимок по кнопке: окно, название игры
    Save(isize, String),
    /// Считать кадры на экране этого окна
    Count(isize),
    /// Приготовиться заранее, чтобы первый снимок не задерживал панель
    Warm(isize),
    /// Запись: окно игры и частота, 0 — выключить
    Tape(isize, u32),
    /// Пауза записи: открыта панель
    Hold(bool),
    /// Сохранить последние 30 секунд: название игры
    Keep(String),
    /// Игра закончилась: видеокарту можно отпустить
    Rest,
}
pub struct Cam {
    tx: Sender<Job>,
    taken: Receiver<()>,
    /// Готовые снимки по кнопке, None — не получилось
    pub done: Receiver<Option<PathBuf>>,
    /// Готовые видео
    pub films: Receiver<Option<PathBuf>>,
    fps: Arc<AtomicU32>,
}
impl Cam {
    pub fn new() -> Self {
        let (tx, rx) = channel();
        let (seen, taken) = channel();
        let (say, done) = channel();
        let (roll, films) = channel();
        let fps = Arc::new(AtomicU32::new(0));
        let out = fps.clone();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let mut eye: Option<Eye> = None;
            // окно, на экране которого считаются кадры, и начало отсчёта
            let (mut over, mut from) = (0isize, Instant::now());
            // запись: окно, кадров в секунду, пауза, когда нужен следующий кадр и сколько раз подряд не вышло
            let (mut tape, mut rate, mut hold, mut next, mut bad) = (0isize, 0u32, false, Instant::now(), 0);
            let mut rec: Option<crate::rec::Rec> = None;
            loop {
                if tape != 0 && !hold && bad < 5 {
                    let now = Instant::now();
                    if now >= next {
                        next = (next + Duration::from_nanos(1_000_000_000 / rate.max(1) as u64)).max(now);
                        let mon = MonitorFromWindow(HWND(tape as _), MONITOR_DEFAULTTOPRIMARY);
                        if eye.as_ref().is_none_or(|e| e.mon != mon.0 as isize) {
                            rec = None;
                            eye = Eye::open(mon).ok()
                        }
                        let ok = eye.as_mut().map(|e| -> Result<()> {
                            e.pull()?;
                            let Some((w, h)) = e.size() else { return Ok(()) };
                            if rec.as_ref().is_none_or(|r| !r.fits(w, h, rate)) {
                                rec = None;
                                rec = Some(crate::rec::Rec::new(&e.d, &e.c, w, h, rate)?)
                            }
                            rec.as_mut().unwrap().frame(e.keep.as_ref().unwrap())
                        });
                        #[cfg(test)]
                        if let Some(Err(e)) = &ok {
                            println!("запись: {e:?}")
                        }
                        if matches!(ok, Some(Ok(()))) {
                            bad = 0
                        } else {
                            // экран сменил режим: через секунду пробуем заново
                            bad += 1;
                            rec = None;
                            eye = None;
                            next = Instant::now() + Duration::from_secs(1)
                        }
                    }
                }
                let live = tape != 0 && !hold && bad < 5;
                let j = if live {
                    let mut left = next.saturating_duration_since(Instant::now());
                    if over != 0 {
                        left = left.min(Duration::from_secs(1).saturating_sub(from.elapsed()))
                    }
                    rx.recv_timeout(left)
                } else if over == 0 {
                    rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
                } else {
                    rx.recv_timeout(Duration::from_secs(1).saturating_sub(from.elapsed()))
                };
                match j {
                    Ok(Job::Last(h, id)) => {
                        let px = grab(&mut eye, HWND(h as _));
                        let _ = seen.send(());
                        if let Some(p) = px.filter(|p| !dark(p)) {
                            put_last(&id, shrink(p, 1280))
                        }
                    }
                    Ok(Job::Save(h, game)) => {
                        let ok = grab(&mut eye, HWND(h as _)).and_then(|p| {
                            let to = fresh(&folder(&game)?, "jpg")?;
                            save_jpg(&to, &p.0, p.1, p.2).ok()?;
                            Some(to)
                        });
                        let _ = say.send(ok);
                    }
                    Ok(Job::Count(h)) => {
                        if h == 0 {
                            if let Some(e) = eye.as_mut().filter(|_| tape == 0) {
                                e.dup = None
                            }
                        }
                        out.store(0, Relaxed);
                        (over, from) = (h, Instant::now())
                    }
                    Ok(Job::Warm(h)) => {
                        let mon = MonitorFromWindow(HWND(h as _), MONITOR_DEFAULTTOPRIMARY);
                        if eye.as_ref().is_none_or(|e| e.mon != mon.0 as isize) {
                            eye = Eye::open(mon).ok()
                        }
                    }
                    Ok(Job::Tape(h, f)) => {
                        (tape, rate, hold, bad) = (h, f, false, 0);
                        next = Instant::now();
                        // точность ожидания 1 мс нужна только во время записи
                        if h != 0 { timeBeginPeriod(1) } else { timeEndPeriod(1) };
                        if h == 0 {
                            rec = None;
                            if let Some(e) = &mut eye {
                                e.keep = None
                            }
                        }
                    }
                    Ok(Job::Hold(v)) => {
                        hold = v;
                        next = Instant::now();
                        if let Some(r) = rec.as_mut().filter(|_| v) {
                            r.hold()
                        }
                    }
                    Ok(Job::Keep(game)) => {
                        let to = folder(&game).and_then(|d| fresh(&d, "mp4"));
                        match (rec.as_mut(), to) {
                            (Some(r), Some(to)) => {
                                let roll = roll.clone();
                                r.save(to, move |p| {
                                    let _ = roll.send(p);
                                })
                            }
                            _ => {
                                let _ = roll.send(None);
                            }
                        }
                    }
                    Ok(Job::Rest) => {
                        if tape != 0 {
                            timeEndPeriod(1);
                        }
                        (tape, rec) = (0, None);
                        eye = None;
                        over = 0;
                        out.store(0, Relaxed)
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(RecvTimeoutError::Timeout) if over == 0 || from.elapsed().as_millis() < 990 => {}
                    Err(RecvTimeoutError::Timeout) => {
                        let mon = MonitorFromWindow(HWND(over as _), MONITOR_DEFAULTTOPRIMARY);
                        let fresh = eye.as_ref().is_none_or(|e| e.mon != mon.0 as isize || e.dup.is_none());
                        if eye.as_ref().is_none_or(|e| e.mon != mon.0 as isize) {
                            eye = Eye::open(mon).ok()
                        }
                        let n = eye.as_mut().map(|e| e.count());
                        let s = from.elapsed().as_secs_f32();
                        from = Instant::now();
                        match n {
                            Some(Ok(n)) if !fresh => out.store((n as f32 / s).round() as u32, Relaxed),
                            Some(Ok(_)) => {}
                            _ => {
                                eye = None;
                                out.store(0, Relaxed)
                            }
                        }
                    }
                }
            }
        });
        Self { tx, taken, done, films, fps }
    }
    /// Запоминает кадр игры. wait — подождать, пока он снят, чтобы в него не попала панель.
    pub fn last(&self, h: isize, id: &str, wait: bool) {
        while self.taken.try_recv().is_ok() {}
        let _ = self.tx.send(Job::Last(h, id.into()));
        if wait {
            let _ = self.taken.recv_timeout(Duration::from_millis(150));
        }
    }
    pub fn warm(&self, h: isize) {
        let _ = self.tx.send(Job::Warm(h));
    }
    /// Запись последних 30 секунд: окно игры и частота; 0 — выключить
    pub fn tape(&self, h: isize, fps: u32) {
        let _ = self.tx.send(Job::Tape(h, fps));
    }
    pub fn hold(&self, on: bool) {
        let _ = self.tx.send(Job::Hold(on));
    }
    pub fn film(&self, game: &str) {
        let _ = self.tx.send(Job::Keep(game.into()));
    }
    pub fn save(&self, h: isize, game: &str) {
        let _ = self.tx.send(Job::Save(h, game.into()));
    }
    /// Начинает считать кадры; 0 — перестать
    pub fn count(&self, h: isize) {
        let _ = self.tx.send(Job::Count(h));
    }
    /// Кадров в секунду на экране, 0 — ещё неизвестно
    pub fn fps(&self) -> u32 {
        self.fps.load(Relaxed)
    }
    pub fn rest(&self) {
        let _ = self.tx.send(Job::Rest);
    }
}

// ---------- последний кадр: всегда не больше одного файла ----------
fn put_last(id: &str, p: Px) {
    let d = dir();
    let _ = fs::create_dir_all(&d);
    let tmp = d.join("last.part");
    if save_jpg(&tmp, &p.0, p.1, p.2).is_ok() && fs::rename(&tmp, d.join("last.jpg")).is_ok() {
        let _ = fs::write(d.join("last.txt"), id);
    }
}
/// Чей это кадр и где он лежит
pub fn last() -> Option<(String, PathBuf)> {
    let p = dir().join("last.jpg");
    p.is_file().then(|| Some((fs::read_to_string(dir().join("last.txt")).ok()?, p))).flatten()
}
/// Зашли в игру: прошлый кадр больше не нужен
pub fn forget() {
    for n in ["last.jpg", "last.txt", "last.part"] {
        let _ = fs::remove_file(dir().join(n));
    }
}

// ---------- снимки по кнопке ----------
/// Имя папки из названия игры: без знаков, которые Windows не допускает
fn clean(name: &str) -> String {
    let s: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s: String = s.chars().take(80).collect();
    let s = s.trim_matches(['.', ' ']);
    if s.is_empty() { "Без названия".into() } else { s.into() }
}
/// «Изображения\Orbit\<игра>»
pub fn folder(game: &str) -> Option<PathBuf> {
    let root = match std::env::var_os("ORBIT_PICS") {
        Some(p) => PathBuf::from(p),
        None => unsafe {
            let p = SHGetKnownFolderPath(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0.cast()));
            PathBuf::from(s?)
        },
    };
    Some(root.join("Orbit").join(clean(game)))
}
fn fresh(d: &Path, ext: &str) -> Option<PathBuf> {
    fs::create_dir_all(d).ok()?;
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let s = format!("{}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    (0..100).map(|n| d.join(if n == 0 { format!("{s}.{ext}") } else { format!("{s} ({n}).{ext}") })).find(|p| !p.exists())
}
/// Снимки игры, новые первыми
pub fn of(game: &str) -> Vec<PathBuf> {
    let mut v: Vec<_> = folder(game).map(|d| files(&d, 0)).unwrap_or_default();
    v.retain(|p| p.extension().is_some_and(|e| e == "jpg"));
    v.sort();
    v.reverse();
    v.truncate(60);
    v
}
/// Снят ли этот снимок Orbit: чужие файлы не удаляем
pub fn ours(p: &Path, game: &str) -> bool {
    folder(game).is_some_and(|d| p.parent() == Some(&d))
}
/// Убирает снимок в корзину Windows
pub fn bin(p: &Path) -> bool {
    let from: Vec<u16> = p.to_string_lossy().encode_utf16().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    unsafe { SHFileOperationW(&mut op) == 0 && !p.exists() }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Настоящий экран: cargo test real_screen -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_screen() {
        // счёт кадров и снимок через одно и то же устройство
        unsafe {
            let mut e = Eye::open(MonitorFromWindow(GetDesktopWindow(), MONITOR_DEFAULTTOPRIMARY)).unwrap();
            let _ = e.count();
            std::thread::sleep(Duration::from_millis(500));
            println!("за полсекунды кадров: {:?}", e.count());
            println!("снимок при счёте: {:?}", e.frame().map(|p| (p.1, p.2)));
            println!("счёт после снимка: {:?}", e.count());
        }
        let h = unsafe { GetForegroundWindow() };
        let c = Cam::new();
        c.count(h.0 as isize);
        std::thread::sleep(Duration::from_millis(3300));
        println!("кадров в секунду: {}", c.fps());
        c.rest();
        std::thread::sleep(Duration::from_millis(100));
        let t = Instant::now();
        let p = unsafe { grab(&mut None, GetDesktopWindow()) };
        println!("отдельный снимок: {:?} за {:?}", p.map(|p| (p.1, p.2)), t.elapsed());
        unsafe {
            let mut e = Some(Eye::open(MonitorFromWindow(GetDesktopWindow(), MONITOR_DEFAULTTOPRIMARY)).unwrap());
            let t = Instant::now();
            let _ = grab(&mut e, GetDesktopWindow());
            println!("снимок готовым устройством: {:?}", t.elapsed())
        }
    }
    /// Пишет экран 13 секунд с паузой и проверяет готовый файл. ORBIT_PICS — куда сохранить.
    #[test]
    #[ignore]
    fn real_film() {
        assert!(std::env::var_os("ORBIT_PICS").is_some());
        let h = unsafe { GetDesktopWindow() }.0 as isize;
        let c = Cam::new();
        c.count(h);
        c.tape(h, 60);
        std::thread::sleep(Duration::from_secs(8));
        c.save(h, "Проба");
        c.hold(true);
        std::thread::sleep(Duration::from_secs(2));
        c.hold(false);
        std::thread::sleep(Duration::from_secs(5));
        println!("кадров в секунду на экране: {}", c.fps());
        let t = Instant::now();
        c.film("Проба");
        let p = c.films.recv_timeout(Duration::from_secs(20)).unwrap().expect("видео не записалось");
        println!("{:?} {} КБ за {:?}; снимок во время записи {:?}", p.file_name(), p.metadata().unwrap().len() >> 10, t.elapsed(), c.done.try_recv().ok().flatten().is_some());
        c.rest();
        println!("{}", p.display());
    }
    #[test]
    fn names_crop_and_shrink() {
        assert_eq!(clean("S.T.A.L.K.E.R. 2: Heart?"), "S.T.A.L.K.E.R. 2 Heart");
        assert_eq!((clean("..\\..\\"), clean("a/../b")), ("Без названия".into(), "a .. b".into()));
        let p: Px = ((0..200 * 100u32).flat_map(|i| [(i % 200) as u8, (i / 200) as u8, 90, 255]).collect(), 200, 100);
        // окно, наполовину уехавшее за край
        let c = crop(p.clone(), -50, 10, 150, 80).unwrap();
        assert_eq!((c.1, c.2, c.0[0], c.0[1]), (100, 80, 0, 10));
        assert!(crop(p.clone(), 180, 0, 100, 100).is_none());
        let s = shrink(p.clone(), 100);
        assert_eq!((s.1, s.2, s.0.len()), (100, 50, 100 * 50 * 4));
        assert!(!dark(&p) && dark(&(vec![2; 40000], 100, 100)));
    }
}
