//! Магазин Steam: полки с ценами и страница игры в стиле выбранного вида.
use super::{ps2::{BLUE, GOLD, PALE}, themed::Style::*, *};
use crate::shop::{Good, Job};

const GREEN: C = C(0x3fae4a, 1.);
const INK: C = C(0x1b1e1f, 1.);
const LIME: C = C(0x14961a, 1.);
/// Картинки магазина лежат отдельно и уходят вместе с ним
pub(super) const PICS: &str = "net:";

impl Ui {
    pub(super) fn shop_cols(&self) -> usize {
        if self.style() == Three { 1 } else { 4 }
    }
    pub(super) fn shelf_goods(&self) -> &[Good] {
        self.shop.shelves.get(self.rack).map_or(&[], |s| &s.1)
    }
    pub(super) fn shop_turn(&mut self, d: i32) {
        let n = self.shop.shelves.len() as i32;
        if n > 0 {
            self.rack = (self.rack as i32 + d).rem_euclid(n) as usize;
            self.top_sel(0);
            self.lscroll.set(0.);
            self.moved = self.t;
            self.sound(0)
        }
    }
    pub(super) fn see_ware(&mut self, app: u32) {
        self.peek = 0;
        if self.shop.page.as_ref().is_none_or(|p| p.good.app != app) {
            (self.shop.page, self.shop.say) = (None, String::new());
            if !self.preview {
                self.cmds.push(Cmd::Shop(Job::Look(app)))
            }
        }
        self.open(Sheet::Ware(app))
    }
    /// Игра из магазина, которая уже есть у человека
    fn mine_app(&self, app: u32) -> Option<usize> {
        self.lib.iter().position(|e| e.app == app && e.emu.is_none())
    }
    pub(super) fn ware_name(&self, app: u32) -> String {
        let p = self.shop.page.as_ref().filter(|p| p.good.app == app).map(|p| p.good.name.clone());
        p.or_else(|| self.shelf_goods().iter().chain(&self.shop.found).find(|x| x.app == app).map(|x| x.name.clone())).unwrap_or("Установка игры".into())
    }
    /// Что можно сделать с игрой
    pub(super) fn deals(&self, app: u32) -> Vec<(char, String, Act)> {
        let site = ('\u{E774}', "Страница в Steam".to_string(), Act::Buy(app));
        if let Some(i) = self.mine_app(app) {
            let go = if !self.lib[i].absent {
                ('\u{E768}', "Играть".into(), Act::Launch(i))
            } else if self.loading(i).is_some() {
                ('\u{E896}', "Уже скачивается".into(), Act::Open(Sheet::Loads))
            } else {
                ('\u{E896}', "Установить".into(), Act::Open(Sheet::Put(i)))
            };
            return vec![go, site];
        }
        let get = |s: &str| ('\u{E896}', s.to_string(), Act::Open(Sheet::Get(app)));
        let Some(p) = self.shop.page.as_ref().filter(|p| p.good.app == app) else {
            // Steam промолчал об этой игре: кнопки всё равно нужны
            return if self.shop.say.is_empty() { vec![] } else { vec![get("Установить"), site] };
        };
        if p.soon && p.good.now.is_empty() {
            return vec![site];
        }
        if p.free {
            return vec![get("Установить бесплатно"), site];
        }
        let buy = if p.good.now.is_empty() { site } else { ('\u{E7BF}', format!("Купить за {}", p.good.now), Act::Buy(app)) };
        vec![buy, get("Уже куплено, установить")]
    }
    fn net(&mut self, url: &str, max: u32) -> Option<(Tex, f32)> {
        if url.is_empty() {
            return None;
        }
        self.pic(&format!("{PICS}{max}:{url}"), || Src::Net(url.into(), max))
    }
    /// Картинка в строке поиска
    pub(super) fn thumb_of(&mut self, g: &mut G, x: &Good, q: R) {
        if let Some((t, a)) = self.net(&x.pic, 600) {
            g.image(&t.b, q, 3., a)
        }
    }
    pub(super) fn cost(&self, x: &Good) -> String {
        if self.mine_app(x.app).is_some() {
            "Уже ваша".into()
        } else if !x.now.is_empty() {
            x.now.clone()
        } else if self.shop.shelves.get(self.rack).is_some_and(|s| s.0 == "Скоро") {
            "Скоро".into()
        } else {
            "Бесплатно".into()
        }
    }
    /// Скидка, прежняя и новая цена; возвращает занятую ширину
    fn price(&self, g: &mut G, x: &Good, now: &str, at: (f32, f32), size: f32, fg: C) -> f32 {
        let (mut l, y) = at;
        if x.off > 0 && self.mine_app(x.app).is_none() {
            let s = format!("−{}%", x.off);
            let w = g.width(&s, size, 700) + size * 0.8;
            g.rect(r(l, y - size * 0.8, w, size * 1.6), self.rd(size * 0.5), GREEN);
            g.text(&s, l + w / 2., y, size, 700, WHITE, w, Al::M);
            l += w + size * 0.6;
            let w = g.text(&x.was, l, y, size * 0.88, 450, fg.a(0.55), 300., Al::L);
            g.rect(r(l, y - 0.5, w, 1.5), 0., fg.a(0.55));
            l += w + size * 0.6
        }
        l + g.text(now, l, y, size, 650, fg, 300., Al::L) - at.0
    }
    pub(super) fn page_begin(&mut self, g: &mut G, a: f32, title: &str, right: &str) {
        if self.style() == Own {
            let (p, b) = (self.pal(), r(96., 60., 1728., 890.));
            g.push(0.94 + 0.06 * a, W / 2., 500., 0., 0., a);
            self.window(g, b);
            g.text(title, b.x + 48., b.y + 54., 36., 650, p.fg, 1000., Al::L);
            g.text(right, b.x + b.w - 48., b.y + 56., 20., 450, p.dim, 700., Al::R);
        } else {
            self.page_back(g, a);
            self.enter(g, a);
            self.headline(g, title, right)
        }
    }
    pub(super) fn draw_shop(&mut self, g: &mut G, a: f32, live: bool, sel: usize) {
        let (s, p) = (self.style(), self.pal());
        self.page_begin(g, a, "Магазин Steam", "Окончательную цену покажет Steam");
        let left = match s {
            Own => 144.,
            Xbox => 142.,
            _ => 110.,
        };
        let wide = match s {
            Own => 1632.,
            Three => 1060.,
            Xbox => 1636.,
            _ => 1700.,
        };
        let names: Vec<String> = self.shop.shelves.iter().map(|s| s.0.to_string()).collect();
        let ty = if s == Three { 170. } else { 190. };
        if !names.is_empty() {
            let v = self.racked.v;
            self.tabs(g, &names, v, left + if s == Five { 0. } else { 12. }, ty, false, live, &Act::Rack)
        }
        // поиск виден и мыши; у PlayStation 3 справа картинка, поэтому он выше неё
        let q = r(if s == Three { 1560. } else { left + wide - 190. }, ty - 26., 180., 52.);
        g.glyph('\u{E721}', q.x + 34., ty, 22., p.fg);
        self.say(g, "Поиск", q.x + 58., ty, 23., 550, p.fg, 130., Al::L);
        if live {
            self.hit_as(q, Act::Seek, q, self.rd(26.).max(0.5))
        }
        let e = r(q.x - 200., q.y, 184., 52.);
        self.say(g, "Epic Games", e.cx(), ty, 23., 550, p.fg.a(0.86), 180., Al::M);
        if live {
            self.hit_as(e, Act::Open(Sheet::Epic), e, self.rd(26.).max(0.5))
        }
        let list = self.shelf_goods().to_vec();
        if list.is_empty() {
            let t = if self.shop.say.is_empty() { "Открываю витрину…".to_string() } else { self.shop.say.clone() };
            self.say(g, &t, left + 14., 300., 26., 450, p.dim, 1400., Al::L);
        }
        let (cols, b) = (self.shop_cols(), r(left, 226., wide, if s == Own { 712. } else { 730. }));
        let (cw, ch) = (wide / cols as f32, if s == Three { 104. } else { 284. });
        let max = (list.len().div_ceil(cols) as f32 * ch + 24. - b.h).max(0.);
        if live {
            self.lscroll.to = ((sel / cols) as f32 * ch - (b.h - ch) / 2.).clamp(0., max)
        }
        let sy = self.lscroll.v;
        let view = r(b.x - 16., b.y, b.w + 32., b.h);
        g.clip(view);
        self.view = Some(view);
        let mut order: Vec<usize> = (0..list.len()).collect();
        if sel < order.len() {
            // выбранная плитка лежит поверх соседних
            order.remove(sel);
            order.push(sel)
        }
        for n in order {
            let c = r(b.x + (n % cols) as f32 * cw, b.y + 12. + (n / cols) as f32 * ch - sy, cw, ch);
            if c.y < b.y + b.h && c.y + c.h > b.y {
                self.good_tile(g, &list[n], c, live, live && n == sel)
            }
        }
        if live {
            self.draw_ring(g, 3 + self.stack.len() as u32)
        }
        g.unclip();
        self.view = None;
        self.rail_bar(g, b, sy, max);
        if let Some(x) = list.get(sel).filter(|_| s == Three) {
            let q = r(1230., 300., 580., 271.);
            g.rect(q, 8., WHITE.a(0.08));
            if let Some((t, a)) = self.net(&x.pic, 600) {
                g.image(&t.b, q, 8., a)
            }
            g.stroke(q.grow(-0.75), 8., 1.5, WHITE.a(0.3));
            g.para(&x.name, q.x, q.y + q.h + 24., 28., 600, p.fg, q.w, 2);
            let now = self.cost(x);
            self.price(g, x, &now, (q.x, q.y + q.h + 130.), 26., p.fg);
        }
        g.pop()
    }
    fn good_tile(&mut self, g: &mut G, x: &Good, c: R, live: bool, on: bool) {
        let (s, p) = (self.style(), self.pal());
        let near = if !on { 0. } else if self.preview { 1. } else { ease((self.t - self.moved) / 0.16) };
        let (now, act) = (self.cost(x), Act::Ware(x.app));
        if s == Three {
            if on {
                self.beam(g, c)
            } else {
                g.rect(r(c.x, c.y + c.h - 1.2, c.w, 1.2), 0., WHITE.a(0.1))
            }
            let q = r(c.x + 16., c.y + 14., 163., 76.);
            g.rect(q, 5., WHITE.a(0.08));
            if let Some((t, a)) = self.net(&x.pic, 600) {
                g.image(&t.b, q, 5., a)
            }
            g.text(&x.name, q.x + q.w + 24., c.cy() - 18., 24., 500, p.fg, c.w - 240., Al::L);
            self.price(g, x, &now, (q.x + q.w + 24., c.cy() + 20.), 19., p.fg);
            if live {
                self.hit_as(c, act, c, 5.)
            }
            return;
        }
        let k = c.grow(-12.);
        let rad = self.rd(if s == Five { 44. } else { 24. });
        let q = r(k.x, k.y, k.w, k.w * 215. / 460.);
        let paper = s == Xbox;
        g.push(1. + 0.035 * near, k.cx(), q.cy(), 0., 0., 1.);
        let fg = if paper {
            g.shadow(k.dy(5.), 2., mix(8., 26., near), BLACK.a(0.55));
            g.rect(k, 0., C(0xe9ebe9, 1.).mix(WHITE, near));
            INK
        } else {
            if s == Two && on {
                g.radial(q.grow(70.), q.cx(), q.cy(), q.w * 0.66, &[(0., WHITE.a(0.4)), (1., WHITE.a(0.))])
            }
            g.shadow(q.dy(6.), rad, 16., BLACK.a(0.35));
            if s == Two { if on { BLUE.mix(WHITE, 0.3) } else { PALE } } else { p.fg }
        };
        let q = if paper { q.grow(-6.) } else { q };
        g.rect(q, rad, if paper { C(0x8d9596, 1.) } else { p.cell.a(1.6) });
        if let Some((t, a)) = self.net(&x.pic, 600) {
            g.image(&t.b, q, rad, a)
        }
        let (tx, room) = (k.x + if paper { 12. } else { 4. }, k.w - if paper { 24. } else { 8. });
        let y = k.y + k.w * 215. / 460.;
        self.say(g, &x.name, tx, y + 24., 21., if on { 650 } else { 550 }, fg.a(if on || paper { 1. } else { 0.86 }), room, Al::L);
        self.price(g, x, &now, (tx, y + 56.), 18.5, fg);
        if s == Two && on {
            g.stroke(q.grow(3.), rad, 3., BLUE)
        }
        if paper && on {
            g.stroke(k.grow(3.), 0., 6., LIME.mix(WHITE, 0.15))
        }
        g.pop();
        if live {
            let show = if paper { k } else { q };
            self.hit_as(k, act, show, rad.max(0.5))
        }
        if on && matches!(s, Own | Deck | Five) {
            self.focus(q.grow(4.), rad)
        }
    }
    fn deal_keys(&mut self, g: &mut G, list: Vec<(char, String, Act)>, (x, mut y, room): (f32, f32, f32), live: bool, sel: usize) {
        for (k, (ch, name, act)) in list.into_iter().enumerate() {
            let c = r(x, y, room, 66.);
            let on = live && k == sel;
            let rad = self.rd(33.);
            let ink = self.plate(g, c, rad, on, k == 0);
            g.glyph(ch, c.x + 42., c.cy(), 24., ink);
            self.say(g, &name, c.x + 76., c.cy(), 23., 600, ink, c.w - 100., Al::L);
            if live {
                self.hit_as(c, act, c, rad.max(0.5))
            }
            self.frame_on(on, c, rad);
            y += 78.
        }
    }
    pub(super) fn draw_ware(&mut self, g: &mut G, app: u32, a: f32, live: bool, sel: usize) {
        let (s, p) = (self.style(), self.pal());
        let page = self.shop.page.clone().filter(|x| x.good.app == app);
        let title = page.as_ref().map_or("Страница игры".to_string(), |x| x.good.name.clone());
        self.page_begin(g, a, &title, "Магазин Steam");
        let x0 = if s == Xbox { 142. } else if s == Own { 148. } else { 110. };
        let end = W - x0;
        let Some(d) = page else {
            let t = if self.shop.say.is_empty() { "Открываю страницу…".to_string() } else { self.shop.say.clone() };
            self.say(g, &t, x0 + 4., 240., 26., 450, p.dim, 1400., Al::L);
            let list = self.deals(app);
            self.deal_keys(g, list, (x0, 300., 520.), live, sel);
            if live {
                self.draw_ring(g, 3 + self.stack.len() as u32)
            }
            return g.pop();
        };
        let rad = self.rd(36.);
        let big = r(x0, 176., 960., 540.);
        g.shadow(big.dy(10.), rad, 26., BLACK.a(0.4));
        g.rect(big, rad, p.cell.a(1.6));
        let n = self.peek.min(d.shots.len().saturating_sub(1));
        let pic = match d.shots.get(n) {
            // пока большой снимок качается, на его месте маленький
            Some((small, full)) => self.net(full, 1400).or_else(|| self.net(small, 600)),
            None => self.net(&d.good.pic, 600),
        };
        if let Some((t, a)) = pic {
            g.image(&t.b, big, rad, a)
        }
        for (k, (small, _)) in d.shots.iter().enumerate() {
            let q = r(x0 + k as f32 * 194., 740., 184., 103.);
            let rad = self.rd(20.);
            g.rect(q, rad, p.cell.a(1.6));
            if let Some((t, a)) = self.net(small, 600) {
                g.image(&t.b, q, rad, a * if k == n { 1. } else { 0.6 })
            }
            if k == n {
                g.stroke(q.grow(1.), rad, 2.5, if s == Two { BLUE } else if s == Xbox { LIME } else { p.fg })
            }
            if live {
                self.hit_as(q, Act::Peek(k), q, rad.max(0.5))
            }
        }
        let x = x0 + 1010.;
        let room = end - x;
        let mut y = 200.;
        let now = if self.mine_app(app).is_some() {
            "Уже ваша".to_string()
        } else if !d.good.now.is_empty() {
            d.good.now.clone()
        } else if d.free {
            "Бесплатно".into()
        } else if d.soon {
            "Скоро".into()
        } else {
            "Сейчас не продаётся".into()
        };
        self.price(g, &d.good, &now, (x, y), 32., if s == Two { GOLD } else { p.fg });
        y += 46.;
        let facts = [
            d.maker.clone(),
            d.kinds.clone(),
            if d.soon { format!("Выйдет: {}", d.date) } else { d.date.clone() },
            if d.pad { "Полная поддержка геймпада".into() } else { String::new() },
            if d.extra { "Дополнение: нужна сама игра".into() } else { String::new() },
        ];
        for f in facts.iter().filter(|f| !f.is_empty()) {
            self.say(g, f, x, y, 20., 450, p.dim, room, Al::L);
            y += 30.
        }
        y += g.para(&d.about, x, y, 21., 450, p.fg.a(0.92), room, 9) + 26.;
        let list = self.deals(app);
        // кнопки держатся низа, чтобы не прыгать от игры к игре
        let y = y.max(843. - list.len() as f32 * 78. + 12.);
        self.deal_keys(g, list, (x, y, room), live, sel);
        self.say(g, "Вход и оплату вы подтверждаете сами на странице Steam", x0 + 4., 888., 20., 450, p.dim, 960., Al::L);
        if live {
            self.draw_ring(g, 3 + self.stack.len() as u32)
        }
        g.pop()
    }
    /// Выдуманные товары для снимков
    pub(super) fn sample_shop(&mut self, ware: bool) {
        let good = |n: u32| Good {
            app: 900_000_000 + n,
            name: ["Ночной экспресс", "Башня из облаков", "Последний маяк: полное издание", "Кот и звёзды"][n as usize % 4].into(),
            now: crate::shop::money(3399 + n as u64 * 700, "PLN"),
            was: if n % 2 == 0 { crate::shop::money(6799 + n as u64 * 700, "PLN") } else { String::new() },
            off: if n % 2 == 0 { 50 } else { 0 },
            pic: String::new(),
        };
        // настоящая витрина для снимков, только если попросили
        if std::env::var_os("ORBIT_SHOP").is_some() {
            let mut s = crate::shop::Shop::new();
            s.tell(Job::Front);
            s.tell(Job::Look(367520));
            for _ in 0..150 {
                if let Some(n) = s.news() {
                    self.shop = n
                }
                if self.shop.page.is_some() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100))
            }
            self.open(Sheet::Shop);
            if ware {
                self.see_ware(367520)
            }
            return;
        }
        self.shop.shelves = ["Скидки", "Лидеры продаж", "Новинки", "Скоро"].into_iter().map(|s| (s, (0..10).map(good).collect())).collect();
        self.open(Sheet::Shop);
        if ware {
            self.shop.page = Some(crate::shop::Page {
                good: good(2),
                about: "Старый маяк светит кораблям, которых больше нет. Поднимитесь по его лестнице, почините лампу и узнайте, кого она звала все эти годы. Неспешное приключение с загадками и рисованными видами.".into(),
                date: "24 фев. 2025 г.".into(),
                maker: "Орбита".into(),
                kinds: "Приключенческие игры, Инди".into(),
                pad: true,
                shots: vec![Default::default(); 5],
                ..Default::default()
            });
            self.see_ware(900_000_002)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn ui(layout: usize, lib: Vec<Entry>) -> Ui {
        let mut u = Ui::new(Prefs { layout, ..Default::default() }, lib);
        u.show = (2, 0., 0., false);
        u.preview = true;
        u
    }
    /// В каждом виде крестовина обходит полку, L1 и R1 ходят по полкам, назад возвращает к витрине
    #[test]
    fn shop_can_be_walked() {
        for layout in 0..6 {
            let mut u = ui(layout, vec![]);
            u.sample_shop(false);
            for _ in 0..20 {
                u.nav(0, 1)
            }
            let c = u.shop_cols();
            assert_eq!(u.stack[0].1 / c, 9 / c, "{layout}");
            u.button(256);
            assert_eq!((u.rack, u.stack[0].1), (3, 0));
            u.button(512);
            assert_eq!(u.rack, 0);
            u.nav(0, 1);
            u.ok();
            assert!(matches!(u.stack.last(), Some((Sheet::Ware(_), 0))));
            u.back();
            assert!(matches!(u.stack.last(), Some((Sheet::Shop, _))))
        }
    }
    /// Крестик на любой игре что-нибудь открывает
    #[test]
    fn install_always_answers() {
        let e = |app, absent| Entry { id: format!("steam:{app}"), name: format!("Игра {app}"), game: true, app, absent, ..Default::default() };
        for layout in 0..6 {
            let mut u = ui(layout, vec![e(1, false), e(2, false), e(7, true)]);
            // не установленная: страница игры, затем выбор диска
            u.act(Act::Pick(2), 1);
            u.button(4096);
            assert_eq!(u.stack.last().map(|s| s.0), Some(Sheet::Put(2)), "{layout}");
            // библиотеку перечитали: страница осталась с той же игрой
            u.set_lib(vec![e(2, false)]);
            assert_eq!(u.stack.last().map(|s| s.0), Some(Sheet::Put(1)));
            assert_eq!((u.game, u.lib[1].app), (Some(1), 7));
            u.add_absent(vec![e(5, true), e(7, true)]);
            assert_eq!((u.stack.last().map(|s| s.0), u.game), (Some(Sheet::Put(2)), Some(2)));
            u.button(4096);
            assert!(!u.note.0.is_empty(), "установка на диск отвечает");
            // игры больше нет: страница закрывается
            u.act(Act::Open(Sheet::Put(2)), 1);
            u.add_absent(vec![]);
            assert!(u.stack.is_empty() && u.game.is_none());
            // Steam ничего не сказал об игре
            u.see_ware(99);
            assert!(u.deals(99).is_empty(), "ещё загружается");
            u.shop.say = "нет связи".into();
            u.button(4096);
            assert_eq!(u.stack.last().map(|s| s.0), Some(Sheet::Get(99)), "{layout}");
            u.cmds.clear();
            u.button(4096);
            assert!(u.cmds.iter().any(|c| matches!(c, Cmd::Install(99))) && u.stack.is_empty());
            // кнопка на сайте Steam
            u.fetch(2);
            assert_eq!(u.game, Some(0));
            u.fetch(98);
            assert_eq!(u.stack.last().map(|s| s.0), Some(Sheet::Get(98)))
        }
    }
    #[test]
    fn epic_goes_through_its_launcher() {
        let e = Entry { id: "com.epicgames.launcher://apps/a?action=launch&silent=true".into(), name: "Игра".into(), source: "Epic Games".into(), game: true, absent: true, ..Default::default() };
        let old = Entry { id: "com.epicgames.launcher://apps/old?action=launch&silent=true".into(), game: true, ..Default::default() };
        let mut u = ui(2, vec![old.clone()]);
        // поставленная игра второй раз не появляется, а остальные видны, хотя номера Steam у них нет
        u.add_absent(vec![e.clone(), Entry { absent: true, ..old }]);
        assert_eq!(u.lib.iter().map(|x| x.absent).collect::<Vec<_>>(), [false, true]);
        let mut u = ui(2, vec![e]);
        u.act(Act::Launch(0), 1);
        assert!(u.stack.is_empty() && u.launch.is_none(), "страница установки Steam здесь не нужна");
        assert!(matches!(u.cmds.pop(), Some(Cmd::Epic)) && u.note.0.contains("Игра"));
        u.act(Act::EpicSite(0), 1);
        assert!(u.cmds.iter().any(|c| matches!(c, Cmd::Site(_, a) if a.starts_with("https://store.epicgames.com/"))));
        // квадрат в магазине Steam ведёт к Epic
        u.sample_shop(false);
        u.button(16384);
        assert!(matches!(u.stack.last(), Some((Sheet::Epic, 0))))
    }
    #[test]
    fn right_button_for_each_game() {
        let e = |app, absent| Entry { id: format!("steam:{app}"), name: "x".into(), game: true, app, absent, ..Default::default() };
        let mut u = ui(0, vec![e(7, false), e(8, true)]);
        assert_eq!(u.deals(7)[0].2, Act::Launch(0));
        assert_eq!(u.deals(8)[0].2, Act::Open(Sheet::Put(1)));
        assert!(u.deals(9).is_empty(), "пока страница не пришла, покупать нечего");
        let page = |now: &str, free, soon| Some(crate::shop::Page { good: Good { app: 9, now: now.into(), ..Default::default() }, free, soon, ..Default::default() });
        u.shop.page = page("5 zł", false, false);
        assert!(u.deals(9)[0].1.contains("5 zł") && u.deals(9)[0].2 == Act::Buy(9) && u.deals(9)[1].2 == Act::Open(Sheet::Get(9)));
        u.shop.page = page("", true, false);
        assert_eq!(u.deals(9)[0].1, "Установить бесплатно");
        u.shop.page = page("", false, true);
        assert_eq!(u.deals(9).len(), 1);
        // страница другой игры не подставляется
        assert!(u.deals(10).is_empty())
    }
}
