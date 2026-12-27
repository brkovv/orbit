//! Музыка и громкость отдельных программ. Поток спит, пока панель или раздел «Музыка» закрыты.
use std::{
    collections::HashSet,
    sync::{
        mpsc::{channel, RecvTimeoutError, Sender},
        Arc, Mutex,
    },
    time::Duration,
};
use windows::{
    core::*,
    Media::Control::*,
    Storage::Streams::DataReader,
    Win32::{
        Foundation::CloseHandle,
        Media::Audio::*,
        System::{
            Com::*,
            Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
        },
    },
};

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub app: String,
    pub playing: bool,
}
/// Программа, которая сейчас может издавать звук
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Voice {
    pub name: String,
    pub path: std::path::PathBuf,
    pub level: f32,
}
#[derive(Clone, Default)]
pub struct Now {
    pub track: Option<Track>,
    pub voices: Vec<Voice>,
    /// Обложка и её номер: растёт, когда меняется песня
    pub art: Option<Arc<(Vec<u8>, u32, u32)>>,
    pub turn: u32,
}
enum Job {
    Watch(bool),
    /// 0 пауза или продолжить, 1 следующая, 2 предыдущая
    Do(usize),
    Level(String, f32),
}
pub struct Media {
    tx: Sender<Job>,
    now: Arc<Mutex<Now>>,
    on: bool,
}
type Session = GlobalSystemMediaTransportControlsSession;
fn session(m: &GlobalSystemMediaTransportControlsSessionManager) -> Option<Session> {
    let playing = |s: &Session| s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
    // важнее та программа, что играет прямо сейчас
    let all: Vec<Session> = m.GetSessions().ok()?.into_iter().collect();
    all.iter().find(|s| playing(s)).cloned().or_else(|| m.GetCurrentSession().ok()).or_else(|| all.first().cloned())
}
/// «Spotify.exe», «SpotifyAB.SpotifyMusic_…!Spotify» → «Spotify»
fn nice(id: &str) -> String {
    let s = id.rsplit(['!', '\\', '/']).next().unwrap_or(id);
    let s = s.strip_suffix(".exe").unwrap_or(s);
    let low = s.to_lowercase();
    match low.as_str() {
        "chrome" => "Google Chrome".into(),
        "msedge" | "microsoftedge" => "Microsoft Edge".into(),
        "firefox" | "308046b0af4a39cb" => "Firefox".into(),
        "browser" => "Яндекс Браузер".into(),
        "zunemusic" | "microsoft.zunemusic" => "Медиаплеер".into(),
        _ if low.starts_with("firefox-") => "Firefox".into(),
        _ => {
            let mut c = s.chars();
            c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
        }
    }
}
fn track(s: &Session) -> Option<(Track, Option<(Vec<u8>, u32, u32)>)> {
    let p = s.TryGetMediaPropertiesAsync().ok()?.get().ok()?;
    let t = Track {
        title: p.Title().map(|s| s.to_string()).unwrap_or_default(),
        artist: p.Artist().map(|s| s.to_string()).unwrap_or_default(),
        app: s.SourceAppUserModelId().map(|s| nice(&s.to_string())).unwrap_or_default(),
        playing: s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).is_ok_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing),
    };
    if t.title.is_empty() {
        return None;
    }
    let art = || {
        let s = p.Thumbnail().ok()?.OpenReadAsync().ok()?.get().ok()?;
        let n = s.Size().ok()?.min(8_000_000) as u32;
        let r = DataReader::CreateDataReader(&s).ok()?;
        r.LoadAsync(n).ok()?.get().ok()?;
        let mut b = vec![0u8; r.UnconsumedBufferLength().ok()? as usize];
        r.ReadBytes(&mut b).ok()?;
        crate::load::decode_bytes(&b, 512)
    };
    Some((t, art()))
}
/// Все звуковые потоки: процесс, имя файла, звучит ли сейчас
unsafe fn sessions() -> Result<Vec<(u32, std::path::PathBuf, bool, ISimpleAudioVolume)>> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let m: IAudioSessionManager2 = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
    let list = m.GetSessionEnumerator()?;
    let mut v = vec![];
    for n in 0..list.GetCount()? {
        let s = list.GetSession(n)?;
        let c: IAudioSessionControl2 = s.cast()?;
        let pid = c.GetProcessId().unwrap_or(0);
        if pid == 0 || pid == std::process::id() || s.GetState()? == AudioSessionStateExpired {
            continue;
        }
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
        let path = crate::system::image(h);
        let _ = CloseHandle(h);
        let Some(path) = path else { continue };
        v.push((pid, path, s.GetState()? == AudioSessionStateActive, s.cast()?))
    }
    Ok(v)
}
fn stem(p: &std::path::Path) -> String {
    p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase()
}
/// Программы, которые звучат прямо сейчас: их нельзя приостанавливать вместе с лишними
pub fn loud() -> HashSet<String> {
    unsafe { sessions().unwrap_or_default().into_iter().filter(|s| s.2).map(|s| stem(&s.1)).collect() }
}
unsafe fn voices() -> Vec<Voice> {
    let mut out: Vec<(bool, Voice)> = vec![];
    for (_, path, live, vol) in sessions().unwrap_or_default() {
        let low = path.to_string_lossy().to_lowercase();
        if low.contains("\\windows\\") {
            continue;
        }
        let name = nice(&path.file_stem().unwrap_or_default().to_string_lossy());
        let level = vol.GetMasterVolume().unwrap_or(1.);
        match out.iter_mut().find(|v| v.1.name == name) {
            Some(v) => v.0 |= live,
            None => out.push((live, Voice { name, path, level })),
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.name.cmp(&b.1.name)));
    out.into_iter().map(|v| v.1).take(6).collect()
}
impl Media {
    pub fn new() -> Self {
        let (tx, rx) = channel::<Job>();
        let now: Arc<Mutex<Now>> = Default::default();
        let out = now.clone();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let mut boss = None;
            let mut on = false;
            loop {
                let job = if on { rx.recv_timeout(Duration::from_millis(900)) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
                if boss.is_none() {
                    boss = GlobalSystemMediaTransportControlsSessionManager::RequestAsync().and_then(|a| a.get()).ok()
                }
                let s = boss.as_ref().and_then(session);
                match job {
                    Err(RecvTimeoutError::Disconnected) => return,
                    Err(_) => {}
                    Ok(Job::Watch(v)) => {
                        on = v;
                        if !on {
                            boss = None;
                            continue;
                        }
                    }
                    Ok(Job::Do(n)) => {
                        if let Some(s) = &s {
                            let _ = match n {
                                0 => s.TryTogglePlayPauseAsync(),
                                1 => s.TrySkipNextAsync(),
                                _ => s.TrySkipPreviousAsync(),
                            }
                            .and_then(|a| a.get());
                            std::thread::sleep(Duration::from_millis(250))
                        }
                    }
                    Ok(Job::Level(name, v)) => {
                        for (_, p, _, vol) in sessions().unwrap_or_default() {
                            if nice(&p.file_stem().unwrap_or_default().to_string_lossy()) == name {
                                let _ = vol.SetMasterVolume(v.clamp(0., 1.), std::ptr::null());
                                if v > 0. {
                                    let _ = vol.SetMute(false, std::ptr::null());
                                }
                            }
                        }
                        continue;
                    }
                }
                let new = s.as_ref().and_then(track);
                let voices = voices();
                let mut q = out.lock().unwrap();
                q.voices = voices;
                let (t, art) = new.map_or((None, None), |(t, a)| (Some(t), a));
                let key = |t: &Option<Track>| t.as_ref().map(|t| (t.title.clone(), t.artist.clone()));
                if key(&t) != key(&q.track) || art.is_some() != q.art.is_some() {
                    q.art = art.map(Arc::new);
                    q.turn += 1
                }
                q.track = t
            }
        });
        Self { tx, now, on: false }
    }
    /// Следить за музыкой, только пока её кто-то видит
    pub fn watch(&mut self, on: bool) {
        if self.on != on {
            self.on = on;
            let _ = self.tx.send(Job::Watch(on));
        }
    }
    pub fn act(&self, n: usize) {
        let _ = self.tx.send(Job::Do(n));
    }
    pub fn level(&self, name: &str, v: f32) {
        let _ = self.tx.send(Job::Level(name.into(), v));
    }
    pub fn now(&self) -> Now {
        self.now.lock().unwrap().clone()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn app_names_are_readable() {
        for (a, b) in [("Spotify.exe", "Spotify"), ("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Spotify"), ("chrome", "Google Chrome"), ("308046B0AF4A39CB", "Firefox"), ("", "")] {
            assert_eq!(nice(a), b)
        }
    }
    /// Что играет на этом компьютере; ничего не меняет
    #[test]
    #[ignore]
    fn real_media() {
        let mut m = Media::new();
        m.watch(true);
        std::thread::sleep(Duration::from_millis(2500));
        let n = m.now();
        println!("{:?}, обложка {:?}", n.track, n.art.map(|a| (a.1, a.2)));
        for v in n.voices {
            println!("{} {:.2}", v.name, v.level)
        }
        println!("звучат: {:?}", loud())
    }
}
