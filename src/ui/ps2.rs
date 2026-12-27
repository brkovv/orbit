//! Вид PlayStation 2: огоньки в темноте, обозреватель с картами памяти и настройки среди кристаллов.
use super::{case::Pose, *};
use std::f32::consts::PI;

pub const BLUE: C = C(0x78c8f4, 1.);
pub const GOLD: C = C(0xe8dc4a, 1.);
pub const PALE: C = C(0xd4d6d8, 1.);
const GREY: C = C(0x7c7f84, 1.);
pub const ROOT: usize = 0;
pub const CARDS: usize = 1;
pub const ICONS: usize = 2;
pub const SAVE: usize = 3;
pub const SETUP: usize = 4;
pub const ABOUT: usize = 5;
pub(super) const COLS: usize = 5;
const SHELF: [(&str, char, u32); 4] = [("Игры", '\u{E7FC}', 0x20242c), ("Программы", '\u{E74C}', 0x1c3a6e), ("Избранное", '\u{E734}', 0x6e5a1c), ("Библиотека", '\u{E8F1}', 0x5a1f28)];

#[derive(Default)]
pub struct Two {
    pub stage: usize,
    pub at: [usize; 6],
    /// Когда открылся этот экран: он проступает из темноты
    pub since: f32,
    pub turn: Spring,
    pub rows: Spring,
    /// Насколько открыта крышка коробки
    pub lid: Spring,
}
type V3 = [f32; 3];
fn spin(p: V3, a: f32, b: f32, c: f32) -> V3 {
    let (s, k) = a.sin_cos();
    let p = [p[0], p[1] * k - p[2] * s, p[1] * s + p[2] * k];
    let (s, k) = b.sin_cos();
    let p = [p[0] * k + p[2] * s, p[1], -p[0] * s + p[2] * k];
    let (s, k) = c.sin_cos();
    [p[0] * k - p[1] * s, p[0] * s + p[1] * k, p[2]]
}
fn flat(p: V3, x: f32, y: f32) -> (f32, f32) {
    let k = 1100. / (1100. + p[2]);
    (x + p[0] * k, y + p[1] * k)
}
/// Стеклянное тело: дальние грани рисуются первыми и просвечивают
fn glass(g: &G, v: &[V3], faces: &[Vec<usize>], x: f32, y: f32, c: C, a: f32) {
    let mut f: Vec<(f32, &Vec<usize>)> = faces.iter().map(|f| (f.iter().map(|i| v[*i][2]).sum::<f32>() / f.len() as f32, f)).collect();
    f.sort_by(|p, q| q.0.total_cmp(&p.0));
    let half = f.len() / 2;
    for (n, (_, f)) in f.into_iter().enumerate() {
        let p: Vec<(f32, f32)> = f.iter().map(|i| flat(v[*i], x, y)).collect();
        // свет падает сверху слева
        let (u, w) = (v[f[0]], v[f[1]]);
        let q = v[f[2]];
        let (e, h) = ([w[0] - u[0], w[1] - u[1], w[2] - u[2]], [q[0] - w[0], q[1] - w[1], q[2] - w[2]]);
        let m = [e[1] * h[2] - e[2] * h[1], e[2] * h[0] - e[0] * h[2], e[0] * h[1] - e[1] * h[0]];
        let l = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt().max(0.001);
        let lit = ((m[0] * 0.4 + m[1] * 0.75 + m[2] * 0.5) / l).abs();
        let near = n >= half;
        let (hi, lo) = (c.mix(WHITE, 0.25 + 0.6 * lit), c.mix(BLACK, 0.35 - 0.3 * lit));
        g.poly_grad(&p, p[0], p[p.len() / 2], &[(0., hi.a(a * if near { 0.5 } else { 0.32 })), (1., lo.a(a * if near { 0.3 } else { 0.42 }))]);
        let mut e = p.clone();
        e.push(p[0]);
        g.line(&e, if near { 1.8 } else { 1. }, c.mix(WHITE, 0.75).a(a * if near { 0.62 } else { 0.2 }))
    }
}
fn cube(g: &G, x: f32, y: f32, s: f32, t: f32, c: C, a: f32) {
    let v: Vec<V3> = (0..8).map(|n| spin([if n & 1 > 0 { s } else { -s }, if n & 2 > 0 { s * 0.78 } else { -s * 0.78 }, if n & 4 > 0 { s } else { -s }], 0.5 + 0.35 * (t * 0.9).sin(), t * 0.55, 0.22 * (t * 0.6).cos())).collect();
    let f: Vec<Vec<usize>> = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]].iter().map(|f| f.to_vec()).collect();
    glass(g, &v, &f, x, y, c, a)
}
/// Надпись широким шрифтом с тёмной тенью
pub fn say(g: &mut G, s: &str, x: f32, y: f32, size: f32, c: C, al: Al) -> f32 {
    g.stretch(s, x + 2.5, y + 3., size, 550, 1.18, C(0, 0.75), al);
    g.stretch(s, x, y, size, 550, 1.18, c, al)
}
/// То же, но длинная надпись ужимается под ширину
fn fit(g: &mut G, s: &str, x: f32, y: f32, size: f32, c: C, al: Al, room: f32) {
    let w = g.width(s, size, 550) * 1.18;
    say(g, s, x, y, if w > room { (size * room / w).max(15.) } else { size }, c, al);
}
/// Огоньки бегут по кольцу, само кольцо медленно поворачивается
pub fn orbs(g: &G, x: f32, y: f32, q: f32, t: f32, a: f32) {
    let at = |k: f32| {
        let u = t * 1.9 - k * 0.36;
        spin([u.cos() * q, u.sin() * q, 0.], 0.75 * (t * 0.37).sin(), 1.15 * (t * 0.29 + 1.).sin(), 0.)
    };
    // светящийся след
    let p: Vec<(f32, f32)> = (0..40).map(|n| flat(at(n as f32 * 0.24), x, y)).collect();
    for (n, w) in p.windows(2).enumerate() {
        g.line(w, 7., C(0x1e5fa8, 0.13 * a * (1. - n as f32 / 40.)))
    }
    for n in 0..8 {
        let v = at(n as f32);
        let p = flat(v, x, y);
        let near = 1. - 0.35 * (v[2] / q + 1.) / 2.;
        let s = q * 0.3 * near;
        g.radial(r(p.0 - s, p.1 - s, s * 2., s * 2.), p.0, p.1, s, &[(0., C(0x9fe0ff, 0.95 * a)), (0.3, C(0x4aa8e8, 0.45 * a * near)), (1., C(0x1c5fae, 0.))]);
        g.dot(p.0, p.1, q * 0.055 * near, C(0xeafaff, a))
    }
}
/// Двенадцать кристаллов стоят как часы на циферблате, горит тот, что показывает час
pub fn crystals(g: &G, x: f32, y: f32, k: f32, t: f32, a: f32) {
    let now = clock();
    let (h, m) = now.split_once(':').map_or((0., 0.), |x| (x.0.parse::<f32>().unwrap_or(0.), x.1.parse::<f32>().unwrap_or(0.)));
    let hour = (h + m / 60.) % 12.;
    let (ax, ay) = (0.34 * (t * 0.23).sin(), 0.62 * (t * 0.17).sin());
    let hue = C(0x5a3fd0, 1.).mix(C(0x2f7fd8, 1.), 0.5 + 0.5 * (t * 0.11).sin()).mix(C(0x1f9aa0, 1.), (0.5 + 0.5 * (t * 0.073).sin()).powi(3));
    let faces: Vec<Vec<usize>> = (0..6).map(|i| vec![i, (i + 1) % 6, 6 + (i + 1) % 6, 6 + i]).chain([(0..6).collect(), (6..12).collect()]).collect();
    let mut all: Vec<(f32, usize, Vec<V3>)> = (0..12)
        .map(|n| {
            let u = n as f32 * PI / 6.;
            let v: Vec<V3> = (0..12)
                .map(|i| {
                    let (s, c) = ((i % 6) as f32 * PI / 3.).sin_cos();
                    // внешний конец толще
                    let w = if i < 6 { 17. } else { 25. };
                    let p = spin([s * w * k, if i < 6 { -165. * k } else { -400. * k }, c * w * k], 0., t * 0.3 + n as f32, u);
                    spin(p, ax, ay, 0.)
                })
                .collect();
            (v.iter().map(|p| p[2]).sum::<f32>(), n, v)
        })
        .collect();
    all.sort_by(|p, q| q.0.total_cmp(&p.0));
    for (_, n, v) in all {
        let on = n == hour as usize;
        // следующий кристалл разгорается к концу часа
        let next = if n == (hour as usize + 1) % 12 { hour.fract().powi(2) * 0.6 } else { 0. };
        let c = if on { C(0xa8ecff, 1.) } else { hue.mix(C(0xa8ecff, 1.), next) };
        if on {
            let p = flat(v[6], x, y);
            g.radial(r(p.0 - 170., p.1 - 170., 340., 340.), p.0, p.1, 170., &[(0., C(0x9fe8ff, 0.4 * a)), (1., C(0x9fe8ff, 0.))])
        }
        glass(g, &v, &faces, x, y, c, a * if on { 1.9 } else { 1. })
    }
}
/// Лиловый туман с темнотой вокруг кристаллов
pub fn fog(g: &mut G, t: f32, a: f32, x0: f32, y0: f32) {
    let f = g.full();
    g.rect(f, 0., C(0x473f63, a));
    for n in 0..7 {
        let h = n as f32 * 1.7;
        let (x, y) = (f.cx() + (h + t * 0.05).sin() * f.w * 0.5, f.cy() + (h * 1.9 - t * 0.04).cos() * f.h * 0.5);
        let q = 420. + 90. * (h + t * 0.1).sin();
        let c = [C(0x6c6192, 1.), C(0x2f2848, 1.)][n % 2];
        g.radial(f, x, y, q, &[(0., c.a(0.5 * a)), (1., c.a(0.))])
    }
    g.radial(f, x0, y0, 640., &[(0., C(0x05040c, 0.96 * a)), (0.42, C(0x0b0818, 0.7 * a)), (1., C(0x0b0818, 0.))])
}
/// Полный оборот, который задерживается обложкой к зрителю и быстро проходит остальное
fn dwell(u: f32) -> f32 {
    u - 0.9 * u.sin()
}
impl Ui {
    pub(super) fn two(&self) -> bool {
        self.p.layout == 5
    }
    pub(super) fn two_ids(&mut self) {
        self.ids = if !matches!(self.w.stage, ICONS | SAVE) {
            vec![]
        } else if self.w.at[CARDS] == 2 {
            (0..self.lib.len()).filter(|i| self.p.favorites.contains(&self.lib[*i].id) && self.p.shelf(&self.lib[*i].id) & HIDDEN == 0).collect()
        } else {
            self.pool(self.w.at[CARDS] == 0)
        };
        if self.w.at[CARDS] == 0 {
            let mut v = std::mem::take(&mut self.ids);
            self.order(&mut v);
            self.ids = v
        }
    }
    pub(super) fn two_go(&mut self, n: usize) {
        self.w.stage = n;
        self.w.since = self.t;
        let keep = self.pos;
        self.two_ids();
        self.pos = if n == ICONS || n == SAVE { keep.min(self.ids.len().saturating_sub(1)) } else { 0 };
        if n == SAVE {
            self.w.at[SAVE] = 0;
            self.w.lid.set(0.)
        }
        if n == ABOUT && self.rig.cpu.is_empty() && !self.preview {
            self.rig = advice::Rig::read()
        }
        self.moved = self.t
    }
    fn two_setup(&self) -> [(&'static str, String, Act); 9] {
        [
            ("Быстрые настройки", format!("Громкость {}%", self.st.level.max(0)), Act::Open(Sheet::Quick)),
            ("Оформление", LAYOUTS[self.p.layout].into(), Act::Open(Sheet::Look)),
            ("Уведомления", skin::SKINS[self.p.skin.min(skin::SKINS.len() - 1)].into(), Act::Open(Sheet::Toasts)),
            ("Экран и звук", if self.st.mute { "Без звука".into() } else { "Мониторы и вывод звука".into() }, Act::Open(Sheet::Output)),
            ("Кнопки", PADS[self.p.pads].into(), Act::Open(Sheet::Keys)),
            ("Достижения", "Уровень, неделя и год".into(), Act::Open(Sheet::Stats)),
            ("Место на диске", "Какие игры занимают больше".into(), Act::Open(Sheet::Disk)),
            ("Система", "Всё остальное".into(), Act::Open(Sheet::System)),
            ("Выключение", "Сон, перезагрузка, рабочий стол".into(), Act::Open(Sheet::Power)),
        ]
    }
    fn two_count(&self) -> usize {
        match self.w.stage {
            ROOT => 2,
            CARDS => SHELF.len(),
            ICONS => self.ids.len(),
            SAVE => 3,
            SETUP => 9,
            _ => 0,
        }
    }
    fn two_at(&self) -> usize {
        if self.w.stage == ICONS { self.pos } else { self.w.at[self.w.stage] }
    }
    fn two_set(&mut self, n: usize) {
        if n == self.two_at() {
            return;
        }
        if self.w.stage == ICONS {
            self.pos = n
        } else {
            self.w.at[self.w.stage] = n
        }
        self.moved = self.t;
        self.sound(0)
    }
    pub(super) fn two_nav(&mut self, x: i32, y: i32) {
        let n = self.two_count() as i32;
        if n == 0 {
            return;
        }
        let at = self.two_at() as i32;
        let to = match self.w.stage {
            CARDS => at + x,
            ICONS => {
                let c = COLS as i32;
                // из неполной последней строки не выпадаем
                if y > 0 && at + c >= n && at / c < (n - 1) / c {
                    n - 1
                } else if y < 0 && at < c || y > 0 && at + c >= n {
                    at
                } else {
                    at + x + y * c
                }
            }
            _ => at + y,
        };
        self.two_set(to.clamp(0, n - 1) as usize)
    }
    pub(super) fn two_ok(&mut self) {
        let at = self.two_at();
        match self.w.stage {
            ROOT => {
                self.two_go(if at == 0 { CARDS } else { SETUP });
                self.sound(1)
            }
            CARDS if at == 3 => self.act(Act::Open(Sheet::Library), 1),
            CARDS => {
                self.pos = 0;
                self.w.rows.set(0.);
                self.two_go(ICONS);
                self.sound(1)
            }
            ICONS if self.cur().is_some() => {
                self.two_go(SAVE);
                self.sound(1)
            }
            SAVE => {
                if let Some(i) = self.cur() {
                    let act = match at {
                        0 => Act::Launch(i),
                        1 if self.lib[i].game => Act::Game(i),
                        1 => Act::Star(i),
                        _ => Act::Open(Sheet::More(i)),
                    };
                    self.act(act, 1)
                }
            }
            SETUP => {
                let a = self.two_setup()[at].2.clone();
                self.act(a, 1)
            }
            _ => {}
        }
    }
    pub(super) fn two_back(&mut self) {
        let to = match self.w.stage {
            ROOT => return,
            ICONS => CARDS,
            SAVE => ICONS,
            _ => ROOT,
        };
        self.two_go(to);
        self.sound(2)
    }
    pub(super) fn two_spot(&mut self, n: usize) {
        if n == self.two_at() || self.w.stage == ROOT {
            self.w.at[ROOT] = if self.w.stage == ROOT { n } else { self.w.at[ROOT] };
            self.two_ok()
        } else {
            self.two_set(n)
        }
    }
    pub(super) fn two_button(&mut self, hit: u16, d: i32) {
        if d != 0 && self.w.stage == ICONS {
            let n = (self.w.at[CARDS] as i32 + d).rem_euclid(3) as usize;
            self.w.at[CARDS] = n;
            self.pos = 0;
            self.w.rows.set(0.);
            self.two_go(ICONS);
            self.sound(0)
        } else if hit & 32768 != 0 {
            match (self.w.stage, self.cur()) {
                (ROOT, _) => {
                    self.two_go(ABOUT);
                    self.sound(1)
                }
                (_, Some(i)) => self.open(Sheet::More(i)),
                _ => {}
            }
        } else if hit & 16384 != 0 {
            match self.cur() {
                Some(i) if self.lib[i].game => self.act(Act::Game(i), 1),
                None => self.act(Act::Desktop, 1),
                _ => {}
            }
        } else if hit & 16 != 0 {
            self.open(Sheet::Search)
        } else if hit & 64 != 0 {
            self.open(Sheet::Library)
        }
    }
    pub(super) fn two_step(&mut self, dt: f32) -> bool {
        self.w.turn.to = self.w.at[SETUP] as f32;
        let row = (self.pos / COLS) as f32;
        self.w.rows.to = self.w.rows.to.clamp((row - 2.).max(0.), row);
        let m = self.w.turn.step(dt, 120., 0.9);
        let u = self.t - self.w.since;
        self.w.lid.to = (self.w.stage == SAVE && self.w.at[SAVE] == 0 && u > 1.) as usize as f32;
        if self.preview {
            let to = self.w.lid.to;
            self.w.lid.set(to)
        }
        let m = self.w.lid.step(dt, 60., 0.85) || m;
        self.w.rows.step(dt, 170., 1.) || m || self.t - self.w.since < 0.8
    }
    /// Фон зависит от экрана: темнота, серый свет, радуга или лиловый туман
    pub(super) fn two_wall(&self, g: &mut G) {
        let f = g.full();
        g.rect(f, 0., BLACK);
        let a = if self.preview { 1. } else { ease((self.t - self.w.since - 0.15) / 0.55) };
        match self.w.stage {
            CARDS | ICONS => {
                g.grad(f, 0., (f.x, f.y), (f.x + f.w, f.y + f.h * 0.9), &[(0., C(0x9b9c9d, a)), (0.45, C(0x7c7c77, a)), (1., C(0x36352c, a))]);
                g.radial(f, f.x + f.w * 0.3, f.y + f.h * 0.45, f.w * 0.5, &[(0., WHITE.a(0.13 * a)), (1., WHITE.a(0.))])
            }
            SAVE => {
                // четыре угла разного цвета медленно меняются местами
                let s = 0.06 * (self.drift * 0.4).sin();
                g.grad(f, 0., (f.x, 0.), (f.x + f.w, 0.), &[(0., C(0xd8230f, a)), (0.55 + s, C(0xe0368a, a)), (1., C(0xc42ad8, a))]);
                for (x, y, q, c) in [(0.5, 1.25, 0.62, 0x6cb45a), (0., 1.05, 0.62, 0xe0b010), (1., 1.05, 0.6, 0x10b8d8)] {
                    let c = C(c, 1.);
                    g.radial(f, f.x + f.w * x, f.y + f.h * y, f.w * (q + s), &[(0., c.a(a)), (0.4, c.a(0.85 * a)), (0.75, c.a(0.3 * a)), (1., c.a(0.))])
                }
            }
            SETUP => {
                fog(g, self.drift, a, 800., 540.);
            }
            _ => {}
        }
    }
    fn two_keys(&mut self, g: &mut G, v: &[(&str, &str, f32)], a: f32) {
        for (k, s, x) in v {
            g.push(1., 0., 0., 0., 0., a);
            let w = self.key(g, k, *x, 1000.);
            say(g, s, x + w + 12., 1000., 25., PALE, Al::L);
            g.pop()
        }
    }
    pub(super) fn draw_two(&mut self, g: &mut G) {
        let live = self.stack.is_empty() && self.closing.is_none();
        let t = self.t;
        let a = if self.preview { 1. } else { ease((t - self.w.since - 0.25) / 0.5) };
        let at = self.two_at();
        let label = move |on: bool| if on { BLUE.a(a) } else { GREY.a(a) };
        match self.w.stage {
            ROOT => {
                orbs(g, 850., 500., 150., self.drift, 1.);
                for (n, s) in ["Обозреватель", "Настройки системы"].into_iter().enumerate() {
                    let y = 500. + n as f32 * 72.;
                    let w = say(g, s, 1240., y, 50., label(n == at), Al::M);
                    if live {
                        let b = r(1240. - w / 2. - 24., y - 34., w + 48., 68.);
                        self.hit_as(b, Act::Spot(n), b, 4.)
                    }
                }
                if live {
                    self.two_keys(g, &[("A", "Ввод", 640.), ("Y", "Версия", 1440.)], a)
                }
            }
            CARDS => {
                g.push(1., 0., 0., 0., 0., a);
                say(g, "Обозреватель", 110., 90., 40., PALE, Al::L);
                say(g, SHELF[at].0, 1810., 90., 40., GOLD, Al::R);
                let many = match at {
                    2 => self.p.favorites.len(),
                    3 => self.lib.iter().filter(|e| e.game).count(),
                    n => self.pool(n == 0).len(),
                };
                say(g, &format!("Всего: {many}"), 1810., 140., 26., PALE, Al::R);
                for (n, (name, c, hue)) in SHELF.into_iter().enumerate() {
                    let on = n == at;
                    let (x, y) = (450. + n as f32 * 340., 530. + if on { 12. * (self.drift * 2.2).sin() } else { 0. });
                    if on {
                        g.radial(r(x - 260., y - 260., 520., 520.), x, y, 260., &[(0., WHITE.a(0.95)), (0.35, WHITE.a(0.5)), (1., WHITE.a(0.))])
                    }
                    let k = if on { 1.12 } else { 0.92 };
                    // карта памяти: корпус, скосы и наклейка
                    let b = r(x - 84. * k, y - 112. * k, 168. * k, 224. * k);
                    let c0 = C(hue, 1.);
                    g.shadow(b.dy(16.), 10., 26., BLACK.a(0.5));
                    g.grad(b, 10. * k, (b.x, b.y), (b.x + b.w, b.y + b.h), &[(0., c0.mix(WHITE, 0.4)), (0.18, c0.mix(WHITE, 0.08)), (1., c0.mix(BLACK, 0.55))]);
                    g.stroke(b.grow(-1.), 9. * k, 2., WHITE.a(0.22));
                    let q = r(b.x + 18. * k, b.y + 54. * k, b.w - 36. * k, 118. * k);
                    g.rect(q, 5., BLACK.a(0.42));
                    g.glyph(c, q.cx(), q.cy(), 60. * k, WHITE.a(0.92));
                    for m in 0..5 {
                        g.rect(r(b.x + (36. + m as f32 * 20.) * k, b.y + b.h - 34. * k, 12. * k, 22. * k), 1., C(0xb99a4a, 0.75))
                    }
                    say(g, name, x, 730., 28., if on { BLUE } else { PALE.a(0.75) }, Al::M);
                    if live {
                        let b = r(x - 150., 380., 300., 390.);
                        self.hit_as(b, Act::Spot(n), b, 6.)
                    }
                }
                g.pop();
                if live {
                    self.two_keys(g, &[("A", "Ввод", 640.), ("B", "Назад", 960.), ("menu", "Поиск", 1440.)], a)
                }
            }
            ICONS => self.draw_icons(g, a, live),
            SAVE => self.draw_save(g, a, live, at),
            SETUP => {
                crystals(g, 800., 540., 1., self.drift, a);
                orbs(g, 800., 540., 96., self.drift, 0.8 * a);
                let v = self.two_setup();
                for (n, _) in v.iter().enumerate().rev() {
                    let d = n as f32 - self.w.turn.v;
                    let (s, c) = (PI + d * 0.6).sin_cos();
                    let (x, y) = (640. + 390. * c, 540. - 360. * s);
                    let near = (1. - d.abs()).clamp(0., 1.);
                    let far = (3.4 - d.abs()).clamp(0., 1.);
                    if far > 0. {
                        cube(g, x + 330. * near, y, mix(48., 66., near), self.drift + n as f32 * 1.3, C(0xb8b2cc, 1.).mix(C(0x35b4f4, 1.), near), a * far);
                        if live {
                            self.hit_as(r(x + 330. * near - 70., y - 70., 140., 140.), Act::Spot(n), r(x - 70., y - 70., 140., 140.), 0.)
                        }
                    }
                }
                g.push(1., 0., 0., 0., 0., a);
                let (y, m, d, hh, mm, ss) = stamp();
                say(g, &format!("{d:02}/{m:02}/{y}"), 110., 90., 36., PALE, Al::L);
                say(g, &format!("{hh:02}:{mm:02}:{ss:02}"), 1810., 90., 36., PALE, Al::R);
                let k = if self.preview { 1. } else { ease((t - self.moved) / 0.3) };
                say(g, "Настройки системы", 1330., 440., 46., GOLD, Al::M);
                fit(g, v[at].0, 1330., 540., 46., BLUE.a(k), Al::M, 820.);
                fit(g, &v[at].1, 1330., 616., 34., PALE.a(k), Al::M, 820.);
                for (s, on) in [(-1., at > 0), (1., at + 1 < v.len())] {
                    let y = 540. + s * 19.;
                    g.poly(&[(1770., y), (1802., y), (1786., y + s * 17.)], if on { PALE } else { GREY.a(0.4) })
                }
                g.pop();
                if live {
                    let b = r(920., 490., 820., 170.);
                    self.hit_as(b, Act::Spot(at), b, 6.);
                    self.two_keys(g, &[("A", "Ввод", 640.), ("B", "Назад", 960.), ("X", "Рабочий стол", 1400.)], a)
                }
            }
            _ => {
                orbs(g, 560., 500., 150., self.drift, 1.);
                g.push(1., 0., 0., 0., 0., a);
                say(g, "Сведения о версии", 1240., 260., 44., GOLD, Al::M);
                let or = |s: &str| if s.is_empty() { "—".to_string() } else { s.to_string() };
                let (games, apps) = (self.pool(true).len(), self.pool(false).len());
                for (n, (k, v)) in [
                    ("Orbit", crate::update::NOW.to_string()),
                    ("Процессор", or(&self.rig.cpu)),
                    ("Видеокарта", or(&self.rig.gpu)),
                    ("Память", format!("{:.1} ГБ занято", self.st.used)),
                    ("Игры", games.to_string()),
                    ("Программы", apps.to_string()),
                ]
                .into_iter()
                .enumerate()
                {
                    let y = 370. + n as f32 * 64.;
                    say(g, k, 860., y, 32., GREY, Al::L);
                    fit(g, &v, 1160., y, 32., PALE, Al::L, 650.)
                }
                g.pop();
                if live {
                    self.two_keys(g, &[("B", "Назад", 860.)], a)
                }
            }
        }
    }
    fn draw_icons(&mut self, g: &mut G, a: f32, live: bool) {
        let t = self.t;
        g.push(1., 0., 0., 0., 0., a);
        let kind = self.w.at[CARDS].min(2);
        say(g, SHELF[kind].0, 110., 86., 40., PALE, Al::L);
        say(g, &format!("Всего: {}", self.ids.len()), 110., 132., 24., PALE, Al::L);
        if let Some(i) = self.cur() {
            let s = self.lib[i].name.clone();
            fit(g, &s, 1810., 90., 40., GOLD, Al::R, 1150.)
        } else {
            say(g, "Здесь пока пусто", W / 2., 520., 40., PALE, Al::M);
        }
        let all = r(0., 176., 1920., 770.);
        g.clip(r(-2000., all.y, 6000., all.h));
        let mut v: Vec<usize> = (0..self.ids.len()).collect();
        if let Some(n) = v.iter().position(|n| *n == self.pos) {
            // выбранный значок лежит поверх света, остальные под ним
            let n = v.remove(n);
            v.push(n)
        }
        for n in v {
            let (x, y) = (400. + (n % COLS) as f32 * 280., 310. + ((n / COLS) as f32 - self.w.rows.v) * 250.);
            if !(20. ..1100.).contains(&y) {
                continue;
            }
            let on = n == self.pos;
            let up = if on { 14. * (self.drift * 2.4).sin().abs() } else { 0. };
            if on {
                g.radial(r(x - 200., y - 160., 400., 400.), x, y + 40., 176., &[(0., WHITE.a(1.)), (0.35, WHITE.a(0.6)), (0.7, WHITE.a(0.16)), (1., WHITE.a(0.))])
            }
            // тень на полу
            g.shadow(r(x - 58., y + 100., 116., 10.), 5., 16., BLACK.a(0.4));
            let turn = if on { dwell((t - self.moved) * 1.5) } else { -0.4 + 0.3 * (self.drift * 0.8 + n as f32 * 1.1).sin() };
            self.boxed(g, self.ids[n], Pose { x, y: y - up, h: if on { 208. } else { 178. }, yaw: turn, tilt: 0.09, open: 0. });
            if live && y > 200. && y < 940. {
                let b = r(x - 125., y - 112., 250., 226.);
                self.hit_as(b, Act::Spot(n), b, 6.)
            }
        }
        g.unclip();
        // стрелки: выше и ниже ещё есть строки
        let rows = self.ids.len().div_ceil(COLS) as f32;
        for (on, y, s) in [(self.w.rows.to > 0.5, 184., -1.), (self.w.rows.to + 3. < rows, 944., 1.)] {
            if on {
                let y = y + 4. * (self.drift * 4.).sin() * s;
                g.poly(&[(W / 2. - 20., y), (W / 2. + 20., y), (W / 2., y + 20. * s)], C(0x3a7bff, 1.))
            }
        }
        g.pop();
        if live {
            self.two_keys(g, &[("A", "Ввод", 560.), ("B", "Назад", 780.), ("LB", "", 1010.), ("RB", "Карта", 1072.), ("Y", "Параметры", 1440.)], a)
        }
    }
    fn draw_save(&mut self, g: &mut G, a: f32, live: bool, at: usize) {
        let Some(i) = self.cur() else { return };
        let e = self.lib[i].clone();
        g.push(1., 0., 0., 0., 0., a);
        let (x, h) = (560., 540.);
        // коробка прилетает, делает оборот и приоткрывается, пока выбрано «Играть»
        let u = if self.preview { 9. } else { self.t - self.w.since };
        let fly = ease(u / 0.9);
        let sway = 0.13 * (self.drift * 0.7).sin();
        let open = self.w.lid.v.max(0.);
        let yaw = (1. - fly) * -2. * std::f32::consts::PI + sway - mix(0.42, 0.3, open);
        // мягкая тень на полу
        for k in 0..9 {
            let q = 70. + 15. * k as f32;
            g.shadow(r(x - q, 806., 2. * q + 60. * open, 4.), 2., 40., BLACK.a(0.075 * fly))
        }
        self.boxed(g, i, Pose { x: x + 40. * open, y: 480. + 10. * (self.drift * 0.9).sin(), h: h * mix(0.55, 1., fly), yaw, tilt: 0.06, open: open * 1.3 });
        let c = 1300.;
        say(g, &format!("Orbit / {}", e.source), c, 236., 34., PALE, Al::M);
        fit(g, &e.name, c, 306., 50., GOLD, Al::M, 960.);
        let mut y = 368.;
        let mut say2 = vec![];
        if e.last > 0 {
            say2.push(format!("Последний запуск: {}", date(e.last)))
        }
        if e.app > 0 || e.emu.is_some() {
            say2.push(hours(e.minutes));
            let inf = self.info_of(i);
            if !inf.ach.is_empty() {
                say2.push(format!("Достижения: {} из {}", inf.done(), inf.ach.len()))
            }
        }
        for s in say2 {
            say(g, &s, c, y, 27., PALE, Al::M);
            y += 42.
        }
        let star = self.p.favorites.contains(&e.id);
        let v = ["Играть", if e.game { "Об игре" } else if star { "Убрать из избранного" } else { "В избранное" }, "Меню"];
        for (n, s) in v.into_iter().enumerate() {
            let s = if n == 0 && !e.game { "Открыть" } else { s };
            let y = 590. + n as f32 * 76.;
            let w = say(g, s, c, y, 48., if n == at { C(0x8fdcff, 1.) } else { C(0x4a4d52, 0.95) }, Al::M);
            if live {
                let b = r(c - w / 2. - 26., y - 36., w + 52., 72.);
                self.hit_as(b, Act::Spot(n), b, 6.)
            }
        }
        g.pop();
        if live {
            self.two_keys(g, &[("A", "Ввод", 640.), ("B", "Назад", 900.)], a)
        }
    }
}
fn stamp() -> (u16, u16, u16, u16, u16, u16) {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    (t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walk_through_all_screens() {
        let e = |n: usize, game| Entry { id: format!("e{n}"), name: format!("e{n}"), game, ..Default::default() };
        let mut u = Ui::new(Prefs { layout: 5, ..Default::default() }, (0..17).map(|n| e(n, n < 13)).collect());
        u.show = (2, 0., 0., false);
        assert_eq!((u.w.stage, u.cur()), (ROOT, None));
        u.ok();
        assert_eq!(u.w.stage, CARDS);
        u.ok();
        assert_eq!((u.w.stage, u.ids.len()), (ICONS, 13));
        // вниз до последней неполной строки и обратно наверх
        for _ in 0..3 {
            u.nav(1, 0)
        }
        for _ in 0..5 {
            u.nav(0, 1)
        }
        assert_eq!(u.pos, 12);
        for _ in 0..5 {
            u.nav(0, -1)
        }
        assert!(u.pos < COLS);
        u.ok();
        assert_eq!(u.w.stage, SAVE);
        let was = u.pos;
        for s in [ICONS, CARDS, ROOT, ROOT] {
            u.back();
            assert_eq!(u.w.stage, s)
        }
        u.nav(0, 1);
        u.ok();
        assert_eq!(u.w.stage, SETUP);
        for _ in 0..20 {
            u.nav(0, 1)
        }
        assert_eq!(u.w.at[SETUP], u.two_setup().len() - 1);
        assert!(was < COLS);
        // пустая библиотека
        let mut u = Ui::new(Prefs { layout: 5, ..Default::default() }, vec![]);
        u.show = (2, 0., 0., false);
        for _ in 0..4 {
            u.ok();
            u.nav(0, 1);
            u.nav(1, 0)
        }
        assert_eq!(u.w.stage, ICONS);
        // угол поворота не уводит точку за экран
        let p = spin([100., 0., 0.], 2. * PI, PI, 0.);
        assert!((p[0] + 100.).abs() < 0.01)
    }
}
