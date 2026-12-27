//! Геймпад вместо мыши и клавиатуры в играх, которые его не понимают. Включается отдельно для каждой игры.
use crate::{catalog::Entry, pad::*};
use std::{collections::BTreeMap, path::Path, time::Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub const MODES: [&str; 3] = ["Выключено", "Курсор и клики", "WASD и обзор"];
pub const PACES: [&str; 3] = ["Обычная", "Медленная", "Быстрая"];
const LMB: u16 = 0x101;
const RMB: u16 = 0x102;
const MMB: u16 = 0x103;
/// Кнопки геймпада: значение и подпись
pub const PADS: [(u16, &str); 16] = [
    (4096, "Крест / A"),
    (8192, "Круг / B"),
    (16384, "Квадрат / X"),
    (32768, "Треугольник / Y"),
    (256, "L1 / LB"),
    (512, "R1 / RB"),
    (1024, "L2 / LT"),
    (2048, "R2 / RT"),
    (64, "Левый стик, нажатие"),
    (128, "Правый стик, нажатие"),
    (1, "Крестовина вверх"),
    (2, "Крестовина вниз"),
    (4, "Крестовина влево"),
    (8, "Крестовина вправо"),
    (16, "Options / Menu"),
    (32, "Create / View"),
];
/// Что можно назначить
pub const LIST: [(u16, &str); 55] = [
    (0, "Ничего"), (LMB, "Левая кнопка мыши"), (RMB, "Правая кнопка мыши"), (MMB, "Средняя кнопка мыши"),
    (32, "Пробел"), (13, "Enter"), (27, "Esc"), (9, "Tab"), (160, "Shift"), (162, "Ctrl"), (164, "Alt"), (8, "Backspace"),
    (38, "Стрелка вверх"), (40, "Стрелка вниз"), (37, "Стрелка влево"), (39, "Стрелка вправо"),
    (65, "A"), (66, "B"), (67, "C"), (68, "D"), (69, "E"), (70, "F"), (71, "G"), (72, "H"), (73, "I"), (74, "J"), (75, "K"), (76, "L"), (77, "M"),
    (78, "N"), (79, "O"), (80, "P"), (81, "Q"), (82, "R"), (83, "S"), (84, "T"), (85, "U"), (86, "V"), (87, "W"), (88, "X"), (89, "Y"), (90, "Z"),
    (48, "0"), (49, "1"), (50, "2"), (51, "3"), (52, "4"), (53, "5"), (54, "6"), (55, "7"), (56, "8"), (57, "9"),
    (112, "F1"), (116, "F5"), (120, "F9"),
];
/// Обычная раскладка: 1 для квестов и стратегий, 2 для игр от первого и третьего лица
pub fn usual(mode: usize, bit: u16) -> u16 {
    let v: [u16; 16] = if mode == 2 {
        [32, 162, 82, 69, 81, 70, RMB, LMB, 160, 86, 49, 50, 51, 52, 27, 9]
    } else {
        [LMB, RMB, 32, 69, 160, 162, 81, 13, 73, MMB, 38, 40, 37, 39, 27, 9]
    };
    PADS.iter().position(|p| p.0 == bit).map_or(0, |n| v[n])
}
pub fn bound(mode: usize, own: &BTreeMap<u16, u16>, bit: u16) -> u16 {
    own.get(&bit).copied().unwrap_or_else(|| usual(mode, bit))
}
pub fn name(code: u16) -> &'static str {
    LIST.iter().find(|x| x.0 == code).map_or("Ничего", |x| x.1)
}
/// Игры, где подмена ввода грозит блокировкой: сетевые игры Valve и всё с античитом в папке
pub fn guarded(e: &Entry) -> bool {
    const NET: [u32; 6] = [730, 570, 440, 1422450, 578080, 1172470];
    const WORDS: [&str; 10] = ["easyanticheat", "battleye", "eaanticheat", "anticheat", "xigncode", "gameguard", "punkbuster", "equ8", "vanguard", "faceit"];
    fn look(d: &Path, deep: u32) -> bool {
        std::fs::read_dir(d).into_iter().flatten().flatten().take(400).any(|f| {
            let n = f.file_name().to_string_lossy().to_lowercase().replace(['_', ' ', '-'], "");
            WORDS.iter().any(|w| n.contains(w)) || deep > 0 && f.file_type().is_ok_and(|t| t.is_dir()) && look(&f.path(), deep - 1)
        })
    }
    NET.contains(&e.app) || !e.dir.is_empty() && look(Path::new(&e.dir), 2)
}
/// Какие клавиши должны быть нажаты сейчас
fn want(mode: usize, own: &BTreeMap<u16, u16>, s: &State) -> Vec<u16> {
    let mut v: Vec<u16> = PADS.iter().filter(|p| s.k & p.0 != 0).map(|p| bound(mode, own, p.0)).filter(|c| *c != 0).collect();
    if mode == 2 {
        for (on, c) in [(s.y < -0.4, 87), (s.y > 0.4, 83), (s.x < -0.4, 65), (s.x > 0.4, 68)] {
            if on {
                v.push(c)
            }
        }
    }
    v.sort();
    v.dedup();
    v
}
/// Точки за секунду: у центра точно, у края быстро
fn speed(v: f32, pace: usize) -> f32 {
    let k = ((v.abs() - 0.14).max(0.) / 0.86).min(1.).powf(1.7);
    v.signum() * k * [1900., 1000., 3200.][pace.min(2)]
}
#[derive(Default)]
pub struct Map {
    down: Vec<u16>,
    rest: (f32, f32),
    last: Option<Instant>,
    wheel: f32,
}
unsafe fn send(code: u16, on: bool) {
    let up = |f: KEYBD_EVENT_FLAGS| if on { f } else { f | KEYEVENTF_KEYUP };
    let i = if code >= LMB {
        let f = match (code, on) {
            (LMB, true) => MOUSEEVENTF_LEFTDOWN,
            (LMB, false) => MOUSEEVENTF_LEFTUP,
            (RMB, true) => MOUSEEVENTF_RIGHTDOWN,
            (RMB, false) => MOUSEEVENTF_RIGHTUP,
            (_, true) => MOUSEEVENTF_MIDDLEDOWN,
            _ => MOUSEEVENTF_MIDDLEUP,
        };
        INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: f, ..Default::default() } } }
    } else {
        // игры читают положение клавиши, а не букву
        let sc = MapVirtualKeyW(code as u32, MAPVK_VK_TO_VSC_EX) as u16;
        let ext = if sc >> 8 == 0xe0 || (37..=40).contains(&code) { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: sc & 0xff, dwFlags: up(KEYEVENTF_SCANCODE | ext), time: 0, dwExtraInfo: 0 } } }
    };
    SendInput(&[i], size_of::<INPUT>() as i32);
}
impl Map {
    pub unsafe fn drive(&mut self, mode: usize, pace: usize, own: &BTreeMap<u16, u16>, s: &State) {
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(0., |l| (now - l).as_secs_f32().min(0.05));
        self.set(want(mode, own, s));
        let (x, y) = if mode == 2 { (s.w, s.z) } else { (s.x, s.y) };
        self.rest.0 += speed(x, pace) * dt;
        self.rest.1 += speed(y, pace) * dt;
        let (dx, dy) = (self.rest.0.trunc(), self.rest.1.trunc());
        if dx != 0. || dy != 0. {
            self.rest = (self.rest.0 - dx, self.rest.1 - dy);
            mouse_event(MOUSEEVENTF_MOVE, dx as i32, dy as i32, 0, 0)
        }
        if mode == 1 && s.z.abs() > 0.31 {
            self.wheel += s.z * dt * 14.;
            if self.wheel.abs() >= 1. {
                mouse_event(MOUSEEVENTF_WHEEL, 0, 0, -120 * self.wheel.signum() as i32, 0);
                self.wheel = 0.
            }
        }
    }
    unsafe fn set(&mut self, v: Vec<u16>) {
        for c in self.down.iter().filter(|c| !v.contains(c)) {
            send(*c, false)
        }
        for c in v.iter().filter(|c| !self.down.contains(c)) {
            send(*c, true)
        }
        self.down = v
    }
    /// Отпускает всё, что было нажато
    pub unsafe fn free(&mut self) {
        if self.last.take().is_some() {
            self.set(vec![]);
            self.rest = (0., 0.);
            self.wheel = 0.
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pad_becomes_keys() {
        let mut own = BTreeMap::new();
        let s = |k, x, y| State { k, x, y, ..Default::default() };
        assert_eq!(want(1, &own, &s(4096, 0., -1.)), [LMB]);
        assert_eq!(want(2, &own, &s(4096 | 2048, 0.7, -1.)), [32, 68, 87, LMB]);
        own.insert(4096, 70);
        own.insert(2048, 0);
        assert_eq!(want(2, &own, &s(4096 | 2048, 0., 0.)), [70]);
        for m in [1, 2] {
            assert!(PADS.iter().all(|p| LIST.iter().any(|l| l.0 == usual(m, p.0)) && usual(m, p.0) != 0))
        }
        assert_eq!((speed(0.1, 0), speed(1., 0), speed(-1., 2)), (0., 1900., -3200.));
    }
    #[test]
    fn online_games_are_left_alone() {
        let d = std::env::temp_dir().join(format!("orbit-guard-{}", std::process::id()));
        let e = |n: &str, app| Entry { dir: d.join(n).to_string_lossy().into(), app, ..Default::default() };
        std::fs::create_dir_all(d.join("net/Bin/EasyAntiCheat")).unwrap();
        std::fs::create_dir_all(d.join("solo/Data")).unwrap();
        assert!(guarded(&e("net", 1)) && !guarded(&e("solo", 1)) && guarded(&e("solo", 730)) && !guarded(&Entry::default()));
        std::fs::remove_dir_all(d).unwrap()
    }
}
