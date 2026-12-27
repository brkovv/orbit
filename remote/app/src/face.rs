//! Оформление: шесть видов меню Orbit. Фоны и рисование — общие с Orbit файлы.
use super::*;
use crate::backs::{self, BLUE, GOLD, PALE};
use crate::gfx::{ease, r, Al, BLACK, C, G, H, W, WHITE};

const INK: C = C(0x1b1e1f, 1.);
const LIME: C = C(0x14961a, 1.);
/// Виды по порядку, как в Orbit
const OWN: u32 = 0;
const DECK: u32 = 1;
const FIVE: u32 = 2;
const THREE: u32 = 3;
const XBOX: u32 = 4;
const TWO: u32 = 5;

fn icon(a: &Act) -> char {
    match a {
        Act::Host(_) => '\u{E7FC}', Act::Address => '\u{E774}', Act::Setup => '\u{E713}', Act::Quit | Act::Leave => '\u{E8BB}', Act::Browser => '\u{E774}', Act::Paste => '\u{E77F}', Act::Account => '\u{E77B}', Act::Pin => '\u{E8D7}', Act::Pair => '\u{E71B}',
        Act::Back | Act::Close => '\u{E72B}', Act::Mode => '\u{E740}', Act::Compare => '\u{E89F}', Act::Sharp => '\u{E7B3}', Act::Quality => '\u{E701}', Act::Stats => '\u{E9D9}', Act::Full => '\u{E740}', Act::Volume => '\u{E767}', Act::Home => '\u{E80F}', Act::Rest => '\u{E708}', Act::Forget => '\u{E74D}', Act::Codec => '\u{E714}', Act::Gen => '\u{E768}', Act::Calm => '\u{E790}', Act::Shake => '\u{E877}', Act::Way => '\u{E9F5}', Act::Trigger => '\u{E7FC}', _ => '\u{E700}',
    }
}
/// Строка в духе вида: у PlayStation 2 она широкая и с тенью. Длинная ужимается.
#[allow(clippy::too_many_arguments)]
fn say(g: &mut G, k: u32, s: &str, x: f32, y: f32, size: f32, weight: u32, c: C, room: f32, al: Al) -> f32 {
    if k != TWO { return g.text(s, x, y, size, weight, c, room, al) }
    let w = g.width(s, size, 550) * 1.18;
    backs::say(g, s, x, y, if w > room { (size * room / w).max(size * 0.62) } else { size }, c, al)
}

impl App {
    fn t(&self) -> f32 { self.born.elapsed().as_secs_f32() }
    fn hue(&self) -> C { C(self.opt.hue, 1.) }
    fn light(&self) -> bool { self.opt.light && self.opt.look < 2 }
    /// Точка окна в координатах рисунка 1920×1080
    pub(super) fn point(&self, x: f32, y: f32) -> (f32, f32) {
        let (w, h) = (self.scr.w as f32, self.scr.h as f32);
        let k = (w / W).min(h / H);
        ((x - (w - W * k) / 2.) / k, (y - (h - H * k) / 2.) / k)
    }
    fn space(&mut self, g: &mut G) {
        let (f, t, hue) = (g.full(), self.t(), self.hue());
        match self.opt.look {
            DECK => g.rect(f, 0., if self.light() { C(0xebebed, 1.) } else { C(0x2b2c30, 1.) }),
            FIVE => {
                g.grad(f, 0., (0., 0.), (0., H), &[(0., C(0x141c2e, 1.)), (0.5, C(0x0b0f19, 1.)), (1., C(0x07090f, 1.))]);
                g.radial(f, 1500. + 40. * (t * 0.2).sin(), 200., 900., &[(0., C(0x2f6bff, 0.2)), (1., C(0x2f6bff, 0.))]);
            }
            THREE => backs::wave(g, t, hue, true),
            XBOX => { let c = C(0x24572a, 1.); backs::box_back(g, c); backs::box_light(g, c) }
            TWO => backs::fog(g, t, 1., 420., 540.),
            _ => {
                let l = self.light();
                g.rect(f, 0., if l { C(0xe8ecf5, 1.) } else { C(0x0b0d14, 1.) });
                for (x, y, q, c, a) in [(1580. + 60. * (t * 0.21).sin(), 190., 980., hue, 0.36), (1820. + 40. * (t * 0.17).cos(), 920. + 30. * (t * 0.13).sin(), 820., hue.mix(C(0x8a3ffc, 1.), 0.6), 0.26), (90., 1100., 680., hue.mix(C(0x00b3a4, 1.), 0.6), 0.16)] {
                    g.radial(f, x, y, q, &[(0., c.a(a)), (0.5, c.a(a * 0.35)), (1., c.a(0.))])
                }
            }
        }
    }
    /// Основной и приглушённый цвет текста
    fn inks(&self) -> (C, C) {
        match self.opt.look { TWO => (PALE, C(0x9aa0ac, 1.)), _ if self.light() => (C(0x141a26, 1.), C(0x39445a, 0.86)), _ => (WHITE, C(0xd3dae6, 0.8)) }
    }
    fn head(&mut self, g: &mut G, title: &str, sub: &str) {
        let (fg, dim) = self.inks();
        let k = self.opt.look;
        match k {
            DECK => {
                g.text(title, 130., 92., 38., 500, fg, 700., Al::L);
                g.text(sub, 1790., 94., 21., 450, dim, 1100., Al::R);
                for y in [146., 966.] { g.rect(r(74., y, W - 148., 1.2), 0., fg.a(0.5)) }
            }
            THREE => {
                g.text(title, 110., 80., 34., 500, fg, 700., Al::L);
                g.text(sub, 1810., 82., 21., 450, dim, 1150., Al::R);
                g.grad(r(110., 112., 1700., 1.2), 0., (110., 0.), (1810., 0.), &[(0., WHITE.a(0.7)), (1., WHITE.a(0.12))])
            }
            TWO => { say(g, k, title, 110., 90., 40., 550, PALE, 800., Al::L); say(g, k, sub, 110., 142., 22., 550, C(0x9aa0ac, 1.), 1700., Al::L); }
            XBOX => { g.text(title, 300., 84., 44., 400, fg, 700., Al::L); g.text(&clock(), 1620., 86., 27., 450, fg, 200., Al::R); }
            _ => { g.text(title, 110., 104., 50., if k == OWN { 600 } else { 400 }, fg, 1500., Al::L); g.text(sub, 112., 160., 22., 450, dim, 1700., Al::L); }
        }
    }
    /// Одна строка меню
    fn row(&self, g: &mut G, c: R, q: &Row, on: bool, panel: bool) {
        let k = self.opt.look;
        let (fg, dim) = self.inks();
        let hue = self.hue();
        let (mut fg, mut dim) = if panel && k < 2 { if self.light() { (fg, dim) } else { (WHITE, C(0xd3dae6, 0.75)) } } else { (fg, dim) };
        let mut c = c;
        match k {
            OWN => {
                c = r(c.x, c.y, c.w, c.h - 10.);
                g.rect(c, 22., fg.a(if on { 0.16 } else { 0.06 }));
                if on { g.stroke(c, 22., 2., hue.mix(WHITE, if self.light() { 0. } else { 0.45 }).a(0.95)) }
            }
            FIVE => {
                c = r(c.x, c.y, c.w, c.h - 8.);
                g.rect(c, 14., WHITE.a(if on { 0.16 } else { 0.05 }));
                if on { g.stroke(c.grow(3.), 17., 2.5, WHITE.a(0.92)) }
            }
            XBOX => {
                if on { g.grad(c, 0., (0., c.y), (0., c.y + c.h), &[(0., LIME.mix(WHITE, 0.13)), (1., LIME.mix(BLACK, 0.12))]) } else { g.rect(r(c.x, c.y + c.h - 1.2, c.w, 1.2), 0., C(0xc3cacb, 1.)) }
                (fg, dim) = if on { (WHITE, WHITE.a(0.88)) } else { (INK, INK.a(0.66)) }
            }
            THREE | TWO => {
                let tint = if k == TWO { C(0x9fe0ff, 1.) } else { WHITE };
                if on {
                    let p = 0.8 + 0.2 * (self.t() * 3.).sin();
                    g.grad(c, 4., (c.x, 0.), (c.x + c.w, 0.), &[(0., tint.a(0.26 * p)), (1., tint.a(0.02))]);
                    if k == THREE { for y in [c.y, c.y + c.h - 1.2] { g.grad(r(c.x, y, c.w, 1.2), 0., (c.x, 0.), (c.x + c.w, 0.), &[(0., WHITE.a(0.7)), (1., WHITE.a(0.))]) } }
                } else if k == THREE { g.rect(r(c.x, c.y + c.h - 1.2, c.w, 1.2), 0., WHITE.a(0.1)) }
                if k == TWO && on { (fg, dim) = (C(0x9fe2ff, 1.), C(0xcfe9f6, 0.95)) }
            }
            _ => {
                let edge = if self.light() { C(0x3250f0, 1.) } else { C(0x00c3e3, 1.) };
                if on { g.rect(c, 5., fg.a(0.09)); g.stroke(c.grow(-1.), 5., 3., edge.a(0.75 + 0.25 * (self.t() * 4.).sin())) }
                g.rect(r(c.x, c.y + c.h - 1.2, c.w, 1.2), 0., fg.a(0.16))
            }
        }
        let ix = c.x + 44.;
        if let Act::Host(n) = q.act {
            let l = match self.hosts.get(n).map(|h| (h.seen, h.ready)) { Some((true, true)) => 0x3ddc84, Some((true, false)) => 0xffa53d, _ => 0x8a90a0 };
            g.glyph(icon(&q.act), ix, c.cy(), 32., fg);
            g.dot(ix + 19., c.cy() + 15., 7.5, BLACK.a(0.35));
            g.dot(ix + 19., c.cy() + 15., 6., C(l, 1.));
        } else { g.glyph(icon(&q.act), ix, c.cy(), 26., fg.a(if on { 1. } else { 0.75 })) }
        let x = c.x + 86.;
        let vw = if q.value.is_empty() { 0. } else { 232. };
        let room = c.x + c.w - x - vw - 24.;
        let bad = q.act == Act::Mode && self.live.as_ref().is_some_and(|l| l.vsr == Some(false)) && self.opt.mode == Mode::Nvidia;
        let both = !q.hint.is_empty();
        say(g, k, &q.title, x, c.cy() - if both { 14. } else { 0. }, 24., if k == THREE { 500 } else { 600 }, fg, room, Al::L);
        if both { say(g, k, &q.hint, x, c.cy() + 17., 17.5, 450, if bad { C(0xffb36b, 1.) } else { dim }, room, Al::L); }
        if vw > 0. {
            let v = r(c.x + c.w - vw - 14., c.y, vw, c.h);
            let vc = match k { XBOX if on => WHITE, XBOX => LIME.mix(BLACK, 0.15), TWO => GOLD, FIVE => C(0x9cc2ff, 1.), DECK => if self.light() { C(0x3250f0, 1.) } else { C(0x49dcf2, 1.) }, THREE => WHITE, _ => if self.light() { hue.mix(BLACK, 0.35) } else { hue.mix(WHITE, 0.6) } };
            if q.pick {
                if on { g.glyph('\u{E76B}', v.x + 12., v.cy(), 15., fg); g.glyph('\u{E76C}', v.x + v.w - 12., v.cy(), 15., fg); }
                say(g, k, &q.value, v.cx(), v.cy(), 20.5, 550, vc, v.w - 52., Al::M);
            } else { say(g, k, &q.value, v.x + v.w - 14., v.cy(), 20.5, 550, vc, v.w - 20., Al::R); }
        }
    }
    /// Рисует строки в прямоугольнике и подкручивает список к выбранной
    fn rolls(&mut self, g: &mut G, list: Vec<Row>, l: R, step: f32, panel: bool, soft: f32) {
        let most = (list.len() as f32 * step - l.h).max(0.);
        let want = (self.focus as f32 * step + step * 1.4 - l.h).clamp(0., most);
        self.scroll += (want - self.scroll) * soft;
        if (want - self.scroll).abs() < 0.3 { self.scroll = want }
        g.clip(l.grow(5.));
        for (i, q) in list.into_iter().enumerate() {
            let c = r(l.x, l.y + i as f32 * step - self.scroll, l.w, step);
            let seen = c.y + c.h > l.y && c.y < l.y + l.h;
            if seen { self.row(g, c, &q, i == self.focus, panel) }
            self.rows.push((if seen { c } else { R::default() }, q));
        }
        g.unclip();
        if most > 1. {
            let h = l.h * l.h / (l.h + most);
            g.rect(r(l.x + l.w + 8., l.y + (l.h - h) * self.scroll / most, 4., h), 2., self.inks().0.a(0.3))
        }
    }
    /// Вид PlayStation 3: разделы в ряд, пункты столбцом, пройденные уходят наверх
    fn cross(&mut self, g: &mut G, list: Vec<Row>, soft: f32) {
        const X: f32 = 520.;
        const CY: f32 = 300.;
        self.scroll += (self.focus as f32 - self.scroll) * soft;
        let cur = match self.page { Page::Setup => 0, _ => 1 };
        for (n, (ch, name)) in [('\u{E713}', "Настройки"), ('\u{E7FC}', "PlayStation 5")].into_iter().enumerate() {
            let on = n == cur;
            let x = X + (n as f32 - cur as f32) * 215.;
            if on { g.radial(r(x - 90., CY - 90., 180., 180.), x, CY, 90., &[(0., WHITE.a(0.2)), (1., WHITE.a(0.))]) }
            g.glyph(ch, x, CY, if on { 76. } else { 50. }, WHITE.a(if on { 1. } else { 0.55 }));
            if on { g.text(name, x, CY + 62., 20., 550, WHITE, 260., Al::M); }
        }
        for (i, q) in list.into_iter().enumerate() {
            let d = i as f32 - self.scroll;
            let y = if d >= 0. { CY + 172. + d * 98. } else { crate::gfx::mix(CY + 172., CY - 112., (-d).min(1.)) + (d + 1.).min(0.) * 90. };
            let on = (1. - d.abs()).clamp(0., 1.);
            let show = ((y - CY).abs() / 110.).clamp(0., 1.).powi(2);
            if !(60. ..H - 110.).contains(&y) || show < 0.02 { self.rows.push((R::default(), q)); continue }
            g.push(1., 0., 0., 0., 0., show * (0.72 + 0.28 * on));
            let z = 34. + 22. * on;
            g.glyph(icon(&q.act), X, y, z, WHITE);
            if let Act::Host(n) = q.act { let l = match self.hosts.get(n).map(|h| (h.seen, h.ready)) { Some((true, true)) => 0x3ddc84, Some((true, false)) => 0xffa53d, _ => 0x8a90a0 }; g.dot(X + z * 0.55, y + z * 0.4, 6., C(l, 1.)) }
            let two = !q.hint.is_empty();
            let tw = g.text(&q.title, X + 80., y - if two { 14. * on } else { 0. }, 23. + 5. * on, if on > 0.5 { 600 } else { 450 }, WHITE, 760., Al::L);
            if two && on > 0.05 { g.text(&q.hint, X + 80., y + 21., 19., 450, WHITE.a(0.8 * on), 1000., Al::L); }
            if !q.value.is_empty() {
                let v = if q.pick && on > 0.5 { format!("‹  {}  ›", q.value) } else { q.value.clone() };
                g.text(&v, (X + 80. + tw + 60.).max(X + 560.), y - if two { 14. * on } else { 0. }, 22., 500, WHITE.a(0.9), 420., Al::L);
            }
            g.pop();
            self.rows.push((r(X - 60., y - 46., 1180., 92.), q));
        }
    }
    fn dots(&self, g: &mut G, x: f32, y: f32) {
        let t = self.t();
        if self.opt.look == TWO { return backs::orbs(g, x, y + 60., 74., t, 1.) }
        for i in 0..3 {
            let a = 0.35 + 0.6 * (t * 5. - i as f32 * 0.8).sin().max(0.);
            let c = match self.opt.look { XBOX => C(0x6cc22c, 1.), OWN => self.hue().mix(WHITE, 0.45), _ => self.inks().0 };
            g.dot(x + (i as f32 - 1.) * 24., y, 6.5, c.a(a))
        }
    }
    /// Панель меню поверх игры
    fn sheet(&self, g: &mut G, b: R) {
        let light = self.light();
        match self.opt.look {
            OWN => g.rect(r(b.x - 60., b.y, b.w + 60., b.h), 34., if light { C(0xf4f6fb, 0.93) } else { C(0x0d1018, 0.9) }),
            DECK => { g.rect(b, 0., if light { C(0xebebed, 0.97) } else { C(0x2b2c30, 0.96) }); g.rect(r(b.x + b.w - 1.5, b.y, 1.5, b.h), 0., self.inks().0.a(0.3)) }
            FIVE => g.grad(b, 0., (0., b.y), (0., b.y + b.h), &[(0., C(0x141c2e, 0.95)), (0.5, C(0x0b0f19, 0.95)), (1., C(0x07090f, 0.95))]),
            THREE => {
                g.rect(b, 0., C(0x04070d, 0.62));
                g.grad(b, 0., (0., b.y), (0., b.y + b.h), &[(0., self.hue().mix(BLACK, 0.3).a(0.3)), (0.45, self.hue().a(0.42)), (1., self.hue().mix(BLACK, 0.6).a(0.5))]);
                g.rect(r(b.x + b.w - 1.5, b.y, 1.5, b.h), 0., WHITE.a(0.45))
            }
            XBOX => { g.grad(b, 0., (0., b.y), (0., b.y + b.h), &[(0., C(0x3a413b, 0.98)), (0.12, C(0x262b27, 0.98)), (1., C(0x111411, 0.98))]); g.rect(r(b.x, b.y, b.w, 5.), 0., LIME) }
            _ => g.grad(r(b.x, b.y, b.w + 160., b.h), 0., (b.x, 0.), (b.x + b.w + 160., 0.), &[(0., C(0x05040c, 0.94)), (0.72, C(0x0b0818, 0.86)), (1., C(0x0b0818, 0.))]),
        }
    }
    pub(super) fn paint_all(&mut self, g: &mut G, game: bool) {
        let now = Instant::now();
        let soft = 1. - (-now.duration_since(self.tick_at).as_secs_f32().min(0.1) * 15.).exp();
        self.tick_at = now;
        let k = self.opt.look;
        if !game { self.space(g) }
        let f = g.full();
        let list = self.list();
        self.rows.clear();
        if self.focus >= list.len() { self.focus = list.len().saturating_sub(1) }
        let (fg, dim) = self.inks();
        if game { self.on_game(g, f) } else if let Some(l) = &self.live {
            let (name, step) = (l.name.clone(), l.step.clone());
            say(g, k, &name, W / 2., 460., 50., 600, fg, 1500., Al::M);
            say(g, k, &step, W / 2., 526., 24., 450, dim, 1500., Al::M);
            self.dots(g, W / 2., 610.);
            say(g, k, "Esc — отмена", W / 2., H - 60., 19., 450, dim, 900., Al::M);
        }
        if self.live.is_none() && self.auto {
            let name = self.known.first().map(|k| k.name.clone()).unwrap_or_default();
            say(g, k, &name, W / 2., 460., 50., 600, fg, 1500., Al::M);
            say(g, k, "Ищу консоль в сети", W / 2., 526., 24., 450, dim, 1500., Al::M);
            self.dots(g, W / 2., 610.);
            say(g, k, "Esc — список консолей", W / 2., H - 60., 19., 450, dim, 900., Al::M);
        } else if self.live.is_some() {
            if self.slide > 0.01 {
                let pw = 640.;
                let b = r(f.x - (pw + 60.) * (1. - self.slide), f.y, pw, f.h);
                self.sheet(g, b);
                let white = if k < 2 && !self.light() { WHITE } else if k == XBOX { WHITE } else { fg };
                say(g, k, "Меню", b.x + 44., 66., 36., if k == OWN { 600 } else { 450 }, white, 300., Al::L);
                say(g, k, &clock(), b.x + b.w - 40., 66., 24., 500, white.a(0.8), 160., Al::R);
                let l = r(b.x + 26., 112., b.w - 60., H - 112. - 78.);
                if k == XBOX { g.grad(l, 0., (0., l.y), (0., l.y + l.h), &[(0., WHITE), (1., C(0xdfe5e6, 1.))]) }
                self.rolls(g, list, l, if k == XBOX { 74. } else { 80. }, true, soft);
                say(g, k, "↑ ↓ — выбор     ← → — изменить     Esc — в игру", b.x + 40., H - 38., 17., 450, white.a(0.6), 580., Al::L);
            }
        } else {
            let (t, sub) = match &self.page {
                Page::Home => ("PlayStation 5", "Игры с приставки на этом компьютере, по домашней сети".to_string()),
                Page::Setup => ("Настройки", String::new()),
                Page::Pair(i) => ("Привязка консоли", format!("На {}: Настройки → Система → Дистанционное воспроизведение → Подключить устройство", self.hosts.get(*i).map(|h| h.name.as_str()).unwrap_or("PS5"))),
            };
            self.head(g, t, &sub);
            let picked = list.get(self.focus).map(|q| (q.title.clone(), q.hint.clone(), icon(&q.act)));
            match k {
                THREE => self.cross(g, list, soft),
                XBOX => {
                    let b = r(300., 130., 1320., 800.);
                    g.shadow(b.dy(10.), 4., 50., BLACK.a(0.6));
                    g.grad(b, 0., (0., b.y), (0., b.y + b.h), &[(0., C(0x3a413b, 1.)), (1., C(0x111411, 1.))]);
                    g.rect(r(b.x, b.y, b.w, 5.), 0., LIME);
                    let l = r(b.x + 24., b.y + 30., 860., b.h - 60.);
                    let s = r(l.x + l.w + 10., l.y, b.x + b.w - 24. - l.x - l.w - 10., l.h);
                    g.grad(l, 0., (0., l.y), (0., l.y + l.h), &[(0., WHITE), (1., C(0xdfe5e6, 1.))]);
                    g.grad(s, 0., (0., s.y), (0., s.y + s.h), &[(0., C(0xb4babb, 1.)), (1., C(0x7e8586, 1.))]);
                    self.rolls(g, list, l, 86., false, soft);
                    if let Some((t, h, ch)) = picked {
                        g.glyph(ch, s.x + 74., s.y + 78., 84., INK);
                        let y = s.y + 156. + g.para(&t, s.x + 26., s.y + 156., 26., 600, INK, s.w - 52., 3) + 12.;
                        let y = y + g.para(&h, s.x + 26., y, 20., 450, INK.a(0.8), s.w - 52., 5) + 18.;
                        g.para(&sub, s.x + 26., y, 19., 450, INK.a(0.65), s.w - 52., 8);
                    }
                }
                TWO => { backs::orbs(g, 400., 560., 150., self.t(), 1.); self.rolls(g, list, r(720., 230., 1080., 690.), 86., false, soft) }
                DECK => self.rolls(g, list, r(330., 176., 1260., 770.), 98., false, soft),
                _ => self.rolls(g, list, r(106., 220., 980., 730.), 102., false, soft),
            }
            if self.page == Page::Home && self.hosts.is_empty() {
                let y = if k == XBOX { 86. } else { 1010. };
                let x = if k == XBOX { 1210. } else { 1590. };
                if k != TWO { self.dots(g, x, y) }
                say(g, k, "Ищу консоли", x + 50., y, 21., 450, dim, 300., Al::L);
            }
            say(g, k, if self.inside { "Enter — выбрать     Esc — назад в Orbit     В игре: Esc — меню" } else { "Enter — выбрать     Esc — назад     В игре: Esc — меню" }, if k == XBOX { 300. } else { 110. }, 1010., 19., 450, dim, 1000., Al::L);
        }
        if let Some(b) = self.busy.clone() {
            g.rect(f, 0., C(0x05070c, 0.76));
            say(g, k, &b, W / 2., 500., 34., 600, WHITE, 1500., Al::M);
            let was = std::mem::replace(&mut self.opt.light, false);
            self.dots(g, W / 2., 580.);
            self.opt.light = was
        }
        if self.edit.is_some() { self.ask(g, f) }
        if let Some((t, at, bad)) = self.toast.clone() {
            let a = ease(at.elapsed().as_secs_f32() / 0.25);
            let left = if self.live.is_some() && self.slide > 0.5 { 640. } else { 0. };
            let tw = (g.width(&t, 21., 550) + 72.).min(W - left - 60.);
            let b = r(left + (W - left - tw) / 2., H - 150. - 16. * a, tw, 62.);
            let rad = match k { OWN => 31., FIVE => 16., THREE => 8., XBOX => 31., _ => 5. };
            g.push(1., 0., 0., 0., 0., a);
            g.shadow(b.dy(6.), rad, 18., BLACK.a(0.45));
            g.rect(b, rad, if bad { C(0x4a2420, 0.97) } else { match k { XBOX => C(0x2f3630, 0.98), TWO => C(0x17122e, 0.97), DECK => C(0x3c3d42, 0.98), _ => C(0x1b2233, 0.97) } });
            g.text(&t, b.cx(), b.cy(), 21., 550, WHITE, tw - 50., Al::M);
            g.pop()
        }
    }
    fn on_game(&mut self, g: &mut G, f: R) {
        let k = self.opt.look;
        if self.compare && self.opt.mode != Mode::Plain {
            g.rect(r(W / 2. - 1., f.y, 2., f.h), 0., WHITE.a(0.85));
            for (x, t) in [(W / 2. - 240., "Обычная"), (W / 2. + 20., self.way().name())] {
                let b = r(x, H - 84., 220., 48.);
                g.rect(b, 24., C(0x0b0d14, 0.72));
                g.text(t, b.cx(), b.cy(), 21., 600, WHITE, 200., Al::M);
            }
        }
        if self.opt.stats { self.numbers(g, f) }
        let l = self.live.as_ref().unwrap();
        let (gone, slow) = (l.retry.is_some(), l.seen.elapsed() > Duration::from_millis(1200));
        if gone || slow {
            g.rect(f, 0., C(0x05070c, if gone { 0.68 } else { 0.35 }));
            say(g, k, if gone { "Связь прервалась" } else { "Жду картинку" }, W / 2., 460., 46., 600, WHITE, 1500., Al::M);
            if gone {
                say(g, k, "Подключаюсь снова. Игра на консоли не закрыта", W / 2., 524., 24., 450, WHITE.a(0.7), 1500., Al::M);
                say(g, k, "Esc — отключиться", W / 2., H - 60., 19., 450, WHITE.a(0.55), 900., Al::M);
            }
            let was = std::mem::replace(&mut self.opt.light, false);
            self.dots(g, W / 2., 610.);
            self.opt.light = was
        }
    }
    /// Окно ввода: цифры кода или адрес
    fn ask(&mut self, g: &mut G, f: R) {
        let Some(e) = &self.edit else { return };
        let k = self.opt.look;
        let (title, text, digits, cur, max) = (e.title.clone(), e.text.clone(), e.digits, e.cur, e.max);
        let on = match k { XBOX => LIME, TWO => BLUE.mix(BLACK, 0.3), DECK => C(0x00a5c0, 1.), OWN => self.hue().mix(C(0x4f7dff, 1.), 0.4), _ => C(0x4f7dff, 1.) };
        let rad = match k { OWN => 34., FIVE => 22., THREE => 8., _ => 4. };
        g.rect(f, 0., C(0x05070c, 0.76));
        let c = r(W / 2. - 480., H / 2. - 190., 960., 380.);
        g.shadow(c.dy(10.), rad, 40., BLACK.a(0.6));
        g.rect(c, rad, match k { XBOX => C(0x262b27, 0.99), TWO => C(0x120e26, 0.98), DECK => C(0x333439, 0.99), THREE => self.hue().mix(BLACK, 0.68), _ => C(0x171b27, 0.99) });
        g.stroke(c.grow(-1.), rad, 1.5, WHITE.a(0.16));
        say(g, k, &title, W / 2., c.y + 58., 25., 600, WHITE, 880., Al::M);
        let small = rad.min(16.);
        if digits {
            let cw = 72.;
            for i in 0..max {
                let q = r(W / 2. - max as f32 * cw / 2. + i as f32 * cw + 5., c.y + 104., cw - 10., 84.);
                g.rect(q, small, WHITE.a(0.08));
                if i == text.len() { g.stroke(q, small, 2., on.mix(WHITE, 0.4)) }
                if let Some(d) = text.get(i..i + 1) { g.text(d, q.cx(), q.cy(), 38., 600, WHITE, 60., Al::M); }
            }
            for i in 0..11 {
                let q = r(W / 2. - 11. * 37. + i as f32 * 74. + 4., c.y + 226., 66., 66.);
                g.rect(q, if small > 8. { 33. } else { small }, if i == cur { on } else { WHITE.a(0.07) });
                if i == 10 { g.glyph('\u{E750}', q.cx(), q.cy(), 24., WHITE) } else { g.text(&i.to_string(), q.cx(), q.cy(), 25., 600, WHITE, 60., Al::M); }
            }
        } else {
            let q = r(c.x + 50., c.y + 126., c.w - 100., 84.);
            g.rect(q, small, WHITE.a(0.08));
            g.stroke(q, small, 2., on.mix(WHITE, 0.4));
            let bar = if self.born.elapsed().as_millis() % 1000 < 550 { "|" } else { " " };
            g.text(&format!("{text}{bar}"), q.cx(), q.cy(), 28., 500, WHITE, q.w - 40., Al::M);
        }
        say(g, k, if digits { "Наберите цифры на клавиатуре     Esc — отмена" } else { "Ctrl + V — вставить     Enter — готово     Esc — отмена" }, W / 2., c.y + c.h - 42., 18., 450, WHITE.a(0.55), 880., Al::M);
    }
    fn numbers(&mut self, g: &mut G, f: R) {
        let Some(l) = &self.live else { return };
        let st: Stats = l.play.as_ref().map(|p| *p.link.stats.lock().unwrap()).unwrap_or_default();
        let lines = [
            ("Картинка", format!("{}, {}×{} → {}×{}", self.way().name(), l.size.0, l.size.1, self.scr.w, self.scr.h)),
            ("До экрана", format!("{} мс", ms(l.total))),
            ("  приём кадра", format!("{} мс", ms(l.build))),
            ("  распаковка и показ", format!("{} мс", ms(l.show))),
            ("Кадров на экране", self.count_line()),
            ("Ответ консоли", format!("{} мс", ms(st.rtt))),
            ("Поток", format!("{} Мбит/с, {} кадров", ms(st.mbit), st.fps.round())),
            ("Потери", format!("{} %, чинилось {}, пропало {}", ms(st.loss), st.fixed, st.lost)),
            ("Звук", format!("{} мс", l.sp.hear.load(Relaxed))),
        ];
        let b = r(f.x + f.w - 470., f.y + 24., 446., lines.len() as f32 * 28. + 28.);
        g.rect(b, match self.opt.look { OWN => 18., FIVE => 14., THREE => 8., _ => 3. }, C(0x0b0d14, 0.68));
        for (i, (a, v)) in lines.iter().enumerate() {
            let y = b.y + 28. + i as f32 * 28.;
            g.text(a.trim_start(), b.x + if a.starts_with(' ') { 36. } else { 20. }, y, 16.5, 450, WHITE.a(0.65), 200., Al::L);
            g.text(v, b.x + b.w - 20., y, 16.5, 600, WHITE.a(0.95), 260., Al::R);
        }
    }
}
fn clock() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{}:{:02}", t.wHour, t.wMinute)
}
