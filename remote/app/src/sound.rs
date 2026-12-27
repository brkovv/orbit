//! Звук: распаковка Opus средствами Windows и вывод с маленькой очередью, которая сама подстраивается под сеть.
use crate::stream::Sound;
use std::collections::{BTreeMap, VecDeque};
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;

pub struct Opus { mft: IMFTransform, size: u32, time: i64 }
impl Opus {
    pub fn new(channels: u32, rate: u32) -> Result<Opus> { unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let mft: IMFTransform = CoCreateInstance(&CLSID_MSOpusDecoder, None, CLSCTX_INPROC_SERVER)?;
        let kind = |sub: &GUID, bits: u32| -> Result<IMFMediaType> {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            t.SetGUID(&MF_MT_SUBTYPE, sub)?;
            t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels)?;
            t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
            if bits > 0 {
                t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, bits)?;
                t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, channels * bits / 8)?;
                t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, rate * channels * bits / 8)?;
            }
            Ok(t)
        };
        let i = kind(&MFAudioFormat_Opus, 0)?;
        i.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        i.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 1)?;
        i.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 32000)?;
        // заголовок потока, как в файлах Opus: без пропуска начала
        let mut h = b"OpusHead\x01".to_vec();
        h.push(channels as u8); h.extend_from_slice(&[0, 0]); h.extend_from_slice(&rate.to_le_bytes()); h.extend_from_slice(&[0, 0, 0]);
        i.SetBlob(&MF_MT_USER_DATA, &h)?;
        mft.SetInputType(0, &i, 0)?;
        for n in 0.. {
            let t = mft.GetOutputAvailableType(0, n)?;
            if t.GetGUID(&MF_MT_SUBTYPE)? != MFAudioFormat_Float || t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).is_ok_and(|c| c != channels) { continue }
            if t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(0) != rate { t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?; }
            if mft.SetOutputType(0, &t, 0).is_ok() { break }
        }
        let size = mft.GetOutputStreamInfo(0)?.cbSize.max(48000);
        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
        Ok(Opus { mft, size, time: 0 })
    } }
    pub fn decode(&mut self, d: &[u8], out: &mut Vec<f32>) -> Result<()> { unsafe {
        let buf = |n: usize| -> Result<(IMFSample, IMFMediaBuffer)> { let s = MFCreateSample()?; let b = MFCreateMemoryBuffer(n as u32)?; s.AddBuffer(&b)?; Ok((s, b)) };
        let (s, b) = buf(d.len())?;
        let mut p = std::ptr::null_mut();
        b.Lock(&mut p, None, None)?;
        std::ptr::copy_nonoverlapping(d.as_ptr(), p, d.len());
        b.Unlock()?;
        b.SetCurrentLength(d.len() as u32)?;
        s.SetSampleTime(self.time)?; s.SetSampleDuration(100_000)?;
        self.time += 100_000;
        self.mft.ProcessInput(0, &s, 0)?;
        loop {
            let (s, b) = buf(self.size as usize)?;
            let mut o = [MFT_OUTPUT_DATA_BUFFER { pSample: ManuallyDrop::new(Some(s)), ..Default::default() }];
            let mut st = 0;
            let r = self.mft.ProcessOutput(0, &mut o, &mut st);
            drop(ManuallyDrop::take(&mut o[0].pSample)); drop(ManuallyDrop::take(&mut o[0].pEvents));
            match r {
                Ok(_) => {
                    let (mut p, mut n) = (std::ptr::null_mut(), 0);
                    b.Lock(&mut p, None, Some(&mut n))?;
                    out.extend_from_slice(std::slice::from_raw_parts(p as *const f32, n as usize / 4));
                    b.Unlock()?;
                }
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(()),
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => { let t = self.mft.GetOutputAvailableType(0, 0)?; self.mft.SetOutputType(0, &t, 0)? }
                Err(e) => return Err(e),
            }
        }
    } }
}

/// Очередь между сетью и колонками. Скорость меняется на доли процента, чтобы задержка не росла и звук не рвался.
pub struct Ring { q: VecDeque<[f32; 2]>, pos: f32, target: f32, fill: f32, last: [f32; 2], on: bool, pub gaps: u32 }
impl Ring {
    pub fn new() -> Ring { Ring { q: VecDeque::new(), pos: 0.0, target: 1200.0, fill: 0.0, last: [0.0; 2], on: false, gaps: 0 } }
    pub fn put(&mut self, d: &[f32], channels: usize) {
        for c in d.chunks_exact(channels.max(1)) { self.q.push_back([c[0], if channels > 1 { c[1] } else { c[0] }]) }
        // после долгой паузы сети лишнее выбрасываем сразу
        let max = self.target as usize + 4800;
        if self.q.len() > max { let n = self.q.len() - self.target as usize; self.q.drain(..n); }
    }
    pub fn take(&mut self, o: &mut [[f32; 2]]) {
        let len = self.q.len() as f32;
        if !self.on {
            if len < self.target { for s in o { self.last = self.last.map(|v| v * 0.98); *s = self.last } return }
            self.on = true; self.fill = len;
        }
        self.fill += (len - self.fill) * 0.02;
        let step = 1.0 + ((self.fill - self.target) / self.target * 0.01).clamp(-0.004, 0.02);
        for s in o.iter_mut() {
            if self.q.len() < 2 {
                if self.on { self.on = false; self.gaps += 1; self.target = (self.target + 240.0).min(3840.0) }
                self.last = self.last.map(|v| v * 0.98);
                *s = self.last;
                continue;
            }
            let (a, b) = (self.q[0], self.q[1]);
            *s = [a[0] + (b[0] - a[0]) * self.pos, a[1] + (b[1] - a[1]) * self.pos];
            self.last = *s;
            self.pos += step;
            while self.pos >= 1.0 { self.pos -= 1.0; self.q.pop_front(); }
        }
        // сеть ровная — понемногу возвращаемся к маленькой задержке
        if self.target > 1200.0 { self.target -= o.len() as f32 / 48000.0 * 12.0 }
    }
    pub fn delay(&self) -> f32 { self.fill / 48.0 }
}

pub struct Speaker { pub ring: Mutex<Ring>, pub volume: AtomicU32, pub hear: AtomicU32 }
impl Speaker { pub fn new() -> Arc<Speaker> { Arc::new(Speaker { ring: Mutex::new(Ring::new()), volume: AtomicU32::new(100), hear: AtomicU32::new(0) }) } }

/// Принимает кусочки звука, расставляет по порядку, распаковывает.
pub fn receive(rx: Receiver<Sound>, sp: Arc<Speaker>) {
    std::thread::spawn(move || {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST); }
        let me = Arc::downgrade(&sp);
        std::thread::spawn(move || play(me));
        let mut dec: Option<(Opus, usize)> = None;
        let mut wait: BTreeMap<u16, (Vec<u8>, Instant)> = BTreeMap::new();
        let mut next: Option<u16> = None;
        loop {
            match rx.recv_timeout(Duration::from_millis(5)) {
                Ok(Sound::Head { channels, rate, .. }) => dec = Opus::new(channels as u32, rate).ok().map(|o| (o, channels as usize)),
                Ok(Sound::Data(i, d)) => { if next.is_none_or(|n| i == n || crate::crypt::gt16(i, n)) { wait.entry(i).or_insert((d, Instant::now())); } }
                Err(RecvTimeoutError::Timeout) => {}
                Err(_) => return,
            }
            loop {
                let Some(&first) = (match next { Some(n) => wait.keys().min_by_key(|k| k.wrapping_sub(n)), None => wait.keys().next() }) else { break };
                let n = *next.get_or_insert(first);
                // пропуск: ждём запасной кусок из следующих пакетов, но не дольше 25 мс
                if first != n && wait[&first].1.elapsed() < Duration::from_millis(25) { break }
                let (d, _) = wait.remove(&first).unwrap();
                next = Some(first.wrapping_add(1));
                let mut pcm = vec![];
                if let Some((o, ch)) = &mut dec { if o.decode(&d, &mut pcm).is_ok() { sp.ring.lock().unwrap().put(&pcm, *ch) } }
            }
        }
    });
}

fn play(sp: std::sync::Weak<Speaker>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let mut task = 0;
        let _ = AvSetMmThreadCharacteristicsW(w!("Pro Audio"), &mut task);
        // смена наушников или колонок: открываем заново новое устройство
        while sp.strong_count() > 0 { let _ = device(&sp); std::thread::sleep(Duration::from_millis(300)); }
    }
}
unsafe fn device(sp: &std::sync::Weak<Speaker>) -> Result<()> {
    let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
    let dev = en.GetDefaultAudioEndpoint(eRender, eConsole)?;
    let id = dev.GetId()?.to_string().unwrap_or_default();
    let ev = CreateEventW(None, false, false, None)?;
    let mut channels = 2usize;
    // самый маленький период, который разрешает звуковая карта
    let quick = || -> Result<(IAudioClient, usize)> {
        let c: IAudioClient3 = dev.Activate(CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let (rate, ch, bits) = ((*f).nSamplesPerSec, (*f).nChannels as usize, (*f).wBitsPerSample);
        let r = (|| {
            if rate != 48000 || bits != 32 || ch < 2 { return Err(E_FAIL.into()) }
            let (mut d, mut u, mut lo, mut hi) = (0, 0, 0, 0);
            c.GetSharedModeEnginePeriod(f, &mut d, &mut u, &mut lo, &mut hi)?;
            c.InitializeSharedAudioStream(AUDCLNT_STREAMFLAGS_EVENTCALLBACK, lo.max(144).next_multiple_of(u.max(1)).min(hi), f, None)?;
            Ok((c.cast::<IAudioClient>()?, ch))
        })();
        CoTaskMemFree(Some(f as _));
        r
    };
    let c = match quick() {
        Ok((c, n)) => { channels = n; c }
        Err(_) => {
            let c: IAudioClient = dev.Activate(CLSCTX_ALL, None)?;
            let f = WAVEFORMATEX { wFormatTag: 3, nChannels: 2, nSamplesPerSec: 48000, nAvgBytesPerSec: 384000, nBlockAlign: 8, wBitsPerSample: 32, cbSize: 0 };
            c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, 0, 0, &f, None)?;
            c
        }
    };
    c.SetEventHandle(ev)?;
    let r: IAudioRenderClient = c.GetService()?;
    let size = c.GetBufferSize()?;
    c.Start()?;
    let mut look = Instant::now();
    let mut buf: Vec<[f32; 2]> = vec![];
    let end = loop {
        WaitForSingleObject(ev, 200);
        let Some(sp) = sp.upgrade() else { break Ok(()) };
        let pad = match c.GetCurrentPadding() { Ok(p) => p, Err(e) => break Err(e) };
        let n = size - pad;
        if n > 0 {
            buf.resize(n as usize, [0.0; 2]);
            { let mut ring = sp.ring.lock().unwrap(); ring.take(&mut buf); sp.hear.store((ring.delay() + pad as f32 / 48.0) as u32, Relaxed) }
            let v = sp.volume.load(Relaxed) as f32 / 100.0;
            let p = match r.GetBuffer(n) { Ok(p) => p as *mut f32, Err(e) => break Err(e) };
            let o = std::slice::from_raw_parts_mut(p, n as usize * channels);
            for (f, s) in o.chunks_exact_mut(channels).zip(&buf) { f.fill(0.0); f[0] = s[0] * v; f[1] = s[1] * v }
            if let Err(e) = r.ReleaseBuffer(n, 0) { break Err(e) }
        }
        if look.elapsed() > Duration::from_secs(1) {
            look = Instant::now();
            if en.GetDefaultAudioEndpoint(eRender, eConsole).and_then(|d| d.GetId()).is_ok_and(|i| i.to_string().is_ok_and(|i| i != id)) { break Ok(()) }
        }
    };
    let _ = c.Stop();
    let _ = CloseHandle(ev);
    end
}

/// Пакеты Opus из файла .opus (для проверок).
#[cfg(any(test, feature = "mock"))]
pub fn ogg(d: &[u8]) -> Vec<Vec<u8>> {
    let (mut o, mut cur, mut i) = (vec![], vec![], 0);
    while i + 27 <= d.len() && &d[i..i + 4] == b"OggS" {
        let n = d[i + 26] as usize;
        let mut at = i + 27 + n;
        for s in &d[i + 27..i + 27 + n] { cur.extend_from_slice(&d[at..at + *s as usize]); at += *s as usize; if *s < 255 { o.push(std::mem::take(&mut cur)) } }
        i = at;
    }
    o.drain(..2.min(o.len()));
    o
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tone_survives() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let p = ogg(include_bytes!("../testdata/tone.opus"));
        assert!(p.len() >= 100 && p.iter().all(|x| x.len() == p[0].len()));
        let mut o = Opus::new(2, 48000).unwrap();
        let mut pcm = vec![];
        for (i, x) in p.iter().enumerate() { o.decode(x, &mut pcm).unwrap(); if i == 4 { println!("после 5 кусочков звука: {}", pcm.len() / 2) } }
        println!("всего {} из {}", pcm.len() / 2, p.len() * 480);
        // тон 1000 Гц слева: 2000 переходов через ноль в секунду
        let l: Vec<f32> = pcm.chunks(2).map(|c| c[0]).skip(9600).take(24000).collect();
        let z = l.windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count();
        assert!((990..1010).contains(&z), "{z}");
    }
    #[test]
    fn queue_keeps_up() {
        // консоль чуть быстрее наших часов, пакеты приходят неровно
        let mut r = Ring::new();
        let (mut sent, mut o) = (0f64, vec![[0f32; 2]; 144]);
        let mut worst = 0f32;
        for t in 0..20000u64 {
            let now = t as f64 * 3.0;
            let jitter = ((t * 7919) % 9) as f64;
            while sent * 9.99 + jitter < now { r.put(&[0.1; 960], 2); sent += 1.0 }
            r.take(&mut o);
            if t > 4000 { worst = worst.max(r.q.len() as f32 / 48.0) }
        }
        println!("разрывов {}, худшая очередь {worst:.0} мс", r.gaps);
        assert!(r.gaps <= 2 && worst < 60.0);
    }
}
