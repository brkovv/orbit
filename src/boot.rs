//! Что запускается вместе с Windows: список автозапуска и режим «Orbit вместо рабочего стола».
use crate::catalog::*;
use std::{path::PathBuf, process::Command, time::Duration};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Environment::ExpandEnvironmentStringsW, Registry::*, SystemInformation::GetSystemTimeAsFileTime},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run";
const OK: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved";
const LOGON: &str = r"Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
const LINKS: &str = "Microsoft/Windows/Start Menu/Programs/Startup";

/// В тестах все записи идут в отдельную ветку реестра.
fn key(k: &str) -> HSTRING {
    match std::env::var("ORBIT_TEST_REG") {
        Ok(p) => format!(r"Software\{p}\{k}").into(),
        _ => k.into(),
    }
}
unsafe fn write(root: HKEY, k: &str, v: &str, t: REG_VALUE_TYPE, b: &[u8]) -> bool {
    RegSetKeyValueW(root, &key(k), &HSTRING::from(v), t.0, Some(b.as_ptr().cast()), b.len() as u32).is_ok()
}
pub unsafe fn write_text(root: HKEY, k: &str, v: &str, s: &str) -> bool {
    let b: Vec<u8> = s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    write(root, k, v, REG_SZ, &b)
}
pub unsafe fn write_number(root: HKEY, k: &str, v: &str, n: u32) -> bool {
    write(root, k, v, REG_DWORD, &n.to_le_bytes())
}
pub unsafe fn has_value(root: HKEY, k: &str, v: &str) -> bool {
    read(root, k, v, RRF_RT_ANY).is_some()
}
unsafe fn write_str(k: &str, v: &str, s: &str) -> bool {
    write_text(HKEY_CURRENT_USER, k, v, s)
}
pub unsafe fn erase(root: HKEY, k: &str, v: &str) {
    let _ = RegDeleteKeyValueW(root, &key(k), &HSTRING::from(v));
}
unsafe fn read(root: HKEY, k: &str, v: &str, f: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let mut b = vec![0u8; 8192];
    let mut n = b.len() as u32;
    RegGetValueW(root, &key(k), &HSTRING::from(v), f, None, Some(b.as_mut_ptr().cast()), Some(&mut n))
        .is_ok()
        .then(|| {
            b.truncate(n as usize);
            b
        })
}
pub unsafe fn read_str(root: HKEY, k: &str, v: &str) -> Option<String> {
    let b = read(root, k, v, RRF_RT_REG_SZ)?;
    let w: Vec<u16> = b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Some(String::from_utf16_lossy(&w).trim_end_matches('\0').into())
}
pub unsafe fn names(root: HKEY, k: &str) -> Vec<String> {
    let mut h = HKEY::default();
    let mut out = vec![];
    if RegOpenKeyExW(root, &key(k), None, KEY_READ, &mut h).is_err() {
        return out;
    }
    for i in 0..512 {
        let mut b = [0u16; 1024];
        let mut n = 1024;
        if RegEnumValueW(h, i, Some(PWSTR(b.as_mut_ptr())), &mut n, None, None, None, None).is_err() {
            break;
        }
        out.push(String::from_utf16_lossy(&b[..n as usize]));
    }
    let _ = RegCloseKey(h);
    out
}

#[derive(Clone, Debug)]
pub struct Item {
    pub name: String,
    pub cmd: String,
    /// 0 пользователь, 1 система, 2 система (32 бита), 3 папка пользователя, 4 общая папка
    pub place: usize,
    pub on: bool,
    pub keep: bool,
}
impl Item {
    pub fn id(&self) -> String {
        format!("{}:{}", self.place, self.name)
    }
    pub fn admin(&self) -> bool {
        matches!(self.place, 1 | 2 | 4)
    }
    pub fn title(&self) -> String {
        self.name.trim_end_matches(".lnk").trim().into()
    }
}
fn slot(place: usize) -> (HKEY, String) {
    let (h, s) = [
        (HKEY_CURRENT_USER, "Run"),
        (HKEY_LOCAL_MACHINE, "Run"),
        (HKEY_LOCAL_MACHINE, "Run32"),
        (HKEY_CURRENT_USER, "StartupFolder"),
        (HKEY_LOCAL_MACHINE, "StartupFolder"),
    ][place.min(4)];
    (h, format!(r"{OK}\{s}"))
}
/// То, без чего ломаются защита, звук, сеть, охлаждение или мышь.
pub fn essential(s: &str) -> bool {
    crate::services::needed(s)
}
pub fn list() -> Vec<Item> {
    let mut out: Vec<Item> = vec![];
    unsafe {
        let mut add = |name: String, cmd: String, place: usize| {
            if name.is_empty() || name.eq_ignore_ascii_case("desktop.ini") || name == "Orbit" {
                return;
            }
            let (h, k) = slot(place);
            // нечётный первый байт = отключено, так же хранит Диспетчер задач
            let on = read(h, &k, &name, RRF_RT_REG_BINARY).is_none_or(|b| b.first().is_none_or(|v| v & 1 == 0));
            let keep = essential(&name) || essential(&cmd);
            out.push(Item { name, cmd, place, on, keep })
        };
        for (h, k, p) in [
            (HKEY_CURRENT_USER, RUN, 0),
            (HKEY_LOCAL_MACHINE, RUN, 1),
            (HKEY_LOCAL_MACHINE, RUN32, 2),
        ] {
            for n in names(h, k) {
                let c = read_str(h, k, &n).unwrap_or_default();
                add(n, c, p)
            }
        }
        for (k, p) in [("APPDATA", 3), ("ProgramData", 4)] {
            for f in files(&var(k).join(LINKS), 0) {
                add(
                    f.file_name().unwrap_or_default().to_string_lossy().into(),
                    f.to_string_lossy().into(),
                    p,
                )
            }
        }
    }
    out.sort_by_key(|i| (i.keep, !i.on, i.title().to_lowercase()));
    out
}
unsafe fn approve(place: usize, name: &str, on: bool) -> bool {
    let mut b = [0u8; 12];
    b[0] = if on { 2 } else { 3 };
    if !on {
        let t = GetSystemTimeAsFileTime();
        b[4..8].copy_from_slice(&t.dwLowDateTime.to_le_bytes());
        b[8..12].copy_from_slice(&t.dwHighDateTime.to_le_bytes());
    }
    let (h, k) = slot(place);
    write(h, &k, name, REG_BINARY, &b)
}
/// Поручение повышенной копии Orbit
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Order {
    /// Записи автозапуска: включить или отключить
    ids: Vec<(String, bool)>,
    /// Службы и задачи, которые должны быть отключены. None — службы не трогать
    park: Option<Vec<String>>,
}
/// Меняет автозапуск. Для системных записей спрашивает права (UAC) у копии Orbit.
/// Возвращает дескриптор повышенного процесса, если он понадобился.
pub fn set(items: &[Item], on: bool) -> Option<HANDLE> {
    let v: Vec<_> = items.iter().map(|i| (i.clone(), on)).collect();
    order(&v, None).ok().flatten()
}
/// То же вместе со службами, одним запросом прав. Err — пользователь отказал, ничего не изменено.
pub fn order(items: &[(Item, bool)], park: Option<Vec<String>>) -> std::result::Result<Option<HANDLE>, ()> {
    let ids: Vec<_> = items.iter().filter(|i| i.0.admin()).map(|i| (i.0.id(), i.1)).collect();
    let mut ret = None;
    if !ids.is_empty() || park.is_some() {
        ret = Some(elevate(&Order { ids, park }).ok_or(())?)
    }
    for (i, on) in items.iter().filter(|i| !i.0.admin()) {
        unsafe {
            approve(i.place, &i.name, *on);
        }
    }
    Ok(ret)
}
fn elevate(o: &Order) -> Option<HANDLE> {
    let hex: String = serde_json::to_vec(o).ok()?.iter().map(|b| format!("{b:02x}")).collect();
    let exe = HSTRING::from(std::env::current_exe().ok()?.as_os_str());
    let arg = HSTRING::from(format!("--approve {hex}"));
    unsafe {
        let mut e = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: PCWSTR(arg.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut e).ok()?;
        (!e.hProcess.is_invalid()).then_some(e.hProcess)
    }
}
/// Точка входа повышенной копии: только флаги автозапуска и сторонние службы, ничего больше.
/// Что можно отключать, она решает сама, а не верит полученному списку.
pub fn approve_from(hex: &str) {
    let b: Vec<u8> = (0..hex.len() / 2)
        .filter_map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok())
        .collect();
    let Ok(o) = serde_json::from_slice::<Order>(&b) else { return };
    let known = list();
    for (id, on) in &o.ids {
        if let Some(i) = known.iter().find(|i| i.id() == *id) {
            unsafe {
                approve(i.place, &i.name, *on);
            }
        }
    }
    if let Some(p) = o.park {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        crate::services::apply(&mut crate::services::Real, &p)
    }
}

// ---- автозапуск самого Orbit ----
fn exe() -> String {
    std::env::current_exe().unwrap_or_default().display().to_string()
}
pub fn autorun() -> bool {
    unsafe { read_str(HKEY_CURRENT_USER, RUN, "Orbit").is_some() }
}
pub fn set_autorun(on: bool) {
    unsafe {
        if on {
            write_str(RUN, "Orbit", &format!("\"{}\"", exe()));
        } else {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &key(RUN), w!("Orbit"));
        }
    }
}
// ---- Orbit вместо Проводника (только для текущего пользователя) ----
pub fn shell() -> bool {
    unsafe {
        read_str(HKEY_CURRENT_USER, LOGON, "Shell").is_some_and(|s| s.to_lowercase().contains("--shell"))
    }
}
pub fn set_shell(on: bool) -> bool {
    unsafe {
        if on {
            // чужую оболочку не перезаписываем
            if read_str(HKEY_CURRENT_USER, LOGON, "Shell").is_some() && !shell() {
                return false;
            }
            write_str(LOGON, "Shell", &format!("\"{}\" --shell", exe()))
        } else {
            !shell() || RegDeleteKeyValueW(HKEY_CURRENT_USER, &key(LOGON), w!("Shell")).is_ok()
        }
    }
}
pub fn desktop_ready() -> bool {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None).is_ok() }
}
/// Запускает обычный рабочий стол. Проводник становится рабочим столом, только когда он
/// записан оболочкой, поэтому на время старта наша запись убирается и затем возвращается.
pub fn start_desktop() {
    if desktop_ready() {
        return;
    }
    let ours = shell();
    if ours {
        set_shell(false);
    }
    let _ = Command::new(var("WINDIR").join("explorer.exe")).spawn();
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(200));
        if desktop_ready() {
            break;
        }
    }
    if ours {
        std::thread::sleep(Duration::from_millis(1500));
        set_shell(true);
    }
}
fn expand(s: &str) -> String {
    unsafe {
        let mut b = vec![0u16; 4096];
        let n = ExpandEnvironmentStringsW(&HSTRING::from(s), Some(&mut b)) as usize;
        if n == 0 || n > b.len() {
            return s.into();
        }
        String::from_utf16_lossy(&b[..n - 1])
    }
}
/// "C:\a b\c.exe" -x  ->  (путь, аргументы)
pub fn split(cmd: &str) -> (String, String) {
    let s = expand(cmd.trim());
    if let Some(t) = s.strip_prefix('"') {
        if let Some((a, b)) = t.split_once('"') {
            return (a.into(), b.trim().into());
        }
    }
    let low = s.to_ascii_lowercase();
    for (i, _) in low.match_indices(".exe") {
        let (a, b) = s.split_at(i + 4);
        if PathBuf::from(a).is_file() {
            return (a.into(), b.trim().into());
        }
    }
    match s.split_once(' ') {
        Some((a, b)) if !PathBuf::from(&s).is_file() => (a.into(), b.into()),
        _ => (s, String::new()),
    }
}
/// Без Проводника автозапуск не срабатывает: стартуем сами, но только нужное.
pub fn start_essential() {
    for i in list().iter().filter(|i| i.on && i.keep) {
        let (f, a) = split(&i.cmd);
        unsafe {
            ShellExecuteW(None, w!("open"), &HSTRING::from(f), &HSTRING::from(a), None, SW_SHOWMINNOACTIVE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registry_round_trip() {
        std::env::set_var("ORBIT_TEST_REG", "OrbitUnitTest");
        unsafe {
            write_str(RUN, "Spam", "C:\\spam.exe /x");
            write_str(RUN, "FlClash", "C:\\flclash.exe");
        }
        let get = |n: &str| list().into_iter().find(|i| i.name == n && i.place == 0).unwrap();
        assert!(get("Spam").on && !get("Spam").keep && get("FlClash").keep);
        assert!(set(&[get("Spam")], false).is_none());
        assert!(!get("Spam").on && get("FlClash").on);
        set(&[get("Spam")], true);
        assert!(get("Spam").on);
        assert!(!shell() && set_shell(true) && shell());
        assert!(set_shell(false) && !shell());
        unsafe { write_str(LOGON, "Shell", "other.exe") };
        assert!(!set_shell(true), "чужая оболочка не должна перезаписываться");
        assert!(set_shell(false));
        unsafe {
            assert_eq!(read_str(HKEY_CURRENT_USER, LOGON, "Shell").unwrap(), "other.exe");
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, w!("Software\\OrbitUnitTest"));
        }
    }
    #[test]
    fn command_line() {
        assert_eq!(split("\"C:\\a b\\c.exe\" -x 1"), ("C:\\a b\\c.exe".into(), "-x 1".into()));
        let (f, a) = split("%WINDIR%\\explorer.exe /q");
        assert!(f.to_lowercase().ends_with("windows\\explorer.exe") && a == "/q");
    }
}
