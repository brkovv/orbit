//! Orbit в фоне: без окна, графики и списков. Сторонние программы без открытых окон работают
//! в экономном режиме Windows (EcoQoS) и первыми отдают память, если её не хватает.
//! Кнопка PS или Xbox снова открывает Orbit. Файлы и процессы самой Windows не затрагиваются.
use crate::{
    catalog::Prefs,
    pad,
    system::{background, tasks, Group},
};
use std::{
    collections::{HashMap, HashSet},
    ffi::c_void,
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::*, ProcessStatus::EmptyWorkingSet, Threading::*},
        UI::WindowsAndMessaging::*,
    },
};
const CLASS: PCWSTR = w!("OrbitQuiet");

unsafe fn throttle(h: HANDLE, on: bool) -> bool {
    let bit = if on { PROCESS_POWER_THROTTLING_EXECUTION_SPEED } else { 0 };
    // без маски скоростью снова управляет сама Windows
    let s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: bit, StateMask: bit };
    let m = MEMORY_PRIORITY_INFORMATION { MemoryPriority: if on { MEMORY_PRIORITY_LOW } else { MEMORY_PRIORITY_NORMAL } };
    let a = SetProcessInformation(h, ProcessPowerThrottling, (&s as *const PROCESS_POWER_THROTTLING_STATE).cast(), size_of_val(&s) as u32).is_ok();
    a && SetProcessInformation(h, ProcessMemoryPriority, (&m as *const MEMORY_PRIORITY_INFORMATION).cast(), size_of_val(&m) as u32).is_ok()
}
/// Программа сама выбрала себе режим: его не меняем
unsafe fn chosen(h: HANDLE) -> bool {
    let mut s = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ..Default::default() };
    GetProcessInformation(h, ProcessPowerThrottling, (&mut s as *mut PROCESS_POWER_THROTTLING_STATE).cast::<c_void>(), size_of_val(&s) as u32).is_ok() && s.ControlMask != 0
}
/// Кого перевести в экономный режим: не нужное системе, без окон на экране и без звука
fn pick(all: Vec<Group>, seen: &HashSet<u32>, loud: &HashSet<String>, awake: &[String]) -> Vec<u32> {
    all.into_iter()
        .filter(|g| {
            let n = g.name.to_lowercase();
            !g.keep && !loud.contains(&n) && !awake.contains(&n) && !g.pids.iter().any(|p| seen.contains(p))
        })
        .flat_map(|g| g.pids)
        .collect()
}
/// Процессы, чьи окна сейчас видны
unsafe fn shown() -> HashSet<u32> {
    let mut v: HashSet<u32> = tasks(&[]).into_iter().filter(|t| !IsIconic(HWND(t.h as _)).as_bool()).map(|t| t.pid).collect();
    let mut pid = 0;
    GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
    v.insert(pid);
    v
}
#[derive(Default)]
struct Eco {
    on: HashMap<u32, HANDLE>,
}
impl Eco {
    unsafe fn turn(&mut self, want: Vec<u32>) {
        let want: HashSet<u32> = want.into_iter().collect();
        self.on.retain(|pid, h| {
            let stay = want.contains(pid) && WaitForSingleObject(*h, 0) != WAIT_OBJECT_0;
            if !stay {
                throttle(*h, false);
                let _ = CloseHandle(*h);
            }
            stay
        });
        for pid in want {
            if self.on.contains_key(&pid) {
                continue;
            }
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION | PROCESS_SYNCHRONIZE, false, pid) else { continue };
            if !chosen(h) && throttle(h, true) {
                self.on.insert(pid, h);
            } else {
                let _ = CloseHandle(h);
            }
        }
    }
}
impl Drop for Eco {
    fn drop(&mut self) {
        unsafe { self.turn(vec![]) }
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_INPUT => pad::raw(l),
        WM_CLOSE | WM_ENDSESSION => {
            PostQuitMessage(0);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
/// Обычный Orbit открылся: фоновый больше не нужен
pub fn stop() {
    unsafe {
        if let Ok(h) = FindWindowW(CLASS, None) {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn open() -> bool {
    std::env::current_exe().is_ok_and(|e| std::process::Command::new(e).arg("--quiet").spawn().is_ok())
}
pub fn serve() {
    unsafe {
        if FindWindowW(CLASS, None).is_ok() {
            return;
        }
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let Ok(inst) = GetModuleHandleW(None) else { return };
        RegisterClassW(&WNDCLASSW { hInstance: inst.into(), lpszClassName: CLASS, lpfnWndProc: Some(proc), ..Default::default() });
        let Ok(h) = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("Orbit"), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None) else { return };
        pad::register(h);
        throttle(GetCurrentProcess(), true);
        let p = Prefs::read();
        let (mut eco, mut at) = (Eco::default(), None::<Instant>);
        let mut m = MSG::default();
        loop {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    return;
                }
                DispatchMessageW(&m);
            }
            pad::poll();
            if pad::guide().is_some() {
                // программы возвращаются к обычной работе до того, как откроется меню
                drop(eco);
                if let Ok(e) = std::env::current_exe() {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                    let _ = std::process::Command::new(e).spawn();
                }
                return;
            }
            // «Во время игры: ничего не трогать» относится и к фону
            if p.mode > 0 && at.is_none_or(|t| t.elapsed().as_secs() >= 20) {
                eco.turn(pick(background(), &shown(), &crate::media::loud(), &p.awake));
                at = Some(Instant::now());
                let _ = EmptyWorkingSet(GetCurrentProcess());
            }
            std::thread::sleep(Duration::from_millis(40))
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn g(name: &str, keep: bool, pids: &[u32]) -> Group {
        Group { name: name.into(), path: String::new(), pids: pids.to_vec(), mb: 1, keep }
    }
    #[test]
    fn only_idle_strangers() {
        let all = vec![g("Phone", false, &[1, 2]), g("VPN", true, &[3]), g("Player", false, &[4]), g("Chrome", false, &[5, 6]), g("Discord", false, &[7])];
        let v = pick(all, &[6].into(), &["player".to_string()].into(), &["discord".to_string()]);
        assert_eq!(v, [1, 2], "нужное, звучащее, видимое и выбранное человеком не трогаем");
    }
    /// На своём подопытном процессе: режим включается и полностью снимается
    #[test]
    fn mode_comes_and_goes() {
        let mut c = std::process::Command::new("ping").args(["-n", "20", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, c.id()).unwrap();
            assert!(!chosen(h));
            let mut e = Eco::default();
            e.turn(vec![c.id()]);
            assert!(chosen(h) && e.on.len() == 1);
            e.turn(vec![c.id()]);
            assert!(chosen(h), "второй проход ничего не сбивает");
            std::mem::drop(e);
            assert!(!chosen(h));
            let _ = CloseHandle(h);
        }
        let _ = c.kill();
        let _ = c.wait();
    }
    /// Кого Orbit перевёл бы в экономный режим сейчас; ничего не меняет
    #[test]
    #[ignore]
    fn here() {
        let p = Prefs::read();
        let v = pick(background(), unsafe { &shown() }, &crate::media::loud(), &p.awake);
        for g in background() {
            println!("{} {} МБ, нужное: {}, экономно: {}", g.name, g.mb, g.keep, g.pids.iter().any(|x| v.contains(x)))
        }
    }
}
