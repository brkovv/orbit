//! Общая страница достижений и итоги недели. Только локальные данные Steam и журнал самого Orbit.
use crate::{
    catalog::{dir, files, now, Entry},
    steam::{Ach, Steam},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
};

#[derive(Clone, Debug, Default)]
pub struct Game {
    pub app: u32,
    pub name: String,
    pub done: usize,
    pub all: usize,
    /// Когда получено последнее
    pub last: i64,
}
#[derive(Clone, Debug, Default)]
pub struct Item {
    pub app: u32,
    pub game: String,
    pub a: Ach,
}
/// Итоги года по датам достижений
#[derive(Clone, Debug, Default)]
pub struct Year {
    pub year: i64,
    pub done: usize,
    pub cups: [usize; 4],
    pub months: [usize; 12],
    /// Лучший день и сколько достижений в нём
    pub best: Option<(String, usize)>,
    pub rare: Option<Item>,
    /// Номер, название, достижений за год
    pub games: Vec<(u32, String, usize)>,
}
fn year(all: &[(u32, String, Vec<Ach>)], now: i64) -> Year {
    use crate::ui::{civil, day, day_name};
    let (y, m, _) = civil(now);
    // в январе показываем прошедший год
    let mut v = Year { year: if m == 1 { y - 1 } else { y }, ..Default::default() };
    let mut days: BTreeMap<i64, usize> = BTreeMap::new();
    for (app, game, ach) in all {
        let mut n = 0;
        let mut last = 0;
        for a in ach.iter().filter(|a| a.done) {
            last = last.max(a.time);
            let (y, m, _) = civil(a.time);
            if y != v.year {
                continue;
            }
            n += 1;
            v.cups[a.tier()] += 1;
            v.months[m - 1] += 1;
            *days.entry(day(a.time)).or_default() += 1;
            if let Some(r) = a.rarity {
                if v.rare.as_ref().is_none_or(|x| x.a.rarity.unwrap_or(100.) > r) {
                    v.rare = Some(Item { app: *app, game: game.clone(), a: a.clone() })
                }
            }
        }
        if n > 0 {
            v.done += n;
            v.games.push((*app, game.clone(), n));
            if ach.iter().all(|a| a.done) && civil(last).0 == v.year {
                v.cups[3] += 1
            }
        }
    }
    v.games.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(&b.1)));
    v.best = days.into_iter().max_by_key(|d| (d.1, d.0)).map(|(d, n)| (day_name(d), n));
    v
}
#[derive(Clone, Debug, Default)]
pub struct Sum {
    /// Бронза, серебро, золото, платина
    pub cups: [usize; 4],
    pub points: usize,
    pub games: Vec<Game>,
    pub rare: Vec<Item>,
    pub near: Vec<Item>,
    pub week: Vec<Item>,
    pub year: Year,
    /// Минут за две недели по данным Steam
    pub fortnight: i64,
}
/// Уровень, очки внутри него и сколько нужно до следующего
pub fn level(points: usize) -> (usize, usize, usize) {
    let (mut n, mut left) = (1, points);
    loop {
        let need = [60, 90, 450, 900, 1350, 1800, 2250, 2700, 3150, 3600][(n / 100).min(9)];
        if left < need {
            return (n, left, need);
        }
        left -= need;
        n += 1
    }
}
pub fn collect(steam: &Steam) -> Sum {
    let head = format!("UserGameStats_{}_", steam.user);
    let mut all = vec![];
    let names = steam.names();
    for p in files(&steam.root.join("appcache/stats"), 0) {
        let name = p.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let Some(app) = name.strip_prefix(&head).and_then(|s| s.parse::<u32>().ok()) else { continue };
        if let Some((name, ach)) = steam.read(app) {
            all.push((app, names.get(&app).cloned().unwrap_or(name), ach))
        }
    }
    Sum { fortnight: steam.fortnight(), ..sum(all, now()) }
}
fn sum(all: Vec<(u32, String, Vec<Ach>)>, now: i64) -> Sum {
    let mut s = Sum { year: year(&all, now), ..Default::default() };
    for (app, game, ach) in all {
        let done = ach.iter().filter(|a| a.done).count();
        if done == 0 {
            continue;
        }
        if done == ach.len() {
            s.cups[3] += 1
        }
        s.games.push(Game { app, name: game.clone(), done, all: ach.len(), last: ach.iter().filter(|a| a.done).map(|a| a.time).max().unwrap_or(0) });
        for a in ach {
            let it = |a: Ach| Item { app, game: game.clone(), a };
            if a.done {
                s.cups[a.tier()] += 1;
                if a.time > now - 7 * 86400 {
                    s.week.push(it(a.clone()))
                }
                if a.rarity.is_some() {
                    s.rare.push(it(a))
                }
            } else if !a.hidden && (a.max > 0 && a.cur * 2 >= a.max || a.rarity.is_some_and(|r| r >= 40.)) {
                s.near.push(it(a))
            }
        }
    }
    s.points = s.cups[0] * 15 + s.cups[1] * 30 + s.cups[2] * 90 + s.cups[3] * 300;
    s.games.sort_by_key(|g| -g.last);
    s.week.sort_by_key(|i| -i.a.time);
    s.rare.sort_by(|a, b| a.a.rarity.unwrap_or(100.).total_cmp(&b.a.rarity.unwrap_or(100.)));
    s.rare.truncate(60);
    let part = |a: &Ach| if a.max > 0 { a.cur as f32 / a.max as f32 } else { 0. };
    s.near.sort_by(|a, b| {
        let k = |a: &Ach| if part(a) >= 0.5 { part(a) } else { 0. };
        k(&b.a).total_cmp(&k(&a.a)).then(b.a.rarity.unwrap_or(0.).total_cmp(&a.a.rarity.unwrap_or(0.)))
    });
    s.near.truncate(60);
    s
}

/// Сколько минут играли по дням. Время Steam берётся как прирост между запусками Orbit.
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Log {
    /// Первый день журнала
    pub since: i64,
    days: BTreeMap<i64, HashMap<String, i64>>,
    steam: HashMap<u32, i64>,
    names: HashMap<String, String>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Week {
    /// Минуты за каждый из семи дней, последний — сегодня
    pub days: [i64; 7],
    /// Ключ, название, минуты
    pub games: Vec<(String, String, i64)>,
    /// Сколько дней из семи уже есть в журнале
    pub full: i64,
}
pub fn key(e: &Entry) -> String {
    if e.app > 0 { format!("steam:{}", e.app) } else { e.id.clone() }
}
impl Log {
    pub fn read() -> Self {
        fs::read(dir().join("played.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self) {
        let _ = fs::create_dir_all(dir());
        let tmp = dir().join("played.tmp");
        if fs::write(&tmp, serde_json::to_vec(self).unwrap_or_default()).is_ok() {
            let _ = fs::rename(tmp, dir().join("played.json"));
        }
    }
    pub fn add(&mut self, day: i64, key: &str, name: &str, minutes: i64) {
        if self.since == 0 {
            self.since = day
        }
        *self.days.entry(day).or_default().entry(key.into()).or_default() += minutes;
        self.names.insert(key.into(), name.into());
        self.days.retain(|d, _| *d > day - 400);
    }
    /// Сверяет счётчики Steam. day переводит время в номер дня.
    pub fn sync(&mut self, played: &HashMap<u32, (i64, i64)>, name: impl Fn(u32) -> String, today: i64, day: impl Fn(i64) -> i64) -> bool {
        let fresh = self.since == 0;
        if fresh {
            self.since = today
        }
        let mut new = fresh;
        for (app, (min, last)) in played {
            let old = self.steam.insert(*app, *min);
            new |= old != Some(*min);
            let more = match old {
                Some(o) => min - o,
                // при первом запуске неизвестно, когда сыграно; новая игра сыграна уже при нас
                None if fresh => 0,
                None => *min,
            };
            let d = day(*last).min(today);
            if more > 0 && d >= self.since {
                self.add(d, &format!("steam:{app}"), &name(*app), more)
            }
        }
        new
    }
    pub fn week(&self, today: i64) -> Week {
        let mut w = Week { full: if self.since == 0 { 0 } else { (today - self.since + 1).clamp(1, 7) }, ..Default::default() };
        let mut all: HashMap<&String, i64> = HashMap::new();
        for (d, v) in self.days.range(today - 6..=today) {
            for (k, m) in v {
                w.days[(d - today + 6) as usize] += m;
                *all.entry(k).or_default() += m
            }
        }
        w.games = all.into_iter().map(|(k, m)| (k.clone(), self.names.get(k).cloned().unwrap_or_default(), m)).collect();
        w.games.sort_by(|a, b| b.2.cmp(&a.2).then(a.1.cmp(&b.1)));
        w
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn levels_and_lists() {
        assert_eq!(level(0), (1, 0, 60));
        assert_eq!(level(60 * 99), (100, 0, 90));
        assert_eq!(level(60 * 99 + 90 * 100 + 5), (200, 5, 450));
        let a = |done, time, rarity, cur, max| Ach { done, time, rarity: Some(rarity), cur, max, ..Default::default() };
        let now = 10_000_000;
        let s = sum(
            vec![
                (1, "Вся".into(), vec![a(true, now - 100, 5., 0, 0), a(true, 5, 80., 0, 0)]),
                (2, "Часть".into(), vec![a(true, 9, 20., 0, 0), a(false, 0, 1., 9, 10), a(false, 0, 90., 0, 0), a(false, 0, 2., 1, 10)]),
                (3, "Пустая".into(), vec![a(false, 0, 90., 0, 0)]),
            ],
            now,
        );
        assert_eq!((s.cups, s.points), ([1, 1, 1, 1], 435));
        assert_eq!((s.games.len(), s.games[0].app, s.week.len(), s.rare[0].a.rarity), (2, 1, 1, Some(5.)));
        // сначала то, где виден прогресс, затем то, что есть у большинства
        assert_eq!(s.near.iter().map(|i| i.a.rarity.unwrap()).collect::<Vec<_>>(), [1., 90.]);
    }
    #[test]
    fn year_in_one_picture() {
        let day = |d: i64| d * 86400 + 43200;
        // 20454 — 1 января 2026 года
        let a = |d: i64, r| Ach { done: d > 0, time: day(d), rarity: Some(r), ..Default::default() };
        let all = vec![(1, "Первая".into(), vec![a(20453, 9.), a(20460, 30.), a(20460, 3.)]), (2, "Вторая".into(), vec![a(20700, 50.), Ach::default()])];
        let y = year(&all, day(20800));
        assert_eq!((y.year, y.done, y.cups[3], y.months[0], y.games[0].2), (2026, 3, 1, 2, 2));
        assert_eq!((y.best.unwrap(), y.rare.unwrap().a.rarity), (("7 января".into(), 2), Some(3.)));
        assert_eq!((year(&all, day(20820)).year, year(&all, day(20453)).done), (2026, 1));
    }
    #[test]
    fn week_counts_only_what_was_played() {
        let mut l = Log::default();
        let name = |a: u32| format!("Игра {a}");
        let day = |t: i64| t;
        let p = |v: &[(u32, i64, i64)]| v.iter().map(|x| (x.0, (x.1, x.2))).collect::<HashMap<_, _>>();
        assert!(l.sync(&p(&[(1, 500, 100)]), name, 100, day));
        assert_eq!(l.week(100), Week { full: 1, ..Default::default() });
        assert!(!l.sync(&p(&[(1, 500, 100)]), name, 100, day));
        // сыграно позавчера без Orbit, новая игра сегодня, счётчик старой игры не вырос
        l.sync(&p(&[(1, 560, 101), (2, 30, 103), (3, 0, 0)]), name, 103, day);
        l.add(103, "x.exe", "Своя", 5);
        l.add(103, "x.exe", "Своя", 1);
        let w = l.week(103);
        assert_eq!((w.days, w.full), ([0, 0, 0, 0, 60, 0, 36], 4));
        assert_eq!(w.games.iter().map(|g| (g.1.as_str(), g.2)).collect::<Vec<_>>(), [("Игра 1", 60), ("Игра 2", 30), ("Своя", 6)]);
        assert_eq!(l.week(120).days, [0; 7]);
    }
}
