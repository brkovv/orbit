//! Восстановление потерянных кусков кадра: код Рида — Соломона с матрицей Коши, как в chiaki-ng (jerasure, w = 8).
use std::arch::x86_64::*;
use std::sync::OnceLock;

struct Gf { exp: [u8; 512], log: [u8; 256] }
fn gf() -> &'static Gf {
    static G: OnceLock<Gf> = OnceLock::new();
    G.get_or_init(|| {
        let (mut exp, mut log, mut x) = ([0u8; 512], [0u8; 256], 1u32);
        for i in 0..255 {
            exp[i] = x as u8; exp[i + 255] = x as u8; log[x as usize] = i as u8;
            x <<= 1; if x & 0x100 != 0 { x ^= 0x11d }
        }
        Gf { exp, log }
    })
}
fn mul(a: u8, b: u8) -> u8 { if a == 0 || b == 0 { 0 } else { let g = gf(); g.exp[g.log[a as usize] as usize + g.log[b as usize] as usize] } }
fn inv(a: u8) -> u8 { let g = gf(); g.exp[255 - g.log[a as usize] as usize] }
fn cell(m: usize, i: usize, j: usize) -> u8 { inv((i ^ (m + j)) as u8) }

/// dst ^= c * src
fn add(dst: &mut [u8], src: &[u8], c: u8) {
    if c == 0 { return }
    let lo: [u8; 16] = std::array::from_fn(|i| mul(c, i as u8));
    let hi: [u8; 16] = std::array::from_fn(|i| mul(c, (i as u8) << 4));
    unsafe { add_sse(dst, src, &lo, &hi) }
}
#[target_feature(enable = "ssse3")]
unsafe fn add_sse(dst: &mut [u8], src: &[u8], lo: &[u8; 16], hi: &[u8; 16]) {
    let n = dst.len().min(src.len());
    let (l, h, f) = (_mm_loadu_si128(lo.as_ptr() as _), _mm_loadu_si128(hi.as_ptr() as _), _mm_set1_epi8(15));
    let mut i = 0;
    while i + 16 <= n {
        let s = _mm_loadu_si128(src.as_ptr().add(i) as _);
        let r = _mm_xor_si128(_mm_shuffle_epi8(l, _mm_and_si128(s, f)), _mm_shuffle_epi8(h, _mm_and_si128(_mm_srli_epi64(s, 4), f)));
        let p = dst.as_mut_ptr().add(i) as *mut __m128i;
        _mm_storeu_si128(p, _mm_xor_si128(_mm_loadu_si128(p), r));
        i += 16;
    }
    for j in i..n { dst[j] ^= lo[(src[j] & 15) as usize] ^ hi[(src[j] >> 4) as usize] }
}

/// `buf` — подряд k кусков данных и m проверочных по `size` байт; `have` — какие пришли.
pub fn decode(buf: &mut [u8], size: usize, k: usize, m: usize, have: &[bool]) -> bool {
    let lost: Vec<usize> = (0..k).filter(|i| !have[*i]).collect();
    if lost.is_empty() { return true }
    let rows: Vec<usize> = (0..m).filter(|i| have[k + i]).take(lost.len()).collect();
    if rows.len() < lost.len() || k + m > 256 { return false }
    let e = lost.len();
    let mut a: Vec<Vec<u8>> = rows.iter().enumerate().map(|(r, i)| {
        let mut v: Vec<u8> = lost.iter().map(|j| cell(m, *i, *j)).collect();
        v.extend((0..e).map(|c| (c == r) as u8));
        v
    }).collect();
    for c in 0..e {
        let Some(p) = (c..e).find(|r| a[*r][c] != 0) else { return false };
        a.swap(c, p);
        let q = inv(a[c][c]);
        for x in a[c].iter_mut() { *x = mul(*x, q) }
        for r in 0..e {
            if r != c && a[r][c] != 0 {
                let q = a[r][c];
                for x in 0..2 * e { let v = mul(a[c][x], q); a[r][x] ^= v }
            }
        }
    }
    let sums: Vec<Vec<u8>> = rows.iter().map(|i| {
        let mut s = buf[(k + i) * size..(k + i + 1) * size].to_vec();
        for j in (0..k).filter(|j| have[*j]) { add(&mut s, &buf[j * size..(j + 1) * size], cell(m, *i, j)) }
        s
    }).collect();
    for (n, j) in lost.iter().enumerate() {
        let d = &mut buf[j * size..(j + 1) * size];
        d.fill(0);
        for (r, s) in sums.iter().enumerate() { add(d, s, a[n][e + r]) }
    }
    true
}
#[cfg(any(test, feature = "mock"))]
pub fn encode(data: &[u8], size: usize, k: usize, m: usize) -> Vec<u8> {
    let mut o = vec![0u8; size * m];
    for i in 0..m { for j in 0..k { add(&mut o[i * size..(i + 1) * size], &data[j * size..(j + 1) * size], cell(m, i, j)) } }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reference_cases() {
        let d = include_bytes!("../testdata/fec.bin");
        let (mut p, mut n) = (0, 0);
        let rd = |p: &mut usize| { let v = u32::from_le_bytes(d[*p..*p + 4].try_into().unwrap()) as usize; *p += 4; v };
        while p < d.len() {
            let (k, m, u, e) = (rd(&mut p), rd(&mut p), rd(&mut p), rd(&mut p));
            let er: Vec<usize> = (0..e).map(|_| rd(&mut p)).collect();
            let good = &d[p..p + (k + m) * u]; p += (k + m) * u;
            let mut b = good.to_vec();
            let mut have = vec![true; k + m];
            for &i in &er { have[i] = false; b[i * u..(i + 1) * u].fill(0x42) }
            assert!(decode(&mut b, u, k, m, &have));
            assert!(b[..k * u] == good[..k * u], "k={k} m={m} u={u} потеряны {er:?}, отличаются {:?}", (0..k * u).filter(|i| b[*i] != good[*i]).map(|i| i / u).collect::<std::collections::BTreeSet<_>>());
            let e = encode(&good[..k * u], u, k, m);
for i in (0..m).filter(|i| !er.contains(&(k + i))) { assert!(e[i * u..(i + 1) * u] == good[(k + i) * u..(k + i + 1) * u]) }
            n += 1;
        }
        assert_eq!(n, 64);
    }
}
