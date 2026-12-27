//! Вид PlayStation 3: крест из разделов и пунктов поверх волны.
use super::*;

/// Столбец выбранного раздела и строка выбранного пункта
const X: f32 = 566.;
const CY: f32 = 286.;
const IY: f32 = 502.;
const STEP: f32 = 215.;
pub const CATS: [(char, &str); 8] = [
    ('\u{E7E8}', "Питание"),
    ('\u{E713}', "Настройки"),
    ('\u{E8D6}', "Музыка"),
    ('\u{E7FC}', "Игры"),
    ('\u{E734}', "Избранное"),
    ('\u{E74C}', "Программы"),
    ('\u{E774}', "Интернет"),
    ('*', "Достижения"),
];
pub const GAMES: usize = 3;
pub const WAVES: [(&str, u32); 8] = [
    ("Синий", 0x1a6fa8),
    ("По месяцам", 0),
    ("Красный", 0xa8302c),
    ("Зелёный", 0x2f8a3c),
    ("Фиолетовый", 0x7a3fb0),
    ("Золотой", 0xb08428),
    ("Розовый", 0xb84f86),
    ("Серый", 0x6a7078),
];
/// Цвет меню меняется каждый месяц
const MONTHS: [u32; 12] = [0x8f969c, 0xc0962f, 0x7fae35, 0xc9628f, 0x2f8f49, 0x8c62bd, 0x24a0a6, 0x2559b8, 0x6b3f9a, 0xb87f28, 0x86563a, 0xb03330];

#[derive(Clone)]
pub enum Face {
    Icon(char),
    Entry(usize),
    Art,
}
#[derive(Clone)]
pub struct It {
    pub face: Face,
    pub title: String,
    pub sub: String,
    pub act: Act,
}
#[derive(Default)]
pub struct Cross {
    pub cat: usize,
    pub at: [usize; 8],
    pub cs: Spring,
    pub is: Spring,
    /// Насколько проявилась картинка игры поверх волны
    pub art: Spring,
}
/// Место пункта по расстоянию от выбранного: соседи сверху перепрыгивают ряд разделов
fn row_y(d: f32) -> f32 {
    if d >= 1. {
        IY + 172. + (d - 1.) * 88.
    } else if d >= 0. {
        IY + 172. * d
    } else if d >= -1. {
        mix(IY, 122., -d)
    } else {
        122. + (d + 1.) * 88.
    }
}
/// Волна из полупрозрачных лент и искр
pub fn wave(g: &mut G, t: f32, c: C, deep: bool) {
    wave_back(g, c, deep);
    ribbons(g, t, c)
}
/// Неподвижная часть: переход цвета под лентами
fn wave_back(g: &mut G, c: C, deep: bool) {
    let f = g.full();
    let (hi, lo) = (c.mix(WHITE, 0.22), c.mix(BLACK, 0.62));
    g.grad(f, 0., (f.x + f.w * 0.62, f.y), (f.x + f.w * 0.3, f.y + f.h), &[(0., hi), (0.36, c.mix(BLACK, 0.1)), (0.72, lo.mix(C(0x101a66, 1.), if deep { 0.6 } else { 0. })), (1., lo)]);
    g.radial(f, f.x + f.w * 0.72, f.y - 60., 900., &[(0., hi.mix(WHITE, 0.25).a(0.45)), (1., hi.a(0.))]);
}
fn ribbons(g: &mut G, t: f32, c: C) {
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
impl Ui {
    pub(super) fn three(&self) -> bool {
        self.p.layout == 3
    }
    /// Разделы с играми и программами показывают обычную ленту
    fn cat_tab(&self) -> Option<usize> {
        match self.x.cat {
            GAMES => Some(0),
            4 => Some(2),
            5 => Some(1),
            _ => None,
        }
    }
    pub(super) fn cross_items(&self) -> Vec<It> {
        let it = |c: char, t: &str, s: &str, act: Act| It { face: Face::Icon(c), title: t.into(), sub: s.into(), act };
        let entry = |i: usize| {
            let e = &self.lib[i];
            let mut sub = e.source.clone();
            if e.app > 0 && e.game && e.minutes > 0 {
                sub += &format!("  ·  {}", hours(e.minutes))
            }
            It { face: Face::Entry(i), title: e.name.clone(), sub, act: Act::Launch(i) }
        };
        match self.x.cat {
            0 => vec![
                it('\u{E7E8}', "Выключить компьютер", "", Act::Power(2)),
                it('\u{E708}', "Сон", "", Act::Power(0)),
                it('\u{E777}', "Перезагрузить", "", Act::Power(1)),
                it('\u{E7F4}', "Рабочий стол", "Стик двигает курсор", Act::Desktop),
                it('\u{E711}', "Закрыть Orbit", "", Act::Quit),
            ],
            1 => vec![
                it('\u{E790}', "Оформление", "Вид меню, цвет волны, фон, кубки и звуки", Act::Open(Sheet::Look)),
                it('\u{EA8F}', "Уведомления", skin::SKINS[self.p.skin.min(7)], Act::Open(Sheet::Toasts)),
                it('\u{E9E9}', "Быстрые настройки", "Громкость, сеть, таймер сна", Act::Open(Sheet::Quick)),
                it('\u{E7F4}', "Экран и звук", "Мониторы, частота, вывод звука", Act::Open(Sheet::Output)),
                it('\u{E7FC}', "Кнопки", "Значки геймпада и клавиатуры", Act::Open(Sheet::Keys)),
                it('\u{E945}', "Запуск Windows", "Orbit вместо рабочего стола, автозапуск", Act::Open(Sheet::Startup)),
                it('\u{EDA2}', "Место на диске", "Какие игры занимают больше всего", Act::Open(Sheet::Disk)),
                it('\u{E713}', "Система", "Всё остальное", Act::Open(Sheet::System)),
            ],
            2 => {
                let mut v = vec![];
                match &self.music.track {
                    Some(t) => {
                        let who = if t.artist.is_empty() { t.app.clone() } else { format!("{}  ·  {}", t.artist, t.app) };
                        v.push(It { face: if self.music.art.is_some() { Face::Art } else { Face::Icon('\u{E8D6}') }, title: t.title.clone(), sub: format!("{who}  ·  {}", if t.playing { "играет" } else { "пауза" }), act: Act::Music(0) });
                        v.push(it('\u{E893}', "Следующая", "", Act::Music(1)));
                        v.push(it('\u{E892}', "Предыдущая", "", Act::Music(2)))
                    }
                    None => v.push(it('\u{E8D6}', "Ничего не играет", "Включите музыку в Spotify, браузере или другой программе", Act::None)),
                }
                v.push(it('\u{E767}', "Громкость", "", Act::Open(Sheet::Quick)));
                v
            }
            6 => {
                let mut v: Vec<It> = (0..self.lib.len()).filter(|i| self.lib[*i].source == "Браузер").map(entry).collect();
                v.push(it('\u{E701}', "Настройки сети", self.st.net, Act::Link("ms-settings:network")));
                v
            }
            7 => vec![
                it('\u{E734}', "Все достижения", "Уровень, кубки и игры", Act::Open(Sheet::Stats)),
                it('\u{E735}', "Самые редкие", "", Act::StatOpen(1)),
                it('\u{E7C1}', "Почти получено", "", Act::StatOpen(2)),
                it('\u{E787}', "Неделя", "", Act::StatOpen(3)),
            ],
            _ => {
                let mut v: Vec<It> = self.ids.iter().copied().map(entry).collect();
                v.push(match self.x.cat {
                    GAMES => it('\u{E8F1}', "Вся библиотека", "Папки, скрытые и не установленные", Act::Open(Sheet::Library)),
                    4 => it('\u{E710}', "Добавить в избранное", "Нажмите «Меню» на игре или программе", Act::Open(Sheet::Library)),
                    _ => it('\u{E710}', "Добавить программу", "Файл .exe или ярлык", Act::Add),
                });
                v
            }
        }
    }
    pub(super) fn cross_at(&self) -> usize {
        if self.cat_tab().is_some() { self.pos } else { self.x.at[self.x.cat] }
    }
    pub(super) fn cross_cat(&mut self, n: usize) {
        self.x.cat = n;
        self.x.cs.to = n as f32;
        match self.cat_tab() {
            Some(t) => self.filter_tab(t),
            None => self.filter_tab(0),
        }
        self.x.is.set(self.cross_at() as f32);
        self.since = self.t
    }
    /// Включили этот вид или обновилась библиотека
    pub(super) fn cross_sync(&mut self) {
        if self.three() {
            let (at, cat) = (self.pos, self.x.cat);
            self.cross_cat(cat);
            if self.cat_tab().is_some() {
                self.pos = at.min(self.ids.len());
                self.x.is.set(self.pos as f32)
            }
            self.x.cs.set(cat as f32)
        } else if self.two() {
            self.w = Default::default();
            self.two_ids();
            self.pos = 0
        } else if self.box360() {
            self.m = Default::default();
            self.metro_ids();
            self.pos = 0
        } else {
            // после видов со своими списками возвращается обычная лента
            self.filter_tab(0)
        }
    }
    /// В разделах без игр и программ лента пуста
    pub(super) fn cross_ids(&mut self) {
        if self.three() && self.cat_tab().is_none() {
            self.ids.clear()
        } else if self.two() {
            self.two_ids()
        } else if self.box360() {
            self.metro_ids()
        }
    }
    pub(super) fn cross_nav(&mut self, x: i32, y: i32) {
        if x != 0 {
            let n = (self.x.cat as i32 + x).clamp(0, CATS.len() as i32 - 1) as usize;
            if n != self.x.cat {
                self.cross_cat(n);
                self.sound(0)
            }
        } else if y != 0 {
            let n = self.cross_items().len() as i32;
            let to = (self.cross_at() as i32 + y).clamp(0, n - 1) as usize;
            self.cross_to(to)
        }
    }
    pub(super) fn cross_to(&mut self, n: usize) {
        if n == self.cross_at() {
            return;
        }
        if self.cat_tab().is_some() {
            self.pos = n
        } else {
            self.x.at[self.x.cat] = n
        }
        self.x.is.to = n as f32;
        // дальний прыжок не прокручиваем насквозь
        let gap = self.x.is.v - n as f32;
        if gap.abs() > 6. {
            self.x.is.v = n as f32 + 3. * gap.signum()
        }
        self.moved = self.t;
        self.sound(0)
    }
    pub(super) fn cross_ok(&mut self) {
        if let Some(i) = self.cross_items().into_iter().nth(self.cross_at()) {
            self.act(i.act, 1)
        }
    }
    pub(super) fn cross_step(&mut self, dt: f32) -> bool {
        if !self.three() {
            return false;
        }
        let mut m = self.x.cs.step(dt, 210., 0.96);
        m |= self.x.is.step(dt, 260., 0.95);
        let show = self.cur().is_some() && self.t - self.moved > 0.7 && self.walls.last().is_some_and(|w| w.img.is_some());
        self.x.art.to = show as u32 as f32;
        m |= self.x.art.step(dt, if show { 16. } else { 160. }, 1.);
        m
    }
    pub(super) fn wave_hue(&self) -> C {
        let n = self.p.wave.min(WAVES.len() - 1);
        C(if n == 1 { MONTHS[month() % 12] } else { WAVES[n].1 }, 1.)
    }
    pub(super) fn draw_wave(&self, g: &mut G) {
        if self.bare {
            wave_back(g, self.wave_hue(), self.p.wave == 0)
        } else {
            wave(g, self.drift, self.wave_hue(), self.p.wave == 0)
        }
    }
    /// Ленты поверх готового слоя с фоном; под картинкой игры их не видно
    pub(super) fn draw_ribbons(&self, g: &mut G) {
        if self.x.art.v.max(self.page.v) < 0.5 {
            ribbons(g, self.drift, self.wave_hue())
        }
    }
    fn cross_face(&mut self, g: &mut G, it: &It, x: f32, y: f32, big: f32) {
        match it.face {
            Face::Icon(c) => {
                let s = mix(40., 78., big);
                if big > 0.3 {
                    g.glyph(c, x, y, s * 1.05, WHITE.a(0.2 * big))
                }
                g.glyph(c, x, y, s, C(0xdcebf7, 1.).mix(WHITE, big))
            }
            Face::Art => {
                let b = mix(70., 150., big);
                if let Some((t, a)) = self.song.clone() {
                    g.image(&t, r(x - b / 2., y - b / 2., b, b), 4., a)
                }
            }
            Face::Entry(i) => {
                if !self.lib[i].game {
                    let b = mix(64., 118., big);
                    return self.tile(g, i, r(x - b / 2., y - b / 2., b, b));
                }
                // игры показываются широкой картинкой, как на дисках и в папках приставки
                let w = mix(142., 304., big);
                let b = r(x - w / 2., y - w * 0.2815, w, w * 0.563);
                g.shadow(b.dy(3.), 3., 14., C(0, 0.35));
                g.rect(b, 2., C(0x101624, 0.7));
                let e = &self.lib[i];
                let src = [&e.hero, &e.art].into_iter().find(|p| !p.as_os_str().is_empty()).cloned();
                match src.and_then(|p| self.pic(&format!("w{i}"), || Src::File(p, 640))) {
                    Some((t, a)) => {
                        // картинка шире или выше места: лишнее обрезается
                        let s = unsafe { t.b.GetSize() };
                        let k = (b.w / s.width).max(b.h / s.height);
                        g.clip(b);
                        g.image(&t.b, r(b.cx() - s.width * k / 2., b.cy() - s.height * k / 2., s.width * k, s.height * k), 0., a);
                        g.unclip();
                    }
                    None => {
                        let q = b.h * 0.8;
                        self.tile(g, i, r(b.cx() - q / 2., b.cy() - q / 2., q, q))
                    }
                }
                g.stroke(b.grow(-0.5), 2., 1., WHITE.a(0.3))
            }
        }
    }
    pub(super) fn draw_cross(&mut self, g: &mut G) {
        let f = g.full();
        let come = if self.preview { 1. } else { ease((self.t - self.since) / 0.35) };
        // разделы
        for (n, (c, name)) in CATS.into_iter().enumerate() {
            let d = n as f32 - self.x.cs.v;
            let on = (1. - d.abs()).clamp(0., 1.);
            let x = X + d * STEP;
            if x < f.x - 80. || x > f.x + f.w + 80. {
                continue;
            }
            let s = mix(54., 82., on);
            let a = mix(0.62, 1., on);
            if on > 0.2 {
                g.radial(r(x - 90., CY - 90., 180., 180.), x, CY, 90., &[(0., WHITE.a(0.2 * on)), (1., WHITE.a(0.))])
            }
            let ink = C(0xd6e8f6, a).mix(WHITE, on);
            if c == '*' {
                skin::flat_cup(g, x, CY, s / 42., ink)
            } else {
                g.glyph(c, x, CY, s, ink)
            }
            if on > 0.05 {
                g.text(name, x, CY + 66., 21., 550, WHITE.a(on), 260., Al::M);
            }
            self.hit_as(r(x - 80., CY - 60., 160., 120.), Act::Cat(n), r(x - 64., CY - 58., 128., 116.), 14.)
        }
        // пункты
        let items = self.cross_items();
        let sel = self.cross_at();
        let wide = matches!(self.x.cat, GAMES | 4);
        for (n, it) in items.iter().enumerate() {
            let d = n as f32 - self.x.is.v;
            let y = row_y(d);
            if y < -70. || y > H + 70. {
                continue;
            }
            let big = (1. - d.abs()).clamp(0., 1.);
            // под рядом разделов пункт исчезает и появляется уже над ним
            let hide = ((y - CY).abs() / 120.).clamp(0., 1.).powi(2);
            let a = hide * mix(0.74, 1., big) * come;
            if a < 0.01 {
                continue;
            }
            g.push(1., 0., 0., 26. * (1. - come), 0., a);
            self.cross_face(g, it, X, y, big);
            let game = matches!(it.face, Face::Entry(i) if self.lib[i].game);
            let x = X + if game { mix(104., 184., big) } else if wide { mix(104., 124., big) } else { 124. };
            let (size, dy) = (mix(24., 30., big), if it.sub.is_empty() { 0. } else { -13. * big });
            if big > 0.4 {
                g.text(&it.title, x + 1.5, y + dy + 2., size, 600, C(0, 0.4 * big), 1080., Al::L);
            }
            g.text(&it.title, x, y + dy, size, if big > 0.5 { 600 } else { 450 }, WHITE, 1080., Al::L);
            if big > 0.05 && !it.sub.is_empty() {
                g.text(&it.sub, x, y + 23., 19., 450, WHITE.a(0.82 * big), 1080., Al::L);
            }
            g.pop();
            let b = r(X - 160., y - if n == sel { 86. } else { 42. }, 1100., if n == sel { 172. } else { 84. });
            self.hit_as(b, Act::Item(n), r(X - 164., b.y, 1000., b.h), 10.)
        }
        // часы: полоска, уходящая за правый край
        let b = r(1290., 74., f.x + f.w - 1290. + 20., 54.);
        g.grad(b, 6., (b.x, 0.), (b.x + b.w, 0.), &[(0., WHITE.a(0.16)), (1., WHITE.a(0.04))]);
        g.stroke(b, 6., 1.5, WHITE.a(0.45));
        let (y, end) = (b.cy(), 1824.);
        let now = clock();
        let (h, m) = now.split_once(':').map_or((0., 0.), |x| (x.0.parse().unwrap_or(0.), x.1.parse().unwrap_or(0.)));
        g.arc(end - 14., y, 14., 2., 0., 1., WHITE.a(0.9));
        for (v, l) in [((h + m / 60.) / 12., 7.), (m / 60., 11.)] {
            let (s, c) = (v * std::f32::consts::TAU).sin_cos();
            g.line(&[(end - 14., y), (end - 14. + s * l, y - c * l)], 2., WHITE)
        }
        let w = g.text(&format!("{}   {now}", today()), end - 42., y, 23., 500, WHITE, 300., Al::R);
        let mut x = end - 42. - w - 30.;
        if let Some(p) = self.power {
            x -= crate::panel::battery(g, x, y, p) + 14.
        }
        let _ = x;
        g.glyph(if self.st.mute { '\u{E74F}' } else { '\u{E767}' }, b.x + 34., y, 21., WHITE.a(0.85));
        if !self.stack.is_empty() || self.closing.is_some() {
            return;
        }
        // подсказка «Меню» справа снизу
        let mut x = 1824.;
        for (k, s) in [("Y", if self.cur().is_some() { "Меню" } else { "" }), ("menu", "Поиск")] {
            if s.is_empty() {
                continue;
            }
            let w = g.width(s, 20., 500);
            g.text(s, x - w, 1010., 20., 500, WHITE.a(0.9), 200., Al::L);
            let kw = self.key(g, k, 9000., 1010.);
            self.key(g, k, x - w - 12. - kw, 1010.);
            x -= w + kw + 50.
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cross_moves_and_keeps_places() {
        // пункты никогда не меняются местами по высоте
        let mut was = -9999.;
        for i in -60..90 {
            let y = row_y(i as f32 / 10.);
            assert!(y > was);
            was = y
        }
        let e = |n: usize, game| Entry { id: format!("e{n}"), name: format!("e{n}"), game, ..Default::default() };
        let mut u = Ui::new(Prefs { layout: 3, ..Default::default() }, vec![e(0, true), e(1, true), e(2, false)]);
        u.show = (2, 0., 0., false);
        assert_eq!((u.x.cat, u.ids.len()), (GAMES, 2));
        u.nav(0, 1);
        assert_eq!(u.cur(), Some(1));
        // последней стоит библиотека, дальше неё не уйти
        u.nav(0, 1);
        u.nav(0, 1);
        assert_eq!((u.pos, u.cur()), (2, None));
        u.ok();
        assert!(u.in_library());
        u.back();
        for _ in 0..9 {
            u.nav(1, 0)
        }
        assert_eq!(u.x.cat, CATS.len() - 1);
        for _ in 0..9 {
            u.nav(-1, 0)
        }
        assert_eq!(u.x.cat, 0);
        for c in 0..CATS.len() {
            u.cross_cat(c);
            assert!(!u.cross_items().is_empty());
            for _ in 0..12 {
                u.nav(0, 1)
            }
            for _ in 0..12 {
                u.nav(0, -1)
            }
            assert_eq!(u.cross_at(), 0)
        }
    }
}
