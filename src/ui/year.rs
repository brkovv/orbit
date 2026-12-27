//! Итоги года одной картинкой и частицы живого фона.
use super::*;

pub const MOTES: [&str; 5] = ["Выключены", "Пылинки", "Снег", "Искры", "Светлячки"];
const MON: [&str; 12] = ["Янв", "Фев", "Мар", "Апр", "Май", "Июн", "Июл", "Авг", "Сен", "Окт", "Ноя", "Дек"];

impl Ui {
    /// Частицы поверх фона: только в меню, во время игры Orbit не рисует ничего
    pub(super) fn draw_motes(&self, g: &mut G) {
        let kind = self.p.dust.min(4);
        if kind == 0 || self.three() || self.two() {
            return;
        }
        let f = g.full();
        let t = self.drift;
        let light = self.pal().light;
        let hue = self.hue();
        let c = match kind {
            2 => if light { C(0x9db4cf, 1.) } else { WHITE },
            3 => C(0xff9a3c, 1.),
            4 => C(0xd8ff7a, 1.).mix(hue, 0.25),
            _ => if light { hue.mix(BLACK, 0.2) } else { hue.mix(WHITE, 0.75) },
        };
        for i in 0..[0, 90, 120, 90, 48][kind] {
            let h = |k: u32| ((i as u32 + 1).wrapping_mul(2654435761).wrapping_mul(k).rotate_left(k * 5) % 1000) as f32 / 1000.;
            // дальние частицы мельче, медленнее и бледнее
            let near = 0.35 + 0.65 * h(3);
            let (vx, vy) = match kind {
                2 => (0.004 + 0.01 * h(5), 0.03 + 0.045 * near),
                3 => (0.006 * (h(5) - 0.5), -0.05 - 0.07 * near),
                4 => (0.006 * (h(5) - 0.5), 0.004 * (h(7) - 0.5)),
                _ => (0.005 + 0.006 * h(5), -0.006 - 0.01 * near),
            };
            let sway = (t * (0.3 + 0.5 * h(11)) + 6.3 * h(13)).sin();
            let u = (h(17) + vx * t + 0.012 * sway * if kind == 4 { 3. } else { 1. }).rem_euclid(1.);
            let v = (h(19) + vy * t + if kind == 4 { 0.03 * (t * 0.37 + 6.3 * h(23)).cos() } else { 0. }).rem_euclid(1.);
            let twinkle = 0.55 + 0.45 * (t * (0.6 + 1.4 * h(29)) + 6.3 * h(31)).sin();
            // у краёв частицы проявляются и гаснут
            let edge = (v.min(1. - v) * 9.).min(1.);
            let a = edge * near * (1. - 0.5 * self.page.v.clamp(0., 1.)) * match kind {
                2 => 0.62,
                3 => 1.3 * twinkle * if v < 0.5 { v * 2. } else { 1. },
                4 => 1.4 * twinkle.powi(2),
                _ => 0.7 * twinkle,
            };
            let q = near * [0., 3.2, 3.8, 3., 3.8][kind];
            let (x, y) = (f.x + f.w * u, f.y + f.h * v);
            if kind >= 3 {
                g.radial(r(x - q * 7., y - q * 7., q * 14., q * 14.), x, y, q * 7., &[(0., c.a(0.3 * a)), (1., c.a(0.))])
            }
            g.dot(x, y, q, c.a(a))
        }
    }
    /// Картинка с итогами на весь холст 1920×1080
    pub fn draw_year(&mut self, g: &mut G) {
        let Some(s) = self.sum.clone() else { return };
        let y = &s.year;
        let f = r(0., 0., W, H);
        let hue = self.hue();
        g.rect(f, 0., C(0x05070c, 1.));
        g.grad(f, 0., (0., 0.), (W, H), &[(0., hue.mix(BLACK, 0.5)), (0.6, hue.mix(C(0x05070c, 1.), 0.86)), (1., C(0x05070c, 1.))]);
        // фон — самая отмеченная игра года
        let at = |u: &Self, app: u32| u.lib.iter().position(|e| e.app == app && app > 0);
        let hero = y.games.first().and_then(|x| at(self, x.0)).map(|i| self.lib[i].hero.clone()).filter(|p| !p.as_os_str().is_empty());
        if let Some((t, a)) = hero.and_then(|p| self.pic("year", || Src::File(p, 1920))) {
            let z = unsafe { t.b.GetSize() };
            let k = (W / z.width).max(H / z.height);
            g.clip(f);
            g.image(&t.b, r((W - z.width * k) / 2., (H - z.height * k) / 2., z.width * k, z.height * k), 0., a * 0.75);
            g.unclip();
            let d = C(0x05070c, 1.);
            g.grad(f, 0., (0., 0.), (W, 0.), &[(0., d.a(0.93)), (0.55, d.a(0.78)), (1., d.a(0.45))]);
            g.grad(f, 0., (0., 0.), (0., H), &[(0., d.a(0.1)), (1., d.a(0.8))])
        }
        let soft = WHITE.a(0.72);
        g.text("Мой год в играх", 100., 104., 34., 600, soft, 900., Al::L);
        g.text(&y.year.to_string(), 92., 216., 180., 800, WHITE, 800., Al::L);
        // крупные числа
        let from = day_start(y.year);
        let list: Vec<&Entry> = self.lib.iter().filter(|e| e.game && e.last >= from).collect();
        let mut nums = vec![(y.done.to_string(), plural(y.done as i64, ["достижение", "достижения", "достижений"]).split_once(' ').map_or(String::new(), |x| x.1.into()))];
        nums.push((list.len().to_string(), plural(list.len() as i64, ["игра запускалась", "игры запускались", "игр запускалось"]).split_once(' ').map_or(String::new(), |x| x.1.into())));
        if let Some((d, n)) = &y.best {
            nums.push((n.to_string(), format!("за один день, {d}")))
        }
        let mut x = 100.;
        for (n, s) in nums {
            let w = g.text(&n, x, 372., 76., 750, WHITE, 400., Al::L);
            let q = g.text(&s, x, 430., 23., 500, soft, 420., Al::L);
            x += w.max(q) + 64.
        }
        // месяцы
        let b = r(100., 490., 860., 230.);
        g.rect(b, 28., C(0x0c111c, 0.66));
        g.stroke(b.grow(-0.75), 28., 1.5, WHITE.a(0.12));
        g.text("Достижения по месяцам", b.x + 32., b.y + 36., 22., 600, soft, 500., Al::L);
        let top = y.months.iter().copied().max().unwrap_or(0).max(1) as f32;
        let bar = hue.mix(WHITE, 0.45);
        for (n, m) in y.months.iter().enumerate() {
            let x = b.x + 32. + n as f32 * 67.;
            let q = 96. * *m as f32 / top;
            g.rect(r(x, b.y + 188. - q.max(4.), 52., q.max(4.)), 7., if *m > 0 { bar } else { WHITE.a(0.12) });
            if *m > 0 {
                g.text(&m.to_string(), x + 26., b.y + 174. - q.max(4.), 18., 650, WHITE, 60., Al::M);
            }
            g.text(MON[n], x + 26., b.y + 208., 16., 500, WHITE.a(0.6), 60., Al::M);
        }
        // кубки
        let c = r(100., 744., 860., 116.);
        g.rect(c, 28., C(0x0c111c, 0.66));
        g.stroke(c.grow(-0.75), 28., 1.5, WHITE.a(0.12));
        for (k, n) in y.cups.iter().rev().enumerate() {
            let x = c.x + 66. + k as f32 * 208.;
            cup(g, x, c.cy(), 74., 3 - k);
            g.text(&n.to_string(), x + 50., c.cy() - 14., 34., 700, WHITE, 130., Al::L);
            g.text(["Платина", "Золото", "Серебро", "Бронза"][k], x + 50., c.cy() + 20., 18., 500, soft, 130., Al::L);
        }
        // самое редкое
        if let Some(x) = &y.rare {
            let q = r(100., 884., 860., 116.);
            g.rect(q, 28., C(0x0c111c, 0.66));
            g.stroke(q.grow(-0.75), 28., 1.5, WHITE.a(0.12));
            self.badge(g, x.app, &x.a, r(q.x + 20., q.y + 18., 80., 80.), 16.);
            g.text(&format!("Самое редкое: {}", x.a.name), q.x + 124., q.y + 42., 24., 650, WHITE, 700., Al::L);
            g.text(&format!("{}  ·  есть у {:.1}% игроков", x.game, x.a.rarity.unwrap_or(0.)), q.x + 124., q.y + 78., 20., 500, soft, 700., Al::L);
        }
        // игры года
        g.text("Главные игры", 1020., 516., 26., 650, WHITE, 500., Al::L);
        for (n, (app, name, k)) in y.games.iter().take(4).enumerate() {
            let q = r(1020., 550. + n as f32 * 114., 800., 100.);
            g.rect(q, 24., C(0x0c111c, 0.66));
            g.stroke(q.grow(-0.75), 24., 1.5, WHITE.a(0.12));
            self.face(g, *app, name, r(q.x + 14., q.y + 14., 72., 72.));
            g.text(name, q.x + 106., q.y + 36., 24., 650, WHITE, 660., Al::L);
            let mut m = vec![plural(*k as i64, ["достижение за год", "достижения за год", "достижений за год"])];
            if let Some(i) = at(self, *app).filter(|i| self.lib[*i].minutes > 0) {
                m.push(format!("всего {}", hours(self.lib[i].minutes)))
            }
            g.text(&m.join("  ·  "), q.x + 106., q.y + 68., 19., 500, soft, 660., Al::L);
        }
        if y.games.is_empty() {
            g.text("В этом году достижений пока нет", 1020., 580., 24., 500, soft, 760., Al::L);
        }
        self.logo_mark(g, 1700., 1040., 0.62, 0., WHITE.a(0.8));
        g.text("ORBIT", 1820., 1041., 22., 700, WHITE.a(0.8), 200., Al::R);
    }
}
