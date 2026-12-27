//! Несколько мониторов: где что находится.
use windows::{
    core::BOOL,
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
};
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Mon {
    /// Имя Windows вида \\.\DISPLAY1
    pub gdi: String,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub main: bool,
}
unsafe fn one(m: HMONITOR) -> Option<Mon> {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    if !GetMonitorInfoW(m, (&mut i as *mut MONITORINFOEXW).cast()).as_bool() {
        return None;
    }
    let b = i.monitorInfo.rcMonitor;
    let n = i.szDevice.iter().position(|c| *c == 0).unwrap_or(i.szDevice.len());
    Some(Mon { gdi: String::from_utf16_lossy(&i.szDevice[..n]), x: b.left, y: b.top, w: b.right - b.left, h: b.bottom - b.top, main: i.monitorInfo.dwFlags & 1 != 0 })
}
unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
    (*(l.0 as *mut Vec<HMONITOR>)).push(m);
    true.into()
}
/// Все включённые мониторы, главный первым, остальные слева направо
pub fn all() -> Vec<Mon> {
    unsafe {
        let mut v: Vec<HMONITOR> = vec![];
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut v as *mut _ as isize));
        let mut v: Vec<Mon> = v.into_iter().filter_map(|m| one(m)).collect();
        v.sort_by_key(|m| (!m.main, m.x, m.y));
        v
    }
}
/// Монитор, на котором окно
pub fn of(h: HWND) -> Option<Mon> {
    unsafe { one(MonitorFromWindow(h, MONITOR_DEFAULTTOPRIMARY)) }
}
pub fn front_window() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}
/// Монитор окна, которое сейчас впереди
pub fn front() -> Option<Mon> {
    unsafe { of(GetForegroundWindow()) }
}
/// Монитор по имени; если он отключён — главный
pub fn named(gdi: &str) -> Option<Mon> {
    let v = all();
    v.iter().find(|m| m.gdi == gdi).or(v.first()).cloned()
}
/// Переносит окно на следующий монитор: на то же место, а окно во весь экран — во весь экран
pub fn shift(h: isize) -> bool {
    let w = HWND(h as _);
    let v = all();
    let Some(from) = of(w) else { return false };
    let Some(n) = v.iter().position(|m| m.gdi == from.gdi) else { return false };
    let to = &v[(n + 1) % v.len()];
    if to.gdi == from.gdi {
        return false;
    }
    unsafe {
        let zoomed = IsZoomed(w).as_bool();
        if zoomed || IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_SHOWNOACTIVATE);
        }
        let mut b = RECT::default();
        if GetWindowRect(w, &mut b).is_err() {
            return false;
        }
        let r = place((b.left, b.top, b.right - b.left, b.bottom - b.top), &from, to);
        let ok = SetWindowPos(w, None, r.0, r.1, r.2, r.3, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS).is_ok();
        if zoomed {
            let _ = ShowWindowAsync(w, SW_SHOWMAXIMIZED);
        }
        std::thread::sleep(std::time::Duration::from_millis(120));
        ok && of(w).is_some_and(|m| m.gdi == to.gdi)
    }
}
fn place(b: (i32, i32, i32, i32), from: &Mon, to: &Mon) -> (i32, i32, i32, i32) {
    if b.2 >= from.w && b.3 >= from.h {
        return (to.x, to.y, to.w, to.h);
    }
    let (w, h) = (b.2.min(to.w), b.3.min(to.h));
    let at = |v: i32, size: i32, room: i32, new: i32| if room > size { (v.clamp(0, room - size) as f32 / (room - size) as f32 * new as f32) as i32 } else { 0 };
    (to.x + at(b.0 - from.x, b.2, from.w, to.w - w), to.y + at(b.1 - from.y, b.3, from.h, to.h - h), w, h)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_move_between_monitors() {
        let a = Mon { w: 2560, h: 1440, main: true, ..Default::default() };
        let b = Mon { x: 2560, y: 363, w: 1920, h: 1080, ..Default::default() };
        // во весь экран остаётся во весь экран
        assert_eq!(place((0, 0, 2560, 1440), &a, &b), (2560, 363, 1920, 1080));
        assert_eq!(place((2560, 363, 1920, 1080), &b, &a), (0, 0, 2560, 1440));
        // обычное окно не вылезает за край
        let r = place((1500, 900, 1060, 540), &a, &b);
        assert_eq!(r, (2560 + 860, 363 + 540, 1060, 540));
        let r = place((100, 100, 2300, 1300), &a, &b);
        assert!(r.0 >= 2560 && r.0 + r.2 <= 4480 && r.1 >= 363 && r.1 + r.3 <= 1443);
    }
}
