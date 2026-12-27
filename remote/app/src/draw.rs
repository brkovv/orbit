//! Окно: цепочка кадров и вывод на экран. Рисует общий с Orbit код (gfx.rs).
use crate::gfx::G;
use crate::video::Gpu;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Threading::*;

pub struct Screen {
    pub w: u32, pub h: u32, swap: IDXGISwapChain1, ink: Option<G>, back: Option<(ID3D11Texture2D, ID2D1Bitmap1, ID3D11RenderTargetView)>,
    fence: ID3D11Fence, c4: ID3D11DeviceContext4, ev: HANDLE, n: u64,
}
impl Screen {
    pub fn new(g: &Gpu, hwnd: HWND, w: u32, h: u32) -> Result<Screen> { unsafe {
        let dx: IDXGIDevice = g.dev.cast()?;
        // лишние кадры в очереди — это задержка
        let _ = g.dev.cast::<IDXGIDevice1>()?.SetMaximumFrameLatency(1);
        let f: IDXGIFactory2 = dx.GetAdapter()?.GetParent()?;
        let d = DXGI_SWAP_CHAIN_DESC1 { Width: w, Height: h, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 3,
            Scaling: DXGI_SCALING_NONE, SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD, AlphaMode: DXGI_ALPHA_MODE_IGNORE, ..Default::default() };
        let swap = f.CreateSwapChainForHwnd(&g.dev, hwnd, &d, None, None)?;
        let _ = f.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER | DXGI_MWA_NO_WINDOW_CHANGES);
        let mut fence: Option<ID3D11Fence> = None;
        g.dev.cast::<ID3D11Device5>()?.CreateFence(0, D3D11_FENCE_FLAG_NONE, &mut fence)?;
        let mut o = Screen { w, h, swap, ink: Some(G::on(g.dev.clone())?), back: None, fence: fence.unwrap(), c4: g.ctx.cast()?, ev: CreateEventW(None, false, false, None)?, n: 0 };
        o.open(g)?;
        Ok(o)
    } }
    fn open(&mut self, g: &Gpu) -> Result<()> { unsafe {
        let t: ID3D11Texture2D = self.swap.GetBuffer(0)?;
        let p = D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE }, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default() };
        let b = self.ink.as_ref().unwrap().dc.CreateBitmapFromDxgiSurface(&t.cast::<IDXGISurface>()?, Some(&p))?;
        let mut rt = None;
        g.dev.CreateRenderTargetView(&t, None, Some(&mut rt))?;
        self.back = Some((t, b, rt.unwrap()));
        Ok(())
    } }
    pub fn resize(&mut self, g: &Gpu, w: u32, h: u32) -> Result<()> { unsafe {
        if (w, h) == (self.w, self.h) || w == 0 || h == 0 { return Ok(()) }
        if let Some(i) = &self.ink { i.dc.SetTarget(None) }
        self.back = None;
        g.ctx.ClearState(); g.ctx.Flush();
        self.swap.ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
        (self.w, self.h) = (w, h);
        self.open(g)
    } }
    pub fn target(&self) -> &ID3D11Texture2D { &self.back.as_ref().unwrap().0 }
    pub fn view(&self) -> &ID3D11RenderTargetView { &self.back.as_ref().unwrap().2 }
    pub fn clear(&self, g: &Gpu) { unsafe { g.ctx.ClearRenderTargetView(&self.back.as_ref().unwrap().2, &[0.0, 0.0, 0.0, 1.0]) } }
    /// Начать рисовать поверх кадра; инструмент возвращается в end.
    pub fn begin(&mut self) -> G { let mut i = self.ink.take().unwrap(); i.begin_over(&self.back.as_ref().unwrap().1, self.w as f32, self.h as f32); i }
    pub fn end(&mut self, mut i: G) -> Result<()> { let r = i.end(); self.ink = Some(i); r }
    /// Показать; возвращает управление, когда видеокарта всё дорисовала.
    pub fn show(&mut self, wait: bool) -> Result<()> { unsafe {
        self.n += 1;
        self.c4.Signal(&self.fence, self.n)?;
        self.swap.Present(if wait { 1 } else { 0 }, DXGI_PRESENT(0)).ok()?;
        self.fence.SetEventOnCompletion(self.n, self.ev)?;
        WaitForSingleObject(self.ev, 100);
        Ok(())
    } }
}
