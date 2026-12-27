//! Коробка от диска для вида PlayStation 2: чёрный пластик, обложка под плёнкой, внутри диск.
//! Обложка, корешок и оборот нарисованы на настоящих гранях, поэтому поворачиваются вместе с коробкой.
use super::{ps2::{COLS, ICONS, SAVE}, *};
use std::f32::consts::PI;

type V3 = [f32; 3];
/// Половина ширины, высоты и толщины при высоте 1: 135 × 190 × 14 мм
const X: f32 = 0.355;
const Y: f32 = 0.5;
const Z: f32 = 0.039;
/// Бумага чуть меньше пластика
const LIP: f32 = 0.015;
const PLASTIC: C = C(0x15161a, 1.);
/// Высота картинок: для сетки и для крупной коробки
const SMALL: f32 = 380.;
const LARGE: f32 = 1000.;

/// Нарисованная бумага одной игры
pub struct Paper {
    front: ID2D1Bitmap1,
    back: ID2D1Bitmap1,
    spine: ID2D1Bitmap1,
    disc: Option<ID2D1Bitmap1>,
    /// Последний показ: давно не видимые выбрасываются
    seen: f32,
    /// Была ли уже готова обложка и сведения
    full: (bool, bool),
}
/// Положение коробки: центр, высота, поворот, наклон, насколько открыта крышка
#[derive(Clone, Copy)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub h: f32,
    pub yaw: f32,
    pub tilt: f32,
    pub open: f32,
}
struct Cam(Pose);
impl Cam {
    fn turn(&self, p: V3) -> V3 {
        let (s, c) = self.0.yaw.sin_cos();
        let p = [p[0] * c + p[2] * s, p[1], p[2] * c - p[0] * s];
        let (s, c) = self.0.tilt.sin_cos();
        [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c]
    }
    fn at(&self, p: V3) -> (f32, f32) {
        let p = self.turn(p);
        let k = 3.4 / (3.4 + p[2]);
        (self.0.x + p[0] * k * self.0.h, self.0.y + p[1] * k * self.0.h)
    }
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: V3) -> V3 {
    let n = dot(a, a).sqrt().max(1e-6);
    [a[0] / n, a[1] / n, a[2] / n]
}
/// Видна ли грань: углы на экране идут по часовой стрелке
fn faces(q: &[(f32, f32)]) -> bool {
    let mut s = 0.;
    for (n, a) in q.iter().enumerate() {
        let b = q[(n + 1) % q.len()];
        s += a.0 * b.1 - b.0 * a.1
    }
    s > 0.
}
/// Точка на грани: доли от левого верхнего угла
fn on(q: &[V3; 4], u: f32, v: f32) -> V3 {
    let m = |a: V3, b: V3, k: f32| [mix(a[0], b[0], k), mix(a[1], b[1], k), mix(a[2], b[2], k)];
    m(m(q[0], q[1], u), m(q[3], q[2], u), v)
}
fn inset(q: &[V3; 4], u: f32, v: f32) -> [V3; 4] {
    [on(q, u, v), on(q, 1. - u, v), on(q, 1. - u, 1. - v), on(q, u, 1. - v)]
}
/// Свет сверху слева и немного спереди
fn light(q: &[V3; 4], cam: &Cam) -> f32 {
    let w = q.map(|p| cam.turn(p));
    let n = unit(cross(sub(w[1], w[0]), sub(w[3], w[0])));
    // лицевая сторона смотрит к зрителю, в сторону отрицательного z
    (dot(n, unit([0.35, 0.5, 0.8])).abs() * 0.75 + 0.25).clamp(0., 1.)
}
/// Пластиковая грань. Углы напротив корешка чуть скруглены, как у настоящей коробки:
/// cut > 0 — у лица справа, cut < 0 — у оборота слева.
fn plastic(g: &G, cam: &Cam, q: [V3; 4], c: C, cut: f32) -> bool {
    let e = q.map(|p| cam.at(p));
    if !faces(&e) {
        return false;
    }
    let k = light(&q, cam);
    let p: Vec<(f32, f32)> = if cut != 0. {
        let (n, m) = (cut.abs(), cut.abs() * 0.7);
        let u = |x: f32| if cut > 0. { x } else { 1. - x };
        [(0., 0.), (1. - n, 0.), (1. - n * 0.3, m * 0.3), (1., m), (1., 1. - m), (1. - n * 0.3, 1. - m * 0.3), (1. - n, 1.), (0., 1.)].iter().map(|v| cam.at(on(&q, u(v.0), v.1))).collect()
    } else {
        e.to_vec()
    };
    let c = c.mix(BLACK, 0.55 * (1. - k));
    g.poly_grad(&p, e[0], e[2], &[(0., c.mix(WHITE, 0.16 * k)), (0.5, c.mix(WHITE, 0.03)), (1., c.mix(BLACK, 0.3))]);
    true
}
/// Бумага под плёнкой: картинка в перспективе, тень по углу к свету и блик, который едет при повороте
fn sleeve(g: &G, cam: &Cam, q: [V3; 4], b: &ID2D1Bitmap1, a: f32, gloss: f32) {
    let e = q.map(|p| cam.at(p));
    if !faces(&e) {
        return;
    }
    g.warp(b, &e, a);
    let k = light(&q, cam);
    g.poly(&e, BLACK.a(0.62 * (1. - k) * a));
    if gloss > 0. {
        let u = (cam.0.yaw.sin() * 1.3 + 0.5).rem_euclid(2.) - 0.3;
        let band = |u: f32| {
            let at = |u: f32, v: f32| cam.at(on(&q, u.clamp(0., 1.), v));
            [at(u + 0.12, 0.), at(u + 0.38, 0.), at(u + 0.16, 1.), at(u - 0.1, 1.)]
        };
        let p = band(u);
        g.poly_grad(&p, e[0], e[3], &[(0., WHITE.a(0.2 * gloss * a)), (1., WHITE.a(0.03 * gloss * a))]);
        let edge = [cam.at(on(&q, 0.0, 0.)), cam.at(on(&q, 1., 0.)), cam.at(on(&q, 1., 0.006)), cam.at(on(&q, 0., 0.006))];
        g.poly(&edge, WHITE.a(0.2 * gloss * a))
    }
}
/// Шесть граней тонкой пластины: лицо, оборот, четыре ребра. lt — где у неё верхний левый передний угол.
fn slab(p: &dyn Fn(f32, f32, f32) -> V3, x: (f32, f32), z: (f32, f32)) -> [[V3; 4]; 6] {
    let ((l, r), (n, f)) = (x, z);
    [
        [p(l, -Y, n), p(r, -Y, n), p(r, Y, n), p(l, Y, n)],
        [p(r, -Y, f), p(l, -Y, f), p(l, Y, f), p(r, Y, f)],
        [p(l, -Y, f), p(l, -Y, n), p(l, Y, n), p(l, Y, f)],
        [p(r, -Y, n), p(r, -Y, f), p(r, Y, f), p(r, Y, n)],
        [p(l, -Y, f), p(r, -Y, f), p(r, -Y, n), p(l, -Y, n)],
        [p(l, Y, n), p(r, Y, n), p(r, Y, f), p(l, Y, f)],
    ]
}
fn round(cam: &Cam, c: V3, q: f32, n: usize) -> Vec<(f32, f32)> {
    (0..n).map(|i| (i as f32 / n as f32 * 2. * PI).sin_cos()).map(|(s, k)| cam.at([c[0] + k * q, c[1] + s * q, c[2]])).collect()
}
/// Коробка целиком. Закрытая — один брусок, открытая — корпус с диском и крышка на петле слева.
pub fn draw(g: &G, b: &Paper, pose: Pose, a: f32) {
    let cam = Cam(pose);
    let still = |x: f32, y: f32, z: f32| [x, y, z];
    let shut = pose.open < 0.01;
    let front = if shut { -Z } else { 0. };
    let body = slab(&still, (-X, X), (front, Z));
    for (n, q) in body.iter().enumerate() {
        // открытый корпус изнутри
        plastic(g, &cam, *q, if n == 0 && !shut { C(0x101116, 1.) } else { PLASTIC }, [0.022, -0.022, 0., 0., 0., 0.][n]);
    }
    // линия, где смыкаются половинки
    for q in [&body[3], &body[4], &body[5]] {
        let e = q.map(|p| cam.at(p));
        if shut && faces(&e) {
            let flat = std::ptr::eq(q, &body[3]);
            let (p, r) = if flat { (on(q, 0.5, 0.02), on(q, 0.5, 0.98)) } else { (on(q, 0.02, 0.5), on(q, 0.98, 0.5)) };
            g.line(&[cam.at(p), cam.at(r)], (pose.h * 0.0035).max(0.8), BLACK.a(0.75 * a))
        }
    }
    sleeve(g, &cam, inset(&body[1], LIP / X / 2., LIP / 2.), &b.back, a, 0.8);
    // корешок принадлежит корпусу целиком, даже когда крышка поднята
    let spine = [[-X, -Y, Z], [-X, -Y, -Z], [-X, Y, -Z], [-X, Y, Z]];
    if !shut {
        plastic(g, &cam, spine, PLASTIC, 0.);
        plastic(g, &cam, [spine[1], spine[0], spine[3], spine[2]].map(|p| [p[0] + 0.006, p[1], p[2]]), C(0x0c0d11, 1.), 0.);
    }
    sleeve(g, &cam, inset(&spine, 0.04, LIP / 2.), &b.spine, a, 0.55);
    if shut {
        return sleeve(g, &cam, inset(&body[0], LIP / X / 2., LIP / 2.), &b.front, a, 1.);
    }
    // посадочное место диска: кольцо, выемки для пальцев, гнездо карты памяти
    let c = [0.012, 0.1, -0.002];
    if faces(&body[0].map(|p| cam.at(p))) {
        let ring = |q: f32, c1: C, c2: C| {
            let p = round(&cam, c, q, 56);
            let (l, t) = (cam.at([c[0] - q, c[1] - q, c[2]]), cam.at([c[0] + q, c[1] + q, c[2]]));
            g.poly_grad(&p, l, t, &[(0., c1), (1., c2)])
        };
        ring(0.335, C(0x34363e, a), C(0x0b0c0f, a));
        ring(0.322, C(0x08090b, a), C(0x23252b, a));
        for k in [0.8f32, 2.35, 3.9, 5.5] {
            let (s, m) = k.sin_cos();
            let p = round(&cam, [c[0] + m * 0.315, c[1] + s * 0.315, c[2]], 0.05, 20);
            g.poly(&p, C(0x24262c, a))
        }
        let slot = |x0: f32, y0: f32, x1: f32, y1: f32, c: C| g.poly(&[[x0, y0, -0.002], [x1, y0, -0.002], [x1, y1, -0.002], [x0, y1, -0.002]].map(|p| cam.at(p)), c);
        slot(-0.135, -0.455, 0.155, -0.27, C(0x25272e, a));
        slot(-0.13, -0.45, 0.15, -0.275, C(0x0c0d10, a));
        for (x, y) in [(-0.13, -0.45), (0.115, -0.45), (-0.13, -0.3), (0.115, -0.3)] {
            slot(x, y, x + 0.035, y + 0.025, C(0x2c2e36, a))
        }
        if let Some(d) = &b.disc {
            let q = 0.304;
            let z = -0.012;
            g.poly(&round(&cam, [c[0] + 0.006, c[1] + 0.01, -0.003], q, 48), BLACK.a(0.55 * a));
            g.warp(d, &[[c[0] - q, c[1] - q, z], [c[0] + q, c[1] - q, z], [c[0] + q, c[1] + q, z], [c[0] - q, c[1] + q, z]].map(|p| cam.at(p)), a);
            // радужный отблеск из середины
            for (n, hue) in [0xff6a7a, 0xffe07a, 0x7affb0, 0x7ab8ff, 0xd07aff].into_iter().enumerate() {
                let u = pose.yaw * 5. + 0.6 + n as f32 * 0.09;
                for u in [u, u + PI] {
                    let at = |q: f32, u: f32| cam.at([c[0] + u.cos() * q, c[1] + u.sin() * q, z]);
                    g.poly(&[at(0.11, u), at(q * 0.985, u - 0.045), at(q * 0.985, u + 0.045)], C(hue, 0.12 * a))
                }
            }
        }
    }
    // крышка поворачивается вокруг переднего края корешка
    let (s, k) = (pose.open).sin_cos();
    let hinge = |x: f32, y: f32, z: f32| {
        let (dx, dz) = (x + X, z + Z);
        [-X + dx * k + dz * s, y, -Z - dx * s + dz * k]
    };
    let lid = slab(&hinge, (-X, X), (-Z, -Z * 0.3));
    for (n, q) in lid.iter().enumerate() {
        plastic(g, &cam, *q, if n == 1 { C(0x101116, 1.) } else { PLASTIC }, [0.022, -0.022, 0., 0., 0., 0.][n]);
    }
    // изнутри крышки две прижимные лапки для буклета
    for y in [-0.36, 0.3] {
        let e = [[X - 0.12, y, -Z * 0.28], [X - 0.03, y, -Z * 0.28], [X - 0.03, y + 0.05, -Z * 0.28], [X - 0.12, y + 0.05, -Z * 0.28]].map(|p| cam.at(hinge(p[0], p[1], p[2])));
        if !faces(&e) {
            g.poly(&e, C(0x2a2c33, a))
        }
    }
    sleeve(g, &cam, inset(&lid[0], LIP / X / 2., LIP / 2.), &b.front, a, 1.)
}

impl Ui {
    /// Готовит бумагу для видимых коробок до начала кадра, не больше двух за раз
    pub(super) fn cases(&mut self, g: &mut G) -> bool {
        // на страницах библиотеки и игры лежат те же коробки
        let shelf = self.in_library();
        let page = self.game.filter(|_| self.two());
        if !self.two() || !(shelf || page.is_some() || matches!(self.w.stage, ICONS | SAVE)) {
            let had = !self.boxes.is_empty() && self.t - self.w.since > 3.;
            if had {
                self.boxes.clear()
            }
            return false;
        }
        let mut want: Vec<(usize, bool)> = vec![];
        if shelf {
            let from = ((self.lscroll.v / 262.).max(0.) as usize).saturating_sub(1) * self.lib_cols();
            let sel = self.stack.last().map_or(0, |s| s.1);
            want.extend(self.lids.get(sel).map(|i| (*i, false)));
            want.extend(self.lids.iter().skip(from).take(self.lib_cols() * 6).map(|i| (*i, false)))
        } else if let Some(i) = page {
            want.push((i, true))
        } else if self.w.stage == SAVE {
            want.extend(self.cur().map(|i| (i, true)))
        } else {
            let from = self.w.rows.v.max(0.) as usize * COLS;
            want.extend(self.cur().map(|i| (i, false)));
            want.extend(self.ids.iter().skip(from.saturating_sub(COLS)).take(COLS * 5).map(|i| (*i, false)))
        }
        want.retain(|w| self.lib[w.0].game);
        let mut made = 0;
        for (i, big) in want {
            let art = if self.lib[i].art.as_os_str().is_empty() {
                let icon = self.lib[i].icon.clone();
                self.pic(&format!("i{i}"), || Src::Icon(icon)).is_some()
            } else {
                self.art(i).is_some()
            };
            let shot = self.hero_src(i).filter(|_| big);
            let shot = shot.is_none_or(|p| self.pic(&format!("c{i}"), || Src::File(p, 900)).is_some());
            let note = big && shot && self.info.contains_key(&self.ikey(i));
            let t = self.t;
            if let Some(b) = self.boxes.get_mut(&(i, big)) {
                b.seen = t;
                if b.full == (art, note) || !art {
                    continue;
                }
            }
            if made >= 2 && !self.preview {
                return true;
            }
            made += 1;
            if let Some(p) = self.paper(g, i, big, (art, note)) {
                self.boxes.insert((i, big), p);
            }
        }
        let t = self.t;
        self.boxes.retain(|_, b| t - b.seen < 6.);
        made > 0
    }
    fn paper(&mut self, g: &mut G, i: usize, big: bool, full: (bool, bool)) -> Option<Paper> {
        let h = if big { LARGE } else { SMALL };
        let e = self.lib[i].clone();
        let art = self.art(i);
        let icon = art.is_none().then(|| self.pic(&format!("i{i}"), || Src::Icon(e.icon.clone()))).flatten();
        let hue = self.pics.get(&format!("a{i}")).or(self.pics.get(&format!("i{i}"))).map_or(C(0x39414f, 1.), |t| C(t.hue, 1.));
        let dark = hue.mix(BLACK, 0.72);
        let w = (h * (X * 2. - LIP * 2.) / (1. - LIP * 2.)).round();
        // лицо
        let front = g.sheet(w, h, |g| {
            let b = r(0., 0., w, h);
            g.grad(b, 0., (0., 0.), (w * 0.4, h), &[(0., hue.mix(BLACK, 0.35)), (1., hue.mix(BLACK, 0.8))]);
            if let Some((t, _)) = &art {
                g.image(&t.b, b, 0., 1.)
            } else {
                let q = w * 0.5;
                if let Some((t, _)) = &icon {
                    g.contain(&t.b, r((w - q) / 2., h * 0.24, q, q), false, 1.);
                }
                g.para(&e.name, w * 0.08, h * 0.66, h * 0.06, 700, WHITE, w * 0.84, 3);
            }
        })?;
        // корешок читается сверху вниз, как на полке
        let sw = (h * Z * 2. * 0.92).round();
        let spine = g.sheet(sw, h, |g| {
            g.grad(r(0., 0., sw, h), 0., (0., 0.), (0., h), &[(0., hue.mix(BLACK, 0.45)), (1., dark)]);
            g.rect(r(0., 0., sw, h * 0.13), 0., C(0x0a0b0e, 1.));
            g.rect(r(0., h * 0.13, sw, h * 0.004), 0., hue.mix(WHITE, 0.45));
            g.on_side(sw / 2., h * 0.065, |g| {
                let size = (sw * 0.3).min(h * 0.11 / g.width(&e.source, 10., 650).max(1.) * 10.);
                g.text(&e.source, 0., 0., size, 650, WHITE.a(0.85), h, Al::M);
            });
            g.on_side(sw / 2., h * 0.16, |g| {
                let size = (sw * 0.46).min(h * 0.78 / g.width(&e.name, 10., 700).max(1.) * 10.);
                g.text(&e.name, 0., 0., size, 700, WHITE, h, Al::L);
            });
            // бумага на сгибах темнее
            g.grad(r(0., 0., sw, h), 0., (0., 0.), (sw, 0.), &[(0., BLACK.a(0.45)), (0.18, BLACK.a(0.)), (0.45, WHITE.a(0.12)), (0.82, BLACK.a(0.)), (1., BLACK.a(0.45))]);
        })?;
        // оборот: кадр игры, название и что уже известно
        let hero = self.pics.get(&format!("c{i}")).map(|t| t.b.clone()).filter(|_| big);
        let inf = self.info.get(&self.ikey(i)).cloned().unwrap_or_default();
        let back = g.sheet(w, h, |g| {
            g.grad(r(0., 0., w, h), 0., (0., 0.), (0., h), &[(0., dark), (1., hue.mix(BLACK, 0.9))]);
            let m = w * 0.07;
            if let Some(b) = hero.as_ref().or(art.as_ref().map(|a| &a.0.b)) {
                g.image(b, r(m, h * 0.06, w - 2. * m, h * 0.34), 0., 1.);
                g.stroke(r(m, h * 0.06, w - 2. * m, h * 0.34), 0., h * 0.003, WHITE.a(0.5));
            }
            let mut size = h * 0.045;
            while g.width(&e.name, size, 700) > w - 2. * m && size > h * 0.02 {
                size *= 0.93
            }
            g.text(&e.name, m, h * 0.46, size, 700, WHITE, w, Al::L);
            let mut s = vec![e.source.clone()];
            if e.minutes > 0 {
                s.push(hours(e.minutes))
            }
            if !inf.ach.is_empty() {
                s.push(format!("Достижения: {} из {}", inf.done(), inf.ach.len()))
            }
            for (n, s) in s.iter().enumerate() {
                g.text(s, m, h * (0.525 + n as f32 * 0.042), h * 0.026, 450, WHITE.a(0.75), w - 2. * m, Al::L);
            }
            // штрихкод
            let b = r(w - m - w * 0.3, h * 0.86, w * 0.3, h * 0.085);
            g.rect(b, 0., WHITE);
            let (mut x, mut k) = (b.x + b.w * 0.07, e.name.bytes().fold(7u32, |a, c| a.wrapping_mul(31).wrapping_add(c as u32)));
            while x < b.x + b.w * 0.92 {
                k = k.wrapping_mul(1103515245).wrapping_add(12345);
                let q = b.w * 0.012 * (1 + (k >> 16) % 3) as f32;
                g.rect(r(x, b.y + b.h * 0.1, q, b.h * 0.8), 0., BLACK);
                x += q + b.w * 0.012 * (1 + (k >> 20) % 2) as f32
            }
        })?;
        let disc = if big {
            let q = 560.;
            g.sheet(q, q, |g| {
                let c = q / 2.;
                let b = r(1., 1., q - 2., q - 2.);
                g.rect(b, c, C(0xc9ccd4, 1.));
                let b = b.grow(-q * 0.012);
                match hero.as_ref().or(art.as_ref().map(|a| &a.0.b)) {
                    Some(t) => g.image(t, b, c, 1.),
                    None => g.grad(b, c, (0., 0.), (q, q), &[(0., hue), (1., dark)]),
                }
                g.grad(b, c, (0., 0.), (0., q), &[(0., BLACK.a(0.45)), (0.35, BLACK.a(0.)), (0.65, BLACK.a(0.)), (1., BLACK.a(0.6))]);
                let mut size = q * 0.075;
                while g.width(&e.name, size, 700) > q * 0.62 && size > 12. {
                    size *= 0.93
                }
                g.text(&e.name, c, q * 0.2, size, 700, WHITE, q, Al::M);
                g.text(&e.source, c, q * 0.85, q * 0.04, 600, WHITE.a(0.85), q, Al::M);
                for (k, col) in [(0.36, C(0xdfe2ea, 0.9)), (0.3, C(0x8a8e99, 1.)), (0.2, C(0xb9bdc8, 1.)), (0.13, C(0x101116, 1.))] {
                    g.dot(c, c, q * k / 2., col)
                }
            })
        } else {
            None
        };
        Some(Paper { front, back, spine, disc, seen: self.t, full })
    }
    /// Коробка игры или значок программы
    pub(super) fn boxed(&mut self, g: &mut G, i: usize, p: Pose) {
        let big = p.h > 260.;
        if !self.lib[i].game {
            let s = p.h * 0.8;
            return self.tile(g, i, r(p.x - s / 2., p.y - s / 2., s, s));
        }
        if let Some(b) = self.boxes.get(&(i, big)).or_else(|| self.boxes.get(&(i, !big))) {
            draw(g, b, p, 1.)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Передняя грань видна спереди и не видна сзади; оборот наоборот
    #[test]
    fn faces_turn_away() {
        let q = slab(&|x, y, z| [x, y, z], (-X, X), (-Z, Z));
        let see = |yaw: f32| {
            let c = Cam(Pose { x: 0., y: 0., h: 100., yaw, tilt: 0., open: 0. });
            q.iter().map(|q| faces(&q.map(|p| c.at(p)))).collect::<Vec<_>>()
        };
        assert_eq!(see(0.)[..2], [true, false]);
        assert_eq!(see(PI)[..2], [false, true]);
        // корешок слева виден, когда левый край ближе к зрителю
        assert_eq!((see(0.8)[2], see(-0.8)[2]), (false, true));
        assert_eq!((see(0.8)[3], see(-0.8)[3]), (true, false));
    }
}
