//! Последние 30 секунд игры. Кадры сжимает видеокарта, хранятся они в памяти и пишутся на диск только по кнопке.
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    thread::JoinHandle,
    time::Instant,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{Direct3D11::*, Dxgi::Common::*},
        Media::{Audio::*, MediaFoundation::*},
        System::Com::*,
        UI::Shell::SHCreateMemStream,
    },
};
/// Секунда в единицах Media Foundation
const SEC: i64 = 10_000_000;
/// Сколько сохраняем и какими кусками держим в памяти
const KEEP: i64 = 30 * SEC;
const PART: i64 = 10 * SEC;
/// Интерфейсы Media Foundation можно передавать между потоками, но Rust об этом не знает
struct Free<T>(T);
unsafe impl<T> Send for Free<T> {}
impl<T> Free<T> {
    fn get(self) -> T {
        self.0
    }
}
struct Part {
    w: Option<IMFSinkWriter>,
    mem: IMFByteStream,
    from: i64,
    to: i64,
    done: Option<JoinHandle<bool>>,
}
/// Звук, который сейчас слышен из колонок
struct Ear {
    c: IAudioClient,
    get: IAudioCaptureClient,
    rate: u32,
    ch: usize,
    float: bool,
}
impl Ear {
    unsafe fn open() -> Result<Self> {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let c: IAudioClient = e.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let (rate, ch, bits) = ((*f).nSamplesPerSec, (*f).nChannels as usize, (*f).wBitsPerSample);
        let ok = c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 5 * SEC / 10, 0, f, None);
        CoTaskMemFree(Some(f.cast()));
        ok?;
        // сжатие звука Windows понимает только эти частоты
        if ![44100, 48000].contains(&rate) || ch == 0 || ![16, 32].contains(&bits) {
            return Err(E_FAIL.into());
        }
        let get = c.GetService()?;
        c.Start()?;
        Ok(Self { c, get, rate, ch, float: bits == 32 })
    }
    unsafe fn read(&self, out: &mut Vec<i16>) -> Result<()> {
        while self.get.GetNextPacketSize()? > 0 {
            let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0, 0);
            self.get.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
            let all = n as usize * self.ch;
            let quiet = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
            for i in 0..n as usize {
                for c in 0..2 {
                    let k = i * self.ch + c.min(self.ch - 1);
                    out.push(if quiet || k >= all {
                        0
                    } else if self.float {
                        (p.cast::<f32>().add(k).read_unaligned().clamp(-1., 1.) * 32767.) as i16
                    } else {
                        p.cast::<i16>().add(k).read_unaligned()
                    })
                }
            }
            self.get.ReleaseBuffer(n)?
        }
        Ok(())
    }
}
impl Drop for Ear {
    fn drop(&mut self) {
        unsafe {
            let _ = self.c.Stop();
        }
    }
}
pub struct Rec {
    c: ID3D11DeviceContext,
    vd: ID3D11VideoDevice,
    vc: ID3D11VideoContext,
    en: ID3D11VideoProcessorEnumerator,
    vp: ID3D11VideoProcessor,
    mgr: IMFDXGIDeviceManager,
    pool: IMFVideoSampleAllocatorEx,
    view: Option<(isize, ID3D11VideoProcessorInputView)>,
    /// Размер экрана и размер видео
    src: (u32, u32),
    size: (u32, u32),
    fps: u32,
    cur: Option<Part>,
    old: VecDeque<Part>,
    /// Время записи без пауз
    clock: i64,
    last: Option<Instant>,
    ear: Option<Ear>,
    pcm: VecDeque<i16>,
    /// Сколько пар отсчётов звука уже учтено
    heard: i64,
}
unsafe fn video(sub: &GUID, w: u32, h: u32, fps: u32) -> Result<IMFMediaType> {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
    t.SetGUID(&MF_MT_SUBTYPE, sub)?;
    t.SetUINT64(&MF_MT_FRAME_SIZE, (w as u64) << 32 | h as u64)?;
    t.SetUINT64(&MF_MT_FRAME_RATE, (fps as u64) << 32 | 1)?;
    t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
    t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
    Ok(t)
}
unsafe fn sound(sub: &GUID, rate: u32, bytes: u32) -> Result<IMFMediaType> {
    let t = MFCreateMediaType()?;
    t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
    t.SetGUID(&MF_MT_SUBTYPE, sub)?;
    t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
    t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
    t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
    t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes)?;
    Ok(t)
}
unsafe fn attrs(n: u32) -> Result<IMFAttributes> {
    let mut a = None;
    MFCreateAttributes(&mut a, n)?;
    a.ok_or(E_FAIL.into())
}
/// Размер видео: не больше 1080 строк, стороны чётные
fn fit(w: u32, h: u32) -> (u32, u32) {
    let k = (1080. / h as f32).min(1920. / w as f32).min(1.);
    (((w as f32 * k) as u32).max(2) & !1, ((h as f32 * k) as u32).max(2) & !1)
}
impl Rec {
    pub unsafe fn new(d: &ID3D11Device, c: &ID3D11DeviceContext, w: u32, h: u32, fps: u32) -> Result<Self> {
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let _ = d.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        let (mut token, mut mgr) = (0, None);
        MFCreateDXGIDeviceManager(&mut token, &mut mgr)?;
        let mgr = mgr.ok_or(Error::from(E_FAIL))?;
        mgr.ResetDevice(d, token)?;
        let size = fit(w, h);
        let vd: ID3D11VideoDevice = d.cast()?;
        let rate = DXGI_RATIONAL { Numerator: fps, Denominator: 1 };
        let en = vd.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
            InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
            InputFrameRate: rate,
            InputWidth: w,
            InputHeight: h,
            OutputFrameRate: rate,
            OutputWidth: size.0,
            OutputHeight: size.1,
            Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
        })?;
        let vp = vd.CreateVideoProcessor(&en, 0)?;
        let mut pool = None;
        MFCreateVideoSampleAllocatorEx(&IMFVideoSampleAllocatorEx::IID, &mut pool as *mut _ as *mut _)?;
        let pool: IMFVideoSampleAllocatorEx = pool.ok_or(Error::from(E_FAIL))?;
        pool.SetDirectXManager(&mgr)?;
        let a = attrs(2)?;
        a.SetUINT32(&MF_SA_D3D11_BINDFLAGS, (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_VIDEO_ENCODER.0) as u32)?;
        pool.InitializeSampleAllocatorEx(4, 24, &a, &video(&MFVideoFormat_NV12, size.0, size.1, fps)?)?;
        let vc: ID3D11VideoContext = c.cast()?;
        // обычные цвета экрана в цвета видео BT.709
        vc.VideoProcessorSetStreamColorSpace(&vp, 0, &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 });
        vc.VideoProcessorSetOutputColorSpace(&vp, &D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 1 << 2 | 1 << 4 });
        let mut s = Self { c: c.clone(), vd, vc, en, vp, mgr, pool, view: None, src: (w, h), size, fps, cur: None, old: VecDeque::new(), clock: 0, last: None, ear: Ear::open().ok(), pcm: VecDeque::new(), heard: 0 };
        s.cur = Some(s.part()?);
        Ok(s)
    }
    pub fn fits(&self, w: u32, h: u32, fps: u32) -> bool {
        self.src == (w, h) && self.fps == fps
    }
    unsafe fn part(&self) -> Result<Part> {
        let s = SHCreateMemStream(None).ok_or(Error::from(E_FAIL))?;
        let mem = MFCreateMFByteStreamOnStream(&s)?;
        let a = attrs(5)?;
        a.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        a.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        a.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        a.SetUINT32(&MF_LOW_LATENCY, 1)?;
        a.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &self.mgr)?;
        let w = MFCreateSinkWriterFromURL(None, &mem, &a)?;
        let out = video(&MFVideoFormat_H264, self.size.0, self.size.1, self.fps)?;
        // 1080p60 — около 16 Мбит/с, меньше точек — меньше поток
        let flow = self.size.0 as f32 * self.size.1 as f32 * self.fps as f32 * 0.13;
        out.SetUINT32(&MF_MT_AVG_BITRATE, flow as u32)?;
        out.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        out.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        out.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        let n = w.AddStream(&out)?;
        let to = video(&MFVideoFormat_NV12, self.size.0, self.size.1, self.fps)?;
        to.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        to.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        w.SetInputMediaType(n, &to, None)?;
        w.BeginWriting()?;
        Ok(Part { w: Some(w), mem, from: self.clock, to: self.clock, done: None })
    }
    /// Пауза: панель открыта или игра свёрнута
    pub fn hold(&mut self) {
        if self.last.take().is_some() {
            if let Some(e) = &self.ear {
                unsafe {
                    let _ = e.read(&mut vec![]);
                }
            }
        }
    }
    /// Очередной кадр. Время идёт только между соседними вызовами.
    pub unsafe fn frame(&mut self, t: &ID3D11Texture2D) -> Result<()> {
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(0, |l| (now - l).as_micros() as i64 * 10);
        // после долгой заминки не оставляем дыру
        self.clock += dt.clamp(SEC / 200, SEC / 2);
        self.listen(dt == 0);
        let s = self.pool.AllocateSample()?;
        let b = s.GetBufferByIndex(0)?;
        // без длины сжатие считает кадр пустым
        b.SetCurrentLength(b.cast::<IMF2DBuffer>()?.GetContiguousLength()?)?;
        let b: IMFDXGIBuffer = b.cast()?;
        let mut tex: Option<ID3D11Texture2D> = None;
        b.GetResource(&ID3D11Texture2D::IID, &mut tex as *mut _ as *mut _)?;
        let tex = tex.ok_or(Error::from(E_FAIL))?;
        let mut i = D3D11_TEXTURE2D_DESC::default();
        tex.GetDesc(&mut i);
        let slice = b.GetSubresourceIndex()?;
        let mut o = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() };
        if i.ArraySize > 1 {
            o.ViewDimension = D3D11_VPOV_DIMENSION_TEXTURE2DARRAY;
            o.Anonymous.Texture2DArray = D3D11_TEX2D_ARRAY_VPOV { MipSlice: 0, FirstArraySlice: slice, ArraySize: 1 }
        }
        let mut ov = None;
        self.vd.CreateVideoProcessorOutputView(&tex, &self.en, &o, Some(&mut ov))?;
        let ov = ov.ok_or(Error::from(E_FAIL))?;
        let key = t.as_raw() as isize;
        if self.view.as_ref().is_none_or(|v| v.0 != key) {
            let mut v = None;
            let d = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, ..Default::default() };
            self.vd.CreateVideoProcessorInputView(t, &self.en, &d, Some(&mut v))?;
            self.view = Some((key, v.ok_or(Error::from(E_FAIL))?))
        }
        let mut st = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: std::mem::ManuallyDrop::new(self.view.as_ref().map(|v| v.1.clone())), ..Default::default() };
        let ok = self.vc.VideoProcessorBlt(&self.vp, &ov, 0, std::slice::from_ref(&st));
        std::mem::ManuallyDrop::drop(&mut st.pInputSurface);
        ok?;
        self.c.Flush();
        if self.cur.as_ref().is_some_and(|p| self.clock - p.from >= PART) {
            self.turn()?
        }
        let p = self.cur.as_mut().ok_or(Error::from(E_FAIL))?;
        s.SetSampleTime(self.clock - p.from)?;
        s.SetSampleDuration(SEC / self.fps as i64)?;
        p.w.as_ref().ok_or(Error::from(E_FAIL))?.WriteSample(0, &s)?;
        p.to = self.clock + SEC / self.fps as i64;
        Ok(())
    }
    /// Начинает новый кусок, прежний дописывается в стороне
    unsafe fn turn(&mut self) -> Result<()> {
        let new = self.part()?;
        if let Some(mut p) = self.cur.replace(new) {
            if p.to > p.from {
                if let Some(w) = p.w.take() {
                    let w = Free(w);
                    p.done = Some(std::thread::spawn(move || {
                        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                        w.get().Finalize().is_ok()
                    }))
                }
                self.old.push_back(p)
            }
        }
        while self.old.front().is_some_and(|p| p.to < self.clock - KEEP) {
            self.old.pop_front();
        }
        Ok(())
    }
    unsafe fn listen(&mut self, start: bool) {
        let Some(e) = &self.ear else { return };
        let mut v = vec![];
        if e.read(&mut v).is_err() {
            // вывод звука переключили на другое устройство
            self.ear = Ear::open().ok().filter(|n| n.rate == e.rate);
            return;
        }
        if start {
            v.clear()
        }
        let rate = e.rate as i64;
        let want = self.clock * rate / SEC;
        self.heard += v.len() as i64 / 2;
        // в тишине Windows не присылает ничего: дополняем нулями, лишнее отбрасываем
        if self.heard < want - rate / 10 {
            let n = want - self.heard;
            v.splice(0..0, std::iter::repeat_n(0, n as usize * 2));
            self.heard = want
        } else if self.heard > want + rate / 5 {
            let n = ((self.heard - want) as usize * 2).min(v.len());
            v.truncate(v.len() - n);
            self.heard -= n as i64 / 2
        }
        self.pcm.extend(v);
        let most = ((KEEP + PART * 2) / SEC * rate * 2) as usize;
        if self.pcm.len() > most {
            self.pcm.drain(..self.pcm.len() - most);
        }
    }
    /// Записывает последние 30 секунд в файл. Ответ приходит, когда всё готово.
    pub unsafe fn save(&mut self, to: PathBuf, say: impl FnOnce(Option<PathBuf>) + Send + 'static) {
        static BUSY: AtomicBool = AtomicBool::new(false);
        if BUSY.swap(true, Relaxed) {
            return;
        }
        let end = self.clock;
        let start = (end - KEEP).max(0);
        let ok = self.turn().is_ok();
        for p in &mut self.old {
            if let Some(j) = p.done.take() {
                let _ = j.join();
            }
        }
        let parts: Vec<(IMFByteStream, i64)> = self.old.iter().filter(|p| p.to > start).map(|p| (p.mem.clone(), p.from)).collect();
        let rate = self.ear.as_ref().map_or(0, |e| e.rate);
        let pcm: Vec<i16> = self.pcm.iter().copied().collect();
        // чему соответствует первый отсчёт звука
        let base = if rate > 0 { (self.heard - pcm.len() as i64 / 2) * SEC / rate as i64 } else { 0 };
        let job = Free((parts, pcm));
        std::thread::spawn(move || {
            let (parts, pcm) = job.get();
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let tmp = to.with_extension("part.mp4");
            let done = ok && !parts.is_empty() && join(&parts, &pcm, rate, base, start, &tmp).is_ok() && std::fs::rename(&tmp, &to).is_ok();
            if !done {
                let _ = std::fs::remove_file(&tmp);
            }
            BUSY.store(false, Relaxed);
            say(done.then_some(to))
        });
    }
}
impl Drop for Rec {
    fn drop(&mut self) {
        // недописанный кусок просто выбрасывается
        self.cur = None;
        for p in &mut self.old {
            if let Some(j) = p.done.take() {
                let _ = j.join();
            }
        }
        self.old.clear();
        unsafe {
            let _ = MFShutdown();
        }
    }
}
/// Склеивает куски без пересжатия, начиная с опорного кадра, и добавляет звук
unsafe fn join(parts: &[(IMFByteStream, i64)], pcm: &[i16], rate: u32, base: i64, start: i64, to: &Path) -> Result<()> {
    let first = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    let a = attrs(2)?;
    a.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
    let w = MFCreateSinkWriterFromURL(&HSTRING::from(to.as_os_str()), None, &a)?;
    let open = |m: &IMFByteStream| -> Result<IMFSourceReader> {
        m.SetCurrentPosition(0)?;
        MFCreateSourceReaderFromByteStream(m, None)
    };
    let t = open(&parts[0].0)?.GetNativeMediaType(first, 0)?;
    let v = w.AddStream(&t)?;
    w.SetInputMediaType(v, &t, None)?;
    let sound_on = rate > 0 && !pcm.is_empty();
    let mut s = 0;
    if sound_on {
        s = w.AddStream(&sound(&MFAudioFormat_AAC, rate, 24000)?)?;
        let t = sound(&MFAudioFormat_PCM, rate, rate * 4)?;
        t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
        w.SetInputMediaType(s, &t, None)?
    }
    w.BeginWriting()?;
    let (mut zero, mut last) = (None, 0);
    for (m, from) in parts {
        let r = open(m)?;
        loop {
            let (mut flags, mut at, mut q) = (0, 0, None);
            r.ReadSample(first, 0, None, Some(&mut flags), Some(&mut at), Some(&mut q))?;
            if flags & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 {
                break;
            }
            let Some(q) = q else { continue };
            let t = from + at;
            if zero.is_none() {
                let key = q.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
                // начинаем с опорного кадра не позже чем за два куска до нужного места
                if !key || t + 2 * SEC < start {
                    continue;
                }
                zero = Some(t)
            }
            let z = zero.unwrap();
            q.SetSampleTime(t - z)?;
            if let Ok(d) = q.GetUINT64(&MFSampleExtension_DecodeTimestamp) {
                q.SetUINT64(&MFSampleExtension_DecodeTimestamp, (d as i64 + from - z) as u64)?
            }
            w.WriteSample(v, &q)?;
            last = t
        }
    }
    let zero = zero.ok_or(Error::from(E_FAIL))?;
    if sound_on {
        let at = |t: i64| ((t - base) * rate as i64 / SEC).clamp(0, pcm.len() as i64 / 2) as usize * 2;
        for (n, c) in pcm[at(zero)..at(last)].chunks(rate as usize * 2 / 10).enumerate() {
            let b = MFCreateMemoryBuffer(c.len() as u32 * 2)?;
            let mut p = std::ptr::null_mut();
            b.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(c.as_ptr().cast::<u8>(), p, c.len() * 2);
            b.Unlock()?;
            b.SetCurrentLength(c.len() as u32 * 2)?;
            let q = MFCreateSample()?;
            q.AddBuffer(&b)?;
            q.SetSampleTime(n as i64 * SEC / 10)?;
            q.SetSampleDuration(c.len() as i64 / 2 * SEC / rate as i64)?;
            w.WriteSample(s, &q)?
        }
    }
    w.Finalize()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn video_size() {
        assert_eq!([fit(1920, 1080), fit(2560, 1440), fit(3440, 1440), fit(1366, 768)], [(1920, 1080), (1920, 1080), (1920, 802), (1366, 768)]);
    }
}
