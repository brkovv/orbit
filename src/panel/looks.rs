//! Меню поверх игры в стиле выбранного вида.
//! «Карточки», «Консоль» и PlayStation 5 показывают карточки снизу (panel.rs), а Xbox 360,
//! PlayStation 3 и PlayStation 2 — свои списки по разделам во весь экран.
use super::*;
use crate::ui::ps2;

const INK: C = C(0x1b1e1f, 1.);
const LIME: C = C(0x14961a, 1.);
const NAMES: [(&str, char); 4] = [("Игра", '\u{E7FC}'), ("Запущено", '\u{E7C4}'), ("Настройки", '\u{E713}'), ("Orbit", '\u{E80F}')];

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Item {
    Card(usize),
    Icon(usize),
}
/// Подпись, крупная часть и пояснение выбранного пункта
struct Word {
    title: String,
    sub: String,
    about: String,
}

impl Panel {
    pub(super) fn cross(&self) -> bool {
        self.look >= 3
    }
    /// Высота окна в координатах 1080
    pub fn tall(&self) -> f32 {
        if self.cross() { H } else { PH }
    }
    /// Разделы: номер и пункты. Пустых не бывает.
    pub(super) fn blades(&self) -> Vec<(usize, Vec<Item>)> {
        let cards = |app: bool| self.cards.iter().enumerate().filter(move |c| matches!(c.1, Card::App(_)) == app).map(|c| Item::Card(c.0));
        let icons = |want: &'static [Icon]| self.icons.iter().enumerate().filter(move |i| want.contains(i.1)).map(|i| Item::Icon(i.0));
        let v = vec![
            (0, cards(false).chain(icons(&[Icon::Shot, Icon::Film, Icon::End])).collect::<Vec<_>>()),
            (1, cards(true).collect()),
            (2, icons(&[Icon::Sound, Icon::Pad, Icon::Stats, Icon::Music, Icon::Guide]).collect()),
            (3, icons(&[Icon::Home, Icon::Desktop, Icon::Power]).collect()),
        ];
        v.into_iter().filter(|b| !b.1.is_empty()).collect()
    }
    fn here(&self) -> (usize, Vec<Item>) {
        let v = self.blades();
        v.iter().find(|b| b.0 == self.bi).or(v.first()).cloned().unwrap_or_default()
    }
    /// Выбор в разделе становится выбором карточки или кнопки, дальше всё общее
    pub(super) fn sync(&mut self) {
        if !self.cross() {
            return;
        }
        let (k, v) = self.here();
        self.bi = k;
        self.at[k] = self.at[k].min(v.len().saturating_sub(1));
        match v.get(self.at[k]) {
            Some(Item::Card(n)) => (self.top, self.ci) = (true, *n),
            Some(Item::Icon(n)) => (self.top, self.ii) = (false, *n),
            None => {}
        }
    }
    /// Мышь выбрала карточку или кнопку: раздел догоняет
    pub(super) fn adopt(&mut self) {
        let want = if self.top { Item::Card(self.ci) } else { Item::Icon(self.ii) };
        for (k, v) in self.blades() {
            if let Some(n) = v.iter().position(|i| *i == want) {
                (self.bi, self.at[k]) = (k, n)
            }
        }
    }
    pub(super) fn glide(&mut self, x: i32, y: i32) {
        if x != 0 {
            let v = self.blades();
            let n = v.iter().position(|b| b.0 == self.bi).unwrap_or(0) as i32 + x;
            if let Some(b) = usize::try_from(n).ok().and_then(|n| v.get(n)) {
                self.blade(b.0)
            }
        } else if y != 0 {
            let n = self.here().1.len().max(1) as i32;
            self.at[self.bi] = (self.at[self.bi] as i32 + y).clamp(0, n - 1) as usize
        }
        self.sync()
    }
    pub(super) fn blade(&mut self, k: usize) {
        self.bi = k;
        self.turned = self.t;
        self.sync()
    }
    fn word(&self, i: Item) -> Word {
        let w = |title: &str, sub: String, about: &str| Word { title: title.into(), sub, about: about.into() };
        match i {
            Item::Card(n) => match &self.cards[n] {
                Card::Now(t) => w(&self.tasks[*t].title, spell(self.tasks[*t].minutes), "Вернуться туда, где остановились"),
                Card::App(t) => {
                    let t = &self.tasks[*t];
                    w(&t.title, if self.asked.contains_key(&t.pid) { "закрывается…".into() } else { spell(t.minutes) }, "Переключиться, не закрывая игру")
                }
                Card::Progress => {
                    let (n, all) = (self.info.done(), self.info.ach.len());
                    w("Достижения", format!("{n} из {all}"), "Открыть список достижений этой игры")
                }
                Card::Next(a) => w(&a.name, a.rarity.map_or("Следующее достижение".into(), |v| format!("Следующее, есть у {v:.0}% игроков")), &a.desc),
            },
            Item::Icon(n) => {
                let i = self.icons[n];
                let sub = match i {
                    Icon::Sound if self.st.level >= 0 => format!("{}%", self.st.level),
                    Icon::Music => self.music.track.as_ref().map_or(String::new(), |t| t.title.clone()),
                    Icon::Pad => self.charge.map_or(String::new(), |p| p.text()),
                    Icon::Guide if self.guide == Some(true) => "открыт".into(),
                    _ => String::new(),
                };
                let about = match i {
                    Icon::Home => "Вернуться в меню Orbit. Игра останется открытой",
                    Icon::Switch => "Все открытые игры и программы",
                    Icon::Sound => "Общая громкость и громкость каждой программы",
                    Icon::Pad => "Заряд, вибрация и подсветка",
                    Icon::Stats => "Видеокарта, процессор, память и плашка поверх игры",
                    Icon::Music => "Пауза и следующая песня",
                    Icon::Guide => "Прохождение, карта или видео на втором экране, игра остаётся на первом",
                    Icon::Shot => "Снимок появится на странице игры",
                    Icon::Film => "Видео появится в папке «Изображения», «Orbit»",
                    Icon::Desktop => "Свернуть всё и показать рабочий стол",
                    Icon::End => "Несохранённое в игре пропадёт",
                    Icon::Power => "Сон, перезагрузка, выключение и таймер",
                };
                Word { title: self.named(i).1.into(), sub, about: about.into() }
            }
        }
    }
    /// Значок пункта: обложка, кубок, достижение или глиф
    fn mark(&mut self, g: &mut G, i: Item, b: R, rad: f32, ink: C) {
        match i {
            Item::Card(n) => match &self.cards[n] {
                Card::Now(t) | Card::App(t) => {
                    let t = *t;
                    self.face(g, t, b, rad)
                }
                Card::Progress => {
                    let best = self.info.ach.iter().filter(|a| a.done).map(|a| a.tier()).max();
                    let full = self.info.done() == self.info.ach.len();
                    match best {
                        Some(k) => cup(g, b.cx(), b.cy(), b.w, if full { 3 } else { k }),
                        None => cup_left(g, b.cx(), b.cy(), b.w, 0),
                    }
                }
                Card::Next(a) => {
                    let name = if a.gray.is_empty() { a.icon.clone() } else { a.gray.clone() };
                    let app = self.entry(self.now).map_or(0, |e| e.app);
                    g.rect(b, rad, C(0x2a3142, 1.));
                    if let Some((t, k)) = self.pic(&format!("b{name}"), Src::Badge(app, name.clone())) {
                        g.image(&t.b, b, rad, k)
                    }
                }
            },
            Item::Icon(n) => {
                let ch = self.named(self.icons[n]).0;
                g.glyph(ch, b.cx(), b.cy(), b.w * 0.6, ink)
            }
        }
    }
    fn caption(&self) -> String {
        match &self.pop {
            Some(_) => self.pop_title(),
            None => NAMES[self.here().0].0.into(),
        }
    }
    pub(super) fn paint_cross(&mut self, g: &mut G, dx: f32, a: f32) {
        match self.look {
            4 => self.paint_360(g, dx, a),
            5 => self.paint_two(g, dx, a),
            _ => self.paint_three(g, dx, a),
        }
    }
    /// Прокрутка списка точек высотой step в окне высотой view
    fn roll(&mut self, at: usize, n: usize, step: f32, view: f32) -> f32 {
        let want = (at as f32 * step - (view - step) / 2.).clamp(0., (n as f32 * step - view).max(0.));
        if self.slide.to != want {
            self.slide.to = want;
            self.live = true
        }
        self.slide.v
    }
    fn hint(&self) -> Vec<(Vec<&'static str>, &'static str)> {
        let (a, b) = (|s| (vec!["A"], s), |s| (vec!["B"], s));
        match (&self.pop, self.now.is_some()) {
            (Some(Pop::Guide), _) => vec![(vec!["LT", "RT"], "Листать"), (vec!["LB", "RB"], "Ссылки"), (vec!["X"], "Открыть"), (vec!["Y"], "Назад")],
            (Some(Pop::Switch), _) => vec![a("Перейти"), (vec!["Y"], "Закрыть программу"), b("Назад")],
            (Some(_), _) => vec![a("Выбрать"), b("Назад")],
            (_, true) => vec![a("Выбрать"), (vec!["X"], "Снимок экрана"), b("В игру")],
            _ => vec![a("Выбрать"), b("Закрыть")],
        }
    }
    // ---------- Xbox 360: панель с язычками разделов по бокам ----------
    fn paint_360(&mut self, g: &mut G, dx: f32, a: f32) {
        g.rect(r(-dx, 0., W + 2. * dx, H), 0., BLACK.a(0.55 * a));
        let b = r(480., 168., 960., 744.);
        g.push(0.9 + 0.1 * a, W / 2., H / 2., 0., 0., a);
        g.shadow(b.dy(10.), 4., 50., BLACK.a(0.7));
        // язычки
        let all = self.blades();
        let cur = all.iter().position(|x| x.0 == self.bi).unwrap_or(0);
        let wide = 58.;
        for (n, (k, _)) in all.iter().enumerate().filter(|x| x.0 != cur) {
            let x = if n < cur { b.x - (cur - n) as f32 * (wide + 3.) } else { b.x + b.w + 3. + (n - cur - 1) as f32 * (wide + 3.) };
            let q = r(x, b.y + 14., wide, b.h - 28.);
            g.grad(q, 0., (q.x, 0.), (q.x + q.w, 0.), &[(0., C(0x5d655f, 1.)), (0.5, C(0x3c433e, 1.)), (1., C(0x2a2f2b, 1.))]);
            g.rect(r(q.x, q.y, 2., q.h), 0., WHITE.a(0.25));
            g.glyph(NAMES[*k].1, q.cx(), q.y + 36., 24., WHITE.a(0.9));
            g.on_side(q.cx(), q.y + 76., |g| {
                g.text(NAMES[*k].0, 0., 0., 25., 400, WHITE.a(0.9), 500., Al::L);
            });
            self.hits.push((q, Do::None, (3, *k)))
        }
        g.grad(b, 0., (0., b.y), (0., b.y + b.h), &[(0., C(0x3a413b, 1.)), (0.12, C(0x262b27, 1.)), (1., C(0x111411, 1.))]);
        g.rect(r(b.x, b.y, b.w, 4.), 0., LIME);
        g.text(&self.caption(), b.x + 32., b.y + 52., 36., 400, WHITE, 620., Al::L);
        let mut x = b.x + b.w - 32.;
        x -= g.text(&crate::ui::clock(), x, b.y + 52., 27., 450, WHITE, 120., Al::R) + 26.;
        if let Some(p) = self.charge {
            battery(g, x, b.y + 52., p);
        }
        let l = r(b.x + 24., b.y + 96., 570., 590.);
        let s = r(l.x + l.w + 8., l.y, b.w - 48. - l.w - 8., l.h);
        g.grad(l, 0., (0., l.y), (0., l.y + l.h), &[(0., WHITE), (1., C(0xdfe5e6, 1.))]);
        g.grad(s, 0., (0., s.y), (0., s.y + s.h), &[(0., C(0xb4babb, 1.)), (1., C(0x7e8586, 1.))]);
        caps::line(g, caps::now(), &self.hint(), (b.x + 32., b.y + b.h - 29.), Al::L, 0.86, WHITE.a(0.8), false);
        let k = ease((self.t - self.turned) / 0.22);
        let step = 74.;
        let line = |g: &mut G, c: R, on: bool| {
            if on {
                g.grad(c, 0., (0., c.y), (0., c.y + c.h), &[(0., LIME.mix(WHITE, 0.13)), (1., LIME.mix(BLACK, 0.12))])
            } else {
                g.rect(r(c.x, c.y + c.h - 1.4, c.w, 1.4), 0., C(0xc3cacb, 1.))
            }
        };
        g.clip(l);
        if self.pop.is_some() {
            let rows = self.rows();
            let sy = self.roll(self.pi, rows.len(), step, l.h);
            let about = rows.get(self.pi).map(|q| (q.title.clone(), q.sub.clone()));
            if rows.is_empty() {
                g.text("Других программ нет", l.x + 24., l.y + 40., 22., 450, INK, 500., Al::L);
            }
            for (n, mut q) in rows.into_iter().enumerate() {
                let c = r(l.x, l.y + n as f32 * step - sy, l.w, step);
                let on = self.pi == n;
                line(g, c, on);
                q.sub.clear();
                self.row(g, n, q, c, if on { WHITE } else { INK }, if on { WHITE.a(0.85) } else { INK.a(0.65) });
                self.hits.push((c, Do::None, (2, n)))
            }
            g.unclip();
            if let Some((t, sub)) = about {
                let y = s.y + 26. + g.para(&t, s.x + 24., s.y + 26., 25., 600, INK, s.w - 48., 4) + 14.;
                g.para(&sub, s.x + 24., y, 20., 450, INK.a(0.8), s.w - 48., 7);
            }
        } else {
            let (key, items) = self.here();
            let sy = self.roll(self.at[key], items.len(), step, l.h);
            for (n, i) in items.iter().enumerate() {
                let c = r(l.x + 60. * (1. - k), l.y + n as f32 * step - sy, l.w, step);
                let on = self.at[key] == n;
                line(g, c, on);
                let ink = if on { WHITE } else { INK };
                self.mark(g, *i, r(c.x + 18., c.cy() - 25., 50., 50.), 0., ink);
                let w = self.word(*i);
                g.text(&w.title, c.x + 88., c.cy(), 23., 600, ink, c.w - 110., Al::L);
                self.hits.push((c, Do::None, match i { Item::Card(n) => (0, *n), Item::Icon(n) => (1, *n) }))
            }
            g.unclip();
            if let Some(i) = items.get(self.at[key]).copied() {
                let w = self.word(i);
                let q = r(s.x + 24., s.y + 24., 120., 120.);
                self.mark(g, i, q, 0., INK);
                let mut y = q.y + q.h + 24.;
                y += g.para(&w.title, s.x + 24., y, 25., 600, INK, s.w - 48., 3) + 10.;
                if !w.sub.is_empty() {
                    y += g.para(&w.sub, s.x + 24., y, 20., 500, INK.a(0.75), s.w - 48., 2) + 12.
                }
                g.para(&w.about, s.x + 24., y, 20., 450, INK.a(0.75), s.w - 48., 6);
            }
        }
        g.pop()
    }
    // ---------- PlayStation 3: крест поверх затемнённой игры ----------
    fn paint_three(&mut self, g: &mut G, dx: f32, a: f32) {
        let f = r(-dx, 0., W + 2. * dx, H);
        g.rect(f, 0., C(0x03060c, 0.66 * a));
        g.grad(f, 0., (0., 0.), (0., H), &[(0., self.hue.0.mix(BLACK, 0.3).a(0.12 * a)), (0.45, self.hue.0.a(0.3 * a)), (1., self.hue.0.mix(BLACK, 0.6).a(0.4 * a))]);
        g.push(1., 0., 0., 60. * (1. - a), 0., a);
        const CY: f32 = 330.;
        const X: f32 = 520.;
        let all = self.blades();
        let cur = all.iter().position(|x| x.0 == self.bi).unwrap_or(0);
        if self.turn.to != cur as f32 {
            self.turn.to = cur as f32;
            self.live = true
        }
        let tv = self.turn.v;
        let dim = if self.pop.is_some() { 0.35 } else { 1. };
        g.push(1., 0., 0., 0., 0., dim);
        for (n, (k, _)) in all.iter().enumerate() {
            let on = (1. - (n as f32 - tv).abs()).clamp(0., 1.);
            let x = X + (n as f32 - tv) * 210.;
            if on > 0.2 {
                g.radial(r(x - 90., CY - 90., 180., 180.), x, CY, 90., &[(0., WHITE.a(0.2 * on)), (1., WHITE.a(0.))])
            }
            g.glyph(NAMES[*k].1, x, CY, mix(50., 76., on), WHITE.a(mix(0.6, 1., on)));
            g.text(NAMES[*k].0, x, CY + 62., 20., 550, WHITE.a(on), 240., Al::M);
            self.hits.push((r(x - 80., CY - 60., 160., 130.), Do::None, (3, *k)))
        }
        let (key, items) = self.here();
        let at = self.at[key];
        let k = ease((self.t - self.turned) / 0.25);
        if self.pop.is_none() && self.slide.to != at as f32 {
            // после раздела список встаёт на место сразу
            self.slide.to = at as f32;
            if k < 0.2 {
                self.slide.set(at as f32)
            }
            self.live = true
        }
        let sv = if self.pop.is_none() { self.slide.v } else { at as f32 };
        for (n, i) in items.iter().enumerate() {
            let d = n as f32 - sv;
            // пройденные пункты уходят вверх за ряд разделов
            let y = if d >= 0. { CY + 170. + d * 96. } else { mix(CY + 170., CY - 110., (-d).min(1.)) + (d + 1.).min(0.) * 96. };
            let on = (1. - d.abs()).clamp(0., 1.);
            let hide = ((y - CY).abs() / 110.).clamp(0., 1.).powi(2);
            if !(-60. ..H - 90.).contains(&y) || hide < 0.02 {
                continue;
            }
            g.push(1., 0., 0., 24. * (1. - k), 0., hide * mix(0.72, 1., on) * k);
            let q = mix(52., 80., on);
            self.mark(g, *i, r(X - q / 2., y - q / 2., q, q), 6., WHITE);
            let w = self.word(*i);
            let x = X + 80.;
            g.text(&w.title, x, y - if w.sub.is_empty() { 0. } else { 13. * on }, mix(23., 28., on), if on > 0.5 { 600 } else { 450 }, WHITE, 900., Al::L);
            if on > 0.05 {
                g.text(&w.sub, x, y + 21., 19., 450, WHITE.a(0.8 * on), 900., Al::L);
            }
            g.pop();
            self.hits.push((r(X - 60., y - 44., 960., 88.), Do::None, match i { Item::Card(n) => (0, *n), Item::Icon(n) => (1, *n) }))
        }
        if let Some(i) = items.get(at) {
            let w = self.word(*i);
            g.text(&w.about, X + 80., H - 96., 19., 450, WHITE.a(0.65), 1000., Al::L);
        }
        g.pop();
        // часы на полоске, уходящей за край
        let b = r(1290., 60., W + dx - 1290. + 20., 52.);
        g.grad(b, 6., (b.x, 0.), (b.x + b.w, 0.), &[(0., WHITE.a(0.16)), (1., WHITE.a(0.04))]);
        g.stroke(b, 6., 1.5, WHITE.a(0.4));
        let mut x = 1824.;
        x -= g.text(&crate::ui::clock(), x, b.cy(), 23., 500, WHITE, 160., Al::R) + 28.;
        if let Some(p) = self.charge {
            battery(g, x, b.cy(), p);
        }
        g.text(&self.title(), b.x + 24., b.cy(), 20., 450, WHITE.a(0.85), 300., Al::L);
        caps::line(g, caps::now(), &self.hint(), (96., H - 42.), Al::L, 0.86, WHITE.a(0.7), false);
        if self.pop.is_some() {
            // список выезжает справа, как меню параметров
            let v = self.popped.v.clamp(0., 1.);
            let w = 700.;
            let b = r(W + dx - w, 0., w + 4., H);
            g.push(1., 0., 0., (w + 20.) * (1. - v), 0., v);
            g.grad(b, 0., (b.x, 0.), (b.x + 120., 0.), &[(0., C(0x0c131f, 0.9)), (1., C(0x0c131f, 0.97))]);
            g.rect(r(b.x, 0., 1.5, H), 0., WHITE.a(0.45));
            g.text(&self.pop_title(), b.x + 44., 150., 30., 500, WHITE, w - 90., Al::L);
            g.grad(r(b.x + 44., 184., w - 90., 1.3), 0., (b.x, 0.), (b.x + w, 0.), &[(0., WHITE.a(0.7)), (1., WHITE.a(0.1))]);
            let l = r(b.x + 24., 204., w - 60., 740.);
            let rows = self.rows();
            let step = 82.;
            let sy = self.roll(self.pi, rows.len(), step, l.h);
            if rows.is_empty() {
                g.text("Других программ нет", l.x + 20., l.y + 40., 22., 450, WHITE, 500., Al::L);
            }
            g.clip(l);
            for (n, q) in rows.into_iter().enumerate() {
                let c = r(l.x, l.y + n as f32 * step - sy, l.w, step - 6.);
                if self.pi == n {
                    let p = 0.85 + 0.15 * (self.t * 3.).sin();
                    g.grad(c, 4., (c.x, 0.), (c.x + c.w, 0.), &[(0., WHITE.a(0.28 * p)), (1., WHITE.a(0.05))]);
                    g.rect(r(c.x, c.y, c.w * 0.7, 1.2), 0., WHITE.a(0.6));
                    g.rect(r(c.x, c.y + c.h - 1.2, c.w * 0.7, 1.2), 0., WHITE.a(0.6))
                }
                self.row(g, n, q, c, WHITE, WHITE.a(0.7));
                self.hits.push((c, Do::None, (2, n)))
            }
            g.unclip();
            g.pop()
        }
        g.pop()
    }
    // ---------- PlayStation 2: огоньки в темноте и широкие надписи ----------
    fn paint_two(&mut self, g: &mut G, dx: f32, a: f32) {
        let f = r(-dx, 0., W + 2. * dx, H);
        g.rect(f, 0., C(0x05040c, 0.8 * a));
        g.radial(f, 430., 540., 900., &[(0., C(0x3a2f78, 0.5 * a)), (0.6, C(0x1c1640, 0.35 * a)), (1., C(0x0b0818, 0.))]);
        g.push(1., 0., 0., 0., 0., a);
        ps2::orbs(g, 430., 540., 150., self.t, 1.);
        ps2::say(g, &self.caption(), 110., 90., 40., ps2::PALE, Al::L);
        let mut x = 1810.;
        x -= ps2::say(g, &crate::ui::clock(), x, 90., 36., ps2::PALE, Al::R) + 36.;
        if let Some(p) = self.charge {
            battery(g, x, 90., p);
        }
        let k = ease((self.t - self.turned) / 0.3);
        let cx = 1190.;
        let s = shorten(g, &self.title(), 38., 1150.);
        ps2::say(g, &s, cx, 196., 38., ps2::GOLD, Al::M);
        let list = r(700., 330., 980., 540.);
        if self.pop.is_some() {
            let rows = self.rows();
            let step = 80.;
            let sy = self.roll(self.pi, rows.len(), step, list.h);
            if rows.is_empty() {
                ps2::say(g, "Других программ нет", cx, list.cy(), 32., ps2::PALE, Al::M);
            }
            g.clip(list);
            for (n, q) in rows.into_iter().enumerate() {
                let c = r(list.x, list.y + n as f32 * step - sy, list.w, step - 4.);
                let on = self.pi == n;
                if on {
                    g.grad(c, 4., (c.x, 0.), (c.x + c.w * 0.75, 0.), &[(0., C(0x9fe0ff, 0.24)), (1., C(0x9fe0ff, 0.))])
                }
                self.row(g, n, q, c, if on { C(0x8fdcff, 1.) } else { ps2::PALE }, if on { C(0xcfe9f6, 0.95) } else { C(0x9aa0ac, 1.) });
                self.hits.push((c, Do::None, (2, n)))
            }
            g.unclip()
        } else {
            // разделы строкой, выбранный светится
            let all = self.blades();
            let mut wide: Vec<f32> = vec![];
            for b in &all {
                wide.push(g.width(NAMES[b.0].0, 28., 550) * 1.18)
            }
            let mut x = cx - (wide.iter().sum::<f32>() + 48. * (all.len() - 1) as f32) / 2.;
            for (b, w) in all.iter().zip(wide) {
                ps2::say(g, NAMES[b.0].0, x, 268., 28., if b.0 == self.bi { ps2::PALE } else { C(0x6b6f78, 0.95) }, Al::L);
                self.hits.push((r(x - 16., 238., w + 32., 60.), Do::None, (3, b.0)));
                x += w + 48.
            }
            let (key, items) = self.here();
            let step = 76.;
            let sy = self.roll(self.at[key], items.len(), step, list.h);
            // короткий список стоит посередине
            let top = list.y + ((list.h - items.len() as f32 * step) / 2.).max(0.);
            g.clip(list.grow(6.));
            for (n, i) in items.iter().enumerate() {
                let y = top + (n as f32 + 0.5) * step - sy;
                let on = self.at[key] == n;
                let w = self.word(*i);
                let s = shorten(g, &w.title, 38., 940.);
                ps2::say(g, &s, cx, y, 38., if on { C(0x8fdcff, k) } else { C(0x7c8088, 0.95 * k) }, Al::M);
                self.hits.push((r(list.x, y - step / 2., list.w, step), Do::None, match i { Item::Card(n) => (0, *n), Item::Icon(n) => (1, *n) }))
            }
            g.unclip();
            if let Some(i) = items.get(self.at[key]) {
                let w = self.word(*i);
                let s = if w.sub.is_empty() { w.about } else { w.sub };
                let s = shorten(g, &s, 25., 1150.);
                ps2::say(g, &s, cx, 920., 25., ps2::PALE, Al::M);
            }
        }
        caps::line(g, caps::now(), &self.hint(), (110., H - 42.), Al::L, 0.9, WHITE.a(0.75), false);
        g.pop()
    }
}
fn shorten(g: &mut G, s: &str, size: f32, room: f32) -> String {
    let mut s = s.to_string();
    if g.width(&s, size, 550) * 1.18 <= room {
        return s;
    }
    while s.chars().count() > 1 && g.width(&format!("{s}…"), size, 550) * 1.18 > room {
        s.pop();
    }
    format!("{}…", s.trim_end())
}
