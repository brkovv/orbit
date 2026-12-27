//! Какие настройки графики поставить, чтобы получить нужный FPS.
//! Требования игры берутся из магазина Steam, возможности графики — со страниц PCGamingWiki,
//! дальше всё считается на месте. Сеть нужна один раз на игру, ответ хранится месяц.
use crate::catalog::dir;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
use windows::{
    core::*,
    Win32::{
        Graphics::{
            Dxgi::*,
            Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS},
        },
        System::Registry::*,
    },
};

/// Что известно об игре
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Facts {
    pub store: bool,
    pub wiki: bool,
    pub year: u32,
    pub min_gpu: String,
    pub rec_gpu: String,
    pub min_cpu: String,
    pub rec_cpu: String,
    /// Технологии масштабирования и генерации кадров, как они названы на странице
    pub upscale: Vec<String>,
    pub framegen: bool,
    pub rays: bool,
    /// Есть ли режим выше 60 кадров: None — неизвестно
    pub fast: Option<bool>,
}
/// Компьютер
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Rig {
    pub gpu: String,
    pub cpu: String,
    /// Видеопамять, ГБ
    pub vram: u32,
    pub w: u32,
    pub h: u32,
    pub hz: u32,
}
/// Подобранный набор
#[derive(Clone, PartialEq, Debug)]
pub struct Plan {
    /// 0 низкие … 3 ультра
    pub preset: usize,
    /// 0 нет, 1 качество, 2 баланс, 3 производительность
    pub up: usize,
    pub gen: bool,
    pub rays: bool,
    pub fps: u32,
    pub enough: bool,
    /// Во что упирается: процессор, а не видеокарта
    pub cpu: bool,
}
pub const RATES: [u32; 9] = [30, 40, 60, 75, 90, 120, 144, 165, 240];
pub const SIZES: [(u32, u32); 5] = [(1280, 720), (1920, 1080), (2560, 1440), (3440, 1440), (3840, 2160)];
pub const PRESET: [&str; 4] = ["Низкие", "Средние", "Высокие", "Ультра"];
pub const UP: [&str; 4] = ["Выключено", "Качество", "Баланс", "Производительность"];

/// Примерная скорость видеокарт без трассировки лучей: RTX 4070 Ti — 100
const GPUS: &str = "rtx 5090:205 rtx 5080:138 rtx 5070 ti:122 rtx 5070:100 rtx 5060 ti:78 rtx 5060:68 rtx 5050:46 rtx 4090:165 rtx 4080:128 rtx 4070 ti:100 rtx 4070 super:95 rtx 4070:80 rtx 4060 ti:62 rtx 4060:52 rtx 4050:40 rtx 3090:88 rtx 3080 ti:86 rtx 3080:78 rtx 3070 ti:64 rtx 3070:60 rtx 3060 ti:53 rtx 3060:41 rtx 3050:30 rtx 2080 ti:60 rtx 2080:50 rtx 2070 super:46 rtx 2070:40 rtx 2060 super:38 rtx 2060:34 gtx 1660 ti:28 gtx 1660 super:28 gtx 1660:25 gtx 1650 super:22 gtx 1650:17 gtx 1630:11 gtx 1080 ti:46 gtx 1080:36 gtx 1070 ti:33 gtx 1070:29 gtx 1060:21 gtx 1050 ti:12 gtx 1050:9 gt 1030:4 gtx 980 ti:29 gtx 980:23 gtx 970:19 gtx 960:12 gtx 950:10 gtx 780:16 gtx 770:12 gtx 760:9 gtx 750 ti:7 gtx 750:6 gtx 680:11 gtx 670:10 gtx 660:8 gtx 650:4 gtx 580:6 gtx 570:5 gtx 560:4 gtx 550:3 gtx 480:5 gtx 470:4 gtx 460:3 rx 9070 xt:118 rx 9070:105 rx 9060 xt:70 rx 7900 xtx:135 rx 7900 xt:115 rx 7900:92 rx 7800 xt:84 rx 7700 xt:70 rx 7600 xt:50 rx 7600:47 rx 6950 xt:90 rx 6900 xt:84 rx 6800 xt:79 rx 6800:68 rx 6750 xt:58 rx 6700 xt:54 rx 6700:47 rx 6650 xt:43 rx 6600 xt:41 rx 6600:35 rx 6500 xt:17 rx 6400:13 rx 5700 xt:43 rx 5700:38 rx 5600 xt:34 rx 5500 xt:21 vega 64:34 vega 56:30 rx 590:23 rx 580:21 rx 570:18 rx 480:20 rx 470:17 rx 560:10 rx 550:6 rx 460:8 r 9 390:19 r 9 290:18 r 9 380:12 r 9 280:12 r 9 270:9 r 7 370:8 r 7 260:6 hd 7970:12 hd 7950:10 hd 7870:8 hd 7850:7 hd 7770:4 arc a 770:42 arc a 750:38 arc a 580:33 arc a 380:14 arc b 580:50 arc b 570:44";

/// Слова и числа по отдельности: «RTX4070Ti» — rtx, 4070, ti
fn words(s: &str) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    let mut last = 0;
    for c in s.to_lowercase().chars() {
        let k = if c.is_ascii_digit() { 1 } else if c.is_alphabetic() { 2 } else { 0 };
        if k != 0 {
            if k != last {
                v.push(String::new())
            }
            v.last_mut().unwrap().push(c)
        }
        last = k
    }
    v
}
/// Скорость первой узнанной видеокарты в тексте
fn gpu(s: &str) -> Option<f32> {
    let mut t = words(s);
    // «GeForce 1060» без приставки
    if let Some(i) = t.windows(2).position(|w| w[0] == "geforce" && w[1].len() == 4 && w[1].starts_with(['1', '2', '3', '4', '5'])) {
        let new = t[i + 1].as_str() >= "2000";
        t.insert(i + 1, if new { "rtx" } else { "gtx" }.into())
    }
    // «rtx 4070 ti:100 rtx 4070:80»: имя — всё между числами скорости
    let mut table: Vec<(Vec<&str>, f32)> = vec![];
    let mut name = vec![];
    for w in GPUS.split(' ') {
        let (a, n) = w.split_once(':').map_or((w, None), |(a, n)| (a, n.parse().ok()));
        name.push(a);
        if let Some(n) = n {
            table.push((std::mem::take(&mut name), n))
        }
    }
    (0..t.len()).find_map(|i| {
        let hit = table.iter().filter(|(p, _)| !p.is_empty() && t[i..].len() >= p.len() && p.iter().zip(&t[i..]).all(|(a, b)| a == b));
        hit.max_by_key(|x| x.0.len()).map(|x| x.1)
    })
}
/// Скорость одного ядра: Core i7-14700 — 100
fn cpu(s: &str) -> Option<f32> {
    let t = words(s);
    let x3d = s.to_lowercase().contains("x3d");
    let ryzen = t.iter().position(|w| w == "ryzen");
    let core = t.windows(3).position(|w| w[0] == "i" && ["3", "5", "7", "9"].contains(&w[1].as_str()) && w[2].len() >= 3 && w[2].parse::<u32>().is_ok());
    if let Some(i) = core.filter(|i| ryzen.is_none_or(|r| *i < r)) {
        let n = &t[i + 2];
        let gen = if n.len() == 5 { n[..2].parse().ok()? } else if n.len() == 4 { n[..1].parse().ok()? } else { 1 };
        return [(14, 100.), (13, 98.), (12, 90.), (11, 78.), (10, 70.), (9, 67.), (8, 65.), (7, 61.), (6, 58.), (5, 55.), (4, 53.), (3, 48.), (2, 45.)].iter().find(|x| gen >= x.0).map(|x| x.1).or(Some(35.));
    }
    let n = t[ryzen? + 1..].iter().take(3).find(|w| w.len() == 4 && w.parse::<u32>().is_ok())?;
    let v = match &n[..1] {
        "1" => 50.,
        "2" => 55.,
        "3" => 66.,
        "4" => 70.,
        "5" => 83.,
        "7" => 98.,
        "8" => 90.,
        _ => 108.,
    };
    Some(if x3d { v * 1.15 } else { v })
}
/// Кадров в секунду на высоких настройках в 1080p: по видеокарте и по процессору
fn base(f: &Facts, r: &Rig) -> Option<(f32, f32)> {
    let me = gpu(&r.gpu)?;
    // рекомендуемые требования обычно означают 60 кадров на высоких в 1080p, минимальные — около 45 на низких
    let g = match (gpu(&f.rec_gpu), gpu(&f.min_gpu)) {
        (Some(v), _) => 60. * me / v,
        (_, Some(v)) => 45. / PRESET_K[0] * me / v,
        _ => return None,
    };
    let c = cpu(&f.rec_cpu).or_else(|| cpu(&f.min_cpu)).zip(cpu(&r.cpu)).map_or(240., |(need, have)| 90. * have / need);
    Some((g, c))
}
const PRESET_K: [f32; 4] = [1.7, 1.3, 1., 0.78];
const UP_K: [f32; 4] = [1., 1.35, 1.5, 1.75];

/// Самый красивый набор, который даёт нужный FPS с небольшим запасом
pub fn plan(f: &Facts, r: &Rig, size: (u32, u32), want: u32) -> Option<Plan> {
    let (g, c) = base(f, r)?;
    let k = ((size.0 * size.1) as f32 / (1920. * 1080.)).powf(0.75);
    // трассировке нужны RTX, RX 6000 и новее или Arc
    let rt = f.rays && gpu(&r.gpu).is_some_and(|v| v >= 40.) && !r.gpu.contains("GTX");
    let up = !f.upscale.is_empty();
    let gen = f.framegen && gpu(&r.gpu).is_some_and(|v| v >= 40.);
    let mut list: Vec<(usize, usize, bool, bool)> = vec![];
    if rt {
        list.push((3, 0, false, true));
        list.push((3, 1, false, true))
    }
    list.extend([(3, 0, false, false), (3, 1, false, false), (2, 0, false, false), (2, 1, false, false), (2, 2, false, false), (1, 1, false, false), (1, 2, false, false)]);
    list.extend([(2, 1, true, false), (1, 2, true, false), (1, 0, false, false), (0, 0, false, false), (0, 1, false, false), (0, 3, false, false), (0, 3, true, false)]);
    let mut best: Option<Plan> = None;
    for (preset, u, gn, ray) in list {
        if u > 0 && !up || gn && !gen {
            continue;
        }
        let a = g * PRESET_K[preset] * UP_K[u] / k * if ray { 0.55 } else { 1. };
        // генерация кадров помогает и тогда, когда не успевает процессор
        let boost = if gn { 1.6 } else { 1. };
        let mut fps = a.min(c) * boost;
        if f.fast == Some(false) {
            fps = fps.min(60.)
        }
        let p = Plan { preset, up: u, gen: gn, rays: ray, fps: fps as u32, enough: fps >= want as f32 * if f.fast == Some(false) { 1. } else { 1.1 }, cpu: c < a };
        if p.enough {
            return Some(p);
        }
        if best.as_ref().is_none_or(|b| p.fps > b.fps) {
            best = Some(p)
        }
    }
    best
}
/// Строки для экрана: значок, что настраивать, значение, пояснение
pub fn lines(f: &Facts, r: &Rig, size: (u32, u32), want: u32) -> Vec<(char, &'static str, String, String)> {
    let mut v = vec![];
    let p = plan(f, r, size, want);
    let preset = p.as_ref().map_or(2, |p| p.preset);
    let less = PRESET[preset.saturating_sub((want > 60) as usize)].to_string();
    match &p {
        Some(p) => {
            let sub = match (p.enough, f.fast, p.cpu) {
                (true, _, _) => "Оценка по требованиям игры, в тяжёлых сценах бывает меньше".into(),
                (_, Some(false), _) if want > 60 => "Игра сама ограничена 60 кадрами".into(),
                (_, _, true) => format!("До {want} не хватает процессора: снижайте тени, толпу и дальность"),
                _ => format!("До {want} не хватает видеокарты: попробуйте разрешение ниже"),
            };
            v.push(('\u{E9D9}', "Ожидаемо", format!("≈ {} FPS", p.fps), sub));
            v.push(('\u{E790}', "Общие настройки", PRESET[p.preset].into(), "С этого пресета начните, остальное поправьте ниже".into()))
        }
        None => v.push(('\u{E946}', "Оценка FPS", "Нет данных".into(), "Не нашлось понятных требований игры. Советы ниже общие".into())),
    }
    if !f.upscale.is_empty() {
        let nv = r.gpu.contains("RTX");
        let name = f.upscale.iter().find(|s| nv && s.contains("DLSS")).or_else(|| f.upscale.iter().find(|s| s.contains("FSR"))).unwrap_or(&f.upscale[0]);
        v.push(('\u{E740}', "Масштабирование", p.as_ref().map_or("Качество", |p| UP[p.up]).into(), format!("В игре есть {}. Лучше взять {name}", f.upscale.join(", "))))
    } else if f.wiki {
        v.push(('\u{E740}', "Масштабирование", "Нет в игре".into(), "DLSS, FSR и XeSS игра не поддерживает".into()))
    }
    if f.framegen {
        let on = p.as_ref().is_some_and(|p| p.gen);
        v.push(('\u{E768}', "Генерация кадров", if on { "Включить" } else { "Не нужна" }.into(), "Плавнее картинка, но чуть больше задержка управления".into()))
    }
    if f.rays {
        let on = p.as_ref().is_some_and(|p| p.rays);
        v.push(('\u{E706}', "Трассировка лучей", if on { "Можно включить" } else { "Выключить" }.into(), "Сильнее всего снижает FPS".into()))
    }
    let tex = match (r.vram, size.0 > 2560) {
        (12.., false) | (16.., _) => 3,
        (8.., _) => 2,
        (6.., _) => 1,
        _ => 0,
    };
    v.push(('\u{E8B9}', "Текстуры", PRESET[tex].into(), format!("Зависят от видеопамяти ({} ГБ), на FPS почти не влияют", r.vram)));
    v.push(('\u{E708}', "Тени и объёмный свет", less.clone(), "Первое, что стоит снижать, если FPS не хватает".into()));
    v.push(('\u{E7B3}', "Дальность и толпа", less, "Нагружают процессор, важны выше 100 FPS".into()));
    v.push(('\u{E7C5}', "Анизотропная фильтрация", "16x".into(), "Почти бесплатно и заметно чётче".into()));
    v.push(if want < r.hz {
        ('\u{E916}', "Ограничение кадров", format!("{want} FPS"), format!("Монитор умеет {} Гц: включите G-Sync или FreeSync, если он есть", r.hz))
    } else if want > r.hz {
        ('\u{E916}', "Ограничение кадров", format!("{} FPS", r.hz), format!("Сейчас монитор работает на {} Гц и больше не покажет", r.hz))
    } else {
        ('\u{E916}', "Вертикальная синхронизация", "Включить".into(), "FPS совпадает с частотой монитора: картинка не будет рваться".into())
    });
    v
}

// ---------- компьютер ----------
impl Rig {
    pub fn read() -> Self {
        let mut r = Self::default();
        unsafe {
            if let Ok(d) = CreateDXGIFactory1::<IDXGIFactory1>().and_then(|f| f.EnumAdapters1(0)).and_then(|a| a.GetDesc1()) {
                r.gpu = String::from_utf16_lossy(&d.Description).trim_end_matches('\0').into();
                r.vram = (d.DedicatedVideoMemory as f64 / (1u64 << 30) as f64).round() as u32
            }
            let (mut b, mut n) = ([0u16; 128], 256u32);
            if RegGetValueW(HKEY_LOCAL_MACHINE, w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"), w!("ProcessorNameString"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)).is_ok() {
                r.cpu = String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]).trim().into()
            }
            let mut m = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
            if EnumDisplaySettingsW(None, ENUM_CURRENT_SETTINGS, &mut m).as_bool() {
                (r.w, r.h, r.hz) = (m.dmPelsWidth, m.dmPelsHeight, m.dmDisplayFrequency)
            }
        }
        r
    }
}

// ---------- сеть ----------
/// Текст без разметки
fn plain(s: &str) -> String {
    let (mut out, mut tag) = (String::new(), false);
    for c in s.chars() {
        match c {
            '<' => {
                tag = true;
                out.push(' ')
            }
            '>' => tag = false,
            c if !tag => out.push(c),
            _ => {}
        }
    }
    let out = out.replace("&amp;", "&").replace("&nbsp;", " ").replace("&#160;", " ").replace("&reg;", "").replace("&trade;", "");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn between<'a>(s: &'a str, from: &str, to: &[&str]) -> &'a str {
    let Some(i) = s.find(from).map(|i| i + from.len()) else { return "" };
    let end = to.iter().filter_map(|t| s[i..].find(t)).min().unwrap_or(s.len() - i);
    s[i..i + end].trim()
}
fn store(json: &[u8], app: u32, f: &mut Facts) -> Option<()> {
    let v: serde_json::Value = serde_json::from_slice(json).ok()?;
    let d = v[app.to_string()].get("data")?;
    let end = ["Memory:", "Graphics:", "DirectX:", "Storage:", "Network:", "Sound Card:", "Additional", "Hard Drive:", "Video Card:", "Other"];
    let part = |k: &str| {
        let s = plain(d["pc_requirements"][k].as_str().unwrap_or_default());
        let g = [between(&s, "Graphics:", &end), between(&s, "Video Card:", &end)].into_iter().find(|x| !x.is_empty()).unwrap_or_default().to_string();
        (g.chars().take(200).collect::<String>(), between(&s, "Processor:", &end).chars().take(200).collect::<String>())
    };
    (f.min_gpu, f.min_cpu) = part("minimum");
    (f.rec_gpu, f.rec_cpu) = part("recommended");
    f.year = d["release_date"]["date"].as_str().and_then(|s| s.rsplit(' ').next()?.parse().ok()).unwrap_or(0);
    f.store = true;
    Some(())
}
fn wiki(html: &str, f: &mut Facts) -> bool {
    for row in html.split("table-settings-video-body-row").skip(1) {
        let row = row.split("</tr>").next().unwrap_or_default();
        let Some((head, rest)) = row.split_once("</th>") else { continue };
        f.wiki = true;
        let name = plain(&format!("<{head}"));
        let state = between(rest, "tickcross-", &["\"", " "]);
        let on = ["true", "limited", "always"].iter().any(|s| state.starts_with(s));
        let note = plain(rest.split_once("body-notes").map_or("", |x| x.1).split_once('>').map_or("", |x| x.1));
        if name.contains("upscaling") && on {
            let short = [("DLSS", "Deep Learning Super Sampling"), ("FSR", "FidelityFX Super Resolution"), ("XeSS", "Xe Super Sampling"), ("TSR", "Temporal Super Resolution")];
            f.upscale = short.iter().filter(|(a, b)| note.contains(a) || rest.contains(b)).map(|x| x.0.to_string()).collect();
        } else if name.contains("Frame generation") {
            f.framegen = on
        } else if name.contains("Ray tracing") {
            f.rays = on
        } else if name.contains("120") {
            f.fast = match state {
                s if s.starts_with("true") || s.starts_with("limited") => Some(true),
                s if s.starts_with("false") || s.starts_with("hackable") => Some(false),
                _ => f.fast,
            }
        }
    }
    f.wiki
}
/// Адрес страницы по названию игры
fn page(name: &str) -> String {
    let s: String = name.chars().filter(|c| !"™®©#<>[]|{}?".contains(*c)).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join("_");
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~:'(),!".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
/// ELDEN RING — Elden Ring
fn title(s: &str) -> String {
    let small = ["of", "the", "and", "in", "to", "a"];
    s.split(' ')
        .enumerate()
        .map(|(n, w)| {
            let l = w.to_lowercase();
            // римские цифры остаются как есть
            if w.chars().all(|c| "IVX".contains(c)) || n > 0 && small.contains(&l.as_str()) {
                return if small.contains(&l.as_str()) { l } else { w.into() };
            }
            let mut c = l.chars();
            c.next().map_or(String::new(), |a| a.to_uppercase().chain(c).collect())
        })
        .collect::<Vec<_>>()
        .join(" ")
}
/// Сведения об игре: из памяти или из сети. None — связи нет.
pub fn fetch(app: u32, name: &str) -> Option<Facts> {
    let d = dir().join("Advice");
    let key = if app > 0 { app.to_string() } else { page(name).replace(|c: char| !c.is_ascii_alphanumeric(), "") };
    if key.is_empty() {
        return None;
    }
    let p = d.join(format!("{key}.json"));
    let old = fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Facts>(&b).ok());
    let young = p.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 30 * 86400));
    if young && old.is_some() {
        return old;
    }
    fs::create_dir_all(&d).ok()?;
    let tmp = d.join(format!("{key}.part"));
    let f = ask(app, name, &tmp);
    if !f.store && !f.wiki {
        return old;
    }
    let _ = fs::write(p, serde_json::to_vec(&f).unwrap());
    Some(f)
}
fn ask(app: u32, name: &str, tmp: &Path) -> Facts {
    use crate::clip::get;
    let mut f = Facts::default();
    if app > 0 {
        if let Some(b) = get(&format!("https://store.steampowered.com/api/appdetails?appids={app}&l=english&filters=basic,release_date"), tmp) {
            store(&b, app, &mut f);
        }
    }
    let mut names = vec![name.to_string(), title(name)];
    names.dedup();
    for n in names {
        if get(&format!("https://www.pcgamingwiki.com/wiki/{}", page(&n)), tmp).is_some_and(|b| wiki(&String::from_utf8_lossy(&b), &mut f)) {
            break;
        }
    }
    f
}
/// Сколько минут в среднем проводят в игре по данным SteamSpy. Ответ хранится месяц.
pub fn span(app: u32) -> Option<u32> {
    let d = dir().join("Advice");
    let p = d.join(format!("{app}.time"));
    let old = fs::read_to_string(&p).ok().and_then(|s| s.parse::<u32>().ok());
    if old.is_some() && p.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e.as_secs() < 30 * 86400)) {
        return old;
    }
    fs::create_dir_all(&d).ok()?;
    let got = crate::clip::get(&format!("https://steamspy.com/api.php?request=appdetails&appid={app}"), &d.join(format!("{app}.spy"))).and_then(|b| minutes(&b, app));
    if let Some(n) = got {
        let _ = fs::write(p, n.to_string());
    }
    got.or(old)
}
fn minutes(b: &[u8], app: u32) -> Option<u32> {
    let v: serde_json::Value = serde_json::from_slice(b).ok()?;
    (v["appid"].as_u64()? == app as u64).then(|| v["average_forever"].as_u64().unwrap_or(0) as u32)
}
/// Поиск игры на HowLongToBeat: открывается в браузере
pub fn how_long(name: &str) -> String {
    format!("https://howlongtobeat.com/?q={}", page(name).replace('_', "%20"))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn rig() -> Rig {
        Rig { gpu: "NVIDIA GeForce RTX 4070 Ti".into(), cpu: "Intel(R) Core(TM) i7-14700KF".into(), vram: 12, w: 2560, h: 1440, hz: 144 }
    }
    #[test]
    fn play_time() {
        assert_eq!((minutes(br#"{"appid":7,"average_forever":1069}"#, 7), minutes(br#"{"appid":999999}"#, 7), minutes(b"<html>", 7)), (Some(1069), None, None));
        assert_eq!(how_long("Disco Elysium™"), "https://howlongtobeat.com/?q=Disco%20Elysium");
    }
    #[test]
    fn hardware_names() {
        assert_eq!((gpu("NVIDIA GeForce RTX 4070 Ti"), gpu("RTX4070"), gpu("GTX 1070 8 GB or RX Vega 56")), (Some(100.), Some(80.), Some(29.)));
        assert_eq!((gpu("AMD Radeon RX 6600XT"), gpu("Radeon R9 290"), gpu("NVIDIA Geforce 1060 or equivalent")), (Some(41.), Some(18.), Some(21.)));
        assert_eq!((cpu(&rig().cpu), cpu("INTEL CORE I5-8400 or AMD RYZEN 3 3300X"), cpu("AMD Ryzen 7 5800X3D 8-Core")), (Some(100.), Some(65.), Some(83. * 1.15)));
        assert_eq!((cpu("Dual core 2 GHz"), gpu("Intel HD 620"), gpu("DirectX 11 GPU with 512MB")), (None, None, None));
    }
    #[test]
    fn reads_the_pages() {
        let j = br#"{"7":{"data":{"release_date":{"date":"24 Feb, 2022"},"pc_requirements":{"minimum":"<ul><li>Processor: i5-8400<br></li><li>Memory: 12 GB</li><li>Graphics: GTX 1060 3 GB<br></li><li>DirectX: 12</li></ul>","recommended":"<li>Graphics:</strong> GTX 1070 8 GB<br></li><li>Storage: 60 GB</li>"}}}}"#;
        let mut f = Facts::default();
        store(j, 7, &mut f).unwrap();
        assert_eq!((f.year, f.min_gpu.as_str(), f.min_cpu.as_str(), f.rec_gpu.as_str()), (2022, "GTX 1060 3 GB", "i5-8400", "GTX 1070 8 GB"));
        let row = |n: &str, s: &str, t: &str| format!(r#"<tr class="template-infotable-body table-settings-video-body-row"> <th scope="row"><a>{n}</a></th> <td><div class="svg-icon tickcross-{s}"></div></td> <td class="table-settings-video-body-notes">{t}</td> </tr>"#);
        let h = row("High-fidelity upscaling", "true", "<abbr>DLSS 4</abbr>, FSR 3") + &row("Frame generation", "false", "") + &row("Ray tracing (RT)", "true", "") + &row("60 FPS and 120+ FPS", "true", "");
        assert!(wiki(&h, &mut f) && f.rays && !f.framegen && f.fast == Some(true));
        assert_eq!(f.upscale, ["DLSS", "FSR"]);
        assert!(!wiki("<html>нет такой страницы", &mut Facts::default()));
        assert_eq!((page("Baldur's Gate 3™"), title("ELDEN RING"), title("DARK SOULS III")), ("Baldur's_Gate_3".into(), "Elden Ring".into(), "Dark Souls III".into()));
    }
    #[test]
    fn plans_follow_the_target() {
        let f = Facts { rec_gpu: "RTX 2060".into(), rec_cpu: "i7-8700".into(), upscale: vec!["DLSS".into(), "FSR".into()], rays: true, framegen: true, fast: Some(true), store: true, wiki: true, ..Default::default() };
        let at = |w| plan(&f, &rig(), (2560, 1440), w).unwrap();
        let (a, b, c) = (at(30), at(60), at(120));
        assert!(a.enough && b.enough && a.rays && a.preset == 3, "{a:?} {b:?}");
        assert!(c.preset <= b.preset && c.fps >= b.fps && !c.rays, "{c:?}");
        // выше цель или разрешение — не красивее настройки
        for s in SIZES {
            let v: Vec<_> = RATES.iter().map(|w| plan(&f, &rig(), s, *w).unwrap()).collect();
            assert!(v.windows(2).all(|p| !(p[1].enough && !p[0].enough)), "{s:?} {v:?}")
        }
        let old = Facts { rec_gpu: "GTX 1070".into(), fast: Some(false), ..Default::default() };
        let p = plan(&old, &rig(), (1920, 1080), 144).unwrap();
        assert!(!p.enough && p.fps == 60 && p.up == 0);
        assert!(plan(&old, &rig(), (1920, 1080), 60).unwrap().enough);
        assert!(plan(&Facts::default(), &rig(), (1920, 1080), 60).is_none());
        let l = lines(&f, &rig(), (2560, 1440), 165);
        assert!(l.iter().any(|x| x.1 == "Ограничение кадров" && x.2 == "144 FPS") && l.iter().any(|x| x.3.contains("Лучше взять DLSS")))
    }
    /// Настоящая сеть: cargo test real_advice -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_advice() {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let r = Rig::read();
        println!("{r:?}");
        for (a, n) in [(1245620, "ELDEN RING"), (632470, "Disco Elysium"), (1422450, "Deadlock"), (1091500, "Cyberpunk 2077")] {
            let f = ask(a, n, &std::env::temp_dir().join(format!("orbit-{a}.part")));
            println!("{n}: {f:?}\n  60: {:?}\n  144: {:?}", plan(&f, &r, (r.w, r.h), 60), plan(&f, &r, (r.w, r.h), 144))
        }
    }
}
