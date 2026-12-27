//! LSFG 4 — способ строить промежуточные кадры из программы Lossless Scaling.
//! Порядок проходов взят из LSFG4-VK (AreChen, GPL-3.0-only) и перенесён с Vulkan на Direct3D 11.
//! Сама модель принадлежит автору Lossless Scaling и с программой не идёт: она читается как данные из купленной человеком копии
//! (файл Lossless.dll не запускается и никуда не копируется). Нет копии или другая версия — остаётся наш способ.
use crate::video::Gpu;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Registry::*;

const SOURCE: usize = usize::MAX;
const OUTPUT: usize = usize::MAX - 1;
const SUM: &str = "3514a3db9af6e18275760fe150423f190913782445cc13e6cbba9498de359805";

/// Папки библиотек Steam и Lossless.dll в одной из них.
pub fn find() -> Option<PathBuf> {
    if cfg!(feature = "mock") && std::env::var_os("NO_LSFG").is_some() { return None }
    let mut b = [0u16; 520];
    let mut n = 1040u32;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Valve\Steam"), w!("SteamPath"), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr().cast()), Some(&mut n)).ok().ok()? }
    let root = PathBuf::from(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]));
    let mut all = vec![root.clone()];
    if let Ok(t) = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")) { all.extend(folders(&t)) }
    all.into_iter().map(|p| p.join(r"steamapps\common\Lossless Scaling\Lossless.dll")).find(|p| p.is_file())
}
fn folders(t: &str) -> Vec<PathBuf> {
    t.lines().filter_map(|l| { let mut p = l.split('"').skip(1).step_by(2); (p.next()? == "path").then(|| p.next().map(|v| PathBuf::from(v.replace(r"\\", r"\"))))? }).collect()
}
/// 32 программы модели. Файл открывается только как данные, его код не выполняется.
fn read(p: &std::path::Path) -> std::result::Result<Vec<Vec<u8>>, String> { unsafe {
    let w: Vec<u16> = p.as_os_str().encode_wide().chain([0]).collect();
    let m = LoadLibraryExW(PCWSTR(w.as_ptr()), None, LOAD_LIBRARY_AS_DATAFILE_EXCLUSIVE | LOAD_LIBRARY_AS_IMAGE_RESOURCE).map_err(|_| "Lossless.dll не читается")?;
    let mut all = vec![];
    for id in 401..=432usize {
        let r = FindResourceExW(Some(m), PCWSTR(10 as _), PCWSTR(id as _), 1033);
        if r.is_invalid() { break }
        let (n, Ok(h)) = (SizeofResource(Some(m), r) as usize, LoadResource(Some(m), r)) else { break };
        let d = LockResource(h) as *const u8;
        if d.is_null() || !(32..=1 << 20).contains(&n) { break }
        all.push(std::slice::from_raw_parts(d, n).to_vec());
    }
    let _ = FreeLibrary(m);
    if all.len() != 32 { return Err("в этой версии Lossless Scaling нет LSFG 4".into()) }
    let mut sum = vec![];
    for d in &all { sum.extend_from_slice(&(d.len() as u32).to_le_bytes()); sum.extend_from_slice(d) }
    if crate::crypt::hex(&crate::crypt::sha256(&sum)) != SUM { return Err("версия LSFG в Lossless Scaling изменилась, её я ещё не знаю".into()) }
    Ok(all)
} }

type Size = (u32, u32);
fn part(s: Size, x: u32, y: u32) -> Size { (s.0.div_ceil(x), s.1.div_ceil(y)) }
fn half(s: Size) -> Size { part(s, 2, 2) }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Color, Two, One, Byte }
#[derive(Clone, Debug)]
struct Pass { id: usize, groups: Size, from: Vec<usize>, to: Vec<usize> }
#[derive(Default)]
struct Level { raw: usize, features: [Vec<usize>; 2], scratch: Vec<usize>, mv: Vec<usize>, fine: Vec<usize>, a: Vec<usize>, b: Vec<usize> }
/// Какие картинки нужны модели и в каком порядке идут проходы.
struct Plan { screen: Size, flow: Size, images: Vec<(Size, Kind)>, levels: usize, pyr: Vec<Level>, originals: [usize; 2], heads: [Vec<usize>; 2], mask: Vec<usize>, mixed: Vec<usize> }
impl Plan {
    fn new(screen: Size, scale: f32) -> Option<Plan> {
        let flow = ((screen.0 as f32 * scale).round() as u32, (screen.1 as f32 * scale).round() as u32);
        if screen.0.max(screen.1) > 4096 || flow.0.min(flow.1) < 128 { return None }
        let mut levels = 3;
        while levels < 10 && flow.0.min(flow.1) > 1 << (levels + 2) { levels += 1 }
        let mut p = Plan { screen, flow, images: vec![], levels, pyr: vec![], originals: [0; 2], heads: [vec![], vec![]], mask: vec![], mixed: vec![] };
        p.originals = [p.image(screen, Kind::Color), p.image(screen, Kind::Color)];
        let h = half(flow);
        p.heads = [p.group(2, h, Kind::Color), p.group(2, h, Kind::Color)];
        p.mask = vec![p.image(h, Kind::Byte), p.image(h, Kind::One)];
        p.mixed = p.group(2, half(h), Kind::One);
        let mut s = flow;
        for i in 0..levels {
            let q = half(half(s));
            let l = Level { raw: p.image(s, Kind::Color), features: [p.group(4, q, Kind::Color), p.group(4, q, Kind::Color)], scratch: vec![], mv: p.group(2, q, Kind::Two),
                fine: if i < 3 { p.group(2, q, Kind::Two) } else { vec![] }, a: p.group(2, q, Kind::One), b: p.group(2, q, Kind::One) };
            p.pyr.push(l);
            s = half(s);
        }
        s = h;
        for i in 0..levels + 2 {
            if i >= levels { p.pyr.push(Level::default()) }
            p.pyr[i].scratch = p.group(if i == 0 { 4 } else { 8 }, s, Kind::Color);
            s = half(s);
        }
        Some(p)
    }
    fn image(&mut self, s: Size, k: Kind) -> usize { self.images.push((s, k)); self.images.len() - 1 }
    fn group(&mut self, n: usize, s: Size, k: Kind) -> Vec<usize> { (0..n).map(|_| self.image(s, k)).collect() }
    /// Проходы для нового кадра в ячейке cur: подготовка, поиск движения, сборка кадра.
    fn build(&self, cur: usize) -> (Vec<Pass>, Vec<Pass>, Pass) {
        let prev = 1 - cur;
        let step = |id: usize, from: Vec<usize>, to: Vec<usize>| {
            let e = if to[0] == OUTPUT { self.screen } else { self.images[to[0]].0 };
            let groups = match id { 401 | 403 => part(self.screen, 64, 64), 402 => part(self.flow, 512, 512), 404 => part(self.screen, 16, 16), 416..=421 | 427..=431 => part(e, 8, 8), _ => part(e, 8, 4) };
            Pass { id, groups, from, to }
        };
        let tmp = |i: usize, n: usize, at: usize| self.pyr[i].scratch[at..at + n].to_vec();
        let join = |a: &[usize], b: &[usize]| [a, b].concat();
        let mut o = vec![];
        let raw: Vec<usize> = self.pyr[..self.levels].iter().map(|l| l.raw).collect();
        o.push(step(401, vec![SOURCE], join(&[self.originals[cur]], &raw[..self.levels.min(7)])));
        if self.levels > 7 { o.push(step(402, vec![raw[6]], raw[7..].to_vec())) }
        for i in (0..self.levels).rev() {
            let l = &self.pyr[i];
            let head = if i > 0 { tmp(i, 2, 4) } else { self.heads[cur].clone() };
            o.push(step(416, vec![l.raw], tmp(i, 2, 0)));
            o.push(step(417, tmp(i, 2, 0), tmp(i, 2, 2)));
            o.push(step(418, tmp(i, 4, 0), head.clone()));
            o.push(step(419, head.clone(), tmp(i + 1, 4, 0)));
            o.push(step(420, join(&head, &tmp(i + 1, 4, 0)), tmp(i + 1, 4, 4)));
            o.push(step(421, tmp(i + 1, 4, 4), l.features[cur].clone()));
        }
        let ready = std::mem::take(&mut o);
        o.push(step(427, join(&self.heads[prev], &self.heads[cur]), tmp(0, 2, 0)));
        o.push(step(428, join(&tmp(0, 2, 0), &self.mask[1..]), tmp(1, 2, 2)));
        o.push(step(429, tmp(1, 2, 2), tmp(1, 2, 0)));
        o.push(step(430, tmp(1, 2, 0), tmp(1, 2, 2)));
        o.push(step(431, tmp(1, 2, 2), self.mask.clone()));
        for i in (0..self.levels).rev() {
            let (l, coarse) = (&self.pyr[i], &self.pyr[i + 1]);
            let (a, b) = (i + 1, i + 2);
            let pair = |d: usize| join(&l.features[prev ^ d], &l.features[cur ^ d]);
            for d in 0..2 {
                let prior: &[usize] = if i + 1 < self.levels { &coarse.mv[d..=d] } else { &[] };
                o.push(step(405, join(&pair(d), prior), tmp(a, 3, 0)));
                o.push(step(406, tmp(a, 3, 0), tmp(b, 4, 0)));
                o.push(step(407, tmp(b, 4, 0), tmp(b, 4, 4)));
                o.push(step(408, tmp(b, 4, 4), tmp(b, 4, 0)));
                o.push(step(409, tmp(b, 4, 0), tmp(b, 4, 4)));
                o.push(step(432, tmp(b, 4, 4), tmp(a, 4, 0)));
                o.push(step(410, join(&tmp(a, 4, 0), prior), vec![l.mv[d]]));
            }
            if i < 3 { for d in 0..2 {
                let prior: &[usize] = if i < 2 { &coarse.fine[d..=d] } else { &[] };
                o.push(step(411, join(&pair(d), prior), tmp(a, 4, 0)));
                o.push(step(412, tmp(a, 4, 0), tmp(b, 4, 0)));
                o.push(step(413, tmp(b, 4, 0), tmp(b, 4, 4)));
                o.push(step(414, tmp(b, 4, 4), tmp(b, 4, 0)));
                o.push(step(432, tmp(b, 4, 0), tmp(a, 4, 0)));
                o.push(step(415, join(&tmp(a, 4, 0), prior), vec![l.fine[d]]));
            } }
            for d in 0..2 {
                let mut from = pair(d);
                from.push(l.mv[d]);
                if i < 3 { from.push(l.fine[d]) }
                o.push(step(422, from, tmp(a, 2, 0)));
                o.push(step(423, tmp(a, 2, 0), tmp(b, 2, 0)));
                o.push(step(424, tmp(b, 2, 0), tmp(b, 2, 2)));
                o.push(step(425, tmp(b, 2, 2), tmp(b, 2, 0)));
                o.push(step(432, tmp(b, 2, 0), tmp(a, 2, 0)));
                let mut u = tmp(a, 2, 0);
                if i + 1 < self.levels { u.extend([coarse.a[d], coarse.b[d]]) }
                o.push(step(426, u, vec![l.a[d], l.b[d]]));
            }
        }
        let l = &self.pyr[0];
        o.push(step(403, join(&l.fine, &l.b), self.mixed.clone()));
        let from = [&[self.originals[prev], self.originals[cur]][..], &l.mv, &l.fine, &l.a, &l.b, &self.mixed, &self.mask[..1]].concat();
        (ready, o, step(404, from, vec![OUTPUT]))
    }
}

struct Pic { srv: Option<ID3D11ShaderResourceView>, uav: Option<ID3D11UnorderedAccessView> }
impl Pic {
    fn new(g: &Gpu, s: Size, k: Kind) -> Result<Pic> { unsafe {
        let f = match k { Kind::Color => DXGI_FORMAT_R8G8B8A8_UNORM, Kind::Two => DXGI_FORMAT_R16G16_FLOAT, Kind::One => DXGI_FORMAT_R16_FLOAT, Kind::Byte => DXGI_FORMAT_R8_UNORM };
        let t = g.texture(s.0, s.1, f, D3D11_BIND_UNORDERED_ACCESS | D3D11_BIND_SHADER_RESOURCE, false)?;
        let mut p = Pic { srv: None, uav: None };
        g.dev.CreateShaderResourceView(&t, None, Some(&mut p.srv))?;
        g.dev.CreateUnorderedAccessView(&t, None, Some(&mut p.uav))?;
        Ok(p)
    } }
}
struct Room { size: Size, pics: Vec<Pic>, out: Pic, steps: [(Vec<Pass>, Vec<Pass>, Pass); 2] }
pub struct Lsfg { code: Vec<ID3D11ComputeShader>, cb: ID3D11Buffer, smp: [Option<ID3D11SamplerState>; 2], room: Option<Room>, cur: usize, have: u32 }
impl Lsfg {
    pub fn new(g: &Gpu) -> std::result::Result<Lsfg, String> { unsafe {
        let p = find().ok_or("Lossless Scaling не найдена в Steam")?;
        let bad = |e: Error| format!("видеокарта не приняла модель: {}", e.message());
        let code = read(&p)?.iter().map(|d| { let mut c = None; g.dev.CreateComputeShader(d, None, Some(&mut c))?; Ok(c.unwrap()) }).collect::<Result<Vec<_>>>().map_err(bad)?;
        let mut cb = None;
        g.dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: 32, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb)).map_err(bad)?;
        let mut smp = [None, None];
        for (s, m) in smp.iter_mut().zip([D3D11_TEXTURE_ADDRESS_BORDER, D3D11_TEXTURE_ADDRESS_CLAMP]) {
            g.dev.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: m, AddressV: m, AddressW: m, MaxLOD: f32::MAX, ..Default::default() }, Some(s)).map_err(bad)?;
        }
        Ok(Lsfg { code, cb: cb.unwrap(), smp, room: None, cur: 0, have: 0 })
    } }
    pub fn reset(&mut self) { self.have = 0 }
    /// Какую долю размера экрана смотреть при поиске движения: как советует сама программа, около 1080 строк.
    fn scale(s: Size) -> f32 { (1080.0 / s.1 as f32).clamp(0.25, 1.0) }
    fn set(&self, g: &Gpu, size: Size, t: f32) { unsafe {
        let c: [u32; 8] = [0, 0, 0, 0, (1.0 / Lsfg::scale(size)).to_bits(), t.to_bits(), 0, 0];
        g.ctx.UpdateSubresource(&self.cb, 0, None, c.as_ptr() as _, 0, 0);
        g.ctx.CSSetConstantBuffers(0, Some(&[Some(self.cb.clone())]));
        g.ctx.CSSetSamplers(0, Some(&self.smp));
    } }
    fn run(&self, g: &Gpu, r: &Room, p: &Pass, source: Option<&ID3D11ShaderResourceView>) { unsafe {
        let none: [Option<ID3D11UnorderedAccessView>; 8] = Default::default();
        let mut srv: [Option<ID3D11ShaderResourceView>; 13] = Default::default();
        let mut uav = none.clone();
        for (s, i) in srv.iter_mut().zip(&p.from) { *s = if *i == SOURCE { source.cloned() } else { r.pics[*i].srv.clone() } }
        for (u, i) in uav.iter_mut().zip(&p.to) { *u = if *i == OUTPUT { r.out.uav.clone() } else { r.pics[*i].uav.clone() } }
        g.ctx.CSSetUnorderedAccessViews(0, 8, Some(none.as_ptr()), None);
        g.ctx.CSSetShaderResources(0, Some(&srv));
        g.ctx.CSSetUnorderedAccessViews(0, 8, Some(uav.as_ptr()), None);
        g.ctx.CSSetShader(&self.code[p.id - 401], None);
        g.ctx.Dispatch(p.groups.0, p.groups.1, 1);
    } }
    fn free(&self, g: &Gpu) { unsafe {
        let none: [Option<ID3D11UnorderedAccessView>; 8] = Default::default();
        let srv: [Option<ID3D11ShaderResourceView>; 13] = Default::default();
        g.ctx.CSSetUnorderedAccessViews(0, 8, Some(none.as_ptr()), None);
        g.ctx.CSSetShaderResources(0, Some(&srv));
    } }
    /// Новый настоящий кадр уже в размере экрана.
    pub fn push(&mut self, g: &Gpu, size: Size, new: &ID3D11ShaderResourceView) -> Result<()> {
        if self.room.as_ref().is_none_or(|r| r.size != size) {
            self.room = None;
            let p = Plan::new(size, Lsfg::scale(size)).ok_or(Error::from(E_INVALIDARG))?;
            let pics = p.images.iter().map(|(s, k)| Pic::new(g, *s, *k)).collect::<Result<_>>()?;
            self.room = Some(Room { size, pics, out: Pic::new(g, size, Kind::Color)?, steps: [p.build(0), p.build(1)] });
            self.have = 0;
        }
        let r = self.room.as_ref().unwrap();
        if self.have == 0 { for p in &r.pics { unsafe { g.ctx.ClearUnorderedAccessViewFloat(p.uav.as_ref().unwrap(), &[0.0; 4]) } } }
        self.cur ^= 1;
        self.have = (self.have + 1).min(2);
        let r = self.room.as_ref().unwrap();
        unsafe { g.ctx.OMSetRenderTargets(None, None) }
        self.set(g, size, 0.0);
        let (ready, find, _) = &r.steps[self.cur];
        for p in ready { self.run(g, r, p, Some(new)) }
        if self.have == 2 { for p in find { self.run(g, r, p, None) } }
        self.free(g);
        Ok(())
    }
    /// Кадр на доле пути t. None — строить пока не из чего.
    pub fn make(&self, g: &Gpu, t: f32) -> Option<&ID3D11ShaderResourceView> {
        let r = self.room.as_ref().filter(|_| self.have == 2)?;
        unsafe { g.ctx.OMSetRenderTargets(None, None) }
        self.set(g, r.size, t);
        self.run(g, r, &r.steps[self.cur].2, None);
        self.free(g);
        r.out.srv.as_ref()
    }
}

#[test]
fn plan_is_sound() {
    let p = Plan::new((2560, 1440), 0.75).unwrap();
    assert_eq!((p.flow, p.levels), ((1920, 1080), 9));
    for cur in 0..2 {
        let (a, b, c) = p.build(cur);
        for s in a.iter().chain(&b).chain([&c]) {
            assert!(s.from.len() <= 13 && s.to.len() <= 8 && s.groups.0 > 0 && s.groups.1 > 0, "{s:?}");
            // один проход не читает то, что сам пишет (кроме накопителя маски)
            assert!(s.id == 431 || s.to.iter().all(|t| !s.from.contains(t)), "{s:?}");
        }
        assert_eq!((a.len(), b.len(), c.from.len()), (2 + 9 * 6, 5 + 9 * 26 + 3 * 12 + 1, 13));
    }
    assert!(Plan::new((200, 100), 1.0).is_none() && Plan::new((5120, 2880), 0.5).is_none());
    assert_eq!(folders("\t\"0\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n"), [PathBuf::from(r"D:\Steam")]);
}
