//! Игры GOG, EA, Ubisoft, Battle.net и Xbox: только чтение записей, которые оставляют сами магазины.
use crate::catalog::{files, Entry};
use std::{
    fs,
    path::{Path, PathBuf},
};
use windows::{core::*, Win32::System::Registry::*};

fn keys(root: HKEY, path: &str) -> Vec<String> {
    let mut v = vec![];
    unsafe {
        let mut k = HKEY::default();
        if RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut k).is_err() {
            return v;
        }
        loop {
            let mut b = [0u16; 512];
            let mut n = 512;
            if RegEnumKeyExW(k, v.len() as u32, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
                break;
            }
            v.push(String::from_utf16_lossy(&b[..n as usize]))
        }
        let _ = RegCloseKey(k);
    }
    v
}
fn read(root: HKEY, path: &str, name: &str) -> String {
    unsafe {
        let mut b = [0u16; 2048];
        let mut n = 4096;
        let ok = RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n));
        if ok.is_err() {
            return String::new();
        }
        String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]).trim_matches(['"', '\0']).to_string()
    }
}
fn low(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase() + "\\"
}
fn game(name: &str, source: &str, id: String, dir: &Path, icon: PathBuf) -> Entry {
    Entry { name: name.trim().into(), source: source.into(), game: true, id, dir: low(dir), icon, ..Default::default() }
}
/// Самый большой exe в папке: у игр это почти всегда она сама
fn main_exe(d: &Path) -> Option<PathBuf> {
    files(d, 2)
        .into_iter()
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
        .filter(|p| {
            let n = p.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
            !["unins", "setup", "redist", "crash", "install", "cleanup", "touchup"].iter().any(|x| n.contains(x))
        })
        .max_by_key(|p| p.metadata().map_or(0, |m| m.len()))
}
fn label(d: &Path) -> String {
    d.file_name().unwrap_or_default().to_string_lossy().to_string()
}
fn gog(root: HKEY, soft: &str) -> Vec<Entry> {
    let base = format!(r"{soft}\GOG.com\Games");
    keys(root, &base)
        .into_iter()
        .filter_map(|k| {
            let get = |n: &str| read(root, &format!(r"{base}\{k}"), n);
            let (exe, dir) = (PathBuf::from(get("exe")), PathBuf::from(get("path")));
            // дополнения к играм записаны рядом с самими играми
            if !get("dependsOn").is_empty() || !exe.is_file() || !dir.is_dir() {
                return None;
            }
            Some(game(&get("gameName"), "GOG", exe.to_string_lossy().into(), &dir, exe))
        })
        .collect()
}
fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let i = s.find(a)? + a.len();
    Some(&s[i..i + s[i..].find(b)?])
}
fn plain(s: &str) -> String {
    s.replace("&amp;", "&").replace("&apos;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">")
}
fn xml(p: &Path) -> String {
    let b = fs::read(p).unwrap_or_default();
    if b.starts_with(&[0xff, 0xfe]) {
        let w: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return String::from_utf16_lossy(&w);
    }
    String::from_utf8_lossy(&b).into_owned()
}
fn ea(root: HKEY, soft: &str) -> Vec<Entry> {
    let base = format!(r"{soft}\EA Games");
    keys(root, &base)
        .into_iter()
        .filter_map(|k| {
            let dir = PathBuf::from(read(root, &format!(r"{base}\{k}"), "Install Dir"));
            if dir.as_os_str().is_empty() || !dir.is_dir() {
                return None;
            }
            // путь записан как [ветка реестра\Install Dir]папка\игра.exe
            let data = xml(&dir.join("__Installer/installerdata.xml"));
            let exe = data
                .split("<filePath>")
                .skip(1)
                .filter_map(|s| s.split("</filePath>").next()?.rsplit(']').next())
                .map(|s| dir.join(plain(s.trim())))
                .find(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
                .or_else(|| main_exe(&dir))?;
            let name = between(&data, "<gameTitle locale=\"ru_RU\">", "</").or_else(|| between(&data, "<gameTitle locale=\"en_US\">", "</")).map_or(k, plain);
            Some(game(&name, "EA", exe.to_string_lossy().into(), &dir, exe))
        })
        .collect()
}
const UNINSTALL: &str = r"Microsoft\Windows\CurrentVersion\Uninstall";
fn ubisoft(root: HKEY, soft: &str) -> Vec<Entry> {
    let base = format!(r"{soft}\Ubisoft\Launcher\Installs");
    keys(root, &base)
        .into_iter()
        .filter(|k| k.bytes().all(|c| c.is_ascii_digit()))
        .filter_map(|k| {
            let dir = PathBuf::from(read(root, &format!(r"{base}\{k}"), "InstallDir"));
            let exe = main_exe(&dir)?;
            let name = read(root, &format!(r"{soft}\{UNINSTALL}\Uplay Install {k}"), "DisplayName");
            Some(game(if name.is_empty() { label(&dir) } else { name }.as_str(), "Ubisoft", format!("uplay://launch/{k}/0"), &dir, exe))
        })
        .collect()
}
fn blizzard(root: HKEY, soft: &str) -> Vec<Entry> {
    let base = format!(r"{soft}\{UNINSTALL}");
    keys(root, &base)
        .into_iter()
        .filter_map(|k| {
            let get = |n: &str| read(root, &format!(r"{base}\{k}"), n);
            let dir = PathBuf::from(get("InstallLocation"));
            // такой файл есть в папке каждой игры Battle.net и нет больше ни у кого
            if dir.as_os_str().is_empty() || !dir.join(".build.info").is_file() {
                return None;
            }
            let shown = PathBuf::from(get("DisplayIcon").split(',').next()?.trim_matches('"'));
            let exe = Some(shown).filter(|p| p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))).or_else(|| main_exe(&dir))?;
            Some(game(&get("DisplayName"), "Battle.net", exe.to_string_lossy().into(), &dir, exe))
        })
        .collect()
}
fn attr(tag: &str, name: &str) -> String {
    between(tag, &format!(" {name}=\""), "\"").map(plain).unwrap_or_default()
}
fn xbox(drives: &[PathBuf], root: HKEY, packages: &str) -> Vec<Entry> {
    let mut known: Option<Vec<String>> = None;
    let mut v = vec![];
    for d in drives.iter().flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten()) {
        let dir = d.path().join("Content");
        let data = xml(&dir.join("AppxManifest.xml"));
        let Some(name) = between(&data, "<Identity", ">").map(|t| attr(t, "Name")).filter(|n| !n.is_empty()) else { continue };
        let Some(app) = between(&data, "<Application ", ">").map(|t| attr(&format!(" {t}"), "Id")).filter(|n| !n.is_empty()) else { continue };
        // полное имя пакета: Имя_версия_архитектура_ресурс_издатель
        let all = known.get_or_insert_with(|| keys(root, packages));
        let Some(maker) = all.iter().find(|k| k.starts_with(&format!("{name}_"))).and_then(|k| k.rsplit('_').next()) else { continue };
        let logo = attr(&format!(" {}", between(&data, "VisualElements", ">").unwrap_or_default()), "Square150x150Logo");
        let icon = [dir.join("GraphicsLogo.png"), dir.join("Logo.png"), dir.join(plain(&logo))].into_iter().find(|p| p.is_file()).or_else(|| main_exe(&dir));
        v.push(game(&label(&d.path()), "Xbox", format!(r"shell:AppsFolder\{name}_{maker}!{app}"), &dir, icon.unwrap_or_default()))
    }
    v
}
/// Все игры этих магазинов. Игра, уже найденная в Steam или Epic, второй раз не добавляется.
pub fn find(have: &[Entry]) -> Vec<Entry> {
    let soft = r"SOFTWARE\WOW6432Node";
    let drives: Vec<PathBuf> = (b'C'..=b'Z').map(|d| PathBuf::from(format!("{}:\\XboxGames", d as char))).collect();
    let mut v = xbox(&drives, HKEY_CURRENT_USER, r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages");
    for f in [gog, ea, ubisoft, blizzard] {
        v.extend(f(HKEY_LOCAL_MACHINE, soft))
    }
    unique(have, v)
}
fn unique(have: &[Entry], v: Vec<Entry>) -> Vec<Entry> {
    let mut out: Vec<Entry> = vec![];
    for e in v {
        let twin = |x: &Entry| x.game && (x.dir == e.dir || x.name.eq_ignore_ascii_case(&e.name));
        if !e.name.is_empty() && !have.iter().any(twin) && !out.iter().any(twin) {
            out.push(e)
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn put(path: &str, name: &str, v: &str) {
        let w: Vec<u16> = v.encode_utf16().chain([0]).collect();
        unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(path), &HSTRING::from(name), REG_SZ.0, Some(w.as_ptr().cast()), w.len() as u32 * 2).ok().unwrap()
        }
    }
    #[test]
    fn finds_games_of_every_store() {
        let id = std::process::id();
        let soft = format!(r"Software\OrbitStoreTest{id}");
        let d = std::env::temp_dir().join(format!("orbit-stores-{id}"));
        let mk = |p: &str, b: &[u8]| {
            let p = d.join(p);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(&p, b).unwrap();
            p.to_string_lossy().to_string()
        };
        let at = |p: &str| d.join(p).to_string_lossy().to_string();
        let exe = mk(r"gog\game.exe", b"1234");
        for (k, v) in [("gameName", "Старая игра"), ("exe", &exe), ("path", &at("gog"))] {
            put(&format!(r"{soft}\GOG.com\Games\1"), k, v);
            put(&format!(r"{soft}\GOG.com\Games\2"), k, v);
        }
        put(&format!(r"{soft}\GOG.com\Games\2"), "dependsOn", "1");
        let one = mk(r"ea\bin\one & two.exe", b"1");
        mk(r"ea\setup.exe", b"123456789");
        mk(r"ea\__Installer\installerdata.xml", br#"<x><gameTitle locale="en_US">One &amp; Two</gameTitle><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Games\One\Install Dir]bin\one &amp; two.exe</filePath></x>"#);
        put(&format!(r"{soft}\EA Games\One"), "Install Dir", &at("ea"));
        put(&format!(r"{soft}\EA Games\Gone"), "Install Dir", &at("nothing"));
        mk(r"ubi\Some Game\game.exe", b"1");
        put(&format!(r"{soft}\Ubisoft\Launcher\Installs\77"), "InstallDir", &(at("ubi") + "/Some Game/"));
        let bliz = mk(r"bn\Launcher.exe", b"1");
        mk(r"bn\.build.info", b"");
        for (k, v) in [("DisplayName", "Battle"), ("InstallLocation", &at("bn")), ("DisplayIcon", &bliz)] {
            put(&format!(r"{soft}\{UNINSTALL}\Battle"), k, v)
        }
        put(&format!(r"{soft}\{UNINSTALL}\Other"), "InstallLocation", &at("ubi"));
        mk(r"XboxGames\Forza\Content\AppxManifest.xml", br#"<Package><Identity Name="Maker.Forza" Version="1"/><Applications><Application Id="Game" Executable="a.exe"><uap:VisualElements Square150x150Logo="big.png"/></Application></Package>"#);
        mk(r"XboxGames\Forza\Content\big.png", b"1");
        mk(r"XboxGames\GameSave\x", b"1");
        put(&format!(r"{soft}\Packages\Maker.Forza_1.0.0.0_x64__abc123"), "x", "1");
        let r = HKEY_CURRENT_USER;
        let mut v = gog(r, &soft);
        v.extend(ea(r, &soft));
        v.extend(ubisoft(r, &soft));
        v.extend(blizzard(r, &soft));
        v.extend(xbox(&[d.join("XboxGames")], r, &format!(r"{soft}\Packages")));
        let got: Vec<_> = v.iter().map(|e| (e.name.as_str(), e.source.as_str(), e.id.as_str())).collect();
        assert_eq!(
            got,
            [
                ("Старая игра", "GOG", exe.as_str()),
                ("One & Two", "EA", one.as_str()),
                ("Some Game", "Ubisoft", "uplay://launch/77/0"),
                ("Battle", "Battle.net", bliz.as_str()),
                ("Forza", "Xbox", r"shell:AppsFolder\Maker.Forza_abc123!Game"),
            ]
        );
        assert!(v[2].dir.ends_with("some game\\") && v[4].icon.ends_with("big.png"));
        // та же папка уже есть у Steam
        let steam = Entry { name: "Иначе".into(), game: true, dir: v[1].dir.clone(), ..Default::default() };
        assert_eq!(unique(&[steam], v).len(), 4);
        unsafe {
            let _ = RegDeleteTreeW(r, &HSTRING::from(&soft));
        }
        fs::remove_dir_all(d).unwrap();
    }
}
