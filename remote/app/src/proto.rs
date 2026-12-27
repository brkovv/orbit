//! Мини-protobuf: ровно то, что нужно сообщениям потока.
#[derive(Default)]
pub struct W(pub Vec<u8>);
impl W {
    pub fn kind(t: u32) -> W { W::default().int(1, t) }
    fn var(&mut self, mut v: u64) { while v > 127 { self.0.push(v as u8 | 128); v >>= 7 } self.0.push(v as u8) }
    pub fn int(mut self, f: u32, v: u32) -> W { self.var((f as u64) << 3); self.var(v as u64); self }
    pub fn bytes(mut self, f: u32, v: &[u8]) -> W { self.var((f as u64) << 3 | 2); self.var(v.len() as u64); self.0.extend_from_slice(v); self }
    pub fn msg(self, f: u32, v: W) -> W { self.bytes(f, &v.0) }
}
#[derive(Clone, Copy, Debug)]
pub struct F<'a> { pub id: u32, pub int: u64, pub bytes: &'a [u8] }
pub fn read(mut d: &[u8]) -> Option<Vec<F<'_>>> {
    fn var(d: &mut &[u8]) -> Option<u64> {
        let mut v = 0;
        for i in 0..10 { let (b, r) = d.split_first()?; *d = r; v |= ((b & 127) as u64) << (7 * i); if b & 128 == 0 { return Some(v) } }
        None
    }
    let mut o = vec![];
    while !d.is_empty() {
        let t = var(&mut d)?;
        let mut f = F { id: (t >> 3) as u32, int: 0, bytes: &[] };
        let n = match t & 7 { 0 => { f.int = var(&mut d)?; 0 } 1 => 8, 5 => 4, 2 => var(&mut d)? as usize, _ => return None };
        if n > d.len() { return None }
        f.bytes = &d[..n]; d = &d[n..];
        o.push(f);
    }
    Some(o)
}
pub fn int(m: &[F], id: u32) -> Option<u32> { m.iter().find(|f| f.id == id).map(|f| f.int as u32) }
pub fn sub<'a>(m: &[F<'a>], id: u32) -> Option<&'a [u8]> { m.iter().find(|f| f.id == id).map(|f| f.bytes) }
