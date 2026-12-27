//! Значки кнопок. Один набор на всё: меню, второй экран, меню поверх игры и экранная клавиатура.
use crate::{gfx::*, load};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::{Path, PathBuf},
    sync::OnceLock,
};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

/// Папки со значками: «Значки» рядом с программой
pub const PADS: [&str; 4] = ["Рисует Orbit", "Сплошные", "Контурные", "С ободком"];
pub const KEYS: [&str; 5] = ["Рисует Orbit", "Jumbo светлые", "Jumbo тёмные", "Classic светлые", "Classic тёмные"];

/// Какие значки выбраны и чем сейчас управляют
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Look {
    pub pads: usize,
    pub keys: usize,
    /// Значки PlayStation, иначе Xbox
    pub ps: bool,
    /// Геймпад, иначе клавиатура
    pub pad: bool,
}
pub type Hints<'a> = [(Vec<&'a str>, &'a str)];
thread_local! {
    static NOW: Cell<Look> = const { Cell::new(Look { pads: 0, keys: 0, ps: false, pad: true }) };
    /// Картинки маленькие и читаются по одной при первом показе. None — такого файла нет.
    static PICS: RefCell<HashMap<PathBuf, Option<ID2D1Bitmap1>>> = RefCell::new(HashMap::new());
}
/// Папка «Значки» рядом с программой
pub fn home() -> &'static Path {
    static AT: OnceLock<PathBuf> = OnceLock::new();
    AT.get_or_init(|| std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("Значки"))).unwrap_or_default())
}
/// Запоминает выбор для окон поверх игры и второго экрана: ими всегда управляют с геймпада.
/// true — значки сменились и окна надо перерисовать.
pub fn set(l: Look) -> bool {
    let l = Look { pad: true, ..l };
    let new = NOW.replace(l) != l;
    if new {
        clear()
    }
    new
}
pub fn now() -> Look {
    NOW.get()
}
pub fn clear() {
    PICS.with_borrow_mut(|p| p.clear())
}
fn icon(g: &G, p: PathBuf) -> Option<ID2D1Bitmap1> {
    PICS.with_borrow_mut(|all| {
        all.entry(p)
            .or_insert_with_key(|p| {
                let (px, w, h) = load::decode(p, 320)?;
                let (px, w, h) = load::trim(px, w, h);
                g.upload(&px, w, h).ok()
            })
            .clone()
    })
}
/// Значок кнопки, y — середина. Возвращает ширину. dark — для светлого фона.
pub fn key(g: &mut G, l: Look, k: &str, x: f32, y: f32, dark: bool) -> f32 {
    if l.pad && l.pads > 0 {
        let name = match (l.ps, k) {
            (true, "A") => "Cross",
            (true, "B") => "Circle",
            (true, "X") => "Square",
            (true, "Y") => "Triangle",
            (true, "LB") => "L1",
            (true, "RB") => "R1",
            (true, "LT") => "L2",
            (true, "RT") => "R2",
            (_, "LT") => "Left Trigger",
            (_, "RT") => "Right Trigger",
            (true, "menu") => "Options",
            (true, "view") => "Create",
            (true, "LS") => "L3",
            (true, "RS") => "R3",
            (_, "LB") => "Left Bumper",
            (_, "RB") => "Right Bumper",
            (_, "menu") => "Menu",
            (_, "view") => "View",
            (_, k) => k,
        };
        let d = home().join(if l.ps { "PS5" } else { "Xbox" }).join(PADS[l.pads]).join(if dark { "Чёрные" } else { "Белые" });
        if let Some(t) = icon(g, d.join(format!("{name}.png"))) {
            let s = unsafe { t.GetSize() };
            let q = 0.47f32.min(44. / s.height);
            g.contain(&t, r(x, y - s.height * q / 2., s.width * q, s.height * q), true, 1.);
            return s.width * q;
        }
    }
    if !l.pad && l.keys > 0 {
        let names: &[&str] = match k {
            "A" => &["EMPTY2"],
            "B" => &["EMPTY1"],
            "X" => &["D"],
            "Y" => &["F"],
            "LB" => &["TAB"],
            "view" => &["V"],
            "menu" => &["CTRL", "F"],
            "LT" => &["Q"],
            "RT" => &["E"],
            _ => return -8.,
        };
        let d = home().join("SimpleKeys").join(KEYS[l.keys]);
        let mut w = 0.;
        let mut found = true;
        for n in names {
            match icon(g, d.join(format!("{n}.png"))) {
                Some(t) => {
                    let (b, q) = g.sprite(&t, x + w, y, 38.);
                    // Esc в наборе нет, а Enter двухэтажный: рисуем их на пустых клавишах такими же пикселями
                    let art: &[&str] = match *n {
                        "EMPTY1" => &["###.###.###", "#...#...#..", "###.###.#..", "#.....#.#..", "###.###.###"],
                        "EMPTY2" => &["..#......#", ".##......#", "##########", ".##.......", "..#......."],
                        _ => &[],
                    };
                    let c = C([0, 0x646365, 0xb8b5b9, 0x45444f, 0xf2f0e5][l.keys], 1.);
                    let left = ((b.w / q - art.first().map_or(0, |s| s.len()) as f32) / 2.).floor();
                    for (row, s) in art.iter().enumerate() {
                        for (col, _) in s.bytes().enumerate().filter(|x| x.1 == b'#') {
                            g.rect(r(b.x + (left + col as f32) * q, b.y + (4 + row) as f32 * q, q, q), 0., c)
                        }
                    }
                    w += b.w + 5.
                }
                None => found = false,
            }
        }
        if found {
            return w - 5.;
        }
    }
    let plate = |g: &mut G, b: R, q: f32| {
        g.rect(b, q, if dark { C(0x232b39, 0.94) } else { C(0xffffff, 0.13) });
        g.stroke(b.grow(-0.75), q, 1.5, WHITE.a(0.28))
    };
    if l.pad && ["A", "B", "X", "Y"].contains(&k) {
        plate(g, r(x, y - 19., 38., 38.), 19.);
        let (cx, q) = (x + 19., 8.);
        if !l.ps {
            let c = match k {
                "A" => 0x8fe06a,
                "B" => 0xff7067,
                "X" => 0x62b6ff,
                _ => 0xffd45e,
            };
            g.text(k, cx, y, 21., 700, C(c, 1.), 40., Al::M);
        } else {
            match k {
                "A" => {
                    let c = C(0x8fc6ff, 1.);
                    g.line(&[(cx - q, y - q), (cx + q, y + q)], 2.8, c);
                    g.line(&[(cx + q, y - q), (cx - q, y + q)], 2.8, c)
                }
                "B" => g.arc(cx, y, 8.5, 2.8, 0., 1., C(0xff8a92, 1.)),
                "X" => g.stroke(r(cx - 7.5, y - 7.5, 15., 15.), 1.5, 2.8, C(0xf0a6e2, 1.)),
                _ => g.line(
                    &[(cx, y - 9.), (cx + 9.5, y + 7.), (cx - 9.5, y + 7.), (cx, y - 9.)],
                    2.8,
                    C(0x70e3cd, 1.),
                ),
            }
        }
        return 38.;
    }
    let s = match (l.pad, l.ps, k) {
        (true, true, "LB") => "L1",
        (true, true, "RB") => "R1",
        (true, true, "LT") => "L2",
        (true, true, "RT") => "R2",
        (true, true, "LS") => "L3",
        (true, true, "RS") => "R3",
        (true, true, "menu") => "Options",
        (true, true, "view") => "Create",
        (true, false, "menu") => "Menu",
        (true, false, "view") => "View",
        (true, _, k) => k,
        (_, _, "A") => "Enter",
        (_, _, "B") => "Esc",
        (_, _, "X") => "D",
        (_, _, "Y") => "F",
        (_, _, "LB") => "Tab",
        (_, _, "RB") => "",
        (_, _, "view") => "V",
        (_, _, "menu") => "Ctrl+F",
        (_, _, "LT") => "Q",
        (_, _, "RT") => "E",
        (_, _, k) => k,
    };
    if s.is_empty() {
        return -8.;
    }
    let w = (g.width(s, 17., 650) + 24.).max(38.);
    plate(g, r(x, y - 18., w, 36.), 11.);
    g.text(s, x + w / 2., y, 17., 650, WHITE, 120., Al::M);
    w
}
/// Подсказки «кнопка — действие» в строке y. x — левый край, середина или правый край, k — размер.
pub fn line(g: &mut G, l: Look, hints: &Hints, (x, y): (f32, f32), al: Al, k: f32, c: C, dark: bool) -> f32 {
    let mut ws = vec![];
    for (ks, s) in hints {
        // ширина считается за пределами экрана, рисуется ниже
        let w: f32 = ks.iter().map(|q| key(g, l, q, 9000., y, dark) + 8.).sum();
        ws.push(w + 4. + g.width(s, 20., 500));
    }
    let total = (ws.iter().sum::<f32>() + 44. * (ws.len() as f32 - 1.)).max(0.);
    g.push(k, x, y, 0., 0., 1.);
    let mut at = match al {
        Al::L => x,
        Al::M => x - total / 2.,
        Al::R => x - total,
    };
    for ((ks, s), w) in hints.iter().zip(ws) {
        let mut q = at;
        for n in ks {
            q += key(g, l, n, q, y, dark) + 8.
        }
        g.text(s, q + 4., y, 20., 500, c, 400., Al::L);
        at += w + 44.
    }
    g.pop();
    total * k
}
