//! Игры эмуляторов: DuckStation (PS1), PCSX2 (PS2), RPCS3 (PS3), shadPS4 (PS4) и эмуляторы Switch.
//! Списки берутся из настроек самих эмуляторов, их файлы только читаются.
//! Достижения PS1 и PS2 приходят с RetroAchievements, трофеи PS3 и PS4 лежат в папках эмуляторов.
use crate::{
    catalog::{dir, now, var, Entry},
    clip::get,
    steam::{Ach, Info},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{mpsc::Receiver, Arc, Mutex},
    time::{Duration, Instant, SystemTime},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Security::Cryptography::*,
        System::{Com::CoTaskMemFree, Registry::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Kind {
    #[default]
    Duck,
    Pcsx2,
    Rpcs3,
    Shad,
    Switch,
}
use Kind::*;
impl Kind {
    pub fn name(self) -> &'static str {
        ["DuckStation", "PCSX2", "RPCS3", "shadPS4", "Switch"][self as usize]
    }
    fn console(self) -> &'static str {
        ["PlayStation", "PlayStation 2", "PlayStation 3", "PlayStation 4", "Nintendo Switch"][self as usize]
    }
    /// Номер приставки на RetroAchievements
    fn retro(self) -> u32 {
        [12, 21, 0, 0, 0][self as usize]
    }
}
/// Чей это файл
fn kind(exe: &str) -> Option<Kind> {
    let n = exe.rsplit(['\\', '/']).next()?.to_lowercase();
    let n = n.strip_suffix(".exe")?;
    Some(match n {
        "rpcs3" => Rpcs3,
        "shadps4" | "shadps4-sdl" | "shadps4-qt" => Shad,
        "suyu" | "yuzu" | "eden" | "citron" | "sudachi" | "torzu" => Switch,
        _ if n.starts_with("duckstation-") => Duck,
        _ if n == "pcsx2" || n.starts_with("pcsx2-") => Pcsx2,
        _ => return None,
    })
}
/// Программа — эмулятор (путь строчными буквами)
pub fn is(path: &str) -> bool {
    kind(path).is_some()
}

#[derive(Clone, Default, Debug)]
pub struct Game {
    pub kind: Kind,
    exe: PathBuf,
    path: PathBuf,
    serial: String,
    hash: String,
    /// Папка и файл с трофеями
    set: PathBuf,
    own: PathBuf,
}
impl Game {
    fn args(&self) -> String {
        let p = self.path.display();
        match self.kind {
            Duck | Pcsx2 => format!("-batch -fullscreen -- \"{p}\""),
            Rpcs3 => format!("--no-gui --fullscreen \"{p}\""),
            Shad => format!("-g \"{p}\" -f true"),
            Switch => format!("-f -g \"{p}\""),
        }
    }
    pub unsafe fn open(&self, h: HWND) -> bool {
        // путь в кавычках не может содержать кавычку, но проверить дешевле, чем верить
        if self.path.to_string_lossy().contains('"') || !self.path.exists() {
            return false;
        }
        let cwd = HSTRING::from(self.exe.parent().unwrap_or(Path::new("")).as_os_str());
        ShellExecuteW(Some(h), w!("open"), &HSTRING::from(self.exe.as_os_str()), &HSTRING::from(self.args()), &cwd, SW_SHOWNORMAL).0 as isize > 32
    }
    /// Достижения этой игры берутся с сайта
    pub fn retro(&self) -> bool {
        self.kind.retro() > 0
    }
    fn key(&self) -> String {
        if self.hash.is_empty() { md5(&[self.path.to_string_lossy().to_lowercase().as_bytes()]) } else { self.hash.clone() }
    }
}
/// Найденный эмулятор
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub kind: Kind,
    pub exe: PathBuf,
    pub games: usize,
    /// Папки с играми, которых больше нет
    pub lost: Vec<PathBuf>,
    /// Включены ли достижения в самом эмуляторе
    pub ach: Option<bool>,
    pub user: String,
    base: PathBuf,
    dirs: Vec<(PathBuf, u8)>,
}
static FOUND: Mutex<Vec<Found>> = Mutex::new(vec![]);
pub fn found() -> Vec<Found> {
    FOUND.lock().map(|v| v.clone()).unwrap_or_default()
}

fn text(p: &Path) -> String {
    fs::read(p).map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string()).unwrap_or_default()
}
/// Все значения ключа в разделе ini
fn ini(s: &str, section: &str, key: &str) -> Vec<String> {
    let mut on = false;
    let mut v = vec![];
    for l in s.lines().map(str::trim) {
        if l.starts_with('[') {
            on = l.trim_matches(['[', ']']).eq_ignore_ascii_case(section)
        } else if let Some((_, x)) = l.split_once('=').filter(|x| on && x.0.trim().eq_ignore_ascii_case(key)) {
            v.push(x.trim().to_string())
        }
    }
    v
}
/// Файлы папки. Огромные папки не должны задерживать меню.
fn walk(d: &Path, deep: u8, left: &mut usize, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(d).into_iter().flatten().flatten() {
        if *left == 0 {
            return;
        }
        *left -= 1;
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => {
                if deep > 0 {
                    walk(&p, deep - 1, left, out)
                }
            }
            Ok(_) => out.push(p),
            _ => {}
        }
    }
}
fn list(d: &Path, deep: u8) -> Vec<PathBuf> {
    let mut v = vec![];
    walk(d, deep, &mut 8000, &mut v);
    v.sort();
    v
}
fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        s.map(PathBuf::from)
    }
}
fn ext(p: &Path) -> String {
    p.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}
fn low(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

/// Windows помнит программы, которые запускали: эмулятор находится в любой папке
fn launched() -> Vec<PathBuf> {
    let mut v = vec![];
    for (path, tail) in [
        (w!("Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\Shell\\MuiCache"), ".FriendlyAppName"),
        (w!("Software\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Compatibility Assistant\\Store"), ""),
    ] {
        unsafe {
            let mut k = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, path, None, KEY_READ, &mut k).is_err() {
                continue;
            }
            for i in 0.. {
                let mut b = [0u16; 1024];
                let mut n = 1024;
                let e = RegEnumValueW(k, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None);
                if e == ERROR_MORE_DATA {
                    continue;
                }
                if e.is_err() {
                    break;
                }
                let s = String::from_utf16_lossy(&b[..n as usize]);
                if let Some(s) = s.strip_suffix(tail).filter(|s| is(s)) {
                    v.push(PathBuf::from(s))
                }
            }
            let _ = RegCloseKey(k);
        }
    }
    v
}
fn exes(extra: &[String]) -> Vec<(Kind, PathBuf)> {
    let mut v: Vec<PathBuf> = extra.iter().map(PathBuf::from).collect();
    let test = std::env::var_os("ORBIT_EMU").map(PathBuf::from);
    if let Some(d) = &test {
        v = list(d, 2)
    } else {
        v.extend(launched());
        let places = [&FOLDERID_Desktop, &FOLDERID_Downloads, &FOLDERID_Documents, &FOLDERID_ProgramFiles, &FOLDERID_UserProgramFiles];
        let mut places: Vec<PathBuf> = places.into_iter().filter_map(known).collect();
        places.extend((b'C'..=b'Z').map(|d| PathBuf::from(format!("{}:\\", d as char))));
        for d in places.iter().flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten()) {
            let n = d.file_name().to_string_lossy().to_lowercase();
            if ["duckst", "pcsx2", "rpcs3", "shadps4", "suyu", "yuzu", "eden", "citron", "sudachi", "emul", "эмул"].iter().any(|k| n.contains(k)) {
                v.extend(list(&d.path(), 1))
            }
        }
    }
    // у каждого эмулятора берётся самая новая копия
    let mut out: Vec<(Kind, PathBuf, Option<SystemTime>)> = vec![];
    for p in v {
        let Some(k) = kind(&p.to_string_lossy()).filter(|_| p.is_file()) else { continue };
        let t = p.metadata().and_then(|m| m.modified()).ok();
        let same = |x: &(Kind, PathBuf, Option<SystemTime>)| x.0 == k && (k != Switch || x.1.file_name() == p.file_name());
        match out.iter_mut().find(|x| same(x)) {
            Some(x) if x.2 < t => *x = (k, p, t),
            Some(_) => {}
            None => out.push((k, p, t)),
        }
    }
    out.into_iter().map(|x| (x.0, x.1)).collect()
}
/// Настройки эмулятора: где он хранит данные и какие папки с играми знает
fn setup(kind: Kind, exe: PathBuf) -> Found {
    let home = exe.parent().unwrap_or(Path::new("")).to_path_buf();
    let docs = || match std::env::var_os("ORBIT_EMU") {
        Some(d) => PathBuf::from(d).join("Documents"),
        None => known(&FOLDERID_Documents).unwrap_or_default(),
    };
    let first = |v: Vec<PathBuf>| v.iter().find(|p| p.is_dir()).or(v.last()).cloned().unwrap_or_default();
    let portable = |v: &[&str]| v.iter().any(|n| home.join(n).exists());
    let mut f = Found { kind, ..Default::default() };
    let mut dirs: Vec<(PathBuf, u8)> = vec![];
    match kind {
        Duck | Pcsx2 => {
            let (file, sect) = if kind == Duck { ("settings.ini", "Cheevos") } else { ("inis/PCSX2.ini", "Achievements") };
            f.base = if portable(&["portable.txt", "portable.ini", file]) {
                home.clone()
            } else if kind == Duck {
                first(vec![docs().join("DuckStation"), var("LOCALAPPDATA").join("DuckStation")])
            } else {
                docs().join("PCSX2")
            };
            let s = text(&f.base.join(file));
            for (k, deep) in [("Paths", 0), ("RecursivePaths", 5)] {
                dirs.extend(ini(&s, "GameList", k).into_iter().map(|p| (f.base.join(p), deep)))
            }
            f.ach = Some(ini(&s, sect, "Enabled").first().is_some_and(|v| v == "true"));
            f.user = ini(&s, sect, "Username").pop().unwrap_or_default();
        }
        Rpcs3 => {
            f.base = first(vec![home.join("portable"), home.clone()]);
            let vfs = text(&f.base.join("config/vfs.yml"));
            let hdd = vfs.lines().find_map(|l| l.trim().strip_prefix("/dev_hdd0/:")).map(|s| s.trim().trim_matches('"').replace("$(EmulatorDir)", &format!("{}/", f.base.display())));
            dirs.push((hdd.filter(|s| !s.is_empty()).map_or(f.base.join("dev_hdd0"), PathBuf::from), 0))
        }
        Shad => {
            f.base = first(vec![home.join("user"), var("APPDATA").join("shadPS4")]);
            let new: serde_json::Value = serde_json::from_str(&text(&f.base.join("config.json"))).unwrap_or_default();
            let v = new["General"]["install_dirs"].as_array().cloned().unwrap_or_default();
            dirs.extend(v.iter().filter(|d| d["enabled"] != false).filter_map(|d| Some((PathBuf::from(d["path"].as_str()?), 2))));
            if dirs.is_empty() {
                let old = text(&f.base.join("config.toml"));
                let part = old.split("installDirs").nth(1).and_then(|s| s.split(']').next()).unwrap_or_default();
                dirs.extend(part.split('"').skip(1).step_by(2).map(|s| (PathBuf::from(s.replace("\\\\", "\\")), 2)))
            }
        }
        Switch => {
            let n = exe.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
            f.base = first(vec![home.join("user"), var("APPDATA").join(n)]);
            for l in text(&f.base.join("config/qt-config.ini")).lines() {
                if let Some((_, p)) = l.split_once("\\path=").filter(|x| x.0.starts_with("Paths\\gamedirs\\")) {
                    if p.contains(['/', '\\']) {
                        dirs.push((PathBuf::from(p.trim_matches('"')), 2))
                    }
                }
            }
        }
    }
    for (d, n) in dirs {
        if d.is_dir() {
            f.dirs.push((d, n))
        } else if kind != Rpcs3 {
            f.lost.push(d)
        }
    }
    f.exe = exe;
    f
}

/// Диск PS1 или PS2: образ с секторами по 2048 байт или «сырой» по 2352
struct Disc {
    f: fs::File,
    step: u64,
    skip: u64,
}
impl Disc {
    fn open(p: &Path) -> Option<Self> {
        let p = match ext(p).as_str() {
            "cue" => {
                let s = text(p);
                let l = s.lines().map(str::trim).find(|l| l.to_uppercase().starts_with("FILE"))?;
                let n = l.split('"').nth(1).or_else(|| l.split_whitespace().nth(1))?;
                p.with_file_name(Path::new(n).file_name()?)
            }
            "m3u" => {
                let s = text(p);
                let n = s.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('#'))?;
                let q = p.with_file_name(n);
                return if ext(&q) == "m3u" { None } else { Self::open(&q) };
            }
            _ => p.to_path_buf(),
        };
        let mut d = Self { f: fs::File::open(p).ok()?, step: 0, skip: 0 };
        for (step, skip) in [(2048, 0), (2352, 24), (2352, 16), (2448, 24), (2336, 8)] {
            (d.step, d.skip) = (step, skip);
            if d.sector(16).is_some_and(|b| &b[1..6] == b"CD001") {
                return Some(d);
            }
        }
        None
    }
    fn sector(&mut self, n: u64) -> Option<[u8; 2048]> {
        let mut b = [0; 2048];
        self.f.seek(SeekFrom::Start(n * self.step + self.skip)).ok()?;
        self.f.read_exact(&mut b).ok()?;
        Some(b)
    }
    /// Начало и размер файла на диске
    fn find(&mut self, path: &str) -> Option<(u64, u32)> {
        let n32 = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        let b = self.sector(16)?;
        let (mut at, mut size) = (n32(&b[158..]) as u64, n32(&b[166..]));
        for part in path.split('\\').filter(|s| !s.is_empty()) {
            let mut hit = None;
            'dir: for s in 0..size.div_ceil(2048).clamp(1, 64) as u64 {
                let b = self.sector(at + s)?;
                let mut i = 0;
                while i + 33 < 2048 && b[i] > 33 && i + b[i] as usize <= 2048 {
                    let e = &b[i..i + b[i] as usize];
                    let name = String::from_utf8_lossy(&e[33..(33 + e[32] as usize).min(e.len())]).to_string();
                    if name.split(';').next().is_some_and(|x| x.eq_ignore_ascii_case(part)) {
                        hit = Some((n32(&e[2..]) as u64, n32(&e[10..])));
                        break 'dir;
                    }
                    i += b[i] as usize
                }
            }
            (at, size) = hit?
        }
        Some((at, size))
    }
    /// Приставка, номер диска и отпечаток, по которому игру узнаёт RetroAchievements
    fn read(&mut self) -> Option<Seen> {
        let mut boot = None;
        if let Some((at, size)) = self.find("SYSTEM.CNF") {
            let b = self.sector(at)?;
            let s = String::from_utf8_lossy(&b[..(size as usize).min(2047)]).to_string();
            let get = |k: &str| {
                s.lines().find_map(|l| {
                    let v = l.trim().strip_prefix(k)?.trim_start().strip_prefix('=')?.trim_start();
                    let v = v.strip_prefix("cdrom0:").or(v.strip_prefix("cdrom:")).unwrap_or(v).trim_start_matches('\\');
                    Some(v.split([';', ' ', '\t']).next()?.trim().to_string())
                })
            };
            boot = get("BOOT2").map(|v| (21, v)).or_else(|| get("BOOT").map(|v| (12, v)))
        }
        let (console, exe) = boot.or_else(|| self.find("PSX.EXE").map(|_| (12, "PSX.EXE".into())))?;
        let (at, mut size) = self.find(&exe)?;
        let head = self.sector(at)?;
        if console == 12 && head.starts_with(b"PS-X EX") {
            size = u32::from_le_bytes([head[28], head[29], head[30], head[31]]).wrapping_add(2048)
        }
        let mut data = vec![];
        let size = size.min(64 << 20) as usize;
        for n in 0..size.div_ceil(2048) as u64 {
            // образ короче, чем обещает заголовок: сайт считает отпечаток по тому, что есть
            let Some(b) = self.sector(at + n) else { break };
            data.extend(b)
        }
        data.truncate(size);
        let name = exe.rsplit('\\').next().unwrap_or_default();
        let code: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase();
        let serial = if code.len() == 9 && code[..4].bytes().all(|c| c.is_ascii_alphabetic()) { format!("{}-{}", &code[..4], &code[4..]) } else { String::new() };
        Some(Seen { console, serial, hash: md5(&[exe.as_bytes(), &data]), ..Default::default() })
    }
}
fn md5(parts: &[&[u8]]) -> String {
    let mut out = [0u8; 16];
    unsafe {
        let _ = BCryptHash(BCRYPT_MD5_ALG_HANDLE, None, &parts.concat(), &mut out);
    }
    out.iter().map(|b| format!("{b:02x}")).collect()
}
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
struct Seen {
    console: u32,
    serial: String,
    hash: String,
    name: String,
}
/// Сжатые образы Orbit не распаковывает: сведения о них берутся из списка DuckStation или PCSX2
fn noted(base: &Path, duck: bool) -> HashMap<String, Seen> {
    let b = fs::read(base.join("cache/gamelist.cache")).unwrap_or_default();
    let mut v = HashMap::new();
    let mut i = 8;
    let str_at = |i: &mut usize| -> Option<String> {
        let n = u32::from_le_bytes(b.get(*i..*i + 4)?.try_into().ok()?) as usize;
        let s = b.get(*i + 4..(*i + 4).checked_add(n)?)?;
        *i += 4 + n;
        Some(String::from_utf8_lossy(s).to_string())
    };
    if duck && b.get(4..8) == Some(&[39, 0, 0, 0]) {
        // запись: тип, регион, путь, номер, название, 33 байта чисел, отпечаток
        while i + 2 < b.len() {
            i += 2;
            let (Some(p), Some(serial), Some(_)) = (str_at(&mut i), str_at(&mut i), str_at(&mut i)) else { break };
            let Some(h) = b.get(i + 33..i + 49) else { break };
            i += 49;
            // диски чужих приставок записаны без номера и отпечатка
            if serial.is_empty() && h.iter().all(|x| *x == 0) {
                continue;
            }
            let hash = if h.iter().all(|x| *x == 0) { String::new() } else { h.iter().map(|b| format!("{b:02x}")).collect() };
            v.insert(low(Path::new(&p)), Seen { console: 12, serial, hash, ..Default::default() });
        }
    } else if !duck && b.get(4..8) == Some(&[34, 0, 0, 0]) {
        while i < b.len() {
            let (Some(p), Some(serial), Some(_), Some(_), Some(_)) = (str_at(&mut i), str_at(&mut i), str_at(&mut i), str_at(&mut i), str_at(&mut i)) else { break };
            i += 2 + 8 + 8 + 4 + 1;
            v.insert(low(Path::new(&p)), Seen { console: 21, serial, ..Default::default() });
        }
    }
    v
}
/// Название из имени файла: без региона, версии и подчёркиваний
fn title(p: &Path) -> String {
    let s = if p.is_dir() { p.file_name() } else { p.file_stem() }.unwrap_or_default().to_string_lossy().replace('_', " ");
    let (mut out, mut deep) = (String::new(), 0);
    for c in s.chars() {
        match c {
            '(' | '[' => deep += 1,
            ')' | ']' => deep = (deep - 1).max(0),
            c if deep == 0 => out.push(c),
            _ => {}
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if out.is_empty() { s } else { out }
}
/// Правильные названия по номеру диска из справочника, который лежит рядом с эмулятором
fn base_names(f: &Found) -> HashMap<String, String> {
    let s = text(&f.exe.with_file_name("resources").join(if f.kind == Duck { "gamedb.yaml" } else { "GameIndex.yaml" }));
    let (mut v, mut id) = (HashMap::new(), "");
    for l in s.lines() {
        if !l.starts_with([' ', '#']) {
            id = l.split(':').next().unwrap_or_default().trim_matches('"')
        } else if let Some(n) = l.strip_prefix("  name:").filter(|_| !id.is_empty()) {
            let n = n.split(" #").next().unwrap_or_default().trim().trim_matches(['"', '\'']);
            // «Matrix, The - Path of Neo» читается как «The Matrix - Path of Neo»
            let n = match n.split_once(", The") {
                Some((a, b)) if b.is_empty() || b.starts_with([' ', ':']) => format!("The {a}{b}"),
                _ => n.to_string(),
            };
            v.insert(id.to_string(), n);
            id = ""
        }
    }
    v
}
/// Второй и следующие диски одной игры отдельными плитками не показываются
fn later(p: &Path) -> bool {
    let s = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    ["(disc ", "(disk ", "(cd ", "(диск "].iter().any(|k| s.split(k).nth(1).is_some_and(|r| r.starts_with(|c: char| ('2'..='9').contains(&c))))
}
/// PARAM.SFO: таблица ключей и значений PS3 и PS4
fn sfo(p: &Path) -> HashMap<String, String> {
    let b = fs::read(p).unwrap_or_default();
    let n = |i: usize, w: usize| b.get(i..i + w).map_or(0, |v| v.iter().rev().fold(0usize, |a, x| a << 8 | *x as usize));
    let mut v = HashMap::new();
    if !b.starts_with(b"\0PSF") {
        return v;
    }
    let cut = |i: usize, max: usize| {
        let s = b.get(i..i.saturating_add(max).min(b.len())).unwrap_or_default();
        String::from_utf8_lossy(s.split(|c| *c == 0).next().unwrap_or_default()).trim().replace('\n', " ")
    };
    for i in 0..n(16, 4).min(256) {
        let e = 20 + i * 16;
        // 0x0404 — число, остальное строки
        if n(e + 2, 2) != 0x404 {
            v.insert(cut(n(8, 4) + n(e, 2), 64), cut(n(12, 4) + n(e + 12, 4), n(e + 4, 4)));
        }
    }
    v
}
fn entry(name: &str, f: &Found, g: Game) -> Entry {
    Entry {
        name: name.into(),
        source: g.kind.console().into(),
        game: true,
        id: format!("emu:{}", g.path.display()),
        icon: f.exe.clone(),
        emu: Some(Arc::new(g)),
        ..Default::default()
    }
}
/// Сколько играли: номер диска, секунды, время последнего запуска
fn playtime(p: &Path) -> HashMap<String, (i64, i64)> {
    text(p)
        .lines()
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            Some((w.next()?.to_string(), (w.next()?.parse::<i64>().ok()? / 60, w.next()?.parse().ok()?)))
        })
        .collect()
}
fn discs(all: &[Found], extra: &[PathBuf]) -> Vec<Entry> {
    let file = dir().join("discs.json");
    let mut memo: HashMap<String, Option<Seen>> = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let was = memo.len();
    let owner = |c: u32| all.iter().find(|f| f.kind.retro() == c);
    let mut cache = HashMap::new();
    for f in all.iter().filter(|f| f.kind.retro() > 0) {
        for (k, v) in noted(&f.base, f.kind == Duck) {
            // настоящие сведения о PS1 знает только DuckStation
            if f.kind == Duck || !cache.contains_key(&k) {
                cache.insert(k, v);
            }
        }
    }
    let mut roots: Vec<(PathBuf, u8, u32)> = all.iter().filter(|f| f.kind.retro() > 0).flat_map(|f| f.dirs.iter().map(|d| (d.0.clone(), d.1, f.kind.retro()))).collect();
    roots.extend(extra.iter().map(|d| (d.clone(), 5, 0)));
    let (mut seen, mut out, mut names) = (HashSet::new(), vec![], HashMap::new());
    for (d, deep, from) in roots {
        let files = list(&d, deep);
        // дорожки, на которые ссылается cue, и диски из m3u сами по себе не игры
        let mut parts = HashSet::new();
        for p in files.iter().filter(|p| ["cue", "m3u"].contains(&ext(p).as_str())) {
            for l in text(p).lines().map(str::trim).filter(|l| !l.starts_with('#')) {
                let n = if ext(p) == "m3u" { Some(l) } else if l.to_uppercase().starts_with("FILE") { l.split('"').nth(1) } else { None };
                if let Some(n) = n.filter(|n| !n.is_empty()) {
                    parts.insert(low(&p.with_file_name(n)));
                }
            }
        }
        for p in files {
            let (e, key) = (ext(&p), low(&p));
            let whole = ["chd", "cso", "zso", "pbp", "gz"].contains(&e.as_str());
            if !whole && !["iso", "cue", "bin", "img", "m3u", "mdf"].contains(&e.as_str()) || parts.contains(&key) || later(&p) || seen.contains(&key) {
                continue;
            }
            let m = p.metadata().ok();
            let size = m.as_ref().map_or(0, |m| m.len());
            let s = if whole {
                let guess = if from > 0 { from } else if e == "pbp" || e == "chd" && size < 750 << 20 { 12 } else { 21 };
                Some(cache.get(&key).cloned().unwrap_or(Seen { console: guess, ..Default::default() })).filter(|_| size > 1 << 20)
            } else {
                let at = m.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |t| t.as_secs());
                memo.entry(format!("{key}|{size}|{at}")).or_insert_with(|| Disc::open(&p).and_then(|mut d| d.read())).clone()
            };
            let Some(mut s) = s else { continue };
            let Some(f) = owner(s.console) else { continue };
            if s.name.is_empty() {
                s.name = names.entry(s.console).or_insert_with(|| base_names(f)).get(&s.serial).cloned().unwrap_or_else(|| title(&p))
            }
            seen.insert(key);
            out.push(entry(&s.name, f, Game { kind: f.kind, exe: f.exe.clone(), path: p, serial: s.serial, hash: s.hash, ..Default::default() }))
        }
    }
    if memo.len() != was {
        let _ = fs::create_dir_all(dir());
        let _ = fs::write(file, serde_json::to_vec(&memo).unwrap_or_default());
    }
    for f in all.iter().filter(|f| f.kind.retro() > 0) {
        let t = playtime(&f.base.join(if f.kind == Duck { "playtime.dat" } else { "inis/playtime.dat" }));
        for e in out.iter_mut() {
            let g = e.emu.clone().unwrap_or_default();
            if let Some(v) = t.get(&g.serial).filter(|_| g.kind == f.kind) {
                (e.minutes, e.last) = *v
            }
        }
    }
    out
}
fn first_dir(d: &Path) -> Option<PathBuf> {
    fs::read_dir(d).ok()?.flatten().map(|e| e.path()).find(|p| p.is_dir())
}
fn pic(v: &[PathBuf]) -> PathBuf {
    v.iter().find(|p| p.is_file()).cloned().unwrap_or_default()
}
fn ps3(f: &Found, extra: &[PathBuf]) -> Vec<Entry> {
    let hdd = f.dirs.first().map(|d| d.0.clone()).unwrap_or_default();
    let mut homes: Vec<PathBuf> = vec![];
    for y in ["config/games.yml", "games.yml"] {
        // строки вида BLES00000: D:/Games/Name/
        homes.extend(text(&f.base.join(y)).lines().filter_map(|l| l.split_once(": ")).map(|x| PathBuf::from(x.1.trim().trim_matches(['"', '\''])).join("PS3_GAME")))
    }
    let subs = |d: &Path| fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>();
    homes.extend(subs(&hdd.join("game")));
    homes.extend(extra.iter().flat_map(|d| subs(d)).map(|d| d.join("PS3_GAME")));
    let mut seen = HashSet::new();
    let mut out = vec![];
    for d in homes {
        let (s, boot) = (sfo(&d.join("PARAM.SFO")), d.join("USRDIR/EBOOT.BIN"));
        let id = s.get("TITLE_ID").cloned().unwrap_or_default();
        let game = s.get("CATEGORY").is_some_and(|c| ["DG", "HG", "HM"].contains(&c.as_str()));
        if !game || !boot.is_file() || !seen.insert(id.clone()) {
            continue;
        }
        let set = first_dir(&d.join("TROPDIR")).and_then(|p| Some(hdd.join("home/00000001/trophy").join(p.file_name()?))).unwrap_or_default();
        let own = if set.as_os_str().is_empty() { PathBuf::new() } else { set.join("TROPUSR.DAT") };
        let mut e = entry(s.get("TITLE").unwrap_or(&id.clone()), f, Game { kind: Rpcs3, exe: f.exe.clone(), path: PathBuf::from(boot.to_string_lossy().replace('/', "\\")), serial: id, set, own, ..Default::default() });
        e.hero = pic(&[d.join("PIC1.PNG"), d.join("PIC0.PNG")]);
        if d.join("ICON0.PNG").is_file() {
            e.icon = d.join("ICON0.PNG")
        }
        out.push(e)
    }
    out
}
fn ps4(f: &Found, extra: &[PathBuf]) -> Vec<Entry> {
    let mut out: Vec<Entry> = vec![];
    let roots = f.dirs.iter().map(|d| d.0.clone()).chain(extra.iter().cloned());
    let deep = |d: PathBuf| fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect::<Vec<_>>();
    for d in roots.flat_map(deep).flat_map(|d| if d.join("eboot.bin").is_file() { vec![d] } else { deep(d) }) {
        let (sys, boot) = (d.join("sce_sys"), d.join("eboot.bin"));
        let s = sfo(&sys.join("param.sfo"));
        let id = s.get("TITLE_ID").cloned().unwrap_or_default();
        // обновления лежат рядом с игрой, у них категория gp
        if !boot.is_file() || id.is_empty() || !s.get("CATEGORY").is_some_and(|c| c.starts_with("gd")) || out.iter().any(|e| e.emu.as_ref().is_some_and(|g| g.serial == id)) {
            continue;
        }
        // номер набора трофеев записан в npbind.dat открытым текстом
        let bind = fs::read(sys.join("npbind.dat")).unwrap_or_default();
        let np = bind.windows(12).find(|w| w.starts_with(b"NPWR") && w[4..9].iter().all(u8::is_ascii_digit) && w[9] == b'_').map(|w| String::from_utf8_lossy(w).to_string());
        let new = np.as_ref().map(|n| f.base.join("trophy").join(n)).filter(|p| p.is_dir());
        let old = f.base.join("game_data").join(&id).join("TrophyFiles/trophy00");
        let (set, own) = match (&new, &np) {
            (Some(p), Some(n)) => {
                let users = fs::read_dir(f.base.join("home")).into_iter().flatten().flatten().map(|u| u.path().join("trophy").join(format!("{n}.xml")));
                (p.clone(), users.filter(|p| p.is_file()).max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok()).unwrap_or_default())
            }
            _ => (old.clone(), old.join("Xml/TROP.XML")),
        };
        let mut e = entry(s.get("TITLE").unwrap_or(&id.clone()), f, Game { kind: Shad, exe: f.exe.clone(), path: PathBuf::from(boot.to_string_lossy().replace('/', "\\")), serial: id, set, own, ..Default::default() });
        e.hero = pic(&[sys.join("pic1.png"), sys.join("pic0.png")]);
        if sys.join("icon0.png").is_file() {
            e.icon = sys.join("icon0.png")
        }
        out.push(e)
    }
    out
}
fn switch(f: &Found, extra: &[PathBuf]) -> Vec<Entry> {
    let mut seen = HashSet::new();
    let mut out = vec![];
    for (d, deep) in f.dirs.iter().cloned().chain(extra.iter().map(|d| (d.clone(), 3))) {
        for p in list(&d, deep) {
            if !["nsp", "xci"].contains(&ext(&p).as_str()) {
                continue;
            }
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
            // номер игры в скобках: у самой игры он кончается на 000, у обновлений и дополнений иначе
            let id = name.split(['[', ']']).find(|s| s.len() == 16 && s.bytes().all(|c| c.is_ascii_hexdigit())).map(str::to_uppercase);
            let tool = name.to_lowercase().contains("transfer tool");
            if tool || id.as_ref().is_some_and(|s| !s.ends_with("000")) || !seen.insert(id.clone().unwrap_or(low(&p))) {
                continue;
            }
            let mut e = entry(&title(&p), f, Game { kind: Switch, exe: f.exe.clone(), path: PathBuf::from(p.to_string_lossy().replace('/', "\\")), serial: id.clone().unwrap_or_default(), ..Default::default() });
            let icon = f.base.join("cache/game_list").join(format!("{}.jpeg", id.unwrap_or_default()));
            if icon.is_file() {
                e.icon = icon
            }
            out.push(e)
        }
    }
    out
}
/// Все игры найденных эмуляторов
pub fn find(extra: &[String], roms: &[String]) -> Vec<Entry> {
    let mut all: Vec<Found> = exes(extra).into_iter().map(|(k, p)| setup(k, p)).collect();
    let roms: Vec<PathBuf> = roms.iter().map(PathBuf::from).filter(|p| p.is_dir()).collect();
    let mut out = discs(&all, &roms);
    for f in &all {
        out.extend(match f.kind {
            Rpcs3 => ps3(f, &roms),
            Shad => ps4(f, &roms),
            Switch => switch(f, &roms),
            _ => vec![],
        })
    }
    let covers = dir().join("Covers");
    for e in &mut out {
        let g = e.emu.clone().unwrap_or_default();
        e.art = pic(&[covers.join(format!("{}.jpg", g.serial))]);
    }
    for f in &mut all {
        f.games = out.iter().filter(|e| e.emu.as_ref().is_some_and(|g| g.exe == f.exe)).count()
    }
    if let Ok(mut v) = FOUND.lock() {
        *v = all
    }
    out
}

/// Командная строка процесса: по ней видно, какую игру открыл эмулятор
fn command(pid: u32) -> Option<String> {
    #[link(name = "ntdll")]
    extern "system" {
        fn NtQueryInformationProcess(h: HANDLE, class: u32, out: *mut u8, len: u32, got: *mut u32) -> i32;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = vec![0u64; 8192];
        let mut n = 0;
        // 60 — ProcessCommandLineInformation: UNICODE_STRING и сам текст следом
        let ok = NtQueryInformationProcess(h, 60, b.as_mut_ptr().cast(), 65536, &mut n) >= 0;
        let _ = CloseHandle(h);
        let s = &*b.as_ptr().cast::<UNICODE_STRING>();
        (ok && !s.Buffer.is_null()).then(|| String::from_utf16_lossy(std::slice::from_raw_parts(s.Buffer.0, s.Length as usize / 2)))
    }
}
/// Какой игре принадлежит окно эмулятора
pub fn owner(lib: &[Entry], path: &str, title: &str, pid: u32) -> Option<usize> {
    let mine = |e: &Entry| e.emu.as_ref().is_some_and(|g| low(&g.exe) == path);
    if !is(path) || !lib.iter().any(mine) {
        return None;
    }
    let line = command(pid).unwrap_or_default().replace('/', "\\").to_lowercase();
    let title = title.to_lowercase();
    lib.iter()
        .position(|e| mine(e) && e.emu.as_ref().is_some_and(|g| line.contains(&low(&g.path))))
        // игру открыли из самого эмулятора: её название в заголовке окна
        .or_else(|| lib.iter().enumerate().filter(|(_, e)| mine(e) && title.contains(&e.name.to_lowercase())).max_by_key(|(_, e)| e.name.len()).map(|x| x.0))
}

/// Имя и ключ RetroAchievements. Ключ зашифрован Windows и читается только этим пользователем.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Account {
    pub user: String,
    pub key: String,
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Saved {
    user: String,
    key: Vec<u8>,
}
pub fn seal(b: &[u8], on: bool) -> Option<Vec<u8>> {
    unsafe {
        let i = CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 };
        let mut o = CRYPT_INTEGER_BLOB::default();
        if on {
            CryptProtectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o).ok()?
        } else {
            CryptUnprotectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o).ok()?
        }
        let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(o.pbData.cast())));
        Some(v)
    }
}
impl Account {
    pub fn read() -> Self {
        let s: Saved = fs::read(dir().join("retro.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let key = if s.key.is_empty() { None } else { seal(&s.key, false) };
        Self { user: s.user, key: key.and_then(|b| String::from_utf8(b).ok()).unwrap_or_default() }
    }
    pub fn save(&self) {
        let key = if self.key.is_empty() { vec![] } else { seal(self.key.as_bytes(), true).unwrap_or_default() };
        let _ = fs::create_dir_all(dir());
        let _ = fs::write(dir().join("retro.json"), serde_json::to_vec(&Saved { user: self.user.clone(), key }).unwrap_or_default());
    }
    pub fn ready(&self) -> bool {
        !self.user.is_empty() && !self.key.is_empty()
    }
}
pub fn good_user(s: &str) -> bool {
    (2..=20).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}
pub fn good_key(s: &str) -> bool {
    (24..=64).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric())
}
fn site() -> String {
    // подменный сайт нужен только проверке
    let test = std::env::var("ORBIT_RETRO").ok().filter(|s| s.starts_with("http://127.0.0.1:"));
    test.unwrap_or("https://retroachievements.org".into())
}
fn ask(path: &str) -> Option<serde_json::Value> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let d = dir().join("Retro");
    fs::create_dir_all(&d).ok()?;
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    serde_json::from_slice(&get(&format!("{}/{path}", site()), &d.join(format!("{}-{n}.part", std::process::id())))?).ok()
}
/// Подходят ли имя и ключ. Err — что сказать пользователю.
pub fn check(a: &Account) -> std::result::Result<u64, &'static str> {
    match ask(&format!("API/API_GetUserProfile.php?u={}&y={}", a.user, a.key)) {
        Some(v) if v["User"].is_string() => Ok(v["TotalPoints"].as_u64().unwrap_or(0)),
        _ if ask("dorequest.php?r=gameid&m=0").is_some() => Err("Сайт не принял имя или ключ"),
        _ => Err("Нет связи с RetroAchievements"),
    }
}
fn old(p: &Path, secs: u64) -> bool {
    p.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_none_or(|t| t.as_secs() > secs)
}
/// Только буквы и цифры: «Silent Hill 4: The Room» и «Silent Hill 4 The Room» — одна игра
fn plain(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}
/// Номер игры на сайте: по отпечатку диска, а если его нет — по точному названию
fn number(g: &Game, name: &str) -> Option<u64> {
    let d = dir().join("Retro");
    let file = d.join(format!("{}.id", g.key()));
    let was = text(&file).trim().parse::<u64>().ok();
    if let Some(n) = was.filter(|n| *n > 0 || !old(&file, 3 * 86400)) {
        return Some(n);
    }
    let mut id = 0;
    if !g.hash.is_empty() {
        id = ask(&format!("dorequest.php?r=gameid&m={}", g.hash))?["GameID"].as_u64()?
    }
    if id == 0 {
        let all = d.join(format!("list{}.json", g.kind.retro()));
        if old(&all, 30 * 86400) {
            let v = ask(&format!("dorequest.php?r=gameslist&c={}", g.kind.retro()))?;
            fs::write(&all, v["Response"].to_string()).ok()?
        }
        let v: HashMap<String, String> = serde_json::from_slice(&fs::read(&all).ok()?).ok()?;
        id = v.iter().find(|x| plain(x.1) == plain(name)).and_then(|x| x.0.parse().ok()).unwrap_or(0)
    }
    fs::write(&file, id.to_string()).ok()?;
    Some(id)
}
/// Скачивает достижения игры. true — на диске есть свежий ответ.
pub fn fetch(e: &Entry) -> bool {
    let (a, Some(g)) = (Account::read(), &e.emu) else { return false };
    if !g.retro() || !a.ready() {
        return false;
    }
    let Some(id) = number(g, &e.name) else { return false };
    if id == 0 {
        return true;
    }
    match ask(&format!("API/API_GetGameInfoAndUserProgress.php?g={id}&u={}&y={}", a.user, a.key)) {
        Some(v) if v["ID"].as_u64() == Some(id) => fs::write(dir().join("Retro").join(format!("{id}.json")), v.to_string()).is_ok(),
        _ => false,
    }
}
/// «2016-03-12 17:47:29» по Гринвичу
fn moment(s: &str) -> i64 {
    let v: Vec<i64> = s.split(['-', ' ', ':', 'T', '+', 'Z']).filter_map(|x| x.parse().ok()).collect();
    let [y, m, d, h, mi, s, ..] = v[..] else { return 0 };
    let (y, m) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) };
    (y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + d - 1 - 719468) * 86400 + h * 3600 + mi * 60 + s
}
fn cheevos(v: &serde_json::Value) -> Vec<Ach> {
    let all = v["NumDistinctPlayers"].as_f64().unwrap_or(0.);
    let list: Vec<&serde_json::Value> = v["Achievements"].as_object().map(|o| o.values().collect()).unwrap_or_default();
    let mut out: Vec<(i64, Ach)> = list
        .into_iter()
        .map(|a| {
            let s = |k: &str| a[k].as_str().unwrap_or_default().to_string();
            let when = [s("DateEarned"), s("DateEarnedHardcore")].iter().map(|s| moment(s)).filter(|t| *t > 0).min().unwrap_or(0);
            let ach = Ach {
                id: a["ID"].to_string(),
                name: s("Title"),
                desc: s("Description"),
                icon: format!("{}.png", s("BadgeName")),
                gray: format!("{}_lock.png", s("BadgeName")),
                done: when > 0,
                time: when,
                rarity: a["NumAwarded"].as_f64().filter(|_| all > 0.).map(|n| (n / all * 100.) as f32),
                ..Default::default()
            };
            (a["DisplayOrder"].as_i64().unwrap_or(0), ach)
        })
        .collect();
    out.sort_by_key(|x| (!x.1.done, -x.1.time, x.0));
    out.into_iter().map(|x| x.1).collect()
}
fn inner(s: &str, tag: &str) -> String {
    let s = s.split_once(&format!("<{tag}>")).and_then(|x| x.1.split_once(&format!("</{tag}>"))).map_or("", |x| x.0);
    s.trim().replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}
/// Список трофеев PS3 и PS4: номер, скрыт ли, вид, название и описание; у PS4 рядом отметка о получении
fn trophies(s: &str) -> Vec<(u32, Ach)> {
    s.split("<trophy ")
        .skip(1)
        .filter_map(|t| {
            let (head, body) = t.split_once('>')?;
            let at = |k: &str| format!(" {head}").split_once(&format!(" {k}=\"")).and_then(|x| x.1.split_once('"')).map(|x| x.0.to_string()).unwrap_or_default();
            let id: u32 = at("id").parse().ok()?;
            let grade = "BSGP".find(at("ttype").as_str()).filter(|_| !at("ttype").is_empty()).map_or(1, |n| n as u8 + 1);
            let done = at("unlockstate") == "true";
            let time = at("timestamp").parse::<i64>().unwrap_or(0);
            let body = body.split("</trophy>").next().unwrap_or_default();
            Some((id, Ach { id: id.to_string(), name: inner(body, "name"), desc: inner(body, "detail"), hidden: at("hidden") == "yes", grade, done, time: if done { time } else { 0 }, ..Default::default() }))
        })
        .collect()
}
/// TROPUSR.DAT: какие трофеи PS3 получены и когда
fn unlocked(b: &[u8]) -> HashMap<u32, i64> {
    let n = |i: usize, w: usize| b.get(i..i.saturating_add(w)).map_or(0u64, |v| v.iter().fold(0, |a, x| a << 8 | *x as u64));
    let mut v = HashMap::new();
    if n(0, 4) != 0x818F54AD {
        return v;
    }
    for t in 0..n(8, 4).min(16) as usize {
        let h = 0x30 + t * 32;
        if n(h, 4) != 6 {
            continue;
        }
        let (count, at) = (n(h + 12, 4).min(512) as usize, n(h + 16, 8) as usize);
        for i in 0..count {
            let e = at.saturating_add(i * 0x70);
            if n(e.saturating_add(20), 4) == 1 {
                // микросекунды от начала первого года
                v.insert(n(e + 16, 4) as u32, (n(e + 32, 8) / 1_000_000) as i64 - 62_135_596_800);
            }
        }
    }
    v
}
/// Достижения с диска, без сети
pub fn info(e: &Entry) -> Info {
    let Some(g) = &e.emu else { return Info::default() };
    let mut ach = vec![];
    match g.kind {
        Duck | Pcsx2 => {
            let d = dir().join("Retro");
            let id = text(&d.join(format!("{}.id", g.key())));
            if let Ok(v) = serde_json::from_slice(&fs::read(d.join(format!("{}.json", id.trim()))).unwrap_or_default()) {
                ach = cheevos(&v)
            }
        }
        Rpcs3 if !g.set.as_os_str().is_empty() => {
            let got = unlocked(&fs::read(&g.own).unwrap_or_default());
            ach = with_pics(trophies(&text(&g.set.join("TROPCONF.SFM"))), &g.set, |id, a| {
                if let Some(t) = got.get(&id) {
                    (a.done, a.time) = (true, (*t).max(0))
                }
            })
        }
        Shad => {
            let got: HashMap<u32, i64> = trophies(&text(&g.own)).into_iter().filter(|x| x.1.done).map(|x| (x.0, x.1.time)).collect();
            // русские названия, если они есть в игре
            let xml = pic(&["TROP_08.XML", "TROP_01.XML", "TROP.XML"].map(|n| g.set.join("Xml").join(n)));
            ach = with_pics(trophies(&text(&xml)), &g.set.join("Icons"), |id, a| {
                let t = got.get(&id);
                (a.done, a.time) = (t.is_some(), t.copied().unwrap_or(0))
            })
        }
        _ => {}
    }
    Info { ach, shots: vec![] }
}
fn with_pics(v: Vec<(u32, Ach)>, icons: &Path, mark: impl Fn(u32, &mut Ach)) -> Vec<Ach> {
    let mut v: Vec<Ach> = v
        .into_iter()
        .map(|(id, mut a)| {
            a.icon = pic(&[icons.join(format!("TROP{id:03}.PNG"))]).to_string_lossy().to_string();
            mark(id, &mut a);
            a
        })
        .collect();
    v.sort_by_key(|a| (!a.done, -a.time));
    v
}
/// Что написать на странице игры, когда достижений нет
pub fn why(e: &Entry) -> &'static str {
    let Some(g) = &e.emu else { return "" };
    if g.kind == Switch {
        return "У игр Switch достижений нет";
    }
    if !g.retro() {
        return "Трофеи появятся, когда вы хотя бы раз запустите эту игру в эмуляторе. Есть они не у всех игр";
    }
    if !Account::read().ready() {
        return "Подключите RetroAchievements: Система, раздел «Эмуляторы»";
    }
    match text(&dir().join("Retro").join(format!("{}.id", g.key()))).trim() {
        "" => "Ищу игру на RetroAchievements…",
        "0" => "На RetroAchievements нет этой версии игры",
        _ => "Для этой игры на RetroAchievements пока нет достижений",
    }
}
/// Значок достижения: файл трофея на диске или картинка с сайта
pub fn badge(name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    if p.is_absolute() {
        return p.is_file().then(|| p.to_path_buf());
    }
    let id = name.strip_suffix(".png")?;
    if !id.trim_end_matches("_lock").bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let host = if site().starts_with("https") { "https://media.retroachievements.org".into() } else { site() };
    save(&format!("{host}/Badge/{name}"), &dir().join("Badges").join(format!("ra_{name}")))
}
/// Скачивает картинку один раз
fn save(url: &str, to: &Path) -> Option<PathBuf> {
    if to.is_file() {
        return Some(to.to_path_buf());
    }
    fs::create_dir_all(to.parent()?).ok()?;
    let b = get(url, &to.with_extension("part"))?;
    if !b.starts_with(&[0xff, 0xd8]) && !b.starts_with(b"\x89PNG") {
        return None;
    }
    fs::write(to, b).ok()?;
    Some(to.to_path_buf())
}
/// Обложка по номеру диска из открытых собраний, на которые ссылаются и сами эмуляторы
pub fn cover(e: &Entry) -> Option<PathBuf> {
    let g = e.emu.as_ref().filter(|g| g.retro() && !g.serial.is_empty())?;
    let d = dir().join("Covers");
    let (to, none) = (d.join(format!("{}.jpg", g.serial)), d.join(format!("{}.none", g.serial)));
    if none.is_file() && !old(&none, 30 * 86400) {
        return None;
    }
    let host = if site().starts_with("https") { "https://raw.githubusercontent.com".into() } else { site() };
    let set = if g.kind == Duck { "psx" } else { "ps2" };
    let got = save(&format!("{host}/xlenore/{set}-covers/main/covers/default/{}.jpg", g.serial), &to);
    if got.is_none() {
        let _ = fs::write(none, "");
    }
    got
}
/// Текст из буфера обмена
pub fn pasted() -> String {
    use windows::Win32::System::{DataExchange::*, Memory::*};
    unsafe {
        if OpenClipboard(None).is_err() {
            return String::new();
        }
        let s = GetClipboardData(13).ok().and_then(|h| {
            let h = HGLOBAL(h.0);
            let p = GlobalLock(h).cast::<u16>();
            let n = GlobalSize(h) / 2;
            let s = (!p.is_null()).then(|| String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
            let _ = GlobalUnlock(h);
            s
        });
        let _ = CloseClipboard();
        s.unwrap_or_default().split('\0').next().unwrap_or_default().trim().to_string()
    }
}

/// Следит за достижениями игры, открытой в эмуляторе
#[derive(Default)]
pub struct Watch {
    e: Option<Entry>,
    known: Option<HashSet<String>>,
    stamp: Option<SystemTime>,
    at: Option<Instant>,
    rx: Option<Receiver<Vec<Ach>>>,
}
impl Watch {
    /// Вызывать раз в секунду. Игра закрыта — последняя проверка и отдых.
    pub fn poll(&mut self, e: Option<&Entry>) -> Vec<Ach> {
        let id = |e: Option<&Entry>| e.map(|e| e.id.clone());
        let e = e.filter(|e| e.emu.is_some());
        if e.is_some() && id(e) != id(self.e.as_ref()) {
            *self = Self { e: e.cloned(), ..Default::default() }
        }
        let Some(me) = self.e.clone() else { return vec![] };
        let g = me.emu.clone().unwrap_or_default();
        let last = e.is_none();
        let list = if g.retro() {
            // без достижений в самом эмуляторе сайт ничего нового не узнает
            let on = found().iter().any(|f| f.kind == g.kind && f.ach == Some(true));
            if !on {
                self.e = None;
                return vec![];
            }
            if self.rx.is_none() && (last || self.at.is_none_or(|t| t.elapsed() > Duration::from_secs(30))) {
                self.at = Some(Instant::now());
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let ok = fetch(&me);
                    let _ = tx.send(if ok { info(&me).ach } else { vec![] });
                });
                self.rx = Some(rx);
                if last {
                    self.e = None
                }
            }
            match self.rx.as_ref().map(|r| r.try_recv()) {
                Some(Ok(v)) => {
                    self.rx = None;
                    v
                }
                Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                    self.rx = None;
                    vec![]
                }
                _ => vec![],
            }
        } else {
            let t = g.own.metadata().and_then(|m| m.modified()).ok();
            if last {
                self.e = None
            }
            if t == self.stamp && self.known.is_some() {
                return vec![];
            }
            self.stamp = t;
            info(&me).ach
        };
        if list.is_empty() {
            // у игры ещё нет файла трофеев: первый полученный не должен потеряться
            if !g.retro() {
                self.known.get_or_insert_with(HashSet::new);
            }
            return vec![];
        }
        self.sift(list, now())
    }
    fn sift(&mut self, list: Vec<Ach>, now: i64) -> Vec<Ach> {
        let done: Vec<Ach> = list.into_iter().filter(|a| a.done).collect();
        let first = self.known.is_none();
        let known = self.known.get_or_insert_with(HashSet::new);
        let mut new: Vec<Ach> = done.into_iter().filter(|a| known.insert(a.id.clone())).filter(|a| !first && (a.time == 0 || now - a.time < 900)).collect();
        new.truncate(8);
        new.reverse();
        new
    }
}
#[cfg(test)]
#[path = "emu_tests.rs"]
mod tests;
