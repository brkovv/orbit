//! Рендер на Direct2D / DirectWrite: примитивы, текст, стекло, анимационные пружины.
use std::collections::HashMap;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectWrite::*,
            Dxgi::{Common::*, *},
        },
    },
};
use windows_numerics::{Matrix3x2, Vector2};

pub const W: f32 = 1920.;
pub const H: f32 = 1080.;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}
impl R {
    pub fn grow(self, v: f32) -> R {
        r(self.x - v, self.y - v, self.w + v * 2., self.h + v * 2.)
    }
    pub fn dy(self, v: f32) -> R {
        r(self.x, self.y + v, self.w, self.h)
    }
    pub fn cx(self) -> f32 {
        self.x + self.w / 2.
    }
    pub fn cy(self) -> f32 {
        self.y + self.h / 2.
    }
    pub fn has(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn mix(self, o: R, t: f32) -> R {
        r(
            mix(self.x, o.x, t),
            mix(self.y, o.y, t),
            mix(self.w, o.w, t),
            mix(self.h, o.h, t),
        )
    }
    fn d2d(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
}
pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// Плавное затухание: 0..1 -> 0..1
pub fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

/// Пружина — основа всех движений интерфейса.
#[derive(Clone, Copy, Default)]
pub struct Spring {
    pub v: f32,
    pub to: f32,
    vel: f32,
}
impl Spring {
    pub fn at(v: f32) -> Self {
        Spring { v, to: v, vel: 0. }
    }
    pub fn vel(&self) -> f32 {
        self.vel
    }
    pub fn set(&mut self, v: f32) {
        *self = Self::at(v)
    }
    /// Переносит всё движение целиком, не прерывая его
    pub fn shift(&mut self, d: f32) {
        self.v += d;
        self.to += d
    }
    /// k — жёсткость, d — доля критического затухания (1 = без отскока)
    pub fn step(&mut self, dt: f32, k: f32, d: f32) -> bool {
        let c = 2. * k.sqrt() * d;
        let n = ((dt / 0.004).ceil() as usize).clamp(1, 16);
        let h = dt / n as f32;
        for _ in 0..n {
            self.vel += ((self.to - self.v) * k - self.vel * c) * h;
            self.v += self.vel * h;
        }
        if (self.to - self.v).abs() < 0.0008 && self.vel.abs() < 0.008 {
            self.set(self.to);
            return false;
        }
        true
    }
}

/// Цвет 0xRRGGBB + прозрачность
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct C(pub u32, pub f32);
impl C {
    pub fn a(self, k: f32) -> C {
        C(self.0, self.1 * k)
    }
    pub fn mix(self, o: C, t: f32) -> C {
        let ch = |s: u32| {
            mix(((self.0 >> s) & 255) as f32, ((o.0 >> s) & 255) as f32, t).round() as u32
        };
        C(
            ch(16) << 16 | ch(8) << 8 | ch(0),
            mix(self.1, o.1, t),
        )
    }
    fn f(self, k: f32) -> D2D1_COLOR_F {
        D2D1_COLOR_F {
            r: ((self.0 >> 16) & 255) as f32 / 255.,
            g: ((self.0 >> 8) & 255) as f32 / 255.,
            b: (self.0 & 255) as f32 / 255.,
            a: (self.1 * k).clamp(0., 1.),
        }
    }
}
pub const WHITE: C = C(0xffffff, 1.);
pub const BLACK: C = C(0x000000, 1.);

#[derive(Clone, Copy, PartialEq)]
pub enum Al {
    L,
    M,
    R,
}

/// Поверхность вывода: окно или прозрачный слой поверх игры.
#[derive(Clone)]
pub struct Surface {
    swap: IDXGISwapChain1,
    bmp: ID2D1Bitmap1,
    pub w: f32,
    pub h: f32,
}

pub struct G {
    d3d: ID3D11Device,
    fact: ID2D1Factory1,
    pub dc: ID2D1DeviceContext,
    dw: IDWriteFactory,
    solid: ID2D1SolidColorBrush,
    fonts: HashMap<(u32, u32, bool), IDWriteTextFormat>,
    texts: HashMap<(String, u32, u32, u32, u32), (IDWriteTextLayout, f32, f32)>,
    squircle: ID2D1PathGeometry,
    icon_font: HSTRING,
    alpha: Vec<f32>,
    tf: Vec<Matrix3x2>,
    /// Размытые фоны для «стекла»: (картинка, непрозрачность)
    pub blur: Vec<(ID2D1Bitmap1, f32)>,
    /// Картинки кубков: четыре ступени и неполученный
    pub cups: [Option<ID2D1Bitmap1>; 5],
}

fn props(target: bool) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.,
        dpiY: 96.,
        bitmapOptions: if target {
            D2D1_BITMAP_OPTIONS_TARGET
        } else {
            D2D1_BITMAP_OPTIONS_NONE
        },
        colorContext: core::mem::ManuallyDrop::new(None),
    }
}
fn scale(x: f32, y: f32, dx: f32, dy: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: x,
        M12: 0.,
        M21: 0.,
        M22: y,
        M31: dx,
        M32: dy,
    }
}
fn mul(a: Matrix3x2, b: Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

/// Проективное отображение прямоугольника w × h на четырёхугольник
fn square(q: &[(f32, f32); 4], w: f32, h: f32) -> windows_numerics::Matrix4x4 {
    let [p0, p1, p2, p3] = *q;
    let (sx, sy) = (p0.0 - p1.0 + p2.0 - p3.0, p0.1 - p1.1 + p2.1 - p3.1);
    let (dx1, dy1, dx2, dy2) = (p1.0 - p2.0, p1.1 - p2.1, p3.0 - p2.0, p3.1 - p2.1);
    let d = dx1 * dy2 - dx2 * dy1;
    let d = if d.abs() < 1e-6 { 1e-6 } else { d };
    let (u, v) = ((sx * dy2 - dx2 * sy) / d, (dx1 * sy - sx * dy1) / d);
    windows_numerics::Matrix4x4 {
        M11: (p1.0 - p0.0 + u * p1.0) / w,
        M12: (p1.1 - p0.1 + u * p1.1) / w,
        M13: 0.,
        M14: u / w,
        M21: (p3.0 - p0.0 + v * p3.0) / h,
        M22: (p3.1 - p0.1 + v * p3.1) / h,
        M23: 0.,
        M24: v / h,
        M31: 0.,
        M32: 0.,
        M33: 1.,
        M34: 0.,
        M41: p0.0,
        M42: p0.1,
        M43: 0.,
        M44: 1.,
    }
}

impl G {
    pub fn new() -> Result<Self> {
        unsafe {
            let mut d3d = None;
            for kind in [D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP] {
                if D3D11CreateDevice(
                    None,
                    kind,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut d3d),
                    None,
                    None,
                )
                .is_ok()
                {
                    break;
                }
            }
            Self::on(d3d.ok_or(Error::from(E_FAIL))?)
        }
    }
    /// Рисовать на уже созданном устройстве
    pub fn on(d3d: ID3D11Device) -> Result<Self> {
        unsafe {
            let dxgi: IDXGIDevice1 = d3d.cast()?;
            let _ = dxgi.SetMaximumFrameLatency(1);
            let fact: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dev = fact.CreateDevice(&dxgi)?;
            let dc = dev.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let solid = dc.CreateSolidColorBrush(&WHITE.f(1.), None)?;
            // Суперэллипс — форма иконок iOS, в координатах -1..1
            let squircle: ID2D1PathGeometry = fact.CreatePathGeometry()?.cast()?;
            let sink = squircle.Open()?;
            let pt = |i: usize| {
                let t = i as f32 / 96. * std::f32::consts::TAU;
                let f = |v: f32| v.signum() * v.abs().powf(2. / 5.);
                Vector2 {
                    X: f(t.cos()),
                    Y: f(t.sin()),
                }
            };
            sink.BeginFigure(pt(0), D2D1_FIGURE_BEGIN_FILLED);
            for i in 1..96 {
                sink.AddLine(pt(i));
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            let mut fonts = None;
            dw.GetSystemFontCollection(&mut fonts, false)?;
            let mut idx = 0;
            let mut has = BOOL(0);
            if let Some(f) = fonts {
                f.FindFamilyName(w!("Segoe Fluent Icons"), &mut idx, &mut has)?;
            }
            Ok(G {
                d3d,
                fact,
                dc,
                dw,
                solid,
                fonts: HashMap::new(),
                texts: HashMap::new(),
                squircle,
                icon_font: if has.as_bool() {
                    "Segoe Fluent Icons".into()
                } else {
                    "Segoe MDL2 Assets".into()
                },
                alpha: vec![1.],
                tf: vec![scale(1., 1., 0., 0.)],
                blur: vec![],
                cups: Default::default(),
            })
        }
    }
    /// overlay = прозрачное окно поверх остальных (уведомления)
    pub fn surface(&self, h: HWND, w: u32, hh: u32) -> Result<Surface> {
        unsafe {
            let dxgi: IDXGIDevice = self.d3d.cast()?;
            let f: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: hh,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                Scaling: DXGI_SCALING_STRETCH,
                ..Default::default()
            };
            let swap = f.CreateSwapChainForHwnd(&self.d3d, h, &desc, None, None)?;
            let _ = f.MakeWindowAssociation(h, DXGI_MWA_NO_ALT_ENTER);
            let buf: IDXGISurface = swap.GetBuffer(0)?;
            let mut p = props(true);
            p.bitmapOptions = D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
            p.pixelFormat.alphaMode = D2D1_ALPHA_MODE_IGNORE;
            let bmp = self.dc.CreateBitmapFromDxgiSurface(&buf, Some(&p))?;
            Ok(Surface {
                swap,
                bmp,
                w: w as f32,
                h: hh as f32,
            })
        }
    }
    /// Экран сменил размер: та же поверхность с новыми границами
    pub fn resize(&self, s: &mut Surface, w: u32, h: u32) -> Result<()> {
        unsafe {
            self.dc.SetTarget(None);
            s.bmp = self.offscreen(1, 1)?;
            s.swap.ResizeBuffers(2, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
            let buf: IDXGISurface = s.swap.GetBuffer(0)?;
            let mut p = props(true);
            p.bitmapOptions = D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
            p.pixelFormat.alphaMode = D2D1_ALPHA_MODE_IGNORE;
            s.bmp = self.dc.CreateBitmapFromDxgiSurface(&buf, Some(&p))?;
            (s.w, s.h) = (w as f32, h as f32);
        }
        Ok(())
    }
    pub fn offscreen(&self, w: u32, h: u32) -> Result<ID2D1Bitmap1> {
        unsafe {
            self.dc.CreateBitmap(
                D2D_SIZE_U {
                    width: w,
                    height: h,
                },
                None,
                0,
                &props(true),
            )
        }
    }
    pub fn upload(&self, px: &[u8], w: u32, h: u32) -> Result<ID2D1Bitmap1> {
        unsafe {
            self.dc.CreateBitmap(
                D2D_SIZE_U {
                    width: w,
                    height: h,
                },
                Some(px.as_ptr().cast()),
                w * 4,
                &props(false),
            )
        }
    }
    pub fn read(&self, src: &ID2D1Bitmap1) -> Result<(Vec<u8>, u32, u32)> {
        unsafe {
            let s = src.GetPixelSize();
            let mut p = props(false);
            p.bitmapOptions = D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW;
            let b = self.dc.CreateBitmap(s, None, 0, &p)?;
            b.CopyFromBitmap(None, src, None)?;
            let m = b.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::with_capacity((s.width * s.height * 4) as usize);
            for y in 0..s.height {
                out.extend_from_slice(std::slice::from_raw_parts(
                    m.bits.add((y * m.pitch) as usize),
                    (s.width * 4) as usize,
                ));
            }
            b.Unmap()?;
            Ok((out, s.width, s.height))
        }
    }
    /// Освобождает видеопамять, пока идёт игра.
    pub fn trim(&mut self) {
        self.texts.clear();
        self.blur.clear();
        unsafe {
            if let Ok(d) = self.dc.GetDevice() {
                d.ClearResources(0);
            }
            if let Ok(d) = self.d3d.cast::<IDXGIDevice3>() {
                d.Trim();
            }
        }
    }
    pub fn begin(&mut self, target: &ID2D1Bitmap1, w: f32, h: f32, clear: Option<C>) {
        self.begin_over(target, w, h);
        let c = clear.map(|c| c.f(1.)).unwrap_or_default();
        unsafe { self.dc.Clear(Some(&c)) }
    }
    /// То же, но уже нарисованное остаётся
    pub fn begin_over(&mut self, target: &ID2D1Bitmap1, w: f32, h: f32) {
        unsafe {
            self.dc.SetTarget(target);
            self.dc.BeginDraw();
            let k = (w / W).min(h / H);
            let m = scale(k, k, (w - W * k) / 2., (h - H * k) / 2.);
            self.tf = vec![m];
            self.alpha = vec![1.];
            self.dc.SetTransform(&m);
        }
        if self.texts.len() > 900 {
            self.texts.clear()
        }
    }
    pub fn begin_on(&mut self, s: &Surface, clear: Option<C>) {
        let b = s.bmp.clone();
        self.begin(&b, s.w, s.h, clear)
    }
    /// Координаты 1:1 с заданным масштабом (для уведомлений)
    pub fn raw_scale(&mut self, k: f32) {
        self.tf = vec![scale(k, k, 0., 0.)];
        unsafe { self.dc.SetTransform(&self.tf[0]) }
    }
    pub fn end(&mut self) -> Result<()> {
        unsafe {
            let ret = self.dc.EndDraw(None, None);
            self.dc.SetTarget(None);
            ret
        }
    }
    pub fn present(&self, s: &Surface) -> Result<()> {
        unsafe { s.swap.Present(1, DXGI_PRESENT(0)).ok() }
    }
    /// Показывает кадр, не дожидаясь обновления экрана: второй монитор не тормозит главный
    pub fn flash(&self, s: &Surface) -> Result<()> {
        unsafe { s.swap.Present(0, DXGI_PRESENT(0)).ok() }
    }
    /// Видимая область в виртуальных координатах (учитывает нестандартные экраны)
    pub fn full(&self) -> R {
        let m = self.tf[0];
        r(
            -m.M31 / m.M11,
            -m.M32 / m.M22,
            W + 2. * m.M31 / m.M11,
            H + 2. * m.M32 / m.M22,
        )
    }

    // ---- группы ----
    pub fn push(&mut self, k: f32, cx: f32, cy: f32, dx: f32, dy: f32, a: f32) {
        let m = scale(k, k, cx - cx * k + dx, cy - cy * k + dy);
        let m = mul(m, *self.tf.last().unwrap());
        self.tf.push(m);
        self.alpha.push(self.alpha.last().unwrap() * a.clamp(0., 1.));
        unsafe { self.dc.SetTransform(&m) }
    }
    pub fn pop(&mut self) {
        self.tf.pop();
        self.alpha.pop();
        unsafe { self.dc.SetTransform(self.tf.last().unwrap()) }
    }
    pub fn clip(&self, b: R) {
        unsafe {
            self.dc
                .PushAxisAlignedClip(&b.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE)
        }
    }
    pub fn unclip(&self) {
        unsafe { self.dc.PopAxisAlignedClip() }
    }
    fn al(&self) -> f32 {
        *self.alpha.last().unwrap()
    }
    fn ink(&self, c: C) -> &ID2D1SolidColorBrush {
        unsafe { self.solid.SetColor(&c.f(self.al())) }
        &self.solid
    }

    // ---- фигуры ----
    fn rrect(b: R, rad: f32) -> D2D1_ROUNDED_RECT {
        let q = rad.min(b.w / 2.).min(b.h / 2.).max(0.);
        D2D1_ROUNDED_RECT {
            rect: b.d2d(),
            radiusX: q,
            radiusY: q,
        }
    }
    pub fn rect(&self, b: R, rad: f32, c: C) {
        if c.1 * self.al() > 0.002 && b.w > 0. {
            unsafe {
                self.dc
                    .FillRoundedRectangle(&Self::rrect(b, rad), self.ink(c))
            }
        }
    }
    pub fn stroke(&self, b: R, rad: f32, w: f32, c: C) {
        if c.1 * self.al() > 0.002 {
            unsafe {
                self.dc
                    .DrawRoundedRectangle(&Self::rrect(b, rad), self.ink(c), w, None)
            }
        }
    }
    pub fn dot(&self, x: f32, y: f32, q: f32, c: C) {
        self.rect(r(x - q, y - q, q * 2., q * 2.), q, c)
    }
    fn stops(&self, v: &[(f32, C)]) -> Result<ID2D1GradientStopCollection> {
        let a = self.al();
        let v: Vec<_> = v
            .iter()
            .map(|s| D2D1_GRADIENT_STOP {
                position: s.0,
                color: s.1.f(a),
            })
            .collect();
        unsafe {
            self.dc
                .cast::<ID2D1RenderTarget>()?
                .CreateGradientStopCollection(&v, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
        }
    }
    fn linear(&self, from: (f32, f32), to: (f32, f32), v: &[(f32, C)]) -> Result<ID2D1LinearGradientBrush> {
        unsafe {
            self.dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: from.0, Y: from.1 },
                    endPoint: Vector2 { X: to.0, Y: to.1 },
                },
                None,
                &self.stops(v)?,
            )
        }
    }
    pub fn grad(&self, b: R, rad: f32, from: (f32, f32), to: (f32, f32), v: &[(f32, C)]) {
        if let Ok(g) = self.linear(from, to, v) {
            unsafe { self.dc.FillRoundedRectangle(&Self::rrect(b, rad), &g) }
        }
    }
    pub fn grad_stroke(&self, b: R, rad: f32, w: f32, from: (f32, f32), to: (f32, f32), v: &[(f32, C)]) {
        if let Ok(g) = self.linear(from, to, v) {
            unsafe { self.dc.DrawRoundedRectangle(&Self::rrect(b, rad), &g, w, None) }
        }
    }
    pub fn radial(&self, b: R, cx: f32, cy: f32, q: f32, v: &[(f32, C)]) {
        self.glow(b, 0., cx, cy, q, v)
    }
    /// Пятно света, обрезанное по скруглённому прямоугольнику
    pub fn glow(&self, b: R, rad: f32, cx: f32, cy: f32, q: f32, v: &[(f32, C)]) {
        if let Ok(st) = self.stops(v) {
            unsafe {
                if let Ok(g) = self.dc.CreateRadialGradientBrush(
                    &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: Vector2 { X: cx, Y: cy },
                        gradientOriginOffset: Vector2::default(),
                        radiusX: q,
                        radiusY: q,
                    },
                    None,
                    &st,
                ) {
                    if rad > 0. {
                        self.dc.FillRoundedRectangle(&Self::rrect(b, rad), &g)
                    } else {
                        self.dc.FillRectangle(&b.d2d(), &g)
                    }
                }
            }
        }
    }
    /// Мягкая тень или свечение вокруг скруглённого прямоугольника
    pub fn shadow(&self, b: R, rad: f32, size: f32, c: C) {
        let n = 14;
        for i in 0..n {
            let t = i as f32 / n as f32;
            self.rect(
                b.grow(size * (1. - t)),
                rad + size * (1. - t),
                c.a(0.035 + 0.13 * t * t),
            );
        }
    }
    pub fn arc(&self, cx: f32, cy: f32, q: f32, w: f32, from: f32, to: f32, c: C) {
        let sweep = (to - from).clamp(0., 0.9999);
        if sweep <= 0.0005 {
            return;
        }
        let p = |t: f32| {
            let a = (t - 0.25) * std::f32::consts::TAU;
            Vector2 {
                X: cx + q * a.cos(),
                Y: cy + q * a.sin(),
            }
        };
        unsafe {
            let make = || -> Result<()> {
                let g = self.fact.CreatePathGeometry()?;
                let s = g.Open()?;
                s.BeginFigure(p(from), D2D1_FIGURE_BEGIN_HOLLOW);
                s.AddArc(&D2D1_ARC_SEGMENT {
                    point: p(from + sweep),
                    size: D2D_SIZE_F { width: q, height: q },
                    rotationAngle: 0.,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: if sweep > 0.5 {
                        D2D1_ARC_SIZE_LARGE
                    } else {
                        D2D1_ARC_SIZE_SMALL
                    },
                });
                s.EndFigure(D2D1_FIGURE_END_OPEN);
                s.Close()?;
                let style = self.fact.CreateStrokeStyle(
                    &D2D1_STROKE_STYLE_PROPERTIES1 {
                        startCap: D2D1_CAP_STYLE_ROUND,
                        endCap: D2D1_CAP_STYLE_ROUND,
                        ..Default::default()
                    },
                    None,
                )?;
                self.dc.DrawGeometry(&g, self.ink(c), w, &style);
                Ok(())
            };
            let _ = make();
        }
    }
    pub fn line(&self, p: &[(f32, f32)], w: f32, c: C) {
        for v in p.windows(2) {
            unsafe {
                self.dc.DrawLine(
                    Vector2 { X: v[0].0, Y: v[0].1 },
                    Vector2 { X: v[1].0, Y: v[1].1 },
                    self.ink(c),
                    w,
                    None,
                )
            }
        }
        for v in p {
            self.dot(v.0, v.1, w / 2., c)
        }
    }
    pub fn ellipse(&self, cx: f32, cy: f32, a: f32, b: f32, tilt: f32, w: f32, c: C) {
        let (s, k) = tilt.sin_cos();
        let m = Matrix3x2 {
            M11: k,
            M12: s,
            M21: -s,
            M22: k,
            M31: cx,
            M32: cy,
        };
        unsafe {
            self.dc.SetTransform(&mul(m, *self.tf.last().unwrap()));
            self.dc.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2::default(),
                    radiusX: a,
                    radiusY: b,
                },
                self.ink(c),
                w,
                None,
            );
            self.dc.SetTransform(self.tf.last().unwrap());
        }
    }
    pub fn poly(&self, p: &[(f32, f32)], c: C) {
        unsafe {
            let make = || -> Result<()> {
                let g = self.fact.CreatePathGeometry()?;
                let s = g.Open()?;
                let v = |q: (f32, f32)| Vector2 { X: q.0, Y: q.1 };
                s.BeginFigure(v(p[0]), D2D1_FIGURE_BEGIN_FILLED);
                for q in &p[1..] {
                    s.AddLine(v(*q))
                }
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
                s.Close()?;
                self.dc.FillGeometry(&g, self.ink(c), None);
                Ok(())
            };
            let _ = make();
        }
    }

    pub fn poly_grad(&self, p: &[(f32, f32)], from: (f32, f32), to: (f32, f32), v: &[(f32, C)]) {
        unsafe {
            let make = || -> Result<()> {
                let g = self.fact.CreatePathGeometry()?;
                let s = g.Open()?;
                let v2 = |q: (f32, f32)| Vector2 { X: q.0, Y: q.1 };
                s.BeginFigure(v2(p[0]), D2D1_FIGURE_BEGIN_FILLED);
                for q in &p[1..] {
                    s.AddLine(v2(*q))
                }
                s.EndFigure(D2D1_FIGURE_END_CLOSED);
                s.Close()?;
                self.dc.FillGeometry(&g, &self.linear(from, to, v)?, None);
                Ok(())
            };
            let _ = make();
        }
    }
    /// Надпись по центру другим шрифтом, растянутая по ширине в sx раз
    pub fn wide(&self, s: &str, font: &str, cx: f32, cy: f32, size: f32, weight: i32, sx: f32, c: C) {
        unsafe {
            let make = || -> Result<()> {
                let f = self.dw.CreateTextFormat(
                    &HSTRING::from(font),
                    None,
                    DWRITE_FONT_WEIGHT(weight),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("ru-ru"),
                )?;
                let t: Vec<u16> = s.encode_utf16().collect();
                let l = self.dw.CreateTextLayout(&t, &f, 4000., size * 2.)?;
                let mut m = DWRITE_TEXT_METRICS::default();
                l.GetMetrics(&mut m)?;
                let k = scale(sx, 1., cx * (1. - sx), 0.);
                self.dc.SetTransform(&mul(k, *self.tf.last().unwrap()));
                self.dc.DrawTextLayout(
                    Vector2 { X: cx - m.width / 2., Y: cy - m.height / 2. },
                    &l,
                    self.ink(c),
                    D2D1_DRAW_TEXT_OPTIONS_NO_SNAP,
                );
                self.dc.SetTransform(self.tf.last().unwrap());
                Ok(())
            };
            let _ = make();
        }
    }

    // ---- картинки ----
    fn paint(&self, b: &ID2D1Bitmap1, to: R, cover: bool, a: f32) -> Result<ID2D1BitmapBrush1> {
        unsafe {
            let s = b.GetSize();
            let (kx, ky) = (to.w / s.width, to.h / s.height);
            let k = if cover { kx.max(ky) } else { kx.min(ky) };
            let m = scale(
                k,
                k,
                to.cx() - s.width * k / 2.,
                // портретные обложки в квадрате показываем чуть выше центра
                to.y + (to.h - s.height * k) * if cover && ky < kx { 0.42 } else { 0.5 },
            );
            self.dc.CreateBitmapBrush(
                b,
                Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                    extendModeX: D2D1_EXTEND_MODE_CLAMP,
                    extendModeY: D2D1_EXTEND_MODE_CLAMP,
                    interpolationMode: D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                }),
                Some(&D2D1_BRUSH_PROPERTIES {
                    opacity: a * self.al(),
                    transform: m,
                }),
            )
        }
    }
    pub fn image(&self, b: &ID2D1Bitmap1, to: R, rad: f32, a: f32) {
        if let Ok(p) = self.paint(b, to, true, a) {
            unsafe { self.dc.FillRoundedRectangle(&Self::rrect(to, rad), &p) }
        }
    }
    /// Рисует на отдельной картинке посреди кадра или до него. Прозрачная кайма в точку сглаживает края при повороте.
    pub fn sheet(&mut self, w: f32, h: f32, f: impl FnOnce(&mut G)) -> Option<ID2D1Bitmap1> {
        let b = self.offscreen(w as u32 + 2, h as u32 + 2).ok()?;
        self.begin(&b, 1., 1., None);
        self.tf = vec![scale(1., 1., 1., 1.)];
        unsafe { self.dc.SetTransform(&self.tf[0]) }
        self.clip(r(0., 0., w, h));
        f(self);
        self.unclip();
        self.end().ok()?;
        Some(b)
    }
    /// Содержимое повёрнуто на четверть оборота по часовой стрелке вокруг точки
    pub fn on_side(&mut self, x: f32, y: f32, f: impl FnOnce(&mut G)) {
        let m = mul(Matrix3x2 { M11: 0., M12: 1., M21: -1., M22: 0., M31: x, M32: y }, *self.tf.last().unwrap());
        self.tf.push(m);
        self.alpha.push(self.al());
        unsafe { self.dc.SetTransform(&m) }
        f(self);
        self.pop()
    }
    /// Содержимое наклонено на угол a вокруг точки, она же становится началом координат
    pub fn tilted(&mut self, x: f32, y: f32, a: f32, f: impl FnOnce(&mut G)) {
        let (s, c) = a.sin_cos();
        let m = mul(Matrix3x2 { M11: c, M12: s, M21: -s, M22: c, M31: x, M32: y }, *self.tf.last().unwrap());
        self.tf.push(m);
        self.alpha.push(self.al());
        unsafe { self.dc.SetTransform(&m) }
        f(self);
        self.pop()
    }
    /// Картинка с каймой из sheet() ложится на четырёхугольник: углы от левого верхнего по часовой стрелке
    pub fn warp(&self, b: &ID2D1Bitmap1, q: &[(f32, f32); 4], a: f32) {
        unsafe {
            let s = b.GetSize();
            let m = square(q, s.width - 2., s.height - 2.);
            let to = r(-1., -1., s.width, s.height);
            self.dc.DrawBitmap(b, Some(&to.d2d()), a * self.al(), D2D1_INTERPOLATION_MODE_ANISOTROPIC, None, Some(&m))
        }
    }
    /// Готовый слой размером с экран: точка в точку, без сглаживания
    pub fn layer(&self, b: &ID2D1Bitmap1) {
        unsafe {
            self.dc.SetTransform(&scale(1., 1., 0., 0.));
            self.dc.DrawBitmap(b, None, 1., D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            self.dc.SetTransform(self.tf.last().unwrap())
        }
    }
    /// Доля слоя прибавляется к уже нарисованному: два слоя с долями 1-k и k дают точный переход
    pub fn add_layer(&self, b: &ID2D1Bitmap1, k: f32, dx: f32) {
        if k <= 0. {
            return;
        }
        unsafe {
            self.dc.SetTransform(&scale(1., 1., dx.round(), 0.));
            self.dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_ADD);
            self.dc.DrawBitmap(b, None, k, D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            self.dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            self.dc.SetTransform(self.tf.last().unwrap())
        }
    }
    /// Крупная картинка, которая всё время движется: простое сглаживание вместо дорогого
    pub fn drift(&self, b: &ID2D1Bitmap1, to: R, a: f32) {
        unsafe {
            let s = b.GetSize();
            let k = (to.w / s.width).max(to.h / s.height);
            let q = r(to.cx() - s.width * k / 2., to.cy() - s.height * k / 2., s.width * k, s.height * k);
            self.dc.DrawBitmap(b, Some(&q.d2d()), a * self.al(), D2D1_INTERPOLATION_MODE_LINEAR, None, None)
        }
    }
    /// Картинка сдвинута и увеличена внутри своего места: z — запас по краям
    pub fn image_in(&self, b: &ID2D1Bitmap1, to: R, rad: f32, z: f32, dy: f32) {
        // кисть строится на увеличенное место, а закрашивается только само место
        let big = r(to.x - z * to.w / to.h, to.y - z + dy, to.w + 2. * z * to.w / to.h, to.h + 2. * z);
        if let Ok(p) = self.paint(b, big, true, 1.) {
            unsafe { self.dc.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: to.d2d(), radiusX: rad, radiusY: rad }, &p) }
        }
    }
    /// Пиксельная картинка около h в высоту: каждый её пиксель занимает целое число точек экрана.
    /// Возвращает место и размер одного пикселя.
    pub fn sprite(&self, b: &ID2D1Bitmap1, x: f32, cy: f32, h: f32) -> (R, f32) {
        unsafe {
            let s = b.GetSize();
            let m = *self.tf.last().unwrap();
            let q = (h * m.M11 / s.height).round().max(1.) / m.M11;
            let snap = |v: f32, d: f32| ((v * m.M11 + d).round() - d) / m.M11;
            let to = r(snap(x, m.M31), snap(cy - s.height * q / 2., m.M32), s.width * q, s.height * q);
            self.dc.DrawBitmap(b, Some(&to.d2d()), self.al(), D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR, None, None);
            (to, q)
        }
    }
    /// Вписать целиком; возвращает занятый прямоугольник
    pub fn contain(&self, b: &ID2D1Bitmap1, to: R, left: bool, a: f32) -> R {
        unsafe {
            let s = b.GetSize();
            let k = (to.w / s.width).min(to.h / s.height);
            let (w, h) = (s.width * k, s.height * k);
            let d = r(
                if left { to.x } else { to.cx() - w / 2. },
                to.cy() - h / 2.,
                w,
                h,
            );
            self.dc.DrawBitmap(
                b,
                Some(&d.d2d()),
                a * self.al(),
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
            d
        }
    }
    fn squircle_at(&self, b: R) -> Result<ID2D1TransformedGeometry> {
        unsafe {
            self.fact.CreateTransformedGeometry(
                &self.squircle,
                &scale(b.w / 2., b.h / 2., b.cx(), b.cy()),
            )
        }
    }
    pub fn squircle(&self, b: R, top: C, bottom: C) {
        if let (Ok(s), Ok(g)) = (
            self.squircle_at(b),
            self.linear((b.x, b.y), (b.x + b.w * 0.25, b.y + b.h), &[(0., top), (1., bottom)]),
        ) {
            unsafe { self.dc.FillGeometry(&s, &g, None) }
        }
    }
    pub fn squircle_img(&self, b: &ID2D1Bitmap1, to: R, a: f32) {
        if let (Ok(s), Ok(p)) = (self.squircle_at(to), self.paint(b, to, true, a)) {
            unsafe { self.dc.FillGeometry(&s, &p, None) }
        }
    }
    pub fn squircle_line(&self, b: R, w: f32, top: C, bottom: C) {
        if let (Ok(s), Ok(g)) = (
            self.squircle_at(b),
            self.linear((b.x, b.y), (b.x, b.y + b.h), &[(0., top), (1., bottom)]),
        ) {
            unsafe { self.dc.DrawGeometry(&s, &g, w, None) }
        }
    }
    /// Матовое стекло: размытый фон + тон + световая кромка
    pub fn glass(&self, b: R, rad: f32, tint: C, edge: C) {
        let full = self.full();
        for (img, a) in &self.blur {
            unsafe {
                // фон закреплён за экраном, а не за панелью
                let s = img.GetSize();
                let k = (full.w / s.width).max(full.h / s.height);
                let cur = *self.tf.last().unwrap();
                let base = self.tf[0];
                let (zx, zy) = (cur.M11 / base.M11, cur.M22 / base.M22);
                let ox = (cur.M31 - base.M31) / base.M11;
                let oy = (cur.M32 - base.M32) / base.M22;
                let m = scale(
                    k / zx,
                    k / zy,
                    (full.cx() - s.width * k / 2. - ox) / zx,
                    (full.cy() - s.height * k / 2. - oy) / zy,
                );
                if let Ok(p) = self.dc.CreateBitmapBrush(
                    img,
                    Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                        extendModeX: D2D1_EXTEND_MODE_CLAMP,
                        extendModeY: D2D1_EXTEND_MODE_CLAMP,
                        interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
                    }),
                    Some(&D2D1_BRUSH_PROPERTIES {
                        opacity: a * self.al(),
                        transform: m,
                    }),
                ) {
                    self.dc.FillRoundedRectangle(&Self::rrect(b, rad), &p)
                }
            }
        }
        self.rect(b, rad, tint);
        self.grad_stroke(
            b.grow(-0.75),
            rad - 0.75,
            1.5,
            (b.x, b.y),
            (b.x + b.w * 0.15, b.y + b.h),
            &[(0., edge), (0.45, edge.a(0.28)), (1., edge.a(0.5))],
        );
    }
    /// Уменьшенная размытая копия картинки для фона и стекла
    pub fn blurred(&self, src: &ID2D1Bitmap1, sigma: f32) -> Result<ID2D1Bitmap1> {
        unsafe {
            let (w, h) = (480., 270.);
            let small = self.offscreen(w as u32, h as u32)?;
            let out = self.offscreen(w as u32, h as u32)?;
            let old = self.dc.GetTarget().ok();
            let mut tf = Matrix3x2::default();
            self.dc.GetTransform(&mut tf);
            let id = scale(1., 1., 0., 0.);
            let s = src.GetSize();
            let k = (w / s.width).max(h / s.height);
            let to = r((w - s.width * k) / 2., (h - s.height * k) / 2., s.width * k, s.height * k);
            self.dc.SetTarget(&small);
            self.dc.BeginDraw();
            self.dc.SetTransform(&id);
            self.dc.Clear(Some(&BLACK.f(1.)));
            self.dc.DrawBitmap(
                src,
                Some(&to.d2d()),
                1.,
                D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                None,
                None,
            );
            self.dc.EndDraw(None, None)?;
            let fx = self.dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            fx.SetInput(0, &small, true);
            fx.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &sigma.to_le_bytes(),
            )?;
            fx.SetValue(
                D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32,
                D2D1_PROPERTY_TYPE_ENUM,
                &D2D1_BORDER_MODE_HARD.0.to_le_bytes(),
            )?;
            self.dc.SetTarget(&out);
            self.dc.BeginDraw();
            self.dc.SetTransform(&id);
            self.dc.Clear(Some(&BLACK.f(1.)));
            self.dc.DrawImage(
                &fx.GetOutput()?,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            self.dc.EndDraw(None, None)?;
            match old {
                Some(t) => self.dc.SetTarget(&t),
                None => self.dc.SetTarget(None),
            }
            self.dc.SetTransform(&tf);
            Ok(out)
        }
    }

    // ---- текст ----
    fn format(&mut self, size: f32, weight: u32, icon: bool) -> Result<IDWriteTextFormat> {
        let key = ((size * 4.) as u32, weight, icon);
        if let Some(f) = self.fonts.get(&key) {
            return Ok(f.clone());
        }
        unsafe {
            let fam = if icon {
                self.icon_font.clone()
            } else {
                "Segoe UI Variable Display".into()
            };
            let f = self.dw.CreateTextFormat(
                &fam,
                None,
                DWRITE_FONT_WEIGHT(weight as i32),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("ru-ru"),
            )?;
            f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            self.fonts.insert(key, f.clone());
            Ok(f)
        }
    }
    fn layout(&mut self, s: &str, size: f32, weight: u32, maxw: f32, lines: u32) -> Option<(IDWriteTextLayout, f32, f32)> {
        let key = (s.to_owned(), (size * 4.) as u32, weight, maxw as u32, lines);
        if let Some(v) = self.texts.get(&key) {
            return Some(v.clone());
        }
        let f = self.format(size, weight, false).ok()?;
        unsafe {
            let t: Vec<u16> = s.encode_utf16().collect();
            let l = self
                .dw
                .CreateTextLayout(&t, &f, maxw, if lines > 1 { size * 1.36 * lines as f32 } else { size * 2. })
                .ok()?;
            if lines > 1 {
                l.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP).ok()?;
            }
            let sign = self.dw.CreateEllipsisTrimmingSign(&f).ok()?;
            l.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                },
                &sign,
            )
            .ok()?;
            let mut m = DWRITE_TEXT_METRICS::default();
            l.GetMetrics(&mut m).ok()?;
            let v = (l, m.widthIncludingTrailingWhitespace.min(maxw), m.height);
            self.texts.insert(key, v.clone());
            Some(v)
        }
    }
    pub fn width(&mut self, s: &str, size: f32, weight: u32) -> f32 {
        self.layout(s, size, weight, 4000., 1).map_or(0., |v| v.1)
    }
    /// y — вертикальный центр строки. Возвращает ширину.
    pub fn text(&mut self, s: &str, x: f32, y: f32, size: f32, weight: u32, c: C, maxw: f32, al: Al) -> f32 {
        if s.is_empty() || maxw < 4. {
            return 0.;
        }
        let Some((l, w, h)) = self.layout(s, size, weight, maxw, 1) else {
            return 0.;
        };
        let x = match al {
            Al::L => x,
            Al::M => x - w / 2.,
            Al::R => x - w,
        };
        unsafe {
            self.dc.DrawTextLayout(
                Vector2 { X: x, Y: y - h / 2. },
                &l,
                self.ink(c),
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT | D2D1_DRAW_TEXT_OPTIONS_NO_SNAP,
            )
        }
        w
    }
    /// Строка, растянутая по ширине в sx раз. Возвращает ширину.
    pub fn stretch(&mut self, s: &str, x: f32, y: f32, size: f32, weight: u32, sx: f32, c: C, al: Al) -> f32 {
        let Some((l, w, h)) = self.layout(s, size, weight, 4000., 1).filter(|_| !s.is_empty()) else {
            return 0.;
        };
        let w = w * sx;
        let x = match al {
            Al::L => x,
            Al::M => x - w / 2.,
            Al::R => x - w,
        };
        unsafe {
            self.dc.SetTransform(&mul(scale(sx, 1., x * (1. - sx), 0.), *self.tf.last().unwrap()));
            self.dc.DrawTextLayout(Vector2 { X: x, Y: y - h / 2. }, &l, self.ink(c), D2D1_DRAW_TEXT_OPTIONS_NO_SNAP);
            self.dc.SetTransform(self.tf.last().unwrap())
        }
        w
    }
    /// Многострочный текст, y — верх. Возвращает высоту.
    pub fn para(&mut self, s: &str, x: f32, y: f32, size: f32, weight: u32, c: C, maxw: f32, lines: u32) -> f32 {
        let Some((l, _, h)) = self.layout(s, size, weight, maxw, lines.max(2)) else {
            return 0.;
        };
        unsafe {
            self.dc.DrawTextLayout(
                Vector2 { X: x, Y: y },
                &l,
                self.ink(c),
                D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_NO_SNAP,
            )
        }
        h.min(size * 1.36 * lines as f32)
    }
    /// Символ системного иконочного шрифта Windows
    pub fn glyph(&mut self, ch: char, cx: f32, cy: f32, size: f32, c: C) {
        let Ok(f) = self.format(size, 400, true) else {
            return;
        };
        unsafe {
            let mut b = [0u16; 2];
            let t = ch.encode_utf16(&mut b);
            let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            self.dc.DrawText(
                t,
                &f,
                &r(cx - size, cy - size, size * 2., size * 2.).d2d(),
                self.ink(c),
                D2D1_DRAW_TEXT_OPTIONS_NO_SNAP,
                DWRITE_MEASURING_MODE_NATURAL,
            )
        }
    }
}
