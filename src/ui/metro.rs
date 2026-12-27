//! Вид Xbox 360: страницы из плиток, широкий баннер и белые карточки игр.
use super::*;

pub const PAGES: [&str; 6] = ["главная", "профиль", "игры", "программы", "музыка", "настройки"];
/// Шаг между страницами, левый верхний угол плиток и их общая высота
const PITCH: f32 = 1421.;
const LEFT: f32 = 349.;
const TOP: f32 = 262.;
const HIGH: f32 = 596.;
const GAP: f32 = 7.;
const GREEN: C = C(0x14961a, 1.);
/// Карточки «Моих игр»
const CARD: f32 = 330.;
const STEP: f32 = 341.;
const DECKS: [&str; 3] = ["Мои игры", "Недавние", "Мои программы"];

#[derive(Clone, PartialEq, Debug)]
pub enum Side {
    Green(char),
    Hero(usize),
    App(usize),
    Song,
    Me,
}
#[derive(Clone, Debug)]
pub struct Slab {
    /// Место на странице, отсчёт от угла плиток
    pub b: R,
    pub side: Side,
    pub title: String,
    pub act: Act,
}
#[derive(Default)]
pub struct Metro {
    pub page: usize,
    pub ps: Spring,
    pub at: [usize; 6],
    /// Открытый ряд карточек
    pub deck: Option<usize>,
    pub ds: Spring,
    pub scroll: Spring,
    /// Что было выбрано до этого и когда выбор сменился
    pub was: (usize, usize),
    pub since: f32,
}
fn lit(c: C) -> (C, C) {
    (c.mix(WHITE, 0.13), c.mix(BLACK, 0.12))
}
/// Картинка заполняет место целиком, лишнее обрезается
pub fn cover(g: &mut G, b: &ID2D1Bitmap1, to: R, a: f32) {
    let s = unsafe { b.GetSize() };
    let k = (to.w / s.width).max(to.h / s.height);
    g.clip(to);
    g.image(b, r(to.cx() - s.width * k / 2., to.cy() - s.height * k / 2., s.width * k, s.height * k), 0., a);
    g.unclip()
}
impl Ui {
    pub(super) fn box360(&self) -> bool {
        self.p.layout == 4
    }
    /// Список под карточками и баннером
    pub(super) fn metro_ids(&mut self) {
        let t = match self.m.deck {
            Some(2) => return self.ids = self.pool(false),
            Some(n) => n,
            None => 1,
        };
        self.ids = self.pool(true);
        if t == 0 {
            let mut v = std::mem::take(&mut self.ids);
            self.order(&mut v);
            self.ids = v
        } else {
            self.ids.truncate(12)
        }
    }
    /// Игры или программы, кроме скрытых и не установленных
    pub(super) fn pool(&self, game: bool) -> Vec<usize> {
        (0..self.lib.len()).filter(|i| self.lib[*i].game == game && !self.lib[*i].absent && self.p.shelf(&self.lib[*i].id) & HIDDEN == 0).collect()
    }
    pub(super) fn slabs(&self, page: usize) -> Vec<Slab> {
        let col = |v: &[(char, &str, Act)]| -> Vec<Slab> {
            let h = (HIGH - GAP * (v.len() - 1) as f32) / v.len() as f32;
            v.iter().enumerate().map(|(n, (c, t, a))| Slab { b: r(0., n as f32 * (h + GAP), 262., h), side: Side::Green(*c), title: t.to_string(), act: a.clone() }).collect()
        };
        let wide = r(262. + GAP, 0., 957., HIGH);
        let hero = |n: usize| {
            let v = self.pool(true);
            v.get(n.min(v.len().saturating_sub(1))).map(|i| Slab { b: wide, side: Side::Hero(*i), title: self.lib[*i].name.clone(), act: Act::Launch(*i) })
        };
        match page {
            0 => {
                let mut v = col(&[('\u{E823}', "Недавние", Act::Deck(1)), ('\u{E8F1}', "Библиотека", Act::Open(Sheet::Library)), ('\u{E721}', "Поиск", Act::Open(Sheet::Search))]);
                v.extend(hero(0));
                v
            }
            1 => {
                let mut v = col(&[('\u{E734}', "Все достижения", Act::Open(Sheet::Stats)), ('\u{E735}', "Самые редкие", Act::StatOpen(1)), ('\u{E7C1}', "Почти получено", Act::StatOpen(2)), ('\u{E787}', "Неделя и год", Act::StatOpen(3))]);
                v.push(Slab { b: wide, side: Side::Me, title: String::new(), act: Act::Open(Sheet::Stats) });
                v
            }
            2 => {
                let mut v = col(&[('\u{E7FC}', "Мои игры", Act::Deck(0)), ('\u{E8B1}', "Случайная игра", Act::Random), ('\u{EDA2}', "Место на диске", Act::Open(Sheet::Disk))]);
                v.extend(hero(1));
                v
            }
            3 => {
                let mut v = col(&[('\u{E74C}', "Мои программы", Act::Deck(2)), ('\u{E710}', "Добавить", Act::Add), ('\u{E7F4}', "Рабочий стол", Act::Desktop)]);
                let (w, h) = ((wide.w - 2. * GAP) / 3., (HIGH - GAP) / 2.);
                for (n, i) in self.pool(false).into_iter().take(6).enumerate() {
                    let b = r(wide.x + (n % 3) as f32 * (w + GAP), (n / 3) as f32 * (h + GAP), w, h);
                    v.push(Slab { b, side: Side::App(i), title: self.lib[i].name.clone(), act: Act::Launch(i) })
                }
                v
            }
            4 => {
                let on = self.music.track.as_ref().is_some_and(|t| t.playing);
                let mut v = col(&[(if on { '\u{E769}' } else { '\u{E768}' }, if on { "Пауза" } else { "Играть" }, Act::Music(0)), ('\u{E893}', "Следующая", Act::Music(1)), ('\u{E892}', "Предыдущая", Act::Music(2))]);
                v.push(Slab { b: wide, side: Side::Song, title: String::new(), act: Act::Music(0) });
                v
            }
            _ => [
                ('\u{E713}', "Система", Act::Open(Sheet::System)),
                ('\u{E790}', "Оформление", Act::Open(Sheet::Look)),
                ('\u{EA8F}', "Уведомления", Act::Open(Sheet::Toasts)),
                ('\u{E9E9}', "Быстрые настройки", Act::Open(Sheet::Quick)),
                ('\u{E7F4}', "Экран и звук", Act::Open(Sheet::Output)),
                ('\u{E7FC}', "Кнопки", Act::Open(Sheet::Keys)),
                ('\u{E945}', "Запуск Windows", Act::Open(Sheet::Startup)),
                ('\u{E7E8}', "Выключение", Act::Open(Sheet::Power)),
            ]
            .into_iter()
            .enumerate()
            .map(|(n, (c, t, act))| {
                let (w, h) = ((262. + GAP + 957. - 3. * GAP) / 4., (HIGH - GAP) / 2.);
                Slab { b: r((n % 4) as f32 * (w + GAP), (n / 4) as f32 * (h + GAP), w, h), side: Side::Green(c), title: t.into(), act }
            })
            .collect(),
        }
    }
    fn metro_focus(&mut self, n: usize) {
        let page = self.m.page;
        if self.m.at[page] != n {
            self.m.was = (page, self.m.at[page]);
            self.m.at[page] = n;
            self.m.since = self.t
        }
    }
    pub(super) fn metro_page(&mut self, n: usize) {
        self.m.page = n;
        self.m.ps.to = n as f32;
        self.m.since = self.t;
        self.moved = self.t;
        self.metro_ids();
        // баннер страницы игр показывает вторую по давности
        self.pos = if n == 2 { 1.min(self.ids.len().saturating_sub(1)) } else { 0 };
        if n == 1 {
            self.count()
        }
        self.sound(0)
    }
    pub(super) fn metro_deck(&mut self, n: Option<usize>) {
        self.m.deck = n;
        self.m.ds.to = n.is_some() as u32 as f32;
        self.m.scroll.set(0.);
        self.moved = self.t;
        self.since = self.t;
        self.metro_ids();
        self.pos = if n.is_none() && self.m.page == 2 { 1.min(self.ids.len().saturating_sub(1)) } else { 0 }
    }
    /// Игра или программа под выбором
    pub(super) fn metro_entry(&self) -> Option<usize> {
        if self.m.deck.is_some() {
            return self.cur();
        }
        match self.slabs(self.m.page).get(self.m.at[self.m.page])?.side {
            Side::Hero(i) | Side::App(i) => Some(i),
            _ => None,
        }
    }
    pub(super) fn metro_nav(&mut self, x: i32, y: i32) {
        if self.m.deck.is_some() {
            let n = (self.pos as i32 + x).clamp(0, self.ids.len().max(1) as i32 - 1) as usize;
            if n != self.pos {
                self.metro_card(n)
            }
            return;
        }
        let v = self.slabs(self.m.page);
        let at = self.m.at[self.m.page].min(v.len() - 1);
        let b = v[at].b;
        let best = v
            .iter()
            .enumerate()
            .filter(|(_, s)| match (x, y) {
                (1, _) => s.b.x >= b.x + b.w,
                (-1, _) => s.b.x + s.b.w <= b.x,
                (_, 1) => s.b.y >= b.y + b.h && s.b.x < b.x + b.w && s.b.x + s.b.w > b.x,
                _ => s.b.y + s.b.h <= b.y && s.b.x < b.x + b.w && s.b.x + s.b.w > b.x,
            })
            .min_by(|(_, p), (_, q)| {
                let far = |s: &Slab| if x != 0 { (s.b.cx() - b.cx()).abs() + 0.6 * (s.b.cy() - b.cy()).abs() } else { (s.b.cy() - b.cy()).abs() + 0.6 * (s.b.cx() - b.cx()).abs() };
                far(p).total_cmp(&far(q))
            })
            .map(|q| q.0);
        if let Some(n) = best {
            self.metro_focus(n);
            return self.sound(0);
        }
        let to = self.m.page as i32 + x;
        if x == 0 || !(0..PAGES.len() as i32).contains(&to) {
            return;
        }
        self.metro_page(to as usize);
        // вход на страницу с ближнего края, на той же высоте
        let v = self.slabs(to as usize);
        let edge = |s: &Slab| if x > 0 { s.b.x } else { -s.b.x - s.b.w };
        let near = v.iter().map(edge).fold(f32::MAX, f32::min);
        let n = v.iter().enumerate().filter(|(_, s)| edge(s) < near + 1.).min_by(|p, q| (p.1.b.cy() - b.cy()).abs().total_cmp(&(q.1.b.cy() - b.cy()).abs())).map_or(0, |q| q.0);
        self.metro_focus(n)
    }
    fn metro_card(&mut self, n: usize) {
        self.pos = n;
        self.moved = self.t;
        // выбор ходит по видимым карточкам, ряд сдвигается только на краю
        let first = self.m.scroll.to;
        self.m.scroll.to = first.clamp((n as f32 - 3.).max(0.), n as f32);
        self.sound(0)
    }
    pub(super) fn metro_spot(&mut self, n: usize) {
        if self.m.deck.is_some() {
            if n == self.pos {
                self.metro_ok()
            } else {
                self.metro_card(n)
            }
        } else {
            self.metro_focus(n);
            self.metro_ok()
        }
    }
    pub(super) fn metro_ok(&mut self) {
        if self.m.deck.is_some() {
            if let Some(i) = self.cur() {
                self.act(Act::Launch(i), 1)
            }
            return;
        }
        if let Some(s) = self.slabs(self.m.page).into_iter().nth(self.m.at[self.m.page]) {
            self.act(s.act, 1)
        }
    }
    pub(super) fn metro_back(&mut self) {
        if self.m.deck.is_some() {
            self.metro_deck(None);
            self.sound(2)
        } else if self.m.page != 0 {
            self.metro_page(0)
        }
    }
    pub(super) fn metro_button(&mut self, hit: u16, d: i32) {
        if d != 0 && self.m.deck.is_none() {
            let n = (self.m.page as i32 + d).clamp(0, PAGES.len() as i32 - 1) as usize;
            if n != self.m.page {
                self.metro_page(n)
            }
        } else if d != 0 {
            self.metro_nav(d * 4, 0)
        } else if hit & 32768 != 0 {
            if let Some(i) = self.metro_entry() {
                self.open(Sheet::More(i))
            }
        } else if hit & 16384 != 0 {
            if let Some(i) = self.metro_entry().filter(|i| self.lib[*i].game) {
                self.act(Act::Game(i), 1)
            }
        } else if hit & 16 != 0 {
            self.open(Sheet::Search)
        } else if hit & 64 != 0 {
            self.open(Sheet::Library)
        }
    }
    pub(super) fn metro_step(&mut self, dt: f32) -> bool {
        let mut m = self.m.ps.step(dt, 150., 1.);
        m |= self.m.ds.step(dt, 170., 1.);
        m |= self.m.scroll.step(dt, 190., 1.);
        m || self.t - self.m.since < 0.3
    }
    pub(super) fn metro_wall(&mut self, g: &mut G) {
        let f = g.full();
        // у каждой страницы свой оттенок, карточки игр на зелёном
        let hues = [0x3a4a22, 0x1c4a52, 0x24572a, 0x34472c, 0x5a2a58, 0x36206a];
        let v = self.m.ps.v.clamp(0., 5.);
        let n = v as usize;
        let c = C(hues[n], 1.).mix(C(hues[(n + 1).min(5)], 1.), v.fract()).mix(C(0x0d5a2c, 1.), self.m.ds.v.clamp(0., 1.));
        g.grad(f, 0., (f.x, f.y), (f.x, f.y + f.h), &[(0., c.mix(BLACK, 0.55)), (0.5, c.mix(BLACK, 0.35)), (1., C(0x050605, 1.))]);
        let own = self.p.own;
        if let Some(w) = self.walls.last() {
            if let Some(i) = if own { w.img.as_ref().or(w.blur.as_ref()) } else { w.blur.as_ref() } {
                g.image(i, f, 0., if own { 0.9 } else { 0.5 });
                g.rect(f, 0., c.mix(BLACK, 0.5).a(if own { 0.2 } else { 0.35 }))
            }
        }
        g.radial(f, f.cx(), f.y + f.h * 0.46, f.w * 0.62, &[(0., c.mix(WHITE, 0.25).a(0.34)), (0.6, c.a(0.12)), (1., c.a(0.))]);
        // косые полосы света
        for (x, w, a) in [(180., 210., 0.045), (560., 90., 0.035), (1240., 300., 0.04), (1650., 120., 0.05)] {
            g.poly_grad(&[(x + 260., f.y), (x + 260. + w, f.y), (x + w - 260., f.y + f.h), (x - 260., f.y + f.h)], (0., f.y), (0., f.y + f.h), &[(0., WHITE.a(a)), (0.7, WHITE.a(0.))]);
        }
        g.grad(f, 0., (0., f.y), (0., f.y + f.h), &[(0., BLACK.a(0.5)), (0.24, BLACK.a(0.05)), (0.72, BLACK.a(0.1)), (1., BLACK.a(0.78))])
    }
    fn slab(&mut self, g: &mut G, s: &Slab, b: R, on: f32) {
        match s.side {
            Side::Green(c) => {
                let (hi, lo) = lit(GREEN.mix(C(0x35c437, 1.), 0.55 * on));
                g.grad(b, 0., (b.x, b.y), (b.x + b.w * 0.4, b.y + b.h), &[(0., hi), (1., lo)]);
                let low = b.h < 170.;
                g.glyph(c, if low { b.x + b.w - 44. } else { b.cx() }, b.y + if low { 42. } else { b.h * 0.42 }, if low { 38. } else { 52. }, WHITE);
                g.text(&s.title, b.x + 14., b.y + b.h - 24., 22., 500, WHITE, b.w - 24., Al::L);
            }
            Side::App(i) => {
                let (hi, lo) = lit(C(0x2b302c, 1.).mix(GREEN, 0.75 * on));
                g.grad(b, 0., (b.x, b.y), (b.x + b.w * 0.4, b.y + b.h), &[(0., hi), (1., lo)]);
                let q = 124.;
                self.tile(g, i, r(b.cx() - q / 2., b.cy() - q / 2. - 18., q, q));
                g.text(&s.title, b.x + 14., b.y + b.h - 24., 22., 500, WHITE, b.w - 24., Al::L);
            }
            Side::Hero(i) => self.banner(g, i, b),
            Side::Song => {
                g.rect(b, 0., C(0x0b0d0b, 0.88));
                let q = r(b.x + 48., b.cy() - 190., 380., 380.);
                g.rect(q, 0., C(0x1d221d, 1.));
                match self.song.clone() {
                    Some((t, a)) if self.music.track.is_some() => g.image(&t, q, 0., a),
                    _ => g.glyph('\u{E8D6}', q.cx(), q.cy(), 130., WHITE.a(0.45)),
                }
                let x = q.x + q.w + 40.;
                match self.music.track.clone() {
                    Some(t) => {
                        g.text(if t.playing { "сейчас играет" } else { "пауза" }, x, q.y + 40., 24., 450, WHITE.a(0.6), 400., Al::L);
                        let y = q.y + 78. + g.para(&t.title, x, q.y + 74., 42., 600, WHITE, 440., 3);
                        g.text(&t.artist, x, y + 22., 27., 500, WHITE.a(0.85), 440., Al::L);
                        g.text(&t.app, x, y + 62., 21., 450, WHITE.a(0.55), 440., Al::L);
                    }
                    None => {
                        g.text("Ничего не играет", x, b.cy() - 20., 36., 600, WHITE, 440., Al::L);
                        g.para("Включите музыку в Spotify, браузере или другой программе", x, b.cy() + 12., 22., 450, WHITE.a(0.65), 430., 3);
                    }
                }
            }
            Side::Me => self.me(g, b),
        }
    }
    /// Баннер с последней игрой: в нём же играет её ролик
    fn banner(&mut self, g: &mut G, i: usize, b: R) {
        let e = self.lib[i].clone();
        g.rect(b, 0., C(0x0b0d0b, 1.));
        let src = [&e.hero, &e.art].into_iter().find(|p| !p.as_os_str().is_empty()).cloned();
        if let Some((t, a)) = src.and_then(|p| self.pic(&format!("m{i}"), || Src::File(p, 1280))) {
            cover(g, &t.b, b, a)
        }
        if self.clip.as_ref().is_some_and(|c| c.app == e.app) {
            if let Some((v, a)) = self.clip.as_ref().and_then(|c| c.show(self.t)) {
                cover(g, v, b, a)
            }
            g.clip(b);
            self.draw_reel(g, b);
            g.unclip()
        }
        g.grad(b, 0., (0., b.y), (0., b.y + b.h), &[(0., BLACK.a(0.05)), (0.5, BLACK.a(0.1)), (1., BLACK.a(0.86))]);
        match self.pics.get(&format!("l{i}")).cloned() {
            Some(t) => {
                g.contain(&t.b, r(b.x + 40., b.y + 230., 440., 190.), true, 1.);
            }
            None => {
                g.text(&e.name, b.x + 40., b.y + 380., 46., 650, WHITE, b.w - 80., Al::L);
            }
        }
        g.glyph('\u{E768}', b.x + 54., b.y + b.h - 92., 26., WHITE);
        g.text("Играть", b.x + 84., b.y + b.h - 92., 30., 600, WHITE, 300., Al::L);
        let mut say = vec![e.source.clone()];
        if e.app > 0 {
            say.push(hours(e.minutes));
            let inf = self.info_of(i);
            if !inf.ach.is_empty() {
                say.push(format!("достижения {} из {}", inf.done(), inf.ach.len()))
            }
        }
        g.text(&say.join("   ·   "), b.x + 40., b.y + b.h - 44., 22., 450, WHITE.a(0.8), b.w - 80., Al::L);
    }
    /// Профиль: уровень, очки, кубки и самые редкие достижения
    fn me(&mut self, g: &mut G, b: R) {
        g.rect(b, 0., C(0x0b0d0b, 0.6));
        let Some(s) = self.sum.clone() else {
            g.text("Считаю достижения…", b.x + 48., b.y + 70., 30., 450, WHITE.a(0.7), 600., Al::L);
            return;
        };
        let (n, have, need) = stats::level(s.points);
        let (cx, cy) = (b.x + 190., b.y + 210.);
        g.arc(cx, cy, 118., 14., 0., 1., WHITE.a(0.14));
        g.arc(cx, cy, 118., 14., 0., (have as f32 / need as f32).clamp(0.004, 1.), C(0x35c437, 1.));
        g.text(&n.to_string(), cx, cy - 8., 84., 650, WHITE, 220., Al::M);
        g.text("уровень", cx, cy + 50., 22., 450, WHITE.a(0.65), 200., Al::M);
        let x = b.x + 372.;
        g.text(&format!("{}", s.points), x, b.y + 122., 52., 600, WHITE, 400., Al::L);
        g.text("очков за достижения", x, b.y + 166., 22., 450, WHITE.a(0.65), 400., Al::L);
        for (n, c) in s.cups.iter().enumerate() {
            let x = x + 26. + (3 - n) as f32 * 132.;
            cup(g, x, b.y + 246., 58., n);
            g.text(&c.to_string(), x + 34., b.y + 246., 28., 600, WHITE, 90., Al::L);
        }
        g.text("Самые редкие", b.x + 48., b.y + 382., 24., 500, WHITE.a(0.75), 500., Al::L);
        for (n, a) in s.rare.iter().take(8).enumerate() {
            let q = r(b.x + 48. + n as f32 * 108., b.y + 414., 98., 98.);
            g.rect(q, 0., WHITE.a(0.1));
            let (app, name) = (a.app, a.a.icon.clone());
            if let Some((t, k)) = self.pic(&format!("b{app}/{name}"), || Src::Badge(app, name.clone())) {
                g.image(&t.b, q, 0., k)
            }
        }
        if let Some(a) = s.rare.first() {
            g.text(&format!("{}  ·  {}", a.a.name, a.game), b.x + 48., b.y + 548., 21., 450, WHITE.a(0.7), b.w - 96., Al::L);
        }
    }
    pub(super) fn draw_metro(&mut self, g: &mut G) {
        let f = g.full();
        let ds = self.m.ds.v.clamp(0., 1.);
        let live = self.stack.is_empty() && self.closing.is_none();
        // часы и заряд на месте имени игрока
        let now = clock();
        let w = g.text(&now, 1824., 82., 30., 500, WHITE, 200., Al::R);
        if let Some(p) = self.power {
            crate::panel::battery(g, 1824. - w - 30., 82., p);
        }
        if ds < 0.99 {
            g.push(1. - 0.06 * ds, W / 2., H / 2., -260. * ds, 0., 1. - ds);
            let mut x = 230.;
            for (n, s) in PAGES.iter().enumerate() {
                let on = (1. - (self.m.ps.v - n as f32).abs()).clamp(0., 1.);
                let w = g.text(s, x, 206., 35., if on > 0.5 { 500 } else { 350 }, WHITE.a(mix(0.42, 1., on)), 400., Al::L);
                if ds < 0.01 {
                    self.hit_as(r(x - 16., 176., w + 32., 60.), Act::Page(n), r(x - 14., 178., w + 28., 56.), 3.)
                }
                x += w + 52.
            }
            let mut top = None;
            for page in 0..PAGES.len() {
                let d = page as f32 - self.m.ps.v;
                let x0 = LEFT + d * PITCH;
                if x0 > f.x + f.w || x0 + 1226. < f.x {
                    continue;
                }
                let near = (1. - d.abs()).clamp(0., 1.);
                let v = self.slabs(page);
                let at = self.m.at[page].min(v.len() - 1);
                g.push(1., 0., 0., 0., 0., mix(0.42, 1., near));
                for (n, s) in v.iter().enumerate() {
                    let b = r(x0 + s.b.x, TOP + s.b.y, s.b.w, s.b.h);
                    let k = ease((self.t - self.m.since) / 0.16);
                    let k = if self.preview { 1. } else { k };
                    let on = if page != self.m.page { 0. } else if n == at { k } else if self.m.was == (page, n) { 1. - k } else { 0. };
                    if on > 0.01 && n == at {
                        top = Some((s.clone(), b, on, near))
                    } else {
                        self.slab(g, s, b.grow(6. * on), on)
                    }
                    if ds < 0.01 {
                        if page == self.m.page {
                            self.hit_as(b, Act::Spot(n), b, 2.)
                        } else {
                            self.hit_as(b, Act::Page(page), b, 0.)
                        }
                    }
                }
                g.pop()
            }
            // выбранная плитка поверх соседних, со светлой каймой
            if let Some((s, b, on, near)) = top {
                let q = b.grow(9. * on);
                g.push(1., 0., 0., 0., 0., near);
                g.shadow(q.dy(6.), 2., 26., BLACK.a(0.7 * on));
                self.slab(g, &s, q, on);
                g.stroke(q.grow(1.5), 0., 3., WHITE.a(0.92 * on));
                g.pop()
            }
            g.pop()
        }
        if ds > 0.01 {
            g.push(1., 0., 0., 420. * (1. - ds), 0., ds);
            self.draw_deck(g, live && ds > 0.9);
            g.pop()
        }
        if live {
            let mut v = vec![("A", if self.m.deck.is_some() { "Запустить" } else { "Выбрать" })];
            if self.m.deck.is_some() || self.m.page != 0 {
                v.push(("B", "Назад"))
            }
            if let Some(i) = self.metro_entry() {
                if self.lib[i].game {
                    v.push(("X", "Об игре"))
                }
                v.push(("Y", "Меню"))
            }
            v.push(("menu", "Поиск"));
            v.push(("view", "Быстрые настройки"));
            let mut x = 142.;
            for (k, s) in v {
                x += self.key(g, k, x, 1000.) + 12.;
                x += g.text(s, x, 1000., 21., 450, WHITE.a(0.9), 400., Al::L) + 38.
            }
        }
    }
    fn draw_deck(&mut self, g: &mut G, live: bool) {
        let f = g.full();
        let kind = self.m.deck.unwrap_or(0);
        let all = self.ids.len();
        g.text(DECKS[kind], 1824., 154., 42., 500, WHITE, 800., Al::R);
        g.text(&if all == 0 { "пусто".into() } else { format!("{} из {all}", self.pos + 1) }, 1824., 200., 24., 450, WHITE.a(0.8), 300., Al::R);
        if kind == 0 {
            let s = ["сначала недавние", "по времени в игре", "по названию"][self.p.sort.min(2)];
            g.text("порядок", 142., 164., 21., 450, WHITE.a(0.6), 300., Al::L);
            let w = g.text(s, 142., 198., 26., 500, WHITE.a(0.95), 500., Al::L);
            if live {
                self.hit_as(r(130., 146., w + 24., 76.), Act::Pref("sort"), r(130., 146., w + 24., 76.), 3.)
            }
        }
        // выбранная карточка рисуется последней
        let mut v: Vec<usize> = (0..all).filter(|n| *n != self.pos).collect();
        v.extend((all > 0).then_some(self.pos));
        for n in v {
            let on = n == self.pos;
            let b = r(142. + (n as f32 - self.m.scroll.v) * STEP, TOP - 6., CARD, HIGH + 6.);
            if b.x > f.x + f.w || b.x + b.w < f.x {
                continue;
            }
            let k = if on { if self.preview { 1. } else { ease((self.t - self.moved) / 0.16) } } else { 0. };
            let i = self.ids[n];
            let e = self.lib[i].clone();
            g.push(1. + 0.045 * k, b.cx(), b.cy(), 0., 0., 1.);
            g.shadow(b.dy(8.), 2., mix(14., 34., k), BLACK.a(0.6));
            g.rect(b, 0., C(0xe9ebe9, 1.).mix(WHITE, k));
            let q = r(b.x + 8., b.y + 8., b.w - 16., 440.);
            g.grad(q, 0., (0., q.y), (0., q.y + q.h), &[(0., C(0x8d918e, 1.)), (1., C(0x6d716e, 1.))]);
            match self.art(i).filter(|_| e.game && !e.art.as_os_str().is_empty()) {
                Some((t, a)) => cover(g, &t.b, q, a),
                None => {
                    let s = 170.;
                    self.tile(g, i, r(q.cx() - s / 2., q.cy() - s / 2., s, s))
                }
            }
            let ink = C(0x1b1e1b, 1.);
            g.para(&e.name, b.x + 14., b.y + 456., 24., 600, ink, b.w - 28., 2);
            let sub = if e.app > 0 { hours(e.minutes) } else { e.source.clone() };
            g.text(&sub, b.x + 14., b.y + b.h - 30., 20., 450, ink.a(0.7), b.w - 70., Al::L);
            g.glyph(if e.game { '\u{E7FC}' } else { '\u{E74C}' }, b.x + b.w - 28., b.y + b.h - 28., 22., ink.a(0.7));
            g.pop();
            if live {
                self.hit_as(b, Act::Spot(n), b, 2.)
            }
        }
    }
    /// Настройки: белый список слева, пояснение на серой панели справа
    pub(super) fn draw_list360(&mut self, g: &mut G, s: Sheet, v: f32, a: f32, live: bool, sel: usize) {
        let f = g.full();
        let rows = self.rows_of(s);
        let (title, help) = self.title_of(s);
        let title = if s == Sheet::Quick { "Быстрые настройки".to_string() } else { title };
        let (b, side) = (r(250., 176., 860., 716.), r(1110., 176., 560., 716.));
        g.grad(f.grow(100.), 0., (0., f.y), (0., f.y + f.h), &[(0., C(0x150c2b, 0.95 * a)), (0.55, C(0x0a0716, 0.95 * a)), (1., C(0x040309, 0.97 * a))]);
        g.push(1., 0., 0., 120. * (1. - v), 0., a);
        g.text(&title, 142., 108., 42., 500, WHITE, 1500., Al::L);
        g.grad(b, 0., (0., b.y), (0., b.y + b.h), &[(0., C(0xffffff, 1.)), (1., C(0xdfe5e6, 1.))]);
        g.grad(side, 0., (0., side.y), (0., side.y + side.h), &[(0., C(0xb4babb, 1.)), (1., C(0x7e8586, 1.))]);
        let (rh, step) = (70., 71.6);
        let max = (rows.len() as f32 * step - b.h).max(0.);
        if live {
            self.lscroll.to = (sel as f32 * step - (b.h - rh) / 2.).clamp(0., max);
            if self.lscroll.v == 0. && self.preview {
                self.lscroll.set(self.lscroll.to)
            }
        }
        let sy = self.lscroll.v;
        g.clip(b);
        self.view = Some(b);
        let pick = rows.get(sel).map(|q| (q.title.clone(), q.sub.clone(), if let Kind::Val(s) = &q.kind { s.clone() } else { String::new() }));
        for (n, mut q) in rows.into_iter().enumerate() {
            let c = r(b.x, b.y + n as f32 * step - sy, b.w, rh);
            if c.y > b.y + b.h || c.y + c.h < b.y {
                continue;
            }
            let on = live && n == sel;
            if live {
                self.hit_as(c, Act::Row(n), c, if q.act == Act::None { 0. } else { 1. })
            }
            if on {
                let (hi, lo) = lit(GREEN);
                g.grad(c, 0., (0., c.y), (0., c.y + c.h), &[(0., hi), (1., lo)])
            } else {
                g.rect(r(c.x, c.y + rh, c.w, 1.4), 0., C(0xc3cacb, 1.))
            }
            // пояснение показывает панель справа
            q.sub.clear();
            self.ink = if on { 2 } else { 1 };
            self.draw_row(g, q, c, on, true);
            self.ink = 0
        }
        g.unclip();
        self.view = None;
        if max > 0. {
            let t = b.h * b.h / (b.h + max);
            g.rect(r(b.x + b.w - 7., b.y + (b.h - t) * sy / max, 5., t), 0., C(0x8a9293, 1.))
        }
        let dark = C(0x16191a, 1.);
        if let Some((t, sub, val)) = pick {
            let mut y = side.y + 30.;
            y += g.para(&t, side.x + 30., y, 29., 600, dark, side.w - 60., 3) + 16.;
            if !val.is_empty() {
                g.text("Сейчас", side.x + 30., y + 14., 20., 500, dark.a(0.65), 300., Al::L);
                y += 34.;
                y += g.para(&val, side.x + 30., y, 26., 600, dark, side.w - 60., 2) + 18.
            }
            if !sub.is_empty() {
                y += g.para(&sub, side.x + 30., y, 22., 450, dark.a(0.85), side.w - 60., 7) + 18.
            }
            if !help.is_empty() {
                g.para(help, side.x + 30., y, 20., 450, dark.a(0.7), side.w - 60., 9);
            }
        }
        g.pop()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pages_and_cards() {
        let e = |n: usize, game| Entry { id: format!("e{n}"), name: format!("e{n}"), game, ..Default::default() };
        let mut u = Ui::new(Prefs { layout: 4, ..Default::default() }, (0..9).map(|n| e(n, n < 6)).collect());
        u.show = (2, 0., 0., false);
        // со всех плиток каждой страницы можно уйти вправо до последней и вернуться влево до первой
        for _ in 0..40 {
            u.nav(1, 0)
        }
        assert_eq!(u.m.page, PAGES.len() - 1);
        for _ in 0..40 {
            u.nav(-1, 0)
        }
        // слева три плитки столбцом: высота выбора сохраняется
        assert!(u.m.page == 0 && u.m.at[0] < 3);
        // плитки одной страницы не заходят друг на друга
        for p in 0..PAGES.len() {
            let v = u.slabs(p);
            for (n, a) in v.iter().enumerate() {
                assert!(a.b.x >= 0. && a.b.x + a.b.w < 1227. && a.b.y + a.b.h < HIGH + 1.);
                for b in &v[n + 1..] {
                    assert!(a.b.x + a.b.w <= b.b.x || b.b.x + b.b.w <= a.b.x || a.b.y + a.b.h <= b.b.y || b.b.y + b.b.h <= a.b.y)
                }
            }
        }
        // ряд карточек: выбранная всегда видна
        u.act(Act::Deck(0), 1);
        assert_eq!(u.ids.len(), 6);
        for n in [1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1] {
            u.nav(n, 0);
            let d = u.pos as f32 - u.m.scroll.to;
            assert!((0. ..=3.).contains(&d))
        }
        u.back();
        assert_eq!(u.m.deck, None);
        // пустая библиотека не роняет вид
        let mut u = Ui::new(Prefs { layout: 4, ..Default::default() }, vec![]);
        u.show = (2, 0., 0., false);
        for _ in 0..30 {
            u.nav(1, 0);
            u.nav(0, 1);
            u.nav(0, -1)
        }
        u.act(Act::Deck(0), 1);
        u.nav(1, 0);
        u.ok()
    }
}
