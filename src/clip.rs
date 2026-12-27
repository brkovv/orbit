//! Живой фон: короткий ролик игры из магазина Steam. Скачивается один раз и играет без звука.
use crate::{catalog::dir, gfx::G};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{channel, sync_channel, Receiver, SyncSender, TryRecvError},
        Arc, Mutex,
    },
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::ID2D1Bitmap1, Direct3D::*, Direct3D11::*},
        Media::MediaFoundation::*,
        System::Com::{Urlmon::URLDownloadToFileW, *},
    },
};
#[link(name = "wininet", kind = "raw-dylib")]
extern "system" {
    fn DeleteUrlCacheEntryW(url: PCWSTR) -> i32;
}
const HOST: &str = ".steamstatic.com";
/// Сколько кусков по 3 секунды показывать и сколько пропустить: в начале обычно логотипы
const PARTS: usize = 7;
const SKIP: usize = 4;
/// Сколько секунд держится один кадр из магазина и сколько их брать
pub const STILL: f32 = 5.;
const STILLS: usize = 5;
/// Предел папки: сверх него удаляются самые старые
const ROOM: u64 = 1_500_000_000;

pub struct Frame {
    t: f32,
    w: u32,
    h: u32,
    px: Vec<u8>,
}
pub struct Clip {
    pub app: u32,
    rx: Receiver<Frame>,
    stop: Arc<AtomicBool>,
    pic: Option<(ID2D1Bitmap1, u32, u32)>,
    next: Option<Frame>,
    /// Кадры из магазина вместо ролика и когда начали их показывать
    pics: Receiver<Vec<PathBuf>>,
    still: Vec<PathBuf>,
    /// Начало показа, начало затухания
    from: Option<f32>,
    out: Option<f32>,
}
impl Clip {
    pub fn start(app: u32, next: u32) -> Self {
        let (tx, rx) = sync_channel(3);
        let (say, pics) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let off = stop.clone();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            match fetch(app, &off) {
                Some(Got::Video(p)) => {
                    if next > 0 && !off.load(Relaxed) {
                        std::thread::spawn(move || ahead(next));
                    }
                    if play(&p, &tx, &off).is_err() && !off.load(Relaxed) {
                        // испорченный файл скачается заново в другой раз
                        let _ = fs::remove_file(p);
                    }
                }
                Some(Got::Stills(v)) => {
                    let _ = say.send(v);
                    if next > 0 && !off.load(Relaxed) {
                        ahead(next)
                    }
                }
                None => {}
            }
        });
        Self { app, rx, stop, pics, still: vec![], pic: None, next: None, from: None, out: None }
    }
    /// Плавно убрать
    pub fn leave(&mut self, t: f32) {
        self.stop.store(true, Relaxed);
        if self.out.is_none() {
            self.out = Some(t)
        }
    }
    pub fn leaving(&self) -> bool {
        self.out.is_some()
    }
    pub fn over(&self, t: f32) -> bool {
        self.out.is_some_and(|o| self.pic.is_none() && self.still.is_empty() || t - o > 0.5)
    }
    /// Берёт кадр, которому пора появиться. true — картинка изменилась.
    pub fn step(&mut self, g: &G, t: f32) -> bool {
        if self.still.is_empty() && self.out.is_none() {
            if let Ok(v) = self.pics.try_recv() {
                self.still = v;
                self.from = Some(t)
            }
        }
        if !self.still.is_empty() {
            if self.out.is_none() && t - self.from.unwrap_or(t) > self.still.len() as f32 * STILL {
                self.out = Some(t)
            }
            return true;
        }
        let mut new = false;
        loop {
            if self.next.is_none() {
                match self.rx.try_recv() {
                    Ok(f) => self.next = Some(f),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        // видео не будет: либо закончилось, либо вместо него придут кадры
                        if self.out.is_none() {
                            match self.pics.try_recv() {
                                Ok(v) => {
                                    self.still = v;
                                    self.from = Some(t);
                                    return true;
                                }
                                Err(TryRecvError::Empty) => {}
                                Err(_) => self.out = Some(t),
                            }
                        }
                        break;
                    }
                }
            }
            let Some(f) = &self.next else { break };
            let from = *self.from.get_or_insert(t);
            if f.t > t - from {
                break;
            }
            // пауза (свёрнутое окно) не должна прокручивать ролик рывком
            if t - from - f.t > 0.4 {
                self.from = Some(t - f.t)
            }
            let same = self.pic.as_ref().is_some_and(|p| (p.1, p.2) == (f.w, f.h));
            if same {
                unsafe {
                    let _ = self.pic.as_ref().unwrap().0.CopyFromMemory(None, f.px.as_ptr().cast(), f.w * 4);
                }
            } else {
                self.pic = g.upload(&f.px, f.w, f.h).ok().map(|b| (b, f.w, f.h))
            }
            new = true;
            self.next = None
        }
        new || self.out.is_some()
    }
    /// Кадры и сколько секунд они уже идут
    pub fn reel(&self, t: f32) -> Option<(Vec<PathBuf>, f32)> {
        (!self.still.is_empty()).then(|| (self.still.clone(), t - self.from.unwrap_or(t)))
    }
    pub fn fade(&self, t: f32) -> f32 {
        1. - self.out.map_or(0., |o| ((t - o) / 0.5).clamp(0., 1.))
    }
    /// Картинка и её непрозрачность
    pub fn show(&self, t: f32) -> Option<(&ID2D1Bitmap1, f32)> {
        let from = self.from?;
        let a = ((t - from) / 0.8).clamp(0., 1.) * self.fade(t);
        self.pic.as_ref().map(|p| (&p.0, a))
    }
}
impl Drop for Clip {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed)
    }
}

pub fn get(url: &str, to: &Path) -> Option<Vec<u8>> {
    let u = HSTRING::from(url);
    unsafe {
        let ok = URLDownloadToFileW(None, &u, &HSTRING::from(to.as_os_str()), 0, None).is_ok();
        // вторая копия в кэше Windows не нужна
        DeleteUrlCacheEntryW(PCWSTR(u.as_ptr()));
        let b = ok.then(|| fs::read(to).ok()).flatten();
        let _ = fs::remove_file(to);
        b
    }
}
enum Got {
    Video(PathBuf),
    Stills(Vec<PathBuf>),
}
/// Ответ магазина: ролик, кадры или точно ничего. None — ответ не похож на правду, спросим в другой раз.
fn answer(json: &[u8], app: u32) -> Option<(Option<String>, Vec<String>)> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let v = &v[app.to_string()];
    if v["success"] != true {
        return None;
    }
    let ours = |u: &str| u.strip_prefix("https://").and_then(|u| u.split('/').next()).is_some_and(|h| h.ends_with(HOST));
    let list = v["data"]["screenshots"].as_array().cloned().unwrap_or_default();
    let list = list.iter().filter_map(|s| s["path_full"].as_str()).filter(|u| ours(u)).map(String::from).take(STILLS).collect();
    Some((manifest(json, app), list))
}
/// Адрес описания ролика в ответе магазина
fn manifest(json: &[u8], app: u32) -> Option<String> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let list = v[app.to_string()]["data"]["movies"].as_array()?;
    let m = list.iter().find(|m| m["highlight"] == true).or(list.first())?;
    let url = m["dash_h264"].as_str()?.split('?').next()?;
    let host = url.strip_prefix("https://")?.split('/').next()?;
    host.ends_with(HOST).then(|| url.to_string())
}
fn attr<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let k = format!(" {name}=\"");
    let i = s.find(&k)? + k.len();
    s[i..].split('"').next()
}
fn seconds(s: &str) -> f32 {
    let mut out = 0.;
    let mut n = String::new();
    for c in s.trim_start_matches("PT").chars() {
        match c {
            'H' | 'M' | 'S' => {
                out += n.parse().unwrap_or(0.) * match c { 'H' => 3600., 'M' => 60., _ => 1. };
                n.clear()
            }
            c => n.push(c),
        }
    }
    out
}
/// Из описания: начальный файл и куски из середины ролика, качество до 720p
fn plan(mpd: &str) -> Option<Vec<String>> {
    let total = seconds(attr(mpd, "mediaPresentationDuration")?);
    let video = mpd.split("<AdaptationSet").skip(1).find(|s| attr(s, "contentType") == Some("video"))?;
    let rep = video
        .split("<Representation")
        .skip(1)
        .filter(|r| attr(r, "height").and_then(|h| h.parse::<u32>().ok()).is_some_and(|h| h <= 720))
        .max_by_key(|r| attr(r, "height").and_then(|h| h.parse::<u32>().ok()))?;
    let id = attr(rep, "id")?;
    let one = attr(rep, "duration")?.parse::<f32>().ok()? / attr(rep, "timescale").map_or(1., |v| v.parse().unwrap_or(1.));
    let first: usize = attr(rep, "startNumber").map_or(1, |v| v.parse().unwrap_or(1));
    let all = (total / one).floor() as usize;
    if all == 0 || id.len() > 8 {
        return None;
    }
    let skip = if all >= SKIP + PARTS { SKIP } else { 0 };
    let name = |s: &str, n: usize| {
        let s = s.replace("$RepresentationID$", id).replace("$Number%05d$", &format!("{n:05}")).replace("$Number$", &n.to_string());
        let ok = !s.contains("..") && !s.contains(':') && !s.starts_with('/') && !s.contains('$');
        ok.then_some(s)
    };
    let mut v = vec![name(attr(rep, "initialization")?, 0)?];
    for n in 0..PARTS.min(all - skip) {
        v.push(name(attr(rep, "media")?, first + skip + n)?)
    }
    Some(v)
}
fn cached(d: &Path, app: u32) -> Option<Got> {
    let p = d.join(format!("{app}.mp4"));
    if p.is_file() {
        return Some(Got::Video(p));
    }
    let v: Vec<PathBuf> = (0..STILLS).map(|n| d.join(format!("{app}-{n}.jpg"))).filter(|p| p.is_file()).collect();
    (!v.is_empty()).then_some(Got::Stills(v))
}
/// Что уже скачивается: второй раз то же самое не запрашиваем
static BUSY: Mutex<Vec<u32>> = Mutex::new(vec![]);
fn ahead(app: u32) {
    let _ = fetch(app, &AtomicBool::new(false));
}
/// Из кэша или из сети. Начатая загрузка доводится до конца, даже если уже выбрали другую игру.
fn fetch(app: u32, stop: &AtomicBool) -> Option<Got> {
    let d = dir().join("Clips");
    loop {
        if let Some(g) = cached(&d, app) {
            return Some(g);
        }
        let mut b = BUSY.lock().unwrap();
        if !b.contains(&app) {
            b.push(app);
            break;
        }
        drop(b);
        if stop.load(Relaxed) {
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(150))
    }
    let got = download(&d, app);
    BUSY.lock().unwrap().retain(|a| *a != app);
    got
}
fn download(d: &Path, app: u32) -> Option<Got> {
    // «.none» прежних версий записывался и после случайного сбоя, поэтому имя другое
    let none = d.join(format!("{app}.empty"));
    if none.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 7 * 86400)) {
        return None;
    }
    fs::create_dir_all(d).ok()?;
    let _ = fs::remove_file(d.join(format!("{app}.none")));
    let tmp = d.join(format!("{app}.{}.part", std::process::id()));
    let ask = |what: &str| answer(&get(&format!("https://store.steampowered.com/api/appdetails?appids={app}&filters={what}"), &tmp)?, app);
    let (video, _) = ask("movies")?;
    if let Some(p) = video.and_then(|url| pieces(&url, &tmp, &d.join(format!("{app}.mp4")))) {
        prune(d);
        return Some(Got::Video(p));
    }
    let (_, list) = ask("screenshots")?;
    if list.is_empty() {
        let _ = fs::write(none, b"");
        return None;
    }
    for (n, url) in list.iter().enumerate() {
        let b = get(url, &tmp).filter(|b| b.starts_with(&[0xff, 0xd8]) && b.len() < 8_000_000)?;
        fs::write(&tmp, b).ok()?;
        fs::rename(&tmp, d.join(format!("{app}-{n}.jpg"))).ok()?
    }
    prune(d);
    cached(d, app)
}
fn pieces(url: &str, tmp: &Path, to: &Path) -> Option<PathBuf> {
    let base = url.rsplit_once('/')?.0;
    let list = plan(&String::from_utf8_lossy(&get(url, tmp)?))?;
    let mut all = vec![];
    for name in list {
        all.extend(get(&format!("{base}/{name}"), tmp)?);
        if all.len() > 40_000_000 {
            return None;
        }
    }
    fs::write(tmp, all).ok()?;
    fs::rename(tmp, to).ok()?;
    Some(to.into())
}
fn sizes(d: &Path) -> Vec<(std::time::SystemTime, u64, PathBuf)> {
    fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len(), e.path())))).collect()
}
fn prune(d: &Path) {
    let mut v = sizes(d);
    v.sort_by(|a, b| b.0.cmp(&a.0));
    let mut sum = 0;
    for (_, n, p) in v {
        sum += n;
        if sum > ROOM {
            let _ = fs::remove_file(p);
        }
    }
}
/// Заранее скачивает ролики всех установленных игр: по одному, не во время игры
pub fn gather(apps: Vec<u32>, calm: Arc<AtomicBool>) {
    static ON: AtomicBool = AtomicBool::new(false);
    if apps.is_empty() || ON.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let nap = |s| std::thread::sleep(std::time::Duration::from_secs(s));
        nap(6);
        let d = dir().join("Clips");
        for app in apps {
            while calm.load(Relaxed) {
                nap(10)
            }
            if sizes(&d).iter().map(|f| f.1).sum::<u64>() > ROOM / 10 * 9 {
                break;
            }
            if cached(&d, app).is_none() && fetch(app, &AtomicBool::new(false)).is_some() {
                nap(2)
            }
        }
        ON.store(false, Relaxed)
    });
}

/// Отдельное устройство видеокарты: расшифровка не мешает рисованию интерфейса
unsafe fn gpu() -> Result<IMFDXGIDeviceManager> {
    let mut d = None;
    D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d), None, None)?;
    let d: ID3D11Device = d.ok_or(Error::from(E_FAIL))?;
    let _ = d.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
    let (mut token, mut m) = (0, None);
    MFCreateDXGIDeviceManager(&mut token, &mut m)?;
    let m = m.ok_or(Error::from(E_FAIL))?;
    m.ResetDevice(&d, token)?;
    Ok(m)
}
unsafe fn open(p: &Path, gpu: Option<&IMFDXGIDeviceManager>) -> Result<(IMFSourceReader, u32, u32, i32)> {
    let mut a = None;
    MFCreateAttributes(&mut a, 3)?;
    let a = a.ok_or(Error::from(E_FAIL))?;
    if let Some(m) = gpu {
        a.SetUnknown(&MF_SOURCE_READER_D3D_MANAGER, m)?;
        a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
    }
    a.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
    let r = MFCreateSourceReaderFromURL(&HSTRING::from(p.as_os_str()), &a)?;
    let video = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
    r.SetStreamSelection(video, true)?;
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
    r.SetCurrentMediaType(video, None, &t)?;
    let t = r.GetCurrentMediaType(video)?;
    let size = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
    let (w, h) = ((size >> 32) as u32, size as u32);
    let stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(w as i32 * 4, |v| v as i32);
    Ok((r, w, h, stride))
}
fn play(p: &Path, tx: &SyncSender<Frame>, stop: &AtomicBool) -> Result<usize> {
    unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let out = frames(p, tx, stop);
        let _ = MFShutdown();
        out
    }
}
unsafe fn frames(p: &Path, tx: &SyncSender<Frame>, stop: &AtomicBool) -> Result<usize> {
    let dev = gpu().ok();
    let (r, w, h, stride) = match open(p, dev.as_ref()) {
        Ok(v) => v,
        Err(_) => open(p, None)?,
    };
    let (mut first, mut last, mut n) = (None, -1f32, 0);
    let line = w as usize * 4;
    while !stop.load(Relaxed) {
        let (mut flags, mut at, mut s) = (0, 0, None);
        r.ReadSample(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32, 0, None, Some(&mut flags), Some(&mut at), Some(&mut s))?;
        if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 {
            break;
        }
        let Some(s) = s else { continue };
        let t = (at - *first.get_or_insert(at)) as f32 / 1e7;
        // 30 кадров в секунду фону достаточно
        if t - last < 0.030 {
            continue;
        }
        last = t;
        let b = s.ConvertToContiguousBuffer()?;
        let (mut data, mut len) = (std::ptr::null_mut(), 0);
        b.Lock(&mut data, None, Some(&mut len))?;
        let src = std::slice::from_raw_parts(data, len as usize);
        let step = (stride.unsigned_abs() as usize).max(line);
        let mut px = Vec::with_capacity(line * h as usize);
        if src.len() >= step * (h as usize - 1) + line {
            for y in 0..h as usize {
                let y = if stride < 0 { h as usize - 1 - y } else { y };
                px.extend_from_slice(&src[y * step..y * step + line])
            }
        }
        b.Unlock()?;
        if px.is_empty() {
            return Err(E_FAIL.into());
        }
        px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        n += 1;
        if tx.send(Frame { t, w, h, px }).is_err() {
            break;
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;
    const MPD: &str = r#"<MPD type="static" mediaPresentationDuration="PT1M2.5S"><Period id="0"><AdaptationSet id="0" contentType="video">
<Representation id="0" bandwidth="5" width="1920" height="1080"><SegmentTemplate timescale="1000000" duration="3000000" initialization="d/init-$RepresentationID$.m4s" media="d/c$RepresentationID$-$Number%05d$.m4s" startNumber="1">
<Representation id="1" bandwidth="2" width="1280" height="720"><SegmentTemplate timescale="1000000" duration="3000000" initialization="d/init-$RepresentationID$.m4s" media="d/c$RepresentationID$-$Number%05d$.m4s" startNumber="1">
</AdaptationSet><AdaptationSet id="1" contentType="audio">"#;
    #[test]
    fn picks_the_middle_of_a_trailer() {
        let v = plan(MPD).unwrap();
        assert_eq!((v.len(), v[0].as_str(), v[1].as_str(), v[7].as_str()), (8, "d/init-1.m4s", "d/c1-00005.m4s", "d/c1-00011.m4s"));
        let short = plan(&MPD.replace("PT1M2.5S", "PT10S")).unwrap();
        assert_eq!((short.len(), short[1].as_str()), (4, "d/c1-00001.m4s"));
        assert!(plan(&MPD.replace("d/c$", "../c$")).is_none());
        let j = |h: &str| format!(r#"{{"7":{{"data":{{"movies":[{{"dash_h264":"no"}},{{"highlight":true,"dash_h264":"https://{h}/a/d.mpd?t=1"}}]}}}}}}"#);
        assert_eq!(manifest(j("video.akamai.steamstatic.com").as_bytes(), 7).unwrap(), "https://video.akamai.steamstatic.com/a/d.mpd");
        assert!(manifest(j("steamstatic.com.evil.org").as_bytes(), 7).is_none());
    }
    #[test]
    fn empty_answer_is_not_a_missing_trailer() {
        for bad in ["null", "", r#"{"7":{"success":false}}"#, "<html>"] {
            assert!(answer(bad.as_bytes(), 7).is_none(), "{bad}")
        }
        assert_eq!(answer(br#"{"7":{"success":true,"data":[]}}"#, 7), Some((None, vec![])));
        let j = r#"{"7":{"success":true,"data":{"screenshots":[{"path_full":"https://shared.akamai.steamstatic.com/1.jpg"},{"path_full":"https://evil.org/2.jpg"}]}}}"#;
        assert_eq!(answer(j.as_bytes(), 7), Some((None, vec!["https://shared.akamai.steamstatic.com/1.jpg".into()])));
    }
    /// Настоящий магазин: игра с роликом и игра без него. Запускается вручную с ORBIT_DATA.
    #[test]
    #[ignore]
    fn real_clips() {
        assert!(std::env::var_os("ORBIT_DATA").is_some());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        for app in [728880, 1422450, 1546970] {
            let t = std::time::Instant::now();
            match fetch(app, &AtomicBool::new(false)) {
                Some(Got::Video(p)) => {
                    let (tx, rx) = sync_channel(3);
                    let q = p.clone();
                    let j = std::thread::spawn(move || play(&q, &tx, &AtomicBool::new(false)));
                    println!("{app}: ролик {:?} МБ, кадров {}, {:?} {:?}", p.metadata().map(|m| m.len() >> 20), rx.iter().count(), j.join().unwrap(), t.elapsed())
                }
                Some(Got::Stills(v)) => println!("{app}: кадры из магазина {} шт. {:?}", v.len(), t.elapsed()),
                None => panic!("{app}: ничего"),
            }
        }
    }
    /// Расшифровывает скачанный образец: target/clip/t.mp4. Запускается вручную.
    #[test]
    #[ignore]
    fn decodes_a_clip() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let (tx, rx) = sync_channel(3);
        let t = std::time::Instant::now();
        let j = std::thread::spawn(move || play(Path::new("target/clip/t.mp4"), &tx, &AtomicBool::new(false)));
        let v: Vec<(f32, u32, u32, u64)> = rx.iter().map(|f| (f.t, f.w, f.h, f.px.iter().step_by(997).map(|b| *b as u64).sum())).collect();
        println!("{:?} кадров {}, первый {:?}, последний {:?}, {:?}", j.join().unwrap(), v.len(), v[0], v.last(), t.elapsed());
        assert!(v.len() > 300 && v.windows(2).all(|w| w[1].0 > w[0].0));
    }
}
