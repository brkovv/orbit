//! Живые фоны видов: волна, огоньки, туман и полосы света. Ими же пользуется Orbit Play.
use crate::gfx::*;

pub const BLUE: C = C(0x78c8f4, 1.);
pub const GOLD: C = C(0xe8dc4a, 1.);
pub const PALE: C = C(0xd4d6d8, 1.);
pub type V3 = [f32; 3];
pub fn spin(p: V3, a: f32, b: f32, c: f32) -> V3 {
    let (s, k) = a.sin_cos();
    let p = [p[0], p[1] * k - p[2] * s, p[1] * s + p[2] * k];
    let (s, k) = b.sin_cos();
    let p = [p[0] * k + p[2] * s, p[1], -p[0] * s + p[2] * k];
    let (s, k) = c.sin_cos();
    [p[0] * k - p[1] * s, p[0] * s + p[1] * k, p[2]]
}
pub fn flat(p: V3, x: f32, y: f32) -> (f32, f32) {
    let k = 1100. / (1100. + p[2]);
    (x + p[0] * k, y + p[1] * k)
}
/// Надпись широким шрифтом с тёмной тенью
pub fn say(g: &mut G, s: &str, x: f32, y: f32, size: f32, c: C, al: Al) -> f32 {
    g.stretch(s, x + 2.5, y + 3., size, 550, 1.18, C(0, 0.75), al);
    g.stretch(s, x, y, size, 550, 1.18, c, al)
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
/// Волна из полупрозрачных лент и искр
pub fn wave(g: &mut G, t: f32, c: C, deep: bool) {
    wave_back(g, c, deep);
    ribbons(g, t, c)
}
/// Неподвижная часть: переход цвета под лентами
pub fn wave_back(g: &mut G, c: C, deep: bool) {
    let f = g.full();
    let (hi, lo) = (c.mix(WHITE, 0.22), c.mix(BLACK, 0.62));
    g.grad(f, 0., (f.x + f.w * 0.62, f.y), (f.x + f.w * 0.3, f.y + f.h), &[(0., hi), (0.36, c.mix(BLACK, 0.1)), (0.72, lo.mix(C(0x101a66, 1.), if deep { 0.6 } else { 0. })), (1., lo)]);
    g.radial(f, f.x + f.w * 0.72, f.y - 60., 900., &[(0., hi.mix(WHITE, 0.25).a(0.45)), (1., hi.a(0.))]);
}
pub fn ribbons(g: &mut G, t: f32, c: C) {
    let f = g.full();
    let t = t * 0.55;
    let n = 44;
    let y = |k: f32, u: f32| {
        // k — номер ленты от 0 до 1, u — место по ширине
        let mid = f.y + f.h * 0.44;
        let slow = (u * 4.1 + t * 0.55 + k * 0.5).sin() * 62.;
        let long = (u * 2.2 - t * 0.31 + 1.3).sin() * 70.;
        // ленты расходятся и сходятся вдоль волны
        let open = 18. + 58. * (0.5 + 0.5 * (u * 3.4 - t * 0.42).sin()).powi(2);
        mid + long + slow + (k - 0.5) * open * 2. + (u * 6. + k * 3.4 + t * 0.8).sin() * 17.
    };
    let at = |k: f32, i: usize| {
        let u = i as f32 / n as f32;
        (f.x + f.w * u, y(k, u))
    };
    let glow = c.mix(WHITE, 0.72);
    let bands = 7;
    for b in 0..bands {
        let (k0, k1) = (b as f32 / bands as f32, (b as f32 + 1.45) / bands as f32);
        let mut p: Vec<(f32, f32)> = (0..=n).map(|i| at(k0, i)).collect();
        p.extend((0..=n).rev().map(|i| at(k1, i)));
        let s = (t * 0.7 + b as f32 * 0.9).sin() * 0.5 + 0.5;
        g.poly_grad(&p, (f.x, 0.), (f.x + f.w, 0.), &[(0., glow.a(0.05)), (0.25 + 0.3 * s, glow.a(0.17)), (0.6 + 0.2 * s, glow.a(0.07)), (1., glow.a(0.2))]);
    }
    for (k, a) in [(0., 0.42), (0.32, 0.18), (0.62, 0.22), (1., 0.38)] {
        let p: Vec<(f32, f32)> = (0..=n).map(|i| at(k, i)).collect();
        g.line(&p, if a > 0.3 { 2.2 } else { 1.4 }, glow.mix(WHITE, 0.4).a(a))
    }
    for i in 0..46u32 {
        let h = |k: u32| (i.wrapping_mul(2654435761).wrapping_mul(k).rotate_left(k * 5) % 1000) as f32 / 1000.;
        let u = (h(3) + t * 0.006 * (0.5 + h(5))).fract();
        let v = y(h(7), u) + (h(11) - 0.5) * 170. + 16. * (t * 0.7 + i as f32).sin();
        let a = 0.5 + 0.5 * (t * (1. + h(13)) + i as f32 * 1.7).sin();
        g.dot(f.x + f.w * u, v, 1.1 + 2.2 * h(17).powi(3), WHITE.a(0.1 + 0.6 * a * h(19)))
    }
}
/// Основа фона Xbox 360, под картинкой
pub fn box_back(g: &mut G, c: C) {
    let f = g.full();
    g.grad(f, 0., (f.x, f.y), (f.x, f.y + f.h), &[(0., c.mix(BLACK, 0.55)), (0.5, c.mix(BLACK, 0.35)), (1., C(0x050605, 1.))]);
}
/// Свет поверх неё
pub fn box_light(g: &mut G, c: C) {
    let f = g.full();
    g.radial(f, f.cx(), f.y + f.h * 0.46, f.w * 0.62, &[(0., c.mix(WHITE, 0.25).a(0.34)), (0.6, c.a(0.12)), (1., c.a(0.))]);
    // косые полосы света
    for (x, w, a) in [(180., 210., 0.045), (560., 90., 0.035), (1240., 300., 0.04), (1650., 120., 0.05)] {
        g.poly_grad(&[(x + 260., f.y), (x + 260. + w, f.y), (x + w - 260., f.y + f.h), (x - 260., f.y + f.h)], (0., f.y), (0., f.y + f.h), &[(0., WHITE.a(a)), (0.7, WHITE.a(0.))]);
    }
    g.grad(f, 0., (0., f.y), (0., f.y + f.h), &[(0., BLACK.a(0.5)), (0.24, BLACK.a(0.05)), (0.72, BLACK.a(0.1)), (1., BLACK.a(0.78))])
}
