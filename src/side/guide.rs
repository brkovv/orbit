//! Оформление гайдов на втором экране: полоска, стартовая страница и рамка вокруг сайта
//! в стиле выбранного вида. Рисует главное окно, сам сайт показывает web.rs.
use super::*;
use crate::caps;
use crate::web::{self, View, PAGES};

/// Что нажали на оформлении
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Btn {
    /// Плитка стартовой страницы или раздел наверху
    Page(usize),
    Home,
    Back,
    /// Обновить страницу магазина
    Again,
    Zoom(i32),
    Close,
}
const INKS: [u32; 7] = [0x5b8cff, 0x2fb380, 0xa06bff, 0xff4f5a, 0xff9f2e, 0xe9b824, 0x3aa7f5];
const TABS: [&str; 6] = ["", "Прохождение", "Руководства", "Видео", "Карта", "Достижение"];
/// Весь холст в координатах 1080 и масштаб
fn canvas(w: i32, h: i32) -> (R, f32) {
    let k = (w as f32 / W).min(h as f32 / H);
    let (fw, fh) = (w as f32 / k, h as f32 / k);
    (r((W - fw) / 2., (H - fh) / 2., fw, fh), k)
}
/// Поля вокруг сайта: сверху, по бокам, снизу
fn edges(look: usize) -> (f32, f32, f32) {
    match look {
        0 => (108., 34., 78.),
        1 => (104., 0., 78.),
        2 => (108., 34., 78.),
        3 => (134., 54., 80.),
        4 => (122., 64., 84.),
        _ => (126., 56., 80.),
    }
}
fn place_of(look: usize, f: R) -> R {
    let (t, s, b) = edges(look);
    r(f.x + s, f.y + t, f.w - 2. * s, f.h - t - b)
}
/// Где на мониторе лежит сам сайт, в точках окна
pub fn area(look: usize, w: i32, h: i32) -> RECT {
    let (f, k) = canvas(w, h);
    let b = place_of(look, f);
    let p = |v: f32| (v * k).round() as i32;
    RECT { left: p(b.x - f.x), top: p(b.y - f.y), right: p(b.x - f.x + b.w), bottom: p(b.y - f.y + b.h) }
}
#[derive(Default)]
pub struct Guide {
    surf: Option<(isize, Surface)>,
    hits: Vec<(R, Btn)>,
    pub focus: usize,
    ring: [Spring; 4],
    over: Option<Btn>,
    load: Option<Loader>,
    pics: HashMap<String, ID2D1Bitmap1>,
    hue: u32,
    born: Option<Instant>,
    /// Когда рисовали и что было на экране
    drawn: Option<Instant>,
    seen: String,
    home_at: Option<Instant>,
}
impl Guide {
    /// Плитки: продолжить, разделы и поиск
    fn tiles(v: &View) -> Vec<usize> {
        (0..PAGES.len()).filter(|n| *n > 0 || v.saved).collect()
    }
    fn cols(look: usize) -> i32 {
        if look == 3 || look == 5 { 1 } else { 4 }
    }
    /// hit — кнопки геймпада, если он сейчас управляет вторым экраном
    pub fn tick(&mut self, g: &mut G, d: &Data, pad: Option<u16>) -> Vec<Btn> {
        let Some(v) = web::view() else {
            if self.surf.is_some() {
                *self = Self::default()
            }
            return vec![];
        };
        let mut out = vec![];
        if v.h == 0 {
            return out;
        }
        let (_, k) = canvas(v.mon.w, v.mon.h);
        let (ox, oy) = ((v.mon.w as f32 - W * k) / 2., (v.mon.h as f32 - H * k) / 2.);
        let mut dirty = false;
        let list = Self::tiles(&v);
        for (x, y, click) in web::mouse() {
            let at = ((x - ox) / k, (y - oy) / k);
            let on = self.hits.iter().rev().find(|h| h.0.has(at.0, at.1)).map(|h| h.1);
            if on != self.over {
                self.over = on;
                dirty = true;
                if let Some(Btn::Page(n)) = on.filter(|_| v.home) {
                    self.focus = list.iter().position(|x| *x == n).unwrap_or(self.focus)
                }
            }
            if let Some(b) = on.filter(|_| click) {
                out.push(b)
            }
        }
        self.focus = self.focus.min(list.len() - 1);
        if let Some(hit) = pad.filter(|h| v.home && *h != 0) {
            let c = Self::cols(d.look);
            let step = (hit >> 3 & 1) as i32 - (hit >> 2 & 1) as i32 + c * ((hit >> 1 & 1) as i32 - (hit & 1) as i32);
            let to = self.focus as i32 + step;
            if step != 0 {
                if (0..list.len() as i32).contains(&to) {
                    self.focus = to as usize
                } else if step == c && self.focus as i32 / c < (list.len() as i32 - 1) / c {
                    // нижний ряд короче верхнего
                    self.focus = list.len() - 1
                }
                self.over = None;
                dirty = true
            }
            if hit & pad::A != 0 {
                out.push(Btn::Page(list[self.focus]))
            }
        }
        dirty |= self.feed(g);
        let now = format!("{} {} {} {} {} {} {} {:?} {} {:?}", v.home, v.cur, v.title, v.loading, v.id, d.look, pad.is_some(), d.wave, ui::clock(), caps::now());
        if now != self.seen {
            if v.home != self.seen.starts_with("true") {
                self.home_at = Some(Instant::now())
            }
            self.seen = now;
            dirty = true
        }
        // движение есть только на стартовой странице и пока сайт открывается; рядом с сайтом всё стоит
        let since = self.drawn.map_or(u128::MAX, |t| t.elapsed().as_millis());
        let alive = v.home && pad.is_some() || v.loading;
        let ring = self.ring.iter().any(|s| (s.v - s.to).abs() > 0.4 || s.vel().abs() > 4.);
        if !(dirty || ring && since >= 15 || alive && since >= 33) {
            return out;
        }
        if self.surf.as_ref().is_none_or(|s| s.0 != v.h) {
            self.surf = g.surface(HWND(v.h as _), v.mon.w as u32, v.mon.h as u32).ok().map(|s| (v.h, s))
        }
        let Some((h, s)) = self.surf.take() else { return out };
        let dt = self.drawn.map_or(0.016, |t| t.elapsed().as_secs_f32()).min(0.05);
        self.drawn = Some(Instant::now());
        g.begin_on(&s, Some(BLACK));
        self.paint(g, &v, d, pad.is_some(), dt);
        // окно закрыли посреди кадра — не беда, в следующий раз его уже не будет
        if g.end().is_ok() && g.present(&s).is_ok() {
            web::dressed();
            self.surf = Some((h, s))
        }
        out
    }
    /// Забирает загруженные картинки
    pub fn feed(&mut self, g: &G) -> bool {
        let mut new = false;
        while let Some(p) = self.load.as_ref().and_then(|l| l.take()) {
            if let Ok(b) = g.upload(&p.px, p.w, p.h) {
                if p.key.starts_with('h') {
                    self.hue = p.hue
                }
                self.pics.insert(p.key, b);
                new = true
            }
        }
        new
    }
    fn pic(&mut self, key: String, src: Src) -> Option<ID2D1Bitmap1> {
        if let Some(b) = self.pics.get(&key) {
            return Some(b.clone());
        }
        self.load.get_or_insert_with(Loader::new).ask(&key, src);
        None
    }
    pub fn paint(&mut self, g: &mut G, v: &View, d: &Data, pad: bool, dt: f32) {
        let t = self.born.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
        let hue = if self.hue == 0 { 0x3f6fb5 } else { self.hue };
        // рядом с сайтом фон стоит на месте
        let st = St { look: d.look, t: if v.home { t + 9. } else { 9. }, hue: C(hue, 1.), wave: C(d.wave.0, 1.), live: Default::default() };
        let f = g.full();
        let hero = [&v.game.hero, &v.game.art].into_iter().find(|p| !p.as_os_str().is_empty()).cloned();
        let hero = hero.and_then(|p| self.pic(format!("h{}", v.id), Src::File(p, 1920)));
        match d.look {
            1 => {
                g.rect(f, 0., C(0x2b2c30, 1.));
                if let Some(b) = hero.filter(|_| v.home) {
                    g.drift(&b, f, 0.16)
                }
            }
            0 | 2 => st.wall(g, d, hero.map(|b| (b, if d.look == 2 { 0.3 } else if v.home { 0.62 } else { 0.4 })).into_iter().collect(), 1),
            // у PlayStation 2 без кристаллов: по ним плохо читать
            _ => st.wall(g, d, vec![], if d.look == 5 { 2 } else { 1 }),
        }
        self.hits.clear();
        self.bar(g, &st, v, f);
        if v.home {
            let k = ease(self.home_at.map_or(1., |t| t.elapsed().as_secs_f32() / 0.4));
            g.push(1., 0., 0., 0., 26. * (1. - k), k);
            match d.look {
                3 => self.home_three(g, &st, v, dt),
                5 => self.home_two(g, &st, v),
                _ => self.home_grid(g, &st, v, dt),
            }
            g.pop()
        } else {
            let b = place_of(d.look, f);
            match d.look {
                1 => g.rect(r(b.x, b.y - 1.5, b.w, b.h + 3.), 0., WHITE.a(0.3)),
                2 | 0 => {
                    g.shadow(b.dy(8.), 6., 34., BLACK.a(0.5));
                    g.stroke(b.grow(1.), 3., 2., WHITE.a(0.2))
                }
                3 => g.stroke(b.grow(1.), 2., 2., WHITE.a(0.55)),
                4 => {
                    g.shadow(b.dy(8.), 0., 30., BLACK.a(0.6));
                    g.rect(b.grow(5.), 0., C(0xd9dfdf, 1.));
                }
                _ => {
                    g.radial(b.grow(60.), b.cx(), b.cy(), b.w * 0.6, &[(0.7, C(0x6f7fff, 0.22)), (1., C(0x6f7fff, 0.))]);
                    g.stroke(b.grow(1.5), 2., 2.5, C(0xb9c4ff, 0.75))
                }
            }
            g.rect(b, 0., C(0x14171d, 1.));
            if v.loading {
                let a = t * 0.9;
                if d.look == 5 {
                    ps2::orbs(g, b.cx(), b.cy() - 30., 70., t, 1.)
                } else {
                    g.arc(b.cx(), b.cy() - 30., 34., 5., 0., 1., WHITE.a(0.14));
                    g.arc(b.cx(), b.cy() - 30., 34., 5., a, a + 0.28, st.accent())
                }
                st.say(g, "Открываю страницу", b.cx(), b.cy() + 60., 26., WHITE.a(0.8), Al::M);
            }
        }
        let y = f.y + f.h - 38.;
        let hints = |g: &mut G, v: &caps::Hints, y: f32| {
            caps::line(g, caps::now(), v, (W / 2., y), Al::M, 1., WHITE.a(0.85), false);
        };
        if !pad {
            hints(g, &[(vec!["view", "Y"], "Управлять с джойстика")], y)
        } else if v.shop {
            hints(g, &[(vec!["A"], "Нажать"), (vec!["B"], "Назад"), (vec!["X"], "Поиск"), (vec!["Y"], "Клавиатура"), (vec!["LB", "RB"], "Обновить"), (vec!["LT", "RT"], "Листать"), (vec!["menu"], "В Orbit")], y)
        } else if v.home {
            hints(g, &[(vec!["A"], "Открыть"), (vec!["Y"], "Убрать гайд"), (vec!["B"], "В игру")], y)
        } else {
            hints(g, &[(vec!["A"], "Нажать"), (vec!["B"], "Назад"), (vec!["X"], "Поиск"), (vec!["Y"], "Клавиатура"), (vec!["LB", "RB"], "Разделы"), (vec!["LT", "RT"], "Листать"), (vec!["menu"], "В игру")], y)
        }
    }
    /// Полоска сверху: домой, назад, разделы, справа размер, закрыть и часы
    fn bar(&mut self, g: &mut G, st: &St, v: &View, f: R) {
        let look = st.look;
        let (top, side, _) = edges(look);
        let y = f.y + top / 2.;
        let (l, e) = (f.x + side.max(34.), f.x + f.w - side.max(34.));
        match look {
            4 => {
                g.grad(r(f.x, f.y, f.w, top - 16.), 0., (0., f.y), (0., f.y + top), &[(0., C(0x4a524c, 0.9)), (1., C(0x1c211d, 0.9))]);
                g.rect(r(f.x, f.y + top - 19., f.w, 3.), 0., C(0x14961a, 1.))
            }
            3 => {
                g.grad(r(f.x, f.y + top - 12., f.w, 1.5), 0., (f.x, 0.), (f.x + f.w, 0.), &[(0., WHITE.a(0.)), (0.5, WHITE.a(0.4)), (1., WHITE.a(0.))]);
            }
            _ => {}
        }
        let y = if look == 4 { y - 8. } else { y };
        let mut x = l;
        if v.home {
            let s = if look == 4 { "гайды" } else { "Гайды" };
            st.say(g, s, x, y, 38., if look == 5 { ps2::PALE } else { WHITE }, Al::L);
        } else {
            for (b, ch) in [(Btn::Home, '\u{E80F}'), (Btn::Back, '\u{E72B}'), (Btn::Again, '\u{E72C}')].into_iter().take(2 + v.shop as usize) {
                self.knob(g, st, x + 28., y, b, ch);
                x += 66.
            }
            x += 14.;
            if v.shop {
                // замок только у защищённой страницы: здесь платят
                if !v.title.is_empty() && !v.title.starts_with("http://") {
                    g.glyph('\u{E72E}', x + 12., y, 24., WHITE);
                    x += 40.
                }
                g.text(&v.title, x, y, 27., 600, WHITE, 900., Al::L);
            } else {
                for n in 1..TABS.len() {
                    x += self.tab(g, st, v, n, x, y)
                }
            }
        }
        let mut q = e;
        q -= st.say(g, &ui::clock(), q, y, 32., WHITE, Al::R) + 26.;
        let v2: &[(Btn, char)] = if v.home { &[(Btn::Close, '\u{E711}')] } else { &[(Btn::Close, '\u{E711}'), (Btn::Zoom(1), '\u{E8A3}'), (Btn::Zoom(-1), '\u{E71F}')] };
        for (b, ch) in v2 {
            self.knob(g, st, q - 28., y, *b, *ch);
            q -= 66.
        }
        let room = q - x - 60.;
        if !v.home && !v.shop && room > 160. && !v.title.is_empty() {
            g.text(&v.title, q - 14., y, 19., 500, WHITE.a(0.55), room, Al::R);
        }
    }
    fn knob(&mut self, g: &mut G, st: &St, x: f32, y: f32, b: Btn, ch: char) {
        let on = self.over == Some(b);
        let q = r(x - 28., y - 28., 56., 56.);
        let rad = match st.look {
            0 | 2 => 28.,
            1 => 28.,
            3 => 6.,
            _ => 0.,
        };
        let ink = match (st.look, on) {
            (3 | 5, _) => {
                if on {
                    g.radial(q.grow(14.), x, y, 42., &[(0., st.accent().a(0.5)), (1., st.accent().a(0.))])
                }
                WHITE.a(if on { 1. } else { 0.75 })
            }
            (4, _) => {
                g.rect(q, 0., if on { C(0x14961a, 1.) } else { WHITE.a(0.1) });
                WHITE
            }
            (1, _) => {
                g.rect(q, rad, C(0x47494f, 1.));
                if on { C(0x00c3e3, 1.) } else { WHITE }
            }
            _ => {
                g.rect(q, rad, if on { WHITE } else { WHITE.a(0.14) });
                if on { C(0x0d1119, 1.) } else { WHITE }
            }
        };
        g.glyph(ch, x, y, 24., ink);
        self.hits.push((q, b))
    }
    /// Раздел наверху. Возвращает занятую ширину.
    fn tab(&mut self, g: &mut G, st: &St, v: &View, n: usize, x: f32, y: f32) -> f32 {
        let (name, ch) = (TABS[n], PAGES[n].1);
        let b = Btn::Page(n);
        let (cur, hot) = (v.cur == n, self.over == Some(b));
        let a = if cur { 1. } else if hot { 0.9 } else { 0.6 };
        match st.look {
            3 => {
                // значок и подпись под ним, как в ряду разделов
                let w = 138.;
                let q = r(x, y - 52., w, 104.);
                if cur {
                    g.radial(q.grow(20.), q.cx(), y - 12., 70., &[(0., WHITE.a(0.22)), (1., WHITE.a(0.))])
                }
                g.glyph(ch, q.cx(), y - 14., if cur { 44. } else { 34. }, WHITE.a(a));
                g.text(name, q.cx(), y + 28., 18., 550, WHITE.a(if cur || hot { 1. } else { 0.55 }), w, Al::M);
                self.hits.push((q, b));
                w + 6.
            }
            4 => {
                let w = g.width(name, 25., 400) + 44.;
                let q = r(x, y - 32., w, 64.);
                if cur {
                    g.grad(q, 0., (0., q.y), (0., q.y + q.h), &[(0., C(0x3cb043, 1.)), (1., C(0x12821a, 1.))])
                } else {
                    g.rect(q, 0., WHITE.a(if hot { 0.2 } else { 0.08 }))
                }
                g.text(name, q.cx(), y, 25., 400, WHITE.a(if cur || hot { 1. } else { 0.75 }), w, Al::M);
                self.hits.push((q, b));
                w + 4.
            }
            5 => {
                let w = ps2::say(g, name, x + 10., y, 25., if cur { ps2::BLUE } else if hot { WHITE } else { C(0x8d92a0, 1.) }, Al::L);
                self.hits.push((r(x, y - 30., w + 20., 60.), b));
                w + 44.
            }
            1 => {
                let w = g.width(name, 23., 550);
                let c = C(0x00c3e3, 1.);
                g.text(name, x + 12., y, 23., 550, if cur { c } else { WHITE.a(if hot { 1. } else { 0.75 }) }, 300., Al::L);
                if cur {
                    g.rect(r(x + 12., y + 24., w, 4.), 2., c)
                }
                self.hits.push((r(x, y - 32., w + 24., 64.), b));
                w + 38.
            }
            2 => {
                let w = g.width(name, 23., 550) + 44.;
                let q = r(x, y - 27., w, 54.);
                g.rect(q, 14., WHITE.a(if cur { 0.2 } else if hot { 0.1 } else { 0. }));
                g.text(name, q.cx(), y, 23., 550, WHITE.a(if cur || hot { 1. } else { 0.62 }), 300., Al::M);
                self.hits.push((q, b));
                w + 8.
            }
            _ => {
                let w = g.width(name, 21., 600) + 72.;
                let q = r(x, y - 28., w, 56.);
                let own = st.look == 0;
                g.rect(q, 28., if cur { WHITE } else { WHITE.a(if hot { 0.24 } else { 0.1 }) });
                let ink = if cur { C(0x0d1119, 1.) } else { WHITE.a(0.92) };
                g.glyph(ch, x + 30., y, 21., if own { C(INKS[n], 1.).mix(if cur { BLACK } else { WHITE }, if cur { 0.1 } else { 0.25 }) } else { ink });
                g.text(name, x + 50., y, 21., 600, ink, 300., Al::L);
                self.hits.push((q, b));
                w + 10.
            }
        }
    }
    /// Значок плитки: у «Следующего достижения» его собственная картинка
    fn mark(&mut self, g: &mut G, v: &View, n: usize, b: R, rad: f32, ink: C) {
        if let Some(a) = v.next.as_ref().filter(|_| n == 5) {
            let name = pale(a);
            if let Some(t) = self.pic(format!("b{name}"), Src::Badge(v.game.app, name.clone())) {
                return g.image(&t, b, rad, 1.);
            }
        }
        g.glyph(PAGES[n].1, b.cx(), b.cy(), b.w * 0.58, ink)
    }
    fn words(v: &View, n: usize) -> (String, String) {
        let (t, _, s) = PAGES[n];
        match (n, &v.next) {
            (5, Some(a)) => (t.into(), a.name.clone()),
            _ => (t.into(), s.into()),
        }
    }
    fn follow(&mut self, to: R, dt: f32) -> R {
        for (s, v) in self.ring.iter_mut().zip([to.x, to.y, to.w, to.h]) {
            if s.v < 1. {
                s.set(v)
            }
            s.to = v;
            s.step(dt, 520., 0.9);
        }
        let v = self.ring.map(|s| s.v);
        r(v[0], v[1], v[2], v[3])
    }
    /// «Карточки», «Консоль», PlayStation 5 и Xbox 360: крупные плитки
    fn home_grid(&mut self, g: &mut G, st: &St, v: &View, dt: f32) {
        let look = st.look;
        let list = Self::tiles(v);
        let (x0, gap, w, h) = (96., 24., 414., 268.);
        let sub = if look == 4 { "что открыть рядом с игрой" } else { "Что открыть рядом с игрой" };
        st.say(g, &v.game.name, x0, 206., if look == 4 { 64. } else { 58. }, WHITE, Al::L);
        g.text(sub, x0 + 2., 268., 24., if look == 4 { 350 } else { 450 }, WHITE.a(0.72), 1200., Al::L);
        let rad = match look {
            0 => 34.,
            2 => 20.,
            1 => 6.,
            _ => 0.,
        };
        let at = |k: usize| r(x0 + (k % 4) as f32 * (w + gap), 336. + (k / 4) as f32 * (h + gap), w, h);
        for (k, n) in list.iter().enumerate() {
            let (b, on) = (at(k), k == self.focus);
            let c = C(INKS[*n], 1.);
            let (mut ink, mut dim) = (WHITE, WHITE.a(0.66));
            match look {
                4 => {
                    if on {
                        g.grad(b, 0., (0., b.y), (0., b.y + b.h), &[(0., C(0x3cb043, 1.)), (1., C(0x0f7a17, 1.))])
                    } else {
                        g.grad(b, 0., (0., b.y), (0., b.y + b.h), &[(0., C(0xf4f7f7, 1.)), (1., C(0xc9d1d2, 1.))]);
                        (ink, dim) = (C(0x1b1e1f, 1.), C(0x1b1e1f, 0.65))
                    }
                }
                1 => g.rect(b, rad, C(if on { 0x4a4c53 } else { 0x3a3c42 }, 0.97)),
                2 => {
                    g.rect(b, rad, C(0x121722, if on { 0.92 } else { 0.74 }));
                    g.stroke(b.grow(-0.75), rad, 1.5, WHITE.a(0.12))
                }
                _ => {
                    g.shadow(b.dy(12.), rad, 26., BLACK.a(0.4));
                    g.grad(b, rad, (b.x, b.y), (b.x + b.w, b.y + b.h), &[(0., c.mix(C(0x141a28, 1.), 0.55).a(0.95)), (1., C(0x10141f, 0.93))]);
                    g.grad_stroke(b.grow(-0.75), rad, 1.5, (b.x, b.y), (b.x + b.w, b.y + b.h), &[(0., WHITE.a(0.4)), (0.5, WHITE.a(0.08)), (1., WHITE.a(0.2))])
                }
            }
            let q = r(b.x + 28., b.y + 28., 92., 92.);
            match look {
                0 => {
                    g.grad(q, 26., (q.x, q.y), (q.x, q.y + q.h), &[(0., c.mix(WHITE, 0.22)), (1., c.mix(BLACK, 0.16))]);
                    self.mark(g, v, *n, q, 26., WHITE)
                }
                1 => {
                    g.rect(q, 46., C(0x47494f, 1.));
                    self.mark(g, v, *n, q, 46., if on { C(0x00c3e3, 1.) } else { WHITE })
                }
                2 => {
                    g.rect(q, 46., if on { WHITE } else { WHITE.a(0.12) });
                    self.mark(g, v, *n, q, 46., if on { C(0x0d1119, 1.) } else { WHITE })
                }
                _ => self.mark(g, v, *n, q, 0., ink),
            }
            let (t, s) = Self::words(v, *n);
            g.text(&t, b.x + 28., b.y + 170., 29., if look == 4 { 400 } else { 650 }, ink, w - 50., Al::L);
            g.para(&s, b.x + 28., b.y + 194., 20., 450, dim, w - 50., 2);
            self.hits.push((b, Btn::Page(*n)))
        }
        let b = self.follow(at(self.focus), dt);
        match look {
            4 => g.stroke(b.grow(3.), 0., 5., WHITE),
            1 => g.stroke(b.grow(6.), rad + 5., 5., C(0x00c3e3, 0.75 + 0.25 * (st.t * 3.).sin())),
            _ => g.stroke(b.grow(7.), rad + 7., 4., WHITE.a(0.96)),
        }
    }
    /// PlayStation 3: столбик пунктов поверх волны, справа обложка
    fn home_three(&mut self, g: &mut G, st: &St, v: &View, dt: f32) {
        let list = Self::tiles(v);
        st.say(g, &v.game.name, 150., 214., 46., WHITE, Al::L);
        let at = |k: usize| r(150., 278. + k as f32 * 96., 1000., 88.);
        let b = self.follow(at(self.focus), dt);
        let p = 0.85 + 0.15 * (st.t * 3.).sin();
        g.grad(b, 5., (b.x, 0.), (b.x + b.w, 0.), &[(0., WHITE.a(0.27 * p)), (1., WHITE.a(0.02))]);
        for y in [b.y, b.y + b.h - 1.5] {
            g.grad(r(b.x, y, b.w, 1.5), 0., (b.x, 0.), (b.x + b.w, 0.), &[(0., WHITE.a(0.7)), (1., WHITE.a(0.))])
        }
        for (k, n) in list.iter().enumerate() {
            let (c, on) = (at(k), k == self.focus);
            let s = if on { 62. } else { 46. };
            self.mark(g, v, *n, r(c.x + 60. - s / 2., c.cy() - s / 2., s, s), 5., WHITE.a(if on { 1. } else { 0.7 }));
            let (t, w) = Self::words(v, *n);
            g.text(&t, c.x + 126., c.cy() - if on { 13. } else { 0. }, if on { 29. } else { 25. }, if on { 600 } else { 450 }, WHITE.a(if on { 1. } else { 0.78 }), 800., Al::L);
            if on {
                g.text(&w, c.x + 126., c.cy() + 20., 19., 450, WHITE.a(0.8), 800., Al::L);
            }
            self.hits.push((c, Btn::Page(*n)))
        }
        self.cover(g, v, r(1330., 290., 400., 600.), 5.)
    }
    fn cover(&mut self, g: &mut G, v: &View, b: R, rad: f32) {
        if v.game.art.as_os_str().is_empty() {
            return;
        }
        if let Some(t) = self.pic(format!("a{}", v.id), Src::File(v.game.art.clone(), 800)) {
            g.shadow(b.dy(12.), rad, 34., BLACK.a(0.5));
            g.image(&t, b, rad, 1.);
            g.stroke(b.grow(-0.75), rad, 1.5, WHITE.a(0.4))
        }
    }
    /// PlayStation 2: огоньки и широкие надписи по центру
    fn home_two(&mut self, g: &mut G, st: &St, v: &View) {
        let list = Self::tiles(v);
        ps2::orbs(g, 430., 560., 160., st.t, 1.);
        let cx = 1180.;
        let name = v.game.name.clone();
        let s = (44. * 1150. / (g.width(&name, 44., 550) * 1.18)).min(44.);
        ps2::say(g, &name, cx, 216., s, ps2::GOLD, Al::M);
        let step = 84.;
        let top = 590. - list.len() as f32 * step / 2.;
        for (k, n) in list.iter().enumerate() {
            let (y, on) = (top + (k as f32 + 0.5) * step, k == self.focus);
            if on {
                g.radial(r(cx - 460., y - 60., 920., 120.), cx, y, 440., &[(0., C(0x4aa8e8, 0.16)), (1., C(0x4aa8e8, 0.))])
            }
            ps2::say(g, PAGES[*n].0, cx, y, 38., if on { C(0x8fdcff, 1.) } else { C(0x8a8e98, 1.) }, Al::M);
            self.hits.push((r(cx - 460., y - step / 2., 920., step), Btn::Page(*n)))
        }
        ps2::say(g, &Self::words(v, list[self.focus]).1, cx, 924., 25., ps2::PALE, Al::M);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn site_fits_every_monitor() {
        for look in 0..6 {
            for (w, h) in [(1920, 1080), (2560, 1440), (1366, 768), (3440, 1440), (1080, 1920), (1280, 1024)] {
                let a = area(look, w, h);
                assert!(a.left >= 0 && a.top > 40 && a.right <= w && a.bottom < h - 30, "{look} {w}x{h} {a:?}");
                assert!(a.right - a.left > w * 8 / 10 && a.bottom - a.top > h / 2, "{look} {w}x{h} {a:?}")
            }
        }
    }
}
