//! Сколько места занимают игры. Удаляет их только сам магазин.
use std::{collections::HashMap, path::Path};
use windows::{core::*, Win32::Storage::FileSystem::GetDiskFreeSpaceExW};

#[derive(Clone, Default, Debug)]
pub struct Room {
    /// Номер в библиотеке → байты
    pub games: HashMap<String, u64>,
    /// Диск, свободно, всего
    pub drives: Vec<(String, u64, u64)>,
}
pub fn size(b: u64) -> String {
    // как в Проводнике: 1 ГБ — это 1024 МБ
    let g = b as f64 / (1u64 << 30) as f64;
    match g {
        g if g >= 100. => format!("{g:.0} ГБ"),
        g if g >= 1. => format!("{g:.1} ГБ"),
        g => format!("{:.0} МБ", g * 1024.),
    }
}
fn walk(d: &Path, left: &mut u32) -> u64 {
    let mut sum = 0;
    for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
        if *left == 0 {
            break;
        }
        *left -= 1;
        // ссылки на другие папки не считаем
        match f.metadata() {
            Ok(m) if m.is_dir() => sum += walk(&f.path(), left),
            Ok(m) if m.is_file() => sum += m.len(),
            _ => {}
        }
    }
    sum
}
/// list — id, номер в Steam и папка
pub fn measure(list: Vec<(String, u32, String)>) -> Room {
    let steam = crate::steam::sizes();
    let mut r = Room::default();
    let home = std::env::var("SystemDrive").map_or(String::new(), |d| d + "\\");
    let mut roots: Vec<String> = crate::catalog::steam_libs().iter().filter_map(|l| l.to_string_lossy().get(..3).map(str::to_uppercase)).chain([home]).collect();
    for (id, app, dir) in list {
        let n = match steam.get(&app).filter(|_| app > 0) {
            Some(n) => *n,
            // общая папка вроде Program Files — это не одна игра
            None if app == 0 && Path::new(&dir).components().count() >= 4 && !dir.contains("\\windows\\") => {
                roots.extend(dir.get(..3).map(str::to_uppercase));
                walk(Path::new(&dir), &mut 150_000)
            }
            None => 0,
        };
        if n > 0 {
            r.games.insert(id, n);
        }
    }
    roots.sort();
    roots.dedup();
    for d in roots {
        let (mut free, mut all) = (0, 0);
        if unsafe { GetDiskFreeSpaceExW(&HSTRING::from(&d), Some(&mut free), Some(&mut all), None) }.is_ok() {
            r.drives.push((d, free, all))
        }
    }
    r
}
/// Давно ли играли: число дней
pub fn idle(last: i64, now: i64) -> String {
    let d = (now - last) / 86400;
    match (last, d) {
        (0, _) => "ни разу не запускали".into(),
        (_, ..=13) => "играли недавно".into(),
        (_, 14..=59) => format!("не играли {} нед.", d / 7),
        (_, 60..=729) => format!("не играли {} мес.", d / 30),
        _ => "не играли больше двух лет".into(),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn words() {
        assert_eq!([size(62_400 << 20), size(120 << 30), size(350 << 20)], ["60.9 ГБ", "120 ГБ", "350 МБ"]);
        let d = |n: i64| idle(1000 * 86400 - n * 86400, 1000 * 86400);
        assert_eq!([d(3), d(30), d(95), d(800), idle(0, 5)], ["играли недавно", "не играли 4 нед.", "не играли 3 мес.", "не играли больше двух лет", "ни разу не запускали"]);
    }
}
