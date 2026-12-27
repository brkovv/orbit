//! Spotify внутри Orbit: свои плейлисты, поиск и запуск музыки. Звук выводит сам Spotify, свёрнутый в фон.
//! Вход — через браузер на сайте Spotify (PKCE): пароль Orbit не видит, ключ доступа зашифрован Windows.
use crate::catalog::{dir, var};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
        mpsc::{channel, Sender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Networking::WinHttp::*,
        Security::Cryptography::*,
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWMINNOACTIVE},
    },
};

/// Адрес, на который Spotify возвращает после входа. Его же вписывают на сайте.
pub const BACK: &str = "http://127.0.0.1:43117/orbit";
const PORT: u16 = 43117;
const SCOPES: &str = "user-read-playback-state user-modify-playback-state playlist-read-private playlist-read-collaborative";

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Card {
    pub name: String,
    pub sub: String,
    pub uri: String,
    /// Альбом песни: после неё играет он, а не тишина
    pub album: String,
}
#[derive(Clone, Default, PartialEq, Debug)]
pub struct State {
    pub linked: bool,
    /// Что происходит или что пошло не так
    pub say: String,
    pub lists: Vec<Card>,
    /// Ответ на запрос и сам запрос
    pub found: Vec<Card>,
    pub query: String,
}
#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
struct Saved {
    client: String,
    key: Vec<u8>,
}
fn file() -> PathBuf {
    dir().join("spotify.json")
}
fn saved() -> Saved {
    fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
fn keep(s: &Saved) {
    let _ = fs::create_dir_all(dir());
    let _ = fs::write(file(), serde_json::to_vec(s).unwrap_or_default());
}
/// Client ID приложения Spotify, не пароль: в адресе входа он виден всем
pub fn client() -> String {
    saved().client
}
pub fn good_client(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
pub fn set_client(s: &str) {
    keep(&Saved { client: s.into(), key: vec![] })
}
static LINKED: AtomicBool = AtomicBool::new(false);
/// Spotify подключён: замораживать его на время игры нельзя
pub fn linked() -> bool {
    LINKED.load(Relaxed)
}

// ---------- сеть ----------
struct Handle(*mut core::ffi::c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}
/// Запрос: ответ сервера и его тело. None — связи нет.
pub fn ask(verb: &str, url: &str, head: &str, body: &[u8]) -> Option<(u32, Value)> {
    let (safe, rest) = match url.strip_prefix("https://") {
        Some(r) => (true, r),
        None => (false, url.strip_prefix("http://")?),
    };
    let (host, path) = rest.split_once('/')?;
    let (host, port) = match host.split_once(':') {
        Some((h, p)) => (h, p.parse().ok()?),
        None => (host, if safe { 443 } else { 80 }),
    };
    unsafe {
        let s = Handle(WinHttpOpen(w!("OrbitLauncher/1.0"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0));
        let c = Handle(WinHttpConnect(s.0, &HSTRING::from(host), port, 0));
        let r = Handle(WinHttpOpenRequest(c.0, &HSTRING::from(verb), &HSTRING::from(format!("/{path}")), None, None, std::ptr::null(), if safe { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) }));
        if r.0.is_null() {
            return None;
        }
        let _ = WinHttpSetTimeouts(r.0, 6000, 6000, 8000, 10000);
        let head: Vec<u16> = head.encode_utf16().collect();
        let data = (!body.is_empty()).then_some(body.as_ptr().cast());
        WinHttpSendRequest(r.0, (!head.is_empty()).then_some(&head[..]), data, body.len() as u32, body.len() as u32, 0).ok()?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).ok()?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some((&mut code as *mut u32).cast()), &mut n, std::ptr::null_mut()).ok()?;
        let mut out = vec![];
        let mut buf = [0u8; 16384];
        while out.len() < 8_000_000 {
            let mut n = 0;
            WinHttpReadData(r.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n).ok()?;
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n as usize])
        }
        Some((code, serde_json::from_slice(&out).unwrap_or(Value::Null)))
    }
}
/// Настоящие адреса Spotify; проверка подставляет свой
fn hosts() -> (String, String) {
    match std::env::var("ORBIT_SPOTIFY").ok().filter(|s| s.starts_with("http://127.0.0.1:")) {
        Some(s) => (s.clone(), s),
        None => ("https://accounts.spotify.com".into(), "https://api.spotify.com".into()),
    }
}
fn b64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut s = String::new();
    for c in b.chunks(3) {
        let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..=c.len() {
            s.push(T[(v >> (18 - 6 * i) & 63) as usize] as char)
        }
    }
    s
}
fn random() -> String {
    let mut b = [0u8; 48];
    unsafe {
        let _ = BCryptGenRandom(None, &mut b, BCRYPT_USE_SYSTEM_PREFERRED_RNG);
    }
    b64(&b)
}
fn sha(s: &str) -> String {
    let mut b = [0u8; 32];
    unsafe {
        let _ = BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, s.as_bytes(), &mut b);
    }
    b64(&b)
}
use crate::web::enc;

// ---------- вход ----------
struct Key {
    token: String,
    until: Instant,
}
fn token(form: &str) -> std::result::Result<(Key, Option<String>), u32> {
    let (code, v) = ask("POST", &format!("{}/api/token", hosts().0), "Content-Type: application/x-www-form-urlencoded\r\n", form.as_bytes()).ok_or(0u32)?;
    match (code, v["access_token"].as_str()) {
        (200, Some(t)) => {
            let life = v["expires_in"].as_u64().unwrap_or(3600).saturating_sub(60);
            Ok((Key { token: t.into(), until: Instant::now() + Duration::from_secs(life) }, v["refresh_token"].as_str().map(String::from)))
        }
        _ => Err(code.max(1)),
    }
}
/// Ждёт, пока браузер вернётся с сайта. None — не дождались или отказались.
fn wait_code(l: &TcpListener, state: &str, stop: impl Fn() -> bool) -> Option<String> {
    l.set_nonblocking(true).ok()?;
    let end = Instant::now() + Duration::from_secs(300);
    while Instant::now() < end && !stop() {
        let Ok((mut c, _)) = l.accept() else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        let _ = c.set_nonblocking(false);
        let _ = c.set_read_timeout(Some(Duration::from_secs(2)));
        let mut b = [0u8; 8192];
        let n = c.read(&mut b).unwrap_or(0);
        let line = String::from_utf8_lossy(&b[..n]).lines().next().unwrap_or_default().to_string();
        let path = line.split(' ').nth(1).unwrap_or_default();
        let ours = path.starts_with("/orbit?");
        let get = |k: &str| path.split(['?', '&']).find_map(|p| p.strip_prefix(k)).map(String::from);
        // чужой ответ с другим номером не принимаем
        let good = ours && get("state=").as_deref() == Some(state);
        let code = get("code=").filter(|_| good);
        let text = match (&code, good) {
            (Some(_), _) => "Готово. Вернитесь в Orbit, эту страницу можно закрыть.",
            (_, true) => "Spotify не дал доступ. Вернитесь в Orbit и попробуйте ещё раз.",
            _ => "Эта страница нужна только для входа из Orbit.",
        };
        let page = format!("<!doctype html><meta charset=utf-8><title>Orbit</title><body style='background:#10151f;color:#fff;font:24px Segoe UI;display:grid;place-items:center;height:90vh'>{text}");
        let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{page}", page.len());
        if good {
            return code;
        }
    }
    None
}

// ---------- музыка ----------
#[derive(Clone, PartialEq, Debug)]
pub enum Job {
    Login,
    Lists,
    Find(String),
    Play(Card),
    Forget,
}
pub struct Spotify {
    tx: Sender<Job>,
    state: Arc<Mutex<State>>,
    turn: Arc<AtomicU32>,
    seen: u32,
    /// Номер последнего входа: прежний перестаёт ждать
    login: Arc<AtomicU32>,
    back: Arc<AtomicBool>,
}
struct Work {
    key: Option<Key>,
    state: Arc<Mutex<State>>,
    turn: Arc<AtomicU32>,
}
fn exe() -> Option<PathBuf> {
    [var("APPDATA").join(r"Spotify\Spotify.exe"), var("LOCALAPPDATA").join(r"Microsoft\WindowsApps\Spotify.exe")].into_iter().find(|p| fs::symlink_metadata(p).is_ok())
}
/// Открывает Spotify свёрнутым: на экране ничего не появляется
fn wake() -> bool {
    if std::env::var_os("ORBIT_SPOTIFY").is_some() {
        return true;
    }
    let Some(p) = exe() else { return false };
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(p.as_os_str()), w!("--minimized"), None, SW_SHOWMINNOACTIVE).0 as usize > 32 }
}
/// Где играть: на этом компьютере, а если его нет в списке — нигде
fn device(v: &Value, pc: &str) -> Option<String> {
    let all: Vec<&Value> = v["devices"].as_array()?.iter().filter(|d| d["type"].as_str().is_some_and(|t| t.eq_ignore_ascii_case("computer")) && d["is_restricted"] != true).collect();
    let named = all.iter().find(|d| d["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(pc)));
    named.or(all.first()).and_then(|d| d["id"].as_str()).map(String::from)
}
fn names(v: &Value) -> String {
    v.as_array().map(|a| a.iter().filter_map(|x| x["name"].as_str()).take(3).collect::<Vec<_>>().join(", ")).unwrap_or_default()
}
fn lists(v: &Value) -> Vec<Card> {
    // Spotify иногда присылает на месте плейлиста пустоту
    let one = |p: &Value| {
        let by = p["owner"]["display_name"].as_str().unwrap_or_default();
        Some(Card { name: p["name"].as_str()?.into(), sub: if by.is_empty() { "Плейлист".into() } else { format!("Плейлист  ·  {by}") }, uri: p["uri"].as_str()?.into(), album: String::new() })
    };
    v["items"].as_array().map(|a| a.iter().filter_map(one).filter(|c| !c.name.trim().is_empty()).collect()).unwrap_or_default()
}
fn found(v: &Value) -> Vec<Card> {
    let part = |k: &str| v[k]["items"].as_array().cloned().unwrap_or_default();
    let song = |t: &Value| Some(Card { name: t["name"].as_str()?.into(), sub: format!("Песня  ·  {}", names(&t["artists"])), uri: t["uri"].as_str()?.into(), album: t["album"]["uri"].as_str().unwrap_or_default().into() });
    let artist = |t: &Value| Some(Card { name: t["name"].as_str()?.into(), sub: "Исполнитель".into(), uri: t["uri"].as_str()?.into(), album: String::new() });
    let album = |t: &Value| Some(Card { name: t["name"].as_str()?.into(), sub: format!("Альбом  ·  {}", names(&t["artists"])), uri: t["uri"].as_str()?.into(), album: String::new() });
    let mut out: Vec<Card> = part("tracks").iter().filter_map(song).take(3).collect();
    out.extend(part("artists").iter().filter_map(artist).take(1));
    out.extend(part("albums").iter().filter_map(album).take(1));
    out.extend(lists(&v["playlists"]).into_iter().take(2));
    out
}
fn order(c: &Card) -> Value {
    match (c.uri.starts_with("spotify:track:"), c.album.is_empty()) {
        (true, true) => json!({ "uris": [c.uri] }),
        (true, false) => json!({ "context_uri": c.album, "offset": { "uri": c.uri } }),
        _ => json!({ "context_uri": c.uri }),
    }
}
/// Что сказать об отказе
fn why(code: u32, v: &Value) -> &'static str {
    match code {
        0 => "Нет связи со Spotify",
        403 if v["error"]["reason"] == "PREMIUM_REQUIRED" => "Spotify разрешает включать музыку только с подпиской Premium",
        403 => "Spotify не разрешил. Проверьте, что у хозяина приложения есть Premium",
        429 => "Spotify просит подождать минуту",
        500.. => "Spotify сейчас не отвечает",
        _ => "Spotify не принял запрос",
    }
}
impl Work {
    fn set(&self, f: impl FnOnce(&mut State)) {
        let mut s = self.state.lock().unwrap();
        let was = s.clone();
        f(&mut s);
        if *s != was {
            self.turn.fetch_add(1, Relaxed);
        }
    }
    fn say(&self, t: &str) {
        self.set(|s| s.say = t.into())
    }
    fn linked(&self, on: bool) {
        LINKED.store(on, Relaxed);
        self.set(|s| s.linked = on)
    }
    /// Запоминает новый ключ: Spotify меняет его при каждом обновлении
    fn store(&self, refresh: &str) -> bool {
        let Some(key) = crate::emu::seal(refresh.as_bytes(), true) else { return false };
        keep(&Saved { key, ..saved() });
        true
    }
    fn fresh(&mut self) -> std::result::Result<String, u32> {
        if let Some(k) = self.key.as_ref().filter(|k| Instant::now() < k.until) {
            return Ok(k.token.clone());
        }
        let s = saved();
        let old = crate::emu::seal(&s.key, false).and_then(|b| String::from_utf8(b).ok()).ok_or(401u32)?;
        match token(&format!("grant_type=refresh_token&refresh_token={}&client_id={}", enc(&old), s.client)) {
            Ok((k, new)) => {
                if let Some(n) = new {
                    self.store(&n);
                }
                let t = k.token.clone();
                self.key = Some(k);
                Ok(t)
            }
            Err(e) => {
                if e == 400 {
                    // доступ отозван: входить заново
                    keep(&Saved { client: s.client, key: vec![] });
                    self.linked(false)
                }
                Err(e)
            }
        }
    }
    fn api(&mut self, verb: &str, path: &str, body: Option<Value>) -> (u32, Value) {
        for again in [false, true] {
            let t = match self.fresh() {
                Ok(t) => t,
                Err(e) => return (e, Value::Null),
            };
            let b = body.as_ref().map(|b| b.to_string()).unwrap_or_default();
            let head = format!("Authorization: Bearer {t}\r\nContent-Type: application/json\r\n");
            let Some(r) = ask(verb, &format!("{}/v1/{path}", hosts().1), &head, b.as_bytes()) else { return (0, Value::Null) };
            if r.0 == 401 && !again {
                self.key = None;
                continue;
            }
            return r;
        }
        (401, Value::Null)
    }
    fn login(&mut self, stop: impl Fn() -> bool) -> bool {
        let id = saved().client;
        let Ok(l) = TcpListener::bind(("127.0.0.1", PORT)) else {
            self.say("Порт 43117 занят другой программой");
            return false;
        };
        let (proof, state) = (random(), random());
        let url = format!("{}/authorize?client_id={id}&response_type=code&redirect_uri={}&scope={}&state={state}&code_challenge_method=S256&code_challenge={}", hosts().0, enc(BACK), enc(SCOPES), sha(&proof));
        self.say("Войдите в Spotify в открывшемся окне");
        open(&url);
        let Some(code) = wait_code(&l, &state, stop) else {
            self.say("Вход не завершён");
            return false;
        };
        match token(&format!("grant_type=authorization_code&code={code}&redirect_uri={}&client_id={id}&code_verifier={proof}", enc(BACK))) {
            Ok((k, Some(r))) if self.store(&r) => {
                self.key = Some(k);
                self.linked(true);
                self.say("");
                true
            }
            _ => {
                self.say("Spotify не принял вход. Проверьте Client ID и адрес возврата на сайте");
                false
            }
        }
    }
    fn lists(&mut self) {
        let (code, v) = self.api("GET", "me/playlists?limit=50", None);
        if code == 200 {
            let l = lists(&v);
            self.set(|s| (s.lists, s.say) = (l, String::new()))
        } else {
            self.say(why(code, &v))
        }
    }
    fn play(&mut self, c: &Card, step: Duration) {
        let pc = std::env::var("COMPUTERNAME").unwrap_or_default();
        self.say(&format!("Включаю: {}", c.name));
        let mut woke = false;
        for _ in 0..25 {
            let (code, v) = self.api("GET", "me/player/devices", None);
            if code != 200 {
                return self.say(why(code, &v));
            }
            if let Some(d) = device(&v, &pc) {
                let (code, v) = self.api("PUT", &format!("me/player/play?device_id={}", enc(&d)), Some(order(c)));
                // только что открытый Spotify первые секунды отвечает «не найдено»
                if code == 404 && woke {
                    std::thread::sleep(step);
                    continue;
                }
                return self.say(if (200..300).contains(&code) { "" } else { why(code, &v) });
            }
            if !woke {
                woke = true;
                if !wake() {
                    return self.say("Программа Spotify не найдена на этом компьютере");
                }
                self.say("Открываю Spotify в фоне…")
            }
            std::thread::sleep(step)
        }
        self.say("Spotify не откликнулся. Откройте его один раз и войдите")
    }
}
fn open(url: &str) {
    if std::env::var_os("ORBIT_SPOTIFY").is_some() {
        let _ = fs::write(dir().join("spotify-url.txt"), url);
        return;
    }
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL);
    }
}
/// Кладёт текст в буфер обмена
pub fn copy(s: &str) -> bool {
    use windows::Win32::{Foundation::HANDLE, System::{DataExchange::*, Memory::*}};
    let v: Vec<u16> = s.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = GlobalAlloc(GMEM_MOVEABLE, v.len() * 2).is_ok_and(|m| {
            let p = GlobalLock(m).cast::<u16>();
            if p.is_null() {
                return false;
            }
            std::ptr::copy_nonoverlapping(v.as_ptr(), p, v.len());
            let _ = GlobalUnlock(m);
            // 13 — текст в Юникоде; память теперь принадлежит буферу обмена
            SetClipboardData(13, Some(HANDLE(m.0))).is_ok()
        });
        let _ = CloseClipboard();
        ok
    }
}
impl Spotify {
    pub fn new() -> Self {
        let (tx, rx) = channel::<Job>();
        let on = !saved().key.is_empty();
        LINKED.store(on, Relaxed);
        let state = Arc::new(Mutex::new(State { linked: on, ..Default::default() }));
        let (turn, login, back) = (Arc::new(AtomicU32::new(1)), Arc::new(AtomicU32::new(0)), Arc::new(AtomicBool::new(false)));
        let (mut w, l, b) = (Work { key: None, state: state.clone(), turn: turn.clone() }, login.clone(), back.clone());
        // поток спит, пока его не попросят
        std::thread::spawn(move || {
            while let Ok(mut j) = rx.recv() {
                // из набранных букв ищем только последнее
                if let Job::Find(_) = j {
                    std::thread::sleep(Duration::from_millis(350));
                    while let Ok(n) = rx.try_recv() {
                        let more = matches!(n, Job::Find(_));
                        j = n;
                        if !more {
                            break;
                        }
                    }
                }
                match j {
                    Job::Login => {
                        let me = l.load(Relaxed);
                        let ok = w.login(|| l.load(Relaxed) != me);
                        b.store(true, Relaxed);
                        if ok {
                            w.lists()
                        }
                    }
                    Job::Lists => w.lists(),
                    Job::Find(q) => {
                        if q.trim().is_empty() {
                            w.set(|s| (s.found, s.query) = (vec![], q));
                            continue;
                        }
                        let (code, v) = w.api("GET", &format!("search?type=track,artist,album,playlist&limit=5&q={}", enc(q.trim())), None);
                        if code == 200 {
                            let f = found(&v);
                            w.set(|s| (s.found, s.query, s.say) = (f, q, String::new()))
                        } else {
                            w.say(why(code, &v))
                        }
                    }
                    Job::Play(c) => w.play(&c, Duration::from_secs(1)),
                    Job::Forget => {
                        keep(&Saved { client: saved().client, key: vec![] });
                        w.key = None;
                        w.linked(false);
                        w.set(|s| *s = State::default())
                    }
                }
            }
        });
        Self { tx, state, turn, seen: 0, login, back }
    }
    pub fn tell(&self, j: Job) {
        if matches!(j, Job::Login | Job::Forget) {
            self.login.fetch_add(1, Relaxed);
        }
        if j != Job::Lists || linked() {
            let _ = self.tx.send(j);
        }
    }
    /// Новое состояние, если оно изменилось
    pub fn news(&mut self) -> Option<State> {
        let t = self.turn.load(Relaxed);
        (std::mem::replace(&mut self.seen, t) != t).then(|| self.state.lock().unwrap().clone())
    }
    /// Вход в браузере закончился: пора вернуться в Orbit
    pub fn returned(&self) -> bool {
        self.back.swap(false, Relaxed)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn answers_become_rows() {
        // пример из RFC 7636
        assert_eq!(sha("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert!(random().len() == 64 && random() != random());
        assert!(good_client(&"0a".repeat(16)) && !good_client("https://developer.spotify.com/xx"));
        let v = json!({ "items": [null, { "name": "Дорога", "uri": "spotify:playlist:1", "owner": { "display_name": "Я" } }, { "name": " ", "uri": "x" }] });
        assert_eq!(lists(&v), [Card { name: "Дорога".into(), sub: "Плейлист  ·  Я".into(), uri: "spotify:playlist:1".into(), ..Default::default() }]);
        let v = json!({ "tracks": { "items": [{ "name": "Песня", "uri": "spotify:track:7", "artists": [{ "name": "А" }, { "name": "Б" }], "album": { "uri": "spotify:album:9" } }] }, "playlists": { "items": [null] } });
        let f = found(&v);
        assert_eq!((f.len(), f[0].sub.as_str()), (1, "Песня  ·  А, Б"));
        assert_eq!(order(&f[0]), json!({ "context_uri": "spotify:album:9", "offset": { "uri": "spotify:track:7" } }));
        // играет этот компьютер, а не телефон и не колонка
        let d = json!({ "devices": [{ "id": "p", "type": "Smartphone", "name": "PC" }, { "id": "a", "type": "Computer", "name": "другой" }, { "id": "b", "type": "Computer", "name": "pc" }] });
        assert_eq!((device(&d, "PC").as_deref(), device(&d, "нет").as_deref(), device(&json!({ "devices": [] }), "PC")), (Some("b"), Some("a"), None));
        assert!(why(403, &json!({ "error": { "reason": "PREMIUM_REQUIRED" } })).contains("Premium"));
    }
    #[test]
    fn only_our_login_is_taken() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let go = |p: &str| {
                let mut c = std::net::TcpStream::connect(at).unwrap();
                write!(c, "GET {p} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
                let mut s = String::new();
                let _ = c.read_to_string(&mut s);
                s
            };
            [go("/favicon.ico"), go("/orbit?code=bad&state=other"), go("/orbit?code=good&state=mine")]
        });
        assert_eq!(wait_code(&l, "mine", || false).as_deref(), Some("good"));
        let a = t.join().unwrap();
        assert!(a[1].contains("только для входа") && a[2].contains("Готово"));
        assert_eq!(wait_code(&l, "mine", || true), None);
    }
    /// Весь путь на поддельном сервере: ORBIT_DATA=<пустая папка> ORBIT_SPOTIFY=http://127.0.0.1:43118
    #[test]
    #[ignore]
    fn whole_way() {
        assert!(std::env::var("ORBIT_SPOTIFY").unwrap().ends_with(":43118") && std::env::var_os("ORBIT_DATA").is_some());
        let log: Arc<Mutex<Vec<String>>> = Default::default();
        let (out, l) = (log.clone(), TcpListener::bind("127.0.0.1:43118").unwrap());
        std::thread::spawn(move || {
            let (mut asked, mut denied) = (0, false);
            for c in l.incoming() {
                let mut c = c.unwrap();
                let _ = c.set_read_timeout(Some(Duration::from_millis(300)));
                let (mut b, mut t) = ([0u8; 8192], String::new());
                loop {
                    let n = c.read(&mut b).unwrap_or(0);
                    t += &String::from_utf8_lossy(&b[..n]);
                    let done = t.split_once("\r\n\r\n").is_some_and(|(h, d)| {
                        let len = h.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").map(|v| v.trim().parse::<usize>().unwrap_or(0))).unwrap_or(0);
                        d.len() >= len
                    });
                    if n == 0 || done {
                        break;
                    }
                }
                let line = t.lines().next().unwrap_or_default().to_string();
                let body = t.split_once("\r\n\r\n").map_or("", |x| x.1).to_string();
                out.lock().unwrap().push(format!("{line}\n{body}"));
                let (code, v) = if line.contains("/api/token") {
                    (200, json!({ "access_token": format!("t{}", body.starts_with("grant_type=refresh") as u8), "expires_in": 3600, "refresh_token": "r2" }))
                } else if line.contains("/playlists") && !std::mem::replace(&mut denied, true) {
                    // ключ внезапно устарел
                    (401, json!({}))
                } else if line.contains("/playlists") {
                    (200, json!({ "items": [{ "name": "Дорога", "uri": "spotify:playlist:1" }] }))
                } else if line.contains("/search") {
                    (200, json!({ "tracks": { "items": [{ "name": "Поезд", "uri": "spotify:track:7", "album": { "uri": "spotify:album:9" } }] } }))
                } else if line.contains("/devices") {
                    asked += 1;
                    (200, if asked < 3 { json!({ "devices": [] }) } else { json!({ "devices": [{ "id": "pc1", "type": "Computer", "name": "x" }] }) })
                } else {
                    (204, Value::Null)
                };
                let b = if v.is_null() { String::new() } else { v.to_string() };
                let _ = write!(c, "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len());
            }
        });
        set_client(&"0a".repeat(16));
        let mut s = Spotify::new();
        let wait = |s: &mut Spotify, f: &dyn Fn(&State) -> bool| {
            let t = Instant::now();
            while t.elapsed().as_secs() < 12 {
                if s.news().is_some_and(|n| f(&n)) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20))
            }
            panic!("не дождались: {:?}", s.state.lock().unwrap())
        };
        let _ = fs::remove_file(dir().join("spotify-url.txt"));
        s.tell(Job::Login);
        let url = loop {
            if let Ok(u) = fs::read_to_string(dir().join("spotify-url.txt")) {
                break u;
            }
            std::thread::sleep(Duration::from_millis(20))
        };
        let part = |k: &str| url.split('&').find_map(|p| p.strip_prefix(k)).unwrap().to_string();
        let mut c = std::net::TcpStream::connect(("127.0.0.1", PORT)).unwrap();
        write!(c, "GET /orbit?code=C1&state={} HTTP/1.1\r\n\r\n", part("state=")).unwrap();
        wait(&mut s, &|n| n.linked && n.lists.len() == 1);
        assert!(s.returned() && linked());
        s.tell(Job::Find("поез".into()));
        s.tell(Job::Find("поезд".into()));
        wait(&mut s, &|n| n.query == "поезд" && n.found.len() == 1);
        let song = s.state.lock().unwrap().found[0].clone();
        s.tell(Job::Play(song));
        wait(&mut s, &|n| !n.say.is_empty());
        wait(&mut s, &|n| n.say.is_empty());
        let l = log.lock().unwrap().clone();
        let proof = l[0].split("code_verifier=").nth(1).unwrap();
        assert_eq!(sha(proof), part("code_challenge="));
        assert!(l.iter().any(|x| x.contains("grant_type=refresh_token&refresh_token=r2")), "ключ обновился после отказа");
        assert_eq!(l.iter().filter(|x| x.contains("/search")).count(), 1, "промежуточные буквы не ищем");
        let play = l.last().unwrap();
        assert!(play.starts_with("PUT /v1/me/player/play?device_id=pc1") && play.contains("spotify:album:9") && play.contains("spotify:track:7"));
        // на диске ключ не лежит открытым текстом
        let f = fs::read(file()).unwrap();
        assert!(!String::from_utf8_lossy(&f).contains("r2") && crate::emu::seal(&saved().key, false).unwrap() == b"r2");
        s.tell(Job::Forget);
        wait(&mut s, &|n| !n.linked);
        assert!(saved().key.is_empty() && !linked());
    }
}
