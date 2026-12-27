//! Трейлер. Меню рисует само себя по сценарию, а камера, титры и геймпад добавляются здесь.
//! Каждый кадр считается отдельно и уходит в ffmpeg, поэтому ролик всегда плавный.
//! В кадре установленные игры и их достижения. Имя, аватар, время в играх и снимки экрана не показываются.
use crate::{
    catalog::{Entry, Prefs},
    gfx::*,
    load, media, meter, multi, pad, panel,
    side::{self, guide::Guide},
    skin,
    steam::{Ach, Info, Steam},
    system::{Status, Task},
    ui::Ui,
    web, Any,
};
use std::{
    io::Write,
    path::PathBuf,
    process::{Child, Command, Stdio},
    rc::Rc,
};
use windows::Win32::{Graphics::Direct2D::ID2D1Bitmap1, System::Com::*};

const FPS: f32 = 60.;
const DT: f32 = 1. / FPS;
/// Порядок в ролике: сначала игры с самыми выразительными картинками, остальные следом
const FIRST: [&str; 7] = ["South Park", "Disco Elysium", "Grand Theft Auto III", "Deadlock", "The Binding of Isaac", "Overcooked", "Minecraft"];
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * t * (t * (6. * t - 15.) + 10.)
}
fn part(t: f32, a: f32, b: f32) -> f32 {
    smooth((t - a) / (b - a))
}
/// Появиться в a, уйти к b
fn show(t: f32, a: f32, b: f32) -> f32 {
    part(t, a, a + 0.45) * (1. - part(t, b - 0.35, b))
}
/// Где экран: середина, ширина, поворот и наклон
type Pose = [f32; 5];
fn path(keys: &[(f32, Pose)], t: f32) -> Pose {
    let n = keys.iter().rposition(|k| k.0 <= t).unwrap_or(0);
    let Some(b) = keys.get(n + 1) else { return keys[n].1 };
    let k = smooth((t - keys[n].0) / (b.0 - keys[n].0));
    std::array::from_fn(|i| mix(keys[n].1[i], b.1[i], k))
}
/// Углы экрана в перспективе; dy сдвигает его вдоль собственной плоскости
fn quad(p: Pose, ratio: f32) -> [(f32, f32); 4] {
    let [cx, cy, w, yaw, tilt] = p;
    let h = w / ratio;
    let far = 2600.;
    [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, y)| {
        let (x, y) = (x * w / 2., y * h / 2.);
        let (x1, z1) = (x * yaw.cos(), x * yaw.sin());
        let (y2, z2) = (y * tilt.cos() - z1 * tilt.sin(), y * tilt.sin() + z1 * tilt.cos());
        let k = far / (far + z2);
        (cx + x1 * k, cy + y2 * k)
    })
}
struct Film {
    g: G,
    out: ID2D1Bitmap1,
    scr: ID2D1Bitmap1,
    side: ID2D1Bitmap1,
    ui: Ui,
    hero: Vec<ID2D1Bitmap1>,
    pipe: Child,
    n: usize,
    /// Нажатия для звука: время и вид
    hits: Vec<(f32, String)>,
    keys: [f32; 16],
    from: usize,
    to: usize,
}
impl Film {
    fn t(&self) -> f32 {
        self.n as f32 * DT
    }
    fn mark(&mut self, s: &str) {
        self.hits.push((self.t(), s.into()))
    }
    /// Кадр меню на отдельной картинке
    unsafe fn menu(&mut self) -> Any<()> {
        self.ui.update(&mut self.g, DT);
        self.g.begin(&self.scr, 2560., 1440., Some(BLACK));
        self.ui.draw(&mut self.g);
        Ok(self.g.end()?)
    }
    fn press(&mut self, k: u16) {
        self.light(k);
        self.ui.button(k)
    }
    fn light(&mut self, k: u16) {
        for n in 0..16 {
            if k >> n & 1 == 1 {
                self.keys[n] = 1.
            }
        }
        self.mark(if k & pad::A != 0 { "ok" } else if k & pad::B != 0 { "back" } else { "move" })
    }
    /// Нажатия по часам сцены
    fn plan(&mut self, v: &[(f32, u16)]) {
        let (a, b) = (self.t(), self.t() + DT);
        for (t, k) in v {
            if *t >= a && *t < b {
                self.press(*k)
            }
        }
    }
    unsafe fn save(&mut self, f: impl FnOnce(&mut G, f32)) -> Any<()> {
        let t = self.t();
        self.g.begin(&self.out, 1920., 1080., Some(BLACK));
        f(&mut self.g, t);
        self.g.end()?;
        if (self.from..self.to).contains(&self.n) {
            let (px, _, _) = self.g.read(&self.out)?;
            self.pipe.stdin.as_mut().unwrap().write_all(&px)?;
            if self.to != usize::MAX {
                // нужен был один кадр
                drop(self.pipe.stdin.take());
                self.pipe.wait()?;
                std::process::exit(0)
            }
        }
        for k in &mut self.keys {
            *k = (*k - DT * 2.6).max(0.)
        }
        self.n += 1;
        Ok(())
    }
    /// Экран в тонкой рамке со скруглёнными углами
    fn slab(&mut self, second: bool) -> Option<ID2D1Bitmap1> {
        let b = if second { self.side.clone() } else { self.scr.clone() };
        self.g.sheet(2600., 1480., |g| {
            g.rect(r(0., 0., 2600., 1480.), 50., C(0x1b1d22, 1.));
            g.rect(r(3., 3., 2594., 1474.), 47., C(0x050608, 1.));
            g.image(&b, r(20., 20., 2560., 1440.), 30., 1.)
        })
    }
}
/// Экран парит в темноте: сзади свет его цвета, внизу отражение
fn stand(g: &mut G, b: &ID2D1Bitmap1, p: Pose, hue: C, a: f32) {
    let q = quad(p, 2600. / 1480.);
    let (w, h) = (p[2], p[2] * 1480. / 2600.);
    g.radial(g.full(), p[0], p[1], w * 0.78, &[(0., hue.a(0.42 * a)), (0.55, hue.a(0.13 * a)), (1., hue.a(0.))]);
    let gap = 14.;
    let low = [(q[3].0, q[3].1 * 2. - q[0].1 + gap), (q[2].0, q[2].1 * 2. - q[1].1 + gap), (q[2].0, q[2].1 + gap), (q[3].0, q[3].1 + gap)];
    g.warp(b, &low, 0.2 * a);
    let y = q[3].1.min(q[2].1);
    if y < 1080. {
        g.grad(r(0., y + 2., 1920., 1080. - y), 0., (0., y), (0., y + h * 0.42), &[(0., BLACK.a(0.25)), (1., BLACK)]);
    }
    g.warp(b, &q, a)
}
fn title(g: &mut G, s: &str, y: f32, size: f32, a: f32, up: f32) {
    g.text(s, 960., y + 34. * (1. - a) * up, size, 700, C(0xf5f5f7, a), 1840., Al::M);
}
fn small(g: &mut G, s: &str, y: f32, a: f32) {
    g.text(s, 960., y, 34., 450, C(0xa1a1a8, a), 1700., Al::M);
}
/// Геймпад: корпус, стики, кнопки. k — насколько горит каждая
fn gamepad(g: &mut G, x: f32, y: f32, s: f32, k: &[f32; 16], a: f32) {
    let half: [(f32, f32); 15] = [(0., -0.60), (0.42, -0.61), (0.74, -0.66), (1.06, -0.60), (1.27, -0.36), (1.42, 0.04), (1.52, 0.46), (1.50, 0.78), (1.32, 0.91), (1.10, 0.80), (0.90, 0.52), (0.72, 0.34), (0.50, 0.28), (0.24, 0.27), (0., 0.27)];
    let ring: Vec<(f32, f32)> = half.iter().copied().chain(half.iter().rev().skip(1).take(13).map(|p| (-p.0, p.1))).collect();
    let n = ring.len();
    let mut v = vec![];
    for i in 0..n {
        let p: [(f32, f32); 4] = std::array::from_fn(|j| ring[(i + n + j - 1) % n]);
        for u in 0..12 {
            let t = u as f32 / 12.;
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2. * b + (c - a) * t + (2. * a - 5. * b + 4. * c - d) * t * t + (3. * b - a - 3. * c + d) * t * t * t);
            v.push((x + s * f(p[0].0, p[1].0, p[2].0, p[3].0), y + s * f(p[0].1, p[1].1, p[2].1, p[3].1)))
        }
    }
    let hot = C(0x4da3ff, 1.);
    let on = |g: &G, cx: f32, cy: f32, q: f32, v: f32| {
        if v > 0. {
            g.radial(r(cx - q * 3.2, cy - q * 3.2, q * 6.4, q * 6.4), cx, cy, q * 3.2, &[(0., hot.a(0.75 * v * a)), (1., hot.a(0.))])
        }
    };
    // бамперы и курки за корпусом
    for (sg, b, c) in [(-1f32, 8, 10), (1., 9, 11)] {
        for (n, dy, w, h) in [(c, -0.80, 0.40, 0.18), (b, -0.67, 0.56, 0.13)] {
            let cx = x + sg * s * 0.80;
            let q = r(cx - s * w / 2., y + s * dy, s * w, s * h);
            on(g, cx, q.cy(), s * 0.16, k[n]);
            g.rect(q, s * 0.06, C(0x3a3d45, 1.).mix(hot, k[n]).a(a))
        }
    }
    g.shadow(r(x - s * 1.2, y - s * 0.3, s * 2.4, s * 0.8), s * 0.3, 60., BLACK.a(0.6 * a));
    g.poly_grad(&v, (0., y - s * 0.66), (0., y + s * 0.92), &[(0., C(0x33363e, a)), (0.55, C(0x1f2127, a)), (1., C(0x131418, a))]);
    v.push(v[0]);
    g.line(&v, 1.6, WHITE.a(0.2 * a));
    // крестовина
    let (dx, dy, e) = (x - s * 0.44, y + s * 0.0, s * 0.105);
    for (n, mx, my) in [(0, 0., -1.), (1, 0., 1.), (2, -1., 0.), (3, 1., 0.)] {
        let (cx, cy) = (dx + mx * e * 1.7, dy + my * e * 1.7);
        on(g, cx, cy, e * 0.9, k[n]);
        g.rect(r(cx - e * 0.82, cy - e * 0.82, e * 1.64, e * 1.64), e * 0.3, C(0x0d0e12, 1.).mix(hot, k[n]).a(a))
    }
    g.rect(r(dx - e * 0.9, dy - e * 0.9, e * 1.8, e * 1.8), 0., C(0x0d0e12, a));
    // стики
    for (cx, cy) in [(x - s * 0.86, y - s * 0.30), (x + s * 0.44, y + s * 0.0)] {
        g.dot(cx, cy, s * 0.225, C(0x0b0c0f, a));
        g.dot(cx, cy - s * 0.012, s * 0.17, C(0x2f323a, a));
        g.arc(cx, cy - s * 0.012, s * 0.135, 1.5, 0., 1., WHITE.a(0.16 * a))
    }
    // кнопки справа
    for (n, mx, my, c, l) in [(12, 0., 1., 0x5fd06f, "A"), (13, 1., 0., 0xff6b62, "B"), (14, -1., 0., 0x5aa9ff, "X"), (15, 0., -1., 0xffc94d, "Y")] {
        let (cx, cy, q) = (x + s * 0.88 + mx * s * 0.19, y - s * 0.30 + my * s * 0.19, s * 0.098 * (1. - 0.08 * k[n]));
        on(g, cx, cy, q, k[n]);
        g.dot(cx, cy, q, C(0x0d0e12, 1.).mix(C(c, 1.), k[n]).a(a));
        g.text(l, cx, cy, s * 0.105, 700, C(c, 1.).mix(WHITE, k[n]).a(a), 100., Al::M);
    }
    // View, Menu и кнопка посередине
    for (n, mx) in [(5, -0.2), (4, 0.2)] {
        let (cx, cy) = (x + s * mx, y - s * 0.30);
        on(g, cx, cy, s * 0.06, k[n]);
        g.dot(cx, cy, s * 0.05, C(0x0d0e12, 1.).mix(hot, k[n]).a(a))
    }
    on(g, x, y - s * 0.44, s * 0.09, k[6]);
    g.dot(x, y - s * 0.44, s * 0.082, C(0x50545e, 1.).mix(WHITE, k[6]).a(a));
    g.arc(x, y - s * 0.44, s * 0.05, 2., 0., 1., BLACK.a(0.6 * a))
}
fn games() -> Vec<Entry> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let place = |e: &Entry| FIRST.iter().position(|n| e.name.starts_with(n)).unwrap_or(FIRST.len());
    let mut v: Vec<Entry> = crate::scan(&Prefs::default()).into_iter().filter(|e| if e.game { !e.absent && e.hero.is_file() && e.art.is_file() } else { e.source == "Браузер" }).collect();
    v.sort_by_key(|e| (!e.game, place(e)));
    for (n, e) in v.iter_mut().enumerate() {
        // свои часы и даты в ролик не попадают
        (e.minutes, e.last) = if e.game { ([2520, 1860, 1140, 900, 3300, 780, 240][n % 7], now - 5000 - 86000 * n as i64) } else { (0, 0) }
    }
    let games = v.iter().filter(|e| e.game).count();
    v.truncate(games + 2);
    v
}
/// Настоящие достижения игры, но без личного прогресса: какие получены, решает сценарий
fn info(steam: Option<&Steam>, e: &Entry, i: usize, heroes: &[PathBuf]) -> Info {
    let mut v = steam.filter(|_| e.app > 0 && e.game).map(|s| s.info(e.app)).unwrap_or_default();
    for (n, a) in v.ach.iter_mut().enumerate() {
        a.done = (n * 5 + i) % 12 < 9 - i % 5;
        a.time = if a.done { 1_790_000_000 + n as i64 * 90000 } else { 0 };
        a.cur = 0;
        a.max = 0
    }
    v.shots = if e.game { (0..4).filter_map(|n| heroes.get((i + n) % heroes.len()).cloned()).collect() } else { vec![] };
    v
}
pub unsafe fn shoot() -> Any<()> {
    let a: Vec<String> = std::env::args().collect();
    let (name, out) = (a[2].clone(), a[3].clone());
    // один кадр: --film сцена файл.png секунда
    let still: Option<f32> = a.get(4).and_then(|v| v.parse().ok());
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    let g = G::new()?;
    let p = Prefs { volume: 0, clips: false, resume: false, intro: 2, pads: 0, covers: false, dust: 1, wave: 0, ..Default::default() };
    let lib = games();
    let heroes: Vec<PathBuf> = lib.iter().filter(|e| e.game).map(|e| e.hero.clone()).collect();
    if name == "list" {
        for e in &lib {
            println!("{} | {} | {}", e.name, e.source, e.hero.display())
        }
        std::process::exit(0);
    }
    let mut ui = Ui::new(p, lib);
    let steam = Steam::open();
    ui.demo(|i, e| info(steam.as_ref(), e, i, &heroes));
    (ui.pad, ui.ps) = (true, false);
    ui.st = Status { level: 64, mute: false, net: "Wi-Fi", bt: "Вкл", ram: 31, used: 9.8 };
    let task = |h: isize, i: usize, game, minutes| Task { h, pid: h as u32, path: ui.lib[i].icon.clone(), title: ui.lib[i].name.clone(), entry: Some(i), game, minutes };
    let run = vec![task(1, 0, true, 72), task(2, 2, true, 9), task(3, heroes.len(), false, 198)];
    ui.demo_run(run, media::Track { title: "Ночной поезд".into(), artist: "Орбита".into(), app: "Музыка".into(), playing: true });
    ui.power = Some(pad::Power { pct: 85, charging: false, rough: false });
    let hero = heroes.iter().filter_map(|p| load::decode(p, 1920)).filter_map(|(b, w, h)| g.upload(&b, w, h).ok()).collect();
    let mut c = Command::new("ffmpeg");
    c.args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", "1920x1080", "-r", "60", "-i", "-"]);
    if still.is_none() {
        c.args(["-c:v", "libx264", "-preset", "veryfast", "-crf", "10", "-pix_fmt", "yuv420p", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-vf", "scale=out_color_matrix=bt709"]);
    }
    let pipe = c.arg(&out).stdin(Stdio::piped()).spawn()?;
    let from = still.map_or(0, |s| (s * FPS) as usize);
    let mut f = Film { out: g.offscreen(1920, 1080)?, scr: g.offscreen(2560, 1440)?, side: g.offscreen(2560, 1440)?, g, ui, hero, pipe, n: 0, hits: vec![], keys: [0.; 16], from, to: still.map_or(usize::MAX, |_| from + 1) };
    match name.as_str() {
        "open" => open(&mut f)?,
        "hero" => hero_shot(&mut f)?,
        "pad" => control(&mut f)?,
        "themes" => themes(&mut f)?,
        "box" => boxes(&mut f)?,
        "over" => over(&mut f)?,
        "cups" => cups(&mut f)?,
        "guide" => guide(&mut f)?,
        "end" => end(&mut f)?,
        _ => return Err("нет такой сцены".into()),
    }
    drop(f.pipe.stdin.take());
    f.pipe.wait()?;
    if still.is_none() {
        std::fs::write(format!("{out}.txt"), f.hits.iter().map(|h| format!("{:.3} {}\n", h.0, h.1)).collect::<String>())?
    }
    // фоновые потоки меню ждать незачем
    std::process::exit(0)
}
/// Знак Orbit: планета и орбита со спутником
fn sign(g: &G, x: f32, y: f32, s: f32, t: f32, a: f32) {
    let k = part(t, 0., 1.4);
    g.radial(r(x - s * 3., y - s * 3., s * 6., s * 6.), x, y, s * 3., &[(0., C(0x3f7dff, 0.34 * a * k)), (1., C(0x3f7dff, 0.))]);
    let q = s * 0.62 * (0.6 + 0.4 * k);
    g.glow(r(x - q, y - q, q * 2., q * 2.), q, x - q * 0.35, y - q * 0.45, q * 1.7, &[(0., C(0xbfe0ff, a * k)), (0.45, C(0x4d8dff, a * k)), (1., C(0x2243b8, a * k))]);
    let tilt = -0.42f32;
    let at = |u: f32| {
        let (p, q) = (s * 1.45 * u.cos(), s * 0.42 * u.sin());
        (x + p * tilt.cos() - q * tilt.sin(), y + p * tilt.sin() + q * tilt.cos())
    };
    let v: Vec<(f32, f32)> = (0..=120).map(|n| at(-1.9 + n as f32 / 120. * 6.283 * k)).collect();
    g.line(&v, 5., WHITE.a(0.92 * a));
    let e = at(-1.9 + 6.283 * k + t * 0.5);
    g.radial(r(e.0 - 40., e.1 - 40., 80., 80.), e.0, e.1, 40., &[(0., C(0x9fd0ff, 0.8 * a)), (1., C(0x9fd0ff, 0.))]);
    g.dot(e.0, e.1, 11., WHITE.a(a))
}
unsafe fn open(f: &mut Film) -> Any<()> {
    while f.t() < 4. {
        f.save(|g, t| {
            let a = 1. - part(t, 3.55, 4.);
            let k = 1. + 0.05 * t / 4.;
            g.push(k, 960., 540., 0., 0., 1.);
            sign(g, 960., 430., 120., t - 0.15, a);
            g.text("Orbit", 960., 720. + 26. * (1. - part(t, 1.1, 1.9)), 128., 700, C(0xf5f5f7, a * part(t, 1.1, 1.9)), 900., Al::M);
            g.pop()
        })?
    }
    Ok(())
}
unsafe fn hero_shot(f: &mut Film) -> Any<()> {
    f.ui.scene("home");
    let keys = [(4.2, 8), (4.7, 8), (5.2, 8), (6.2, 8)];
    let way = [(2.2, [960., 1500., 900., 0.0, 0.75]), (3.9, [960., 500., 1240., -0.30, 0.10]), (7.2, [960., 490., 1420., 0.14, 0.03]), (8.4, [960., 480., 1560., 0.02, 0.0])];
    while f.t() < 8. {
        f.plan(&keys);
        f.menu()?;
        let b = f.slab(false).unwrap();
        f.save(|g, t| {
            if t > 2.2 {
                stand(g, &b, path(&way, t), C(0x3a6fd8, 1.), 1.)
            }
            title(g, "Ваш компьютер.", 540., 116., show(t, 0.1, 1.25), 1.);
            title(g, "Теперь консоль.", 540., 116., show(t, 1.15, 2.6), 1.)
        })?
    }
    Ok(())
}
unsafe fn control(f: &mut Film) -> Any<()> {
    f.ui.scene("home");
    // до начала съёмки меню успевает загрузить картинки
    let a = pad::A;
    let keys = [(1.9, 8u16), (2.3, 8), (2.7, 4), (3.1, 4), (3.6, a), (5.0, 8), (5.4, 8), (5.8, 8), (6.6, pad::B), (7.6, 512), (8.3, 256), (9.1, 32), (10.0, 2), (10.35, 2), (10.9, pad::B)];
    let way = [(0., [960., 400., 1560., 0.02, 0.]), (1.6, [960., 330., 1040., 0., 0.10]), (12., [960., 330., 1090., 0., 0.08])];
    while f.t() < 12. {
        f.plan(&keys);
        f.menu()?;
        let b = f.slab(false).unwrap();
        let lit = f.keys;
        f.save(|g, t| {
            let p = path(&way, t);
            stand(g, &b, p, C(0x3a6fd8, 1.), 1.);
            let k = part(t, 0.7, 1.8);
            g.rect(r(0., 668., 1920., 412.), 0., BLACK.a(0.55 * k));
            gamepad(g, 960., 880. + 360. * (1. - k), 176., &lit, 1.);
            let s = [(1.7, 3.5, "Листайте"), (3.55, 6.5, "Открывайте"), (6.6, 9.0, "Возвращайтесь"), (9.05, 11.8, "Настраивайте")];
            for (from, to, s) in s {
                let a = show(t, from, to);
                g.text(s, 340., 850. + 20. * (1. - a), 58., 700, C(0xf5f5f7, a), 600., Al::M);
            }
            let a = show(t, 1.7, 11.8);
            g.text("Всё с геймпада", 1580., 850., 44., 600, C(0xa1a1a8, a), 600., Al::M);
        })?
    }
    Ok(())
}
unsafe fn themes(f: &mut Film) -> Any<()> {
    let v: [(&str, usize, [(f32, u16); 3]); 6] = [
        ("home", 0, [(0.5, 8), (0.95, 8), (1.4, 8)]),
        ("console", 1, [(0.5, 4), (0.95, 4), (1.4, 4)]),
        ("ps-home", 2, [(0.5, 8), (0.95, 8), (1.4, 8)]),
        ("ps3", 3, [(0.5, 2), (0.95, 2), (1.4, 2)]),
        ("x360-deck", 4, [(0.5, 8), (0.95, 8), (1.4, 8)]),
        ("ps2-icons", 5, [(0.5, 8), (0.95, 8), (1.4, 8)]),
    ];
    while f.t() < 2. {
        f.save(|g, t| {
            title(g, "Шесть тем.", 490., 128., show(t, 0.05, 2.), 1.);
            small(g, "Меняется всё: меню, библиотека, настройки, уведомления", 620., show(t, 0.45, 2.))
        })?
    }
    for (n, (scene, _, keys)) in v.into_iter().enumerate() {
        f.ui.scene(scene);
        f.ui.settle();
        // картинки темы загружаются до первого кадра
        for _ in 0..24 {
            f.menu()?;
            std::thread::sleep(std::time::Duration::from_millis(12))
        }
        let from = 2. + n as f32 * 2.;
        f.mark("theme");
        let keys: Vec<_> = keys.iter().map(|k| (k.0 + from, k.1)).collect();
        while f.t() < from + 2. - DT / 2. {
            f.plan(&keys);
            f.menu()?;
            let b = f.scr.clone();
            f.save(|g, t| {
                let u = t - from;
                let k = 1.0 + 0.10 * (1. - part(u, -0.5, 0.7)) + 0.018 * u;
                g.push(k, 960., 540., 0., 0., 1.);
                g.image(&b, r(0., 0., 1920., 1080.), 0., 1.);
                g.pop();
                g.rect(g.full(), 0., WHITE.a(0.16 * (1. - part(u, 0., 0.25))));
            })?
        }
    }
    Ok(())
}
unsafe fn boxes(f: &mut Film) -> Any<()> {
    f.ui.scene("ps2-icons");
    f.ui.settle();
    for _ in 0..30 {
        f.menu()?;
        std::thread::sleep(std::time::Duration::from_millis(12))
    }
    let keys = [(0.5, 8), (0.95, 8), (1.7, pad::A)];
    while f.t() < 6. {
        f.plan(&keys);
        f.menu()?;
        let b = f.scr.clone();
        f.save(|g, t| {
            // камера подъезжает к коробке
            let k = part(t, 1.7, 3.4);
            let z = 1.04 + 0.62 * k + 0.03 * t / 6.;
            g.push(z, mix(960., 520., k), mix(540., 430., k), mix(0., 110., k), mix(0., 130., k), 1.);
            g.image(&b, r(0., 0., 1920., 1080.), 0., 1.);
            g.pop();
            g.grad(r(0., 760., 1920., 320.), 0., (0., 760.), (0., 1080.), &[(0., BLACK.a(0.)), (1., BLACK.a(0.8 * part(t, 0.2, 0.9)))]);
            let a = show(t, 2.6, 5.95);
            title(g, "Игры в коробках. Как в детстве.", 960., 78., a, 1.)
        })?
    }
    Ok(())
}
unsafe fn over(f: &mut Film) -> Any<()> {
    let mut p = panel::Panel::default();
    p.guide = Some(true);
    let set = |p: &mut panel::Panel, f: &mut Film, look: usize| {
        *p = panel::Panel::default();
        (p.look, p.guide) = (look, Some(true));
        p.fill(1, f.ui.run.clone(), &f.ui.lib, f.ui.st.clone(), f.ui.power, true);
        p.stats = meter::words(meter::Now { gpu: Some((64, 97)), vram: Some((7300, 12282)), cpu: Some(35), heat: Some(Ok(54)) }, 118, false);
        let voice = |n: &str, level| media::Voice { name: n.into(), level, ..Default::default() };
        p.hear(&f.g, media::Now { track: Some(media::Track { title: "Ночной поезд".into(), artist: "Орбита".into(), app: "Музыка".into(), playing: true }), voices: vec![voice("South Park", 1.), voice("Музыка", 0.45)], ..Default::default() })
    };
    // каждый стиль: когда открыть, что нажать, когда закрыть
    let acts: [(usize, f32, f32, &[(f32, u16)]); 3] = [(2, 1.5, 5.4, &[(2.3, 2), (2.7, 8), (3.1, 8), (3.6, pad::A), (4.2, 8), (4.6, 8)]), (4, 5.6, 7.6, &[(6.3, 2), (6.7, 2)]), (3, 7.8, 9.8, &[(8.4, 8), (8.8, 8)])];
    let mut slide = Spring::at(1.);
    let mut cur = usize::MAX;
    while f.t() < 10. {
        let t = f.t();
        for (n, (look, a, b, keys)) in acts.iter().enumerate() {
            if t >= *a && t < *b {
                if cur != n {
                    cur = n;
                    set(&mut p, f, *look);
                    slide.set(1.);
                    slide.to = 0.;
                    f.keys[6] = 1.;
                    f.mark("panel")
                }
                for (at, k) in *keys {
                    if t >= *at && t < at + DT {
                        p.button(*k);
                        f.light(*k)
                    }
                }
            }
            if cur == n && t >= *b {
                slide.to = 1.
            }
        }
        slide.step(DT, 210., 0.95);
        if cur != usize::MAX {
            p.update(&mut f.g, DT);
        }
        let (hero, lit) = (f.hero[0].clone(), f.keys);
        f.save(|g, t| {
            // вместо игры её большая картинка, камера медленно плывёт
            g.image_in(&hero, g.full(), 0., 60. + 40. * (t * 0.23).sin(), 24. * (t * 0.31).cos());
            let a = show(t, 0.1, 1.6);
            g.rect(g.full(), 0., BLACK.a(0.35 * a));
            title(g, "Меню поверх игры.", 500., 120., a, 1.);
            if cur != usize::MAX && slide.v < 0.995 {
                g.push(1., 0., 0., 0., H - p.tall() + p.tall() * slide.v, 1.);
                p.paint(g, 0.);
                g.pop()
            }
            let b = show(t, 1.3, 9.9);
            let q = r(40., 40., 320., 200.);
            g.rect(q, 34., BLACK.a(0.42 * b));
            gamepad(g, q.cx(), q.cy() + 6., 88., &lit, b)
        })?
    }
    Ok(())
}
unsafe fn cups(f: &mut Film) -> Any<()> {
    let app = f.ui.lib[0].app;
    let list: Vec<Ach> = f.ui.known(0).ach.into_iter().filter(|a| !a.hidden && a.name.chars().count() < 26).take(6).collect();
    let icon: Vec<_> = list.iter().map(|a| load::badge(app, &a.icon).and_then(|p| load::decode(&p, 192)).and_then(|(b, w, h)| f.g.upload(&b, w, h).ok())).collect();
    let mut rung = 0;
    while f.t() < 6. {
        let t = f.t();
        let mut v = vec![];
        for n in 0..list.len() {
            let from = 1.6 + n as f32 * 0.5;
            if t >= from {
                if rung == n {
                    rung += 1;
                    f.mark("cup")
                }
                let l = skin::Look::new(n + 1, 0, 1, 0);
                let (a, i) = (list[n].clone(), icon[n].clone());
                let b = f.g.sheet(1560., 400., |g| {
                    g.push(2., 0., 0., 0., 0., 1.);
                    skin::draw(g, &l, &a, i.as_ref(), None, (t - from).min(3.9));
                    g.pop()
                });
                v.push((n, b))
            }
        }
        let hero = f.hero[1].clone();
        f.save(|g, t| {
            g.image_in(&hero, g.full(), 0., 40. + 8. * t, 0.);
            g.rect(g.full(), 0., BLACK.a(0.45));
            title(g, "Достижения.", 540., 128., show(t, 0.05, 1.6), 1.);
            for (n, b) in &v {
                if let Some(b) = b {
                    let (x, y) = ([80., 1000.][n % 2], 150. + (n / 2) as f32 * 270.);
                    g.image(b, r(x, y, 840., 215.), 0., 1.)
                }
            }
            title(g, "В вашем стиле.", 985., 70., show(t, 3.6, 6.1), 1.)
        })?
    }
    Ok(())
}
unsafe fn guide(f: &mut Film) -> Any<()> {
    let e = f.ui.lib[0].clone();
    let next = f.ui.known(0).ach.iter().find(|a| !a.done).cloned();
    let mut p = Guide::default();
    let mut site = false;
    let mut lit = 0.;
    let look = 0;
    let keys: [(f32, u16); 5] = [(3.6, 8), (4.0, 8), (4.6, 4), (5.0, 4), (5.7, pad::A)];
    let way = |x0: f32, x1: f32, yaw: f32| [(0., [960., 520., 1500., 0., 0.]), (2.0, [x0, 470., 900., yaw, 0.02]), (6.2, [x0, 470., 900., yaw, 0.02]), (7.6, [x1, 480., 1240., yaw * 0.7, 0.02]), (12.5, [x1, 480., 1270., yaw * 0.6, 0.02])];
    let (left, mut right) = (way(500., 60., 0.24), way(1420., 1180., -0.24));
    right[0].1 = [2700., 520., 1000., -0.7, 0.];
    while f.t() < 12. {
        let t = f.t();
        if (2.8..2.8 + DT).contains(&t) {
            (f.keys[5], f.keys[15]) = (1., 1.);
            f.mark("panel")
        }
        for (at, k) in keys {
            if t >= at && t < at + DT {
                f.light(k);
                match k {
                    8 => p.focus += 1,
                    4 => p.focus -= 1,
                    _ => site = true,
                }
            }
        }
        lit = (lit + if t > 2.8 { DT * 3. } else { 0. }).min(1.);
        // первый экран: игра
        let hero = f.hero[0].clone();
        f.g.begin(&f.scr, 2560., 1440., Some(BLACK));
        f.g.image_in(&hero, f.g.full(), 0., 60. + 40. * (t * 0.23).sin(), 24. * (t * 0.31).cos());
        f.g.end()?;
        // второй: гайд
        let mon = multi::Mon { w: 1920, h: 1080, ..Default::default() };
        let v = web::View { h: 1, mon, id: e.id.clone(), game: e.clone(), next: next.clone(), home: !site, cur: 1, title: "Прохождение".into(), loading: false, saved: false };
        let d = side::Data { look, wave: (0x3f6fb5, true), info: Rc::new(f.ui.known(0)), ..Default::default() };
        p.feed(&f.g);
        if t < 0.2 {
            std::thread::sleep(std::time::Duration::from_millis(40))
        }
        f.g.begin(&f.side, 2560., 1440., Some(BLACK));
        let ui = &mut f.ui;
        p.paint(&mut f.g, &v, &d, t > 2.8, DT, &mut |g, v, y| ui.keys_guide(g, v, y));
        if site {
            let a = side::guide::area(look, 1920, 1080);
            let b = r(a.left as f32, a.top as f32, (a.right - a.left) as f32, (a.bottom - a.top) as f32);
            page(&mut f.g, b, &f.hero[0], &e.name, 420. * part(t, 8., 10.6))
        }
        f.g.end()?;
        let (one, two) = (f.slab(false).unwrap(), f.slab(true).unwrap());
        let pads = f.keys;
        f.save(|g, t| {
            stand(g, &one, path(&left, t), C(0x8a5a4a, 1.), 1. - 0.45 * lit * part(t, 6.2, 7.6));
            stand(g, &two, path(&right, t), C(0x3a6fd8, 1.), 1.);
            g.grad(r(0., 700., 1920., 380.), 0., (0., 700.), (0., 900.), &[(0., BLACK.a(0.)), (1., BLACK.a(0.9))]);
            title(g, "Гайды на втором экране.", 960., 78., show(t, 0.3, 2.7), 1.);
            title(g, "Два нажатия, и геймпад уже там.", 960., 62., show(t, 7.2, 11.9), 1.);
            gamepad(g, 960., 900., 118., &pads, show(t, 2.4, 7.2))
        })?
    }
    Ok(())
}
/// Нарисованная страница вместо чужого сайта
fn page(g: &mut G, b: R, hero: &ID2D1Bitmap1, name: &str, y: f32) {
    g.clip(b);
    g.rect(b, 0., C(0x14171d, 1.));
    let (x, mut y) = (b.x + 330., b.y + 70. - y);
    let w = b.w - 660.;
    g.text(&format!("{name}: прохождение"), x, y, 42., 700, WHITE, w + 200., Al::L);
    g.text("Советы для начала", x, y + 56., 25., 450, WHITE.a(0.55), w, Al::L);
    y += 110.;
    g.image(hero, r(x, y, w, w * 0.42), 18., 1.);
    y += w * 0.42 + 30.;
    for (h, s) in [
        ("1. Осмотритесь", "Обыскивайте ящики и шкафы: из найденного собирают предметы, которые помогут в бою."),
        ("2. Думайте о позиции", "Бой идёт по клеткам. Встаньте так, чтобы задеть сразу нескольких противников."),
        ("3. Меняйте команду", "У каждого героя свои умения. Подбирайте отряд под противника."),
    ] {
        g.text(h, x, y + 20., 32., 650, WHITE, w, Al::L);
        g.para(s, x, y + 50., 25., 400, WHITE.a(0.78), w, 3);
        y += 160.
    }
    g.unclip()
}
unsafe fn end(f: &mut Film) -> Any<()> {
    while f.t() < 12. {
        f.save(|g, t| {
            let a = show(t, 0.1, 3.);
            g.radial(g.full(), 960., 470., 700., &[(0., C(0x2f62d8, 0.28 * a)), (1., C(0x2f62d8, 0.))]);
            title(g, "0,1 %", 450., 250., a, 1.);
            small(g, "одного ядра процессора, пока вы играете", 640., show(t, 0.4, 3.));
            let a = show(t, 3., 5.);
            title(g, "Один файл. 5,5 МБ.", 480., 116., a, 1.);
            small(g, "Без установки и лишних служб", 610., show(t, 3.3, 5.));
            title(g, "Целиком на Rust.", 540., 128., show(t, 5., 6.9), 1.);
            let a = part(t, 6.9, 7.6) * (1. - part(t, 11.2, 12.));
            if t > 6.8 {
                let k = 1. + 0.02 * (t - 7.);
                g.push(k, 960., 540., 0., 0., 1.);
                sign(g, 960., 390., 112., t - 6.9, a);
                g.text("Orbit", 960., 668., 118., 700, C(0xf5f5f7, a * part(t, 7.6, 8.3)), 900., Al::M);
                g.text("Бесплатно. Открытый код на GitHub.", 960., 790., 36., 500, C(0xa1a1a8, a * part(t, 8.1, 8.8)), 1400., Al::M);
                g.pop()
            }
        })?
    }
    Ok(())
}
