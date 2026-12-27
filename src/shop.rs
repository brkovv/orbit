//! Магазин Steam: витрина, поиск, цены и страница игры из открытых данных store.steampowered.com.
//! Покупку Orbit не проводит: вход и оплату человек подтверждает сам на странице Steam.
use crate::{spotify::ask, web::enc};
use serde_json::Value;
use std::{
    sync::{
        atomic::{AtomicU32, Ordering::Relaxed},
        mpsc::{channel, Sender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
const HOME: &str = "https://store.steampowered.com";

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Good {
    pub app: u32,
    pub name: String,
    /// Цена сейчас; пусто — без цены
    pub now: String,
    pub was: String,
    pub off: u64,
    pub pic: String,
}
#[derive(Clone, Default, Debug)]
pub struct Page {
    pub good: Good,
    pub about: String,
    pub date: String,
    pub maker: String,
    pub kinds: String,
    pub free: bool,
    pub soon: bool,
    pub pad: bool,
    /// Дополнение, для которого нужна сама игра
    pub extra: bool,
    /// Снимки: маленький и большой
    pub shots: Vec<(String, String)>,
}
#[derive(Clone, Default)]
pub struct State {
    pub shelves: Vec<(&'static str, Vec<Good>)>,
    pub found: Vec<Good>,
    pub query: String,
    pub page: Option<Page>,
    pub say: String,
}
pub enum Job {
    Front,
    Find(String),
    Look(u32),
}
/// Цена из сотых долей: «1 299 ₽», «33,99 zł»
pub fn money(v: u64, cur: &str) -> String {
    let s = (v / 100).to_string();
    let mut t = String::new();
    for (n, c) in s.chars().enumerate() {
        if n > 0 && (s.len() - n) % 3 == 0 {
            t.push('\u{A0}')
        }
        t.push(c)
    }
    if v % 100 > 0 {
        t += &format!(",{:02}", v % 100)
    }
    let sign = match cur {
        "PLN" => "zł",
        "RUB" => "₽",
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        "UAH" => "₴",
        "KZT" => "₸",
        c => c,
    };
    format!("{t}\u{A0}{sign}")
}
/// Поиску нужна страна, а витрина называет только валюту: берём страну с теми же ценами
fn land(cur: &str) -> &'static str {
    match cur {
        "PLN" => "PL",
        "RUB" => "RU",
        "EUR" => "DE",
        "GBP" => "GB",
        "UAH" => "UA",
        "KZT" => "KZ",
        "CHF" => "CH",
        "NOK" => "NO",
        "CAD" => "CA",
        "AUD" => "AU",
        "JPY" => "JP",
        "CNY" => "CN",
        "BRL" => "BR",
        "INR" => "IN",
        _ => "US",
    }
}
fn text(v: &Value) -> String {
    let s = v.as_str().unwrap_or_default();
    let s = s.replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">").replace("&nbsp;", " ").replace("&amp;", "&");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn list(v: &Value, key: &str, n: usize) -> String {
    let one = |x: &Value| if key.is_empty() { text(x) } else { text(&x[key]) };
    v.as_array().into_iter().flatten().map(one).filter(|s| !s.is_empty()).take(n).collect::<Vec<_>>().join(", ")
}
/// Товар витрины или поиска; наборы и подборки пропускаются
fn good(v: &Value) -> Option<Good> {
    let game = match &v["type"] {
        Value::String(s) => s == "app",
        t => t.as_u64() == Some(0),
    };
    let app = v["id"].as_u64().filter(|n| *n > 0 && game)? as u32;
    let (p, cur, was, now) = match v.get("price") {
        Some(p) => (true, &p["currency"], &p["initial"], &p["final"]),
        None => (false, &v["currency"], &v["original_price"], &v["final_price"]),
    };
    let (was, now) = (was.as_u64().unwrap_or(0), now.as_u64().unwrap_or(0));
    let cur = cur.as_str().unwrap_or_default();
    let cut = was > now && now > 0;
    Some(Good {
        app,
        name: text(&v["name"]),
        now: if now > 0 { money(now, cur) } else { String::new() },
        was: if cut { money(was, cur) } else { String::new() },
        off: if !cut { 0 } else if p { (was - now) * 100 / was } else { v["discount_percent"].as_u64().unwrap_or(0) },
        pic: v["header_image"].as_str().or(v["tiny_image"].as_str()).unwrap_or_default().into(),
    })
}
fn goods(v: &Value) -> Vec<Good> {
    let mut out: Vec<Good> = vec![];
    for g in v.as_array().into_iter().flatten().filter_map(good) {
        if !out.iter().any(|x| x.app == g.app) {
            out.push(g)
        }
    }
    out
}
fn front(v: &Value) -> Vec<(&'static str, Vec<Good>)> {
    [("Скидки", "specials"), ("Лидеры продаж", "top_sellers"), ("Новинки", "new_releases"), ("Скоро", "coming_soon")]
        .into_iter()
        .map(|(n, k)| (n, goods(&v[k]["items"])))
        .filter(|x| !x.1.is_empty())
        .collect()
}
fn page(v: &Value, app: u32) -> Option<Page> {
    let d = v[app.to_string()].get("data")?;
    let p = &d["price_overview"];
    let cur = p["currency"].as_str().unwrap_or_default();
    let (was, now) = (p["initial"].as_u64().unwrap_or(0), p["final"].as_u64().unwrap_or(0));
    let pic = |v: &Value| v.as_str().unwrap_or_default().to_string();
    Some(Page {
        good: Good {
            app,
            name: text(&d["name"]),
            now: if now > 0 { money(now, cur) } else { String::new() },
            was: if was > now { money(was, cur) } else { String::new() },
            off: p["discount_percent"].as_u64().unwrap_or(0),
            pic: pic(&d["header_image"]),
        },
        about: text(&d["short_description"]),
        date: text(&d["release_date"]["date"]),
        maker: list(&d["developers"], "", 2),
        kinds: list(&d["genres"], "description", 3),
        free: d["is_free"].as_bool().unwrap_or(false),
        soon: d["release_date"]["coming_soon"].as_bool().unwrap_or(false),
        pad: d["controller_support"].as_str() == Some("full"),
        extra: d["type"].as_str() == Some("dlc"),
        shots: d["screenshots"].as_array().into_iter().flatten().take(5).map(|s| (pic(&s["path_thumbnail"]), pic(&s["path_full"]))).collect(),
    })
}
/// Адрес страницы, где человек сам покупает игру
pub fn address(app: u32) -> String {
    format!("{HOME}/app/{app}/?l=russian")
}
fn get(path: &str) -> Result<Value, String> {
    match ask("GET", &format!("{HOME}/api/{path}"), "", &[]) {
        Some((200, v)) if !v.is_null() => Ok(v),
        Some((429 | 403, _)) => Err("Steam просит подождать пару минут".into()),
        Some(_) => Err("Магазин Steam сейчас не отвечает".into()),
        None => Err("Нет связи с магазином Steam".into()),
    }
}
pub struct Shop {
    tx: Sender<Job>,
    state: Arc<Mutex<State>>,
    turn: Arc<AtomicU32>,
    seen: u32,
}
impl Shop {
    pub fn new() -> Self {
        let (tx, rx) = channel::<Job>();
        let (state, turn) = (Arc::new(Mutex::new(State::default())), Arc::new(AtomicU32::new(0)));
        let (s, t) = (state.clone(), turn.clone());
        // поток спит, пока магазин не открыли
        std::thread::spawn(move || {
            let set = |f: &mut dyn FnMut(&mut State)| {
                f(&mut s.lock().unwrap());
                t.fetch_add(1, Relaxed);
            };
            let (mut at, mut cc) = (None::<Instant>, "");
            while let Ok(mut j) = rx.recv() {
                // из набранных букв ищем только последнее
                if let Job::Find(_) = j {
                    std::thread::sleep(Duration::from_millis(400));
                    while let Ok(n) = rx.try_recv() {
                        let more = matches!(n, Job::Find(_));
                        j = n;
                        if !more {
                            break;
                        }
                    }
                }
                let old = at.is_none_or(|t| t.elapsed().as_secs() > 600);
                if (matches!(j, Job::Front) || cc.is_empty()) && old {
                    match get("featuredcategories/?l=russian") {
                        Ok(v) => {
                            cc = land(v["specials"]["items"][0]["currency"].as_str().unwrap_or_default());
                            at = Some(Instant::now());
                            let f = front(&v);
                            set(&mut |s| (s.shelves, s.say) = (f.clone(), String::new()))
                        }
                        Err(e) => {
                            set(&mut |s| s.say = e.clone());
                            continue;
                        }
                    }
                }
                match j {
                    Job::Front => {}
                    Job::Find(q) if q.trim().is_empty() => set(&mut |s| (s.found, s.query) = (vec![], q.clone())),
                    Job::Find(q) => match get(&format!("storesearch/?l=russian&cc={cc}&term={}", enc(q.trim()))) {
                        Ok(v) => {
                            let f = goods(&v["items"]);
                            set(&mut |s| (s.found, s.query, s.say) = (f.clone(), q.clone(), String::new()))
                        }
                        Err(e) => set(&mut |s| s.say = e.clone()),
                    },
                    Job::Look(app) => match get(&format!("appdetails?l=russian&cc={cc}&appids={app}")) {
                        Ok(v) => {
                            let p = page(&v, app);
                            let say = if p.is_none() { "Steam не показывает эту игру в вашей стране" } else { "" };
                            set(&mut |s| (s.page, s.say) = (p.clone(), say.into()))
                        }
                        Err(e) => set(&mut |s| s.say = e.clone()),
                    },
                }
            }
        });
        Self { tx, state, turn, seen: 0 }
    }
    pub fn tell(&self, j: Job) {
        let _ = self.tx.send(j);
    }
    pub fn news(&mut self) -> Option<State> {
        let t = self.turn.load(Relaxed);
        (std::mem::replace(&mut self.seen, t) != t).then(|| self.state.lock().unwrap().clone())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn prices_read_well() {
        assert_eq!(money(3399, "PLN"), "33,99\u{A0}zł");
        assert_eq!(money(129900, "RUB"), "1\u{A0}299\u{A0}₽");
        assert_eq!(money(5, "SEK"), "0,05\u{A0}SEK")
    }
    #[test]
    fn answers_become_goods() {
        let v = json!([
            {"id": 7, "type": 0, "name": "A &amp; B", "discount_percent": 73, "original_price": 13899, "final_price": 3752, "currency": "PLN", "header_image": "h"},
            {"id": 7, "type": 0, "name": "повтор", "currency": "PLN"},
            {"id": 8, "type": 1, "name": "набор"},
            {"id": 9, "type": 0, "name": "бесплатная", "original_price": null, "final_price": 0, "currency": "PLN"},
            {"id": 10, "type": "app", "name": "поиск", "price": {"currency": "PLN", "initial": 200, "final": 100}, "tiny_image": "t"},
            {"id": 11, "type": "sub", "name": "издание"}, {"name": "без номера"}, 5
        ]);
        let g = goods(&v);
        assert_eq!(g.iter().map(|x| x.app).collect::<Vec<_>>(), [7, 9, 10]);
        assert_eq!((g[0].name.as_str(), g[0].off, g[0].was.as_str()), ("A & B", 73, "138,99\u{A0}zł"));
        assert!(g[1].now.is_empty() && g[1].off == 0);
        assert_eq!((g[2].off, g[2].pic.as_str()), (50, "t"));
        assert!(page(&json!({"7": {"success": false}}), 7).is_none() && page(&Value::Null, 7).is_none());
        let p = page(&json!({"7": {"data": {"name": "A", "is_free": true, "genres": [{"description": "Экшены"}], "developers": ["X", "Y", "Z"], "screenshots": [{"path_thumbnail": "s", "path_full": "b"}]}}}), 7).unwrap();
        assert!(p.free && p.kinds == "Экшены" && p.maker == "X, Y" && p.shots == [("s".to_string(), "b".to_string())])
    }
    /// Настоящий магазин: только чтение
    #[test]
    #[ignore]
    fn live() {
        let mut s = Shop::new();
        let mut wait = |j: Job, ok: &dyn Fn(&State) -> bool| {
            s.tell(j);
            for _ in 0..200 {
                if let Some(n) = s.news() {
                    assert!(n.say.is_empty(), "{}", n.say);
                    if ok(&n) {
                        return n;
                    }
                }
                std::thread::sleep(Duration::from_millis(100))
            }
            panic!("нет ответа")
        };
        for (n, g) in wait(Job::Front, &|s| !s.shelves.is_empty()).shelves {
            println!("{n}: {} | {:?}", g.len(), g[0])
        }
        println!("{:?}", wait(Job::Find("hollow".into()), &|s| !s.found.is_empty()).found);
        println!("{:?}", wait(Job::Look(367520), &|s| s.page.is_some()).page)
    }
}
