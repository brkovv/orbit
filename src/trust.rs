//! Программы, которые Orbit открывает с правами администратора без вопроса Windows.
//! Каждую человек один раз подтверждает в запросе Windows. Разрешение — задача Планировщика, изменить её
//! может только администратор. Годятся лишь программы из Program Files, которые сами просят такие права
//! и файлы которых нельзя подменить, не будучи администратором.
use crate::catalog::Entry;
use std::{
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        Storage::FileSystem::WIN32_FIND_DATAW,
        System::{Com::*, LibraryLoader::*, TaskScheduler::*, Variant::VARIANT},
        UI::{Shell::*, WindowsAndMessaging::SW_HIDE},
    },
};
const PREFIX: &str = "Orbit Admin ";

#[derive(Clone, PartialEq, Debug)]
pub struct Prog {
    pub name: String,
    pub exe: PathBuf,
    pub on: bool,
    /// Почему разрешить нельзя
    pub bad: Option<String>,
}
fn low(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}
/// Настоящие папки Program Files: переменным среды тут верить нельзя
fn roots() -> Vec<PathBuf> {
    [FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86]
        .iter()
        .filter_map(|id| unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0.cast()));
            Some(PathBuf::from(s?))
        })
        .collect()
}
/// Папка Program Files, в которой лежит программа
fn under(exe: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    use std::path::Component::*;
    let plain = exe.components().all(|c| matches!(c, Prefix(_) | RootDir | Normal(_)));
    let exe = low(exe);
    let good = plain && exe.ends_with(".exe") && !exe.contains(['"', '%', '<', '>', '/']) && exe.matches(':').count() == 1;
    roots.iter().find(|r| good && exe.starts_with(&(low(r) + "\\"))).cloned()
}
/// Система, администраторы и установщик Windows; CREATOR OWNER сам по себе никому прав не даёт
fn boss(sid: &str) -> bool {
    ["S-1-5-18", "S-1-5-32-544", "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464", "S-1-3-0"].contains(&sid)
}
/// Запись, добавление, удаление, смена прав и владельца
const CHANGE: u32 = 0x2 | 0x4 | 0x40 | 0x1_0000 | 0x4_0000 | 0x8_0000 | 0x1000_0000 | 0x4000_0000;
unsafe fn text(s: PSID) -> String {
    let mut p = PWSTR::null();
    if ConvertSidToStringSidW(s, &mut p).is_err() {
        return String::new();
    }
    let v = p.to_string().unwrap_or_default();
    let _ = LocalFree(Some(HLOCAL(p.0.cast())));
    v
}
/// Менять это может только администратор. Любая неясность — нет.
fn locked(p: &Path) -> bool {
    // ссылка могла бы увести в чужую папку
    if !std::fs::symlink_metadata(p).is_ok_and(|m| m.file_attributes() & 0x400 == 0) {
        return false;
    }
    unsafe {
        let (mut owner, mut acl, mut sd) = (PSID::default(), std::ptr::null_mut::<ACL>(), PSECURITY_DESCRIPTOR::default());
        let r = GetNamedSecurityInfoW(&HSTRING::from(p.as_os_str()), SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION, Some(&mut owner), None, Some(&mut acl), None, &mut sd);
        if r != ERROR_SUCCESS {
            return false;
        }
        let mut ok = boss(&text(owner)) && !acl.is_null();
        if ok {
            for n in 0..(*acl).AceCount as u32 {
                let mut a = std::ptr::null_mut();
                if GetAce(acl, n, &mut a).is_err() {
                    ok = false;
                    break;
                }
                let head = &*a.cast::<ACE_HEADER>();
                match head.AceType {
                    // разрешение: 8 — действует только на будущие вложенные файлы
                    0 if head.AceFlags & 8 == 0 => {
                        let a = &*a.cast::<ACCESS_ALLOWED_ACE>();
                        ok &= a.Mask & CHANGE == 0 || boss(&text(PSID((&a.SidStart as *const u32 as *mut u32).cast())))
                    }
                    0 | 1 => {}
                    _ => ok = false,
                }
            }
        }
        let _ = LocalFree(Some(HLOCAL(sd.0)));
        ok
    }
}
/// Просит ли программа права администратора сама
fn wants(exe: &Path) -> bool {
    unsafe {
        let Ok(m) = LoadLibraryExW(&HSTRING::from(exe.as_os_str()), None, LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE) else { return false };
        // 24 — манифест, 1 — его номер у программ
        let r = FindResourceW(Some(m), PCWSTR(1 as _), PCWSTR(24 as _));
        let s = (!r.is_invalid()).then(|| {
            let n = SizeofResource(Some(m), r) as usize;
            let p = LoadResource(Some(m), r).map(|h| LockResource(h)).unwrap_or(std::ptr::null_mut());
            if p.is_null() { String::new() } else { String::from_utf8_lossy(std::slice::from_raw_parts(p.cast(), n)).into_owned() }
        });
        let _ = FreeLibrary(m);
        s.is_some_and(|s| level(&s))
    }
}
fn level(xml: &str) -> bool {
    let Some(s) = xml.split("requestedExecutionLevel").nth(1) else { return false };
    let s = s.split('>').next().unwrap_or_default();
    s.contains("requireAdministrator") || s.contains("highestAvailable")
}
/// Можно ли выдать разрешение. Проверяется и перед вопросом, и с правами администратора, и при каждом запуске.
pub fn check(exe: &Path) -> std::result::Result<(), String> {
    let Some(root) = under(exe, &roots()) else { return Err("Программа не из Program Files".into()) };
    if !exe.is_file() {
        return Err("Программы больше нет на месте".into());
    }
    let open = |p: &Path| Err(format!("Нельзя: «{}» может изменить любая программа", p.file_name().unwrap_or_default().to_string_lossy()));
    for p in exe.ancestors().take_while(|p| low(p) != low(&root)) {
        if !locked(p) {
            return open(p);
        }
    }
    // библиотеки рядом с программой и во вложенных папках исполняются вместе с ней
    let (mut dirs, mut n) = (vec![exe.parent().unwrap().to_path_buf()], 0);
    while let Some(d) = dirs.pop() {
        let Ok(l) = std::fs::read_dir(&d) else { return open(&d) };
        for f in l {
            let Ok(p) = f.map(|f| f.path()) else { return open(&d) };
            n += 1;
            if n > 5000 {
                return Err("Нельзя: у программы слишком много файлов, чтобы проверить каждый".into());
            }
            if !locked(&p) {
                return open(&p);
            }
            if p.is_dir() {
                dirs.push(p)
            }
        }
    }
    if !wants(exe) {
        return Err("Программа не просит прав администратора".into());
    }
    Ok(())
}

/// Программа, на которую указывает ярлык. С параметрами не берём: они остались бы без проверки.
fn target(id: &str) -> Option<PathBuf> {
    let l = id.to_lowercase();
    if l.ends_with(".exe") {
        return Some(id.into());
    }
    if !l.ends_with(".lnk") {
        return None;
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let s: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        s.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(id), STGM_READ).ok()?;
        let (mut p, mut a) = ([0u16; 1024], [0u16; 1024]);
        s.GetPath(&mut p, &mut WIN32_FIND_DATAW::default(), 0).ok()?;
        s.GetArguments(&mut a).ok()?;
        let cut = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
        (cut(&a).trim().is_empty() && p[0] != 0).then(|| cut(&p).into())
    }
}

// ---------- задачи ----------
/// Имя задачи: одна программа — одна задача
fn task(exe: &Path) -> String {
    let h = low(exe).bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    format!("{PREFIX}{h:016x}")
}
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}
fn xml(sid: &str, exe: &Path) -> String {
    let dir = esc(&exe.parent().unwrap_or(exe).to_string_lossy());
    let exe = esc(&exe.to_string_lossy());
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?><Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><RegistrationInfo><Description>Orbit: запуск этой программы с правами администратора без вопроса. Убрать: Система, «Права администратора».</Description></RegistrationInfo><Triggers/><Principals><Principal id="Author"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals><Settings><MultipleInstancesPolicy>Parallel</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><AllowStartOnDemand>true</AllowStartOnDemand><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>5</Priority></Settings><Actions Context="Author"><Exec><Command>{exe}</Command><WorkingDirectory>{dir}</WorkingDirectory></Exec></Actions></Task>"#
    )
}
/// Программа из текста задачи; чужая или изменённая задача не считается
fn command(xml: &str) -> Option<PathBuf> {
    let c = xml.split("<Command>").nth(1)?.split("</Command>").next()?;
    let ours = xml.contains("HighestAvailable") && !xml.contains("<Arguments>") && xml.matches("<Exec>").count() == 1;
    ours.then(|| c.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").into())
}
unsafe fn list() -> Vec<(String, PathBuf)> {
    let get = || -> Result<Vec<(String, PathBuf)>> {
        let c = crate::heat::root()?.1.GetTasks(TASK_ENUM_HIDDEN.0)?;
        let mut v = vec![];
        for n in 1..=c.Count()? {
            let t = c.get_Item(&VARIANT::from(n))?;
            let name = t.Name()?.to_string();
            if name.starts_with(PREFIX) {
                if let Some(p) = command(&t.Xml()?.to_string()).filter(|p| task(p) == name) {
                    v.push((name, p))
                }
            }
        }
        Ok(v)
    };
    get().unwrap_or_default()
}
pub fn any() -> bool {
    unsafe { !list().is_empty() }
}
/// Список для настроек: что просит права и что уже разрешено
pub fn scan(lib: &[Entry]) -> Vec<Prog> {
    let have = unsafe { list() };
    let roots = roots();
    let mut out: Vec<Prog> = vec![];
    for e in lib.iter().filter(|e| !e.game && !e.absent) {
        let Some(exe) = target(&e.id).filter(|p| under(p, &roots).is_some() && p.is_file()) else { continue };
        let stem = low(Path::new(exe.file_stem().unwrap_or_default()));
        if stem.starts_with("unins") || out.iter().any(|p| low(&p.exe) == low(&exe)) || !wants(&exe) {
            continue;
        }
        let on = have.iter().any(|h| low(&h.1) == low(&exe));
        out.push(Prog { name: e.name.clone(), on, bad: check(&exe).err(), exe })
    }
    // разрешение осталось, а программы в меню уже нет: его надо уметь убрать
    for (_, exe) in have {
        if !out.iter().any(|p| low(&p.exe) == low(&exe)) {
            let name = exe.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            out.push(Prog { name, on: true, bad: check(&exe).err(), exe })
        }
    }
    out.sort_by_key(|p| (p.bad.is_some(), p.name.to_lowercase()));
    out
}
/// Открывает разрешённую программу. None — разрешения нет, запускать обычным путём.
pub fn run(id: &str) -> Option<PathBuf> {
    let exe = target(id).filter(|p| under(p, &roots()).is_some())?;
    unsafe {
        let t = crate::heat::root().ok()?.1.GetTask(&BSTR::from(task(&exe))).ok()?;
        let same = command(&t.Xml().ok()?.to_string()).is_some_and(|p| low(&p) == low(&exe));
        if !same || check(&exe).is_err() {
            return None;
        }
        t.Run(&VARIANT::default()).ok()?;
    }
    Some(exe)
}
/// Спрашивает права у Windows. None — человек отказал. exe пустой — убрать все разрешения.
pub fn ask(exe: &Path, on: bool) -> Option<HANDLE> {
    let hex: String = exe.to_string_lossy().bytes().map(|b| format!("{b:02x}")).collect();
    let me = HSTRING::from(std::env::current_exe().ok()?.as_os_str());
    let arg = HSTRING::from(format!("--trust {} {hex}", if on { "on" } else { "off" }));
    unsafe {
        let mut e = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(me.as_ptr()),
            lpParameters: PCWSTR(arg.as_ptr()),
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut e).ok()?;
        (!e.hProcess.is_invalid()).then_some(e.hProcess)
    }
}
fn unhex(hex: &str) -> Option<PathBuf> {
    let b: Option<Vec<u8>> = (0..hex.len() / 2).map(|i| u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()).collect();
    String::from_utf8(b?).ok().map(PathBuf::from)
}
/// Выполняется с правами администратора. Просьбе не верит: всё проверяет заново.
pub fn apply(on: bool, hex: &str) {
    unsafe {
        let (Some(exe), Ok((_, f))) = (unhex(hex), crate::heat::root()) else { return };
        if !on {
            for (name, p) in list() {
                if hex.is_empty() || low(&p) == low(&exe) {
                    let _ = f.DeleteTask(&BSTR::from(name), 0);
                }
            }
            return;
        }
        let Some(sid) = crate::heat::sid() else { return };
        if check(&exe).is_err() {
            return;
        }
        let e = VARIANT::default();
        // сам человек может задачу только прочитать и запустить
        let rights = VARIANT::from(BSTR::from(guard(&sid)));
        let _ = f.RegisterTask(&BSTR::from(task(&exe)), &BSTR::from(xml(&sid, &exe)), TASK_CREATE_OR_UPDATE.0, &e, &e, TASK_LOGON_INTERACTIVE_TOKEN, &rights);
    }
}
fn guard(sid: &str) -> String {
    format!("O:BAG:BAD:P(A;;FA;;;BA)(A;;FA;;;SY)(A;;GRGX;;;{sid})")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_real_program_files() {
        let r = [PathBuf::from(r"C:\Program Files"), PathBuf::from(r"C:\Program Files (x86)")];
        let ok = |p: &str| under(Path::new(p), &r).is_some();
        assert!(ok(r"C:\Program Files\A\a.exe") && ok(r"c:\program files (X86)\A\a.EXE"));
        for p in [
            r"D:\Program Files\Nox\Nox.exe", r"C:\Program Files Fake\a.exe", r"C:\Program Files\..\Users\x\a.exe", r"C:\Program Files\A\a.bat", r"Program Files\a.exe",
            r"C:\Program Files\A\%x%.exe", r"C:\Program Files\A\a.txt:b.exe", r"\\server\Program Files\a.exe", "",
        ] {
            assert!(!ok(p), "{p}")
        }
        assert!(roots().len() == 2 && roots().iter().all(|r| r.is_dir()));
    }
    #[test]
    fn writable_places_are_refused() {
        // папка человека: он может менять её без прав администратора
        let d = std::env::temp_dir().join(format!("orbit-trust-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        assert!(!locked(&d) && !locked(&d.join("нет")));
        std::fs::remove_dir(&d).unwrap();
        let win = crate::catalog::var("WINDIR");
        assert!(locked(&win.join("system32").join("notepad.exe")));
        assert!(check(&win.join("regedit.exe")).is_err(), "не из Program Files");
        assert!(boss("S-1-5-18") && !boss("S-1-5-32-545") && !boss("S-1-1-0") && !boss(""));
    }
    #[test]
    fn asks_for_admin() {
        assert!(level(r#"<requestedExecutionLevel level="requireAdministrator" uiAccess="false"/>"#));
        assert!(level("<ms:requestedExecutionLevel uiAccess='false'\r\n level='highestAvailable'></x>"));
        assert!(!level(r#"<requestedExecutionLevel level="asInvoker"/><!-- requireAdministrator -->"#) && !level(""));
        let win = crate::catalog::var("WINDIR");
        assert!(wants(&win.join("regedit.exe")) && !wants(&win.join("system32").join("notepad.exe")));
    }
    #[test]
    fn task_is_ours_only() {
        let p = Path::new(r"C:\Program Files\A & B\a.exe");
        let x = xml("S-1-5-21-1", p);
        assert_eq!(command(&x).as_deref(), Some(p));
        assert!(x.contains("<Triggers/>") && x.contains(r"<WorkingDirectory>C:\Program Files\A &amp; B</WorkingDirectory>"));
        assert_eq!(command(&x.replace("</Command>", "</Command><Arguments>/x</Arguments>")), None);
        assert_eq!(task(p), task(Path::new(r"c:\program files\a & b\A.EXE")));
        assert_ne!(task(p), task(Path::new(r"C:\Program Files\A\a.exe")));
        let hex: String = p.to_string_lossy().bytes().map(|b| format!("{b:02x}")).collect();
        assert!(unhex(&hex).as_deref() == Some(p) && unhex("zz").is_none());
        // права на задачу понятны Windows, и записи у человека в них нет
        let g = guard("S-1-5-21-1-2-3-1001");
        unsafe {
            let mut sd = PSECURITY_DESCRIPTOR::default();
            ConvertStringSecurityDescriptorToSecurityDescriptorW(&HSTRING::from(&g), SDDL_REVISION_1, &mut sd, None).unwrap();
            let _ = LocalFree(Some(HLOCAL(sd.0)));
        }
        assert!(g.contains("GRGX;;;S-1-5-21") && !g.contains("FA;;;S-1-5-21"));
    }
    /// Windows принимает текст задачи; флаг 1 — только проверить, задача не создаётся
    #[test]
    #[ignore]
    fn windows_understands_the_task() {
        unsafe {
            let (_, f) = crate::heat::root().unwrap();
            let sid = crate::heat::sid().unwrap();
            let e = VARIANT::default();
            let p = Path::new(r"C:\Program Files\Orbit & Test\a.exe");
            let put = |x: &str| f.RegisterTask(&BSTR::from(task(p)), &BSTR::from(x), 1, &e, &e, TASK_LOGON_INTERACTIVE_TOKEN, &VARIANT::from(BSTR::from(guard(&sid))));
            let r = put(&xml(&sid, p));
            println!("{:?}", r.as_ref().map(|_| ()));
            assert!(r.is_ok() || r.is_err_and(|e| e.code().is_ok()));
            assert!(put("<Task>").is_err_and(|e| e.code().is_err()), "проверка должна замечать ошибки");
            assert!(f.GetTask(&BSTR::from(task(p))).is_err(), "ничего не создано");
        }
    }
    /// Что нашлось на этом компьютере; ничего не меняет
    #[test]
    #[ignore]
    fn here() {
        let t = std::time::Instant::now();
        let v = scan(&crate::catalog::scan(&Default::default()));
        for p in &v {
            println!("{:?}", p)
        }
        println!("{} за {:?}, разрешено {}", v.len(), t.elapsed(), any());
        for p in [r"C:\Program Files\Google\Chrome\Application\chrome.exe", r"C:\Program Files (x86)\WinRAR\WinRAR.exe", r"C:\Program Files\CPUID\CPU-Z\cpuz.exe"] {
            println!("{p}: {:?}", check(Path::new(p)))
        }
    }
}
