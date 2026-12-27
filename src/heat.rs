//! Температура процессора. Датчик отдаёт драйвер PawnIO, а он отвечает только администратору.
//! Поэтому читает его отдельная копия программы из Program Files, которую запускает задача Windows:
//! разрешение спрашивается один раз, при включении. Сам Orbit остаётся без прав администратора.
//! Копия умеет только читать температуру и закрывается вместе с Orbit.
use std::{
    path::PathBuf,
    ptr::{read_volatile, write_volatile},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Security::Authorization::ConvertSidToStringSidW,
        Security::*,
        System::{Com::*, LibraryLoader::*, Memory::*, TaskScheduler::*, Threading::*, Variant::VARIANT},
        UI::{Shell::*, WindowsAndMessaging::SW_HIDE},
    },
};

/// Подписанный модуль PawnIO для процессоров Intel (PawnIO.Modules, LGPL-2.1)
static MODULE: &[u8] = include_bytes!("../assets/IntelMSR.bin");
const TASK: PCWSTR = w!("OrbitSensor");
const SHARE: PCWSTR = w!("Local\\OrbitSensor1");
const DLL: PCWSTR = w!("C:\\Program Files\\PawnIO\\PawnIOLib.dll");

/// Ячейки общей памяти
const PARENT: usize = 0;
const WANT: usize = 1;
const TICK: usize = 2;
const TEMP: usize = 3;
const FAIL: usize = 4;

/// Предельная температура и запас до неё, как их сообщает процессор
fn degrees(target: u64, status: u64) -> Option<u32> {
    let (max, below) = ((target >> 16 & 0xff) as u32, (status >> 16 & 0x7f) as u32);
    let max = if (60..=125).contains(&max) { max } else { 100 };
    max.checked_sub(below).filter(|t| (1..=125).contains(t))
}
pub fn intel() -> bool {
    let v = std::arch::x86_64::__cpuid(0);
    (v.ebx, v.edx, v.ecx) == (0x756e_6547, 0x4965_6e69, 0x6c65_746e)
}
pub fn driver() -> bool {
    std::path::Path::new(&unsafe { DLL.to_string() }.unwrap_or_default()).is_file()
}

type Open = unsafe extern "system" fn(*mut HANDLE) -> HRESULT;
type Load = unsafe extern "system" fn(HANDLE, *const u8, usize) -> HRESULT;
type Exec = unsafe extern "system" fn(HANDLE, PCSTR, *const u64, usize, *mut u64, usize, *mut usize) -> HRESULT;
struct Sensor {
    h: HANDLE,
    exec: Exec,
    target: u64,
}
impl Sensor {
    unsafe fn open() -> std::result::Result<Self, u32> {
        if !intel() {
            return Err(1);
        }
        // папка Program Files: подменить библиотеку без прав администратора нельзя
        let m = LoadLibraryExW(DLL, None, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32).map_err(|_| 2u32)?;
        let f = |n: PCSTR| GetProcAddress(m, n).ok_or(2u32);
        let open: Open = std::mem::transmute(f(s!("pawnio_open"))?);
        let load: Load = std::mem::transmute(f(s!("pawnio_load"))?);
        let exec: Exec = std::mem::transmute(f(s!("pawnio_execute"))?);
        let mut h = HANDLE::default();
        open(&mut h).ok().map_err(|e| if e.code() == E_ACCESSDENIED { 3u32 } else { 4 })?;
        load(h, MODULE.as_ptr(), MODULE.len()).ok().map_err(|_| 5u32)?;
        let mut v = Self { h, exec, target: 0 };
        v.target = v.msr(0x1a2).ok_or(6u32)?;
        Ok(v)
    }
    unsafe fn msr(&self, n: u64) -> Option<u64> {
        let (mut out, mut got) = (0u64, 0usize);
        (self.exec)(self.h, s!("ioctl_read_msr"), &n, 1, &mut out, 1, &mut got).is_ok().then_some(out).filter(|_| got == 1)
    }
    unsafe fn read(&self) -> Option<u32> {
        degrees(self.target, self.msr(0x1b1)?)
    }
}

struct Share(HANDLE, *mut u32);
unsafe impl Send for Share {}
impl Share {
    unsafe fn view(h: HANDLE) -> Option<Self> {
        let p = MapViewOfFile(h, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, 64).Value.cast::<u32>();
        if p.is_null() {
            let _ = CloseHandle(h);
            return None;
        }
        Some(Self(h, p))
    }
    fn get(&self, n: usize) -> u32 {
        unsafe { read_volatile(self.1.add(n)) }
    }
    fn put(&self, n: usize, v: u32) {
        unsafe { write_volatile(self.1.add(n), v) }
    }
}
impl Drop for Share {
    fn drop(&mut self) {
        unsafe {
            let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: self.1.cast() });
            let _ = CloseHandle(self.0);
        }
    }
}

/// Копия с правами: пишет температуру раз в секунду, пока её просят
pub fn serve() {
    unsafe {
        let Some(s) = OpenFileMappingW((FILE_MAP_READ | FILE_MAP_WRITE).0, false, SHARE).ok().and_then(|h| Share::view(h)) else { return };
        let Ok(parent) = OpenProcess(PROCESS_SYNCHRONIZE, false, s.get(PARENT)) else { return };
        match Sensor::open() {
            Err(e) => s.put(FAIL, e),
            Ok(d) => {
                let mut idle = 0;
                while idle < 5 {
                    idle = if s.get(WANT) == 1 { 0 } else { idle + 1 };
                    if idle == 0 {
                        match d.read() {
                            Some(t) => {
                                s.put(TEMP, t);
                                s.put(FAIL, 0);
                                s.put(TICK, s.get(TICK).wrapping_add(1))
                            }
                            None => s.put(FAIL, 6),
                        }
                    }
                    if WaitForSingleObject(parent, 1000) != WAIT_TIMEOUT {
                        break;
                    }
                }
            }
        }
    }
}

/// Сторона Orbit: просит температуру и читает её
pub struct Heat {
    s: Share,
    tick: u32,
    seen: Instant,
    asked: Option<Instant>,
    fresh: bool,
}
impl Heat {
    pub fn new() -> Option<Self> {
        unsafe {
            let h = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, 64, SHARE).ok()?;
            let s = Share::view(h)?;
            s.put(PARENT, GetCurrentProcessId());
            s.put(FAIL, 0);
            s.put(WANT, 1);
            Some(Self { tick: s.get(TICK), s, seen: Instant::now(), asked: None, fresh: false })
        }
    }
    /// Err — номер причины, 0 — ответа ещё нет
    pub fn read(&mut self) -> std::result::Result<u32, u32> {
        let t = self.s.get(TICK);
        if t != self.tick {
            (self.tick, self.seen, self.fresh) = (t, Instant::now(), true)
        }
        if self.fresh && self.seen.elapsed().as_millis() < 3500 {
            return Ok(self.s.get(TEMP));
        }
        // молчит: запускаем снова, но не чаще раза в 10 секунд
        if self.asked.is_none_or(|a| a.elapsed().as_secs() >= 10) {
            self.asked = Some(Instant::now());
            unsafe {
                let _ = start();
            }
        }
        Err(self.s.get(FAIL))
    }
}
impl Drop for Heat {
    fn drop(&mut self) {
        self.s.put(WANT, 0)
    }
}
pub fn reason(n: u32) -> &'static str {
    match n {
        1 => "Температура читается только у процессоров Intel",
        2 | 4 => "Драйвер PawnIO не отвечает",
        3 => "Драйвер PawnIO не дал доступ",
        5 => "Драйвер PawnIO не принял модуль для Intel",
        6 => "Процессор не сообщил температуру",
        _ => "Датчик не ответил",
    }
}

pub unsafe fn root() -> Result<(ITaskService, ITaskFolder)> {
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let s: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_ALL)?;
    let e = VARIANT::default();
    s.Connect(&e, &e, &e, &e)?;
    let f = s.GetFolder(&BSTR::from("\\"))?;
    Ok((s, f))
}
unsafe fn start() -> Result<()> {
    root()?.1.GetTask(&BSTR::from_wide(TASK.as_wide()))?.Run(&VARIANT::default()).map(|_| ())
}
/// Разрешение уже выдано
pub fn installed() -> bool {
    unsafe { root().and_then(|r| r.1.GetTask(&BSTR::from_wide(TASK.as_wide()))).is_ok() }
}
fn home() -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0.cast()));
        Some(PathBuf::from(s?).join("Orbit"))
    }
}
pub unsafe fn sid() -> Option<String> {
    let mut t = HANDLE::default();
    OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).ok()?;
    let mut b = [0u64; 32];
    let mut n = 0;
    let ok = GetTokenInformation(t, TokenUser, Some(b.as_mut_ptr().cast()), 256, &mut n).is_ok();
    let _ = CloseHandle(t);
    let mut s = PWSTR::null();
    ConvertSidToStringSidW((*b.as_ptr().cast::<TOKEN_USER>()).User.Sid, &mut s).ok().filter(|_| ok)?;
    let v = s.to_string().ok();
    let _ = LocalFree(Some(HLOCAL(s.0.cast())));
    v
}
fn xml(sid: &str, exe: &str) -> String {
    let exe = exe.replace('&', "&amp;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?><Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task"><RegistrationInfo><Description>Orbit: температура процессора. Работает, только пока её показывает Orbit.</Description></RegistrationInfo><Triggers/><Principals><Principal id="Author"><UserId>{sid}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals><Settings><MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy><DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries><StopIfGoingOnBatteries>false</StopIfGoingOnBatteries><AllowStartOnDemand>true</AllowStartOnDemand><ExecutionTimeLimit>PT0S</ExecutionTimeLimit><Priority>7</Priority></Settings><Actions Context="Author"><Exec><Command>{exe}</Command><Arguments>--heat</Arguments></Exec></Actions></Task>"#
    )
}
/// Выполняется с правами администратора: ставит или убирает датчик
pub fn setup(on: bool) {
    unsafe {
        let (Some(dir), Ok((_, f))) = (home(), root()) else { return };
        let exe = dir.join("OrbitSensor.exe");
        if !on {
            let _ = f.DeleteTask(&BSTR::from_wide(TASK.as_wide()), 0);
            // своя копия могла ещё не закрыться
            for _ in 0..16 {
                if !exe.exists() || std::fs::remove_file(&exe).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(500))
            }
            // папка убирается, только если в ней больше ничего нет
            let _ = std::fs::remove_dir(&dir);
            return;
        }
        let Some(sid) = sid() else { return };
        let copied = std::env::current_exe().and_then(|me| {
            std::fs::create_dir_all(&dir)?;
            std::fs::copy(me, &exe)
        });
        if copied.is_err() && !exe.exists() {
            return;
        }
        let e = VARIANT::default();
        let _ = f.RegisterTask(&BSTR::from_wide(TASK.as_wide()), &BSTR::from(xml(&sid, &exe.display().to_string())), TASK_CREATE_OR_UPDATE.0, &e, &e, TASK_LOGON_INTERACTIVE_TOKEN, &e);
    }
}
/// Спрашивает права у Windows. None — пользователь отказал.
pub fn ask(on: bool) -> Option<HANDLE> {
    let exe = HSTRING::from(std::env::current_exe().ok()?.as_os_str());
    unsafe {
        let mut e = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(exe.as_ptr()),
            lpParameters: if on { w!("--sensor on") } else { w!("--sensor off") },
            nShow: SW_HIDE.0,
            ..Default::default()
        };
        ShellExecuteExW(&mut e).ok()?;
        (!e.hProcess.is_invalid()).then_some(e.hProcess)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn from_registers() {
        // предел 100°, до него 53°
        assert_eq!(degrees(100 << 16, 53 << 16 | 0x8000_0000), Some(47));
        assert_eq!(degrees(0, 60 << 16), Some(40), "предел не сообщён");
        assert_eq!(degrees(100 << 16, 127 << 16), None);
        assert_eq!(degrees(100 << 16, 0), Some(100));
    }
    /// Обмен через общую память без драйвера и без прав
    #[test]
    fn talk_through_memory() {
        unsafe {
            let h = CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, 64, w!("Local\\OrbitSensorTest")).unwrap();
            let a = Share::view(h).unwrap();
            let b = Share::view(OpenFileMappingW((FILE_MAP_READ | FILE_MAP_WRITE).0, false, w!("Local\\OrbitSensorTest")).unwrap()).unwrap();
            let mut o = Heat { tick: 0, s: a, seen: Instant::now(), asked: Some(Instant::now()), fresh: false };
            assert_eq!(o.read(), Err(0));
            b.put(FAIL, 3);
            assert_eq!(o.read(), Err(3));
            (b.put(TEMP, 47), b.put(TICK, 1));
            assert_eq!(o.read(), Ok(47));
            o.seen = Instant::now() - Duration::from_secs(5);
            assert_eq!(o.read(), Err(3), "старое число не показывается");
            drop(o);
            assert_eq!(b.get(WANT), 0);
        }
    }
    #[test]
    fn task_text() {
        let s = xml("S-1-5-21-1", r"C:\Program Files\Orbit\OrbitSensor.exe");
        assert!(s.contains("HighestAvailable") && s.contains("<Triggers/>") && s.contains("--heat"));
        assert!(unsafe { sid() }.unwrap().starts_with("S-1-5-"));
        assert!(home().unwrap().ends_with(r"Program Files\Orbit"));
    }
}
