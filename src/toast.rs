//! Уведомление о достижении поверх игры. Окно прозрачно для мыши и не забирает фокус.
use crate::{gfx::*, load, multi, skin::{self, Look, TH, TW}, steam::Ach};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::mpsc::{channel, Receiver},
    time::Instant,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Direct2D::ID2D1Bitmap1, Gdi::*},
        UI::WindowsAndMessaging::*,
    },
};

pub const TIERS: [(C, C, &str); 4] = [
    (C(0xf0b48a, 1.), C(0xa8623a, 1.), "Бронза"),
    (C(0xf4f7fb, 1.), C(0x9aa7b8, 1.), "Серебро"),
    (C(0xffe28a, 1.), C(0xd99a1c, 1.), "Золото"),
    (C(0xd9ecff, 1.), C(0x7fa6e8, 1.), "Платина"),
];
type P = (f32, f32);
fn bez(a: P, b: P, c: P, d: P, t: f32) -> P {
    let u = 1. - t;
    let f = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3. * u * u * t * b + 3. * u * t * t * c + t * t * t * d;
    (f(a.0, b.0, c.0, d.0), f(a.1, b.1, c.1, d.1))
}
/// Кубок рисуется векторно, без картинок. У каждой ступени своя форма.
/// Координаты внутри — сетка 100x100, x отсчитывается от середины.
pub fn cup(g: &G, cx: f32, cy: f32, s: f32, tier: usize) {
    let tier = tier.min(3);
    if let Some(b) = &g.cups[tier] {
        g.contain(b, r(cx - s * 0.6, cy - s * 0.6, s * 1.2, s * 1.2), false, 1.);
        return;
    }
    let (hi, lo, _) = TIERS[tier];
    let k = s / 92.;
    // мелкий кубок без тонких деталей, иначе они сливаются
    let fine = s >= 34.;
    let n = if fine { 14 } else { 8 };
    let at = |p: &P| (cx + p.0 * k, cy + (p.1 - 50.) * k);
    let dark = lo.mix(BLACK, 0.42);
    let glare = hi.mix(WHITE, 0.72);
    // металл: блик слева от середины, тень к правому краю
    let metal = |v: &[P], w: f32| {
        let v: Vec<P> = v.iter().map(at).collect();
        g.poly_grad(
            &v,
            at(&(-w, 0.)),
            at(&(w, 0.)),
            &[(0., lo), (0.16, lo.mix(hi, 0.55)), (0.34, glare), (0.5, hi), (0.76, lo), (1., dark)],
        )
    };
    let mirror = |half: Vec<P>| -> Vec<P> {
        let left: Vec<P> = half.iter().rev().map(|p| (-p.0, p.1)).collect();
        half.into_iter().chain(left).collect()
    };
    let disc = |w: f32, h: f32, y: f32| -> Vec<P> {
        (0..28)
            .map(|i| {
                let (s, c) = (i as f32 / 28. * std::f32::consts::TAU).sin_cos();
                (c * w, y + s * h)
            })
            .collect()
    };
    // верх чаши и её полуширина
    let (top, wide) = [(16., 25.), (13., 26.), (10., 28.), (8., 27.)][tier];
    // ручки: лента переменной толщины вдоль кривой
    let wing = tier == 3;
    let grip = |a: P, b: P, c: P, d: P, w: f32| {
        for side in [-1., 1.] {
            let (mut one, mut two) = (vec![], vec![]);
            for i in 0..=n {
                let t = i as f32 / n as f32;
                let (p, q) = (bez(a, b, c, d, t), bez(a, b, c, d, (t + 0.02).min(1.02)));
                let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                let l = (dx * dx + dy * dy).sqrt().max(0.001);
                let w = w * (1. - if wing { 0.93 * t * t } else { 0.45 * t });
                one.push(((p.0 - dy / l * w) * side, p.1 + dx / l * w));
                two.push(((p.0 + dy / l * w) * side, p.1 - dx / l * w));
            }
            two.reverse();
            one.extend(two);
            let v: Vec<P> = one.iter().map(at).collect();
            let (u, z) = if side < 0. { (glare, lo) } else { (hi, dark) };
            let (u, z) = if wing { (lo.mix(dark, 0.4), if side < 0. { WHITE } else { hi }) } else { (u, z) };
            g.poly_grad(&v, at(&(0., a.1 - 4.)), at(&(0., d.1 + 4.)), &[(0., u), (0.45, u.mix(z, 0.5)), (1., z)])
        }
    };
    match tier {
        0 => grip((wide - 2., top + 7.), (41., top + 4.), (39., 42.), (15., 45.), 2.9),
        1 => grip((wide - 2., top + 5.), (48., top - 1.), (45., 46.), (14., 49.), 3.1),
        2 => {
            grip((wide - 2., top + 5.), (54., top - 5.), (48., 48.), (13., 51.), 3.3);
            if fine {
                grip((wide - 3., top + 15.), (40., top + 13.), (36., 38.), (24., 34.), 1.9)
            }
        }
        _ => {
            // платина: крылья вместо петель
            grip((14., 50.), (38., 47.), (45., 28.), (47., 6.), 4.6);
            grip((13., 53.), (31., 51.), (37., 37.), (38., 17.), 3.6)
        }
    }
    // чаша
    let bowl: Vec<P> = (0..=n).map(|i| bez((wide, top), (wide, 41.), (16., 55.), (4.4, 62.), i as f32 / n as f32)).collect();
    let bowl = mirror(bowl);
    metal(&bowl, wide);
    let v: Vec<P> = bowl.iter().map(at).collect();
    g.poly_grad(&v, at(&(0., top)), at(&(0., 62.)), &[(0., WHITE.a(0.14)), (0.35, WHITE.a(0.)), (1., dark.a(0.55))]);
    // край с видимым отверстием
    metal(&disc(wide + 1.8, 4.6, top), wide + 1.8);
    let v: Vec<P> = disc(wide - 2., 2.7, top + 0.3).iter().map(at).collect();
    g.poly_grad(&v, at(&(-wide, 0.)), at(&(wide, 0.)), &[(0., dark.mix(BLACK, 0.35)), (1., lo)]);
    // ножка и подставка
    metal(&mirror(vec![(4.4, 60.), (3.2, 68.), (3.6, 75.), (13., 82.)]), 9.);
    if fine {
        metal(&disc(6.4, 2.8, 68.), 6.4)
    }
    let plinth = if tier == 0 { 17. } else { 20. };
    metal(&[(-plinth, 81.), (plinth, 81.), (plinth, 87.), (-plinth, 87.)], plinth);
    metal(&[(-plinth - 5., 87.), (plinth + 5., 87.), (plinth + 5., 95.), (-plinth - 5., 95.)], plinth + 5.);
    if fine {
        g.line(&[at(&(-plinth - 4., 88.)), at(&(plinth + 2., 88.))], 1.3 * k, WHITE.a(0.45));
    }
    // знак на чаше: ромб у серебра, звезда у золота и платины
    let star = |y: f32, q: f32, inner: f32, rays: usize| -> Vec<P> {
        (0..rays * 2)
            .map(|i| {
                let (s, c) = (i as f32 * std::f32::consts::PI / rays as f32).sin_cos();
                let q = if i % 2 == 0 { q } else { q * inner };
                (s * q, y - c * q)
            })
            .collect()
    };
    if fine {
        let y = top + 20.;
        let emboss = |v: Vec<P>| {
            let low: Vec<P> = v.iter().map(|p| at(&(p.0 + 0.7, p.1 + 0.9))).collect();
            g.poly(&low, WHITE.a(0.55));
            let v: Vec<P> = v.iter().map(at).collect();
            g.poly_grad(&v, at(&(0., y - 10.)), at(&(0., y + 10.)), &[(0., dark), (1., lo)])
        };
        match tier {
            1 => emboss(star(y, 10., 0.72, 2)),
            2 => emboss(star(y, 10.5, 0.42, 5)),
            3 => emboss(star(y, 12.5, 0.34, 4)),
            _ => {}
        }
    }
    if tier == 3 {
        // искра
        let v: Vec<P> = star(15., if fine { 9. } else { 12. }, 0.2, 4).iter().map(|p| at(&(p.0 + 19., p.1))).collect();
        g.poly(&v, WHITE)
    }
}

/// Кубок за достижение, которого ещё нет
pub fn cup_left(g: &mut G, cx: f32, cy: f32, s: f32, tier: usize) {
    if let Some(b) = &g.cups[4] {
        // тёмный кубок на тёмном фоне держится на слабой подсветке
        g.radial(r(cx - s, cy - s, s * 2., s * 2.), cx, cy, s * 0.85, &[(0., C(0xdfe6f2, 0.26)), (1., C(0xdfe6f2, 0.))]);
        g.contain(b, r(cx - s * 0.6, cy - s * 0.6, s * 1.2, s * 1.2), false, 1.);
        return;
    }
    g.push(1., 0., 0., 0., 0., 0.3);
    cup(g, cx, cy, s, tier);
    g.pop()
}

struct One {
    ach: Ach,
    /// Обычное сообщение вместо достижения: значок и заголовок
    note: Option<(char, &'static str)>,
    icon: Receiver<Option<(Vec<u8>, u32, u32)>>,
    bmp: Option<ID2D1Bitmap1>,
    asked: Instant,
    start: Option<Instant>,
}
pub struct Toasts {
    pub h: HWND,
    pic: Option<ID2D1Bitmap1>,
    queue: VecDeque<One>,
    k: f32,
    look: Look,
    zoom: f32,
    /// На каком мониторе показывать; пусто — там же, где окно впереди
    on: String,
}

unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_NCHITTEST {
        return LRESULT(-1);
    }
    DefWindowProcW(h, m, w, l)
}
/// Отдаёт готовый кадр окну вместе с прозрачностью каждой точки.
pub unsafe fn show(h: HWND, px: &[u8], w: i32, hh: i32) -> Result<()> {
    let dc = CreateCompatibleDC(None);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -hh,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let ret = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).and_then(|b| {
        std::ptr::copy_nonoverlapping(px.as_ptr(), bits.cast(), px.len());
        let old = SelectObject(dc, b.into());
        let mix = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        let ret = UpdateLayeredWindow(
            h,
            None,
            None,
            Some(&SIZE { cx: w, cy: hh }),
            Some(dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&mix),
            ULW_ALPHA,
        );
        SelectObject(dc, old);
        let _ = DeleteObject(b.into());
        ret
    });
    let _ = DeleteDC(dc);
    ret
}
impl Toasts {
    pub fn new(inst: HINSTANCE) -> Result<Self> {
        unsafe {
            let cls = w!("OrbitToast");
            RegisterClassW(&WNDCLASSW {
                hInstance: inst,
                lpszClassName: cls,
                lpfnWndProc: Some(plain),
                ..Default::default()
            });
            let h = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                cls,
                w!("Orbit — достижение"),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                Some(inst),
                None,
            )?;
            Ok(Self {
                h,
                pic: None,
                queue: VecDeque::new(),
                k: 1.,
                look: Look::default(),
                zoom: 1.,
                on: String::new(),
            })
        }
    }
    pub fn setup(&mut self, look: Look, zoom: f32, on: String) {
        (self.look, self.zoom, self.on) = (look, zoom, on)
    }
    /// Убирает всё, что показывается: перед примером с новыми настройками
    pub fn clear(&mut self) {
        self.queue.clear();
        self.pic = None
    }
    pub fn push(&mut self, app: u32, ach: Ach) {
        let (tx, icon) = channel();
        let name = ach.icon.clone();
        std::thread::spawn(move || unsafe {
            use windows::Win32::System::Com::*;
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let pic = load::badge(app, &name).and_then(|p: PathBuf| load::decode(&p, 192));
            let _ = tx.send(pic);
        });
        self.queue.push_back(One {
            ach,
            note: None,
            icon,
            bmp: None,
            asked: Instant::now(),
            start: None,
        });
    }
    /// Сообщение в том же виде, что и достижение
    pub fn tell(&mut self, icon: char, head: &'static str, text: String) {
        self.queue.push_back(One {
            ach: Ach { name: text, ..Default::default() },
            note: Some((icon, head)),
            icon: channel().1,
            bmp: None,
            asked: Instant::now() - std::time::Duration::from_secs(5),
            start: None,
        });
    }
    pub fn busy(&self) -> bool {
        !self.queue.is_empty()
    }
    /// Рисует кадр. Возвращает true в момент появления нового уведомления (для звука).
    pub fn tick(&mut self, g: &mut G) -> Result<bool> {
        let Some(one) = self.queue.front_mut() else {
            return Ok(false);
        };
        let mut fresh = false;
        if one.start.is_none() {
            // иконку ждём недолго, дальше показываем кубок
            if let Ok(p) = one.icon.try_recv() {
                one.bmp = p.and_then(|(b, w, h)| g.upload(&b, w, h).ok());
            } else if one.asked.elapsed().as_millis() < 2500 {
                return Ok(false);
            }
            one.start = Some(Instant::now());
            fresh = true;
            // место и размер считаются заново: игра могла открыться на другом мониторе
            let m = if self.on.is_empty() { multi::front() } else { multi::named(&self.on) }.unwrap_or(multi::Mon { w: 1920, h: 1080, ..Default::default() });
            self.k = ((m.h as f32 / H).max(0.6) * self.zoom).min(m.w as f32 / TW);
            let (w, h) = ((TW * self.k) as i32, (TH * self.k) as i32);
            self.pic = Some(g.offscreen(w as u32, h as u32)?);
            let x = m.x + ((m.w - w) as f32 * (self.look.side + 1.) / 2.) as i32;
            let y = if self.look.low { m.y + m.h - h } else { m.y };
            unsafe {
                let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE);
            }
        }
        let t = one.start.unwrap().elapsed().as_secs_f32();
        let s = self.pic.as_ref().unwrap();
        g.begin(s, TW * self.k, TH * self.k, None);
        g.raw_scale(self.k);
        skin::draw(g, &self.look, &one.ach, one.bmp.as_ref(), one.note, t);
        g.end()?;
        let (px, w, h) = g.read(s)?;
        unsafe { show(self.h, &px, w as i32, h as i32)? };
        if fresh {
            unsafe {
                let _ = ShowWindow(self.h, SW_SHOWNOACTIVATE);
                let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        }
        if t > self.look.life {
            self.queue.pop_front();
            if self.queue.is_empty() {
                self.pic = None;
                unsafe {
                    let _ = ShowWindow(self.h, SW_HIDE);
                }
            }
        }
        Ok(fresh)
    }
}
