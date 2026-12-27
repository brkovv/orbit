//! Журнал связи «журнал.txt» рядом с настройками: по нему видно, на чём остановилось подключение.
//! Ключей, адресов и учётной записи в нём нет.
use std::io::Write;
use std::sync::Mutex;
static GATE: Mutex<()> = Mutex::new(());
const MOST: u64 = 256 * 1024;
pub fn note(t: impl AsRef<str>) {
    // проверки идут разом и держат данные во временных папках
    if cfg!(test) { return }
    let _g = GATE.lock().unwrap_or_else(|e| e.into_inner());
    let d = crate::store::dir();
    let p = d.join("журнал.txt");
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > MOST) { let _ = std::fs::rename(&p, d.join("журнал-старый.txt")); }
    let _ = std::fs::create_dir_all(&d);
    let n = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{:02}.{:02} {:02}:{:02}:{:02}.{:03}  {}", n.wDay, n.wMonth, n.wHour, n.wMinute, n.wSecond, n.wMilliseconds, t.as_ref());
    }
}
