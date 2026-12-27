//! Видео: распаковка видеокартой, увеличение (обычное, FSR, NVIDIA RTX) и вывод без очередей.
use crate::ctrl::Codec;
use std::mem::ManuallyDrop;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::Fxc::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::*;

#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Mode { Plain, Fsr, Nvidia }
impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Plain, Mode::Fsr, Mode::Nvidia];
    pub fn name(self) -> &'static str { match self { Mode::Plain => "Обычная", Mode::Fsr => "FSR", Mode::Nvidia => "NVIDIA RTX" } }
}

static STAMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
#[derive(Clone)]
pub struct Gpu { pub dev: ID3D11Device, pub ctx: ID3D11DeviceContext, pub vdev: ID3D11VideoDevice, pub vctx: ID3D11VideoContext, pub nvidia: bool, pub name: String }
impl Gpu {
    pub fn new() -> Result<Gpu> { unsafe {
        let (mut dev, mut ctx) = (None, None);
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT, Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0]), D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
        let (dev, ctx): (ID3D11Device, ID3D11DeviceContext) = (dev.unwrap(), ctx.unwrap());
        let _ = dev.cast::<ID3D10Multithread>()?.SetMultithreadProtected(true);
        let dx: IDXGIDevice1 = dev.cast()?;
        let _ = dx.SetMaximumFrameLatency(1);
        let _ = dx.SetGPUThreadPriority(7);
        let d = dx.GetAdapter()?.GetDesc()?;
        Ok(Gpu { vdev: dev.cast()?, vctx: ctx.cast()?, dev, ctx, nvidia: d.VendorId == 0x10de, name: String::from_utf16_lossy(&d.Description).trim_end_matches('\0').to_string() })
    } }
    pub fn texture(&self, w: u32, h: u32, f: DXGI_FORMAT, bind: D3D11_BIND_FLAG, read: bool) -> Result<ID3D11Texture2D> { unsafe {
        let d = D3D11_TEXTURE2D_DESC { Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: f, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: if read { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT }, BindFlags: bind.0 as u32, CPUAccessFlags: if read { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 }, MiscFlags: 0 };
        let mut t = None;
        self.dev.CreateTexture2D(&d, None, Some(&mut t))?;
        Ok(t.unwrap())
    } }
    /// Точки картинки B, G, R, A — для проверок и снимков.
    pub fn pixels(&self, t: &ID3D11Texture2D) -> Result<(u32, u32, Vec<u8>)> { unsafe {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        t.GetDesc(&mut d);
        let s = self.texture(d.Width, d.Height, d.Format, D3D11_BIND_FLAG(0), true)?;
        self.ctx.CopyResource(&s, t);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        self.ctx.Map(&s, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let mut o = Vec::with_capacity((d.Width * d.Height * 4) as usize);
        for y in 0..d.Height { o.extend_from_slice(std::slice::from_raw_parts((m.pData as *const u8).add((y * m.RowPitch) as usize), d.Width as usize * 4)) }
        self.ctx.Unmap(&s, 0);
        Ok((d.Width, d.Height, o))
    } }
}

/// Картинка из декодера: кадр лежит в памяти видеокарты.
pub struct Picture { pub tex: ID3D11Texture2D, pub slot: u32, pub width: u32, pub height: u32, /// Номер кадра: у разных кадров разный.
    pub stamp: u64, _keep: IMFSample }

pub struct Decoder { mft: IMFTransform, _man: IMFDXGIDeviceManager, size: (u32, u32), asked: (u32, u32), own: bool, need: u32, pub got: u64 }
impl Decoder {
    pub fn new(g: &Gpu, codec: Codec, w: u32, h: u32, fps: u32) -> Result<Decoder> { unsafe {
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let kind = if codec == Codec::H264 { MFVideoFormat_H264 } else { MFVideoFormat_HEVC };
        let want = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: kind };
        let (mut list, mut n) = (std::ptr::null_mut(), 0);
        MFTEnumEx(MFT_CATEGORY_VIDEO_DECODER, MFT_ENUM_FLAG_SYNCMFT | MFT_ENUM_FLAG_SORTANDFILTER, Some(&want), None, &mut list, &mut n)?;
        let all: Vec<Option<IMFActivate>> = (0..n as usize).map(|i| std::ptr::read(list.add(i))).collect();
        CoTaskMemFree(Some(list as _));
        let mut last = Error::new(E_FAIL, "В Windows нет декодера этого видео");
        for a in all.into_iter().flatten() {
            match Decoder::with(g, a.ActivateObject()?, kind, codec == Codec::HevcHdr, w, h, fps) { Ok(d) => return Ok(d), Err(e) => last = e }
        }
        Err(last)
    } }
    unsafe fn with(g: &Gpu, mft: IMFTransform, kind: GUID, ten: bool, w: u32, h: u32, fps: u32) -> Result<Decoder> {
        let at = mft.GetAttributes()?;
        if at.GetUINT32(&MF_SA_D3D11_AWARE).unwrap_or(0) == 0 { return Err(Error::new(E_FAIL, "Декодер не работает с видеокартой")) }
        let (mut token, mut man) = (0, None);
        MFCreateDXGIDeviceManager(&mut token, &mut man)?;
        let man = man.unwrap();
        man.ResetDevice(&g.dev, token)?;
        mft.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, man.as_raw() as usize)?;
        let _ = at.SetUINT32(&MF_LOW_LATENCY, 1);
        if let Ok(c) = mft.cast::<ICodecAPI>() {
            for v in [VARIANT::from(1u32), VARIANT::from(true)] { if c.SetValue(&CODECAPI_AVLowLatencyMode, &v).is_ok() { break } }
        }
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, &kind)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, (w as u64) << 32 | h as u64)?;
        t.SetUINT64(&MF_MT_FRAME_RATE, (fps as u64) << 32 | 1)?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        if kind == MFVideoFormat_HEVC { let _ = t.SetUINT32(&MF_MT_VIDEO_PROFILE, if ten { 2 } else { 1 }); }
        mft.SetInputType(0, &t, 0)?;
        let mut d = Decoder { mft, _man: man, size: (w, h), asked: (w, h), own: false, need: 0, got: 0 };
        d.output()?;
        d.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
        d.mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
        Ok(d)
    }
    unsafe fn output(&mut self) -> Result<()> {
        for i in 0.. {
            let t = self.mft.GetOutputAvailableType(0, i)?;
            let k = t.GetGUID(&MF_MT_SUBTYPE)?;
            if k != MFVideoFormat_NV12 && k != MFVideoFormat_P010 { continue }
            self.mft.SetOutputType(0, &t, 0)?;
            if let Ok(s) = t.GetUINT64(&MF_MT_FRAME_SIZE) {
                // кодировщик дополняет размер до кратного 16: лишние строки видны не должны быть
                let cut = |real: u32, asked: u32| if real > asked && real - asked < 16 { asked } else { real };
                self.size = (cut((s >> 32) as u32, self.asked.0), cut(s as u32, self.asked.1))
            }
            let i = self.mft.GetOutputStreamInfo(0)?;
            self.own = i.dwFlags & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0) as u32 != 0;
            self.need = i.cbSize;
            return Ok(());
        }
        Err(E_FAIL.into())
    }
    /// Отдать кадр декодеру и забрать всё готовое; остаётся самая свежая картинка.
    pub fn decode(&mut self, data: &[u8], time: i64) -> Result<Option<Picture>> { unsafe {
        let b = MFCreateMemoryBuffer(data.len() as u32)?;
        let mut p = std::ptr::null_mut();
        b.Lock(&mut p, None, None)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        b.Unlock()?;
        b.SetCurrentLength(data.len() as u32)?;
        let s = MFCreateSample()?;
        s.AddBuffer(&b)?;
        s.SetSampleTime(time)?;
        s.SetSampleDuration(166_667)?;
        let mut best = None;
        match self.mft.ProcessInput(0, &s, 0) {
            Err(e) if e.code() == MF_E_NOTACCEPTING => { while let Some(p) = self.pull()? { best = Some(p) } self.mft.ProcessInput(0, &s, 0)? }
            r => r?,
        }
        while let Some(p) = self.pull()? { best = Some(p) }
        Ok(best)
    } }
    unsafe fn pull(&mut self) -> Result<Option<Picture>> {
        loop {
            if !self.own { return Err(Error::new(E_FAIL, "Декодер не отдаёт картинку видеокарте")) }
            let mut o = [MFT_OUTPUT_DATA_BUFFER::default()];
            let mut st = 0;
            let r = self.mft.ProcessOutput(0, &mut o, &mut st);
            let s = ManuallyDrop::take(&mut o[0].pSample);
            drop(ManuallyDrop::take(&mut o[0].pEvents));
            match r {
                Ok(_) => {
                    let Some(s) = s else { continue };
                    let b: IMFDXGIBuffer = s.GetBufferByIndex(0)?.cast()?;
                    let mut t: Option<ID3D11Texture2D> = None;
                    b.GetResource(&ID3D11Texture2D::IID, &mut t as *mut _ as _)?;
                    self.got += 1;
                    return Ok(Some(Picture { tex: t.unwrap(), slot: b.GetSubresourceIndex()?, width: self.size.0, height: self.size.1, stamp: STAMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed), _keep: s }));
                }
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(None),
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => self.output()?,
                Err(e) => return Err(e),
            }
        }
    }
}

struct Pass { ps: ID3D11PixelShader }
struct Middle { size: (u32, u32), rt: ID3D11RenderTargetView, srv: ID3D11ShaderResourceView, tex: ID3D11Texture2D }
struct Proc { key: (u32, u32, u32, u32, bool), en: ID3D11VideoProcessorEnumerator, vp: ID3D11VideoProcessor }
pub struct Scaler { procs: Vec<Proc>, vs: ID3D11VertexShader, easu: Pass, rcas: Pass, cb: ID3D11Buffer, smp: ID3D11SamplerState, mid: [Option<Middle>; 2], pub rtx: bool, clean: Pass, past: [Option<Middle>; 2], turn: usize, have: bool, last: u64, /// Сила очистки от шума, 0–3.
    pub calm: u32 }

pub fn shader(src: &str, entry: PCSTR, kind: PCSTR) -> Result<ID3DBlob> { unsafe {
    let (mut b, mut e) = (None, None);
    let r = D3DCompile(src.as_ptr() as _, src.len(), None, None, None, entry, kind, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut b, Some(&mut e));
    if let (Err(x), Some(e)) = (&r, e) { return Err(Error::new(x.code(), String::from_utf8_lossy(std::slice::from_raw_parts(e.GetBufferPointer() as *const u8, e.GetBufferSize())).as_ref())) }
    r?;
    Ok(b.unwrap())
} }
pub unsafe fn bytes(b: &ID3DBlob) -> &[u8] { std::slice::from_raw_parts(b.GetBufferPointer() as _, b.GetBufferSize()) }
const NVIDIA: GUID = GUID::from_u128(0xd43ce1b3_1f4b_48ac_baee_c3c25375e6f7);

impl Scaler {
    pub fn new(g: &Gpu) -> Result<Scaler> { unsafe {
        let src = include_str!("fsr.hlsl");
        let v = shader(src, s!("vs"), s!("vs_5_0"))?;
        let mut vs = None;
        g.dev.CreateVertexShader(bytes(&v), None, Some(&mut vs))?;
        let pass = |name: PCSTR| -> Result<Pass> { let b = shader(src, name, s!("ps_5_0"))?; let mut ps = None; g.dev.CreatePixelShader(bytes(&b), None, Some(&mut ps))?; Ok(Pass { ps: ps.unwrap() }) };
        let clean = { let b = shader(include_str!("clean.hlsl"), s!("clean"), s!("ps_5_0"))?; let mut ps = None; g.dev.CreatePixelShader(bytes(&b), None, Some(&mut ps))?; Pass { ps: ps.unwrap() } };
        let (mut cb, mut smp) = (None, None);
        g.dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: 32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
        g.dev.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut smp))?;
        Ok(Scaler { procs: vec![], easu: pass(s!("easu"))?, rcas: pass(s!("rcas"))?, vs: vs.unwrap(), cb: cb.unwrap(), smp: smp.unwrap(), mid: [None, None], rtx: false, clean, past: [None, None], turn: 0, have: false, last: 0, calm: 0 })
    } }
    fn middle(&mut self, g: &Gpu, i: usize, w: u32, h: u32) -> Result<()> {
        if self.mid[i].as_ref().is_some_and(|m| m.size == (w, h)) { return Ok(()) }
        self.mid[i] = Some(Self::made(g, w, h, DXGI_FORMAT_B8G8R8A8_UNORM)?);
        Ok(())
    }
    fn made(g: &Gpu, w: u32, h: u32, f: DXGI_FORMAT) -> Result<Middle> { unsafe {
        let tex = g.texture(w, h, f, D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE, false)?;
        let (mut rt, mut srv) = (None, None);
        g.dev.CreateRenderTargetView(&tex, None, Some(&mut rt))?;
        g.dev.CreateShaderResourceView(&tex, None, Some(&mut srv))?;
        Ok(Middle { size: (w, h), rt: rt.unwrap(), srv: srv.unwrap(), tex })
    } }
    /// Блок видеокарты: перевод цвета и увеличение; rtx включает нейросеть NVIDIA.
    fn blit(&mut self, g: &Gpu, p: &Picture, to: &ID3D11Texture2D, at: RECT, rtx: bool) -> Result<()> { unsafe {
        let mut d = D3D11_TEXTURE2D_DESC::default();
        to.GetDesc(&mut d);
        let key = (p.width, p.height, d.Width, d.Height, rtx);
        if !self.procs.iter().any(|x| x.key == key) {
            let c = D3D11_VIDEO_PROCESSOR_CONTENT_DESC { InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE, InputFrameRate: DXGI_RATIONAL { Numerator: 60, Denominator: 1 }, InputWidth: key.0, InputHeight: key.1,
                OutputFrameRate: DXGI_RATIONAL { Numerator: 60, Denominator: 1 }, OutputWidth: key.2, OutputHeight: key.3, Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL };
            let en = g.vdev.CreateVideoProcessorEnumerator(&c)?;
            let vp = g.vdev.CreateVideoProcessor(&en, 0)?;
            if self.procs.len() > 7 { self.procs.remove(0); }
            self.procs.push(Proc { key, en, vp });
        }
        let x = self.procs.iter().find(|x| x.key == key).unwrap();
        let iv = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { FourCC: 0, ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: p.slot } } };
        let ov = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, ..Default::default() };
        let (mut i, mut o) = (None, None);
        g.vdev.CreateVideoProcessorInputView(&p.tex, &x.en, &iv, Some(&mut i))?;
        g.vdev.CreateVideoProcessorOutputView(to, &x.en, &ov, Some(&mut o))?;
        let src = RECT { left: 0, top: 0, right: p.width as i32, bottom: p.height as i32 };
        g.vctx.VideoProcessorSetStreamSourceRect(&x.vp, 0, true, Some(&src));
        g.vctx.VideoProcessorSetStreamDestRect(&x.vp, 0, true, Some(&at));
        g.vctx.VideoProcessorSetStreamAutoProcessingMode(&x.vp, 0, false);
        g.vctx.VideoProcessorSetStreamFrameFormat(&x.vp, 0, D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE);
        if let Ok(c) = g.vctx.cast::<ID3D11VideoContext1>() {
            c.VideoProcessorSetStreamColorSpace1(&x.vp, 0, DXGI_COLOR_SPACE_YCBCR_STUDIO_G22_LEFT_P709);
            c.VideoProcessorSetOutputColorSpace1(&x.vp, DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
        }
        if g.nvidia {
            let v: [u32; 3] = [1, 2, rtx as u32];
            let hr = g.vctx.VideoProcessorSetStreamExtension(&x.vp, 0, &NVIDIA, 12, v.as_ptr() as _);
            if rtx { self.rtx = hr >= 0 }
        }
        let mut s = [D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: ManuallyDrop::new(i), ..Default::default() }];
        let r = g.vctx.VideoProcessorBlt(&x.vp, o.as_ref().unwrap(), 0, &s);
        ManuallyDrop::drop(&mut s[0].pInputSurface);
        r
    } }
    /// Перевод цвета без увеличения.
    pub fn plain(&mut self, g: &Gpu, p: &Picture, to: &ID3D11Texture2D) -> Result<()> { self.blit(g, p, to, RECT { left: 0, top: 0, right: p.width as i32, bottom: p.height as i32 }, false) }
    /// Уменьшенная копия кадра на всю текстуру w×h.
    pub fn tiny(&mut self, g: &Gpu, p: &Picture, to: &ID3D11Texture2D, w: u32, h: u32) -> Result<()> { self.blit(g, p, to, RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }, false) }
    /// Убрать шум с текущего кадра (он уже в mid[0]); результат лежит в past[turn].
    fn calm(&mut self, g: &Gpu, p: &Picture) -> Result<()> { unsafe {
        let id = p.stamp;
        let size = (p.width, p.height);
        if self.past[0].as_ref().is_none_or(|m| m.size != size) { for m in &mut self.past { *m = Some(Self::made(g, size.0, size.1, DXGI_FORMAT_R16G16B16A16_FLOAT)?) } self.have = false; self.last = 0 }
        if self.last == id { return Ok(()) } // тот же кадр рисуется ещё раз
        self.last = id;
        self.turn ^= 1;
        let (new, old) = (self.past[self.turn].as_ref().unwrap(), self.past[self.turn ^ 1].as_ref().unwrap());
        let c: [f32; 8] = [1.0 / size.0 as f32, 1.0 / size.1 as f32, (self.calm.min(3) - 1) as f32 / 2.0, self.have as u32 as f32, 0.0, 0.0, 0.0, 0.0];
        self.set(g, &self.clean, &new.rt, RECT { left: 0, top: 0, right: size.0 as i32, bottom: size.1 as i32 }, c);
        g.ctx.PSSetShaderResources(0, Some(&[Some(self.mid[0].as_ref().unwrap().srv.clone()), Some(old.srv.clone())]));
        g.ctx.Draw(3, 0);
        g.ctx.PSSetShaderResources(0, Some(&[None, None]));
        g.ctx.OMSetRenderTargets(None, None);
        self.have = true;
        Ok(())
    } }
    fn draw(&self, g: &Gpu, pass: &Pass, from: &ID3D11ShaderResourceView, to: &ID3D11RenderTargetView, at: RECT, src: (u32, u32), sharp: f32) { unsafe {
        let (w, h) = ((at.right - at.left) as f32, (at.bottom - at.top) as f32);
        let c: [f32; 8] = [src.0 as f32, src.1 as f32, w, h, at.left as f32, at.top as f32, (-sharp).exp2(), 0.0];
        self.set(g, pass, to, at, c);
        g.ctx.PSSetShaderResources(0, Some(&[Some(from.clone())]));
        g.ctx.Draw(3, 0);
        g.ctx.PSSetShaderResources(0, Some(&[None]));
        g.ctx.OMSetRenderTargets(None, None);
    } }
    fn set(&self, g: &Gpu, pass: &Pass, to: &ID3D11RenderTargetView, at: RECT, c: [f32; 8]) { unsafe {
        let (w, h) = ((at.right - at.left) as f32, (at.bottom - at.top) as f32);
        g.ctx.UpdateSubresource(&self.cb, 0, None, c.as_ptr() as _, 0, 0);
        g.ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        g.ctx.IASetInputLayout(None);
        g.ctx.VSSetShader(&self.vs, None);
        g.ctx.PSSetShader(&pass.ps, None);
        g.ctx.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
        g.ctx.PSSetSamplers(0, Some(&[Some(self.smp.clone())]));
        g.ctx.RSSetState(None);
        g.ctx.OMSetBlendState(None, None, u32::MAX);
        g.ctx.OMSetRenderTargets(Some(&[Some(to.clone())]), None);
        g.ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: at.left as f32, TopLeftY: at.top as f32, Width: w, Height: h, MinDepth: 0.0, MaxDepth: 1.0 }]));
    } }
    /// Только очистка, без увеличения: для проверки качества.
    #[cfg(feature = "mock")]
    pub fn only_clean(&mut self, g: &Gpu, p: &Picture, to: &ID3D11Texture2D) -> Result<()> {
        self.middle(g, 0, p.width, p.height)?;
        let t = self.mid[0].as_ref().unwrap().tex.clone();
        self.plain(g, p, &t)?;
        self.calm(g, p)?;
        // easu без изменения размера годится как перевод обратно в 8 бит
        let mut rt = None;
        unsafe { g.dev.CreateRenderTargetView(to, None, Some(&mut rt))? }
        self.draw(g, &self.easu, &self.past[self.turn].as_ref().unwrap().srv, rt.as_ref().unwrap(), RECT { left: 0, top: 0, right: p.width as i32, bottom: p.height as i32 }, (p.width, p.height), 0.0);
        Ok(())
    }
    /// Нарисовать кадр в `to` на месте `at` выбранным способом.
    pub fn show(&mut self, g: &Gpu, p: &Picture, mode: Mode, sharp: f32, to: &ID3D11Texture2D, at: RECT) -> Result<()> { unsafe {
        if mode != Mode::Fsr { return self.blit(g, p, to, at, mode == Mode::Nvidia) }
        let (w, h) = ((at.right - at.left) as u32, (at.bottom - at.top) as u32);
        self.middle(g, 0, p.width, p.height)?;
        self.middle(g, 1, w, h)?;
        let t = self.mid[0].as_ref().unwrap().tex.clone();
        self.blit(g, p, &t, RECT { left: 0, top: 0, right: p.width as i32, bottom: p.height as i32 }, false)?;
        if self.calm > 0 { self.calm(g, p)? } else { self.have = false; self.last = 0 }
        let (a, b) = (if self.calm > 0 { self.past[self.turn].as_ref().unwrap() } else { self.mid[0].as_ref().unwrap() }, self.mid[1].as_ref().unwrap());
        self.draw(g, &self.easu, &a.srv, &b.rt, RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }, (p.width, p.height), 0.0);
        let mut rt = None;
        g.dev.CreateRenderTargetView(to, None, Some(&mut rt))?;
        self.draw(g, &self.rcas, &b.srv, rt.as_ref().unwrap(), at, (w, h), sharp);
        Ok(())
    } }
}

impl Scaler {
    /// Действительно ли NVIDIA меняет картинку: в приложении NVIDIA улучшение может быть выключено. None — кадр слишком ровный, не понять.
    pub fn works(&mut self, g: &Gpu, p: &Picture, w: u32, h: u32) -> Result<Option<bool>> { unsafe {
        let mut o = vec![];
        for rtx in [false, true] {
            let t = g.texture(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET, false)?;
            self.blit(g, p, &t, RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }, rtx)?;
            let c = g.texture(256, 256, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET, false)?;
            let (x, y) = (w / 2 - 128, h / 2 - 128);
            g.ctx.CopySubresourceRegion(&c, 0, 0, 0, 0, &t, 0, Some(&D3D11_BOX { left: x, top: y, front: 0, right: x + 256, bottom: y + 256, back: 1 }));
            o.push(g.pixels(&c)?.2);
        }
        if o[0] != o[1] { return Ok(Some(true)) }
        let (lo, hi) = o[0].chunks(4).fold((255, 0), |(l, h), c| (l.min(c[1]), h.max(c[1])));
        Ok((hi - lo > 40).then_some(false))
    } }
}

/// Сколько видеокарта тратит на кадр.
pub struct Clock { q: [ID3D11Query; 3], busy: bool, pub ms: f32 }
impl Clock {
    pub fn new(g: &Gpu) -> Result<Clock> { unsafe {
        let q = |k| -> Result<ID3D11Query> { let mut q = None; g.dev.CreateQuery(&D3D11_QUERY_DESC { Query: k, MiscFlags: 0 }, Some(&mut q))?; Ok(q.unwrap()) };
        Ok(Clock { q: [q(D3D11_QUERY_TIMESTAMP_DISJOINT)?, q(D3D11_QUERY_TIMESTAMP)?, q(D3D11_QUERY_TIMESTAMP)?], busy: false, ms: 0.0 })
    } }
    pub fn begin(&mut self, g: &Gpu) -> bool { unsafe {
        if self.busy {
            let (mut d, mut a, mut b) = (D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default(), 0u64, 0u64);
            let ok = |r: Result<()>| r.is_ok();
            // S_FALSE — ещё не готово: тогда этот кадр не измеряем
            d.Frequency = 0;
            if ok(g.ctx.GetData(&self.q[0], Some(&mut d as *mut _ as _), size_of_val(&d) as u32, 1)) && d.Frequency > 0 && ok(g.ctx.GetData(&self.q[1], Some(&mut a as *mut _ as _), 8, 1)) && ok(g.ctx.GetData(&self.q[2], Some(&mut b as *mut _ as _), 8, 1)) && b > a {
                if !d.Disjoint.as_bool() { let ms = (b - a) as f32 * 1000.0 / d.Frequency as f32; self.ms = if self.ms == 0.0 { ms } else { self.ms * 0.9 + ms * 0.1 } }
                self.busy = false;
            }
        }
        if self.busy { return false }
        g.ctx.Begin(&self.q[0]); g.ctx.End(&self.q[1]);
        true
    } }
    pub fn end(&mut self, g: &Gpu) { unsafe { g.ctx.End(&self.q[2]); g.ctx.End(&self.q[0]); self.busy = true } }
}

/// Разрезать файл H.265 или H.264 на заголовок и кадры.
pub fn cut(d: &[u8], hevc: bool) -> (Vec<u8>, Vec<Vec<u8>>) {
    let mut at: Vec<usize> = vec![];
    let mut i = 0;
    while i + 3 < d.len() { if d[i] == 0 && d[i + 1] == 0 && d[i + 2] == 1 { at.push(i + 3); i += 3 } else { i += 1 } }
    let (mut head, mut frames): (Vec<u8>, Vec<Vec<u8>>) = (vec![], vec![]);
    for (n, a) in at.iter().enumerate() {
        let end = at.get(n + 1).map(|e| e - 3).unwrap_or(d.len());
        let mut u = &d[*a..end];
        while u.last() == Some(&0) { u = &u[..u.len() - 1] }
        if u.len() < 3 { continue }
        let (t, first) = if hevc { (u[0] >> 1 & 63, u[2] & 0x80 != 0) } else { (u[0] & 31, u[1] & 0x80 != 0) };
        let (slice, par) = if hevc { (t < 32, (32..=34).contains(&t)) } else { (t == 1 || t == 5, t == 7 || t == 8) };
        let mut put = |v: &mut Vec<u8>| { v.extend_from_slice(&[0, 0, 0, 1]); v.extend_from_slice(u) };
        if par { if frames.is_empty() { put(&mut head) } } else if slice { if first || frames.is_empty() { frames.push(vec![]) } put(frames.last_mut().unwrap()) }
    }
    (head, frames)
}
