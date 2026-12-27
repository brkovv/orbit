//! Настройки и привязанные консоли рядом с программой. Ключи зашифрованы Windows: на другом компьютере файл бесполезен.
use crate::find::Paired;
use crate::video::Mode;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::Security::Cryptography::*;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Options { pub mode: Mode, pub sharp: u32, pub mbit: u32, pub stats: bool, pub full: bool, pub volume: u32, pub account: String, pub hevc: bool, /// Генерация кадров: 0 — нет, 1 — под монитор, 2–4 — во столько раз.
    pub gen: u32, /// Очистка от шума, 0–3.
    pub calm: u32, /// Вид меню, светлая тема и цвет — такие же, как в Orbit.
    pub look: u32, pub light: bool, pub hue: u32, /// Вибрация 0–3 и упругие курки.
    pub shake: u32, pub trigger: bool, /// Строить кадры моделью LSFG 4 из установленной Lossless Scaling.
    pub lsfg: bool }
impl Default for Options { fn default() -> Options { Options { mode: Mode::Nvidia, sharp: 7, mbit: 50, stats: true, full: true, volume: 100, account: String::new(), hevc: true, gen: 0, calm: 2, look: 0, light: false, hue: 0x3b6fd0, shake: 2, trigger: true, lsfg: false } } }

pub fn dir() -> PathBuf { std::env::var_os("ORBIT_PLAY_DATA").map(PathBuf::from).unwrap_or_else(|| std::env::current_exe().unwrap_or_default().with_file_name("Orbit Play")) }
fn crypt(d: &[u8], on: bool) -> Option<Vec<u8>> { unsafe {
    let i = CRYPT_INTEGER_BLOB { cbData: d.len() as u32, pbData: d.as_ptr() as _ };
    let mut o = CRYPT_INTEGER_BLOB::default();
    if on { CryptProtectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o).ok()? } else { CryptUnprotectData(&i, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut o).ok()? }
    let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec();
    LocalFree(Some(HLOCAL(o.pbData as _)));
    Some(v)
} }
fn write(name: &str, d: &[u8]) -> bool {
    let p = dir();
    let _ = std::fs::create_dir_all(&p);
    let t = p.join(format!("{name}.new"));
    std::fs::write(&t, d).and_then(|_| std::fs::rename(&t, p.join(name))).is_ok()
}
pub fn options() -> Options { std::fs::read(dir().join("settings.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default() }
pub fn save(o: &Options) -> bool { serde_json::to_vec_pretty(o).is_ok_and(|d| write("settings.json", &d)) }
pub fn consoles() -> Vec<Paired> { std::fs::read(dir().join("consoles.bin")).ok().and_then(|d| crypt(&d, false)).and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default() }
pub fn save_consoles(c: &[Paired]) -> bool { serde_json::to_vec(c).ok().and_then(|d| crypt(&d, true)).is_some_and(|d| write("consoles.bin", &d)) }

#[test]
fn keys_are_hidden() {
    let d = std::env::temp_dir().join(format!("orbit-play-test-{}", std::process::id()));
    std::env::set_var("ORBIT_PLAY_DATA", &d);
    assert!(save_consoles(&[crate::mock::paired()]));
    let raw = std::fs::read(d.join("consoles.bin")).unwrap();
    assert!(!raw.windows(8).any(|w| w == b"31323334" || w == b"00010203"));
    assert_eq!(consoles()[0].key, crate::mock::paired().key);
    std::fs::remove_dir_all(&d).unwrap();
}
