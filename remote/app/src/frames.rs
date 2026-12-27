//! Сборка кадров из кусков: восстановление потерь, просьбы консоли о повторе, проверка опорных кадров.
use crate::bits::{Bits, Kind};
use crate::crypt::gt16;
use crate::fec;
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Один кусок видео из сети, уже расшифрованный.
pub struct Unit<'a> { pub frame: u16, pub unit: usize, pub total: usize, pub fec: usize, pub profile: usize, pub data: &'a [u8] }
#[derive(Clone)]
pub struct Profile { pub width: u32, pub height: u32, pub head: Arc<Vec<u8>> }
pub struct Frame { pub data: Vec<u8>, pub head: Option<Profile>, pub first: Instant, pub done: Instant, pub index: u16, pub key: bool }
pub enum Act { Show(Frame), Corrupt(u16, u16), Refresh }

struct Part { index: u16, profile: usize, k: usize, m: usize, size: usize, buf: Vec<u8>, have: Vec<bool>, n: usize, src: usize, first: Instant }
impl Part { fn ready(&self) -> bool { self.src == self.k || self.n >= self.k } }

pub struct Frames {
    pub bits: Bits, pub profiles: Vec<Profile>, cur: Option<usize>, wait: VecDeque<Part>,
    last: Option<u16>, ok: u16, refs: VecDeque<u16>, broken: Option<Instant>, asked: Option<Instant>,
    pub lost: u64, pub fixed: u64, pub shown: u64,
}
const LATE: Duration = Duration::from_millis(10);
impl Frames {
    pub fn new(hevc: bool, profiles: Vec<Profile>) -> Frames {
        let mut bits = Bits::default(); bits.hevc = hevc;
        Frames { bits, profiles, cur: None, wait: VecDeque::new(), last: None, ok: 0, refs: VecDeque::new(), broken: None, asked: None, lost: 0, fixed: 0, shown: 0 }
    }
    pub fn put(&mut self, u: Unit, now: Instant) -> Vec<Act> {
        if self.last.is_some_and(|l| !gt16(u.frame, l)) || u.unit >= u.total || u.data.len() < 2 || u.fec >= u.total || u.total > 512 { return vec![] }
        let at = match self.wait.iter().position(|p| p.index == u.frame) {
            Some(i) => i,
            None => {
                let k = u.total - u.fec;
                let size = u.data.len() + if u.unit < k { u16::from_be_bytes([u.data[0], u.data[1]]) as usize } else { 0 };
                if size > 4096 || self.wait.len() > 8 { return vec![] }
                let i = self.wait.iter().position(|p| gt16(p.index, u.frame)).unwrap_or(self.wait.len());
                self.wait.insert(i, Part { index: u.frame, profile: u.profile, k, m: u.fec, size, buf: vec![0; size * u.total], have: vec![false; u.total], n: 0, src: 0, first: now });
                i
            }
        };
        let p = &mut self.wait[at];
        if u.total != p.k + p.m || u.data.len() > p.size || p.have[u.unit] { return vec![] }
        p.buf[u.unit * p.size..][..u.data.len()].copy_from_slice(u.data);
        p.have[u.unit] = true; p.n += 1;
        if u.unit < p.k { p.src += 1 }
        self.drain(now)
    }
    /// Отдать готовое, не ждать безнадёжное.
    pub fn drain(&mut self, now: Instant) -> Vec<Act> {
        let mut o = vec![];
        while let Some(p) = self.wait.front() {
            if p.ready() { let p = self.wait.pop_front().unwrap(); self.give(p, now, &mut o); continue }
            let hopeless = self.wait.iter().skip(1).any(|q| q.ready() || now.duration_since(q.first) > LATE) || now.duration_since(p.first) > Duration::from_millis(100);
            if !hopeless { break }
            let p = self.wait.pop_front().unwrap();
            o.push(Act::Corrupt(self.ok.wrapping_add(1), p.index));
            self.last = Some(p.index);
            self.fail(now);
        }
        // пропавшие кадры консоль чинит сама; не помогло за четверть секунды — просим картинку целиком
        if self.broken.is_some_and(|b| now.duration_since(b) > Duration::from_millis(250)) && self.asked.is_none_or(|a| now.duration_since(a) > Duration::from_millis(600)) {
            self.asked = Some(now);
            o.push(Act::Refresh);
        }
        o
    }
    fn fail(&mut self, now: Instant) { self.lost += 1; self.broken.get_or_insert(now); }
    fn give(&mut self, mut p: Part, now: Instant, o: &mut Vec<Act>) {
        let next = self.ok.wrapping_add(1);
        if gt16(p.index, next) && !(self.last.is_none() && p.index == 1) && self.last.is_none_or(|l| p.index != l.wrapping_add(1)) {
            o.push(Act::Corrupt(next, p.index.wrapping_sub(1)));
            if let Some(l) = self.last { self.lost += p.index.wrapping_sub(l).wrapping_sub(1) as u64 }
        }
        self.last = Some(p.index);
        if p.src < p.k {
            if !fec::decode(&mut p.buf, p.size, p.k, p.m, &p.have) { o.push(Act::Corrupt(next, p.index)); return self.fail(now) }
            self.fixed += 1;
        }
        let mut data = Vec::with_capacity(p.k * p.size);
        for i in 0..p.k {
            let u = &p.buf[i * p.size..(i + 1) * p.size];
            let pad = u16::from_be_bytes([u[0], u[1]]) as usize;
            if pad + 2 <= p.size { data.extend_from_slice(&u[2..p.size - pad]) }
        }
        let mut head = None;
        if self.cur != Some(p.profile) {
            let Some(f) = self.profiles.get(p.profile).cloned() else { return self.fail(now) };
            self.cur = Some(p.profile);
            self.bits.header(&f.head);
            head = Some(f);
        }
        let mut key = false;
        if let Some((kind, back)) = self.bits.slice(&data) {
            key = kind == Kind::I;
            if let (Kind::P, Some(back)) = (kind, back) {
                let has = |s: &Self, b: u32| s.refs.contains(&p.index.wrapping_sub(b as u16 + 1));
                if !has(self, back) {
                    let other = (back + 1..16).find(|b| has(self, *b));
                    if !other.is_some_and(|b| self.bits.redirect(&mut data, b)) {
                        if head.is_some() { self.cur = None }
                        return self.fail(now);
                    }
                }
            }
        }
        self.ok = p.index;
        self.broken = None; self.asked = None;
        self.refs.push_back(p.index);
        if self.refs.len() > 16 { self.refs.pop_front(); }
        self.shown += 1;
        o.push(Act::Show(Frame { data, head, first: p.first, done: now, index: p.index, key }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn split(frame: &[u8], unit: usize, m: usize) -> (Vec<Vec<u8>>, usize) {
        let k = frame.len().div_ceil(unit - 2);
        let mut src = vec![0u8; k * unit];
        for (i, c) in frame.chunks(unit - 2).enumerate() {
            let u = &mut src[i * unit..(i + 1) * unit];
            u[..2].copy_from_slice(&((unit - 2 - c.len()) as u16).to_be_bytes());
            u[2..2 + c.len()].copy_from_slice(c);
        }
        let par = fec::encode(&src, unit, k, m);
        let mut o: Vec<Vec<u8>> = src.chunks(unit).map(|u| { let p = u16::from_be_bytes([u[0], u[1]]) as usize; u[..unit - p].to_vec() }).collect();
        o.extend(par.chunks(unit).map(|c| c.to_vec()));
        (o, m)
    }
    #[test]
    fn losses_and_order() {
        let mut f = Frames::new(true, vec![Profile { width: 1, height: 1, head: Arc::new(vec![]) }]);
        let t = Instant::now();
        let body = |i: usize| (0..3000 + i * 7).map(|x| (x * 31 + i) as u8 | 1).collect::<Vec<u8>>();
        let mut shown = vec![]; let mut corrupt = vec![];
        for i in 1..=6usize {
            let (u, m) = split(&body(i), 500, 3);
            let mut order: Vec<usize> = (0..u.len()).collect();
            if i == 2 { order.reverse() }                       // пришли задом наперёд
            if i == 3 { order.retain(|x| ![0, 4, 5].contains(x)) } // потери чинятся
            if i == 4 { order.truncate(3) }                     // безнадёжен
            for x in order {
                for a in f.put(Unit { frame: i as u16, unit: x, total: u.len(), fec: m, profile: 0, data: &u[x] }, t) {
                    match a { Act::Show(s) => { assert_eq!(s.data, body(s.index as usize)); shown.push(s.index) } Act::Corrupt(a, b) => corrupt.push((a, b)), _ => {} }
                }
            }
        }
        assert_eq!(shown, [1, 2, 3, 5, 6]);
        assert_eq!(corrupt, [(4, 4)]);
        assert!(f.fixed >= 1 && f.lost == 1);
    }
}
