use std::fs;
#[link(name = "winmm", kind = "raw-dylib")]
extern "system" {
    fn PlaySoundW(audio: *const u8, module: usize, flags: u32) -> i32;
}
pub struct Audio {
    waves: Vec<Vec<u8>>,
    active: Vec<u8>,
    /// Музыка заставки готовится в стороне, чтобы не задерживать запуск
    intro: Option<std::thread::JoinHandle<Vec<u8>>>,
}
impl Audio {
    pub fn new() -> Self {
        // Свои звуки (папка Sounds) -> звуки интерфейса из установленного Steam -> звуки Windows
        let steam = crate::catalog::steam_root().unwrap_or_default().join("steamui/sounds");
        let waves = [
            ("move", "navigation", "Windows Navigation Start"),
            ("accept", "default_activation", "Windows Menu Command"),
            ("back", "hide_modal", "Windows Feed Discovered"),
            ("open", "show_modal", "Windows Information Bar"),
            ("launch", "launch_game", "Windows Information Bar"),
            ("trophy", "achievement_toast", "tada"),
        ]
            .iter()
            .map(|(k, s, n)| {
                let own = std::env::current_exe()
                    .unwrap_or_default()
                    .with_file_name("Sounds")
                    .join(format!("{k}.wav"));
                let steam = steam.join(format!("deck_ui_{s}.wav"));
                let path = if own.exists() {
                    own
                } else if steam.exists() {
                    steam
                } else {
                    crate::catalog::var("WINDIR")
                        .join("Media")
                        .join(format!("{n}.wav"))
                };
                if path.metadata().is_ok_and(|m| m.len() < 3_000_000) {
                    fs::read(path).unwrap_or_default()
                } else {
                    vec![]
                }
            })
            .collect();
        Self {
            waves,
            active: vec![],
            intro: None,
        }
    }
    pub fn prepare(&mut self) {
        self.intro = Some(std::thread::spawn(|| {
            let own = std::env::current_exe().unwrap_or_default().with_file_name("Sounds").join("intro.wav");
            if own.metadata().is_ok_and(|m| m.len() < 12_000_000) {
                if let Some(b) = fs::read(own).ok().filter(|b| adjust(b, 4).is_some()) {
                    return b;
                }
            }
            crate::intro::music()
        }))
    }
    pub fn intro(&mut self, level: usize) {
        if self.intro.is_none() {
            self.prepare()
        }
        let wave = self.intro.take().and_then(|t| t.join().ok()).unwrap_or_default();
        self.waves.truncate(6);
        self.waves.push(wave);
        self.play(6, level);
        self.waves.truncate(6)
    }
    pub fn hush(&mut self) {
        unsafe {
            PlaySoundW(std::ptr::null(), 0, 0);
        }
        self.active = vec![]
    }
    pub fn play(&mut self, n: usize, level: usize) {
        if level == 0 || n >= self.waves.len() {
            return;
        }
        let Some(sound) = adjust(&self.waves[n], level) else {
            return;
        };
        // Stop the previous asynchronous sound before replacing its backing storage.
        unsafe {
            PlaySoundW(std::ptr::null(), 0, 0);
            self.active = sound;
            PlaySoundW(self.active.as_ptr(), 0, 7);
        }
    }
}
impl Drop for Audio {
    fn drop(&mut self) {
        if !self.active.is_empty() {
            unsafe {
                PlaySoundW(std::ptr::null(), 0, 0);
            }
        }
    }
}
fn adjust(b: &[u8], level: usize) -> Option<Vec<u8>> {
    if b.len() < 44
        || &b[..4] != b"RIFF"
        || &b[8..12] != b"WAVE"
        || u32::from_le_bytes(b[4..8].try_into().ok()?) as usize + 8 > b.len()
    {
        return None;
    }
    let mut i = 12;
    let mut valid = false;
    while i + 8 <= b.len() {
        let len = u32::from_le_bytes(b[i + 4..i + 8].try_into().ok()?) as usize;
        let data = b.get(i + 8..i + 8 + len)?;
        if &b[i..i + 4] == b"fmt " && len >= 16 {
            valid = data[0..2] == [1, 0] && data[14..16] == [16, 0] && matches!(data[2], 1 | 2)
        }
        if valid && &b[i..i + 4] == b"data" && len > 0 {
            let mut out = b.to_vec();
            let gain = [0.0, 0.12, 0.26, 0.52, 1.0][level.min(4)];
            for s in out[i + 8..i + 8 + len].chunks_exact_mut(2) {
                let v = i16::from_le_bytes([s[0], s[1]]);
                s.copy_from_slice(&((v as f32 * gain) as i16).to_le_bytes());
            }
            return Some(out);
        }
        i += 8 + len + len % 2;
    }
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_wav() {
        let audio = Audio::new();
        for b in audio.waves.iter().filter(|b| !b.is_empty()) {
            assert_eq!(adjust(b, 4).unwrap(), *b);
            assert_ne!(adjust(b, 1).unwrap(), *b);
        }
    }
}
