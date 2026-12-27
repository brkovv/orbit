//! Следит за меню «Пуск», рабочим столом и папками магазинов: новое появляется в Orbit само.
//! Поток спит внутри Windows и ничего не опрашивает.
use crate::catalog::{steam_libs, var};
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver},
    time::{Duration, Instant},
};
use windows::{
    core::*,
    Win32::{Foundation::*, Storage::FileSystem::*, System::{Registry::*, Threading::*}},
};
fn folders() -> Vec<(PathBuf, bool)> {
    let mut v = vec![
        (var("APPDATA").join("Microsoft/Windows/Start Menu/Programs"), true),
        (var("ProgramData").join("Microsoft/Windows/Start Menu/Programs"), true),
        (var("USERPROFILE").join("Desktop"), false),
        (var("PUBLIC").join("Desktop"), false),
        (var("ProgramData").join("Epic/EpicGamesLauncher/Data/Manifests"), false),
    ];
    v.extend(steam_libs().into_iter().map(|l| (l.join("steamapps"), false)));
    v.retain(|d| d.0.is_dir());
    v
}
/// Сообщает, что набор программ мог измениться. Установщик пишет файлы долго, поэтому ждём тишины.
pub fn watch() -> Receiver<()> {
    let (tx, rx) = channel();
    std::thread::spawn(move || unsafe {
        let mut hs: Vec<HANDLE> = folders()
            .into_iter()
            .filter_map(|(d, deep)| FindFirstChangeNotificationW(&HSTRING::from(d.as_os_str()), deep, FILE_NOTIFY_CHANGE_FILE_NAME).ok())
            .take(56)
            .collect();
        let dirs = hs.len();
        // список установленных программ Windows: туда пишут GOG, EA, Ubisoft и остальные
        let mut keys = vec![];
        for (root, path) in [
            (HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall")),
            (HKEY_LOCAL_MACHINE, w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall")),
            (HKEY_LOCAL_MACHINE, w!("SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall")),
        ] {
            let mut k = HKEY::default();
            if RegOpenKeyExW(root, path, None, KEY_NOTIFY, &mut k).is_ok() {
                if let Ok(e) = CreateEventW(None, false, false, None) {
                    let _ = RegNotifyChangeKeyValue(k, true, REG_NOTIFY_CHANGE_NAME, Some(e), true);
                    keys.push(k);
                    hs.push(e)
                }
            }
        }
        if hs.is_empty() {
            return;
        }
        let mut since: Option<Instant> = None;
        loop {
            // тишина три секунды, но не дольше минуты ожидания
            let wait = if since.is_some() { 3000 } else { INFINITE };
            let n = WaitForMultipleObjects(&hs, false, wait);
            let i = n.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
            if i < dirs {
                if FindNextChangeNotification(hs[i]).is_err() {
                    std::thread::sleep(Duration::from_secs(5))
                }
            } else if i < hs.len() {
                let _ = RegNotifyChangeKeyValue(keys[i - dirs], true, REG_NOTIFY_CHANGE_NAME, Some(hs[i]), true);
            } else if n != WAIT_TIMEOUT {
                return;
            }
            if i < hs.len() {
                since.get_or_insert_with(Instant::now);
            }
            if since.is_some_and(|s| n == WAIT_TIMEOUT || s.elapsed().as_secs() >= 60) {
                since = None;
                if tx.send(()).is_err() {
                    return;
                }
            }
        }
    });
    rx
}
/// Как назвать новое в уведомлении: «Blender», «Blender и ещё 2»
pub fn names(v: &[String]) -> String {
    match v {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} и {b}"),
        [a, ..] => format!("{a} и ещё {}", v.len() - 1),
    }
}
