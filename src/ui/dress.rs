//! Одинаковые по смыслу части в рисунке каждого вида: плитка, поле ввода, ожидание запуска.
use super::{ps2::{self, BLUE, PALE}, themed::Style::*, *};

const INK: C = C(0x1b1e1f, 1.);
const LIME: C = C(0x14961a, 1.);
const PAPER: C = C(0xe9ebe9, 1.);

impl Ui {
    /// Плитка, которую можно выбрать. Возвращает цвет надписи; main — главная кнопка
    pub(super) fn plate(&mut self, g: &mut G, c: R, rad: f32, on: bool, main: bool) -> C {
        let (s, p) = (self.style(), self.pal());
        match s {
            Xbox if on => {
                g.grad(c, 0., (0., c.y), (0., c.y + c.h), &[(0., LIME.mix(WHITE, 0.13)), (1., LIME.mix(BLACK, 0.12))]);
                WHITE
            }
            Xbox => {
                g.rect(c, 0., PAPER);
                INK
            }
            Two => {
                if on && c.w > 420. {
                    self.beam(g, c)
                } else if on {
                    g.radial(c.grow(30.), c.cx(), c.cy(), c.w.min(260.) * 0.6 + 30., &[(0., C(0x9fe0ff, 0.4)), (1., C(0x9fe0ff, 0.))])
                }
                if on { C(0x9fe2ff, 1.) } else { PALE }
            }
            Three => {
                g.rect(c, 5., WHITE.a(if on { 0.3 } else { 0.07 }));
                if on {
                    g.stroke(c.grow(-0.75), 5., 1.5, WHITE.a(0.85))
                }
                p.fg
            }
            Deck if on => {
                g.rect(c, rad, if p.light { C(0x3250f0, 1.) } else { C(0x00c3e3, 1.) });
                if p.light { WHITE } else { C(0x0d1119, 1.) }
            }
            _ if main => {
                g.rect(c, rad, p.fg.a(0.94));
                if p.light { WHITE } else { C(0x0d1119, 1.) }
            }
            _ => {
                g.rect(c, rad, p.cell.a(if on { 2.4 } else { 1.2 }));
                p.fg
            }
        }
    }
    /// Рамка выбора у тех видов, где она ездит от места к месту
    pub(super) fn frame_on(&mut self, on: bool, c: R, rad: f32) {
        if on && matches!(self.style(), Own | Deck | Five) {
            self.focus(c, rad)
        }
    }
    /// Поле для текста; возвращает цвет букв
    pub(super) fn field(&mut self, g: &mut G, q: R, rad: f32) -> C {
        let p = self.pal();
        match self.style() {
            Xbox => {
                g.rect(q, 0., PAPER);
                g.rect(r(q.x, q.y + q.h - 6., q.w, 6.), 0., LIME);
                return INK;
            }
            Two => g.rect(r(q.x, q.y + q.h - 4., q.w, 2.), 0., BLUE.a(0.7)),
            Three => {
                g.rect(q, 5., BLACK.a(0.28));
                g.stroke(q.grow(-0.75), 5., 1.5, WHITE.a(0.45))
            }
            Deck => {
                g.rect(q, rad, p.cell.a(1.4));
                g.rect(r(q.x, q.y + q.h - 3., q.w, 3.), 0., if p.light { C(0x3250f0, 1.) } else { C(0x00c3e3, 1.) })
            }
            _ => g.rect(q, rad, p.cell.a(1.4)),
        }
        p.fg
    }
    /// Кнопка вопроса «Продолжить игру?»
    pub(super) fn choice(&mut self, g: &mut G, b: R, ch: char, s: &str, main: bool, on: bool, a: Act) {
        if matches!(self.style(), Own | Five) {
            return self.button_pill(g, b, ch, s, main, on, a);
        }
        let rad = self.rd(b.h / 2.);
        let ink = self.plate(g, b, rad, on, false);
        let w = g.width(s, 24., 600);
        let x = b.cx() - (w + 36.) / 2.;
        g.glyph(ch, x + 11., b.cy(), 21., ink);
        self.say(g, s, x + 36., b.cy(), 24., 600, ink, b.w, Al::L);
        self.hit_as(b, a, b, rad.max(0.5));
        self.frame_on(on, b, rad)
    }
    /// Фон экрана запуска
    pub(super) fn launch_back(&self, g: &mut G, k: f32) {
        let f = g.full();
        let low = |g: &mut G, c: u32| g.grad(r(f.x, 500., f.w, f.y + f.h - 500.), 0., (0., 500.), (0., 1080.), &[(0., C(c, 0.)), (1., C(c, 0.9 * k))]);
        match self.style() {
            Deck => g.rect(f, 0., if self.pal().light { C(0xebebed, 0.94 * k) } else { C(0x2b2c30, 0.94 * k) }),
            Xbox => {
                g.rect(f, 0., C(0x0a0f0a, 0.86 * k));
                g.radial(f, W / 2., 460., 900., &[(0., C(0x3f9a1c, 0.42 * k)), (1., C(0x3f9a1c, 0.))]);
                low(g, 0x050805)
            }
            Two => g.rect(f, 0., BLACK.a(0.9 * k)),
            Three => {
                g.rect(f, 0., C(0x02060d, 0.5 * k));
                low(g, 0x02060d)
            }
            _ => {
                g.rect(f, 0., C(0x05070c, 0.62 * k));
                low(g, 0x05070c)
            }
        }
    }
    /// Знак ожидания
    pub(super) fn launch_wait(&self, g: &mut G, x: f32, y: f32) {
        let t = self.t;
        match self.style() {
            Deck => {
                let b = r(x - 170., y - 2., 340., 4.);
                let c = if self.pal().light { C(0x3250f0, 1.) } else { C(0x00c3e3, 1.) };
                g.rect(b, 2., self.pal().fg.a(0.18));
                let q = (t * 0.7).rem_euclid(1.) * 460. - 120.;
                let (l, e) = (q.max(0.), (q + 120.).min(b.w));
                g.rect(r(b.x + l, b.y, (e - l).max(0.), b.h), 2., c)
            }
            Xbox => {
                let a = t * 0.5;
                for (n, q) in [30., 22., 14.].into_iter().enumerate() {
                    let a = (if n == 1 { -a } else { a * 1.2 } + n as f32 * 0.3).rem_euclid(1.);
                    g.arc(x, y, q, 4., a, a + 0.34, C([0x8fd41f, 0x6cc22c, 0x3f9a1c][n], 1.))
                }
            }
            Two => ps2::orbs(g, x, y, 34., self.drift + t, 1.),
            Three => {
                g.arc(x, y, 24., 3., 0., 1., WHITE.a(0.18));
                g.arc(x, y, 24., 3., (t * 0.65).fract(), (t * 0.65).fract() + 0.22, WHITE)
            }
            // бегущие точки
            _ => for n in 0..8 {
                let a = n as f32 * std::f32::consts::TAU / 8.;
                let on = 1. - ((t * 1.25 - n as f32 / 8.).rem_euclid(1.));
                g.dot(x + a.sin() * 24., y - a.cos() * 24., 4.5, WHITE.a(0.15 + 0.85 * on * on))
            },
        }
    }
}
