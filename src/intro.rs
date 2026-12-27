//! Большая заставка: светлый экран с ромбом, затем чёрный с объёмным знаком.
//! Ход и ритм повторяют заставку первой PlayStation, знак и звук свои.
use crate::gfx::*;
use std::f32::consts::{PI, TAU};

/// Когда заставка уступает место меню, секунды
pub const LEN: f32 = 10.7;
/// Начало чёрной части
pub const DARK: f32 = 6.3;
const RED: C = C(0xf01400, 1.);
const AMBER: C = C(0xe59400, 1.);
const INK: C = C(0x070a1f, 1.);

fn ramp(t: f32, from: f32, len: f32) -> f32 {
    ((t - from) / len).clamp(0., 1.)
}
/// Мягкий разгон и торможение
fn glide(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn oval(cx: f32, cy: f32, a: f32, b: f32, tilt: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    let (s, c) = tilt.sin_cos();
    (0..=48)
        .map(|i| {
            let (y, x) = (from + (to - from) * i as f32 / 48.).sin_cos();
            (cx + x * a * c - y * b * s, cy + x * a * s + y * b * c)
        })
        .collect()
}
/// Кусок кольца между двумя углами
fn band(cx: f32, cy: f32, out: (f32, f32), inn: (f32, f32), tilt: f32, from: f32, to: f32) -> Vec<(f32, f32)> {
    let mut v = oval(cx, cy, out.0, out.1, tilt, from, to);
    v.extend(oval(cx, cy, inn.0, inn.1, tilt, to, from));
    v
}
fn shift(v: &[(f32, f32)], x: f32, y: f32) -> Vec<(f32, f32)> {
    v.iter().map(|p| (p.0 + x, p.1 + y)).collect()
}
fn light(g: &mut G, t: f32) {
    let f = g.full();
    g.rect(f, 0., C(0xe1e1e1, glide(ramp(t, 0.35, 1.35))));
    let (cx, cy) = (960., 520.);
    let (hw, hh) = (388., 310.);
    let show = ramp(t, 1.72, 0.16);
    if show <= 0. {
        return;
    }
    g.push(1., 0., 0., 0., 0., show);
    let flow = |c: f32, w: f32, a: C, b: C| ((c - w, 0.), (c + w, 0.), [(0., a), (0.5, b), (1., a)]);
    let (p, q, s) = flow(cx, hw * 0.86, RED, AMBER);
    g.poly_grad(&[(cx, cy - hh), (cx + hw, cy), (cx, cy + hh), (cx - hw, cy)], p, q, &s);
    // две плоскости сходятся внутри ромба и складываются в планету с кольцом
    let k = glide(ramp(t, 1.95, 1.35));
    let a = glide(ramp(t, 1.95, 0.75));
    let tilt: f32 = -0.56;
    let (dx, dy) = (tilt.cos() * 118. * (1. - k), tilt.sin() * 118. * (1. - k));
    let edge = RED.mix(BLACK, 0.14);
    let ring = |g: &G, side: f32, from: f32| {
        let (ox, oy) = (cx + dx * side, cy + dy * side);
        let b = band(ox, oy, (236., 72.), (190., 42.), tilt, from, from + PI);
        g.poly_grad(&b, (ox - 205., 0.), (ox + 205., 0.), &[(0., edge.a(a)), (0.5, AMBER.a(a)), (1., edge.a(a))])
    };
    // дальняя половина кольца, планета из двух плоскостей, ближняя половина
    ring(g, 1., PI);
    for (n, side) in [(0, -1.), (1, 1.)] {
        let (ox, oy) = (cx + dx * side, cy + dy * side);
        let from = if n == 0 { PI } else { 0. };
        let ball = oval(ox, oy, 122., 122., tilt, from, from + PI);
        let stops = if n == 0 { [(0., AMBER.a(a)), (1., RED.a(a))] } else { [(0., RED.a(a)), (1., AMBER.a(a))] };
        g.poly_grad(&ball, (ox - 122., 0.), (ox + 122., 0.), &stops);
    }
    ring(g, -1., 0.);
    g.pop();
    if t > 3.35 {
        g.wide("ORBIT", "Georgia", 960., 132., 104., 900, 1.42, INK);
        g.wide("COMPUTER", "Segoe UI", 960., 893., 66., 600, 1.3, INK);
        g.wide("GAME CONSOLE", "Segoe UI", 960., 952., 45., 600, 1.3, INK);
    }
}
fn dark(g: &mut G, t: f32) {
    let f = g.full();
    g.rect(f, 0., BLACK);
    let a = ramp(t, 0.35, 0.5);
    if a <= 0. {
        return;
    }
    g.push(1., 0., 0., 0., 0., a);
    let (cx, cy) = (960., 520.);
    // лежащее кольцо из цветных участков, у него видна толщина
    let (out, inn, deep) = ((330., 104.), (214., 56.), 24.);
    let parts = [
        (0.06, 0.30, 0x2a63b0),
        (0.30, 0.52, 0x1f9f8e),
        (0.52, 1.00, 0xffb400),
        (1.00, 1.10, 0xffb400),
        (1.10, 1.34, 0x1f9f8e),
        (1.34, 1.62, 0x1f9f8e),
        (1.62, 2.00, 0x2a63b0),
        (0.00, 0.06, 0x2a63b0),
    ];
    let floor = |g: &G, front: bool| {
        let half = || parts.iter().filter(|q| ((q.0 + q.1) / 2. % 2. < 1.) == front);
        let shape = |u: f32, v: f32| band(cx, cy + 96., out, inn, 0., u * PI, v * PI);
        // сначала вся толщина, потом все верхние грани, иначе соседние участки перекрывают друг друга
        for d in (1..=deep as i32).rev().step_by(2) {
            for (u, v, c) in half() {
                g.poly(&shift(&shape(*u, *v), 0., d as f32), C(*c, 1.).mix(BLACK, 0.52))
            }
        }
        for (u, v, c) in half() {
            let c = C(*c, 1.);
            g.poly_grad(&shape(*u, *v), (cx - 330., 0.), (cx + 330., 0.), &[(0., c), (1., c.mix(BLACK, 0.2))])
        }
    };
    floor(g, false);
    // стоящая буква O с толщиной, чуть повёрнутая
    let o = |x: f32, a: f32| band(cx - 22. + x, cy - 92., (a, 206.), (a - 74., 122.), 0., 0., TAU);
    for d in (1..=38).rev().step_by(2) {
        g.poly(&o(d as f32, 148.), C(0x7d0f06, 1.).mix(BLACK, d as f32 / 90.))
    }
    g.poly(&o(0., 148.), C(0xff1a00, 1.));
    floor(g, true);
    g.pop();
    let w = ramp(t, 1.15, 0.4);
    if w > 0. {
        g.wide("Orbit", "Segoe UI", 960., 800., 74., 600, 1.08, WHITE.a(w));
        g.text("Любая кнопка — пропустить", 960., 960., 21., 450, WHITE.a(0.45 * w), 800., Al::M);
    }
}
pub fn draw(g: &mut G, t: f32) {
    let f = g.full();
    let out = ease((t - LEN) / 0.65);
    if t < DARK {
        g.rect(f, 0., BLACK);
        light(g, t)
    } else if t < LEN - 0.35 {
        dark(g, t - DARK)
    } else {
        g.rect(f, 0., C(0, 1. - out));
        if t < LEN {
            dark(g, t - DARK);
            g.rect(f, 0., C(0, ramp(t, LEN - 0.35, 0.35)))
        }
    }
}

// ---------- звук ----------
const RATE: usize = 44100;
/// Собственная музыка заставки: нарастающий аккорд, россыпь колокольчиков, удар и стеклянный перезвон.
pub fn music() -> Vec<u8> {
    let n = ((LEN + 0.6) * RATE as f32) as usize;
    let mut mix = [vec![0f32; n], vec![0f32; n]];
    let hz = |m: f32| 440. * 2f32.powf((m - 69.) / 12.);
    // таблица синуса: без неё подготовка звука задерживала бы запуск
    let table: Vec<f32> = (0..=4096).map(|i| (i as f32 / 4096. * TAU).sin()).collect();
    let wave = |p: f32| {
        let q = p.fract() * 4096.;
        let i = q as usize;
        table[i] + (table[i + 1] - table[i]) * (q - i as f32)
    };
    let mut pad = |notes: &[f32], from: f32, rise: f32, hold: f32, fall: f32, gain: f32| {
        for (k, m) in notes.iter().enumerate() {
            for (ch, buf) in mix.iter_mut().enumerate() {
                let f = hz(*m) * if (k + ch) % 2 == 0 { 1.0017 } else { 0.9984 };
                let len = ((rise + hold + fall) * RATE as f32) as usize;
                let at = (from * RATE as f32) as usize;
                let (mut p, mut q) = (0f32, 0.);
                for i in 0..len.min(n - at) {
                    let t = i as f32 / RATE as f32;
                    let e = glide(t / rise) * (1. - glide((t - rise - hold) / fall));
                    // с громкостью открывается и тембр
                    if i % 32 == 0 {
                        q = e.powf(0.6)
                    }
                    p = (p + f / RATE as f32).fract();
                    let (mut v, mut open) = (wave(p), 0.6);
                    for h in 2..=5 {
                        open *= q;
                        v += wave(p * h as f32) / h as f32 * open
                    }
                    buf[at + i] += v * e * gain * (1. + 0.1 * wave((t * 4.1 + k as f32) / TAU))
                }
            }
        }
    };
    pad(&[31., 38., 43.], 0.1, 1.9, 3., 1.5, 0.15);
    pad(&[50., 55., 59., 62., 66.], 0.9, 1.6, 2.5, 1.5, 0.055);
    pad(&[28., 40., 47.], DARK + 0.3, 0.35, 1.8, 2.3, 0.13);
    pad(&[52., 59., 64., 66., 71.], DARK + 0.5, 0.9, 1.3, 2., 0.042);
    let mut bell = |m: f32, from: f32, len: f32, gain: f32, side: f32| {
        let f = hz(m);
        let at = (from * RATE as f32) as usize;
        let fade = (-5. / len / RATE as f32).exp();
        let (mut p, mut q, mut d) = (0f32, 0f32, 1f32);
        for i in 0..((len * RATE as f32) as usize).min(n.saturating_sub(at)) {
            let t = i as f32 / RATE as f32;
            let e = (t * 400.).min(1.) * d;
            d *= fade;
            // сдвиг на 1 держит фазу положительной
            let v = wave(p + 1. + 1.8 * e * wave(q) / TAU) * e * gain;
            p = (p + f / RATE as f32).fract();
            q = (q + f * 3.51 / RATE as f32).fract();
            mix[0][at + i] += v * (1. - side);
            mix[1][at + i] += v * side
        }
    };
    for (k, m) in [79., 74., 83., 86., 78., 90., 86., 95.].into_iter().enumerate() {
        bell(m, 3.3 + k as f32 * 0.085, 2.2, 0.075, 0.25 + 0.5 * (k % 3) as f32 / 2.)
    }
    for (m, g) in [(28., 0.34), (35.3, 0.16), (42.1, 0.10)] {
        bell(m, DARK + 0.32, 3.4, g, 0.5)
    }
    for (k, m) in [76., 83., 78., 88.].into_iter().enumerate() {
        bell(m, DARK + 0.95 + k as f32 * 0.24, 3.2, 0.12, if k % 2 == 0 { 0.32 } else { 0.68 })
    }
    // отзвук большого зала
    for (ch, buf) in mix.iter_mut().enumerate() {
        let dry = buf.clone();
        let mut wet = vec![0f32; n];
        for d in [1687, 1933, 2239, 2521] {
            let d = d + ch * 37;
            let mut line = vec![0f32; n];
            for i in 0..n {
                line[i] = dry[i] + if i >= d { line[i - d] * 0.80 } else { 0. };
                wet[i] += line[i] * 0.25
            }
        }
        for i in 0..n {
            buf[i] = dry[i] + wet[i] * 0.22
        }
    }
    let peak = mix.iter().flatten().fold(0.01f32, |a, v| a.max(v.abs()));
    let mut out = Vec::with_capacity(n * 4 + 44);
    let bytes = (n * 4) as u32;
    out.extend_from_slice(b"RIFF");
    out.extend((bytes + 36).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1u16, 2].iter().flat_map(|v| v.to_le_bytes()));
    out.extend([RATE as u32, RATE as u32 * 4].iter().flat_map(|v| v.to_le_bytes()));
    out.extend([4u16, 16].iter().flat_map(|v| v.to_le_bytes()));
    out.extend_from_slice(b"data");
    out.extend(bytes.to_le_bytes());
    for i in 0..n {
        let end = ((n - i) as f32 / RATE as f32 / 0.9).min(1.);
        for c in &mix {
            out.extend(((c[i] / peak * 0.86 * end * 32767.) as i16).to_le_bytes())
        }
    }
    out
}
#[test]
fn music_is_clean() {
    let t = std::time::Instant::now();
    let w = music();
    println!("музыка готова за {:?}", t.elapsed());
    let s: Vec<i16> = w[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    let peak = s.iter().map(|v| v.unsigned_abs()).max().unwrap();
    assert!((27000..29000).contains(&peak), "громкость {peak}");
    // начало и конец без щелчка
    assert!(s[..200].iter().chain(&s[s.len() - 200..]).all(|v| v.abs() < 200));
    let loud = |a: f32, b: f32| {
        let q = &s[(a * 88200.) as usize & !1..(b * 88200.) as usize & !1];
        (q.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / q.len() as f64).sqrt()
    };
    println!("0.5с {:.0}, 2.5с {:.0}, 6.2с {:.0}, 7.3с {:.0}, 11с {:.0}", loud(0.3, 0.7), loud(2.2, 2.8), loud(6.0, 6.3), loud(7., 7.6), loud(10.9, 11.2));
    assert!(loud(2.2, 2.8) > 2. * loud(0.3, 0.7) && loud(7., 7.6) > 2. * loud(10.9, 11.2));
}
