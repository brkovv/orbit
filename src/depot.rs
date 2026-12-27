//! Игры Steam без окон Steam: поставить, приостановить, продолжить, удалить.
//! Steam при запуске сам продолжает установки, записанные в его папке steamapps. Поэтому Orbit закрывает
//! Steam, добавляет запись об игре и открывает его свёрнутым. Качает, проверяет покупку и ставит сам Steam.
use crate::steam::{vdf, V};
use std::{
    collections::HashSet,
    fs,
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering::Relaxed},
        mpsc::{channel, Sender},
        Arc, Mutex,
    },
    time::Duration,
};

#[derive(Clone, PartialEq, Debug)]
pub enum Job {
    /// Номер игры и библиотека Steam
    Put(u32, PathBuf),
    /// Удалить игру или отменить установку
    Drop(u32),
    /// Приостановить загрузки: Steam закрывается
    Hold,
    Go,
    /// Перечитать покупки
    Paid,
}
#[derive(Clone, Default, PartialEq, Debug)]
pub struct State {
    pub busy: bool,
    pub say: String,
}
/// Сам Steam: в проверках он поддельный
pub trait Client {
    fn libs(&self) -> Vec<PathBuf>;
    fn awake(&self) -> bool;
    /// Идёт игра: закрывать Steam нельзя
    fn playing(&self) -> bool;
    fn send(&self, args: &str) -> bool;
    /// Название и папка игры из кэша Steam
    fn about(&self, app: u32) -> Option<(String, String)>;
    /// Папки, которых до установки не было: только их можно убирать при отмене
    fn book(&self) -> PathBuf {
        crate::catalog::dir().join("depot.json")
    }
    /// Когда Steam последний раз записал список покупок
    fn paid(&self) -> Option<std::time::SystemTime> {
        fs::metadata(crate::catalog::steam_root()?.join("appcache/packageinfo.vdf")).ok()?.modified().ok()
    }
    fn nap(&self) {
        std::thread::sleep(Duration::from_millis(500))
    }
}
pub struct Real;
impl Client for Real {
    fn libs(&self) -> Vec<PathBuf> {
        crate::catalog::steam_libs()
    }
    fn awake(&self) -> bool {
        crate::steam::awake()
    }
    fn playing(&self) -> bool {
        self.awake() && crate::steam::running() != 0
    }
    fn send(&self, args: &str) -> bool {
        use std::os::windows::process::CommandExt;
        let Some(d) = crate::catalog::steam_root() else { return false };
        std::process::Command::new(d.join("steam.exe")).arg(args).current_dir(d).creation_flags(0x8).spawn().is_ok()
    }
    fn about(&self, app: u32) -> Option<(String, String)> {
        crate::steam::Steam::open()?.place(app)
    }
}
/// Библиотеки Steam и свободное место на их дисках
pub fn places() -> Vec<(PathBuf, u64)> {
    use windows::{core::HSTRING, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};
    crate::catalog::steam_libs()
        .into_iter()
        .filter_map(|l| {
            let mut free = 0;
            unsafe { GetDiskFreeSpaceExW(&HSTRING::from(l.as_os_str()), Some(&mut free), None, None) }.ok()?;
            Some((l, free))
        })
        .collect()
}
type Res = Result<String, String>;
fn acf(lib: &Path, app: u32) -> PathBuf {
    lib.join("steamapps").join(format!("appmanifest_{app}.acf"))
}
/// Имя папки игры: ровно одна обычная папка, без выхода наружу
fn plain(dir: &str) -> bool {
    let mut c = Path::new(dir).components();
    matches!((c.next(), c.next()), (Some(Component::Normal(_)), None)) && !dir.contains(['"', '/', '\\', ':', '*', '?', '<', '>', '|']) && !dir.ends_with(['.', ' ']) && !dir.chars().any(char::is_control)
}
fn field(s: &str, k: &str) -> Option<String> {
    Some(vdf(s).get("AppState")?.get(k)?.str().to_string())
}
/// Запись о начатой установке. 1026 — «нужно скачать, уже начато»
fn note(app: u32, name: &str, dir: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect::<String>().replace('\\', "\\\\").replace('"', "\\\"");
    let l = [("appid", app.to_string()), ("Universe", "1".into()), ("name", name), ("StateFlags", "1026".into()), ("installdir", dir.into())];
    let l: String = l.iter().map(|(k, v)| format!("\t\"{k}\"\t\t\"{v}\"\n")).collect();
    format!("\"AppState\"\n{{\n{l}}}\n")
}
/// Закрывает Steam и ждёт, пока он допишет свои файлы
fn stop(c: &dyn Client) -> Result<bool, String> {
    if !c.awake() {
        return Ok(false);
    }
    if c.playing() {
        return Err("Сначала закройте игру: Steam придётся перезапустить".into());
    }
    if !c.send("-shutdown") {
        return Err("Steam не отвечает".into());
    }
    for _ in 0..90 {
        c.nap();
        if !c.awake() {
            c.nap();
            return Ok(true);
        }
    }
    Err("Steam не закрылся. Ничего не изменено".into())
}
fn wake(c: &dyn Client) -> Result<(), String> {
    c.send("-silent").then_some(()).ok_or("Steam не открылся".into())
}
/// Steam записывает новые покупки при выходе или вскоре после входа
fn paid(c: &dyn Client) -> Res {
    let old = c.paid();
    stop(c)?;
    wake(c)?;
    for _ in 0..60 {
        c.nap();
        if c.paid() != old {
            return Ok("Список покупок обновлён".into());
        }
    }
    Ok("Новых покупок Steam пока не показал. Попробуйте чуть позже".into())
}
fn own(c: &dyn Client, app: u32, on: Option<bool>) -> bool {
    let mut v: HashSet<u32> = fs::read(c.book()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let was = v.contains(&app);
    if let Some(on) = on.filter(|on| *on != was) {
        if on { v.insert(app) } else { v.remove(&app) };
        let _ = fs::write(c.book(), serde_json::to_vec(&v).unwrap());
    }
    was
}
fn put(c: &dyn Client, app: u32, lib: &Path) -> Res {
    let libs = c.libs();
    if !libs.iter().any(|l| l == lib) || !lib.join("steamapps").is_dir() {
        return Err("Этой папки Steam больше нет".into());
    }
    if libs.iter().any(|l| acf(l, app).exists()) {
        return Err("Эта игра уже есть в Steam".into());
    }
    let Some((name, dir)) = c.about(app).filter(|a| plain(&a.1)) else {
        return Err("Steam ещё не знает папку этой игры. Выберите «Через окно Steam»".into());
    };
    let was = stop(c)?;
    // запись появляется целиком, а не по частям
    let (to, tmp) = (acf(lib, app), lib.join("steamapps").join(format!("orbit-{app}.tmp")));
    let fresh = !lib.join("steamapps").join("common").join(&dir).exists();
    if fs::write(&tmp, note(app, &name, &dir)).and_then(|_| fs::rename(&tmp, &to)).is_err() {
        let _ = fs::remove_file(&tmp);
        if was {
            let _ = wake(c);
        }
        return Err("Не удалось записать установку в папку Steam".into());
    }
    own(c, app, Some(fresh));
    wake(c)?;
    Ok(format!("{name}: Steam начинает загрузку"))
}
fn drop(c: &dyn Client, app: u32) -> Res {
    let found = c.libs().into_iter().find_map(|l| Some((fs::read_to_string(acf(&l, app)).ok()?, l)));
    let Some((text, lib)) = found else { return Err("Steam уже не видит эту игру".into()) };
    let name = field(&text, "name").unwrap_or_default();
    let ready = vdf(&text).get("AppState").and_then(|a| a.get("StateFlags")).map_or(0, V::int) & 4 != 0;
    let dir = field(&text, "installdir").filter(|d| plain(d) && app != 228980).ok_or("Эту игру удалит только сам Steam")?;
    let apps = lib.join("steamapps");
    // одну папку делят, например, Half-Life и её дополнения
    let shared = fs::read_dir(&apps).map_err(|_| "Папка Steam не открывается")?.flatten().map(|f| f.path()).any(|p| {
        p != acf(&lib, app) && p.extension().is_some_and(|e| e == "acf") && fs::read_to_string(&p).ok().and_then(|s| field(&s, "installdir")).is_some_and(|d| d.to_lowercase() == dir.to_lowercase())
    });
    let home = apps.join("common").join(&dir);
    let link = fs::symlink_metadata(&home).is_ok_and(|m| m.file_attributes() & 0x400 != 0);
    if shared || link {
        return Err("Папка этой игры общая с другой. Удалите её через окно Steam".into());
    }
    let was = stop(c)?;
    // отменённая установка не трогает файлы, которые лежали там раньше
    let wipe = ready || own(c, app, None);
    let gone = apps.join("common").join(format!(".orbit-delete-{app}"));
    let res = (|| {
        if wipe && home.exists() {
            fs::rename(&home, &gone).map_err(|_| "Файлы игры заняты другой программой. Ничего не удалено".to_string())?
        }
        if fs::remove_file(acf(&lib, app)).is_err() {
            let _ = fs::rename(&gone, &home);
            return Err("Steam не отдаёт запись об игре. Ничего не удалено".to_string());
        }
        own(c, app, Some(false));
        for d in ["downloading", "shadercache"] {
            let _ = fs::remove_dir_all(apps.join(d).join(app.to_string()));
        }
        if gone.exists() && fs::remove_dir_all(&gone).is_err() {
            return Ok(format!("{name}: удалено не всё, остатки лежат в {}", gone.display()));
        }
        Ok(match (ready, wipe) {
            (true, _) => format!("{name}: игра удалена"),
            (_, true) => format!("{name}: установка отменена"),
            _ => format!("{name}: установка отменена, прежние файлы в папке остались"),
        })
    })();
    if was {
        let _ = wake(c);
    }
    res
}
pub fn work(c: &dyn Client, j: Job) -> Res {
    match j {
        Job::Put(app, lib) => put(c, app, &lib),
        Job::Drop(app) => drop(c, app),
        Job::Hold => stop(c).map(|_| "Загрузки приостановлены, Steam закрыт".into()),
        Job::Go => wake(c).map(|_| "Steam продолжает загрузки".into()),
        Job::Paid => paid(c),
    }
}
pub struct Depot {
    tx: Sender<Job>,
    state: Arc<Mutex<State>>,
    turn: Arc<AtomicU32>,
    seen: u32,
}
impl Depot {
    pub fn new() -> Self {
        let (tx, rx) = channel::<Job>();
        let (state, turn) = (Arc::new(Mutex::new(State::default())), Arc::new(AtomicU32::new(0)));
        let (s, t) = (state.clone(), turn.clone());
        // поток спит, пока его не попросят
        std::thread::spawn(move || {
            let tell = |v: State| {
                *s.lock().unwrap() = v;
                t.fetch_add(1, Relaxed);
            };
            while let Ok(j) = rx.recv() {
                let say = match j {
                    Job::Put(..) => "Передаю игру Steam…",
                    Job::Drop(_) => "Удаляю…",
                    Job::Hold => "Закрываю Steam…",
                    Job::Go => "Открываю Steam…",
                    Job::Paid => "Спрашиваю Steam о покупках…",
                };
                tell(State { busy: true, say: say.into() });
                let r = if std::env::var_os("ORBIT_TEST").is_some() { Err("Проверочный запуск: Steam не тронут".into()) } else { work(&Real, j) };
                tell(State { busy: false, say: r.unwrap_or_else(|e| e) })
            }
        });
        Self { tx, state, turn, seen: 0 }
    }
    pub fn tell(&self, j: Job) {
        let _ = self.tx.send(j);
    }
    pub fn news(&mut self) -> Option<State> {
        let t = self.turn.load(Relaxed);
        (std::mem::replace(&mut self.seen, t) != t).then(|| self.state.lock().unwrap().clone())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    struct Fake {
        lib: PathBuf,
        on: Cell<bool>,
        game: bool,
        deaf: bool,
        sent: RefCell<Vec<String>>,
        about: Option<(String, String)>,
    }
    impl Client for Fake {
        fn libs(&self) -> Vec<PathBuf> {
            vec![self.lib.clone()]
        }
        fn awake(&self) -> bool {
            self.on.get()
        }
        fn playing(&self) -> bool {
            self.game
        }
        fn send(&self, a: &str) -> bool {
            // записывать можно только при закрытом Steam: он перезаписал бы файл своим
            self.sent.borrow_mut().push(a.into());
            if !self.deaf {
                self.on.set(a != "-shutdown")
            }
            true
        }
        fn about(&self, _: u32) -> Option<(String, String)> {
            self.about.clone()
        }
        fn book(&self) -> PathBuf {
            self.lib.join("depot.json")
        }
        fn paid(&self) -> Option<std::time::SystemTime> {
            // список меняется, когда Steam закрыли и открыли снова
            Some(std::time::UNIX_EPOCH + Duration::from_secs(self.sent.borrow().iter().any(|s| s == "-silent") as u64 * !self.deaf as u64))
        }
        fn nap(&self) {}
    }
    fn fake(tag: &str, on: bool) -> Fake {
        let lib = std::env::temp_dir().join(format!("orbit-depot-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&lib);
        fs::create_dir_all(lib.join("steamapps/common")).unwrap();
        Fake { lib, on: Cell::new(on), game: false, deaf: false, sent: vec![].into(), about: Some(("Игра \"Два\"".into(), "Game 2".into())) }
    }
    #[test]
    fn install_and_remove() {
        let f = fake("a", true);
        let (acf, dir) = (acf(&f.lib, 7), f.lib.join("steamapps/common/Game 2"));
        assert!(work(&f, Job::Put(7, f.lib.clone())).unwrap().contains("начинает"));
        assert_eq!(*f.sent.borrow(), ["-shutdown", "-silent"]);
        let s = fs::read_to_string(&acf).unwrap();
        assert_eq!((field(&s, "installdir").unwrap().as_str(), field(&s, "StateFlags").unwrap().as_str()), ("Game 2", "1026"));
        assert!(work(&f, Job::Put(7, f.lib.clone())).is_err(), "второй раз не ставится");
        // Steam поставил игру
        fs::create_dir_all(dir.join("bin")).unwrap();
        fs::write(dir.join("bin/a.exe"), "x").unwrap();
        fs::write(&acf, s.replace("1026", "4")).unwrap();
        let other = f.lib.join("steamapps/common/Other");
        fs::create_dir_all(&other).unwrap();
        assert!(work(&f, Job::Drop(7)).unwrap().contains("удалена"));
        assert!(!acf.exists() && !dir.exists() && other.exists() && f.on.get());
        assert_eq!(fs::read_dir(f.lib.join("steamapps/common")).unwrap().count(), 1);
        fs::remove_dir_all(&f.lib).unwrap()
    }
    #[test]
    fn purchases_are_read_again() {
        let mut f = fake("paid", true);
        assert!(work(&f, Job::Paid).unwrap().contains("обновлён"));
        assert_eq!(*f.sent.borrow(), ["-shutdown", "-silent"]);
        f.sent.borrow_mut().clear();
        f.game = true;
        assert!(work(&f, Job::Paid).is_err() && f.sent.borrow().is_empty(), "во время игры Steam не трогаем");
        let q = fake("paid2", false);
        let q = Fake { deaf: true, ..q };
        assert!(work(&q, Job::Paid).unwrap().contains("пока не показал"));
        fs::remove_dir_all(&f.lib).unwrap();
        fs::remove_dir_all(&q.lib).unwrap()
    }
    #[test]
    fn nothing_changes_when_it_must_not() {
        let mut f = fake("b", true);
        let count = |f: &Fake| fs::read_dir(f.lib.join("steamapps")).unwrap().count();
        f.game = true;
        assert!(work(&f, Job::Put(7, f.lib.clone())).is_err() && work(&f, Job::Hold).is_err());
        assert!(f.sent.borrow().is_empty(), "во время игры Steam не закрывается");
        (f.game, f.deaf) = (false, true);
        assert!(work(&f, Job::Put(7, f.lib.clone())).is_err(), "Steam не закрылся");
        (f.deaf, f.about) = (false, Some(("x".into(), "..".into())));
        assert!(work(&f, Job::Put(7, f.lib.clone())).is_err());
        assert!(work(&f, Job::Put(7, "C:\\чужая".into())).is_err() && work(&f, Job::Drop(7)).is_err());
        assert_eq!(count(&f), 1);
        // чужие файлы в папке отмена не трогает
        f.about = Some(("x".into(), "Mine".into()));
        let mine = f.lib.join("steamapps/common/Mine/save.dat");
        fs::create_dir_all(mine.parent().unwrap()).unwrap();
        fs::write(&mine, "x").unwrap();
        work(&f, Job::Put(9, f.lib.clone())).unwrap();
        assert!(work(&f, Job::Drop(9)).unwrap().contains("остались") && mine.exists() && !acf(&f.lib, 9).exists());
        // общая папка двух игр
        for a in [1, 2] {
            fs::write(acf(&f.lib, a), note(a, "x", "Mine").replace("1026", "4")).unwrap()
        }
        assert!(work(&f, Job::Drop(1)).is_err() && mine.exists() && acf(&f.lib, 1).exists());
        fs::remove_dir_all(&f.lib).unwrap()
    }
    #[test]
    fn folder_names() {
        assert!(plain("South Park The Fractured But Whole") && plain("Marvel's Midnight Suns"));
        for d in ["", ".", "..", "a\\b", "a/b", "C:", "C:\\x", "a.", "a\"b"] {
            assert!(!plain(d), "{d}")
        }
    }
    /// Папки игр из кэша совпадают с тем, что записал сам Steam; ничего не меняет
    #[test]
    #[ignore]
    fn real_folders() {
        let s = crate::steam::Steam::open().unwrap();
        let (mut ok, mut bad) = (0, vec![]);
        for l in crate::catalog::steam_libs() {
            for p in crate::catalog::files(&l.join("steamapps"), 0).into_iter().filter(|p| p.extension().is_some_and(|e| e == "acf")) {
                let t = fs::read_to_string(p).unwrap();
                let (app, dir) = (field(&t, "appid").unwrap().parse().unwrap(), field(&t, "installdir").unwrap());
                match s.place(app) {
                    Some(a) if a.1 == dir => ok += 1,
                    a => bad.push((app, dir, a)),
                }
            }
        }
        let t = std::time::Instant::now();
        let o = s.owned();
        let known = o.iter().take(60).filter(|x| s.place(x.0).is_some_and(|a| plain(&a.1))).count();
        println!("совпало {ok}, нет {bad:?}; из {} купленных папка известна у {known}/{}; {:?}; места {:?}", o.len(), o.len().min(60), t.elapsed(), places())
    }
}
