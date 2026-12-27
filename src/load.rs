//! Фоновая загрузка картинок: обложки, значки программ, иконки достижений.
use crate::catalog::dir;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Gdi::*, Imaging::*},
        System::Com::{Urlmon::URLDownloadToFileW, *},
        UI::Shell::*,
    },
};

#[derive(Clone)]
pub enum Src {
    /// Файл, уменьшенный до указанной ширины
    File(PathBuf, u32),
    /// Значок программы
    Icon(PathBuf),
    /// Иконка достижения: appid, имя файла
    Badge(u32, String),
    /// Картинка кубка
    Cup(PathBuf),
    /// Картинка магазина Steam: адрес и наибольшая ширина
    Net(String, u32),
}
pub struct Pic {
    pub key: String,
    pub px: Vec<u8>,
    pub w: u32,
    pub h: u32,
    /// Насыщенный средний цвет
    pub hue: u32,
    /// Значок сам заполняет весь квадрат
    pub full: bool,
    /// Светлый значок, которому нужна тёмная подложка
    pub pale: bool,
}
pub struct Loader {
    fast: Sender<(String, Src)>,
    slow: Sender<(String, Src)>,
    done: Receiver<Pic>,
    asked: HashSet<String>,
}
impl Loader {
    pub fn new() -> Self {
        let (tx, done) = channel();
        let start = |n: usize| {
            let (s, r) = channel::<(String, Src)>();
            let r = Arc::new(Mutex::new(r));
            for _ in 0..n {
                let (r, tx) = (r.clone(), tx.clone());
                std::thread::spawn(move || unsafe {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                    loop {
                        let job = r.lock().unwrap().recv();
                        let Ok((key, src)) = job else { return };
                        if let Some(p) = load(&key, &src) {
                            if tx.send(p).is_err() {
                                return;
                            }
                        }
                    }
                });
            }
            s
        };
        let (fast, slow) = (start(3), start(4));
        Self {
            fast,
            slow,
            done,
            asked: HashSet::new(),
        }
    }
    pub fn ask(&mut self, key: &str, src: Src) {
        if self.asked.insert(key.into()) {
            let q = if matches!(src, Src::Badge(..) | Src::Net(..)) {
                &self.slow
            } else {
                &self.fast
            };
            let _ = q.send((key.into(), src));
        }
    }
    pub fn forget(&mut self, key: &str) {
        self.asked.remove(key);
    }
    pub fn clear(&mut self) {
        self.asked.clear();
        while self.done.try_recv().is_ok() {}
    }
    pub fn take(&self) -> Option<Pic> {
        self.done.try_recv().ok()
    }
}
/// Скачивает иконку достижения с CDN Steam в кэш (один раз).
pub fn badge(app: u32, name: &str) -> Option<PathBuf> {
    if app == 0 {
        return crate::emu::badge(name);
    }
    let ok = !name.is_empty() && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.');
    if !ok {
        return None;
    }
    let cache = dir().join("Badges");
    let p = cache.join(format!("{app}_{name}"));
    if p.is_file() {
        return Some(p);
    }
    fs::create_dir_all(&cache).ok()?;
    let tmp = cache.join(format!("{app}_{name}.part"));
    for host in [
        "https://shared.steamstatic.com/community_assets/images/apps",
        "https://cdn.steamstatic.com/steamcommunity/public/images/apps",
    ] {
        let url = HSTRING::from(format!("{host}/{app}/{name}"));
        unsafe {
            if URLDownloadToFileW(None, &url, &HSTRING::from(tmp.as_os_str()), 0, None).is_ok() {
                let head = fs::read(&tmp).unwrap_or_default();
                if head.starts_with(&[0xff, 0xd8]) || head.starts_with(b"\x89PNG") {
                    fs::rename(&tmp, &p).ok()?;
                    return Some(p);
                }
            }
        }
    }
    let _ = fs::remove_file(tmp);
    None
}
/// Свой ли это адрес: картинки берутся только с серверов Steam и Epic
fn trusted(url: &str) -> bool {
    url.strip_prefix("https://").and_then(|s| s.split('/').next()).is_some_and(|h| (h.ends_with(".steamstatic.com") || h == "cdn1.epicgames.com") && h.bytes().all(|c| c.is_ascii_alphanumeric() || b".-".contains(&c)))
}
/// Обложки, которых ещё нет на диске: файл и откуда его взять
static LATER: Mutex<Option<std::collections::HashMap<PathBuf, String>>> = Mutex::new(None);
pub fn later(p: PathBuf, url: &str) {
    if trusted(url) {
        LATER.lock().unwrap().get_or_insert_default().insert(p, url.into());
    }
}
pub fn awaited(p: &Path) -> bool {
    LATER.lock().unwrap().as_ref().is_some_and(|m| m.contains_key(p))
}
fn await_file(p: &Path) {
    if p.is_file() {
        return;
    }
    let url = LATER.lock().unwrap().as_ref().and_then(|m| m.get(p).cloned());
    if let (Some(u), Some(d)) = (url, p.parent()) {
        if fs::create_dir_all(d).is_ok() {
            bring(&u, p);
        }
    }
}
/// Скачивает картинку целиком или никак
fn bring(url: &str, to: &Path) -> bool {
    let tmp = to.with_extension(format!("{:?}.part", std::thread::current().id()).replace(['(', ')'], ""));
    unsafe {
        if URLDownloadToFileW(None, &HSTRING::from(url), &HSTRING::from(tmp.as_os_str()), 0, None).is_ok() {
            let head = fs::read(&tmp).unwrap_or_default();
            if (head.starts_with(&[0xff, 0xd8]) || head.starts_with(b"\x89PNG")) && fs::rename(&tmp, to).is_ok() {
                return true;
            }
        }
    }
    let _ = fs::remove_file(tmp);
    false
}
/// Картинка магазина: качается один раз, через две недели кэш её забывает
fn net(url: &str) -> Option<PathBuf> {
    if !trusted(url) {
        return None;
    }
    let cache = dir().join("Shop");
    // имя файла собирается из адреса без отметки времени
    let h = url.split('?').next()?.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    let p = cache.join(format!("{h:016x}.jpg"));
    if p.is_file() {
        return Some(p);
    }
    fs::create_dir_all(&cache).ok()?;
    static SWEPT: std::sync::Once = std::sync::Once::new();
    SWEPT.call_once(|| {
        for f in fs::read_dir(&cache).into_iter().flatten().flatten() {
            let old = f.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 14 * 86400);
            if old && f.path().extension().is_some_and(|e| e == "jpg" || e == "part") {
                let _ = fs::remove_file(f.path());
            }
        }
    });
    bring(url, &p).then_some(p)
}
fn load(key: &str, src: &Src) -> Option<Pic> {
    let (px, w, h) = match src {
        Src::File(p, max) => {
            await_file(p);
            decode(p, *max)?
        }
        Src::Badge(a, n) => decode(&badge(*a, n)?, 128)?,
        Src::Cup(p) => decode(p, 320)?,
        Src::Net(u, max) => decode(&net(u)?, *max)?,
        Src::Icon(p) => {
            if p.extension().is_some_and(|e| e == "png") {
                decode(p, 256)?
            } else {
                // первые запросы к оболочке могут не пройти, пока она загружает обработчики
                static ONE: Mutex<()> = Mutex::new(());
                let mut got = None;
                for n in 0..5 {
                    let lock = ONE.lock();
                    got = shell_icon(p);
                    drop(lock);
                    if got.is_some() || !p.exists() {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(60 << n));
                }
                got?
            }
        }
    };
    let icon = matches!(src, Src::Icon(_));
    let (px, w, h) = if icon || matches!(src, Src::Cup(_)) { trim(px, w, h) } else { (px, w, h) };
    let (hue, light) = tone(&px);
    let at = |x: u32, y: u32| px[((y * w + x) * 4 + 3) as usize] > 200;
    let q = (w / 9).min(h / 9);
    let full = icon
        && w.abs_diff(h) <= w / 12
        && at(q, q)
        && at(w - 1 - q, q)
        && at(q, h - 1 - q)
        && at(w - 1 - q, h - 1 - q)
        && at(w / 2, 1.min(h - 1))
        && at(1.min(w - 1), h / 2);
    Some(Pic {
        key: key.into(),
        px,
        w,
        h,
        hue,
        full,
        pale: light > 0.8,
    })
}
/// WIC: любой формат -> BGRA с умноженной альфой. max — наибольшая ширина.
pub fn decode(p: &Path, max: u32) -> Option<(Vec<u8>, u32, u32)> {
    if !p.is_file() {
        return None;
    }
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let d = f
            .CreateDecoderFromFilename(&HSTRING::from(p.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
            .ok()?;
        pixels(&f, &d, max)
    }
}
/// Картинка из памяти, например обложка песни
pub fn decode_bytes(b: &[u8], max: u32) -> Option<(Vec<u8>, u32, u32)> {
    unsafe {
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let s = f.CreateStream().ok()?;
        s.InitializeFromMemory(b).ok()?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand).ok()?;
        pixels(&f, &d, max)
    }
}
unsafe fn pixels(f: &IWICImagingFactory, d: &IWICBitmapDecoder, max: u32) -> Option<(Vec<u8>, u32, u32)> {
    let frame = d.GetFrame(0).ok()?;
    let (mut w, mut h) = (0, 0);
    frame.GetSize(&mut w, &mut h).ok()?;
    if w == 0 || h == 0 || w > 32768 || h > 32768 {
        return None;
    }
    // фотографии с телефона часто лежат на боку, поворот записан отдельно
    let turn = frame
        .GetMetadataQueryReader()
        .ok()
        .and_then(|q| {
            let mut v = Default::default();
            q.GetMetadataByName(w!("/app1/ifd/{ushort=274}"), &mut v).ok()?;
            u16::try_from(&v).ok()
        })
        .unwrap_or(1);
    let c = f.CreateFormatConverter().ok()?;
    c.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)
        .ok()?;
    let mut out: IWICBitmapSource = c.cast().ok()?;
    let (sw, sh) = if turn >= 5 { (h, w) } else { (w, h) };
    let k = (max as f64 / sw as f64).min(max as f64 * 4. / sh as f64).min(8192. / sh as f64);
    if k < 1. {
        let s = f.CreateBitmapScaler().ok()?;
        (w, h) = (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1));
        s.Initialize(&out, w, h, WICBitmapInterpolationModeFant).ok()?;
        out = s.cast().ok()?;
    }
    let mut px = vec![0u8; (w * h * 4) as usize];
    out.CopyPixels(std::ptr::null(), w * 4, &mut px).ok()?;
    Some(rotate(px, w, h, turn))
}
/// Поворот по метке EXIF: 3 — на 180°, 6 — вправо, 8 — влево
fn rotate(px: Vec<u8>, w: u32, h: u32, turn: u16) -> (Vec<u8>, u32, u32) {
    if ![3, 6, 8].contains(&turn) {
        return (px, w, h);
    }
    let (nw, nh) = if turn == 3 { (w, h) } else { (h, w) };
    let mut out = Vec::with_capacity(px.len());
    for y in 0..nh {
        for x in 0..nw {
            let (sx, sy) = match turn {
                3 => (w - 1 - x, h - 1 - y),
                6 => (y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let i = ((sy * w + sx) * 4) as usize;
            out.extend_from_slice(&px[i..i + 4])
        }
    }
    (out, nw, nh)
}
pub fn save_png(p: &Path, px: &[u8], w: u32, h: u32) -> Result<()> {
    save(p, px, w, h, &GUID_ContainerFormatPng)
}
pub fn save_jpg(p: &Path, px: &[u8], w: u32, h: u32) -> Result<()> {
    save(p, px, w, h, &GUID_ContainerFormatJpeg)
}
fn save(p: &Path, px: &[u8], w: u32, h: u32, kind: &GUID) -> Result<()> {
    unsafe {
        let f: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let s = f.CreateStream()?;
        s.InitializeFromFilename(&HSTRING::from(p.as_os_str()), GENERIC_WRITE.0)?;
        let e = f.CreateEncoder(kind, std::ptr::null())?;
        e.Initialize(&s, WICBitmapEncoderNoCache)?;
        let mut fr = None;
        e.CreateNewFrame(&mut fr, std::ptr::null_mut())?;
        let fr = fr.unwrap();
        fr.Initialize(None)?;
        fr.SetSize(w, h)?;
        let mut fmt = GUID_WICPixelFormat24bppBGR;
        fr.SetPixelFormat(&mut fmt)?;
        let rgb: Vec<u8> = px.chunks_exact(4).flat_map(|c| [c[0], c[1], c[2]]).collect();
        fr.WritePixels(h, w * 3, &rgb)?;
        fr.Commit()?;
        e.Commit()
    }
}
fn shell_icon(p: &Path) -> Option<(Vec<u8>, u32, u32)> {
    if !p.exists() {
        return None;
    }
    unsafe {
        let sh: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(p.to_string_lossy().replace('/', "\\")), None).ok()?;
        let bm = sh.GetImage(SIZE { cx: 256, cy: 256 }, SIIGBF_ICONONLY).ok()?;
        let mut d = BITMAP::default();
        GetObjectW(bm.into(), size_of::<BITMAP>() as i32, Some((&mut d as *mut BITMAP).cast()));
        let (w, h) = (d.bmWidth, d.bmHeight);
        let mut out = None;
        if (1..=512).contains(&w) && (1..=512).contains(&h) {
            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            };
            let mut px = vec![0u8; (w * h * 4) as usize];
            let dc = GetDC(None);
            if GetDIBits(dc, bm, 0, h as u32, Some(px.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS) != 0 {
                if px.chunks_exact(4).all(|c| c[3] == 0) {
                    px.chunks_exact_mut(4).for_each(|c| c[3] = 255)
                }
                out = Some((px, w as u32, h as u32))
            }
            ReleaseDC(None, dc);
        }
        let _ = DeleteObject(bm.into());
        out
    }
}
/// Обрезает прозрачные поля, чтобы все значки выглядели одного размера
pub fn trim(px: Vec<u8>, w: u32, h: u32) -> (Vec<u8>, u32, u32) {
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if px[((y * w + x) * 4 + 3) as usize] > 24 {
                x0 = x0.min(x);
                x1 = x1.max(x);
                y0 = y0.min(y);
                y1 = y1.max(y);
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return (px, w, h);
    }
    let (nw, nh) = (x1 - x0 + 1, y1 - y0 + 1);
    let mut out = Vec::with_capacity((nw * nh * 4) as usize);
    for y in y0..=y1 {
        let a = ((y * w + x0) * 4) as usize;
        out.extend_from_slice(&px[a..a + (nw * 4) as usize]);
    }
    (out, nw, nh)
}
fn tone(px: &[u8]) -> (u32, f32) {
    let (mut s, mut n, mut l, mut al) = ([0f64; 3], 0f64, 0f64, 0f64);
    let step = (px.len() / 4 / 4000).max(1);
    for c in px.chunks_exact(4).step_by(step) {
        let a = c[3] as f64;
        if a < 60. {
            continue;
        }
        let hi = c[0].max(c[1]).max(c[2]) as f64;
        let lo = c[0].min(c[1]).min(c[2]) as f64;
        let k = (hi - lo) * hi / 255. + 0.5;
        for i in 0..3 {
            s[i] += c[2 - i] as f64 * k
        }
        n += k;
        l += (c[0] as f64 * 0.11 + c[1] as f64 * 0.59 + c[2] as f64 * 0.3) / a;
        al += 1.;
    }
    if n == 0. {
        return (0x6aa8ff, 0.5);
    }
    let v = s.map(|x| x / n);
    let m = v.iter().cloned().fold(1., f64::max);
    let c = v.map(|x| (x / m * 235.).min(255.) as u32);
    (c[0] << 16 | c[1] << 8 | c[2], (l / al) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn photo_turns_upright() {
        // A B      6: C A      8: B D      3: D C
        // C D         D B         A C         B A
        let px: Vec<u8> = b"ABCD".iter().flat_map(|c| [*c; 4]).collect();
        let see = |t| rotate(px.clone(), 2, 2, t).0.iter().step_by(4).map(|c| *c as char).collect::<String>();
        assert_eq!([1, 6, 8, 3].map(see), ["ABCD", "CADB", "BDAC", "DCBA"]);
        assert_eq!(rotate(vec![0; 24], 3, 2, 6).1, 2);
    }
}
#[cfg(test)]
mod net_tests {
    use super::*;
    #[test]
    fn only_shop_pictures() {
        assert!(trusted("https://shared.akamai.steamstatic.com/a.jpg?t=1") && trusted("https://cdn1.epicgames.com/a.jpg"));
        for u in ["http://shared.steamstatic.com/a", "https://steamstatic.com.evil.org/a", "https://evil.org/x.steamstatic.com", "https://cdn1.epicgames.com.evil.org/a", "https://u@evil.org:1/.steamstatic.com", "https://cdn1.epicgames.com@evil.org/a", "file:///c:/a", ""] {
            assert!(!trusted(u), "{u}")
        }
        let p = std::env::temp_dir().join("orbit-нет-такой.jpg");
        later(p.clone(), "https://evil.org/a.jpg");
        assert!(!awaited(&p), "чужие адреса не запоминаются")
    }
}
