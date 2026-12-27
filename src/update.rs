//! Обновление одной кнопкой: новая программа берётся из папки «Обновление», прежняя остаётся рядом.
//! Если новая не проработала и нескольких секунд, прежняя возвращается сама.
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, Instant},
};
/// По этой метке узнаём файл Orbit и его версию, не запуская его
#[used]
static MARK: &str = concat!("ORBIT-BUILD=", env!("CARGO_PKG_VERSION"), ";");
pub const NOW: &str = env!("CARGO_PKG_VERSION");
const NEW: &str = "Обновление";
const OLD: &str = "Прошлая версия";
const EXE: &str = "Orbit.exe";
pub fn home() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf())).unwrap_or_default()
}
pub fn folder() -> PathBuf {
    let d = home().join(NEW);
    let _ = fs::create_dir_all(&d);
    d
}
type Ver = (u32, u32, u32);
fn parse(s: &str) -> Option<Ver> {
    let mut v = s.split('.').map(|x| x.parse().ok());
    Some((v.next()??, v.next()??, v.next()??))
}
fn version(p: &Path) -> Option<String> {
    let b = fs::read(p).ok().filter(|b| b.starts_with(b"MZ"))?;
    let key = b"ORBIT-BUILD=";
    b.windows(key.len()).enumerate().filter(|w| w.1 == key).find_map(|(i, _)| {
        let t = &b[i + key.len()..(i + key.len() + 20).min(b.len())];
        let s = std::str::from_utf8(&t[..t.iter().position(|c| *c == b';')?]).ok()?;
        parse(s).map(|_| s.to_string())
    })
}
/// Версия, которая ждёт установки
pub fn ready() -> Option<String> {
    version(&home().join(NEW).join(EXE)).filter(|v| parse(v) > parse(NOW))
}
/// Прежняя версия, к которой можно вернуться
pub fn old() -> Option<String> {
    let p = home().join(OLD).join(EXE);
    p.is_file().then(|| version(&p).unwrap_or_else(|| "без номера".into()))
}
/// Ставит файл src на место программы, а программу — в «Прошлую версию»
fn swap(home: &Path, src: &Path) -> io::Result<()> {
    let (cur, old, tmp) = (home.join(EXE), home.join(OLD).join(EXE), home.join("Orbit.new"));
    if src == old {
        // прежняя может сейчас работать сторожем: удалить её нельзя, а переименовать можно
        fs::rename(&old, &tmp)?
    } else {
        fs::copy(src, &tmp)?;
        if fs::metadata(&tmp)?.len() != fs::metadata(src)?.len() {
            let _ = fs::remove_file(&tmp);
            return Err(io::ErrorKind::WriteZero.into());
        }
        fs::create_dir_all(home.join(OLD))?;
        if old.exists() {
            fs::remove_file(&old)?
        }
    }
    // работающую программу Windows переименовать разрешает
    fs::rename(&cur, &old)?;
    if let Err(e) = fs::rename(&tmp, &cur) {
        fs::rename(&old, &cur)?;
        return Err(e);
    }
    Ok(())
}
/// Меняет программу. true — вернуться к прошлой версии. Запускать новую нужно после закрытия окна.
pub fn install(back: bool) -> bool {
    let h = home();
    let src = h.join(if back { OLD } else { NEW }).join(EXE);
    let ok = swap(&h, &src).is_ok();
    if ok && !back {
        let _ = fs::remove_file(src);
    }
    ok
}
fn flag() -> PathBuf {
    crate::catalog::dir().join("update.wait")
}
/// Новая версия работает: сторож может уходить
pub fn alive() {
    let _ = fs::remove_file(flag());
}
fn start(p: &Path) -> io::Result<Child> {
    Command::new(p).spawn()
}
/// С таким кодом Orbit просит своего сторожа открыть уже обновлённую программу
pub const AGAIN: u32 = 75;
/// Вместо рабочего стола новую версию запускает сторож: отметка снимется, когда она проработает
pub fn hand_over() {
    let _ = fs::create_dir_all(crate::catalog::dir());
    let _ = fs::write(flag(), NOW);
}
/// Новая версия не ужилась: возвращаем прежнюю. false — обновления только что не было
pub fn undo() -> bool {
    if !flag().exists() {
        return false;
    }
    alive();
    let h = home();
    let h = if h.ends_with(OLD) { h.parent().unwrap().to_path_buf() } else { h };
    swap(&h, &h.join(OLD).join(EXE)).is_ok()
}
/// Запускает новую версию и ждёт, пока она проработает. Если нет — возвращает прежнюю.
pub fn guard() {
    let h = home();
    let h = if h.ends_with(OLD) { h.parent().unwrap().to_path_buf() } else { h };
    let _ = fs::create_dir_all(crate::catalog::dir());
    let _ = fs::write(flag(), NOW);
    if watch(start(&h.join(EXE)), &flag(), Duration::from_secs(40)) {
        return;
    }
    alive();
    if swap(&h, &h.join(OLD).join(EXE)).is_ok() {
        // неудачная версия остаётся в «Прошлой версии», прежняя снова на месте
        let _ = start(&h.join(EXE));
    }
}
fn watch(c: io::Result<Child>, flag: &Path, most: Duration) -> bool {
    let Ok(mut c) = c else { return false };
    let t = Instant::now();
    while flag.exists() {
        if let Ok(Some(s)) = c.try_wait() {
            // закрыл сам пользователь — это не сбой
            return s.success();
        }
        if t.elapsed() > most {
            // зависла: завершаем только то, что запустили сами
            let _ = c.kill();
            let _ = c.wait();
            return false;
        }
        std::thread::sleep(Duration::from_millis(150))
    }
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swaps_and_returns() {
        let d = std::env::temp_dir().join(format!("orbit-update-{}", std::process::id()));
        fs::create_dir_all(d.join(NEW)).unwrap();
        let exe = |v: &str| format!("MZ..ORBIT-BUILD=..ORBIT-BUILD={v};..").into_bytes();
        fs::write(d.join(EXE), exe("1.8.0")).unwrap();
        let new = d.join(NEW).join(EXE);
        fs::write(&new, exe("1.10.0")).unwrap();
        let at = |p: &Path| version(p).unwrap();
        assert!(parse(&at(&new)) > parse(&at(&d.join(EXE))));
        swap(&d, &new).unwrap();
        assert_eq!((at(&d.join(EXE)), at(&d.join(OLD).join(EXE))), ("1.10.0".into(), "1.8.0".into()));
        swap(&d, &d.join(OLD).join(EXE)).unwrap();
        assert_eq!((at(&d.join(EXE)), at(&d.join(OLD).join(EXE))), ("1.8.0".into(), "1.10.0".into()));
        // нет файла — программа остаётся на месте
        assert!(swap(&d, &d.join("нет.exe")).is_err() && at(&d.join(EXE)) == "1.8.0");
        fs::write(&new, "не программа").unwrap();
        assert_eq!((version(&new), parse("1.8"), MARK.contains(NOW)), (None, None, true));
        // сторож отличает сбой от работы
        let f = d.join("flag");
        let run = |s: &str| Command::new("cmd").args(["/c", s]).spawn();
        fs::write(&f, "").unwrap();
        assert!(!watch(run("exit 3"), &f, Duration::from_secs(5)) && watch(run("exit 0"), &f, Duration::from_secs(5)));
        assert!(!watch(run("ping -n 20 127.0.0.1 >nul"), &f, Duration::from_millis(400)));
        fs::remove_file(&f).unwrap();
        assert!(watch(run("exit 3"), &f, Duration::from_secs(5)) && !watch(Err(io::ErrorKind::NotFound.into()), &f, Duration::from_secs(1)));
        fs::remove_dir_all(d).unwrap()
    }
}
