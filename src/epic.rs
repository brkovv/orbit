//! Epic Games: сайт внутри Orbit и игры из списка лаунчера, которых нет на диске.
//! Список лаунчер хранит сам, Orbit его только читает. Покупает человек на сайте, ставит игры лаунчер.
use crate::catalog::{dir, entry, var, Entry};
use serde_json::Value;
use std::{collections::HashSet, fs, path::PathBuf};

pub const LIBRARY: &str = "com.epicgames.launcher://store/library";
/// Страницы сайта: витрина и бесплатные игры недели
pub const SITES: [&str; 2] = ["https://store.epicgames.com/ru/", "https://store.epicgames.com/ru/free-games"];

fn data() -> PathBuf {
    var("ProgramData").join("Epic/EpicGamesLauncher/Data")
}
pub fn installed() -> bool {
    data().is_dir()
}
fn unbase(b: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(b.len() / 4 * 3);
    let (mut v, mut n) = (0u32, 0);
    for c in b.iter().filter(|c| !c.is_ascii_whitespace() && **c != b'=') {
        let x = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        v = v << 6 | x as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((v >> n) as u8);
            v &= (1 << n) - 1
        }
    }
    Some(out)
}
/// Лаунчер теряет нелатинские буквы и пишет вместо них «?». Имя картинки помогает вспомнить название.
fn title(s: &str, pic: &str) -> String {
    if !s.contains("??") {
        // одиночный «?» перед пробелом или двоеточием — потерянный знак ™
        return s.replace("? ", " ").replace("?:", ":").trim().to_string();
    }
    let file = pic.split('?').next().unwrap_or_default().rsplit('/').next().unwrap_or_default();
    let words: Vec<String> = if let Some(x) = file.strip_prefix("EGS_") {
        // EGS_HogwartsLegacy_Studio_...
        let mut out = vec![String::new()];
        let mut low = false;
        for c in x.split('_').next().unwrap_or_default().chars() {
            if c.is_uppercase() && low {
                out.push(String::new())
            }
            low = !c.is_uppercase();
            out.last_mut().unwrap().push(c)
        }
        out
    } else {
        // the-darkside-detective-offer-y3rod.jpg
        let mut v: Vec<&str> = file.split('.').next().unwrap_or_default().trim_start_matches("download-").split('-').collect();
        if v.len() > 1 {
            v.pop();
        }
        v.retain(|w| *w != "offer");
        v.iter().map(|w| w.chars().take(1).flat_map(char::to_uppercase).chain(w.chars().skip(1)).collect()).collect()
    };
    let t = words.join(" ").trim().to_string();
    if t.is_empty() { "Игра Epic Games".into() } else { t }
}
fn games(v: &Value, have: &HashSet<String>) -> Vec<(Entry, [Option<String>; 2])> {
    let mut out: Vec<(Entry, [Option<String>; 2])> = vec![];
    for e in v.as_array().into_iter().flatten() {
        let has = |k: &str| e["categories"].as_array().into_iter().flatten().any(|c| c["path"].as_str() == Some(k));
        if !has("games") || !has("applications") || e["mainGameItem"]["id"].as_str().is_some_and(|s| !s.is_empty()) {
            continue;
        }
        let windows = |r: &&Value| r["platform"].as_array().into_iter().flatten().any(|p| matches!(p.as_str(), Some("Windows" | "Win32")));
        let Some(app) = e["releaseInfo"].as_array().into_iter().flatten().find(windows).and_then(|r| r["appId"].as_str()) else { continue };
        if app.is_empty() || !app.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c)) || have.contains(app) {
            continue;
        }
        let pic = |k: &str| e["keyImages"].as_array().into_iter().flatten().find(|i| i["type"].as_str() == Some(k)).and_then(|i| i["url"].as_str()).map(|s| s.replace(' ', "%20"));
        let (tall, wide) = (pic("DieselGameBoxTall"), pic("DieselGameBox"));
        let name = title(e["title"].as_str().unwrap_or_default(), tall.as_deref().or(wide.as_deref()).unwrap_or_default());
        let mut x = entry(&name, "Epic Games", format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true"), true);
        x.absent = true;
        if !out.iter().any(|o| o.0.id == x.id) {
            out.push((x, [tall.map(|u| u + "?h=800&quality=medium&resize=1&w=600"), wide.map(|u| u + "?h=1080&quality=medium&resize=1&w=1920")]))
        }
    }
    out.sort_by_key(|x| x.0.name.to_lowercase());
    out
}
/// Поставленные до конца игры: недокачанная ещё считается отсутствующей
fn have() -> HashSet<String> {
    let mut m = HashSet::new();
    for f in crate::catalog::files(&data().join("Manifests"), 0) {
        if let Some(v) = f.extension().is_some_and(|e| e == "item").then(|| fs::read(&f).ok()).flatten().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
            if v["bIsIncompleteInstall"].as_bool() != Some(true) {
                m.extend(v["AppName"].as_str().map(String::from))
            }
        }
    }
    m
}
pub fn absent() -> Vec<Entry> {
    let Some(v) = fs::read(data().join("Catalog/catcache.bin")).ok().filter(|b| b.len() < 64 << 20).and_then(|b| unbase(&b)).and_then(|b| serde_json::from_slice(&b).ok()) else { return vec![] };
    let at = dir().join("Epic");
    games(&v, &have())
        .into_iter()
        .map(|(mut e, pics)| {
            let app = e.id.split("apps/").nth(1).and_then(|s| s.split('?').next()).unwrap_or_default().to_string();
            for (to, url, k) in [(&mut e.art, &pics[0], "tall"), (&mut e.hero, &pics[1], "wide")] {
                if let Some(u) = url {
                    // картинка скачается, когда игру впервые покажут
                    *to = at.join(format!("{app}-{k}.jpg"));
                    crate::load::later(to.clone(), u)
                }
            }
            e
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn lost_letters_come_back() {
        assert_eq!(title("LEGO? Star Wars?: The Skywalker Saga", ""), "LEGO Star Wars: The Skywalker Saga");
        assert_eq!(title("Where is it?", ""), "Where is it?");
        assert_eq!(title("????????. ????????", "https://a/b/EGS_HogwartsLegacy_AvalancheSoftware_S1_2560x1440-aa"), "Hogwarts Legacy");
        assert_eq!(title("??? ? ??", "https://a/ogu-and-the-secret-forest-1uk56.png"), "Ogu And The Secret Forest");
        assert_eq!(title("????", "https://a/download-the-darkside-detective-offer-1p2jt.jpg?x=1"), "The Darkside Detective");
        assert_eq!(title("????", ""), "Игра Epic Games")
    }
    #[test]
    fn only_whole_games_that_are_missing() {
        let g = |app: &str, cats: &[&str], main: &str, os: &str| json!({
            "title": app, "categories": cats.iter().map(|c| json!({"path": c})).collect::<Vec<_>>(), "mainGameItem": {"id": main},
            "releaseInfo": [{"appId": app, "platform": [os]}], "keyImages": [{"type": "DieselGameBoxTall", "url": "https://cdn1.epicgames.com/a b.jpg"}]
        });
        let both = ["games", "applications"];
        let v = json!([
            g("b", &both, "", "Windows"), g("a", &both, "", "Win32"), g("a", &both, "", "Windows"), g("have", &both, "", "Windows"),
            g("mac", &both, "", "Mac"), g("dlc", &both, "b", "Windows"), g("tool", &["applications"], "", "Windows"), g("x&y", &both, "", "Windows"), 5
        ]);
        let r = games(&v, &["have".to_string()].into());
        assert_eq!(r.iter().map(|x| x.0.name.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert!(r[0].0.absent && r[0].0.id == "com.epicgames.launcher://apps/a?action=launch&silent=true");
        assert!(r[0].1[0].as_ref().unwrap().starts_with("https://cdn1.epicgames.com/a%20b.jpg?") && r[0].1[1].is_none());
        assert_eq!(unbase(b"SGVsbG8=\r\n").unwrap(), b"Hello");
        assert!(unbase(b"{}").is_none() && games(&Value::Null, &Default::default()).is_empty())
    }
    /// Список лаунчера на этом компьютере; только чтение
    #[test]
    #[ignore]
    fn here() {
        let v = absent();
        println!("{} игр: {:?}", v.len(), v.iter().map(|e| e.name.as_str()).collect::<Vec<_>>())
    }
}
