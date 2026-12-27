//! Генерация промежуточных кадров по двум соседним картинкам и расписание их показа.
use crate::video::*;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;

struct Tex { tex: ID3D11Texture2D, rt: ID3D11RenderTargetView, srv: ID3D11ShaderResourceView, w: u32, h: u32 }
impl Tex {
    fn new(g: &Gpu, w: u32, h: u32, f: DXGI_FORMAT) -> Result<Tex> { unsafe {
        let tex = g.texture(w, h, f, D3D11_BIND_RENDER_TARGET | D3D11_BIND_SHADER_RESOURCE, false)?;
        let (mut rt, mut srv) = (None, None);
        g.dev.CreateRenderTargetView(&tex, None, Some(&mut rt))?;
        g.dev.CreateShaderResourceView(&tex, None, Some(&mut srv))?;
        Ok(Tex { tex, rt: rt.unwrap(), srv: srv.unwrap(), w, h })
    } }
}
impl Tex { fn out(&self) -> (&ID3D11RenderTargetView, u32, u32) { (&self.rt, self.w, self.h) } }
struct Slot { rgb: Tex, luma: Vec<Tex> }
const LEVELS: usize = 5;
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Consts { inv: [f32; 2], scale: f32, cost: f32, bad: [f32; 2], t: f32, coarse: i32, radius: i32, subpix: i32, rgb: i32, pad: i32, src: [f32; 2], pad2: [f32; 2] }
struct Set { size: (u32, u32), base: (u32, u32), slots: [Slot; 2], flow: Vec<[Tex; 2]>, fine: usize }
pub struct Gen { vs: ID3D11VertexShader, luma: ID3D11PixelShader, flow: ID3D11PixelShader, median: ID3D11PixelShader, warp: ID3D11PixelShader, copy: ID3D11PixelShader, /// Модель LSFG 4 из Lossless Scaling, если её выбрали.
    pub lsfg: Option<crate::lsfg::Lsfg>, cb: ID3D11Buffer, smp: ID3D11SamplerState, set: Option<Set>, new: usize, have: u32, /// Кадры редкие (30 к/с): предметы уходят дальше, ищем шире.
    pub wide: bool, pub clock: Clock }
impl Gen {
    pub fn new(g: &Gpu) -> Result<Gen> { unsafe {
        let src = include_str!("gen.hlsl");
        let v = shader(src, s!("vs"), s!("vs_5_0"))?;
        let mut vs = None;
        g.dev.CreateVertexShader(bytes(&v), None, Some(&mut vs))?;
        let ps = |n: PCSTR| -> Result<ID3D11PixelShader> { let b = shader(src, n, s!("ps_5_0"))?; let mut p = None; g.dev.CreatePixelShader(bytes(&b), None, Some(&mut p))?; Ok(p.unwrap()) };
        let (mut cb, mut smp) = (None, None);
        g.dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: 64, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
        g.dev.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut smp))?;
        Ok(Gen { vs: vs.unwrap(), luma: ps(s!("luma"))?, flow: ps(s!("flow"))?, median: ps(s!("median"))?, warp: ps(s!("warp"))?, copy: ps(s!("copy"))?, lsfg: None, cb: cb.unwrap(), smp: smp.unwrap(), set: None, new: 0, have: 0, wide: false, clock: Clock::new(g)? })
    } }
    pub fn reset(&mut self) { self.have = 0; if let Some(l) = &mut self.lsfg { l.reset() } }
    fn pass(&self, g: &Gpu, ps: &ID3D11PixelShader, from: [Option<&Tex>; 3], to: (&ID3D11RenderTargetView, u32, u32), c: Consts) { self.pass_from(g, ps, from.map(|t| t.map(|t| t.srv.clone())), to, c) }
    fn pass_from(&self, g: &Gpu, ps: &ID3D11PixelShader, from: [Option<ID3D11ShaderResourceView>; 3], to: (&ID3D11RenderTargetView, u32, u32), mut c: Consts) { unsafe {
        c.inv = [1.0 / to.1 as f32, 1.0 / to.2 as f32];
        g.ctx.UpdateSubresource(&self.cb, 0, None, &c as *const _ as _, 0, 0);
        g.ctx.PSSetShaderResources(0, Some(&[None, None, None]));
        g.ctx.OMSetRenderTargets(Some(&[Some(to.0.clone())]), None);
        g.ctx.PSSetShaderResources(0, Some(&from));
        g.ctx.PSSetShader(ps, None);
        g.ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: to.1 as f32, Height: to.2 as f32, MaxDepth: 1.0, ..Default::default() }]));
        g.ctx.Draw(3, 0);
    } }
    fn ready(&self, g: &Gpu) { unsafe {
        g.ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        g.ctx.IASetInputLayout(None);
        g.ctx.VSSetShader(&self.vs, None);
        g.ctx.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
        g.ctx.PSSetSamplers(0, Some(&[Some(self.smp.clone())]));
        g.ctx.RSSetState(None);
        g.ctx.OMSetBlendState(None, None, u32::MAX);
    } }
    fn done(&self, g: &Gpu) { unsafe { g.ctx.PSSetShaderResources(0, Some(&[None, None, None])); g.ctx.OMSetRenderTargets(None, None) } }
    /// Новый настоящий кадр: `draw` рисует его уже увеличенным (дорогое улучшение нужно лишь раз на настоящий кадр), затем ищется движение от прошлого к нему.
    pub fn push(&mut self, g: &Gpu, size: (u32, u32), draw: impl FnOnce(&ID3D11Texture2D) -> Result<()>) -> Result<()> {
        if self.set.as_ref().is_none_or(|s| s.size != size) {
            // движение ищется по копии не крупнее 1920: на большом экране точнее не станет, а видеокарту нагрузит
            let k = (1920.0 / size.0 as f32).min(1.0);
            let base = (((size.0 as f32 * k) as u32).max(64), ((size.1 as f32 * k) as u32).max(64));
            let dim = |l: usize| ((base.0 >> (l + 1)).max(1), (base.1 >> (l + 1)).max(1));
            let slot = || -> Result<Slot> { Ok(Slot { rgb: Tex::new(g, size.0, size.1, DXGI_FORMAT_B8G8R8A8_UNORM)?, luma: (0..LEVELS).map(|l| Tex::new(g, dim(l).0, dim(l).1, DXGI_FORMAT_R16_FLOAT)).collect::<Result<_>>()? }) };
            let flow = (0..LEVELS).map(|l| Ok([Tex::new(g, dim(l).0, dim(l).1, DXGI_FORMAT_R16G16B16A16_FLOAT)?, Tex::new(g, dim(l).0, dim(l).1, DXGI_FORMAT_R16G16B16A16_FLOAT)?])).collect::<Result<_>>()?;
            self.set = Some(Set { size, base, slots: [slot()?, slot()?], flow, fine: if base.0 > 1280 { 1 } else { 0 } });
            self.have = 0;
        }
        self.new ^= 1;
        self.have = (self.have + 1).min(2);
        let s = self.set.as_ref().unwrap();
        let b = &s.slots[self.new];
        unsafe { g.ctx.ClearRenderTargetView(&b.rgb.rt, &[0.0, 0.0, 0.0, 1.0]) }
        draw(&b.rgb.tex)?;
        let timed = self.clock.begin(g);
        if let Some(m) = &mut self.lsfg {
            let r = m.push(g, size, &b.rgb.srv);
            if timed { self.clock.end(g) }
            return r;
        }
        self.ready(g);
        for l in 0..LEVELS { self.pass(g, &self.luma, [Some(if l == 0 { &b.rgb } else { &b.luma[l - 1] }), None, None], b.luma[l].out(), Consts { rgb: (l == 0) as i32, ..Default::default() }) }
        if self.have == 2 {
            let a = &s.slots[self.new ^ 1];
            let mut coarse: Option<&Tex> = None;
            for l in (s.fine..LEVELS).rev() {
                let passes = if l <= 2 && l > s.fine { 2 } else { 1 };
                for _ in 0..passes {
                    let c = Consts { scale: (1 << (l + 1)) as f32, cost: 0.00012, coarse: coarse.is_some() as i32, radius: if coarse.is_none() { if self.wide { 7 } else { 4 } } else if l == s.fine { 1 } else { 2 }, subpix: (l == s.fine) as i32, ..Default::default() };
                    self.pass(g, &self.flow, [Some(&a.luma[l]), Some(&b.luma[l]), coarse], s.flow[l][0].out(), c);
                    self.pass(g, &self.median, [Some(&s.flow[l][0]), None, None], s.flow[l][1].out(), c);
                    coarse = Some(&s.flow[l][1]);
                }
            }
        }
        self.done(g);
        if timed { self.clock.end(g) }
        Ok(())
    }
    /// Есть что показывать на экране такого размера.
    pub fn has(&self, size: (u32, u32)) -> bool { self.have > 0 && self.set.as_ref().is_some_and(|s| s.size == size) }
    /// Кадр на доле пути t от прошлого (0) к новому (1).
    pub fn make(&mut self, g: &Gpu, t: f32, to: &ID3D11RenderTargetView) {
        let Some(s) = &self.set else { return };
        let b = &s.slots[self.new];
        let (a, t) = if self.have < 2 { (b, 1.0) } else { (&s.slots[self.new ^ 1], t.clamp(0.0, 1.0)) };
        if let Some(m) = &self.lsfg {
            // настоящий кадр показываем как есть
            let made = if t < 0.999 { m.make(g, t).cloned() } else { None };
            self.ready(g);
            self.pass_from(g, &self.copy, [Some(made.unwrap_or(b.rgb.srv.clone())), None, None], (to, s.size.0, s.size.1), Consts::default());
            self.done(g);
            return;
        }
        self.ready(g);
        self.pass(g, &self.warp, [Some(&a.rgb), Some(&b.rgb), Some(&s.flow[s.fine][1])], (to, s.size.0, s.size.1), Consts { t, bad: [0.035, 0.10], src: [1.0 / s.base.0 as f32, 1.0 / s.base.1 as f32], ..Default::default() });
        self.done(g);
    }
}

/// Узнаёт повторы. Игра в 30 к/с приходит с консоли как 60: каждая картинка дважды, причём вторая заново сжата и чуть отличается.
pub struct Same { small: ID3D11Texture2D, read: ID3D11Texture2D, old: Vec<u8>, stamp: u64, last: f32 }
const TINY: (u32, u32) = (320, 184);
impl Same {
    pub fn new(g: &Gpu) -> Result<Same> {
        Ok(Same { small: g.texture(TINY.0, TINY.1, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET, false)?, read: g.texture(TINY.0, TINY.1, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_FLAG(0), true)?, old: vec![], stamp: 0, last: 255.0 })
    }
    /// Насколько картинка изменилась с прошлой: самый изменившийся кусочек 8×8, в ступенях яркости.
    pub fn moved(&mut self, g: &Gpu, sc: &mut Scaler, p: &Picture) -> Result<f32> { unsafe {
        if self.stamp == p.stamp { return Ok(self.last) }
        self.stamp = p.stamp;
        sc.tiny(g, p, &self.small, TINY.0, TINY.1)?;
        g.ctx.CopyResource(&self.read, &self.small);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        g.ctx.Map(&self.read, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
        let (w, h) = (TINY.0 as usize, TINY.1 as usize);
        let mut now = Vec::with_capacity(w * h);
        for y in 0..h {
            let row = std::slice::from_raw_parts((m.pData as *const u8).add(y * m.RowPitch as usize), w * 4);
            now.extend(row.chunks_exact(4).map(|c| ((c[0] as u32 * 29 + c[1] as u32 * 150 + c[2] as u32 * 77) >> 8) as u8));
        }
        g.ctx.Unmap(&self.read, 0);
        self.last = if self.old.len() == now.len() { spread(&self.old, &now, w) } else { 255.0 };
        self.old = now;
        Ok(self.last)
    } }
}
/// Разница двух картинок: 98-й процентиль средней разницы по кусочкам 8×8.
fn spread(a: &[u8], b: &[u8], w: usize) -> f32 {
    let mut v: Vec<u32> = vec![];
    for y in (0..a.len() / w).step_by(8) { for x in (0..w).step_by(8) {
        v.push((0..8).map(|j| { let i = (y + j) * w + x; a[i..i + 8].iter().zip(&b[i..i + 8]).map(|(p, q)| p.abs_diff(*q) as u32).sum::<u32>() }).sum())
    } }
    v.sort_unstable();
    v[v.len() * 98 / 100] as f32 / 64.0
}

/// По цепочке различий решает, идёт ли игра в 30 к/с, и какие кадры — повторы.
#[derive(Default)]
pub struct Cadence { past: Vec<f32>, pub half: bool, /// Различие у прошлого кадра.
    level: f32, fresh: bool, odd: Vec<u32>, n: u32, /// Сколько пар ждать дольше обычного: растёт, если решение не продержалось.
    wary: u32 }
impl Cadence {
    /// Пришёл кадр, отличающийся от прошлого на v. true — это повтор, его не показываем.
    pub fn repeat(&mut self, v: f32) -> bool {
        self.n = self.n.wrapping_add(1);
        self.past.push(v);
        // меню консоли и медленные сцены похожи на 30 к/с лишь мгновение: решаем не раньше чем через 0,7 с
        let len = 40 << self.wary;
        while self.past.len() > len { self.past.remove(0); }
        if !self.half {
            // двадцать пар подряд «новый, повтор»; сам пришедший кадр должен быть повтором
            let p = &self.past;
            self.half = p.len() == len && (0..len / 2).all(|i| { let (new, old) = (p[i * 2], p[i * 2 + 1]); new > 0.35 && old < new * 0.55 && (i == len / 2 - 1 || old < p[i * 2 + 2] * 0.55) });
            if !self.half { return false }
            self.level = v;
            self.fresh = false; self.odd.clear(); self.n = 0;
            return true;
        }
        // сравниваем с прошлым кадром: после нового ждём намного меньшее различие, после повтора — намного большее
        let new = v > (self.level * if self.fresh { 0.6 } else { 1.8 }).max(0.25);
        self.level = v;
        if new {
            // два новых кадра подряд: раз-другой — потеря в сети, четыре — игра уже идёт в 60
            if self.fresh { let n = self.n; self.odd.retain(|o| n.wrapping_sub(*o) < 16); self.odd.push(n); if self.odd.len() > 3 { *self = Cadence { wary: if n > 1200 { 0 } else { (self.wary + 1).min(3) }, ..Cadence::default() } } else { self.fresh = true } return false }
        }
        self.fresh = new;
        !new
    }
}
#[test]
fn finds_thirty() {
    let noise = |i: usize| (i * 7919 % 13) as f32 / 13.0;
    let run = |c: &mut Cadence, f: &dyn Fn(usize) -> f32, n: usize| (0..n).filter(|i| c.repeat(f(*i))).count();
    // настоящие 60: ни одного выброшенного кадра, даже при неровном движении
    let mut c = Cadence::default();
    assert_eq!((run(&mut c, &|i| 8.0 + 6.0 * noise(i), 600), c.half), (0, false));
    // неподвижная картинка: тоже ничего не решаем
    assert_eq!((run(&mut c, &|i| 0.1 * noise(i), 200), c.half), (0, false));
    // 30: быстро узнаём и дальше выбрасываем ровно половину
    let half = |i: usize| if i % 2 == 0 { 1.4 + 9.0 * noise(i) } else { 0.1 + 0.3 * noise(i) };
    assert!(run(&mut c, &half, 80) >= 19 && c.half);
    assert_eq!(run(&mut c, &half, 600), 300);
    // один кадр пропал в сети: режим остаётся
    assert!(!c.repeat(5.0) && !c.repeat(5.0) && c.repeat(0.2) && c.half);
    // игра вернулась к 60: выходим за несколько кадров
    let lost = run(&mut c, &|i| 8.0 + 3.0 * noise(i), 30);
    assert!(!c.half && lost <= 1, "{lost}");
    // короткие чередования, как в меню консоли, режим не дёргают
    let mut c = Cadence::default();
    let mix = |i: usize| if i % 40 < 26 { half(i) } else { 5.0 + noise(i) };
    assert_eq!((run(&mut c, &mix, 1200), c.half), (0, false));
    // решение не продержалось — в следующий раз ждём вдвое дольше
    run(&mut c, &half, 80); assert!(c.half);
    run(&mut c, &|i| 8.0 + 3.0 * noise(i), 30); assert!(!c.half);
    run(&mut c, &half, 70); assert!(!c.half);
    run(&mut c, &half, 40); assert!(c.half);
}
/// Когда какой кадр показать. Настоящие кадры приходят неровно, показ должен быть ровным.
pub struct Pace { pub period: f64, base: Option<Instant>, now: Option<Instant>, next: u32, last: Option<Instant> }
impl Pace {
    pub fn new() -> Pace { Pace { period: 1.0 / 60.0, base: None, now: None, next: 0, last: None } }
    /// Игра сменила частоту: начинаем счёт заново.
    pub fn rate(&mut self, fps: f64) { *self = Pace { period: 1.0 / fps, ..Pace::new() } }
    pub fn arrive(&mut self, now: Instant) {
        if let Some(l) = self.last {
            let d = now.duration_since(l).as_secs_f64();
            if d > 0.1 { self.base = None } else { self.period += (d.clamp(self.period * 0.5, self.period * 2.0) - self.period) * 0.03 }
        }
        self.last = Some(now);
        let p = Duration::from_secs_f64(self.period);
        self.base = Some(match self.base {
            None => now,
            Some(b) => {
                let want = b + p;
                if want < now { if now - want > p { now } else { want + (now - want).mul_f64(0.5) } }  // опоздал: сдвигаем показ не рывком
                else if want - now > p { now } else { want - (want - now).mul_f64(0.04) }                 // понемногу убираем лишний запас
            }
        });
        self.next = 1;
    }
    /// Режим «во столько-то раз»: что показать сейчас и сколько ждать следующего.
    pub fn times(&mut self, n: u32, now: Instant) -> (Option<f32>, Duration) {
        let Some(b) = self.base else { return (None, Duration::from_millis(8)) };
        if self.next > n { return (None, Duration::from_millis(8)) }
        let at = |i: u32| b + Duration::from_secs_f64(self.period * (i - 1) as f64 / n as f64);
        if now < at(self.next) { return (None, at(self.next) - now) }
        // сильно опоздавшие промежуточные кадры пропускаем, а чуть опоздавший лучше показать: дырка заметнее
        let slack = Duration::from_secs_f64(self.period / n as f64 * 0.6);
        while self.next < n && now >= at(self.next + 1) + slack { self.next += 1 }
        let t = self.next as f32 / n as f32;
        self.next += 1;
        (Some(t), Duration::ZERO)
    }
    /// Режим «под монитор»: пора ли переходить к новому кадру. Переход раньше срока дал бы рывок вперёд.
    pub fn turn(&mut self, now: Instant) -> bool {
        if self.next == 1 && self.base.is_some_and(|b| now >= b) { self.now = self.base; self.next = 2; return true }
        false
    }
    /// Доля пути для показа в момент now. None — свежее показывать нечего.
    pub fn free(&mut self, now: Instant) -> Option<f32> {
        let t = (now.saturating_duration_since(self.now?).as_secs_f64() / self.period) as f32;
        if t >= 1.0 { if self.next == 3 { return None } if self.next == 2 { self.next = 3 } return Some(1.0) }
        Some(t)
    }
}
#[test]
fn even_pace() {
    // кадры приходят с разбросом ±2 мс, показ x2 должен идти каждые ~8,3 мс
    let t0 = Instant::now();
    let mut p = Pace::new();
    let (mut arr, mut k, mut shown) = (vec![], 0usize, vec![]);
    for i in 0..600u64 { arr.push(t0 + Duration::from_micros(i * 16667 + (i * 7919 % 41) * 100)) }
    for us in (0..10_000_000u64).step_by(200) {
        let now = t0 + Duration::from_micros(us);
        while k < arr.len() && arr[k] <= now { p.arrive(arr[k]); k += 1 }
        if let (Some(t), _) = p.times(2, now) { shown.push((us as f64 / 1000.0, t)) }
    }
    let s = &shown[200..shown.len() - 10];
    let gaps: Vec<f64> = s.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let bad = gaps.iter().filter(|g| !(6.0..11.0).contains(*g)).count();
    println!("показов {} за 10 с, неровных {bad}", shown.len());
    assert!(shown.len() > 1170 && bad < gaps.len() / 40);
}
#[test]
fn even_under_monitor() {
    // 60 кадров на мониторе 143 Гц с дрожанием сети до 2 мс: предмет должен двигаться ровно, без шагов назад
    let t0 = Instant::now();
    let mut p = Pace::new();
    let step = 1.0 / 143.0;
    let at = |k: u64| t0 + Duration::from_micros(k * 16667 + (k * 7919 % 21) * 100);
    let (mut k, mut pair, mut pos, mut bad, mut back, mut all, mut late) = (0u64, 0u64, 0.0f64, 0, 0, 0, 0.0f64);
    for i in 0..1430u64 {
        let now = t0 + Duration::from_secs_f64(i as f64 * step);
        while at(k) <= now { p.arrive(at(k)); k += 1 }
        if p.turn(now) { pair = k }
        if let Some(t) = p.free(now) {
            let x = pair as f64 - 1.0 + t as f64;
            if i > 200 { all += 1; let d = (x - pos) * 143.0 / 60.0; if d < -0.02 { back += 1 } if !(0.7..1.35).contains(&d) { bad += 1 } late = late.max(i as f64 * step * 60.0 - (x - 1.0)) }
            pos = x;
        }
    }
    println!("показов {all}, неровных {bad}, назад {back}, наибольшее отставание {late:.2} кадра");
    assert!(all > 1200 && back == 0 && bad < all / 40 && late < 1.4);
}

#[test]
fn even_at_thirty() {
    // игра в 30 к/с с дрожанием сети ±2 мс, просят 180 к/с: шесть показов на каждый настоящий кадр, ровно
    let t0 = Instant::now();
    let mut p = Pace::new();
    p.rate(30.0);
    let arr: Vec<_> = (0..300u64).map(|i| t0 + Duration::from_micros(i * 33333 + (i * 7919 % 41) * 100)).collect();
    let (mut k, mut shown) = (0usize, vec![]);
    for us in (0..10_000_000u64).step_by(200) {
        let now = t0 + Duration::from_micros(us);
        while k < arr.len() && arr[k] <= now { p.arrive(arr[k]); k += 1 }
        if let (Some(_), _) = p.times(6, now) { shown.push(us as f64 / 1000.0) }
    }
    let gaps: Vec<f64> = shown.windows(2).skip(300).map(|w| w[1] - w[0]).collect();
    let bad = gaps.iter().filter(|g| !(3.0..8.5).contains(*g)).count();
    println!("показов {} за 10 с, неровных {bad}", shown.len());
    assert!(shown.len() > 1750 && bad < gaps.len() / 40);
}
