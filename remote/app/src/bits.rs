//! Заголовки кадров: тип среза и на какой кадр он ссылается. По lib/src/bitstream.c из chiaki-ng.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { I, P, Other }
#[derive(Default, Clone)]
pub struct Bits { pub hevc: bool, poc: u32 }

struct R<'a> { d: &'a [u8], at: usize, bit: u32, zeros: u32 }
impl<'a> R<'a> {
    fn new(d: &'a [u8], at: usize) -> R<'a> { R { d, at, bit: 0, zeros: 0 } }
    fn b(&mut self) -> u32 {
        // 00 00 03 — вставной байт, его пропускаем
        if self.bit == 0 && self.zeros >= 2 && self.d.get(self.at) == Some(&3) { self.at += 1; self.zeros = 0 }
        let v = *self.d.get(self.at).unwrap_or(&0);
        let r = v >> (7 - self.bit) & 1;
        self.bit += 1;
        if self.bit == 8 { self.bit = 0; self.at += 1; self.zeros = if v == 0 { self.zeros + 1 } else { 0 } }
        r as u32
    }
    fn u(&mut self, n: u32) -> u32 { (0..n).fold(0, |a, _| a << 1 | self.b()) }
    fn ue(&mut self) -> u32 { let mut n = 0; while n < 32 && self.b() == 0 { n += 1; if self.at >= self.d.len() { return 0 } } if n >= 32 { return u32::MAX } (1u32 << n) - 1 + self.u(n) }
    /// Куда встанет следующий бит: байт и маска.
    fn place(&self) -> (usize, u8) {
        let skip = self.bit == 0 && self.zeros >= 2 && self.d.get(self.at) == Some(&3);
        (self.at + skip as usize, 0x80 >> self.bit)
    }
}
fn nal(d: &[u8], from: usize) -> Option<usize> { d[from.min(d.len())..].windows(4).take(from + 128).position(|w| w == [0, 0, 0, 1]).map(|p| from + p + 4) }

impl Bits {
    pub fn header(&mut self, d: &[u8]) -> bool {
        let mut at = 0;
        while let Some(p) = nal(d, at) {
            at = p;
            if p >= d.len() { return false }
            if !self.hevc {
                if d[p] & 31 != 7 { continue }
                let mut r = R::new(d, p + 1);
                let profile = r.u(8); r.u(16); r.ue();
                if [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135].contains(&profile) {
                    if r.ue() == 3 { r.u(1); }
                    r.ue(); r.ue(); r.u(1);
                    if r.u(1) == 1 { return false }
                }
                self.poc = r.ue();
                return self.poc <= 12;
            }
            if d[p] >> 1 & 63 != 33 { continue }
            let mut r = R::new(d, p + 2);
            r.u(16); r.u(32); r.u(32); r.u(16); r.ue();
            if r.ue() == 3 { r.u(1); }
            r.ue(); r.ue();
            if r.u(1) == 1 { for _ in 0..4 { r.ue(); } }
            r.ue(); r.ue();
            self.poc = r.ue();
            return self.poc <= 12;
        }
        false
    }
    /// Тип среза и номер опорного кадра (0 — предыдущий). None — это не обычный срез.
    pub fn slice(&self, d: &[u8]) -> Option<(Kind, Option<u32>)> {
        let p = nal(d, 0)?;
        if p + 2 >= d.len() { return None }
        if !self.hevc {
            let t = d[p] & 31;
            if t != 1 && t != 5 { return None }
            let mut r = R::new(d, p + 1);
            r.ue();
            let kind = match r.ue() { 0 | 5 => Kind::P, 2 | 7 => Kind::I, _ => Kind::Other };
            if t == 5 { return Some((kind, None)) }
            r.ue(); r.u(self.poc + 4);
            if r.u(1) == 1 && r.u(1) == 1 { r.ue(); }
            let mut back = 0;
            if r.u(1) == 1 {
                for _ in 0..3 { match r.ue() { 0 => back = r.ue(), 1 | 2 => { r.ue(); } 3 => return Some((kind, Some(back))), _ => return None } }
                return None;
            }
            return Some((kind, Some(back)));
        }
        let t = d[p] >> 1 & 63;
        if t != 1 && t != 20 && t != 19 { return None }
        let (kind, mut r) = self.start(d, p, t)?;
        if t != 1 { return Some((kind, None)) }
        r.u(self.poc + 4);
        if r.u(1) == 1 { return Some((kind, None)) }
        let n = r.ue();
        if n > 16 { return None }
        r.ue();
        for i in 0..n { r.ue(); if r.u(1) == 1 { return Some((kind, Some(i))) } }
        Some((kind, None))
    }
    fn start<'a>(&self, d: &'a [u8], p: usize, t: u8) -> Option<(Kind, R<'a>)> {
        let mut r = R::new(d, p + 2);
        let first = r.u(1) == 1;
        if t != 1 { r.u(1); }
        r.ue();
        if !first { r.ue(); }
        Some((match r.ue() { 1 => Kind::P, 2 => Kind::I, _ => Kind::Other }, r))
    }
    /// Перенаправить кадр на другой опорный: спасает картинку, когда прежний потерян.
    pub fn redirect(&self, d: &mut [u8], to: u32) -> bool {
        if !self.hevc { return false }
        let Some(p) = nal(d, 0) else { return false };
        if p + 2 >= d.len() || d[p] >> 1 & 63 != 1 { return false }
        let mut set = vec![];
        {
            let Some((Kind::P, mut r)) = self.start(d, p, 1) else { return false };
            r.u(self.poc + 4);
            if r.u(1) == 1 { return false }
            let n = r.ue();
            if n > 16 || to >= n { return false }
            r.ue();
            for i in 0..=to { r.ue(); let (at, m) = r.place(); r.b(); set.push((at, m, i == to)) }
        }
        for (at, m, on) in set { if let Some(b) = d.get_mut(at) { if on { *b |= m } else { *b &= !m } } }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypt::unhex;
    const HEAD: &str = "0000000140010c01ffff016000000300b0000003000003009 60ac09000000001420101016000000300b00000030000030096a003c0801107cbc2b924295270 16a0202020800007d20001d4c020e5a1e3d0000000014401c0f3c04c90";
    #[test]
    fn slices() {
        let mut b = Bits { hevc: true, poc: 99 };
        assert!(b.header(&unhex(&HEAD.replace(' ', "")).unwrap()));
        assert_eq!(b.poc, 0);
        let s = |h: &str| b.slice(&unhex(h).unwrap()).unwrap();
        assert_eq!(s("000000012801ac25cf83ff2354ab5cf57a067c3f319be61057e80ecfdddadb3f").0, Kind::I);
        assert_eq!(s("000000010201d0976128232d8b806ffd2f2b11d45504901849e5bcc497bc3deb"), (Kind::P, Some(0)));
        assert_eq!(s("000000010201d7856aaea6118095800aec5edf3986e6d9074917e2625714d708"), (Kind::P, Some(5)));
        assert_eq!(s("000000010201d20bea6086823d000003"), (Kind::P, Some(0)));
        let mut p = unhex("000000010201d2857aaaa608601355176b7172f96ed4f266780c12e779f0bcc9").unwrap();
        for i in 0..9 { assert!(b.redirect(&mut p, i)); assert_eq!(b.slice(&p).unwrap(), (Kind::P, Some(i))) }
        assert!(!b.redirect(&mut p, 10));
    }
}
