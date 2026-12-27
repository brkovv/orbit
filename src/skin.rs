//! Вид уведомлений: свой и в духе шести приставок. Всё рисуется здесь, чужих картинок и логотипов нет.
use crate::{gfx::*, steam::Ach, toast::{cup, TIERS}};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

pub const SKINS: [&str; 8] = ["Orbit", "PlayStation 5", "PlayStation 4", "PlayStation 3", "Xbox 360", "Xbox One", "Xbox Series X|S", "Под вид меню"];
/// «Под вид меню»: какой вид уведомления подходит виду меню
pub fn pair(skin: usize, layout: usize) -> usize {
    if skin == 7 { [0, 0, 1, 3, 4, 3][layout.min(5)] } else { skin.min(6) }
}
pub const SPOTS: [&str; 7] = ["Как на приставке", "Слева сверху", "Сверху", "Справа сверху", "Слева снизу", "Снизу", "Справа снизу"];
pub const ZOOMS: [(&str, f32); 4] = [("Маленький", 0.8), ("Обычный", 1.), ("Крупный", 1.25), ("Огромный", 1.5)];
pub const STAYS: [(&str, f32); 4] = [("4 секунды", 4.2), ("6 секунд", 6.2), ("9 секунд", 9.2), ("12 секунд", 12.2)];
pub const TINTS: [(&str, u32); 7] = [("Как на приставке", 0), ("Синий", 0x1f5fd6), ("Зелёный", 0x178a2c), ("Красный", 0xb3262e), ("Фиолетовый", 0x6d35c4), ("Оранжевый", 0xc8621a), ("Серый", 0x4b515c)];
/// Холст, на котором рисуется любое уведомление
pub const TW: f32 = 780.;
pub const TH: f32 = 200.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub skin: usize,
    /// Место: -1 слева, 0 посередине, 1 справа
    pub side: f32,
    pub low: bool,
    pub life: f32,
    /// 0 — цвет приставки
    pub tint: u32,
}
impl Default for Look {
    fn default() -> Self {
        Self::new(0, 0, 1, 0)
    }
}
impl Look {
    pub fn new(skin: usize, spot: usize, stay: usize, tint: usize) -> Self {
        let own = [3, 3, 1, 3, 5, 5, 5][skin.min(6)];
        let s = if spot == 0 { own } else { spot.min(6) };
        Self { skin: skin.min(6), side: ((s - 1) % 3) as f32 - 1., low: s > 3, life: STAYS[stay.min(3)].1, tint: TINTS[tint.min(6)].1 }
    }
    /// Плашка размером w×h на своём месте холста; m — отступ от края экрана
    fn place(&self, w: f32, h: f32, m: f32) -> R {
        let x = if self.side < 0. { m } else if self.side > 0. { TW - m - w } else { (TW - w) / 2. };
        r(x, if self.low { TH - 44. - h } else { 44. }, w, h)
    }
    fn paint(&self, own: u32) -> C {
        C(if self.tint > 0 { self.tint } else { own }, 1.)
    }
}
pub type Note<'a> = Option<(char, &'a str)>;
fn face(g: &mut G, a: &Ach, icon: Option<&ID2D1Bitmap1>, note: Note, q: R, rad: f32, ink: C) {
    match (icon, note) {
        (Some(i), _) => g.image(i, q, rad, 1.),
        (_, Some(n)) => {
            g.rect(q, rad, ink.a(0.1));
            g.glyph(n.0, q.cx(), q.cy(), q.w * 0.46, ink)
        }
        _ => {
            g.rect(q, rad, ink.a(0.1));
            cup(g, q.cx(), q.cy(), q.w * 0.72, a.tier())
        }
    }
}
/// Планета с кольцом: знак Orbit вместо логотипа приставки
fn mark(g: &G, x: f32, y: f32, k: f32, c: C) {
    g.arc(x, y, 15. * k, 4.6 * k, 0., 1., c);
    g.ellipse(x, y, 26. * k, 8. * k, -0.6, 2.8 * k, c)
}
fn bounce(x: f32) -> f32 {
    let x = x.clamp(0., 1.) - 1.;
    1. + 2.2 * x.powi(3) + 1.2 * x.powi(2)
}
/// Кубок одним цветом, как значок
pub fn flat_cup(g: &mut G, x: f32, y: f32, k: f32, c: C) {
    let p = |v: &[(f32, f32)]| v.iter().map(|q| (x + q.0 * k, y + q.1 * k)).collect::<Vec<_>>();
    g.poly(&p(&[(-11., -17.), (11., -17.), (10., -3.), (6., 4.), (2.5, 6.), (2.5, 11.), (8., 14.), (8., 17.), (-8., 17.), (-8., 14.), (-2.5, 11.), (-2.5, 6.), (-6., 4.), (-10., -3.)]), c);
    for s in [-1., 1.] {
        g.line(&p(&[(10. * s, -13.), (17. * s, -13.), (16. * s, -5.), (9. * s, 0.)]), 2.6 * k, c)
    }
}
fn gem(g: &mut G, x: f32, y: f32, k: f32, t: f32) {
    let p = |v: &[(f32, f32)]| v.iter().map(|q| (x + q.0 * k, y + q.1 * k)).collect::<Vec<_>>();
    // блик переходит с грани на грань
    let lit = |n: f32| 0.62 + 0.38 * (t * 2.6 + n * 1.3).sin().max(0.);
    for (n, v) in [
        [(-20., -4.), (-11., -16.), (-7., -4.)],
        [(-11., -16.), (0., -16.), (-7., -4.)],
        [(0., -16.), (7., -4.), (-7., -4.)],
        [(0., -16.), (11., -16.), (7., -4.)],
        [(11., -16.), (20., -4.), (7., -4.)],
        [(-20., -4.), (-7., -4.), (0., 19.)],
        [(-7., -4.), (7., -4.), (0., 19.)],
        [(7., -4.), (20., -4.), (0., 19.)],
    ]
    .iter()
    .enumerate()
    {
        g.poly(&p(v), C(0xbfe6fb, 1.).mix(WHITE, lit(n as f32) - 0.3).a(lit(n as f32)))
    }
}
pub fn draw(g: &mut G, l: &Look, a: &Ach, icon: Option<&ID2D1Bitmap1>, note: Note, t: f32) {
    match l.skin {
        1 => five(g, l, a, icon, note, t),
        2 => four(g, l, a, icon, note, t),
        3 => three(g, l, a, icon, note, t),
        4 => old_box(g, l, a, icon, note, t),
        5 | 6 => new_box(g, l, a, icon, note, t),
        _ => own(g, l, a, icon, note, t),
    }
}
/// Уходящее уведомление прячется за свой край
fn away(l: &Look, by: f32) -> (f32, f32) {
    if l.side != 0. { (l.side * by, 0.) } else { (0., if l.low { by } else { -by }) }
}
fn own(g: &mut G, l: &Look, a: &Ach, icon: Option<&ID2D1Bitmap1>, note: Note, t: f32) {
    let life = l.life;
    let tier = a.tier();
    let hi = if l.tint > 0 { C(l.tint, 1.).mix(WHITE, 0.35) } else if note.is_some() { WHITE } else { TIERS[tier].0 };
    let head = note.map_or("Получено достижение", |n| n.1);
    let out = ease((t - (life - 0.55)) / 0.5);
    let pop = bounce(t / 0.42);
    let open = ease((t - 0.5) / 0.55) * (1. - ease((t - (life - 1.)) / 0.45));
    let hh = 104.;
    let want = (g.width(&a.name, 24., 600).max(g.width(head, 17., 500) + 110.) + 200.).clamp(330., 580.);
    let w = mix(hh, want, open);
    let b = l.place(w, hh, 34.);
    let px = if l.side > 0. { b.x + b.w - hh / 2. } else if l.side < 0. { b.x + hh / 2. } else { b.cx() };
    g.push(pop.max(0.01) * (1. - 0.25 * out), px, b.cy(), 0., if l.low { 18. } else { -18. } * out, (t / 0.15).min(1.) * (1. - out));
    g.shadow(b.dy(8.), hh / 2., 20., C(0, 0.55));
    g.grad(b, hh / 2., (b.x, b.y), (b.x, b.y + b.h), &[(0., C(0x2b313d, 0.97)), (1., C(0x151922, 0.97))]);
    g.grad_stroke(b.grow(-1.), hh / 2., 2., (b.x, b.y), (b.x + b.w, b.y + b.h), &[(0., hi.a(0.95)), (0.5, hi.a(0.18)), (1., hi.a(0.55))]);
    let q = r(b.x + 12., b.y + 12., 80., 80.);
    if let Some(i) = icon {
        g.image(i, q, 40., 1.);
        g.stroke(q, 40., 2., C(0xffffff, 0.35));
    } else {
        g.rect(q, 40., C(0xffffff, 0.09));
        match note {
            Some(n) => g.glyph(n.0, q.cx(), q.cy(), 36., WHITE),
            None => cup(g, q.cx(), q.cy(), 50., tier),
        }
    }
    // волна света в момент появления
    let ring = ((t - 0.12) / 0.7).clamp(0., 1.);
    if ring > 0. && ring < 1. {
        g.stroke(q.grow(30. * ring), 40. + 30. * ring, 3., hi.a((1. - ring) * 0.8));
    }
    if open > 0.02 {
        g.clip(r(b.x + 92., b.y, (b.w - 112.).max(0.), b.h));
        let x = b.x + 112.;
        let fade = ((open - 0.45) / 0.55).clamp(0., 1.);
        g.push(1., 0., 0., 16. * (1. - fade), 0., fade);
        if note.is_none() {
            cup(g, x + 11., b.y + 35., 24., tier)
        }
        g.text(head, if note.is_some() { x } else { x + 32. }, b.y + 34., 17., 500, C(0xc6cedb, 1.), 300., Al::L);
        g.text(&a.name, x, b.y + 65., 24., 600, WHITE, want - 170., Al::L);
        g.pop();
        shine(g, b, (t - 1.) / 0.9);
        g.unclip();
    }
    g.pop();
}
fn shine(g: &mut G, b: R, s: f32) {
    if (0. ..1.).contains(&s) {
        let x = b.x + b.w * (s * 1.5 - 0.25);
        g.grad(r(x - 60., b.y, 120., b.h), 0., (x - 60., b.y), (x + 60., b.y + 30.), &[(0., WHITE.a(0.)), (0.5, WHITE.a(0.16)), (1., WHITE.a(0.))]);
    }
}
/// Тёмная карточка с мягкими углами, плавно опускается на место
fn five(g: &mut G, l: &Look, a: &Ach, icon: Option<&ID2D1Bitmap1>, note: Note, t: f32) {
    let k = ease(t / 0.45) * (1. - ease((t - (l.life - 0.45)) / 0.4));
    let head = note.map_or("Вы получили приз", |n| n.1);
    let w = (g.width(&a.name, 23., 600).max(g.width(head, 17., 450) + 34.) + 158.).clamp(400., 640.);
    let b = l.place(w, 108., 40.);
    let (dx, dy) = away(l, 46. * (1. - k));
    g.push(0.97 + 0.03 * k, b.cx(), b.cy(), dx, dy, k);
    g.shadow(b.dy(10.), 20., 26., C(0, 0.5));
    let top = if l.tint > 0 { C(l.tint, 1.).mix(BLACK, 0.45) } else { C(0x23262e, 1.) };
    g.grad(b, 20., (b.x, b.y), (b.x, b.y + b.h), &[(0., top.a(0.97)), (1., top.mix(BLACK, 0.35).a(0.97))]);
    g.stroke(b.grow(-0.75), 20., 1.5, WHITE.a(0.13));
    let q = r(b.x + 16., b.y + 16., 76., 76.);
    face(g, a, icon, note, q, 12., WHITE);
    let x = b.x + 112.;
    // строки проявляются следом за карточкой
    let f = ease((t - 0.22) / 0.4);
    g.push(1., 0., 0., 0., 8. * (1. - f), f);
    g.text(&a.name, x, b.y + 40., 23., 600, WHITE, w - 136., Al::L);
    if note.is_none() {
        cup(g, x + 12., b.y + 73., 27., a.tier());
        g.text(head, x + 34., b.y + 73., 17., 450, C(0xb9c0cc, 1.), w - 170., Al::L);
    } else {
        g.text(head, x, b.y + 73., 17., 450, C(0xb9c0cc, 1.), w - 136., Al::L);
    }
    g.pop();
    let s = (t - 0.55) / 0.9;
    if (0. ..1.).contains(&s) {
        // блик по форме карточки: углы остаются скруглёнными
        let x = b.x + b.w * (s * 1.5 - 0.25);
        g.grad(b, 20., (x - 60., b.y), (x + 60., b.y + 30.), &[(0., WHITE.a(0.)), (0.5, WHITE.a(0.16)), (1., WHITE.a(0.))]);
    }
    g.pop()
}
/// Светлая полоса, выезжающая из-за края экрана
fn four(g: &mut G, l: &Look, a: &Ach, icon: Option<&ID2D1Bitmap1>, note: Note, t: f32) {
    let k = ease(t / 0.38) * (1. - ease((t - (l.life - 0.4)) / 0.38));
    let head = note.map_or("Вы получили приз.", |n| n.1);
    let w = (g.width(&a.name, 21., 500).max(g.width(head, 21., 500)) + 260.).clamp(440., 700.);
    let edge = if l.side == 0. { 0. } else { 60. };
    let h = 100.;
    let b = l.place(w + edge, h, 0.);
    let (dx, dy) = away(l, (if l.side == 0. { 190. } else { w + edge + 20. }) * (1. - k));
    g.push(1., 0., 0., dx, dy, 1.);
    let base = if l.tint > 0 { C(l.tint, 1.).mix(WHITE, 0.78) } else { C(0xf1f2f4, 1.) };
    g.shadow(b.dy(3.), 2., 12., C(0, 0.35));
    g.grad(b, 0., (b.x, b.y), (b.x, b.y + b.h), &[(0., base.mix(WHITE, 0.5).a(0.98)), (1., base.a(0.98))]);
    let x = b.x + if l.side < 0. { edge } else { 22. };
    let q = r(x, b.y + 16., 68., 68.);
    let ink = C(0x2d3138, 1.);
    face(g, a, icon, note, q, 3., ink);
    let x = q.x + 90.;
    g.text(head, x, b.y + 34., 21., 500, ink, w - 230., Al::L);
    if note.is_none() {
        cup(g, x + 11., b.y + 67., 25., a.tier());
        g.text(&a.name, x + 31., b.y + 67., 21., 450, C(0x4b515b, 1.), w - 260., Al::L);
    } else {
        g.text(&a.name, x, b.y + 67., 21., 450, C(0x4b515b, 1.), w - 230., Al::L);
    }
    // круглый знак загорается голубым
    let (cx, cy) = (b.x + b.w - if l.side > 0. { edge } else { 24. } - 28., b.cy());
    let lit = ease((t - 0.9) / 0.6);
    let glow = 0.75 + 0.25 * (t * 2.2).sin();
    let c = if l.tint > 0 { C(l.tint, 1.) } else { C(0x2f7de0, 1.) };
    g.radial(r(cx - 52., cy - 46., 104., 92.), cx, cy, 46., &[(0., c.a(0.55 * lit * glow)), (0.6, c.a(0.22 * lit * glow)), (1., c.a(0.))]);
    g.dot(cx, cy, 26., C(0x8b929c, 1.).mix(c, lit));
    mark(g, cx, cy, 0.72, WHITE);
    g.pop()
}
/// Тёмная полупрозрачная табличка с тонкой рамкой
fn three(g: &mut G, l: &Look, a: &Ach, icon: Option<&ID2D1Bitmap1>, note: Note, t: f32) {
    let k = ease(t / 0.3) * (1. - ease((t - (l.life - 0.35)) / 0.32));
    let head = note.map_or("Вы получили приз.", |n| n.1);
    let w = (g.width(&a.name, 21., 450).max(g.width(head, 21., 450)) + 172.).clamp(420., 680.);
    let b = l.place(w, 100., 48.);
    g.push(1., 0., 0., 0., 0., k);
    let base = if l.tint > 0 { C(l.tint, 1.).mix(BLACK, 0.55) } else { C(0x34373a, 1.) };
    g.shadow(b.dy(3.), 6., 14., C(0, 0.4));
    g.grad(b, 7., (b.x, b.y), (b.x, b.y + b.h), &[(0., base.mix(WHITE, 0.1).a(0.88)), (0.5, base.a(0.88)), (1., base.mix(BLACK, 0.3).a(0.88))]);
    g.stroke(b.grow(-0.75), 7., 1.5, WHITE.a(0.3));
    let q = r(b.x + 14., b.y + 14., 72., 72.);
    g.rect(q.grow(2.), 3., WHITE.a(0.55));
    g.rect(q, 1., base);
    face(g, a, icon, note, q, 1., WHITE);
    let x = b.x + 108.;
    g.text(head, x + 1., b.y + 35., 21., 450, C(0, 0.6), w - 130., Al::L);
    g.text(head, x, b.y + 34., 21., 450, WHITE, w - 130., Al::L);
    if note.is_none() {
        cup(g, x + 11., b.y + 67., 25., a.tier());
    }
    let x = if note.is_none() { x + 31. } else { x };
    g.text(&a.name, x + 1., b.y + 68., 21., 450, C(0, 0.6), w - 158., Al::L);
    g.text(&a.name, x, b.y + 67., 21., 450, WHITE, w - 158., Al::L);
    g.pop()
}
/// Очки, которыми страница достижений считает уровень
fn score(a: &Ach) -> usize {
    [15, 30, 90, 300][a.tier().min(3)]
}
/// Серая капсула с зелёным кольцом из четырёх частей
fn old_box(g: &mut G, l: &Look, a: &Ach, icon: Option<&ID2D1Bitmap1>, note: Note, t: f32) {
    let end = l.life;
    let pop = bounce(t / 0.3) * (1. - ease((t - (end - 0.25)) / 0.22));
    let open = ease((t - 0.32) / 0.36) * (1. - ease((t - (end - 0.62)) / 0.34));
    let head = note.map_or("Достижение разблокировано", |n| n.1);
    let line = if note.is_some() { a.name.clone() } else { format!("{}  —  {}", score(a), a.name) };
    let h = 92.;
    let want = (g.width(head, 23., 650).max(g.width(&line, 20., 500)) + 146.).clamp(400., 700.);
    let b = l.place(mix(h, want, open), h, 40.);
    g.push(pop.max(0.01), b.cx(), b.cy(), 0., 0., (t / 0.12).min(1.));
    g.shadow(b.dy(6.), h / 2., 18., C(0, 0.55));
    g.grad(b, h / 2., (b.x, b.y), (b.x, b.y + h), &[(0., C(0x6a6e69, 0.98)), (0.48, C(0x454945, 0.98)), (0.52, C(0x363a36, 0.98)), (1., C(0x4c514b, 0.98))]);
    g.grad_stroke(b.grow(-1.5), h / 2., 3., (b.x, b.y), (b.x, b.y + h), &[(0., WHITE.a(0.75)), (0.5, WHITE.a(0.25)), (1., WHITE.a(0.5))]);
    let (cx, cy) = (b.x + h / 2., b.cy());
    let c = l.paint(0x7ddc1f);
    g.dot(cx, cy, 37., C(0x141714, 1.));
    // четверти загораются по кругу, затем остаётся гореть первая
    let turn = (t - 0.35) / 0.2;
    for n in 0..4 {
        let on = if turn < 8. { (turn - n as f32).rem_euclid(4.) < 1.4 && turn > 0. } else { n == 0 };
        let f = n as f32 / 4.;
        g.arc(cx, cy, 34., 6., f + 0.015, f + 0.235, if on { c } else { C(0x4d544b, 1.) })
    }
    // вспышка в середине
    let flash = 1. - ((t - 0.15) / 0.9).clamp(0., 1.);
    g.radial(r(cx - 34., cy - 34., 68., 68.), cx, cy, 34., &[(0., c.mix(WHITE, 0.5).a(0.9 * flash)), (1., c.a(0.))]);
    match (icon, note) {
        (_, Some(n)) => g.glyph(n.0, cx, cy, 26., WHITE),
        (Some(i), _) if t > 1.1 => {
            g.dot(cx, cy, 25., C(0x141714, 1.));
            g.image(i, r(cx - 25., cy - 25., 50., 50.), 25., ease((t - 1.1) / 0.4))
        }
        _ => flat_cup(g, cx, cy, 0.95, WHITE),
    }
    if open > 0.05 {
        g.clip(r(b.x + h, b.y, (b.w - h - 24.).max(0.), h));
        g.push(1., 0., 0., 0., 0., ((open - 0.5) * 2.).clamp(0., 1.));
        let x = b.x + h + 12.;
        g.text(head, x, b.y + 33., 23., 650, WHITE, want - 140., Al::L);
        g.text(&line, x, b.y + 62., 20., 500, C(0xe3e6e0, 1.), want - 140., Al::L);
        g.pop();
        g.unclip()
    }
    g.pop()
}
/// Круг со знаком раскрывается в цветную капсулу, строки сменяют друг друга
fn new_box(g: &mut G, l: &Look, a: &Ach, icon: Option<&ID2D1Bitmap1>, note: Note, t: f32) {
    let end = l.life;
    let new = l.skin == 6;
    let rare = new && note.is_none() && a.rarity.is_some_and(|r| r < 10.);
    let base = l.paint(if rare { 0x1470ad } else if new { 0x0f4fa8 } else { 0x12307f });
    let pop = bounce(t / 0.34) * (1. - ease((t - (end - 0.28)) / 0.26));
    let open = ease((t - 0.85) / 0.42) * (1. - ease((t - (end - 0.95)) / 0.4));
    let head = match note {
        Some(n) => n.1.to_string(),
        None if rare => format!("Редкое достижение  —  {:.0}%", a.rarity.unwrap_or(1.).max(1.)),
        None => "Достижение разблокировано".into(),
    };
    let line = if note.is_some() { a.name.clone() } else { format!("{}  —  {}", score(a), a.name) };
    let h = 100.;
    let want = (g.width(&head, 22., 500).max(g.width(&line, 22., 500) + 34.) + 164.).clamp(460., 720.);
    let b = l.place(mix(h, want, open), h, 40.);
    g.push(pop.max(0.01), b.cx(), b.cy(), 0., 0., (t / 0.1).min(1.));
    g.shadow(b.dy(6.), h / 2., 18., C(0, 0.5));
    g.rect(b, h / 2., base.a(0.985));
    // круг светлее капсулы; в конце он снова остаётся один
    let (cx, cy) = (b.x + h / 2., b.cy());
    let beat = 1. - ((t - 0.1) / 0.55).clamp(0., 1.);
    g.dot(cx, cy, h / 2., base.mix(WHITE, 0.1 + 0.25 * beat));
    // знак сменяется кубком: старый сжимается, новый вырастает
    let turn = (t - 0.95) / 0.32;
    let back = (t - (end - 0.75)) / 0.25;
    let k = if back > 0. { 1. - back } else { turn };
    if k < 0.5 {
        let s = (1. - k.max(0.) * 2.).max(0.01) * 1.25;
        mark(g, cx, cy, s, WHITE)
    } else {
        let s = ease((k - 0.5) * 2.).max(0.01);
        g.push(s, cx, cy, 0., 0., s);
        match (icon, note) {
            (_, Some(n)) => g.glyph(n.0, cx, cy, 36., WHITE),
            _ if rare && t < end * 0.55 => gem(g, cx, cy, 1.45, t),
            (Some(i), _) if t > end * 0.55 => {
                g.image(i, r(cx - 37., cy - 37., 74., 74.), 37., ease((t - end * 0.55) / 0.35))
            }
            _ => flat_cup(g, cx, cy, 1.35, WHITE),
        }
        g.pop()
    }
    if open > 0.05 {
        g.clip(r(b.x + h, b.y, (b.w - h - 26.).max(0.), h));
        let show = ((open - 0.6) * 2.5).clamp(0., 1.);
        let x = b.x + h + 18.;
        // вторая половина показа — описание
        let swap = if a.desc.is_empty() || note.is_some() { 0. } else { ease((t - end * 0.55) / 0.4) };
        g.push(1., 0., 0., 0., -h * 0.6 * swap, show * (1. - swap));
        g.text(&head, x, b.y + 36., 22., 500, WHITE, want - 150., Al::L);
        if note.is_none() {
            g.dot(x + 11., b.y + 66., 11., WHITE);
            flat_cup(g, x + 11., b.y + 66., 0.34, base);
            g.text(&line, x + 32., b.y + 66., 22., 500, WHITE, want - 184., Al::L);
        } else {
            g.text(&line, x, b.y + 66., 22., 500, WHITE, want - 150., Al::L);
        }
        g.pop();
        if swap > 0. {
            g.push(1., 0., 0., 0., h * 0.6 * (1. - swap), show * swap);
            if g.width(&a.desc, 21., 500) < want - 150. {
                g.text(&a.desc, x, b.cy(), 21., 500, WHITE, want - 150., Al::L);
            } else {
                g.para(&a.desc, x, b.y + 22., 20., 500, WHITE, want - 150., 2);
            }
            g.pop()
        }
        g.unclip()
    }
    g.pop()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_console_has_its_own_corner() {
        let at = |skin, spot| {
            let l = Look::new(skin, spot, 1, 0);
            (l.side, l.low)
        };
        assert_eq!([at(1, 0), at(2, 0), at(3, 0), at(4, 0), at(6, 0)], [(1., false), (-1., false), (1., false), (0., true), (0., true)]);
        assert_eq!([at(2, 1), at(2, 2), at(2, 3), at(2, 4), at(2, 5), at(2, 6)], [(-1., false), (0., false), (1., false), (-1., true), (0., true), (1., true)]);
        // испорченные настройки не роняют программу
        assert_eq!(Look::new(99, 99, 99, 99).skin, 6);
    }
}
