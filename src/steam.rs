//! Локальные данные Steam: достижения, время в игре, скриншоты. Без ключа API и без сети.
use crate::catalog::{files, steam_root};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    time::{Instant, SystemTime},
};

#[derive(Debug, Clone)]
pub enum V {
    Map(Vec<(String, V)>),
    Str(String),
    Int(i64),
}
impl V {
    pub fn get(&self, k: &str) -> Option<&V> {
        match self {
            V::Map(m) => m.iter().find(|x| x.0.eq_ignore_ascii_case(k)).map(|x| &x.1),
            _ => None,
        }
    }
    pub fn path(&self, p: &[&str]) -> Option<&V> {
        p.iter().try_fold(self, |v, k| v.get(k))
    }
    pub fn items(&self) -> &[(String, V)] {
        match self {
            V::Map(m) => m,
            _ => &[],
        }
    }
    pub fn str(&self) -> &str {
        match self {
            V::Str(s) => s,
            _ => "",
        }
    }
    pub fn int(&self) -> i64 {
        match self {
            V::Int(i) => *i,
            V::Str(s) => s.parse().unwrap_or(0),
            _ => 0,
        }
    }
}
/// Двоичный KeyValues (файлы appcache/stats)
pub fn binary(b: &[u8]) -> Option<V> {
    fn text(b: &[u8], p: &mut usize) -> Option<String> {
        let n = b.get(*p..)?.iter().position(|x| *x == 0)?;
        let s = String::from_utf8_lossy(&b[*p..*p + n]).into_owned();
        *p += n + 1;
        Some(s)
    }
    fn map(b: &[u8], p: &mut usize, depth: u8) -> Option<V> {
        if depth > 24 {
            return None;
        }
        let mut out = vec![];
        while *p < b.len() {
            let t = b[*p];
            *p += 1;
            if t == 8 || t == 11 {
                break;
            }
            let k = text(b, p)?;
            let v = match t {
                0 => map(b, p, depth + 1)?,
                1 => V::Str(text(b, p)?),
                2..=4 | 6 => {
                    let raw: [u8; 4] = b.get(*p..*p + 4)?.try_into().ok()?;
                    *p += 4;
                    V::Int(if t == 3 {
                        f32::from_le_bytes(raw) as i64
                    } else {
                        i32::from_le_bytes(raw) as i64
                    })
                }
                7 | 10 => {
                    let raw: [u8; 8] = b.get(*p..*p + 8)?.try_into().ok()?;
                    *p += 8;
                    V::Int(i64::from_le_bytes(raw))
                }
                _ => return None,
            };
            out.push((k, v));
        }
        Some(V::Map(out))
    }
    map(b, &mut 0, 0)
}
/// Текстовый VDF
pub fn vdf(s: &str) -> V {
    fn token(it: &mut std::iter::Peekable<std::str::Chars>) -> Option<(bool, String)> {
        loop {
            match it.next()? {
                '"' => {
                    let mut o = String::new();
                    while let Some(c) = it.next() {
                        match c {
                            '"' => break,
                            '\\' => o.extend(it.next()),
                            c => o.push(c),
                        }
                    }
                    return Some((true, o));
                }
                c @ ('{' | '}') => return Some((false, c.into())),
                '/' if it.peek() == Some(&'/') => while it.next().is_some_and(|c| c != '\n') {},
                _ => {}
            }
        }
    }
    fn map(it: &mut std::iter::Peekable<std::str::Chars>, depth: u8) -> V {
        let mut out = vec![];
        while let Some((q, k)) = token(it) {
            if !q {
                break;
            }
            match token(it) {
                Some((true, v)) => out.push((k, V::Str(v))),
                Some((false, b)) if b == "{" && depth < 40 => out.push((k, map(it, depth + 1))),
                _ => break,
            }
        }
        V::Map(out)
    }
    map(&mut s.chars().peekable(), 0)
}

#[derive(Clone, Debug, Default)]
pub struct Ach {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub icon: String,
    pub gray: String,
    pub hidden: bool,
    pub done: bool,
    pub time: i64,
    /// Доля игроков, у которых есть это достижение, %
    pub rarity: Option<f32>,
    pub cur: i64,
    pub max: i64,
    /// Вид трофея PlayStation: 1 бронза … 4 платина, 0 — судим по редкости
    pub grade: u8,
}
impl Ach {
    /// 0 бронза, 1 серебро, 2 золото
    pub fn tier(&self) -> usize {
        if self.grade > 0 {
            return (self.grade as usize - 1).min(3);
        }
        match self.rarity {
            Some(v) if v < 10. => 2,
            Some(v) if v < 30. => 1,
            _ => 0,
        }
    }
}
#[derive(Clone, Default)]
pub struct Info {
    pub ach: Vec<Ach>,
    pub shots: Vec<PathBuf>,
}
impl Info {
    pub fn done(&self) -> usize {
        self.ach.iter().filter(|a| a.done).count()
    }
}
#[derive(Clone)]
pub struct Steam {
    pub root: PathBuf,
    pub user: u64,
}
impl Steam {
    pub fn open() -> Option<Self> {
        let root = steam_root()?;
        let active = crate::catalog::reg_u32(r"Software\Valve\Steam\ActiveProcess", "ActiveUser")
            .unwrap_or(0) as u64;
        let user = if active > 0 {
            active
        } else {
            let t = vdf(&fs::read_to_string(root.join("config/loginusers.vdf")).ok()?);
            let last = t
                .get("users")?
                .items()
                .iter()
                .max_by_key(|u| u.1.get("timestamp").map_or(0, V::int))?;
            last.0.parse::<u64>().ok()?.checked_sub(76561197960265728)?
        };
        Some(Self { root, user })
    }
    fn stats(&self, app: u32) -> PathBuf {
        self.root
            .join(format!("appcache/stats/UserGameStats_{}_{app}.bin", self.user))
    }
    /// appid -> (минут в игре, последний запуск)
    pub fn played(&self) -> HashMap<u32, (i64, i64)> {
        let p = self
            .root
            .join(format!("userdata/{}/config/localconfig.vdf", self.user));
        let t = vdf(&String::from_utf8_lossy(&fs::read(p).unwrap_or_default()));
        t.path(&["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"])
            .map(|a| {
                a.items()
                    .iter()
                    .filter_map(|(k, v)| {
                        let n = |s| v.get(s).map_or(0, V::int);
                        Some((k.parse().ok()?, (n("Playtime"), n("LastPlayed"))))
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
    pub fn fortnight(&self) -> i64 {
        let p = self.root.join(format!("userdata/{}/config/localconfig.vdf", self.user));
        let t = vdf(&String::from_utf8_lossy(&fs::read(p).unwrap_or_default()));
        t.path(&["UserLocalConfigStore", "Software", "Valve", "Steam", "apps"])
            .map_or(0, |a| a.items().iter().map(|(_, v)| v.get("Playtime2wks").map_or(0, V::int)).sum())
    }
    pub fn info(&self, app: u32) -> Info {
        let mut shots: Vec<_> = files(
            &self
                .root
                .join(format!("userdata/{}/760/remote/{app}/screenshots", self.user)),
            0,
        )
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e == "jpg" || e == "png"))
        .collect();
        shots.sort();
        shots.reverse();
        shots.truncate(30);
        Info {
            ach: self.achievements(app).unwrap_or_default(),
            shots,
        }
    }
    pub fn achievements(&self, app: u32) -> Option<Vec<Ach>> {
        self.read(app).map(|v| v.1)
    }
    /// Название игры и её достижения
    pub fn read(&self, app: u32) -> Option<(String, Vec<Ach>)> {
        let schema = binary(
            &fs::read(
                self.root
                    .join(format!("appcache/stats/UserGameStatsSchema_{app}.bin")),
            )
            .ok()?,
        )?;
        let user = fs::read(self.stats(app)).ok().and_then(|b| binary(&b));
        let user = user.as_ref().and_then(|u| u.get("cache"));
        let groups = schema.get(&app.to_string())?.get("stats")?;
        let value = |name: &str| {
            groups
                .items()
                .iter()
                .find(|g| g.1.get("name").is_some_and(|n| n.str() == name))
                .and_then(|g| user?.path(&[&g.0, "data"]))
                .map_or(0, V::int)
        };
        let rare = self.rarity(app);
        let mut out = vec![];
        for (gid, g) in groups.items() {
            let Some(bits) = g.get("bits") else { continue };
            let mask = user
                .and_then(|u| u.path(&[gid, "data"]))
                .map_or(0, V::int) as u32;
            for (bit, a) in bits.items() {
                let Ok(n) = bit.parse::<u32>() else { continue };
                let show = |k: &str| {
                    a.path(&["display", k])
                        .map(|v| {
                            ["russian", "english"]
                                .iter()
                                .filter_map(|l| v.get(l))
                                .map(V::str)
                                .find(|s| !s.is_empty())
                                .unwrap_or(v.str())
                                .to_string()
                        })
                        .unwrap_or_default()
                };
                let id = a.get("name").map_or("", V::str).to_string();
                let max = a.path(&["progress", "max_val"]).map_or(0, V::int);
                let done = n < 32 && mask >> n & 1 == 1;
                out.push(Ach {
                    name: show("name"),
                    desc: show("desc"),
                    icon: show("icon"),
                    gray: show("icon_gray"),
                    hidden: a.path(&["display", "hidden"]).map_or(0, V::int) != 0,
                    done,
                    time: user
                        .and_then(|u| u.path(&[gid, "AchievementTimes", bit]))
                        .map_or(0, V::int),
                    rarity: rare.get(&id).copied(),
                    cur: if max > 0 {
                        a.path(&["progress", "value", "operand1"])
                            .map_or(0, |s| value(s.str()))
                            .min(max)
                    } else {
                        0
                    },
                    max,
                    id,
                    grade: 0,
                });
            }
        }
        // сначала свежие полученные, затем самые достижимые
        out.sort_by(|a, b| {
            b.done
                .cmp(&a.done)
                .then(b.time.cmp(&a.time))
                .then(b.rarity.unwrap_or(0.).total_cmp(&a.rarity.unwrap_or(0.)))
        });
        let name = schema.get(&app.to_string()).and_then(|a| a.get("gamename")).map_or("", V::str);
        Some((name.to_string(), out))
    }
    fn rarity(&self, app: u32) -> HashMap<String, f32> {
        let mut m = HashMap::new();
        let p = self.root.join(format!(
            "userdata/{}/config/librarycache/{app}.json",
            self.user
        ));
        let Ok(v) = serde_json::from_slice::<serde_json::Value>(&fs::read(p).unwrap_or_default())
        else {
            return m;
        };
        for e in v.as_array().into_iter().flatten() {
            let d = &e[1]["data"];
            if e[0] == "achievements" {
                for k in ["vecHighlight", "vecUnachieved", "vecAchievedHidden"] {
                    for a in d[k].as_array().into_iter().flatten() {
                        if let (Some(id), Some(f)) = (a["strID"].as_str(), a["flAchieved"].as_f64()) {
                            m.insert(id.into(), f as f32);
                        }
                    }
                }
            }
            if e[0] == "achievementmap" {
                let Ok(list) =
                    serde_json::from_str::<serde_json::Value>(d.as_str().unwrap_or("[]"))
                else {
                    continue;
                };
                for a in list.as_array().into_iter().flatten() {
                    for x in a[1].as_array().into_iter().flatten() {
                        if let (Some(id), Some(f)) = (x[0].as_str(), x[1]["flAchieved"].as_f64()) {
                            m.entry(id.into()).or_insert(f as f32);
                        }
                    }
                }
            }
        }
        // ноль здесь значит «неизвестно»: так Steam записывает часть скрытых достижений
        m.retain(|_, v| *v > 0.);
        m
    }
    /// Названия игр так, как их показывает сам Steam
    pub fn names(&self) -> HashMap<u32, String> {
        let mut m = HashMap::new();
        for p in crate::catalog::files(&self.root.join("appcache/appinfo"), 0) {
            app_names(&fs::read(p).unwrap_or_default(), &mut m)
        }
        m.into_iter().map(|(k, v)| (k, v.0)).collect()
    }
    /// Все купленные игры: номера из лицензий, названия и тип из кэша Steam
    pub fn owned(&self) -> Vec<(u32, String)> {
        let ids = packages(&fs::read(self.root.join("appcache/packageinfo.vdf")).unwrap_or_default());
        let mut m = HashMap::new();
        for p in crate::catalog::files(&self.root.join("appcache/appinfo"), 0) {
            app_names(&fs::read(p).unwrap_or_default(), &mut m)
        }
        let mut v: Vec<(u32, String)> = m.into_iter().filter(|(k, (n, t))| ids.contains(k) && t == "game" && !n.is_empty()).map(|(k, (n, _))| (k, n)).collect();
        v.sort_by_key(|x| x.1.to_lowercase());
        v
    }
}
impl Steam {
    /// Название и папка игры так, как их знает сам Steam
    pub fn place(&self, app: u32) -> Option<(String, String)> {
        crate::catalog::files(&self.root.join("appcache/appinfo"), 0).into_iter().find_map(|p| place(&fs::read(p).ok()?, app))
    }
}
fn place(b: &[u8], app: u32) -> Option<(String, String)> {
    let at = find(b, 0, b.len(), b"appinfo\0appid\0")?;
    let key = |tag: u8, name: &[u8]| {
        let n = b[at..].split(|c| *c == 0).position(|s| s == name)? as u32;
        Some([&[tag][..], &n.to_le_bytes()].concat())
    };
    // запись игры: номер, за ним сразу раздел common
    let (id, common) = (key(2, b"appid")?, key(0, b"common")?);
    let head = |p: usize| b.get(p + 9..p + 14) == Some(&common[..]);
    let mine = [&id[..], &app.to_le_bytes(), &common].concat();
    let from = find(b, 0, b.len(), &mine)? + 9;
    let mut to = from;
    loop {
        match find(b, to, b.len(), &id) {
            Some(i) if head(i) => break to = i,
            Some(i) => to = i + 1,
            None => break to = b.len(),
        }
    }
    let text = |k: Vec<u8>| {
        let j = find(b, from, to, &k)? + 5;
        String::from_utf8(b[j..to].split(|c| *c == 0).next()?.to_vec()).ok().filter(|s| !s.is_empty())
    };
    Some((text(key(1, b"name")?)?, text(key(1, b"installdir")?)?))
}
/// Номера приложений из всех лицензий, кроме служебной нулевой
fn packages(b: &[u8]) -> HashSet<u32> {
    let mut out = HashSet::new();
    let num = |p: usize| b.get(p..p + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    let (tag, list) = (b"\x02packageid\0", b"\0appids\0");
    let mut p = 0;
    while let Some(i) = find(b, p, b.len(), tag) {
        p = i + tag.len();
        let Some(id) = num(p) else { break };
        let next = find(b, p, b.len(), tag).unwrap_or(b.len());
        let Some(mut q) = find(b, p, next, list).map(|j| j + list.len()).filter(|_| id != 0) else { continue };
        // записи вида: тип 2, номер по порядку текстом, ноль, номер приложения
        while b.get(q) == Some(&2) {
            let Some(z) = b[q..].iter().position(|c| *c == 0) else { break };
            let Some(app) = num(q + z + 1) else { break };
            out.insert(app);
            q += z + 5
        }
    }
    out
}
/// Состояние установки одной игры
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loading {
    pub app: u32,
    pub name: String,
    pub got: u64,
    pub all: u64,
    pub ready: bool,
    pub paused: bool,
}
impl Loading {
    pub fn share(&self) -> f32 {
        if self.all > 0 { (self.got as f32 / self.all as f32).min(1.) } else { 0. }
    }
}
fn loading(s: &str) -> Option<Loading> {
    let v = vdf(s);
    let v = v.get("AppState")?;
    let n = |k: &str| v.get(k).map_or(0, |x| x.int());
    let flags = n("StateFlags");
    Some(Loading {
        app: n("appid") as u32,
        name: v.get("name")?.str().into(),
        got: n("BytesDownloaded") as u64,
        all: n("BytesToDownload") as u64,
        ready: flags & 4 != 0,
        paused: flags & 512 != 0,
    })
}
/// Сколько места занимает каждая установленная игра
pub fn sizes() -> HashMap<u32, u64> {
    let one = |p: PathBuf| {
        let v = vdf(&fs::read_to_string(p).ok()?);
        let v = v.get("AppState")?;
        Some((v.get("appid")?.int() as u32, v.get("SizeOnDisk")?.int() as u64))
    };
    let acf = |p: &PathBuf| p.extension().is_some_and(|e| e == "acf");
    crate::catalog::steam_libs().into_iter().flat_map(|l| files(&l.join("steamapps"), 0)).filter(acf).filter_map(one).collect()
}
/// Следит за папками Steam: какие игры ставятся и какие стали готовы.
pub struct Loads {
    rx: std::sync::mpsc::Receiver<(Vec<Loading>, Vec<Loading>)>,
}
impl Loads {
    /// calm — идёт игра, проверять можно реже
    pub fn start(calm: std::sync::Arc<std::sync::atomic::AtomicBool>) -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut seen: HashMap<PathBuf, (SystemTime, Loading)> = HashMap::new();
            let mut was: Option<Vec<Loading>> = None;
            loop {
                let mut now = HashMap::new();
                for p in crate::catalog::steam_libs().into_iter().flat_map(|l| files(&l.join("steamapps"), 0)) {
                    if !p.extension().is_some_and(|e| e == "acf") {
                        continue;
                    }
                    let Ok(t) = p.metadata().and_then(|m| m.modified()) else { continue };
                    let v = match seen.remove(&p) {
                        Some(v) if v.0 == t => Some(v),
                        _ => fs::read_to_string(&p).ok().and_then(|s| loading(&s)).map(|l| (t, l)),
                    };
                    if let Some(v) = v {
                        now.insert(p, v);
                    }
                }
                seen = now;
                let mut active: Vec<Loading> = seen.values().map(|v| v.1.clone()).filter(|l| !l.ready).collect();
                active.sort_by_key(|l| l.app);
                if was.as_ref() != Some(&active) {
                    // готовы те, что раньше ставились, а теперь лежат на диске
                    let done = was.iter().flatten().filter(|l| seen.values().any(|v| v.1.app == l.app && v.1.ready)).cloned().collect();
                    if tx.send((active.clone(), done)).is_err() {
                        return;
                    }
                    was = Some(active)
                }
                let calm = calm.load(std::sync::atomic::Ordering::Relaxed);
                std::thread::sleep(std::time::Duration::from_secs(if calm { 15 } else { 3 }))
            }
        });
        Self { rx }
    }
    /// (ставятся сейчас, только что готовы)
    pub fn poll(&self) -> Option<(Vec<Loading>, Vec<Loading>)> {
        self.rx.try_recv().ok()
    }
}
fn find(b: &[u8], from: usize, to: usize, what: &[u8]) -> Option<usize> {
    b.get(from..to.min(b.len()))?.windows(what.len()).position(|w| w == what).map(|i| i + from)
}
/// Кусок кэша appinfo: ключи записаны номерами, а их список лежит в этом же файле
fn app_names(b: &[u8], out: &mut HashMap<u32, (String, String)>) {
    let Some(at) = find(b, 0, b.len(), b"appinfo\0appid\0") else { return };
    let key = |tag: u8, name: &[u8]| {
        let n = b[at..].split(|c| *c == 0).position(|s| s == name)? as u32;
        Some([&[tag][..], &n.to_le_bytes()].concat())
    };
    let (Some(app), Some(common), Some(name)) = (key(2, b"appid"), key(0, b"common"), key(1, b"name")) else { return };
    let kind = key(1, b"type");
    let mut p = 0;
    while let Some(i) = find(b, p, b.len(), &app) {
        p = i + 9;
        if b.get(p..p + 5) != Some(&common[..]) {
            p = i + 1;
            continue;
        }
        let id = u32::from_le_bytes(b[i + 5..i + 9].try_into().unwrap());
        // название ищем только внутри записи этой игры
        let next = find(b, p, b.len(), &app).unwrap_or(b.len());
        if let Some(j) = find(b, p, next.min(p + 3000), &name) {
            let text = |j: usize| String::from_utf8_lossy(b[j + 5..].split(|c| *c == 0).next().unwrap_or_default()).into_owned();
            let t = kind.as_ref().and_then(|k| find(b, p, next.min(p + 3000), k)).map(text).unwrap_or_default();
            out.insert(id, (text(j), t.to_lowercase()));
        }
    }
}
/// Открыт ли сам Steam
pub fn awake() -> bool {
    use windows::Win32::{Foundation::CloseHandle, System::Threading::*};
    let pid = crate::catalog::reg_u32(r"Software\Valve\Steam\ActiveProcess", "pid").unwrap_or(0);
    // номер мог остаться от прошлого запуска и достаться другой программе
    pid != 0
        && unsafe {
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
            let p = crate::system::image(h);
            let _ = CloseHandle(h);
            p.is_some_and(|p| p.to_string_lossy().to_lowercase().ends_with("steam.exe"))
        }
}
pub fn running() -> u32 {
    crate::catalog::reg_u32(r"Software\Valve\Steam", "RunningAppID").unwrap_or(0)
}

/// Следит за файлом статистики запущенной игры и сообщает о новых достижениях.
#[derive(Default)]
pub struct Watch {
    app: u32,
    steam: Option<Steam>,
    known: HashSet<String>,
    stamp: Option<SystemTime>,
    since: Option<Instant>,
}
impl Watch {
    fn stamp(&self) -> Option<SystemTime> {
        self.steam
            .as_ref()?
            .stats(self.app)
            .metadata()
            .ok()?
            .modified()
            .ok()
    }
    pub fn start(&mut self, steam: Option<Steam>, app: u32) {
        self.app = app;
        self.steam = steam;
        self.stamp = self.stamp();
        self.known = self
            .steam
            .as_ref()
            .and_then(|s| s.achievements(app))
            .unwrap_or_default()
            .into_iter()
            .filter(|a| a.done)
            .map(|a| a.id)
            .collect();
        self.since = None;
    }
    /// Вызывать примерно раз в секунду.
    pub fn poll(&mut self, now: u32) -> Vec<(u32, Ach)> {
        if now != 0 && now != self.app {
            self.start(Steam::open(), now);
            return vec![];
        }
        if self.app == 0 {
            return vec![];
        }
        if now == 0 {
            // после выхода Steam может дописать файл с задержкой
            if self.since.get_or_insert_with(Instant::now).elapsed().as_secs() > 25 {
                self.app = 0;
                return vec![];
            }
        } else {
            self.since = None;
        }
        self.check()
    }
    pub fn check(&mut self) -> Vec<(u32, Ach)> {
        let t = self.stamp();
        if t == self.stamp {
            return vec![];
        }
        let Some(list) = self.steam.as_ref().and_then(|s| s.achievements(self.app)) else {
            return vec![];
        };
        self.stamp = t;
        let new: Vec<_> = list
            .into_iter()
            .filter(|a| a.done && !self.known.contains(&a.id))
            .collect();
        self.known.extend(new.iter().map(|a| a.id.clone()));
        // Слияние с облаком может принести десятки старых достижений — их не показываем
        let now = crate::catalog::now();
        let mut new: Vec<_> = new
            .into_iter()
            .filter(|a| a.time == 0 || now - a.time < 900)
            .map(|a| (self.app, a))
            .collect();
        new.truncate(8);
        new.reverse();
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn put(b: &mut Vec<u8>, t: u8, k: &str) {
        b.push(t);
        b.extend(k.as_bytes());
        b.push(0);
    }
    fn stats(mask: i32, times: &[(u32, i32)]) -> Vec<u8> {
        let mut b = vec![];
        put(&mut b, 0, "cache");
        put(&mut b, 0, "1");
        put(&mut b, 2, "data");
        b.extend(mask.to_le_bytes());
        put(&mut b, 0, "AchievementTimes");
        for (k, t) in times {
            put(&mut b, 2, &k.to_string());
            b.extend(t.to_le_bytes());
        }
        b.extend([8, 8, 8, 8]);
        b
    }
    #[test]
    fn unlock_is_reported_once() {
        let root = std::env::temp_dir().join(format!("orbit-steam-{}", std::process::id()));
        fs::create_dir_all(root.join("appcache/stats")).unwrap();
        let mut s = vec![];
        put(&mut s, 0, "42");
        put(&mut s, 0, "stats");
        put(&mut s, 0, "1");
        put(&mut s, 0, "bits");
        for i in 0..3 {
            put(&mut s, 0, &i.to_string());
            put(&mut s, 1, "name");
            s.extend(format!("A{i}\0").bytes());
            put(&mut s, 0, "display");
            put(&mut s, 0, "name");
            put(&mut s, 1, "russian");
            s.extend("Первый\0".bytes());
            s.extend([8, 8, 8]);
        }
        s.extend([8, 8, 8, 8, 8]);
        fs::write(root.join("appcache/stats/UserGameStatsSchema_42.bin"), s).unwrap();
        let steam = Steam { root: root.clone(), user: 7 };
        let f = steam.stats(42);
        let now = crate::catalog::now() as i32;
        fs::write(&f, stats(1, &[(0, 100)])).unwrap();
        let mut w = Watch::default();
        w.start(Some(steam), 42);
        assert!(w.check().is_empty());
        std::thread::sleep(std::time::Duration::from_millis(30));
        // новое достижение (бит 2) + старое из облака (бит 1)
        fs::write(&f, stats(7, &[(0, 100), (1, 200), (2, now)])).unwrap();
        let got = w.check();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].1.id.as_str(), got[0].1.name.as_str()), ("A2", "Первый"));
        assert!(w.check().is_empty());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn names_come_from_the_app_cache() {
        let n = |v: u32| v.to_le_bytes();
        let mut b = vec![];
        for (id, name, extra) in [(730u32, "Counter-Strike 2", true), (10, "Игра", false)] {
            b.extend([&[2][..], &n(1), &n(id), &[0], &n(2)].concat());
            if extra {
                b.extend([&[1][..], &n(4), b"x\0"].concat())
            }
            b.extend([&[1][..], &n(3), name.as_bytes(), &[0, 8, 8]].concat());
        }
        b.extend(b"appinfo\0appid\0common\0name\0type\0");
        let mut m = HashMap::new();
        app_names(&b, &mut m);
        assert_eq!((m.len(), m[&730].0.as_str(), m[&10].0.as_str()), (2, "Counter-Strike 2", "Игра"));
        // обрезанный файл не роняет программу
        (0..b.len()).for_each(|i| app_names(&b[..i], &mut HashMap::new()));
    }
    #[test]
    fn text_vdf() {
        let v = vdf("\"a\"\n{\n \"b\" \"D:\\\\x\"\n \"c\" { \"d\" \"5\" }\n}");
        assert_eq!(v.path(&["a", "b"]).unwrap().str(), "D:\\x");
        assert_eq!(v.path(&["A", "C", "D"]).unwrap().int(), 5);
    }
}
#[cfg(test)]
mod library {
    use super::*;
    #[test]
    fn licences_and_downloads() {
        let mut b = b"\0\x02packageid\0".to_vec();
        b.extend(0u32.to_le_bytes());
        b.extend(b"\0appids\0\x020\0\x63\0\0\0\x08");
        b.extend(b"\x02packageid\0");
        b.extend(77u32.to_le_bytes());
        b.extend(b"\0appids\0\x020\0\x07\0\0\0\x021\0\x01\x02\0\0\x08\0depotids\0\x020\0\x09\0\0\0\x08");
        let mut v: Vec<u32> = packages(&b).into_iter().collect();
        v.sort();
        assert_eq!(v, [7, 513]);
        // оборванный файл не мешает
        for n in 0..b.len() {
            packages(&b[..n]);
        }
        let s = |f: u32| format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"7\"\n\t\"name\"\t\t\"Игра\"\n\t\"StateFlags\"\t\t\"{f}\"\n\t\"BytesToDownload\"\t\t\"1000\"\n\t\"BytesDownloaded\"\t\t\"250\"\n}}");
        let l = loading(&s(1026)).unwrap();
        assert!(!l.ready && l.share() == 0.25 && l.app == 7 && loading(&s(4)).unwrap().ready && loading(&s(6)).unwrap().ready);
    }
    #[test]
    #[ignore]
    fn real_library() {
        let t = Instant::now();
        let v = crate::catalog::absent();
        println!("не установлено: {}, с обложкой {}, за {:?}", v.len(), v.iter().filter(|e| e.art.is_file()).count(), t.elapsed());
        println!("{:?}", v.iter().take(12).map(|e| &e.name).collect::<Vec<_>>())
    }
}
