//! Шифрование Remote Play: ключи сеанса (RP), поток (GK), обмен ключами. По lib/src/{rpcrypt,gkcrypt,ecdh}.c из chiaki-ng.
use crate::keys;
use std::arch::x86_64::*;
use windows::core::{w, PCWSTR};
use windows::Win32::Security::Cryptography::*;

pub fn random(buf: &mut [u8]) {
    unsafe { let _ = BCryptGenRandom(None, buf, BCRYPT_USE_SYSTEM_PREFERRED_RNG); }
}
pub fn rand32() -> u32 { let mut b = [0u8; 4]; random(&mut b); u32::from_le_bytes(b) }

pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
        0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
        0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
        0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2];
    let mut h: [u32; 8] = [0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19];
    let mut m = data.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 { m.push(0) }
    m.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for c in m.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes(c[i * 4..i * 4 + 4].try_into().unwrap()) }
        for i in 16..64 {
            let a = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let b = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(a).wrapping_add(w[i - 7]).wrapping_add(b);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7].wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let mj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            v = [t1.wrapping_add(s0.wrapping_add(mj)), v[0], v[1], v[2], v[3].wrapping_add(t1), v[4], v[5], v[6]];
        }
        for i in 0..8 { h[i] = h[i].wrapping_add(v[i]) }
    }
    let mut o = [0u8; 32];
    for i in 0..8 { o[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes()) }
    o
}

pub fn hmac(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 { k[..32].copy_from_slice(&sha256(key)) } else { k[..key.len()].copy_from_slice(key) }
    let mut a: Vec<u8> = k.iter().map(|x| x ^ 0x36).collect();
    a.extend_from_slice(data);
    let mut b: Vec<u8> = k.iter().map(|x| x ^ 0x5c).collect();
    b.extend_from_slice(&sha256(&a));
    sha256(&b)
}

/// AES-128, только зашифровывание (большего протокол не требует).
#[derive(Clone, Copy)]
pub struct Aes([__m128i; 11]);
#[target_feature(enable = "sse2")]
unsafe fn mix(k: __m128i, g: __m128i) -> __m128i {
    let mut k = _mm_xor_si128(k, _mm_slli_si128(k, 4));
    k = _mm_xor_si128(k, _mm_slli_si128(k, 8));
    _mm_xor_si128(k, _mm_shuffle_epi32(g, 0xff))
}
impl Aes {
    pub fn new(key: &[u8; 16]) -> Aes { unsafe { Aes(expand(key)) } }
    pub fn block(&self, b: &mut [u8; 16]) { unsafe { enc(&self.0, b.as_mut_ptr(), 1) } }
    fn blocks(&self, b: &mut [u8]) { unsafe { enc(&self.0, b.as_mut_ptr(), b.len() / 16) } }
}
#[target_feature(enable = "aes,sse2")]
unsafe fn expand(key: &[u8; 16]) -> [__m128i; 11] {
    let mut r = [_mm_setzero_si128(); 11];
    r[0] = _mm_loadu_si128(key.as_ptr() as _);
    macro_rules! st { ($($i:expr, $c:expr);*) => { $( r[$i] = mix(r[$i - 1], _mm_aeskeygenassist_si128(r[$i - 1], $c)); )* } }
    st!(1, 1; 2, 2; 3, 4; 4, 8; 5, 16; 6, 32; 7, 64; 8, 128; 9, 0x1b; 10, 0x36);
    r
}
#[target_feature(enable = "aes,sse2")]
unsafe fn enc(k: &[__m128i; 11], p: *mut u8, n: usize) {
    let p = p as *mut __m128i;
    let mut i = 0;
    while i + 4 <= n {
        let mut x = [_mm_setzero_si128(); 4];
        for j in 0..4 { x[j] = _mm_xor_si128(_mm_loadu_si128(p.add(i + j)), k[0]) }
        for r in 1..10 { for v in x.iter_mut() { *v = _mm_aesenc_si128(*v, k[r]) } }
        for j in 0..4 { _mm_storeu_si128(p.add(i + j), _mm_aesenclast_si128(x[j], k[10])) }
        i += 4;
    }
    while i < n {
        let mut v = _mm_xor_si128(_mm_loadu_si128(p.add(i)), k[0]);
        for r in 1..10 { v = _mm_aesenc_si128(v, k[r]) }
        _mm_storeu_si128(p.add(i), _mm_aesenclast_si128(v, k[10]));
        i += 1;
    }
}

#[target_feature(enable = "pclmulqdq,sse2")]
unsafe fn gfmul(a: __m128i, b: __m128i) -> __m128i {
    let mut lo = _mm_clmulepi64_si128(a, b, 0x00);
    let mid = _mm_xor_si128(_mm_clmulepi64_si128(a, b, 0x10), _mm_clmulepi64_si128(a, b, 0x01));
    let mut hi = _mm_clmulepi64_si128(a, b, 0x11);
    lo = _mm_xor_si128(lo, _mm_slli_si128(mid, 8));
    hi = _mm_xor_si128(hi, _mm_srli_si128(mid, 8));
    let (cl, ch) = (_mm_srli_epi32(lo, 31), _mm_srli_epi32(hi, 31));
    lo = _mm_or_si128(_mm_slli_epi32(lo, 1), _mm_slli_si128(cl, 4));
    hi = _mm_or_si128(_mm_or_si128(_mm_slli_epi32(hi, 1), _mm_slli_si128(ch, 4)), _mm_srli_si128(cl, 12));
    let t = _mm_xor_si128(_mm_xor_si128(_mm_slli_epi32(lo, 31), _mm_slli_epi32(lo, 30)), _mm_slli_epi32(lo, 25));
    let u = _mm_srli_si128(t, 4);
    lo = _mm_xor_si128(lo, _mm_slli_si128(t, 12));
    let r = _mm_xor_si128(_mm_xor_si128(_mm_srli_epi32(lo, 1), _mm_srli_epi32(lo, 2)), _mm_xor_si128(_mm_srli_epi32(lo, 7), u));
    _mm_xor_si128(hi, _mm_xor_si128(lo, r))
}
#[target_feature(enable = "pclmulqdq,ssse3,sse2")]
unsafe fn ghash(h: __m128i, data: &[u8], tail: [u8; 16]) -> [u8; 16] {
    let sw = _mm_set_epi8(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
    let mut y = _mm_setzero_si128();
    let mut it = data.chunks_exact(16);
    for c in &mut it { y = gfmul(_mm_xor_si128(y, _mm_shuffle_epi8(_mm_loadu_si128(c.as_ptr() as _), sw)), h) }
    let r = it.remainder();
    if !r.is_empty() {
        let mut p = [0u8; 16];
        p[..r.len()].copy_from_slice(r);
        y = gfmul(_mm_xor_si128(y, _mm_shuffle_epi8(_mm_loadu_si128(p.as_ptr() as _), sw)), h);
    }
    y = gfmul(_mm_xor_si128(y, _mm_shuffle_epi8(_mm_loadu_si128(tail.as_ptr() as _), sw)), h);
    let mut o = [0u8; 16];
    _mm_storeu_si128(o.as_mut_ptr() as _, _mm_shuffle_epi8(y, sw));
    o
}
#[derive(Clone, Copy)]
struct Mac { aes: Aes, h: __m128i }
impl Mac {
    fn new(key: &[u8; 16]) -> Mac {
        let aes = Aes::new(key);
        let mut h = [0u8; 16];
        aes.block(&mut h);
        h.reverse();
        Mac { aes, h: unsafe { _mm_loadu_si128(h.as_ptr() as _) } }
    }
    /// GMAC с 16-байтным начальным значением, первые 4 байта.
    fn tag(&self, iv: &[u8; 16], data: &[u8]) -> [u8; 4] {
        let mut l = [0u8; 16];
        l[8..].copy_from_slice(&128u64.to_be_bytes());
        let mut j = unsafe { ghash(self.h, iv, l) };
        self.aes.block(&mut j);
        let mut l = [0u8; 16];
        l[..8].copy_from_slice(&(data.len() as u64 * 8).to_be_bytes());
        let s = unsafe { ghash(self.h, data, l) };
        [s[0] ^ j[0], s[1] ^ j[1], s[2] ^ j[2], s[3] ^ j[3]]
    }
}

fn add(base: &[u8; 16], v: u64) -> [u8; 16] { u128::from_le_bytes(*base).wrapping_add(v as u128).to_le_bytes() }

/// Ключ одного направления потока.
pub struct Gk { aes: Aes, iv: [u8; 16], base: [u8; 16], mac: Mac, at: u64, spare: Option<(u64, Mac)> }
unsafe impl Send for Gk {}
const EVERY: u64 = 45000;
impl Gk {
    pub fn new(index: u8, handshake: &[u8; 16], secret: &[u8; 32]) -> Gk {
        let mut d = vec![1, index, 0];
        d.extend_from_slice(handshake);
        d.extend_from_slice(&[1, 0]);
        let h = hmac(secret, &d);
        let (key, iv): ([u8; 16], [u8; 16]) = (h[..16].try_into().unwrap(), h[16..].try_into().unwrap());
        let base = Gk::mac_key(0, &key, &iv);
        Gk { aes: Aes::new(&key), iv, base, mac: Mac::new(&base), at: 0, spare: None }
    }
    fn mac_key(index: u64, key: &[u8; 16], iv: &[u8; 16]) -> [u8; 16] {
        let mut d = key.to_vec();
        d.extend_from_slice(&add(iv, index * 44910));
        let h = sha256(&d);
        std::array::from_fn(|i| h[i] ^ h[i + 16])
    }
    /// Зашифровать или расшифровать: операция одна и та же.
    pub fn crypt(&self, pos: u64, buf: &mut [u8]) {
        let (mut at, mut skip) = (pos / 16, (pos % 16) as usize);
        let mut ks = [0u8; 1024];
        let mut i = 0;
        while i < buf.len() {
            let n = (buf.len() - i + skip).div_ceil(16).min(64);
            for b in 0..n { ks[b * 16..b * 16 + 16].copy_from_slice(&add(&self.iv, at + b as u64)) }
            self.aes.blocks(&mut ks[..n * 16]);
            let m = (n * 16 - skip).min(buf.len() - i);
            for (x, k) in buf[i..i + m].iter_mut().zip(&ks[skip..]) { *x ^= k }
            i += m; at += n as u64; skip = 0;
        }
    }
    pub fn gmac(&mut self, pos: u64, buf: &[u8]) -> [u8; 4] {
        let iv = add(&self.iv, pos / 16);
        let index = pos.saturating_sub(1) / EVERY;
        if index > self.at {
            self.spare = Some((self.at, self.mac));
            self.mac = Mac::new(&Gk::mac_key(index, &self.base, &self.iv));
            self.at = index;
        } else if index < self.at {
            if self.spare.as_ref().map(|s| s.0) != Some(index) {
                let k = if index == 0 { self.base } else { Gk::mac_key(index, &self.base, &self.iv) };
                self.spare = Some((index, Mac::new(&k)));
            }
            return self.spare.as_ref().unwrap().1.tag(&iv, buf);
        }
        self.mac.tag(&iv, buf)
    }
}

/// Полное положение ключа по младшим 32 битам из пакета.
#[derive(Default, Clone, Copy)]
pub struct KeyPos(u64);
impl KeyPos {
    pub fn full(&self, low: u32) -> u64 {
        let (prev, mut high) = (self.0 as u32, self.0 >> 32);
        if gt32(low, prev) && low < prev { high += 1 } else if gt32(prev, low) && low > prev && high > 0 { high -= 1 }
        high << 32 | low as u64
    }
    pub fn commit(&mut self, v: u64) { self.0 = v }
}
pub fn gt32(a: u32, b: u32) -> bool { a != b && a.wrapping_sub(b) < 1 << 31 }
pub fn gt16(a: u16, b: u16) -> bool { a != b && a.wrapping_sub(b) < 1 << 15 }

/// Ключи сеанса и привязки.
#[derive(Clone)]
pub struct Rp { ps5: bool, bright: [u8; 16], ambassador: [u8; 16] }
impl Rp {
    pub fn auth(ps5: bool, nonce: &[u8; 16], morning: &[u8; 16]) -> Rp {
        let (a, b) = if ps5 { (keys::a5(), keys::b5()) } else { (keys::a4(), keys::b4()) };
        let (ka, kb) = (&a[(nonce[0] >> 3) as usize * 0x70..], &b[(nonce[7] >> 3) as usize * 0x70..]);
        let (mut bright, mut ambassador) = ([0; 16], [0; 16]);
        for i in 0..16 {
            let n = i as u8;
            ambassador[i] = ka[i] ^ if ps5 { nonce[i].wrapping_sub(0x2d).wrapping_sub(n) } else { nonce[i].wrapping_add(0x36).wrapping_add(n) };
            bright[i] = if ps5 { morning[i].wrapping_add(0x18).wrapping_add(n) ^ nonce[i] ^ kb[i] }
                else { (kb[i] ^ morning[i]).wrapping_add(0x21).wrapping_add(n) ^ nonce[i] };
        }
        Rp { ps5, bright, ambassador }
    }
    pub fn regist(ps5: bool, ambassador: &[u8; 16], off: usize, pin: u32) -> Rp {
        let k = if ps5 { keys::r5() } else { keys::r4() };
        let mut bright: [u8; 16] = std::array::from_fn(|i| k[i * 0x20 + off]);
        for (i, p) in pin.to_be_bytes().iter().enumerate() { bright[12 + i] ^= p }
        Rp { ps5, bright, ambassador: *ambassador }
    }
    pub fn aeropause(ps5: bool, off: usize, ambassador: &[u8; 16]) -> [u8; 16] {
        let (k, w) = if ps5 { (keys::e5(), 0xd3u8) } else { (keys::e4(), 0x29) };
        std::array::from_fn(|i| (ambassador[i] ^ k[i * 0x20 + off]).wrapping_add(w).wrapping_add(i as u8))
    }
    fn iv(&self, counter: u64) -> [u8; 16] {
        const P5: [u8; 16] = [0x46,0x46,0x87,0xb3,0x49,0xca,0x8c,0xe8,0x59,0xc5,0x27,0x0f,0x5d,0x7a,0x69,0xd6];
        const P4: [u8; 16] = [0x20,0xd6,0x6f,0x59,0x04,0xea,0x7c,0x14,0xe5,0x57,0xff,0xc5,0x2e,0x48,0x8a,0xc8];
        let mut d = self.ambassador.to_vec();
        d.extend_from_slice(&counter.to_be_bytes());
        hmac(if self.ps5 { &P5 } else { &P4 }, &d)[..16].try_into().unwrap()
    }
    pub fn encrypt(&self, counter: u64, buf: &mut [u8]) { self.cfb(counter, buf, true) }
    pub fn decrypt(&self, counter: u64, buf: &mut [u8]) { self.cfb(counter, buf, false) }
    fn cfb(&self, counter: u64, buf: &mut [u8], enc: bool) {
        let aes = Aes::new(&self.bright);
        let mut v = self.iv(counter);
        for c in buf.chunks_mut(16) {
            aes.block(&mut v);
            for (i, x) in c.iter_mut().enumerate() {
                let t = *x ^ v[i];
                v[i] = if enc { t } else { *x };
                *x = t;
            }
        }
    }
}

/// Обмен ключами на кривой secp256k1 средствами Windows.
pub struct Ecdh { alg: BCRYPT_ALG_HANDLE, key: BCRYPT_KEY_HANDLE }
unsafe impl Send for Ecdh {}
impl Drop for Ecdh { fn drop(&mut self) { unsafe { let _ = BCryptDestroyKey(self.key); let _ = BCryptCloseAlgorithmProvider(self.alg, 0); } } }
const PUB: u32 = 0x504B4345;
#[cfg(test)]
const PRIV: u32 = 0x564B4345;
impl Ecdh {
    fn open() -> Option<BCRYPT_ALG_HANDLE> { unsafe {
        let mut a = BCRYPT_ALG_HANDLE::default();
        BCryptOpenAlgorithmProvider(&mut a, w!("ECDH"), None, Default::default()).ok().ok()?;
        let name: Vec<u8> = "secP256k1\0".encode_utf16().flat_map(|c| c.to_le_bytes()).collect();
        BCryptSetProperty(BCRYPT_HANDLE(a.0), w!("ECCCurveName"), &name, 0).ok().ok()?;
        Some(a)
    } }
    pub fn new() -> Option<Ecdh> { unsafe {
        let alg = Ecdh::open()?;
        let mut key = BCRYPT_KEY_HANDLE::default();
        BCryptGenerateKeyPair(alg, &mut key, 256, 0).ok().ok()?;
        BCryptFinalizeKeyPair(key, 0).ok().ok()?;
        Some(Ecdh { alg, key })
    } }
    pub fn public(&self) -> Option<[u8; 65]> { unsafe {
        let (mut b, mut n) = ([0u8; 128], 0u32);
        BCryptExportKey(self.key, None, BCRYPT_ECCPUBLIC_BLOB, Some(&mut b), &mut n, 0).ok().ok()?;
        let mut o = [4u8; 65];
        o[1..].copy_from_slice(&b[8..72]);
        Some(o)
    } }
    pub fn secret(&self, remote: &[u8]) -> Option<[u8; 32]> { unsafe {
        if remote.len() != 65 || remote[0] != 4 { return None }
        let mut b = PUB.to_le_bytes().to_vec();
        b.extend_from_slice(&32u32.to_le_bytes());
        b.extend_from_slice(&remote[1..]);
        let mut p = BCRYPT_KEY_HANDLE::default();
        BCryptImportKeyPair(self.alg, None, BCRYPT_ECCPUBLIC_BLOB, &mut p, &b, 0).ok().ok()?;
        let mut s = BCRYPT_SECRET_HANDLE::default();
        let r = BCryptSecretAgreement(self.key, p, &mut s, 0).ok();
        let _ = BCryptDestroyKey(p);
        r.ok()?;
        let (mut o, mut n) = ([0u8; 32], 0u32);
        let raw: PCWSTR = w!("TRUNCATE");
        let r = BCryptDeriveKey(s, raw, None, Some(&mut o), &mut n, 0).ok();
        let _ = BCryptDestroySecret(s);
        r.ok()?;
        o.reverse();
        Some(o)
    } }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
pub fn b64(d: &[u8]) -> String {
    let mut o = String::new();
    for c in d.chunks(3) {
        let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { o.push(if i <= c.len() { B64[(v >> (18 - 6 * i) & 63) as usize] as char } else { '=' }) }
    }
    o
}
pub fn unb64(s: &str) -> Option<Vec<u8>> {
    let (mut o, mut v, mut n) = (vec![], 0u32, 0);
    for c in s.trim().trim_end_matches('=').bytes() {
        v = v << 6 | B64.iter().position(|x| *x == c)? as u32;
        n += 6;
        if n >= 8 { n -= 8; o.push((v >> n) as u8); v &= (1 << n) - 1 }
    }
    Some(o)
}
pub fn hex(d: &[u8]) -> String { d.iter().map(|b| format!("{b:02x}")).collect() }
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 || !s.is_ascii() { return None }
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn h(s: &str) -> Vec<u8> { unhex(&s.split(',').map(|x| format!("{:0>2}", x.trim().trim_start_matches("0x"))).collect::<String>()).unwrap() }
    fn a<const N: usize>(s: &str) -> [u8; N] { h(s).try_into().unwrap() }
    #[test]
    fn key_exchange() {
        let hs = h("0xfc, 0x5d, 0x4b, 0xa0, 0x3a, 0x35, 0x3a, 0xbb, 0x6a, 0x7f, 0xac, 0x79, 0x1b, 0x17, 0xbb, 0x34");
        let pr = h("0x16, 0xe7, 0x5d, 0xcb, 0xda, 0x98, 0x55, 0xfb, 0x6b, 0xef, 0xdd, 0x8a, 0xa5, 0xf1, 0x6e, 0x7f, 0x46, 0xfd, 0xe1, 0xd2, 0x27, 0x97, 0x3, 0x60, 0x18, 0x72, 0xd8, 0x4b, 0x15, 0x38, 0xd9, 0x0");
        let pb = h("0x4, 0xf4, 0xa, 0xf1, 0x35, 0xa4, 0x88, 0x94, 0x36, 0xce, 0xe5, 0x2b, 0x5c, 0x73, 0xa3, 0x3e, 0xc5, 0xad, 0xb, 0xe0, 0x95, 0x2f, 0x57, 0xf4, 0xf0, 0xed, 0xc, 0x80, 0xb0, 0xbe, 0xda, 0x7c, 0xa6, 0x43, 0x78, 0x93, 0x93, 0xa5, 0x94, 0x7e, 0x9f, 0xaa, 0x3f, 0x67, 0x95, 0xc9, 0xaa, 0x9, 0xa9, 0x63, 0x25, 0xdf, 0xe8, 0x50, 0xbf, 0xc3, 0xf1, 0xdb, 0x62, 0xa5, 0xa, 0xbf, 0xb0, 0xff, 0xf7");
        let sig = h("0x99, 0xb5, 0xcb, 0xb5, 0x37, 0x18, 0xb, 0xfc, 0x55, 0xda, 0x43, 0x7f, 0x44, 0x76, 0xa8, 0x17, 0xc9, 0x37, 0xfe, 0x56, 0x1b, 0x8a, 0xbe, 0xc, 0x41, 0x12, 0xab, 0x71, 0xf5, 0xa6, 0x8d, 0x29");
        let rm = h("0x4, 0xdf, 0xef, 0x8, 0xbb, 0xa8, 0x56, 0xf2, 0xb4, 0x4b, 0x8a, 0xe, 0x4f, 0x44, 0x20, 0x3f, 0x8e, 0x49, 0x3f, 0xee, 0xd4, 0x3c, 0xe9, 0x3a, 0xfe, 0x5c, 0x64, 0x67, 0x77, 0x20, 0x15, 0x7c, 0x59, 0x10, 0x15, 0x67, 0x94, 0xae, 0x5f, 0x2, 0x4a, 0xad, 0xc, 0xce, 0xfa, 0x14, 0x15, 0xa, 0xab, 0xee, 0x8, 0xb, 0x14, 0x12, 0x76, 0xea, 0x3e, 0xc0, 0xd5, 0x65, 0xf4, 0x68, 0x77, 0xa3, 0xca");
        let sec = h("0xb8, 0x1c, 0x61, 0x46, 0xe7, 0x49, 0x73, 0x8c, 0x96, 0x30, 0xca, 0x13, 0xff, 0x71, 0xe5, 0x9b, 0x3b, 0xf9, 0x41, 0x98, 0xd4, 0x67, 0xa5, 0xa2, 0xbc, 0x78, 0x4, 0x92, 0x81, 0x43, 0xec, 0x1d");
        let alg = Ecdh::open().unwrap();
        let mut b = PRIV.to_le_bytes().to_vec();
        b.extend_from_slice(&32u32.to_le_bytes());
        b.extend_from_slice(&pb[1..]);
        b.extend_from_slice(&pr);
        let mut key = BCRYPT_KEY_HANDLE::default();
        unsafe { BCryptImportKeyPair(alg, None, BCRYPT_ECCPRIVATE_BLOB, &mut key, &b, 0).ok().unwrap() }
        let e = Ecdh { alg, key };
        assert_eq!(e.public().unwrap().to_vec(), pb);
        assert_eq!(hmac(&hs, &pb).to_vec(), sig);
        assert_eq!(e.secret(&rm).unwrap().to_vec(), sec);
        let (x, y) = (Ecdh::new().unwrap(), Ecdh::new().unwrap());
        assert_eq!(x.secret(&y.public().unwrap()), y.secret(&x.public().unwrap()));
    }
    #[test]
    fn stream_cipher() {
        let g = Gk::new(42, &a("0x14, 0xf1, 0xe6, 0x94, 0x6c, 0x5d, 0xce, 0xa8, 0xb7, 0xaa, 0x48, 0x50, 0xf6, 0x4d, 0x21, 0xac"),
            &a("0xc, 0xeb, 0x77, 0x9, 0x83, 0x4d, 0x7a, 0xfc, 0x50, 0xb8, 0x46, 0x8c, 0xc6, 0x3c, 0x1e, 0x7c, 0x4e, 0x4a, 0x88, 0x93, 0x42, 0x80, 0xc1, 0x28, 0xe6, 0x1e, 0xe9, 0xd4, 0x1b, 0x8c, 0x69, 0x36"));
        let clear = h("0x4e, 0x61, 0x9f, 0x94, 0x5d, 0x4b, 0x8e, 0xbd, 0x2a, 0x15, 0x4d, 0x3, 0x6a, 0xcd, 0x49, 0x56, 0x9c, 0xc7, 0x5c, 0xe3, 0xe7, 0x0, 0x17, 0x9a, 0x38, 0xd9, 0x69, 0x53, 0x45, 0xf9, 0xc, 0xb5, 0x8c, 0x5, 0x65, 0xf, 0x70");
        let mut b = clear.clone();
        g.crypt(0x11, &mut b);
        assert_eq!(b, h("0x23, 0xf4, 0x8d, 0xd8, 0xaa, 0xf9, 0x58, 0x9b, 0xb1, 0x94, 0x4f, 0xad, 0x2b, 0x8d, 0xaa, 0x8d, 0x25, 0x88, 0xfa, 0xf8, 0xb6, 0xd4, 0x17, 0xf4, 0x5f, 0x78, 0xec, 0xf5, 0x4e, 0x37, 0x20, 0xb0, 0x76, 0x81, 0x7, 0x67, 0x9a"));
        let mut b = clear.clone();
        g.crypt((1 << 32) + 0x420, &mut b);
        assert_eq!(b, h("0x2b, 0x9e, 0xe9, 0x83, 0x27, 0x44, 0x08, 0xb1, 0x17, 0xf5, 0x37, 0xa0, 0xd9, 0xc2, 0xc6, 0x05, 0x95, 0x78, 0xb2, 0x78, 0xfd, 0x17, 0x8c, 0x52, 0xf4, 0x17, 0x9d, 0xee, 0x3f, 0x62, 0xe6, 0x30, 0x01, 0x61, 0x4c, 0xf4, 0xa1"));
        // длинный кусок совпадает с тем же, но по частям
        let mut x = vec![7u8; 5000];
        let mut y = x.clone();
        g.crypt(333, &mut x);
        let (p, q) = y.split_at_mut(1237);
        g.crypt(333, p); g.crypt(333 + 1237, q);
        assert_eq!(x, y);
    }
    #[test]
    fn stream_signature() {
        let data = include_bytes!("../testdata/gmac.bin");
        let key: [u8; 16] = a("0xb6, 0x4b, 0x1e, 0x65, 0x3f, 0xbb, 0xa7, 0xab, 0x80, 0xb3, 0x1e, 0x5a, 0x32, 0x4d, 0xec, 0xc0");
        let iv: [u8; 16] = a("0x7c, 0xc8, 0xd0, 0x19, 0x9e, 0xdf, 0xd8, 0xc3, 0xb5, 0x0f, 0x32, 0xee, 0x36, 0x33, 0x6a, 0x5a");
        assert_eq!(Mac::new(&key).tag(&add(&iv, 0x69a0 / 16), data).to_vec(), h("0x6f, 0x81, 0x10, 0x97"));
        assert_eq!(Gk::mac_key(1, &a("0xbe, 0xeb, 0xa0, 0xf0, 0x3d, 0x05, 0x70, 0x7d, 0x3a, 0xc7, 0x3c, 0xd7, 0x32, 0xb9, 0x48, 0x01"),
            &a("0xe8, 0x71, 0x87, 0xe7, 0x63, 0xe0, 0xdf, 0x46, 0x3d, 0xc2, 0x02, 0x4a, 0x2c, 0xd2, 0x9c, 0x45")).to_vec(),
            h("0xe3, 0xdb, 0x92, 0xd9, 0xdd, 0xd3, 0x68, 0x99, 0xae, 0xfd, 0x9b, 0x15, 0xe1, 0xa6, 0x87, 0x8b"));
        // старый пакет после смены ключа подписывается прежним ключом
        let mk = || Gk::new(3, &key, &[9; 32]);
        let (mut x, mut y) = (mk(), mk());
        let early = x.gmac(40000, data);
        y.gmac(400000, data);
        assert_eq!(y.gmac(40000, data), early);
        assert_eq!(x.gmac(400000, data), y.gmac(400000, data));
    }
    #[test]
    fn session_keys() {
        let r = Rp::auth(false, &a("AE,92,E7,64,88,26,51,EF,89,01,8C,FA,69,6C,69,38"), &a("74,A5,9C,96,93,C2,08,3B,A6,A8,4B,A0,50,FA,8E,5A"));
        assert_eq!(r.ambassador.to_vec(), h("92,BE,E2,19,B9,D5,B1,AB,C6,49,45,77,A4,21,E9,BD"));
        assert_eq!(r.bright.to_vec(), h("67,40,8C,5E,65,66,5A,D2,91,A8,32,EB,E2,D9,0A,BB"));
        let am: [u8; 16] = a("3e,7e,7a,82,59,73,ad,ab,2f,69,43,46,bd,44,da,b5");
        assert_eq!(Rp::regist(false, &am, 0, 0).iv(0).to_vec(), h("ac,48,99,77,f9,2a,c5,5b,b9,09,3c,33,b6,11,3c,46"));
        assert_eq!(Rp::regist(true, &am, 0, 0).iv(0).to_vec(), h("90,44,40,82,73,f8,04,4d,ca,76,7b,5a,16,39,4d,64"));
        let am: [u8; 16] = a("dc,a1,c8,4d,fe,50,d6,57,22,da,09,65,42,31,e7,c2");
        assert_eq!(Rp::regist(true, &am, 0x1e, 78703893).bright.to_vec(), h("e2,9d,64,4c,14,1b,9d,61,74,31,a5,6d,34,cf,c1,7f"));
        let r = Rp::auth(true, &am, &am);
        let mut b: Vec<u8> = (0..50).collect();
        r.encrypt(5, &mut b); r.decrypt(5, &mut b);
        assert_eq!(b, (0..50).collect::<Vec<u8>>());
    }
    #[test]
    fn text_codes() {
        for n in 0..9 { let d: Vec<u8> = (0..n).map(|x: u8| x.wrapping_mul(37).wrapping_add(200)).collect(); assert_eq!(unb64(&b64(&d)).unwrap(), d) }
        assert_eq!(b64(b"ab"), "YWI=");
        let mut k = KeyPos(0xffff_fff0);
        let v = k.full(0x20); assert_eq!(v, (1 << 32) + 0x20);
        k.commit(v); assert_eq!(k.full(0xffff_ff00), 0xffff_ff00);
    }
}
