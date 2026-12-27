use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    env, fs,
    path::{Path, PathBuf},
};
use windows::{
    core::*,
    Win32::System::Registry::*,
};

#[derive(Serialize, Default, Clone)]
pub struct Entry {
    pub name: String,
    pub source: String,
    pub game: bool,
    pub id: String,
    /// Папка игры строчными буквами, с чертой на конце
    #[serde(skip)]
    pub dir: String,
    pub app: u32,
    /// Куплена, но не установлена
    pub absent: bool,
    pub minutes: i64,
    pub last: i64,
    #[serde(skip)]
    pub art: PathBuf,
    #[serde(skip)]
    pub hero: PathBuf,
    #[serde(skip)]
    pub logo: PathBuf,
    #[serde(skip)]
    pub icon: PathBuf,
    /// Игра эмулятора
    #[serde(skip)]
    pub emu: Option<std::sync::Arc<crate::emu::Game>>,
}
/// Настройки одной игры: None — оставить как есть
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Profile {
    pub volume: Option<i32>,
    pub speaker: Option<String>,
    pub hz: Option<u32>,
    pub hdr: Option<bool>,
    /// Что делать с фоновыми программами, см. Prefs::mode
    pub mode: Option<usize>,
    /// Программы, которые продолжают работать именно с этой игрой
    pub awake: Vec<String>,
    /// Геймпад вместо мыши и клавиатуры, см. keys::MODES
    pub mouse: usize,
    pub pace: usize,
    pub keys: std::collections::BTreeMap<u16, u16>,
}
/// Монитор и устройство звука вместе
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Place {
    pub screen: String,
    pub speaker: String,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Prefs {
    pub theme: usize,
    pub layout: usize,
    pub glow: usize,
    /// Заставка: 0 классическая, 1 короткая, 2 без заставки
    pub intro: usize,
    pub volume: usize,
    pub controller: usize,
    pub favorites: Vec<String>,
    pub recent: Vec<String>,
    /// Когда игра запускалась отсюда: о своих Steam помнит сам, об остальных — только Orbit
    pub ran: std::collections::HashMap<String, i64>,
    pub extra: Vec<String>,
    /// Папки с играми для эмуляторов
    pub roms: Vec<String>,
    /// Обложки игр эмуляторов из интернета
    pub covers: bool,
    pub swap: Vec<String>,
    /// Программы, которые не замораживаются во время игры
    pub awake: Vec<String>,
    /// 0 выкл, 1 низкий приоритет, 2 заморозка
    pub mode: usize,
    pub trophies: bool,
    /// Вибрация геймпада в меню
    pub rumble: bool,
    /// Строгий режим: работают только Windows, антивирус и вентиляторы
    pub strict: bool,
    /// В строгом режиме оставлять VPN и прокси
    pub vpn: bool,
    /// В строгом режиме отключать и лишние части Windows
    pub lean: bool,
    /// Службы и задачи, которым разрешено работать в строгом режиме
    pub allow: Vec<String>,
    /// Записи автозапуска, отключённые кнопкой «Отключить лишнее»
    pub parked: Vec<String>,
    pub backgrounds: std::collections::HashMap<String, String>,
    /// Своя картинка на задний фон и включена ли она
    pub wall: String,
    pub own: bool,
    /// Кубки: 0 рисует Orbit, 1 картинки
    pub cups: usize,
    pub profiles: std::collections::HashMap<String, Profile>,
    /// Телевизор и то, на что возвращаться с него
    pub tv: Place,
    pub desk: Place,
    /// Короткие ролики игр на фоне
    pub clips: bool,
    /// Значки кнопок геймпада и клавиш: 0 рисует Orbit, дальше наборы из папки «Значки»
    pub pads: usize,
    pub keys: usize,
    /// Папки игры, см. SHELF и HIDDEN
    pub shelves: std::collections::HashMap<String, u8>,
    /// Порядок: 0 недавние, 1 по времени в игре, 2 по названию
    pub sort: usize,
    /// Предлагать продолжить последнюю игру и хранить её последний кадр
    pub resume: bool,
    /// Плашка с FPS и температурой поверх игры
    pub meter: bool,
    /// Показывать температуру процессора
    pub heat: bool,
    /// Какой FPS и какое разрешение выбраны для советов: номера в списках
    pub want: (u32, u32),
    /// Уведомления: вид, место, размер, время показа, цвет, звук и монитор
    pub skin: usize,
    pub spot: usize,
    pub zoom: usize,
    pub stay: usize,
    pub tint: usize,
    pub chime: bool,
    pub toast_on: String,
    /// Цвет волны в виде PlayStation 3
    pub wave: usize,
    /// Что показывать на остальных мониторах, см. side::MODES
    pub sides: std::collections::HashMap<String, usize>,
    /// Запись последних 30 секунд: 0 выключена, 1 — 30 кадров, 2 — 60 кадров
    pub tape: usize,
    /// Частицы на фоне меню
    pub dust: usize,
    /// Подсветка DualSense в цвет обложки
    pub light: bool,
    /// Движение на втором экране: 0 всегда, 1 только в меню, 2 нет
    pub motion: usize,
    /// Тачпад DualSense двигает курсор: 0 нет, 1 везде, кроме игр, 2 и в играх
    pub glass: usize,
    /// «Только Orbit»: окна лаунчеров и чужих программ не выходят поверх
    pub solo: bool,
}
/// Папки библиотеки: место в списке — номер бита в Prefs::shelves
pub const SHELF: [&str; 3] = ["Прохожу", "С друзьями", "Пройдено"];
pub const HIDDEN: u8 = 128;
impl Default for Prefs {
    fn default() -> Self {
        Self {
            theme: 0,
            layout: 0,
            glow: 1,
            intro: 0,
            volume: 2,
            controller: 0,
            favorites: vec![],
            recent: vec![],
            ran: Default::default(),
            extra: vec![],
            swap: vec![],
            awake: vec!["discord".into()],
            mode: 2,
            trophies: true,
            rumble: true,
            strict: false,
            vpn: false,
            lean: true,
            allow: vec![],
            parked: vec![],
            backgrounds: Default::default(),
            wall: String::new(),
            own: false,
            cups: 1,
            profiles: Default::default(),
            tv: Default::default(),
            desk: Default::default(),
            clips: true,
            pads: 1,
            keys: 1,
            shelves: Default::default(),
            sort: 0,
            resume: true,
            meter: false,
            roms: vec![],
            covers: true,
            heat: false,
            want: (60, 0),
            skin: 0,
            spot: 0,
            zoom: 1,
            stay: 1,
            tint: 0,
            chime: true,
            toast_on: String::new(),
            wave: 0,
            sides: Default::default(),
            tape: 0,
            dust: 1,
            light: true,
            motion: 0,
            glass: 1,
            solo: false,
        }
    }
}
pub fn var(key: &str) -> PathBuf {
    env::var_os(key).map(PathBuf::from).unwrap_or_default()
}
pub fn dir() -> PathBuf {
    if let Some(p) = env::var_os("ORBIT_DATA") {
        return p.into();
    }
    var("LOCALAPPDATA").join("Orbit")
}
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}
pub fn reg_u32(k: &str, v: &str) -> Option<u32> {
    let mut n = 0u32;
    let mut len = 4;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(k),
            &HSTRING::from(v),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut n as *mut u32).cast()),
            Some(&mut len),
        )
    }
    .is_ok()
    .then_some(n)
}
pub fn steam_root() -> Option<PathBuf> {
    let mut roots = vec![var("ProgramFiles(x86)").join("Steam")];
    if let Some(s) = reg(r"Software\Valve\Steam", "SteamPath") {
        roots.insert(0, PathBuf::from(s.replace('/', r"\")))
    }
    roots.extend((b'C'..=b'Z').map(|d| PathBuf::from(format!("{}:\\Steam", d as char))));
    roots.into_iter().find(|r| r.join("steam.exe").exists())
}
impl Prefs {
    pub fn read() -> Self {
        if let Ok(p) = fs::read(dir().join("settings.json")) {
            if let Ok(settings) = serde_json::from_slice(&p) {
                return settings;
            }
        }
        let mut p = Self::default();
        if let Ok(b) = fs::read(var("LOCALAPPDATA").join("OrbitDeck/settings.json")) {
            if let Ok(o) = serde_json::from_slice::<serde_json::Value>(&b) {
                for (key, v) in [
                    ("Stars", &mut p.favorites),
                    ("Extras", &mut p.extra),
                    ("Swaps", &mut p.swap),
                    ("Recent", &mut p.recent),
                ] {
                    if let Ok(x) = serde_json::from_value(o[key].clone()) {
                        *v = x
                    }
                }
                p.backgrounds =
                    serde_json::from_value(o["Backgrounds"].clone()).unwrap_or_default();
            }
        }
        p
    }
    /// Настройки с учётом профиля игры
    pub fn with(&self, id: &str) -> Self {
        let mut p = self.clone();
        if let Some(x) = self.profiles.get(id) {
            p.mode = x.mode.unwrap_or(p.mode).min(2);
            p.awake.extend(x.awake.iter().cloned())
        }
        // музыку из Orbit можно включить и посреди игры
        if crate::spotify::linked() {
            p.awake.push("spotify".into())
        }
        p
    }
    pub fn shelf(&self, id: &str) -> u8 {
        self.shelves.get(id).copied().unwrap_or(0)
    }
    pub fn save(&self) {
        let _ = fs::create_dir_all(dir());
        let tmp = dir().join("settings.tmp");
        if fs::write(&tmp, serde_json::to_vec_pretty(self).unwrap()).is_ok() {
            let _ = fs::rename(tmp, dir().join("settings.json"));
        }
    }
    pub fn toggle(v: &mut Vec<String>, k: String) {
        if v.contains(&k) {
            v.retain(|x| *x != k)
        } else {
            v.push(k)
        }
    }
}
pub fn reg(k: &str, v: &str) -> Option<String> {
    unsafe {
        let mut s = [0u16; 2048];
        let mut len = 4096;
        if RegGetValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(k),
            &HSTRING::from(v),
            RRF_RT_REG_SZ,
            None,
            Some(s.as_mut_ptr().cast()),
            Some(&mut len),
        )
        .is_ok()
        {
            return Some(String::from_utf16_lossy(
                &s[..(len as usize / 2).saturating_sub(1)],
            ));
        }
        None
    }
}
pub fn files(p: &Path, depth: u8) -> Vec<PathBuf> {
    let mut v = vec![];
    if let Ok(it) = fs::read_dir(p) {
        for e in it.flatten() {
            let path = e.path();
            if e.file_type().is_ok_and(|x| x.is_dir()) {
                if depth > 0 {
                    v.extend(files(&path, depth - 1))
                }
            } else {
                v.push(path)
            }
        }
    }
    v
}
fn strpath(p: &Path) -> String {
    p.to_string_lossy().replace('/', r"\")
}
fn val(s: &str, key: &str) -> String {
    s.lines()
        .find_map(|l| {
            let mut v = l.split('"');
            v.next();
            if v.next()?.eq_ignore_ascii_case(key) {
                v.next();
                Some(v.next()?.replace(r"\\", r"\"))
            } else {
                None
            }
        })
        .unwrap_or_default()
}
fn low_dir(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").replace("\\\\", "\\").trim_end_matches('\\').to_lowercase() + "\\"
}
pub fn entry(name: &str, source: &str, id: String, game: bool) -> Entry {
    Entry {
        name: name.into(),
        source: source.into(),
        icon: PathBuf::from(&id),
        id,
        game,
        ..Default::default()
    }
}
fn pick(cache: &Path, id: &str, f: &[PathBuf], names: &[&str]) -> PathBuf {
    for n in names {
        if let Some(p) = f.iter().find(|p| p.file_name().is_some_and(|s| s == *n)) {
            return p.clone();
        }
        let p = cache.join(format!("{id}_{n}"));
        if p.exists() {
            return p;
        }
    }
    PathBuf::new()
}
/// Папки, в которые Steam ставит игры
pub fn steam_libs() -> Vec<PathBuf> {
    let Some(root) = steam_root() else { return vec![] };
    let mut libs = vec![root.clone()];
    if let Ok(data) = fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) {
        for l in data.lines() {
            let s = val(l, "path");
            // основная папка записана ещё раз, другими буквами
            if !s.is_empty() && !libs.iter().any(|p| low_dir(p) == low_dir(Path::new(&s))) {
                libs.push(PathBuf::from(s))
            }
        }
    }
    libs
}
fn steam_art(t: &mut Entry, cache: &Path, id: &str) {
    let f = files(&cache.join(id), 2);
    t.art = pick(cache, id, &f, &["library_capsule.jpg", "library_600x900.jpg", "library_600x900_2x.jpg", "library_header.jpg"]);
    t.hero = pick(cache, id, &f, &["library_hero.jpg"]);
    t.logo = pick(cache, id, &f, &["logo.png"]);
}
/// Купленные в Steam игры, которых нет на диске
pub fn absent() -> Vec<Entry> {
    let mut v = steam_absent();
    v.extend(crate::epic::absent());
    v
}
fn steam_absent() -> Vec<Entry> {
    let (Some(root), Some(s)) = (steam_root(), crate::steam::Steam::open()) else { return vec![] };
    let have: HashSet<u32> = steam_libs()
        .iter()
        .flat_map(|l| files(&l.join("steamapps"), 0))
        .filter_map(|p| p.file_name()?.to_str()?.strip_prefix("appmanifest_")?.strip_suffix(".acf")?.parse().ok())
        .collect();
    let (cache, played, exe) = (root.join("appcache/librarycache"), s.played(), root.join("steam.exe"));
    s.owned()
        .into_iter()
        .filter(|x| !have.contains(&x.0))
        .map(|(app, name)| {
            let mut t = entry(&name, "Steam", format!("steam://rungameid/{app}"), true);
            (t.app, t.absent, t.icon) = (app, true, exe.clone());
            (t.minutes, t.last) = played.get(&app).copied().unwrap_or_default();
            steam_art(&mut t, &cache, &app.to_string());
            t
        })
        .collect()
}
/// Игры с PS5: отдельная программа в папке «Orbit Play» рядом с Orbit
pub const PLAY: &str = "OrbitPlay.exe";
fn remote(home: &Path) -> Option<Entry> {
    let dir = home.join("Orbit Play");
    let exe = dir.join(PLAY);
    if !exe.is_file() {
        return None;
    }
    let mut e = entry("PlayStation 5", "Консоль", strpath(&exe), true);
    e.dir = low_dir(&dir);
    (e.art, e.hero) = (dir.join("cover.png"), dir.join("hero.png"));
    Some(e)
}
impl Entry {
    pub fn remote(&self) -> bool {
        Path::new(&self.id).file_name().is_some_and(|n| n == PLAY)
    }
}
#[test]
fn console_is_in_the_library() {
    let d = env::temp_dir().join(format!("orbit-remote-{}", std::process::id()));
    assert!(remote(&d).is_none());
    fs::create_dir_all(d.join("Orbit Play")).unwrap();
    fs::write(d.join("Orbit Play").join(PLAY), b"").unwrap();
    let e = remote(&d).unwrap();
    assert!(e.game && e.remote() && e.dir.ends_with("\\orbit play\\"));
    assert!(!entry("x", "Steam", "steam://rungameid/1".into(), true).remote());
    fs::remove_dir_all(&d).unwrap();
}
pub fn scan(pref: &Prefs) -> Vec<Entry> {
    let mut out = vec![];
    let played = crate::steam::Steam::open().map(|s| s.played()).unwrap_or_default();
    if let Some(root) = steam_root() {
        let exe = root.join("steam.exe");
        out.push(entry("Steam", "Big Picture", strpath(&exe), false));
        let cache = root.join("appcache/librarycache");
        let mut ids = HashSet::new();
        for lib in steam_libs() {
            let apps = lib.join("steamapps");
            for file in files(&apps, 0) {
                if !file.extension().is_some_and(|e| e == "acf") {
                    continue;
                }
                let data = fs::read_to_string(file).unwrap_or_default();
                let id = val(&data, "appid");
                let name = val(&data, "name");
                let folder = apps.join("common").join(val(&data, "installdir"));
                if name.is_empty()
                    || id.parse::<u64>().is_err()
                    || id == "228980"
                    || !folder.is_dir()
                    || !ids.insert(id.clone())
                {
                    continue;
                }
                let mut t = entry(
                    &name,
                    "Steam",
                    format!("steam://rungameid/{id}"),
                    !matches!(id.as_str(), "365670" | "431960" | "4874400" | "993090"),
                );
                t.dir = low_dir(&folder);
                t.app = id.parse().unwrap_or(0);
                (t.minutes, t.last) = played.get(&t.app).copied().unwrap_or_default();
                t.icon = exe.clone();
                steam_art(&mut t, &cache, &id);
                out.push(t);
            }
        }
    }
    for file in files(
        &var("ProgramData").join("Epic/EpicGamesLauncher/Data/Manifests"),
        0,
    ) {
        if !file.extension().is_some_and(|e| e == "item") {
            continue;
        }
        if let Ok(v) =
            serde_json::from_slice::<serde_json::Value>(&fs::read(file).unwrap_or_default())
        {
            let get = |k: &str| v[k].as_str().unwrap_or_default();
            let id = get("AppName");
            let folder = PathBuf::from(get("InstallLocation"));
            if !folder.is_dir()
                || v["bIsIncompleteInstall"].as_bool() == Some(true)
                || id.is_empty()
                || !id
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            {
                continue;
            }
            let mut e = entry(
                get("DisplayName"),
                "Epic Games",
                format!("com.epicgames.launcher://apps/{id}?action=launch&silent=true"),
                true,
            );
            e.icon = folder.join(get("LaunchExecutable"));
            e.dir = low_dir(&folder);
            out.push(e);
        }
    }
    out.extend(env::current_exe().ok().and_then(|p| remote(p.parent()?)));
    out.extend(crate::stores::find(&out));
    out.extend(crate::emu::find(&pref.extra, &pref.roms));
    for (name, exe) in [
        ("Microsoft Edge", "Microsoft/Edge/Application/msedge.exe"),
        ("Google Chrome", "Google/Chrome/Application/chrome.exe"),
        ("Firefox", "Mozilla Firefox/firefox.exe"),
        (
            "Яндекс Браузер",
            "Yandex/YandexBrowser/Application/browser.exe",
        ),
        ("Brave", "BraveSoftware/Brave-Browser/Application/brave.exe"),
    ] {
        for k in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            let p = var(k).join(exe);
            if p.is_file() {
                out.push(entry(name, "Браузер", strpath(&p), false));
                break;
            }
        }
    }
    let mut shortcuts: Vec<PathBuf> = pref.extra.iter().map(PathBuf::from).collect();
    for (k, s, n) in [
        ("USERPROFILE", "Desktop", 0),
        ("PUBLIC", "Desktop", 0),
        ("APPDATA", "Microsoft/Windows/Start Menu/Programs", 6),
        ("ProgramData", "Microsoft/Windows/Start Menu/Programs", 6),
    ] {
        shortcuts.extend(files(&var(k).join(s), n))
    }
    let mut seen: HashSet<_> = out.iter().map(|x| x.name.to_lowercase()).collect();
    for p in shortcuts {
        let name = p.file_stem().unwrap_or_default().to_string_lossy();
        let low = name.to_lowercase();
        let ext = p
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        if !p.is_file()
            || !["exe", "lnk"].contains(&ext.as_str())
            || [
                "uninstall",
                "удалить",
                "удаление",
                "деинстал",
                "readme",
                "справка",
                "orbit",
            ]
            .iter()
            .any(|x| low.contains(x))
            || !seen.insert(low)
        {
            continue;
        }
        out.push(entry(&name, "Windows", strpath(&p), false));
    }
    for x in &mut out {
        if pref.swap.contains(&x.id) {
            x.game = !x.game
        }
        x.last = x.last.max(pref.ran.get(&x.id).copied().unwrap_or(0));
    }
    out.sort_by_key(|x| {
        (
            if x.game {
                if x.art.exists() {
                    0
                } else {
                    1
                }
            } else if x.source == "Браузер" {
                2
            } else if x.source == "Big Picture" {
                3
            } else if pref.extra.contains(&x.id) {
                4
            } else {
                5
            },
            // приставка видна сразу, пока её ни разу не открывали
            if x.remote() && x.last == 0 { i64::MIN } else { -x.last },
            x.name.to_lowercase(),
        )
    });
    out
}
