use crate::catalog::*;
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use windows::{
    core::*,
    Win32::{
        Devices::Bluetooth::*,
        Foundation::*,
        Media::Audio::{Endpoints::*, *},
        System::{Com::*, Power::SetSuspendState, ProcessStatus::*, SystemInformation::*, Threading::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
#[link(name = "wlanapi", kind = "raw-dylib")]
extern "system" {
    fn WlanOpenHandle(ver: u32, r: usize, v: *mut u32, h: *mut usize) -> u32;
    fn WlanEnumInterfaces(h: usize, r: usize, p: *mut *mut u8) -> u32;
    fn WlanFreeMemory(p: *mut u8);
    fn WlanCloseHandle(h: usize, r: usize) -> u32;
}
#[link(name = "wininet", kind = "raw-dylib")]
extern "system" {
    fn InternetGetConnectedState(flags: *mut u32, res: u32) -> i32;
}
#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtSuspendProcess(h: HANDLE) -> i32;
    fn NtResumeProcess(h: HANDLE) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn ProcessIdToSessionId(pid: u32, s: *mut u32) -> i32;
}
unsafe fn wifi() -> &'static str {
    let mut v = 0;
    let mut h = 0;
    let mut p = std::ptr::null_mut();
    let mut connected = false;
    if WlanOpenHandle(2, 0, &mut v, &mut h) == 0 {
        if WlanEnumInterfaces(h, 0, &mut p) == 0 && !p.is_null() {
            for i in 0..*(p as *const u32) as usize {
                if *(p.add(8 + 532 * i + 528) as *const u32) == 1 {
                    connected = true
                }
            }
            WlanFreeMemory(p)
        }
        WlanCloseHandle(h, 0);
    }
    if connected {
        "Wi-Fi"
    } else if InternetGetConnectedState(&mut v, 0) != 0 {
        "Сеть"
    } else {
        "Офлайн"
    }
}
unsafe fn bt() -> &'static str {
    let mut h = HANDLE::default();
    let params = BLUETOOTH_FIND_RADIO_PARAMS {
        dwSize: size_of::<BLUETOOTH_FIND_RADIO_PARAMS>() as u32,
    };
    if let Ok(f) = BluetoothFindFirstRadio(&params, &mut h) {
        let _ = BluetoothFindRadioClose(f);
        let _ = CloseHandle(h);
        let query = BLUETOOTH_DEVICE_SEARCH_PARAMS {
            dwSize: size_of::<BLUETOOTH_DEVICE_SEARCH_PARAMS>() as u32,
            fReturnConnected: true.into(),
            ..Default::default()
        };
        let mut info = BLUETOOTH_DEVICE_INFO {
            dwSize: size_of::<BLUETOOTH_DEVICE_INFO>() as u32,
            ..Default::default()
        };
        if let Ok(found) = BluetoothFindFirstDevice(&query, &mut info) {
            let _ = BluetoothFindDeviceClose(found);
            return "Связь";
        }
        return "Вкл";
    }
    "Выкл"
}
pub unsafe fn volume(action: i32) -> Result<(i32, bool)> {
    let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let device = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
    let vol: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
    if action == -2 {
        vol.SetMute(!vol.GetMute()?.as_bool(), std::ptr::null())?;
    }
    if (0..=100).contains(&action) {
        vol.SetMasterVolumeLevelScalar(action as f32 / 100., std::ptr::null())?;
        if action > 0 {
            vol.SetMute(false, std::ptr::null())?
        }
    }
    Ok((
        (vol.GetMasterVolumeLevelScalar()? * 100.).round() as i32,
        vol.GetMute()?.as_bool(),
    ))
}
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Status {
    pub level: i32,
    pub mute: bool,
    pub net: &'static str,
    pub bt: &'static str,
    pub ram: u32,
    pub used: f32,
}
/// Занятая память: ГБ и проценты
pub fn ram() -> (f32, u32) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe {
        let _ = GlobalMemoryStatusEx(&mut m);
    }
    ((m.ullTotalPhys - m.ullAvailPhys) as f32 / 1073741824., m.dwMemoryLoad)
}
/// Состояние опрашивается отдельным потоком, чтобы не тормозить кадры.
pub fn watch(out: Arc<Mutex<Status>>, busy: Arc<std::sync::atomic::AtomicBool>) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut n = 0u32;
        let (mut net, mut b) = ("", "");
        loop {
            if !busy.load(std::sync::atomic::Ordering::Relaxed) {
                if n % 4 == 0 {
                    net = wifi();
                    b = bt();
                }
                let (level, mute) = volume(-1).unwrap_or((-1, false));
                let mut m = MEMORYSTATUSEX {
                    dwLength: size_of::<MEMORYSTATUSEX>() as u32,
                    ..Default::default()
                };
                let _ = GlobalMemoryStatusEx(&mut m);
                let used = (m.ullTotalPhys - m.ullAvailPhys) as f32 / 1073741824.;
                *out.lock().unwrap() = Status {
                    level,
                    mute,
                    net,
                    bt: b,
                    ram: m.dwMemoryLoad,
                    used,
                };
                n += 1;
            }
            std::thread::sleep(Duration::from_millis(1500));
        }
    });
}
pub fn power(kind: usize) {
    if std::env::var_os("ORBIT_TEST").is_some() {
        // проверка: компьютер не усыпляем, только записываем
        let _ = fs::write(dir().join("power.txt"), kind.to_string());
        return;
    }
    unsafe {
        if kind == 0 {
            let _ = SetSuspendState(false, false, false);
            return;
        }
    }
    let _ = std::process::Command::new(var("WINDIR").join("system32/shutdown.exe"))
        .args([if kind == 1 { "/r" } else { "/s" }, "/t", "0"])
        .spawn();
}
pub unsafe fn open(h: HWND, id: &str) -> bool {
    open_with(h, id, "")
}
/// То же с параметрами запуска
pub unsafe fn open_with(h: HWND, id: &str, more: &str) -> bool {
    let cmd = if id.starts_with(r"shell:AppsFolder\") {
        "explorer.exe"
    } else {
        id
    };
    let arg = if cmd == "explorer.exe" {
        id
    } else if id.to_ascii_lowercase().ends_with("steam.exe") && more.is_empty() {
        "-bigpicture"
    } else {
        more
    };
    let cwd = std::path::Path::new(id)
        .parent()
        .filter(|v| v.is_dir())
        .map(|v| HSTRING::from(v.as_os_str()))
        .unwrap_or_default();
    ShellExecuteW(
        Some(h),
        w!("open"),
        &HSTRING::from(cmd),
        &HSTRING::from(arg),
        &cwd,
        SW_SHOWNORMAL,
    )
    .0 as isize
        > 32
}
pub unsafe fn choose(h: HWND, folder: bool) -> Result<PathBuf> {
    let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    dialog.SetOptions(FOS_FILEMUSTEXIST | FOS_FORCEFILESYSTEM | FOS_NODEREFERENCELINKS | if folder { FOS_PICKFOLDERS } else { Default::default() })?;
    dialog.Show(Some(h))?;
    let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
    let s = path.to_string()?;
    CoTaskMemFree(Some(path.0.cast()));
    Ok(PathBuf::from(s))
}

/// Картинки из «Изображений», «Загрузок» и с рабочего стола, сначала новые
pub fn pictures() -> Vec<PathBuf> {
    let mut dirs: Vec<(PathBuf, u32)> = match std::env::var_os("ORBIT_PICS") {
        Some(p) => vec![(p.into(), 0)],
        None => [FOLDERID_Pictures, FOLDERID_Downloads, FOLDERID_Desktop]
            .iter()
            .filter_map(|id| unsafe {
                let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
                let s = p.to_string().ok();
                CoTaskMemFree(Some(p.0.cast()));
                Some((PathBuf::from(s?), 0))
            })
            .collect(),
    };
    let (mut out, mut seen) = (vec![], 0);
    while let Some((d, deep)) = dirs.pop() {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            seen += 1;
            let Ok(m) = e.metadata() else { continue };
            let p = e.path();
            if m.is_dir() {
                if deep < 2 && !e.file_name().to_string_lossy().starts_with('.') {
                    dirs.push((p, deep + 1))
                }
            } else if crate::ui::is_pic(&p) && m.len() > 2000 {
                out.push((m.modified().ok(), p))
            }
        }
        // огромные папки не должны задерживать меню
        if seen > 20000 {
            break;
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.truncate(300);
    out.into_iter().map(|x| x.1).collect()
}

/// Открытая игра или программа
#[derive(Clone, Debug, Default)]
pub struct Task {
    pub h: isize,
    pub pid: u32,
    pub path: PathBuf,
    pub title: String,
    /// Номер в библиотеке
    pub entry: Option<usize>,
    pub game: bool,
    /// Сколько работает, минут
    pub minutes: i64,
}
/// Какой записи библиотеки принадлежит программа
fn owner(lib: &[Entry], path: &str, title: &str, pid: u32) -> Option<usize> {
    if let Some(i) = crate::emu::owner(lib, path, title, pid) {
        return Some(i);
    }
    let stem = path.rsplit('\\').next().unwrap_or_default().trim_end_matches(".exe");
    let title = title.to_lowercase();
    lib.iter()
        .position(|e| !e.absent && !e.dir.is_empty() && path.starts_with(&e.dir))
        .or_else(|| lib.iter().position(|e| !e.absent && e.id.to_lowercase() == path))
        .or_else(|| {
            let java = stem == "javaw" && title.starts_with("minecraft");
            lib.iter().position(|e| java && e.name == "Minecraft Launcher")
        })
        .or_else(|| {
            lib.iter().position(|e| {
                if e.absent {
                    return false;
                }
                let id = e.id.to_lowercase();
                let name = id.strip_suffix(".lnk").and_then(|s| s.rsplit('\\').next());
                name.is_some_and(|n| n == stem || n == title)
            })
        })
}
unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
    (*(l.0 as *mut Vec<HWND>)).push(h);
    true.into()
}
unsafe fn windows() -> Vec<HWND> {
    let mut v: Vec<HWND> = vec![];
    let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize));
    v
}
/// Видимое окно и какую часть экрана оно занимает
#[derive(Clone, Debug)]
pub struct Win {
    pub h: isize,
    pub path: String,
    pub entry: Option<usize>,
    pub share: f32,
    /// Свёрнуто или слишком мало, чтобы быть настоящим окном
    pub small: bool,
}
/// Все видимые окна программ, верхнее первым
pub fn wins(lib: &[Entry]) -> Vec<Win> {
    use windows::Win32::Graphics::{Dwm::*, Gdi::*};
    let mut out = vec![];
    unsafe {
        for h in windows() {
            let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
            if !IsWindowVisible(h).as_bool() || ex.0 & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT).0 != 0 && !ex.contains(WS_EX_APPWINDOW) {
                continue;
            }
            let mut cloak = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut cloak as *mut u32).cast(), 4);
            let mut b = [0u16; 256];
            let n = GetClassNameW(h, &mut b) as usize;
            let class = String::from_utf16_lossy(&b[..n]);
            let shell = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Ghost"].contains(&class.as_str()) || class.starts_with("Orbit") && class != "OrbitPlay";
            if cloak != 0 || shell {
                continue;
            }
            let n = InternalGetWindowText(h, &mut b) as usize;
            let title = String::from_utf16_lossy(&b[..n]);
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
            let path = image(p);
            let _ = CloseHandle(p);
            let Some(path) = path.map(|p| p.to_string_lossy().to_lowercase()) else { continue };
            let (mut q, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
            let _ = GetWindowRect(h, &mut q);
            let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY), &mut m);
            let e = m.rcMonitor;
            let w = (q.right.min(e.right) - q.left.max(e.left)).max(0) as f32;
            let hh = (q.bottom.min(e.bottom) - q.top.max(e.top)).max(0) as f32;
            let all = ((e.right - e.left) * (e.bottom - e.top)).max(1) as f32;
            out.push(Win {
                h: h.0 as isize,
                entry: owner(lib, &path, &title, pid),
                path,
                share: w * hh / all,
                small: IsIconic(h).as_bool() || w < 120. || hh < 60.,
            })
        }
    }
    out
}
/// Окна, между которыми есть смысл переключаться; верхнее первым.
pub fn tasks(lib: &[Entry]) -> Vec<Task> {
    use windows::Win32::Graphics::Dwm::*;
    let mut out: Vec<Task> = vec![];
    unsafe {
        let now = GetSystemTimeAsFileTime();
        let now = (now.dwHighDateTime as u64) << 32 | now.dwLowDateTime as u64;
        for h in windows() {
            let ex = WINDOW_EX_STYLE(GetWindowLongPtrW(h, GWL_EXSTYLE) as u32);
            let skip = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
            if !IsWindowVisible(h).as_bool() || ex.0 & skip.0 != 0 && !ex.contains(WS_EX_APPWINDOW) || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.0.is_null()) {
                continue;
            }
            let mut cloak = 0u32;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&mut cloak as *mut u32).cast(), 4);
            let mut b = [0u16; 256];
            let n = GetClassNameW(h, &mut b) as usize;
            let class = String::from_utf16_lossy(&b[..n]);
            let n = InternalGetWindowText(h, &mut b) as usize;
            let title = String::from_utf16_lossy(&b[..n]);
            let shell = ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd", "Ghost"].contains(&class.as_str()) || class.starts_with("Orbit") && class != "OrbitPlay";
            if cloak != 0 || shell || title.trim().is_empty() {
                continue;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { continue };
            let (path, start) = (image(p), born(p));
            let _ = CloseHandle(p);
            let Some(path) = path else { continue };
            let low = path.to_string_lossy().to_lowercase();
            // у приложений Store один общий процесс, различаем их по заголовку
            let store = low.ends_with("\\applicationframehost.exe");
            if low.ends_with("\\textinputhost.exe") || out.iter().any(|t| t.path == path && (!store || t.title == title)) {
                continue;
            }
            let entry = owner(lib, &low, &title, pid);
            out.push(Task {
                h: h.0 as isize,
                pid,
                game: entry.is_some_and(|i| lib[i].game),
                title: entry.map_or(title, |i| lib[i].name.clone()),
                path,
                entry,
                minutes: (now.saturating_sub(start) / 600_000_000) as i64,
            })
        }
    }
    out
}
/// Просит программу закрыться, как крестик в углу окна.
pub fn close(t: &Task) {
    unsafe {
        for h in windows() {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if h.0 as isize == t.h || pid == t.pid && IsWindowVisible(h).as_bool() && !t.path.ends_with("ApplicationFrameHost.exe") {
                let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
    }
}
/// Впереди окно Orbit Play с открытым сеансом PS5: кнопка PS и Create + Options нужны консоли.
pub fn remote_live() -> bool {
    unsafe {
        let h = GetForegroundWindow();
        !h.is_invalid() && !GetPropW(h, w!("OrbitPlayLive")).is_invalid()
    }
}
/// Закрывает принудительно, если это всё ещё та же программа.
pub fn kill(t: &Task) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, t.pid) else { return false };
        let win = var("WINDIR").to_string_lossy().to_lowercase() + "\\";
        let ok = image(p).as_ref() == Some(&t.path) && !t.path.to_string_lossy().to_lowercase().starts_with(&win) && TerminateProcess(p, 1).is_ok();
        let _ = CloseHandle(p);
        ok
    }
}

/// Группа фоновых процессов одной программы
#[derive(Clone, Debug)]
pub struct Group {
    pub name: String,
    /// Путь строчными буквами
    pub path: String,
    pub pids: Vec<u32>,
    pub mb: u64,
    /// Нельзя трогать: защита, драйверы, сеть, лаунчеры
    pub keep: bool,
}
pub unsafe fn image(h: HANDLE) -> Option<PathBuf> {
    let mut b = [0u16; 1024];
    let mut n = 1024;
    QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).ok()?;
    Some(PathBuf::from(String::from_utf16_lossy(&b[..n as usize])))
}
unsafe fn born(h: HANDLE) -> u64 {
    let mut t = [FILETIME::default(); 4];
    let [a, b, c, d] = &mut t;
    let _ = GetProcessTimes(h, a, b, c, d);
    (t[0].dwHighDateTime as u64) << 32 | t[0].dwLowDateTime as u64
}
/// Лаунчеры нужны самим играм (GTA -> Rockstar, South Park -> Ubisoft), игры — тем более.
fn needed(path: &str) -> bool {
    [
        "steam", "epic games", "epicgames", "rockstar", "ubisoft", "electronic arts", "ea desktop", "origin", "gog galaxy", "battle.net",
        "riot", "vanguard", "faceit", "easyanticheat", "battleye", "xboxgames", "gamingservices", "minecraft",
        "msedgewebview2", "\\windowsapps\\microsoft.", "\\driverstore\\", "wallpaper_engine",
        // WinRust вместо проводника Windows и ввод с геймпадов Xbox
        "\\rust-explorer\\", "\\topbar\\", "\\rs-search\\", "\\winrust\\", "gameinput", "xboxservice",
    ]
    .iter()
    .any(|k| path.contains(k))
        || crate::boot::essential(path)
        || crate::emu::is(path)
}
/// Все сторонние процессы текущего пользователя. Файлы Windows сюда не попадают никогда.
pub fn background() -> Vec<Group> {
    let mut out: BTreeMap<String, Group> = BTreeMap::new();
    let win = var("WINDIR").to_string_lossy().to_lowercase() + "\\";
    unsafe {
        let mut ids = vec![0u32; 8192];
        let mut bytes = 0;
        if EnumProcesses(ids.as_mut_ptr(), (ids.len() * 4) as u32, &mut bytes).is_err() {
            return vec![];
        }
        let me = std::process::id();
        let mut my = 0;
        ProcessIdToSessionId(me, &mut my);
        for &pid in &ids[..bytes as usize / 4] {
            let mut sid = 0;
            if pid == me || ProcessIdToSessionId(pid, &mut sid) == 0 || sid != my {
                continue;
            }
            // нет прав на приостановку = процесс системный или с правами администратора
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SUSPEND_RESUME, false, pid) else {
                continue;
            };
            let path = image(h);
            let mut m = PROCESS_MEMORY_COUNTERS::default();
            let _ = GetProcessMemoryInfo(h, &mut m, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
            let _ = CloseHandle(h);
            let Some(path) = path else { continue };
            let low = path.to_string_lossy().to_lowercase();
            let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
            if low.starts_with(&win) || name.to_lowercase().starts_with("orbit") {
                continue;
            }
            let g = out.entry(name.to_lowercase()).or_insert_with(|| Group {
                keep: needed(&low),
                name,
                path: low.clone(),
                pids: vec![],
                mb: 0,
            });
            g.pids.push(pid);
            g.mb += m.WorkingSetSize as u64 / 1048576;
        }
    }
    let mut v: Vec<_> = out.into_values().collect();
    v.sort_by_key(|g| (g.keep, std::cmp::Reverse(g.mb)));
    v
}
#[derive(Default)]
pub struct Focus {
    frozen: Vec<HANDLE>,
    slowed: Vec<HANDLE>,
    /// Время прошлого запуска игры: всё, что стартовало позже, может быть самой игрой
    since: u64,
}
fn journal() -> PathBuf {
    dir().join("frozen.json")
}
impl Focus {
    /// Приостанавливает лишнее на время игры. Возвращает (программ, МБ).
    /// `games` — папки уже запущенных игр, их трогать нельзя.
    pub fn reduce(&mut self, p: &Prefs, games: &[String]) -> (usize, u64) {
        self.restore();
        if p.mode == 0 {
            return (0, 0);
        }
        // ORBIT_ONLY ограничивает заморозку одной программой (для проверки)
        let only = std::env::var("ORBIT_ONLY").ok();
        let (mut n, mut mb, mut log) = (0, 0, vec![]);
        // то, что сейчас звучит, не замораживаем: иначе музыка оборвётся при запуске игры
        let loud = crate::media::loud();
        let picked: Vec<_> = background()
            .into_iter()
            .filter(|g| {
                let name = g.name.to_lowercase();
                !g.keep && !loud.contains(&name) && !games.iter().any(|d| g.path.starts_with(d)) && !p.awake.contains(&name) && only.as_ref().is_none_or(|o| *o == name)
            })
            .collect();
        unsafe {
            let open = |pid| {
                OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SUSPEND_RESUME | PROCESS_SET_QUOTA | PROCESS_SET_INFORMATION,
                    false,
                    pid,
                )
            };
            // Журнал пишется до заморозки: после сбоя программы будут разбужены при следующем запуске
            let mut all = vec![];
            for g in &picked {
                let mut hs = vec![];
                for &pid in &g.pids {
                    if let Ok(h) = open(pid) {
                        if self.since != 0 && born(h) > self.since {
                            let _ = CloseHandle(h);
                        } else {
                            hs.push((pid, h))
                        }
                    }
                }
                if !hs.is_empty() {
                    n += 1;
                    mb += g.mb;
                }
                log.extend(hs.iter().map(|(pid, h)| (*pid, born(*h))));
                all.extend(hs);
            }
            if p.mode == 2 {
                let _ = fs::create_dir_all(dir());
                if fs::write(journal(), serde_json::to_vec(&log).unwrap_or_default()).is_err() {
                    all.into_iter().for_each(|h| {
                        let _ = CloseHandle(h.1);
                    });
                    return (0, 0);
                }
            }
            for (_, h) in all {
                if p.mode == 1 {
                    if GetPriorityClass(h) == NORMAL_PRIORITY_CLASS.0 && SetPriorityClass(h, IDLE_PRIORITY_CLASS).is_ok() {
                        self.slowed.push(h)
                    } else {
                        let _ = CloseHandle(h);
                    }
                } else if NtSuspendProcess(h) >= 0 {
                    let _ = EmptyWorkingSet(h);
                    self.frozen.push(h)
                } else {
                    let _ = CloseHandle(h);
                }
            }
        }
        let t = unsafe { GetSystemTimeAsFileTime() };
        self.since = (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        (n, mb)
    }
    pub fn restore(&mut self) {
        unsafe {
            for h in self.frozen.drain(..) {
                NtResumeProcess(h);
                let _ = CloseHandle(h);
            }
            for h in self.slowed.drain(..) {
                let _ = SetPriorityClass(h, NORMAL_PRIORITY_CLASS);
                let _ = CloseHandle(h);
            }
        }
        let _ = fs::remove_file(journal());
    }
    /// Будит то, что осталось замороженным после аварийного завершения.
    pub fn recover() -> usize {
        let list: Vec<(u32, u64)> = fs::read(journal())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut n = 0;
        for (pid, t) in list {
            unsafe {
                if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SUSPEND_RESUME, false, pid) {
                    if born(h) == t && NtResumeProcess(h) >= 0 {
                        n += 1
                    }
                    let _ = CloseHandle(h);
                }
            }
        }
        let _ = fs::remove_file(journal());
        n
    }
}
impl Drop for Focus {
    fn drop(&mut self) {
        self.restore()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};
    /// Подопытный процесс: дописывает файл 10 раз в секунду, сам завершается через 40 с.
    /// Только число и время, без имён файлов
    #[test]
    #[ignore]
    fn count_pictures() {
        let t = std::time::Instant::now();
        println!("картинок {}, поиск {:?}", pictures().len(), t.elapsed())
    }
    #[test]
    #[ignore]
    fn ticker() {
        use std::io::Write;
        let Some(p) = std::env::var_os("ORBIT_TICK") else { return };
        let mut f = fs::File::create(p).unwrap();
        for _ in 0..400 {
            f.write_all(b".").unwrap();
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    #[test]
    fn who_owns_the_window() {
        let e = |name: &str, id: &str, dir: &str| Entry { name: name.into(), id: id.into(), dir: dir.into(), ..Default::default() };
        let lib = [
            e("Deadlock", "steam://rungameid/1422450", "d:\\steam\\steamapps\\common\\deadlock\\"),
            e("Deadlock 2", "steam://rungameid/5", "d:\\steam\\steamapps\\common\\deadlock 2\\"),
            e("Firefox", "C:\\Program Files\\Mozilla Firefox\\firefox.exe", ""),
            e("Obsidian", "C:\\Users\\x\\Desktop\\Obsidian.lnk", ""),
            e("Minecraft Launcher", "shell:AppsFolder\\M", "c:\\xboxgames\\minecraft launcher\\content\\"),
        ];
        for (path, title, want) in [
            ("d:\\steam\\steamapps\\common\\deadlock\\game\\bin\\deadlock.exe", "Deadlock", Some(0)),
            ("d:\\steam\\steamapps\\common\\deadlock 2\\a.exe", "x", Some(1)),
            ("c:\\program files\\mozilla firefox\\firefox.exe", "Новая вкладка", Some(2)),
            ("c:\\apps\\obsidian.exe", "Заметка", Some(3)),
            ("c:\\java\\bin\\javaw.exe", "Minecraft 1.21", Some(4)),
            ("c:\\java\\bin\\javaw.exe", "Другая программа", None),
        ] {
            assert_eq!(owner(&lib, path, title, 0), want, "{path}");
        }
    }
    /// Только чтение: какие окна видны на этом компьютере
    #[test]
    fn open_windows() {
        let lib = scan(&Prefs::default());
        let t = std::time::Instant::now();
        let v = tasks(&lib);
        println!("окон {} за {:?}", v.len(), t.elapsed());
        for t in &v {
            println!("ОКНО {} | {} | игра {} | {} мин", t.path.file_name().unwrap().to_string_lossy(), t.entry.is_some(), t.game, t.minutes)
        }
        assert!(v.iter().all(|t| t.h != 0 && t.pid != 0));
    }
    /// По растущему файлу видно, работает процесс или стоит.
    #[test]
    fn freeze_and_wake() {
        let tmp = std::env::temp_dir().join(format!("freeze-test-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        let exe = tmp.join("dummytick.exe");
        fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
        std::env::set_var("ORBIT_DATA", &tmp);
        std::env::set_var("ORBIT_ONLY", "dummytick");
        let log = tmp.join("out.txt");
        let mut child = Command::new(&exe)
            .args(["--exact", "system::tests::ticker", "--ignored"])
            .env("ORBIT_TICK", &log)
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        let grows = || {
            let a = fs::metadata(&log).unwrap().len();
            std::thread::sleep(Duration::from_millis(900));
            fs::metadata(&log).unwrap().len() > a
        };
        let list = background();
        let win = |n: &str| list.iter().any(|g| g.name.eq_ignore_ascii_case(n));
        let found = win("dummytick") && !win("explorer") && !win("svchost") && !win("dwm");
        let before = grows();
        let mut f = Focus::default();
        let mut p = Prefs { mode: 2, ..Default::default() };
        let n = f.reduce(&p, &[]).0;
        let frozen = !grows();
        f.restore();
        let woke = grows();
        // авария: дескрипторы потеряны, остаётся только журнал
        f.since = 0;
        f.reduce(&p, &[]);
        let again = !grows();
        std::mem::forget(std::mem::take(&mut f));
        let saved = Focus::recover();
        let healed = grows();
        // запущенную игру вторая игра не замораживает
        f.since = 0;
        let own = tmp.to_string_lossy().to_lowercase() + "\\";
        let spared = f.reduce(&p, &[own]).0 == 0;
        p.awake.push("dummytick".into());
        let skipped = f.reduce(&p, &[]).0 == 0 && spared;
        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_dir_all(&tmp);
        assert_eq!((found, before, n, frozen, woke, again, saved, healed, skipped), (true, true, 1, true, true, true, 1, true, true));
    }
}
