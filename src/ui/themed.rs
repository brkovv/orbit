//! Страницы в стиле выбранного вида: игра, достижения, библиотека и окна.
//! «Карточки» рисуют свои стеклянные окна в ui.rs, у остальных видов — этот файл.
use super::{case::Pose, ps2::{BLUE, GOLD, PALE}, *};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Style {
    /// «Карточки»: стеклянные окна Orbit
    Own,
    /// «Консоль»: плоские страницы с тонкими линиями
    Deck,
    Five,
    Three,
    Xbox,
    Two,
}
use Style::*;

/// Что стоит слева в строке списка
enum Pic<'a> {
    Badge(u32, &'a Ach),
    Face(u32, &'a str),
    Tile(usize),
}
/// Одна строка списка: достижение, игра или запись о времени
struct Line<'a> {
    pic: Pic<'a>,
    title: String,
    sub: String,
    /// Мелкие сведения у правого края
    end: String,
    /// Кубок и получен ли он
    cup: Option<(usize, bool)>,
    bar: Option<f32>,
    on: bool,
}
/// Расположение частей страницы игры
struct Frame {
    art: R,
    x: f32,
    title: (f32, f32),
    meta: f32,
    acts: f32,
    tabs: f32,
    list: R,
    ch: f32,
    sum: R,
}
const LINE: f32 = 1.2;
const INK: C = C(0x1b1e1f, 1.);
const LIME: C = C(0x14961a, 1.);

/// Надпись вида PlayStation 2: широкая, с тенью; лишнее ужимается, потом обрезается
fn two(g: &mut G, s: &str, x: f32, y: f32, size: f32, c: C, room: f32, al: Al) -> f32 {
    let k = 1.18;
    let w = g.width(s, size, 550) * k;
    let size = if w > room { (size * room / w).max(size * 0.72) } else { size };
    let mut s = s.to_string();
    if g.width(&s, size, 550) * k > room {
        while s.chars().count() > 1 && g.width(&format!("{s}…"), size, 550) * k > room {
            s.pop();
        }
        s = format!("{}…", s.trim_end())
    }
    ps2::say(g, &s, x, y, size, c, al)
}
fn frame(s: Style) -> Frame {
    let f = |art, x, title, meta, acts, tabs, list, ch, sum| Frame { art, x, title, meta, acts, tabs, list, ch, sum };
    match s {
        Five => f(r(110., 100., 330., 460.), 520., (132., 54.), 192., 226., 348., r(512., 392., 1308., 560.), 108., r(110., 600., 330., 330.)),
        Three => f(r(110., 76., 150., 150.), 296., (98., 38.), 144., 168., 282., r(110., 322., 1700., 632.), 90., r(1290., 76., 520., 150.)),
        Xbox => f(r(142., 60., 170., 176.), 340., (86., 42.), 132., 164., 286., r(142., 326., 1064., 616.), 132., r(1220., 326., 558., 616.)),
        Two => f(r(150., 150., 420., 590.), 690., (112., 46.), 164., 196., 310., r(690., 352., 1120., 592.), 86., r(150., 800., 420., 120.)),
        _ => f(r(110., 70., 206., 206.), 352., (104., 46.), 154., 192., 336., r(110., 384., 1700., 566.), 114., r(1330., 70., 480., 206.)),
    }
}

impl Ui {
    pub(super) fn style(&self) -> Style {
        [Own, Deck, Five, Three, Xbox, Two][self.p.layout.min(5)]
    }
    /// Сколько плиток или строк рядом: от этого зависит и рисунок, и ход крестовины
    pub(super) fn lib_cols(&self) -> usize {
        match self.style() {
            Own => 7,
            Three => 1,
            Xbox => 5,
            _ => 6,
        }
    }
    pub(super) fn stat_cols(&self) -> usize {
        if matches!(self.style(), Own | Deck) { 2 } else { 1 }
    }
    pub(super) fn ach_cols(&self) -> usize {
        match self.style() {
            _ if self.filter == 3 => 3,
            Own => 3,
            Deck => 2,
            Xbox => 8,
            _ => 1,
        }
    }
    pub(super) fn say(&self, g: &mut G, s: &str, x: f32, y: f32, size: f32, weight: u32, c: C, room: f32, al: Al) -> f32 {
        if self.style() == Two { two(g, s, x, y, size, c, room, al) } else { g.text(s, x, y, size, weight, c, room, al) }
    }
    /// Полоса или кольцо доли готового
    fn tint(&self) -> C {
        match self.style() {
            Deck => if self.pal().light { C(0x3250f0, 1.) } else { C(0x00c3e3, 1.) },
            Five => C(0x4a90ff, 1.),
            Xbox => C(0x6cc22c, 1.),
            Two => BLUE,
            _ => WHITE,
        }
    }
    // ---------- общие части ----------
    /// Подложка страницы во весь экран
    pub(super) fn page_back(&mut self, g: &mut G, a: f32) {
        let f = g.full().grow(120.);
        g.push(1., 0., 0., 0., 0., a);
        match self.style() {
            Deck => {
                let c = if self.pal().light { C(0xebebed, 1.) } else { C(0x2b2c30, 1.) };
                g.rect(f, 0., c);
                g.rect(r(74., 966., W - 148., LINE), 0., self.pal().fg.a(0.5));
            }
            Three => {
                self.draw_wave(g);
                g.rect(f, 0., C(0x04070d, 0.42))
            }
            Xbox => {
                self.metro_wall(g);
                g.rect(f, 0., C(0x030503, 0.35))
            }
            Two => {
                ps2::fog(g, self.drift, 1., 960., 520.);
                g.rect(f, 0., C(0x05040c, 0.45))
            }
            _ => g.grad(f, 0., (0., 0.), (0., H), &[(0., C(0x141c2e, 0.985)), (0.5, C(0x0b0f19, 0.985)), (1., C(0x07090f, 0.985))]),
        }
        g.pop()
    }
    /// Заголовок страницы и сведения справа
    pub(super) fn headline(&mut self, g: &mut G, s: &str, right: &str) {
        let p = self.pal();
        match self.style() {
            Deck => {
                g.text(s, 130., 98., 38., 500, p.fg, 900., Al::L);
                g.text(right, 1790., 100., 22., 450, p.dim, 800., Al::R);
                g.rect(r(74., 146., W - 148., LINE), 0., p.fg.a(0.5))
            }
            Three => {
                g.text(s, 110., 92., 34., 500, p.fg, 900., Al::L);
                g.text(right, 1810., 94., 21., 450, p.dim, 800., Al::R);
                g.grad(r(110., 124., 1700., LINE), 0., (110., 0.), (1810., 0.), &[(0., WHITE.a(0.7)), (1., WHITE.a(0.12))])
            }
            Xbox => {
                g.text(s, 142., 98., 44., 400, p.fg, 900., Al::L);
                g.text(right, 1778., 102., 23., 450, p.dim, 800., Al::R);
            }
            Two => {
                two(g, s, 110., 90., 40., PALE, 700., Al::L);
                two(g, right, 1810., 90., 32., GOLD, 1000., Al::R);
            }
            _ => {
                g.text(s, 110., 98., 46., 400, p.fg, 900., Al::L);
                g.text(right, 1810., 102., 21., 450, p.dim, 800., Al::R);
            }
        }
    }
    /// Ряд разделов. Выделение едет вместе с v, hot — на этом ряду стоит выбор.
    pub(super) fn tabs(&mut self, g: &mut G, names: &[String], v: f32, x: f32, y: f32, hot: bool, live: bool, act: &dyn Fn(usize) -> Act) {
        let (s, p, all) = (self.style(), self.pal(), names.len() as f32);
        let (size, pad, gap) = match s {
            Xbox => (31., 0., 44.),
            Two => (27., 0., 48.),
            Three => (23., 0., 46.),
            Five => (23., 26., 10.),
            _ => (23., 0., 52.),
        };
        let mut x = x;
        for (n, name) in names.iter().enumerate() {
            let far = (v - n as f32).rem_euclid(all);
            let on = (1. - far.min(all - far)).clamp(0., 1.);
            let w = g.width(name, size, if s == Xbox { 400 } else { 550 }) * if s == Two { 1.18 } else { 1. };
            let b = r(x, y - 26., w + 2. * pad, 52.);
            match s {
                Five => {
                    g.rect(b, 14., WHITE.a(0.14 * on));
                    g.text(name, b.cx(), y, size, 550, p.fg.a(mix(0.62, 1., on)), 500., Al::M);
                }
                Two => {
                    two(g, name, x, y, size, PALE.a(0.6).mix(if hot { WHITE } else { BLUE }, on), 500., Al::L);
                }
                Xbox => {
                    g.text(name, x, y, size, 400, WHITE.a(mix(0.45, 1., on)), 500., Al::L);
                }
                _ => {
                    g.text(name, x, y, size, 550, p.fg.a(mix(0.6, 1., on)), 500., Al::L);
                    let c = if s == Deck { self.tint() } else { WHITE };
                    g.rect(r(x, y + 21., w, 3.5), 1.5, c.a(on));
                }
            }
            let show = b.grow(if pad > 0. { 0. } else { 12. });
            let rad = match s {
                Five => 14.,
                Xbox => 0.5,
                _ => 6.,
            };
            if live {
                self.hit_as(show, act(n), show, rad)
            }
            if hot && on > 0.5 {
                match s {
                    Deck | Five => self.focus(show, rad),
                    Xbox => g.stroke(show, 0., 3., WHITE.a(0.9)),
                    _ => self.beam(g, show),
                }
            }
            x += b.w + gap
        }
    }
    /// Мягко мерцающая подсветка строки вместо рамки
    pub(super) fn beam(&self, g: &mut G, c: R) {
        let k = 0.8 + 0.2 * (self.drift * 3.).sin();
        if self.style() == Two {
            let x = c.x + 60.;
            g.clip(c);
            g.radial(r(c.x - 200., c.cy() - 90., 700., 180.), x, c.cy(), 210., &[(0., C(0x9fe0ff, 0.34 * k)), (1., C(0x9fe0ff, 0.))]);
            g.unclip()
        } else {
            g.grad(c, 4., (c.x, 0.), (c.x + c.w, 0.), &[(0., WHITE.a(0.26 * k)), (0.6, WHITE.a(0.09 * k)), (1., WHITE.a(0.))]);
            for y in [c.y, c.y + c.h - LINE] {
                g.grad(r(c.x, y, c.w, LINE), 0., (c.x, 0.), (c.x + c.w, 0.), &[(0., WHITE.a(0.9 * k)), (1., WHITE.a(0.))])
            }
        }
    }
    /// Строка списка: значок, две надписи, сведения и кубок справа
    fn line(&mut self, g: &mut G, l: Line, c: R) {
        let (s, p) = (self.style(), self.pal());
        let paper = s == Xbox;
        let (fg, dim) = match s {
            Xbox if l.on => (WHITE, WHITE.a(0.88)),
            Xbox => (INK, INK.a(0.66)),
            Two if l.on => (C(0x9fe2ff, 1.), C(0xcfe9f6, 0.95)),
            Two => (PALE, C(0x9aa0ac, 1.)),
            _ => (p.fg, p.dim),
        };
        let mut c = c;
        match s {
            Five => {
                c = r(c.x, c.y, c.w, c.h - 8.);
                g.rect(c, 14., WHITE.a(if l.on { 0.15 } else { 0.05 }))
            }
            Xbox if l.on => g.grad(c, 0., (0., c.y), (0., c.y + c.h), &[(0., LIME.mix(WHITE, 0.13)), (1., LIME.mix(BLACK, 0.12))]),
            Xbox => g.rect(r(c.x, c.y + c.h - LINE, c.w, LINE), 0., C(0xc3cacb, 1.)),
            Two if l.on => self.beam(g, c),
            Two => {}
            Three if l.on => self.beam(g, c),
            Three => g.rect(r(c.x, c.y + c.h - LINE, c.w, LINE), 0., WHITE.a(0.1)),
            _ => {
                if l.on {
                    g.rect(c, 5., p.fg.a(0.09))
                }
                g.rect(r(c.x, c.y + c.h - LINE, c.w, LINE), 0., p.fg.a(0.16))
            }
        }
        let q = c.h - if s == Five { 20. } else { 24. };
        let b = r(c.x + 16., c.cy() - q / 2., q, q);
        let rad = match s {
            Five => 12.,
            Three => 6.,
            Two => 3.,
            Xbox => 0.,
            _ => 4.,
        };
        match l.pic {
            Pic::Badge(app, a) => self.badge(g, app, a, b, rad),
            Pic::Tile(i) => self.square(g, i, b, rad),
            Pic::Face(app, name) => match self.lib.iter().position(|e| app > 0 && e.app == app) {
                Some(i) => self.square(g, i, b, rad),
                None => {
                    g.rect(b, rad, if paper { C(0x8d9596, 1.) } else { WHITE.a(0.14) });
                    let ch: String = name.chars().take(1).collect::<String>().to_uppercase();
                    g.text(&ch, b.cx(), b.cy(), 30., 600, WHITE.a(0.85), b.w, Al::M);
                }
            },
        }
        let mut right = c.x + c.w - 20.;
        if let Some((tier, done)) = l.cup {
            let z = if s == Three || s == Two { 44. } else { 50. };
            if done { cup(g, right - 26., c.cy(), z, tier) } else { cup_left(g, right - 26., c.cy(), z, tier) }
            right -= 70.
        }
        let x = b.x + q + 24.;
        if !l.end.is_empty() {
            // в узких строках сведения становятся короче, а не наезжают на название
            let w = self.say(g, &l.end, right, c.cy(), 18.5, 450, dim, (right - x) * 0.4, Al::R);
            right -= w + 28.
        }
        let room = right - x;
        let two_rows = !l.sub.is_empty() || l.bar.is_some();
        let size = if s == Two { 25. } else { 23.5 };
        self.say(g, &l.title, x, c.cy() - if two_rows { 16. } else { 0. }, size, if s == Three { 500 } else { 600 }, fg, room, Al::L);
        if let Some(k) = l.bar {
            let t = r(x, c.cy() + 13., room.min(620.), if s == Five { 7. } else { 8. });
            let rad = if s == Xbox || s == Two { 0. } else { 4. };
            g.rect(t, rad, fg.a(0.18));
            let fill = if l.on && s == Xbox { WHITE } else { self.tint() };
            g.rect(r(t.x, t.y, (t.w * k.clamp(0., 1.)).max(3.), t.h), rad, fill)
        } else {
            self.say(g, &l.sub, x, c.cy() + 16., 18.5, 450, dim, room, Al::L);
        }
    }
    /// Обложка или значок в прямоугольнике с нужным скруглением
    fn square(&mut self, g: &mut G, i: usize, b: R, rad: f32) {
        let e = &self.lib[i];
        if !e.art.as_os_str().is_empty() {
            g.rect(b, rad, C(0x1a202c, 0.8));
            if let Some((t, a)) = self.art(i) {
                g.image(&t.b, b, rad, a)
            }
            return;
        }
        let path = e.icon.clone();
        let got = self.pic(&format!("i{i}"), || Src::Icon(path));
        let hue = got.as_ref().map_or(C(0x39414f, 1.), |t| C(t.0.hue, 1.));
        g.grad(b, rad, (b.x, b.y), (b.x, b.y + b.h), &[(0., hue.mix(C(0x59616f, 1.), 0.5)), (1., hue.mix(C(0x12161e, 1.), 0.75))]);
        if let Some((t, a)) = got {
            let q = b.w.min(b.h) * 0.62;
            g.contain(&t.b, r(b.cx() - q / 2., b.cy() - q / 2., q, q), false, a);
        }
    }
    /// Знак загрузки поверх плитки
    fn stamp(&self, g: &mut G, i: usize, q: R) {
        if let Some(v) = self.loading(i).map(|l| l.share()) {
            let t = r(q.x + 14., q.y + q.h - 22., q.w - 28., 8.);
            g.rect(t, 4., C(0x05070c, 0.8));
            g.rect(r(t.x, t.y, (t.w * v).max(8.), t.h), 4., C(0x4cd964, 1.))
        } else if self.lib[i].absent {
            g.dot(q.x + q.w - 26., q.y + q.h - 26., 18., C(0x0b0f19, 0.85));
            g.glyph('\u{E896}', q.x + q.w - 26., q.y + q.h - 26., 17., WHITE)
        }
    }
    /// Полоса прокрутки у правого края списка
    pub(super) fn rail_bar(&self, g: &mut G, b: R, sy: f32, max: f32) {
        if max > 0. {
            let t = b.h * b.h / (b.h + max);
            let c = if self.style() == Xbox { C(0x8a9293, 1.) } else { self.pal().fg.a(0.35) };
            g.rect(r(b.x + b.w + 10., b.y + (b.h - t) * (sy / max).clamp(0., 1.), 4., t), 2., c)
        }
    }
    fn sheet360(&self, g: &mut G, b: R) {
        g.grad(b, 0., (0., b.y), (0., b.y + b.h), &[(0., WHITE), (1., C(0xdfe5e6, 1.))])
    }
    /// Серая панель Xbox 360: заголовок и пары «что — сколько»
    fn panel360(&self, g: &mut G, b: R, title: &str, text: &str, facts: &[(String, String)]) {
        g.grad(b, 0., (0., b.y), (0., b.y + b.h), &[(0., C(0xb4babb, 1.)), (1., C(0x7e8586, 1.))]);
        let mut y = b.y + 26.;
        y += g.para(title, b.x + 30., y, 29., 600, INK, b.w - 60., 3) + 14.;
        if !text.is_empty() {
            y += g.para(text, b.x + 30., y, 21., 450, INK.a(0.85), b.w - 60., 6) + 18.
        }
        for (k, v) in facts {
            g.text(k, b.x + 30., y + 14., 20., 450, INK.a(0.68), b.w * 0.55, Al::L);
            g.text(v, b.x + b.w - 30., y + 14., 21., 650, INK, b.w * 0.5, Al::R);
            y += 38.
        }
    }
    /// Кубки в ряд с числами
    fn cups_row(&mut self, g: &mut G, b: R, count: [usize; 4]) {
        let (fg, w) = (if self.style() == Xbox { INK } else { self.pal().fg }, b.w / 4.);
        for (k, t) in [3usize, 2, 1, 0].into_iter().enumerate() {
            let cx = b.x + w * (k as f32 + 0.5);
            let on = if count[t] > 0 { 1. } else { 0.34 };
            g.push(1., 0., 0., 0., 0., on);
            let k = (w / 104.).min(1.);
            cup(g, cx - 24. * k, b.cy(), 50. * k, t);
            g.pop();
            self.say(g, &count[t].to_string(), cx + 10. * k, b.cy(), 26. * k.max(0.8), 600, fg.a(on.max(0.5)), 80., Al::L);
        }
    }
    // ---------- страница игры ----------
    pub(super) fn game_page(&mut self, g: &mut G, i: usize, v: f32) {
        let (s, p) = (self.style(), self.pal());
        let e = self.lib[i].clone();
        let inf = self.info_of(i);
        let live = self.game.is_some();
        let a = ((v - 0.2) / 0.8).clamp(0., 1.);
        let f = frame(s);
        if matches!(s, Deck | Xbox | Two) {
            self.page_back(g, (v * 1.6).min(1.))
        }
        // каждая приставка открывала страницу по-своему: сдвигом, наплывом или из темноты
        match s {
            Xbox => g.push(1., 0., 0., 300. * (1. - a), 0., a),
            Three => g.push(1., 0., 0., 50. * (1. - a), 0., a),
            Two => g.push(1., 0., 0., 0., 0., a),
            _ => g.push(0.96 + 0.04 * a, W / 2., H / 2., 0., 0., a),
        }
        // обложка
        if s == Two {
            let yaw = -0.38 + 0.3 * (self.drift * 0.6).sin();
            let b = f.art;
            for k in 0..9 {
                let q = 70. + 15. * k as f32;
                g.shadow(r(b.cx() - q, b.y + b.h + 24., 2. * q, 4.), 2., 40., BLACK.a(0.075))
            }
            self.boxed(g, i, Pose { x: b.cx(), y: b.cy() + 8. * (self.drift * 0.9).sin(), h: 540., yaw, tilt: 0.05, open: 0. })
        } else {
            let rad = match s {
                Five => 18.,
                Three => 8.,
                Xbox => 0.,
                _ => 6.,
            };
            g.shadow(f.art.dy(10.), rad, 26., BLACK.a(0.45));
            if s == Xbox {
                g.rect(f.art.grow(6.), 0., WHITE)
            }
            self.square(g, i, f.art, rad);
            if s != Xbox {
                g.stroke(f.art.grow(-0.75), rad, 1.5, WHITE.a(0.2))
            }
        }
        // название и сведения
        let wide = if matches!(s, Deck | Three) && !inf.ach.is_empty() { f.sum.x - f.x - 40. } else { 1810. - f.x };
        let mut size = f.title.1;
        while g.width(&e.name, size, 600) > wide && size > 26. {
            size -= 2.
        }
        let name = if s == Two { GOLD } else { p.fg };
        self.say(g, &e.name, f.x, f.title.0, size, if matches!(s, Xbox | Three) { 450 } else { 650 }, name, wide, Al::L);
        let about = self.about(i).join(if s == Two { "  /  " } else { "   ·   " });
        self.say(g, &about, f.x, f.meta, 21., 450, if s == Two { PALE } else { p.dim }, wide, Al::L);
        self.actions(g, i, f.x, f.acts, live);
        // сводка по кубкам
        let (n, all) = (inf.done(), inf.ach.len());
        let mut count = [0usize; 4];
        for a in inf.ach.iter().filter(|a| a.done) {
            count[a.tier()] += 1
        }
        count[3] = count[3].max((all > 0 && n == all) as usize);
        if all > 0 && s != Xbox {
            let (b, k) = (f.sum, n as f32 / all as f32);
            if s == Five {
                g.rect(b, 18., WHITE.a(0.06));
                g.text(&format!("{:.0}%", k * 100.), b.x + 28., b.y + 58., 50., 650, p.fg, 200., Al::L);
                g.text(&format!("{n} из {all}"), b.x + b.w - 28., b.y + 62., 22., 500, p.dim, 160., Al::R);
                let t = r(b.x + 28., b.y + 104., b.w - 56., 8.);
                g.rect(t, 4., WHITE.a(0.16));
                g.rect(r(t.x, t.y, (t.w * k).max(4.), t.h), 4., self.tint());
                self.cups_row(g, r(b.x + 14., b.y + 128., b.w - 28., 74.), count);
                if let Some(l) = inf.ach.iter().filter(|a| a.done && a.time > 0).max_by_key(|a| a.time) {
                    g.text("Последнее", b.x + 28., b.y + 230., 18., 450, p.dim, 280., Al::L);
                    g.text(&l.name, b.x + 28., b.y + 260., 21., 600, p.fg, b.w - 56., Al::L);
                    g.text(&date(l.time), b.x + 28., b.y + 290., 18., 450, p.dim, 280., Al::L);
                }
            } else {
                self.cups_row(g, r(b.x, b.y + if s == Two { 48. } else { 0. }, b.w, 70.), count);
                let y = b.y + if s == Two { 20. } else { 104. };
                let c = if s == Two { PALE } else { p.fg };
                self.say(g, &format!("Получено {n} из {all}"), b.x + if s == Two { b.w / 2. } else { 20. }, y, 23., 550, c, 400., if s == Two { Al::M } else { Al::L });
                if s != Two {
                    g.text(&format!("{:.0}%", k * 100.), b.x + b.w - 10., y, 23., 600, p.fg, 120., Al::R);
                    let t = r(b.x + 20., y + 26., b.w - 30., 7.);
                    g.rect(t, 3., p.fg.a(0.18));
                    g.rect(r(t.x, t.y, (t.w * k).max(3.), t.h), 3., self.tint())
                }
            }
        }
        // разделы
        let set = self.filters(i);
        let names = [format!("Все  {all}"), format!("Получены  {n}"), format!("Впереди  {}", all - n), format!("Скриншоты  {}", inf.shots.len())];
        let names: Vec<String> = set.iter().map(|n| names[*n].clone()).collect();
        let at = set.iter().position(|n| *n == self.filter).unwrap_or(0);
        if !set.is_empty() {
            let set = set.clone();
            self.tabs(g, &names, at as f32, f.list.x + if s == Five { 0. } else { 12. }, f.tabs, live && self.gz == 1, live, &|n| Act::Filter(set[n]))
        }
        self.feed(g, i, &inf, f, live, count);
        g.pop()
    }
    /// Четыре действия страницы: запуск, избранное, графика и меню
    fn actions(&mut self, g: &mut G, i: usize, x: f32, y: f32, live: bool) {
        let (s, p) = (self.style(), self.pal());
        let (id, absent) = (self.lib[i].id.clone(), self.lib[i].absent);
        let star = self.p.favorites.contains(&id);
        let v = [
            (if absent { '\u{E896}' } else { '\u{F5B0}' }, self.verb(i).to_string(), Act::Launch(i)),
            (if star { '\u{E735}' } else { '\u{E734}' }, if star { "В избранном" } else { "В избранное" }.to_string(), Act::Star(i)),
            ('\u{E9D9}', "Графика".to_string(), Act::Open(Sheet::Advice(i))),
            ('\u{E712}', "Ещё".to_string(), Act::Open(Sheet::More(i))),
        ];
        let mut x = x;
        for (n, (ch, name, act)) in v.into_iter().enumerate() {
            let on = live && self.gz == 0 && self.gi == n;
            let k = if on { self.press.v } else { 1. };
            if s == Five {
                let b = r(x, y, if n == 0 { 280. } else { 72. }, 72.);
                self.button_pill(g, b, ch, if n == 0 { &name } else { "" }, n == 0, on, act);
                x += b.w + 16.;
                if n == 3 {
                    let tip = if on || live && self.gz == 0 && self.gi > 0 { ["", if star { "Убрать из избранного" } else { "В избранное" }, "Графика под нужный FPS", "Ещё"][self.gi.min(3)] } else { "" };
                    g.text(tip, x + 8., y + 36., 20., 550, p.dim, 400., Al::L);
                }
                continue;
            }
            let size = if s == Two { 32. } else { 23. };
            let w = g.width(&name, size, 600) * if s == Two { 1.18 } else { 1. };
            let b = match s {
                Two => r(x - 14., y, w + 28., 66.),
                Three => r(x, y, w + 72., 58.),
                _ => r(x, y, w + 86., 66.),
            };
            g.push(k, b.cx(), b.cy(), 0., 0., 1.);
            match s {
                Two => {
                    two(g, &name, x, b.cy(), size, if on { C(0x8fdcff, 1.) } else { C(0x7c8088, 0.95) }, 600., Al::L);
                }
                Three => {
                    if on {
                        self.beam(g, b)
                    }
                    let c = WHITE.a(if on { 1. } else { 0.72 });
                    g.glyph(ch, b.x + 30., b.cy(), 22., c);
                    g.text(&name, b.x + 56., b.cy(), size, 550, c, 400., Al::L);
                }
                Xbox => {
                    let c = if n == 0 { LIME } else { C(0x3a413b, 1.) };
                    g.grad(b, 0., (0., b.y), (0., b.y + b.h), &[(0., c.mix(WHITE, 0.13)), (1., c.mix(BLACK, 0.12))]);
                    g.glyph(ch, b.x + 34., b.cy(), 24., WHITE);
                    g.text(&name, b.x + 62., b.cy(), size, 500, WHITE, 400., Al::L);
                    if on {
                        g.stroke(b.grow(2.), 0., 4., WHITE)
                    }
                }
                _ => {
                    let main = n == 0;
                    g.rect(b, 6., if main { self.tint() } else { p.fg.a(0.1) });
                    let ink = if main { if p.light { WHITE } else { C(0x0d1119, 1.) } } else { p.fg };
                    g.glyph(ch, b.x + 32., b.cy(), 22., ink);
                    g.text(&name, b.x + 60., b.cy(), size, 600, ink, 400., Al::L);
                }
            }
            g.pop();
            let rad = if s == Xbox { 0.5 } else { 6. };
            if live {
                self.hit_as(b, act, b, rad)
            }
            if on && s == Deck {
                self.focus(b, rad)
            }
            x += b.w + if s == Two { 22. } else { 14. }
        }
    }
    /// Список достижений или снимков под разделами
    fn feed(&mut self, g: &mut G, i: usize, inf: &Rc<Info>, f: Frame, live: bool, count: [usize; 4]) {
        let (s, p) = (self.style(), self.pal());
        let e = self.lib[i].clone();
        let shots = self.filter == 3;
        let cols = self.ach_cols();
        let list = if shots { (0..inf.shots.len()).collect() } else { self.list(i) };
        let mut b = f.list;
        if shots && s == Xbox {
            b.w = f.sum.x + f.sum.w - b.x
        }
        let cw = (b.w - if s == Xbox && !shots { 12. } else { 0. }) / cols as f32;
        let ch = if shots { (cw - 16.) * 9. / 16. + 16. } else { f.ch };
        let max = (list.len().div_ceil(cols) as f32 * ch - b.h).max(0.);
        self.gscroll.to = if self.gz == 2 { ((self.sel / cols) as f32 * ch - (b.h - ch) / 2.).clamp(0., max) } else { 0. };
        let sy = self.gscroll.v;
        if inf.ach.is_empty() && !shots {
            let why = if e.emu.is_some() {
                crate::emu::why(&e)
            } else if e.app > 0 {
                "Steam ещё не сохранил достижения этой игры на компьютере или их у неё нет"
            } else {
                "Достижения показываются для игр из Steam"
            };
            self.say(g, why, b.x + 12., b.y + 40., 23., 450, if s == Two { PALE } else { p.dim }, b.w - 24., Al::L);
            return;
        }
        let page = s == Xbox && !shots;
        if page {
            self.sheet360(g, b);
            let pick = list.get(self.sel).filter(|_| live && self.gz == 2).map(|n| inf.ach[*n].clone());
            if let Some(a) = pick {
                let secret = a.hidden && !a.done;
                let mut v = vec![("Состояние".to_string(), if a.done { "Получено" } else { "Впереди" }.to_string())];
                if a.done && a.time > 0 {
                    v.push(("Когда".into(), date(a.time)))
                }
                if !a.done && a.max > 1 {
                    v.push(("Прогресс".into(), format!("{} из {}", a.cur, a.max)))
                }
                if let Some(x) = a.rarity {
                    v.push(("Есть у игроков".into(), format!("{x:.0}%")))
                }
                let q = f.sum;
                self.panel360(g, q, if secret { "Скрытое достижение" } else { &a.name }, if secret { "Описание откроется после получения" } else { &a.desc }, &v);
                let t = r(q.x + q.w - 150., q.y + q.h - 150., 120., 120.);
                self.badge(g, e.app, &a, t, 0.);
                if a.done { cup(g, q.x + 90., t.cy(), 100., a.tier()) } else { cup_left(g, q.x + 90., t.cy(), 100., a.tier()) }
            } else {
                let (n, all) = (inf.done(), inf.ach.len());
                self.panel360(g, f.sum, "Достижения", "", &[("Получено".into(), format!("{n} из {all}")), ("Готово".into(), format!("{:.0}%", n as f32 * 100. / all.max(1) as f32))]);
                let t = r(f.sum.x + 30., f.sum.y + 176., f.sum.w - 60., 12.);
                g.rect(t, 0., INK.a(0.25));
                g.rect(r(t.x, t.y, t.w * n as f32 / all.max(1) as f32, t.h), 0., LIME);
                self.cups_row(g, r(f.sum.x + 14., f.sum.y + 220., f.sum.w - 28., 90.), count)
            }
        }
        // рамка выбранного немного выходит за край списка
        let view = if page { b } else { r(b.x - 10., b.y, b.w + 20., b.h) };
        g.clip(view);
        self.view = Some(view);
        for (n, k) in list.into_iter().enumerate() {
            let c = r(b.x + (n % cols) as f32 * cw, b.y + (n / cols) as f32 * ch - sy, cw, ch);
            if c.y > b.y + b.h || c.y + c.h < b.y {
                continue;
            }
            let on = live && self.gz == 2 && self.sel == n;
            if shots {
                let q = c.grow(-8.);
                let rad = self.rd(20.);
                g.rect(q, rad, C(0x1a202c, 0.8));
                let path = inf.shots[k].clone();
                if let Some((t, a)) = self.pic(&format!("s{}:{n}", self.ikey(i)), || Src::File(path, 700)) {
                    g.image(&t.b, q, rad, a)
                }
                if live {
                    self.hit_as(q, Act::Badge(n), q, rad.max(0.5));
                    if on {
                        self.focus(q, rad)
                    }
                }
                continue;
            }
            let ac = &inf.ach[k];
            if page {
                let q = c.grow(-9.);
                self.badge(g, e.app, ac, q, 0.);
                if !ac.done {
                    g.rect(q, 0., C(0x20262a, 0.45))
                }
                if on {
                    g.stroke(q.grow(3.5), 0., 7., LIME)
                }
                if live {
                    self.hit_as(q, Act::Badge(n), q, 0.5)
                }
                continue;
            }
            let l = self.award(e.app, ac, on);
            self.line(g, l, c);
            if live {
                let q = if s == Five { r(c.x, c.y, c.w, c.h - 8.) } else { c };
                let rad = if s == Five { 14. } else { 5. };
                self.hit_as(q, Act::Badge(n), q, rad);
                if on && matches!(s, Five | Deck) {
                    self.focus(q, rad)
                }
            }
        }
        g.unclip();
        self.view = None;
        self.rail_bar(g, if page { r(b.x, b.y, b.w - 18., b.h) } else { b }, sy, max)
    }
    /// Строка про достижение
    fn award<'a>(&self, app: u32, a: &'a Ach, on: bool) -> Line<'a> {
        let secret = a.hidden && !a.done;
        let mut end = vec![];
        if !a.done && a.max > 1 {
            end.push(format!("{} / {}", a.cur, a.max))
        }
        if a.done && a.time > 0 {
            end.push(date(a.time))
        }
        if let Some(v) = a.rarity {
            end.push(if v < 1. { format!("у {v:.1}%") } else { format!("у {v:.0}%") })
        }
        Line {
            pic: Pic::Badge(app, a),
            title: if secret { "Скрытое достижение".into() } else { a.name.clone() },
            sub: if secret { "Описание откроется после получения".into() } else { a.desc.clone() },
            end: end.join("  ·  "),
            cup: Some((a.tier(), a.done)),
            bar: None,
            on,
        }
    }
    // ---------- достижения и итоги ----------
    pub(super) fn stats_page(&mut self, g: &mut G, a: f32, live: bool, sel: usize) {
        let (s, p) = (self.style(), self.pal());
        self.page_back(g, a);
        self.enter(g, a);
        let sum = self.sum.clone();
        let title = ["Достижения", "Достижения", "Достижения", "Итоги недели", "Итоги года"][self.stab.min(4)];
        let right = match (&sum, self.stab) {
            (Some(x), 0..=2) if s == Two => format!("Уровень {}", stats::level(x.points).0),
            (Some(x), 0..=2) => format!("Уровень Orbit {}", stats::level(x.points).0),
            _ => today(),
        };
        self.headline(g, title, &right);
        let left = if s == Xbox { 142. } else { 122. };
        let names: Vec<String> = STATS.iter().map(|s| s.to_string()).collect();
        let v = self.stabs.v.clamp(0., STATS.len() as f32 - 1.);
        let ty = if s == Three { 170. } else { 190. };
        self.tabs(g, &names, v, left - if s == Five { 12. } else { 0. }, ty, false, live, &Act::StatTab);
        let Some(x) = sum else {
            self.say(g, "Считаю достижения…", W / 2., 540., 26., 550, p.dim, 800., Al::M);
            return g.pop();
        };
        if self.stab == 4 {
            let k = 0.66;
            let q = r(W / 2. - W * k / 2., 232., W * k, H * k);
            g.push(k, 0., 0., q.x, q.y, 1.);
            self.draw_year(g);
            g.pop();
            g.stroke(q.grow(1.), 0., 2., p.fg.a(0.25));
            if live {
                self.hit(q, Act::YearSave)
            }
            return g.pop();
        }
        let wide = if s == Xbox { 1636. } else { 1700. };
        let band = r(if s == Xbox { 142. } else { 110. }, 232., wide, 128.);
        match s {
            Five => g.rect(band, 18., WHITE.a(0.06)),
            Xbox => self.sheet360(g, band),
            Deck => g.rect(band, 6., p.fg.a(0.06)),
            _ => {}
        }
        let (fg, dim) = if s == Xbox { (INK, INK.a(0.66)) } else if s == Two { (PALE, C(0x9aa0ac, 1.)) } else { (p.fg, p.dim) };
        if self.stab < 3 {
            let (n, have, need) = stats::level(x.points);
            let k = have as f32 / need.max(1) as f32;
            let (cx, cy) = (band.x + 80., band.cy());
            match s {
                Xbox => {
                    g.rect(r(band.x, band.y, 128., 128.), 0., LIME);
                    g.text(&n.to_string(), band.x + 64., cy, 58., 500, WHITE, 120., Al::M);
                }
                Two => {
                    let k = 0.5 + 0.12 * (self.drift * 1.6).sin();
                    g.radial(r(cx - 100., cy - 64., 200., 128.), cx, cy, 92., &[(0., C(0x4aa8e8, k)), (0.5, C(0x1c5fae, 0.25)), (1., C(0x1c5fae, 0.))]);
                    two(g, &n.to_string(), cx, cy, 46., GOLD, 130., Al::M);
                }
                Three => {
                    skin::flat_cup(g, cx, cy, 2., WHITE.a(0.9));
                }
                _ => {
                    g.arc(cx, cy, 46., 8., 0., 1., p.fg.a(0.14));
                    g.arc(cx, cy, 46., 8., 0., k, self.tint());
                    g.text(&n.to_string(), cx, cy, 32., 650, p.fg, 90., Al::M);
                }
            }
            let tx = band.x + 164.;
            self.say(g, &if s == Three { format!("Уровень {n}") } else { "Уровень Orbit".to_string() }, tx, cy - 26., 26., 600, fg, 420., Al::L);
            self.say(g, &format!("До следующего: {} из {need}", need - have), tx, cy + 6., 19., 450, dim, 420., Al::L);
            let t = r(tx, cy + 32., 380., 7.);
            g.rect(t, 3., fg.a(0.18));
            g.rect(r(t.x, t.y, (t.w * k).max(3.), t.h), 3., if s == Xbox { LIME } else { self.tint() });
            let mut c = [0usize; 4];
            for (k, n) in x.cups.iter().enumerate() {
                c[k] = *n as usize
            }
            self.cups_row(g, r(band.x + band.w - 860., band.y, 840., band.h), c)
        } else {
            let today = day(now());
            let w = self.log.week(today);
            let top = w.days.iter().copied().max().unwrap_or(0).max(60) as f32;
            let hue = if s == Xbox { LIME } else { self.tint() };
            for (k, m) in w.days.iter().enumerate() {
                let x = band.x + 30. + k as f32 * 108.;
                let base = band.y + 98.;
                let q = 60. * *m as f32 / top;
                g.rect(r(x, base - 2., 86., 2.), 0., fg.a(0.2));
                if *m > 0 {
                    g.rect(r(x, base - q.max(5.), 86., q.max(5.)), if matches!(s, Xbox | Two) { 0. } else { 4. }, if k == 6 { hue } else { hue.a(0.6) });
                    self.say(g, &if *m < 60 { format!("{m} мин") } else { format!("{}:{:02} ч", m / 60, m % 60) }, x + 43., base - q.max(5.) - 14., 16., 600, fg, 110., Al::M);
                }
                let name = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"][(today - 6 + k as i64 + 3).rem_euclid(7) as usize];
                self.say(g, name, x + 43., base + 16., 16., 500, dim, 86., Al::M);
            }
            let x0 = band.x + 850.;
            for (k, (v, t)) in [(span(w.days.iter().sum()), "Сыграно за неделю"), (x.week.len().to_string(), "Новых достижений")].into_iter().enumerate() {
                let x0 = x0 + 430. * k as f32;
                self.say(g, &v, x0, band.y + 42., 34., 650, if s == Two { GOLD } else { fg }, 400., Al::L);
                self.say(g, t, x0, band.y + 82., 19., 450, dim, 400., Al::L);
            }
        }
        let cells = self.cells_of();
        let mut b = r(band.x, 380., wide, 570.);
        if s == Xbox {
            b.w = 1064.;
            self.sheet360(g, b)
        }
        if cells.is_empty() {
            let t = match self.stab {
                0 | 1 => "Здесь появятся достижения из Steam",
                2 => "Почти готовых достижений пока нет",
                _ => "За эту неделю пока нет записей",
            };
            self.say(g, t, b.cx(), b.y + 220., 24., 500, dim, 900., Al::M);
        }
        let cols = self.stat_cols();
        let (cw, ch) = (b.w / cols as f32, if s == Five { 104. } else if s == Xbox { 95. } else { 92. });
        let max = (cells.len().div_ceil(cols) as f32 * ch - b.h).max(0.);
        if live {
            self.lscroll.to = ((sel / cols) as f32 * ch - (b.h - ch) / 2.).clamp(0., max);
        }
        let sy = self.lscroll.v;
        if s == Xbox {
            let q = r(b.x + b.w + 14., b.y, band.x + band.w - b.x - b.w - 14., b.h);
            let (t, text, v) = match cells.get(sel) {
                Some(Cell::Game(x)) => (x.name.clone(), String::new(), vec![("Получено".into(), format!("{} из {}", x.done, x.all)), ("Готово".into(), format!("{:.0}%", x.done as f32 * 100. / x.all.max(1) as f32))]),
                Some(Cell::Ach(x)) => {
                    let show = x.a.done || !x.a.hidden;
                    let mut v = vec![("Игра".to_string(), x.game.clone())];
                    if x.a.max > 1 && !x.a.done {
                        v.push(("Прогресс".into(), format!("{} из {}", x.a.cur, x.a.max)))
                    }
                    if let Some(r) = x.a.rarity {
                        v.push(("Есть у игроков".into(), format!("{r:.1}%")))
                    }
                    (if show { x.a.name.clone() } else { "Скрытое достижение".into() }, if show { x.a.desc.clone() } else { String::new() }, v)
                }
                Some(Cell::Play(n, m, _)) => (n.clone(), String::new(), vec![("За неделю".into(), span(*m))]),
                None => ("Достижения".into(), String::new(), vec![]),
            };
            self.panel360(g, q, &t, &text, &v)
        }
        let view = if s == Xbox { b } else { r(b.x - 10., b.y - 6., b.w + 20., b.h + 6.) };
        g.clip(view);
        self.view = Some(view);
        for (n, x) in cells.iter().enumerate() {
            let c = r(b.x + (n % cols) as f32 * cw, b.y + (n / cols) as f32 * ch - sy, cw, ch);
            if c.y > b.y + b.h || c.y + c.h < b.y - 10. {
                continue;
            }
            let c = if cols == 2 { r(c.x + if n % 2 == 1 { 12. } else { 0. }, c.y, c.w - 12., c.h) } else { c };
            let on = live && n == sel;
            let l = match x {
                Cell::Game(x) => Line {
                    pic: Pic::Face(x.app, &x.name),
                    title: x.name.clone(),
                    sub: String::new(),
                    end: format!("{} из {}", x.done, x.all),
                    cup: (x.done == x.all).then_some((3, true)),
                    bar: Some(x.done as f32 / x.all.max(1) as f32),
                    on,
                },
                Cell::Ach(x) => {
                    let mut l = self.award(x.app, &x.a, on);
                    l.sub = x.game.clone();
                    l
                }
                Cell::Play(name, m, i) => Line { pic: i.map_or(Pic::Face(0, name), Pic::Tile), title: name.clone(), sub: String::new(), end: span(*m), cup: None, bar: None, on },
            };
            self.line(g, l, c);
            let q = if s == Five { r(c.x, c.y, c.w, c.h - 8.) } else { c };
            let rad = if s == Five { 14. } else { 5. };
            if live {
                self.hit_as(q, Act::Stat(n), q, rad)
            }
            if on && matches!(s, Five | Deck) {
                self.focus(q, rad)
            }
        }
        if live {
            self.draw_ring(g, 3 + self.stack.len() as u32)
        }
        g.unclip();
        self.view = None;
        self.rail_bar(g, if s == Xbox { r(b.x, b.y, b.w - 18., b.h) } else { b }, sy, max);
        g.pop()
    }
    /// Как страница появляется
    pub(super) fn enter(&self, g: &mut G, a: f32) {
        match self.style() {
            Xbox => g.push(1., 0., 0., 260. * (1. - a), 0., a),
            Three => g.push(1., 0., 0., 60. * (1. - a), 0., a),
            Two => g.push(1., 0., 0., 0., 0., a),
            _ => g.push(0.96 + 0.04 * a, W / 2., 500., 0., 0., a),
        }
    }
    /// Подложка больших окон: у «Карточек» стекло, у остальных страница целиком
    pub(super) fn window(&mut self, g: &mut G, b: R) {
        if self.style() == Own {
            let p = self.pal();
            g.shadow(b.dy(18.), 48., 50., C(0, 0.5));
            g.glass(b, 48., p.sheet, p.edge)
        } else {
            self.page_back(g, 1.)
        }
    }
    // ---------- библиотека ----------
    pub(super) fn library_page(&mut self, g: &mut G, a: f32, live: bool, sel: usize) {
        let (s, p) = (self.style(), self.pal());
        self.page_back(g, a);
        self.enter(g, a);
        let sort = ["сначала недавние", "по времени в игре", "по названию"][self.p.sort.min(2)];
        let at = if self.lids.is_empty() { 0 } else { sel + 1 };
        let picked = self.lids.get(sel).map(|i| self.lib[*i].name.clone()).unwrap_or_default();
        let count = format!("{sort}   ·   {at} / {}", self.lids.len());
        let title = if self.tab == 0 { "Библиотека" } else { TABS[self.tab] };
        self.headline(g, title, if s == Two { &picked } else { &count });
        let names: Vec<String> = self.shelves().iter().map(|s| s.to_string()).collect();
        let all = names.len() as i32;
        let v = self.swipe.v;
        let (low, _) = (v.floor() as i32, 0);
        let left = if s == Xbox { 142. } else { 110. };
        let ty = if s == Three { 170. } else { 190. };
        if all > 1 {
            self.tabs(g, &names, v, left + if s == Five { 0. } else { 12. }, ty, false, live, &Act::ShelfAt)
        }
        let wide = if s == Three { 1060. } else if s == Xbox { 1636. } else { 1700. };
        let b = r(left, 226., wide, 730.);
        let cols = self.lib_cols();
        let cw = wide / cols as f32;
        let ch = match s {
            Three => 92.,
            Xbox => 322.,
            Two => 262.,
            _ => 312.,
        };
        let pad = if s == Three { 0. } else { 14. };
        if live {
            let rows = self.lids.len().div_ceil(cols);
            self.lscroll.to = ((sel / cols) as f32 * ch - (b.h - ch) / 2.).clamp(0., (rows as f32 * ch + pad * 2. - b.h).max(0.));
        }
        let max = (self.lids.len().div_ceil(cols) as f32 * ch + pad * 2. - b.h).max(0.);
        let view = r(b.x - 16., b.y, b.w + 32., b.h);
        g.clip(view);
        self.view = Some(view);
        let racks = std::mem::take(&mut self.racks);
        for n in [low, low + 1] {
            let off = n as f32 - v;
            if off.abs() > 0.985 || racks.is_empty() {
                continue;
            }
            let k = n.rem_euclid(all) as usize;
            let here = k == self.shelf;
            let sy = if here { self.lscroll.v } else { self.spots[k].1 };
            g.push(1., 0., 0., 0., 0., 1. - 0.75 * off.abs());
            if racks[k].is_empty() {
                let t = ["Здесь пока пусто", "Добавьте игру в эту папку: меню «⋯» игры, пункт «Папки»"][(1..4).contains(&k) as usize];
                self.say(g, t, b.x + 14. + off * wide, b.y + 60., 24., 450, if s == Two { PALE } else { p.dim }, 1500., Al::L);
            }
            let mut order: Vec<usize> = (0..racks[k].len()).collect();
            if here && sel < order.len() {
                // выбранная плитка крупнее соседних и лежит поверх них
                order.remove(sel);
                order.push(sel)
            }
            for n in order {
                let i = racks[k][n];
                let (col, row) = (n % cols, n / cols);
                let lag = if off > 0. { col as f32 } else { (cols - 1) as f32 - col as f32 };
                let c = r(b.x + col as f32 * cw + off * (wide + 60. * lag), b.y + pad + row as f32 * ch - sy, cw, ch);
                if c.y > b.y + b.h || c.y + c.h < b.y - 10. || c.x > b.x + b.w || c.x + c.w < b.x {
                    continue;
                }
                self.lib_cell(g, i, n, c, here && live, here && live && n == sel);
            }
            g.pop()
        }
        self.racks = racks;
        if live {
            self.draw_ring(g, 3 + self.stack.len() as u32)
        }
        g.unclip();
        self.view = None;
        self.rail_bar(g, b, self.lscroll.v, max);
        // справа в виде PlayStation 3 — обложка выбранной игры
        if let Some(i) = self.lids.get(sel).copied().filter(|_| s == Three) {
            let q = r(1310., 236., 400., 600.);
            let e = self.lib[i].clone();
            let (q, rad) = if e.art.as_os_str().is_empty() { (r(q.x + 40., q.y + 120., 320., 320.), 10.) } else { (q, 10.) };
            g.shadow(q.dy(12.), rad, 34., BLACK.a(0.5));
            self.square(g, i, q, rad);
            g.stroke(q.grow(-0.75), rad, 1.5, WHITE.a(0.3));
            self.stamp(g, i, q);
            g.text(&self.about(i).join("   ·   "), 1510., 880., 20., 450, p.dim, 620., Al::M);
        }
        g.pop()
    }
    fn lib_cell(&mut self, g: &mut G, i: usize, n: usize, c: R, live: bool, on: bool) {
        let (s, p) = (self.style(), self.pal());
        let e = self.lib[i].clone();
        let fade = if e.absent { if on { 0.9 } else { 0.5 } } else { 1. };
        // рост выбранной плитки повторяет ход рамки или времени с последнего шага
        let near = if !on { 0. } else if self.preview { 1. } else { ease((self.t - self.moved) / 0.16) };
        match s {
            Three => {
                let l = Line { pic: Pic::Tile(i), title: e.name.clone(), sub: if e.minutes > 0 { hours(e.minutes) } else { String::new() }, end: if e.absent { "Не установлена".into() } else { e.source.clone() }, cup: None, bar: self.loading(i).map(|l| l.share()), on };
                g.push(1., 0., 0., 0., 0., fade);
                self.line(g, l, c);
                g.pop();
                if live {
                    self.hit_as(c, Act::Pick(i), c, 5.)
                }
            }
            Two => {
                let up = 12. * near * (self.drift * 2.4).sin().abs();
                let (x, y) = (c.cx(), c.y + 118.);
                if on {
                    g.radial(r(x - 170., y - 150., 340., 300.), x, y, 165., &[(0., WHITE.a(0.55)), (0.5, WHITE.a(0.2)), (1., WHITE.a(0.))])
                }
                g.shadow(r(x - 58., y + 106., 116., 8.), 4., 16., BLACK.a(0.45));
                g.push(1., 0., 0., 0., 0., fade);
                let yaw = -0.4 + 0.28 * (self.drift * 0.8 + n as f32 * 1.1).sin();
                self.boxed(g, i, Pose { x, y: y - up, h: mix(178., 208., near), yaw: if on { yaw * 0.4 } else { yaw }, tilt: 0.09, open: 0. });
                g.pop();
                self.stamp(g, i, r(x - 75., y - 100., 150., 200.));
                if live {
                    let q = r(x - 120., y - 116., 240., 232.);
                    self.hit_as(q, Act::Pick(i), q, 6.)
                }
            }
            Xbox => {
                let b = r(c.x + 5., c.y + 5., c.w - 10., c.h - 10.);
                g.push(1. + 0.05 * near, b.cx(), b.cy(), 0., 0., 1.);
                g.shadow(b.dy(5.), 2., mix(8., 26., near), BLACK.a(0.55));
                g.rect(b, 0., C(0xe9ebe9, 1.).mix(WHITE, near));
                let q = r(b.x + 6., b.y + 6., b.w - 12., 226.);
                g.push(1., 0., 0., 0., 0., fade);
                match self.art(i).filter(|_| !e.art.as_os_str().is_empty()) {
                    Some((t, a)) => metro::cover(g, &t.b, q, a),
                    None => self.square(g, i, q, 0.),
                }
                g.pop();
                self.stamp(g, i, q);
                g.text(&e.name, b.x + 12., b.y + 254., 21., 600, INK, b.w - 24., Al::L);
                let sub = if e.absent { "Не установлена".into() } else if e.minutes > 0 { hours(e.minutes) } else { e.source.clone() };
                g.text(&sub, b.x + 12., b.y + 286., 18., 450, INK.a(0.66), b.w - 24., Al::L);
                if on {
                    g.stroke(b.grow(3.), 0., 6., LIME.mix(WHITE, 0.15))
                }
                g.pop();
                if live {
                    self.hit_as(b, Act::Pick(i), b, 0.5)
                }
            }
            _ => {
                let rad = if s == Five { 22. } else { 5. };
                let w = c.w - 34.;
                let b = r(c.x + 17., c.y + 4., w, w).grow(5. * near);
                g.shadow(b.dy(6.), rad, 14., BLACK.a(0.35));
                g.push(1., 0., 0., 0., 0., fade);
                self.square(g, i, b, rad);
                g.pop();
                self.stamp(g, i, b);
                let ink = if on { if s == Deck { self.tint() } else { p.fg } } else { p.dim.a(0.8) };
                g.text(&e.name, b.cx(), c.y + w + 29., 20., if on { 650 } else { 450 }, ink, w, Al::M);
                if live {
                    self.hit_as(c, Act::Pick(i), b, rad)
                }
                if on {
                    self.focus(r(c.x + 17., c.y + 4., w, w).grow(5.), rad)
                }
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// В каждом виде крестовина обходит все плитки и строки и не выходит за край
    #[test]
    fn every_style_can_be_walked() {
        let e = |n: usize| Entry { id: format!("e{n}"), name: format!("e{n}"), game: true, app: 0, ..Default::default() };
        for layout in 0..6 {
            let mut u = Ui::new(Prefs { layout, ..Default::default() }, (0..17).map(e).collect());
            u.show = (2, 0., 0., false);
            u.open(Sheet::Library);
            let n = u.lids.len();
            assert!(n > 0, "{layout}");
            for _ in 0..40 {
                u.nav(0, 1)
            }
            // столбец доходит до последнего ряда
            assert_eq!(u.stack[0].1 / u.lib_cols(), (n - 1) / u.lib_cols(), "{layout}");
            for _ in 0..40 {
                u.nav(0, -1)
            }
            assert!(u.stack[0].1 < u.lib_cols());
            u.back();
            // страница игры: девять достижений, в каждом виде своя сетка
            u.act(Act::Game(0), 1);
            let v = Info { ach: (0..19).map(|k| Ach { name: format!("a{k}"), ..Default::default() }).collect(), ..Default::default() };
            let key = u.ikey(0);
            u.info.insert(key, Rc::new(v));
            u.nav(0, 1);
            u.nav(0, 1);
            assert_eq!((u.gz, u.sel), (2, 0));
            for _ in 0..30 {
                u.nav(0, 1)
            }
            assert_eq!(u.sel / u.ach_cols(), 18 / u.ach_cols());
            for _ in 0..30 {
                u.nav(0, -1)
            }
            assert_ne!(u.gz, 2)
        }
    }
    #[test]
    fn frames_do_not_overlap() {
        for s in [Deck, Five, Three, Xbox, Two] {
            let f = frame(s);
            assert!(f.meta > f.title.0 && f.acts > f.meta && f.tabs > f.acts + 58. && f.list.y >= f.tabs + 26., "{s:?}");
            assert!(f.list.y + f.list.h <= 966. && f.list.x + f.list.w <= 1822., "{s:?}")
        }
    }
}
