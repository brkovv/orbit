//! Поток: свой протокол поверх UDP 9296 (takion v12), рукопожатие, видео и звук, кнопки. По chiaki-ng, lib/src/{takion,streamconnection,feedback*}.c.
use crate::crypt::{self, gt32, Ecdh, Gk, KeyPos, Rp};
use crate::ctrl::{Codec, Want};
use crate::frames::{Act, Frame, Frames, Profile, Unit};
use crate::pad::Pad;
use crate::proto::{self, W};
use std::collections::{BTreeMap, VecDeque};
use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Default, Debug)]
pub struct Stats { pub rtt: f32, pub mbit: f32, pub fps: f32, pub loss: f32, pub lost: u64, pub fixed: u64, pub build: f32 }
pub enum Event { Connected }
pub enum Sound { Head { channels: u8, rate: u32, frame: u32 }, Data(u16, Vec<u8>) }
pub struct Sinks { pub video: Sender<Frame>, pub sound: Sender<Sound>, pub news: Sender<Event> }

const RWND: u32 = 0x19000;
pub fn be16(b: &[u8], i: usize) -> u16 { u16::from_be_bytes([b[i], b[i + 1]]) }
pub fn be32(b: &[u8], i: usize) -> u32 { u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]) }
/// Где в пакете подпись и положение ключа.
fn marks(kind: u8) -> Option<(usize, usize)> { match kind & 15 { 0 => Some((5, 9)), 2 | 3 => Some((0xa, 0xe)), 5 => Some((7, 0xb)), _ => None } }
/// Подпись пакета; в самом пакете поле подписи обнуляется.
pub fn sign(gk: &mut Gk, b: &mut [u8], pos: u64) -> Option<[u8; 4]> {
    let (m, k) = marks(*b.first()?)?;
    if b.len() < k + 4 { return None }
    b[m..m + 4].fill(0);
    let hide = matches!(b[0] & 15, 0 | 5);
    let keep: [u8; 4] = b[k..k + 4].try_into().unwrap();
    if hide { b[k..k + 4].fill(0) }
    let t = gk.gmac(pos, b);
    b[k..k + 4].copy_from_slice(&keep);
    Some(t)
}
pub fn control(tag: u32, pos: u64, chunk: u8, flags: u8, body: &[u8]) -> Vec<u8> {
    let mut b = vec![0u8];
    b.extend_from_slice(&tag.to_be_bytes()); b.extend_from_slice(&[0; 4]); b.extend_from_slice(&(pos as u32).to_be_bytes());
    b.extend_from_slice(&[chunk, flags]); b.extend_from_slice(&(body.len() as u16 + 4).to_be_bytes());
    b.extend_from_slice(body);
    b
}

/// Отправляющая сторона: общая для сетевого потока и потока кнопок.
pub struct Out { s: UdpSocket, gk: Option<Gk>, pos: u64, tag: u32, seq: u32, wait: VecDeque<(u32, Vec<u8>, Instant, Instant, u32)>, rtt: f32 }
impl Out {
    pub fn new(s: UdpSocket, tag: u32, seq: u32) -> Out { Out { s, gk: None, pos: 0, tag, seq, wait: VecDeque::new(), rtt: 0.0 } }
    pub fn arm(&mut self, gk: Gk) { self.gk = Some(gk) }
    fn step(&mut self, n: usize) -> u64 { if self.gk.is_none() { return 0 } let p = self.pos; self.pos += (n + n % 16) as u64; p }
    fn seal(&mut self, b: &mut [u8], pos: u64) {
        if let (Some(gk), Some((m, _))) = (&mut self.gk, marks(b[0])) { if let Some(t) = sign(gk, b, pos) { b[m..m + 4].copy_from_slice(&t) } }
        let _ = self.s.send(b);
    }
    pub fn data(&mut self, flags: u8, channel: u16, body: &[u8], more: bool) {
        let pos = self.step(body.len());
        let mut p = self.seq.to_be_bytes().to_vec();
        p.extend_from_slice(&channel.to_be_bytes()); p.extend_from_slice(&[0, 0]);
        if !more { p.push(0) }
        p.extend_from_slice(body);
        let mut b = control(self.tag, pos, 0, flags, &p);
        self.seal(&mut b, pos);
        let now = Instant::now();
        self.wait.push_back((self.seq, b, now, now, 0));
        self.seq = self.seq.wrapping_add(1);
    }
    fn say(&mut self, channel: u16, m: W) { self.data(1, channel, &m.0, false) }
    pub fn ack(&mut self, seq: u32) {
        let pos = self.step(29);
        let mut p = seq.to_be_bytes().to_vec();
        p.extend_from_slice(&RWND.to_be_bytes()); p.extend_from_slice(&[0; 4]);
        let mut b = control(self.tag, pos, 3, 0, &p);
        self.seal(&mut b, pos);
    }
    fn acked(&mut self, seq: u32) {
        while self.wait.front().is_some_and(|w| !gt32(w.0, seq)) {
            let w = self.wait.pop_front().unwrap();
            if w.0 == seq && w.4 == 0 { let ms = w.2.elapsed().as_secs_f32() * 1000.0; self.rtt = if self.rtt == 0.0 { ms } else { self.rtt * 0.7 + ms * 0.3 } }
        }
    }
    fn again(&mut self) -> bool {
        for w in self.wait.iter_mut().filter(|w| w.3.elapsed() > Duration::from_millis(200)) {
            w.3 = Instant::now(); w.4 += 1;
            if w.4 > 25 { return false }
            let _ = self.s.send(&w.1);
        }
        true
    }
    pub fn congestion(&mut self, received: u16, lost: u16) {
        let pos = self.step(15);
        let mut b = vec![5u8, 0, 0];
        b.extend_from_slice(&received.to_be_bytes()); b.extend_from_slice(&lost.to_be_bytes()); b.extend_from_slice(&[0; 4]); b.extend_from_slice(&(pos as u32).to_be_bytes());
        self.seal(&mut b, pos);
    }
    fn feedback(&mut self, kind: u8, seq: u16, count: u8, body: &[u8]) {
        if self.gk.is_none() { return }
        let pos = self.step(body.len() + 16);
        let gk = self.gk.as_mut().unwrap();
        let mut b = vec![kind];
        b.extend_from_slice(&seq.to_be_bytes()); b.push(count); b.extend_from_slice(&(pos as u32).to_be_bytes()); b.extend_from_slice(&[0; 4]);
        let mut e = body.to_vec();
        gk.crypt(pos + 16, &mut e);
        b.extend_from_slice(&e);
        let t = gk.gmac(pos, &b);
        b[8..12].copy_from_slice(&t);
        let _ = self.s.send(&b);
    }
    pub fn bye(&mut self) { self.say(1, W::kind(8).msg(10, W::default().bytes(1, b"Client Disconnecting"))) }
}

/// Пересылка кнопок: каждое нажатие отдельным событием с повторами, наклоны и стики — состоянием.
pub struct Buttons { prev: Pad, sent: Option<Pad>, state: u16, hist: VecDeque<Vec<u8>>, seq: u16, at: Instant, tail: Option<(Instant, usize, u16, u8, Vec<u8>)> }
impl Buttons {
    pub fn new() -> Buttons { Buttons { prev: Pad::default(), sent: None, state: 0, hist: VecDeque::new(), seq: 0, at: Instant::now(), tail: None } }
    pub fn send(&mut self, now: &Pad, out: &mut Out) {
        for e in now.events(&self.prev) {
            self.hist.push_front(e);
            self.hist.truncate(16);
            let body: Vec<u8> = self.hist.iter().flatten().copied().collect();
            let n = self.hist.len() as u8 - 1;
            out.feedback(1, self.seq, n, &body);
            self.tail = Some((Instant::now(), 0, self.seq, n, body));
            self.seq = self.seq.wrapping_add(1);
            self.hist.truncate(8);
        }
        self.prev = now.clone();
        if let Some((t, i, seq, n, body)) = &mut self.tail {
            if t.elapsed() >= Duration::from_millis([20, 50, 100, 200][*i]) {
                out.feedback(1, *seq, *n, body);
                *i += 1; if *i == 4 { self.tail = None }
            }
        }
        if self.sent.as_ref().is_none_or(|s| !s.same_motion(now)) || self.at.elapsed() >= Duration::from_millis(200) {
            out.feedback(6, self.state, 0, &now.state());
            self.state = self.state.wrapping_add(1);
            self.sent = Some(now.clone()); self.at = Instant::now();
        }
    }
}

pub struct Av<'a> { pub video: bool, pub index: u16, pub frame: u16, pub unit: usize, pub total: usize, pub fec: u16, pub stream: usize, pub haptics: bool, pub data: &'a mut [u8] }
pub fn av(b: &mut [u8]) -> Option<Av<'_>> {
    let video = b[0] & 15 == 2;
    let nalu = b[0] >> 4 & 1 == 1;
    let head = if video { 0x17 } else { 0x13 };
    if b.len() < 1 + head + 1 { return None }
    let d = be32(b, 5);
    let (unit, total, fec) = if video { (d >> 21 & 0x7ff, (d >> 10 & 0x7ff) + 1, d & 0x3ff) } else { (d >> 24, (d >> 16 & 0xff) + 1, d & 0xffff) };
    let mut at = 1 + 0x11 + if video { 3 } else { 1 } + if nalu { 3 } else { 0 };
    let stream = if video { (b[1 + 0x11 + 2] >> 5) as usize } else { 0 };
    let mut haptics = false;
    if !video { haptics = *b.get(at)? == 2; at += 1 }
    if at >= b.len() { return None }
    Some(Av { video, index: be16(b, 1), frame: be16(b, 3), unit: unit as usize, total: total as usize, fec: fec as u16, stream, haptics, data: &mut b[at..] })
}

pub fn spec(w: &Want, key: &[u8; 16], mtu: u32, rtt: u32) -> String {
    let codec = if w.codec == Codec::H264 { "avc" } else { "hevc" };
    let range = if w.codec == Codec::HevcHdr { "HDR" } else { "SDR" };
    format!("{{\"sessionId\":\"sessionId4321\",\"streamResolutions\":[{{\"resolution\":{{\"width\":{},\"height\":{}}},\"maxFps\":{},\"score\":10}}],\"network\":{{\"bwKbpsSent\":{},\"bwLoss\":0.001000,\"mtu\":{mtu},\"rtt\":{rtt},\"ports\":[53,2053]}},\"slotId\":1,\"appSpecification\":{{\"minFps\":30,\"minBandwidth\":0,\"extTitleId\":\"ps3\",\"version\":1,\"timeLimit\":1,\"startTimeout\":100,\"afkTimeout\":100,\"afkTimeoutDisconnect\":100}},\"konan\":{{\"ps3AccessToken\":\"accessToken\",\"ps3RefreshToken\":\"refreshToken\"}},\"requestGameSpecification\":{{\"model\":\"bravia_tv\",\"platform\":\"android\",\"audioChannels\":\"5.1\",\"language\":\"sp\",\"acceptButton\":\"X\",\"connectedControllers\":[\"xinput\",\"ds3\",\"ds4\"],\"yuvCoefficient\":\"bt601\",\"videoEncoderProfile\":\"hw4.1\",\"audioEncoderProfile\":\"audio1\",\"adaptiveStreamMode\": \"resize\"}},\"userProfile\":{{\"onlineId\":\"psnId\",\"npId\":\"npId\",\"region\":\"US\",\"languagesUsed\":[\"en\",\"jp\"]}},\"videoCodec\":\"{codec}\",\"dynamicRange\":\"{range}\",\"handshakeKey\":\"{}\"}}",
        w.width, w.height, w.fps, w.kbps, crypt::b64(key))
}

/// Пакет или None. Мимолётные ошибки сети не рвут сеанс: если связи правда нет, это покажет тишина.
fn receive(s: &UdpSocket, b: &mut [u8], ms: i32) -> Option<usize> {
    for wait in [true, false] {
        match s.recv(b) {
            Ok(n) => return Some(n),
            Err(e) if e.kind() == ErrorKind::WouldBlock => { if !wait || !crate::http::ready(s, ms) { return None } }
            Err(_) => { std::thread::sleep(Duration::from_millis(1)); return None }
        }
    }
    None
}
/// Ответ нужного вида, адресованный нам: возвращает полезную часть.
fn message(b: &[u8], tag: u32) -> Option<(u8, u8, &[u8])> {
    if b.len() < 17 || b[0] & 15 != 0 || be32(b, 1) != tag || b.len() != 1 + 12 + be16(b, 15) as usize || be16(b, 15) < 4 { return None }
    Some((b[13], b[14], &b[17..]))
}
fn buffer(s: &UdpSocket, bytes: i32) {
    use std::os::windows::io::AsRawSocket;
    use windows::Win32::Networking::WinSock::*;
    unsafe { setsockopt(SOCKET(s.as_raw_socket() as usize), SOL_SOCKET, SO_RCVBUF, Some(&bytes.to_ne_bytes())); setsockopt(SOCKET(s.as_raw_socket() as usize), SOL_SOCKET, SO_SNDBUF, Some(&(1i32 << 20).to_ne_bytes())); }
}

pub struct Link { pub out: Mutex<Option<Out>>, pub stats: Mutex<Stats>, pub stop: AtomicBool, /// Консоль сама закончила сеанс: подключаться снова не нужно.
    pub over: AtomicBool, pub refresh: AtomicBool }
impl Link { pub fn new() -> Arc<Link> { Arc::new(Link { out: Mutex::new(None), stats: Mutex::new(Stats::default()), stop: AtomicBool::new(false), refresh: AtomicBool::new(false), over: AtomicBool::new(false) }) } }

/// Ведёт поток до конца; возвращает причину завершения.
pub fn run(at: SocketAddr, rp: &Rp, session: &str, want: &Want, link: &Link, sinks: &Sinks) -> Result<(), String> {
    let any: SocketAddr = if at.is_ipv4() { "0.0.0.0:0".parse().unwrap() } else { "[::]:0".parse().unwrap() };
    let s = UdpSocket::bind(any).map_err(|e| e.to_string())?;
    buffer(&s, 4 << 20);
    s.connect(at).map_err(|e| e.to_string())?;
    s.set_nonblocking(true).map_err(|e| e.to_string())?;
    let me = crypt::rand32();
    let mut b = vec![0u8; 65536];
    let stopped = || link.stop.load(Ordering::Relaxed);

    // рукопожатие: INIT → INIT_ACK → COOKIE → COOKIE_ACK
    let mut init = me.to_be_bytes().to_vec();
    init.extend_from_slice(&RWND.to_be_bytes()); init.extend_from_slice(&[0, 0x64, 0, 0x64]); init.extend_from_slice(&me.to_be_bytes());
    let ask = |b: &mut [u8], m: Vec<u8>, want: u8| -> Result<Vec<u8>, String> {
        for _ in 0..5 {
            let _ = s.send(&m);
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(1000) {
                if stopped() { return Err(String::new()) }
                if let Some(n) = receive(&s, b, 100) { if let Some((k, _, p)) = message(&b[..n], me) { if k == want { return Ok(p.to_vec()) } } }
            }
        }
        Err("Консоль не открыла поток. Возможно, его блокирует сеть или брандмауэр".into())
    };
    let r = ask(&mut b, control(0, 0, 1, 0, &init), 2)?;
    if r.len() < 48 { return Err("Консоль прислала неверное рукопожатие".into()) }
    let tag = be32(&r, 0);
    ask(&mut b, control(tag, 0, 0xa, 0, &r[16..48]), 0xb)?;
    let mut next = tag; // номера сообщений консоли идут от её метки
    *link.out.lock().unwrap() = Some(Out::new(s.try_clone().map_err(|e| e.to_string())?, tag, me));
    let out = |f: &mut dyn FnMut(&mut Out)| { if let Some(o) = link.out.lock().unwrap().as_mut() { f(o) } };

    // BIG: просим поток
    let mut hs = [0u8; 16];
    crypt::random(&mut hs);
    let ec = Ecdh::new().ok_or("Windows не смогла создать ключи обмена")?;
    let public = ec.public().ok_or("Windows не смогла создать ключи обмена")?;
    let mtu = 1454usize;
    let mut text = spec(want, &hs, mtu as u32, 1).into_bytes();
    text.push(0);
    let mut mask = vec![0u8; text.len()];
    rp.encrypt(0, &mut mask);
    for (t, m) in text.iter_mut().zip(&mask) { *t ^= m }
    let big = W::kind(0).msg(2, W::default().int(1, 12).bytes(2, session.as_bytes()).bytes(3, crypt::b64(&text).as_bytes()).bytes(4, &[0; 4]).bytes(5, &public).bytes(6, &crypt::hmac(&hs, &public))).0;
    let room = mtu - 50;
    let first = (room - 26).min(big.len());
    let parts: Vec<&[u8]> = std::iter::once(&big[..first]).chain(big[first..].chunks(room - 25)).collect();
    for (i, p) in parts.iter().enumerate() { out(&mut |o| o.data((i + 1 == parts.len()) as u8, 1, p, i > 0)) }

    let begin = Instant::now();
    let (mut gk, mut keypos): (Option<Gk>, _) = (None, KeyPos::default());
    let mut queue: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    let mut early: Vec<Vec<u8>> = vec![];       // видео и звук, пришедшие раньше ключей
    let mut info: Option<Vec<u8>> = None;       // описание потока, пришедшее раньше ключей
    let mut frames: Option<Frames> = None;
    let mut felt = None::<u16>;
    let mut why: Option<Result<(), String>> = None;
    let (mut beat, mut report, mut second) = (begin, begin, begin);
    let (mut top, mut got, mut all): (Option<u16>, u32, u32) = (None, 0, 0);
    let (mut bytes, mut shown, mut build, mut quiet, mut loss) = (0usize, 0u32, 0f32, begin, (0u32, 0u32));

    while why.is_none() {
        if stopped() { why = Some(Ok(())); break }
        let n = receive(&s, &mut b, 4);
        let now = Instant::now();
        let mut todo: Vec<Vec<u8>> = vec![];
        if let Some(n) = n { quiet = now; bytes += n; todo.push(b[..n].to_vec()) }
        let mut ready = false;
        while let Some(mut p) = todo.pop() {
            if p.is_empty() { continue }
            let kind = p[0] & 15;
            let mut pos = 0;
            if let Some(g) = gk.as_mut() {
                let Some((m, k)) = marks(kind) else { continue };
                if p.len() < k + 4 { continue }
                pos = keypos.full(be32(&p, k));
                let was: [u8; 4] = p[m..m + 4].try_into().unwrap();
                if sign(g, &mut p, pos) != Some(was) { continue }
                keypos.commit(pos);
            }
            match kind {
                0 => {
                    let Some((chunk, _, d)) = message(&p, me) else { continue };
                    match chunk {
                        0 if d.len() >= 9 => {
                            let seq = be32(d, 0);
                            if seq == next || (gt32(seq, next) && seq.wrapping_sub(next) < 64) { queue.insert(seq, d.to_vec()); }
                            let mut moved = !gt32(seq, next) && seq != next; // повтор уже полученного — подтвердить ещё раз
                            while let Some(d) = queue.remove(&next) {
                                next = next.wrapping_add(1); moved = true;
                                let body = &d[9..];
                                match d[8] {
                                    k @ (7 | 9 | 11) => if let Some(j) = crate::feel::message(k, body) { crate::feel::send(j) },
                                    0 => {
                                        let Some(m) = proto::read(body) else { continue };
                                        match proto::int(&m, 1) {
                                            Some(8) => {
                                                let r = proto::sub(&m, 10).and_then(proto::read).and_then(|r| proto::sub(&r, 1).map(|t| String::from_utf8_lossy(t).to_string())).unwrap_or_default();
                                                link.over.store(true, Ordering::Relaxed);
                                                why = Some(Err(format!("Консоль завершила сеанс{}", if r.is_empty() { String::new() } else { format!(" ({r})") })));
                                            }
                                            Some(1) if gk.is_none() => {
                                                let q = proto::sub(&m, 3).and_then(proto::read).unwrap_or_default();
                                                if proto::int(&q, 4) != Some(1) || proto::int(&q, 3) != Some(1) { why = Some(Err("Консоль не приняла условия потока".into())); continue }
                                                let (Some(key), Some(sig)) = (proto::sub(&q, 8), proto::sub(&q, 9)) else { why = Some(Err("Консоль не прислала ключ".into())); continue };
                                                let secret = if crypt::hmac(&hs, key)[..] == *sig { ec.secret(key) } else { None };
                                                let Some(secret) = secret else { why = Some(Err("Ключ консоли не прошёл проверку".into())); continue };
                                                gk = Some(Gk::new(3, &hs, &secret));
                                                out(&mut |o| o.arm(Gk::new(2, &hs, &secret)));
                                                ready = true;
                                            }
                                            Some(13) if frames.is_none() => { info = Some(body.to_vec()); ready = true }
                                            _ => {}
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            if moved { let last = next.wrapping_sub(1); out(&mut |o| o.ack(last)) }
                        }
                        3 if d.len() >= 12 => { let seq = be32(d, 0); out(&mut |o| o.acked(seq)) }
                        _ => {}
                    }
                }
                2 | 3 => {
                    if gk.is_none() || frames.is_none() { if early.len() < 256 { early.push(p) } continue }
                    let Some(v) = av(&mut p) else { continue };
                    gk.as_ref().unwrap().crypt(pos + 16, v.data);
                    if v.video {
                        got += 1;
                        match top { Some(t) if !crypt::gt16(v.index, t) => {} Some(t) => { all += v.index.wrapping_sub(t) as u32; top = Some(v.index) } None => { all += 1; top = Some(v.index) } }
                        let acts = frames.as_mut().unwrap().put(Unit { frame: v.frame, unit: v.unit, total: v.total, fec: v.fec as usize, profile: v.stream, data: v.data }, now);
                        act(acts, &out, sinks, &mut shown, &mut build);
                    } else {
                        let (size, src, spare) = ((v.fec >> 8) as usize, (v.fec & 15) as usize, (v.fec >> 4 & 15) as usize);
                        if size == 0 || src + spare != v.total || v.data.len() != size * v.total { continue }
                        if v.haptics {
                            for i in 0..src {
                                let f = v.frame.wrapping_add(i as u16);
                                if felt.is_none_or(|n| crypt::gt16(f, n)) { felt = Some(f); crate::feel::send(crate::feel::wave(&v.data[i * size..(i + 1) * size])) }
                            }
                            continue
                        }
                        for i in 0..v.total {
                            // запасные куски повторяют прошлые кусочки звука
                            let f = if i < src { v.frame.wrapping_add(i as u16) } else { v.frame.wrapping_sub(spare as u16).wrapping_add((i - src) as u16) };
                            let _ = sinks.sound.send(Sound::Data(f, v.data[i * size..(i + 1) * size].to_vec()));
                        }
                    }
                }
                _ => {}
            }
        }
        if ready && gk.is_some() {
            if let Some(d) = info.take() {
                match describe(&d) {
                    Some((profiles, head)) => {
                        frames = Some(Frames::new(want.codec != Codec::H264, profiles));
                        let _ = sinks.sound.send(Sound::Head { channels: head[0], rate: be32(&head, 2), frame: be32(&head, 6) });
                        out(&mut |o| {
                            o.say(9, W::kind(14));
                            o.say(1, W::kind(21).msg(22, W::default().int(2, 1).int(3, 6)));
                            o.say(1, W::kind(13).msg(15, W::default().bytes(2, &[1, 16, 0, 0, 0xbb, 0x80, 0, 0, 1, 0xe0, 0, 0, 0, 1])));
                        });
                        let _ = sinks.news.send(Event::Connected);
                        crate::journal::note("поток открыт");
                        beat = now;
                        // отложенные пакеты проходят проверку заново
                        let g = gk.as_mut().unwrap();
                        for mut p in std::mem::take(&mut early) {
                            let (m, k) = (0xa, 0xe);
                            if p.len() < k + 4 { continue }
                            let pos = keypos.full(be32(&p, k));
                            let was: [u8; 4] = p[m..m + 4].try_into().unwrap();
                            if was != [0; 4] && sign(g, &mut p, pos) != Some(was) { continue }
                            let Some(v) = av(&mut p) else { continue };
                            if !v.video { continue }
                            g.crypt(pos + 16, v.data);
                            top = Some(v.index);
                            let acts = frames.as_mut().unwrap().put(Unit { frame: v.frame, unit: v.unit, total: v.total, fec: v.fec as usize, profile: v.stream, data: v.data }, now);
                            act(acts, &out, sinks, &mut shown, &mut build);
                        }
                    }
                    None => why = Some(Err("Консоль прислала непонятное описание потока".into())),
                }
            }
        }
        if frames.is_none() && begin.elapsed() > Duration::from_secs(8) { why = Some(Err("Консоль не начала поток".into())) }
        if quiet.elapsed() > Duration::from_secs(4) { why = Some(Err("Связь с консолью потеряна".into())) }
        if let Some(f) = frames.as_mut() {
            if n.is_none() { let a = f.drain(now); act(a, &out, sinks, &mut shown, &mut build) }
            if link.refresh.swap(false, Ordering::Relaxed) { out(&mut |o| o.say(2, W::kind(25))) }
            if beat.elapsed() > Duration::from_secs(1) { beat = now; out(&mut |o| o.say(1, W::kind(3))) }
            if report.elapsed() > Duration::from_millis(200) {
                report = now;
                let lost = all.saturating_sub(got);
                loss.0 += lost; loss.1 += all;
                // сообщаем не больше 5% потерь, иначе консоль резко снижает качество
                let told = lost.min((got + lost) / 20);
                let (r, l) = ((got + lost - told).min(65535) as u16, told as u16);
                out(&mut |o| o.congestion(r, l));
                got = 0; all = 0;
            }
            if second.elapsed() > Duration::from_secs(1) {
                let t = second.elapsed().as_secs_f32();
                second = now;
                let mut rtt = 0.0;
                out(&mut |o| rtt = o.rtt);
                *link.stats.lock().unwrap() = Stats { rtt, mbit: bytes as f32 * 8.0 / 1e6 / t, fps: shown as f32 / t, loss: if loss.1 > 0 { loss.0 as f32 * 100.0 / loss.1 as f32 } else { 0.0 }, lost: f.lost, fixed: f.fixed, build: if shown > 0 { build / shown as f32 } else { 0.0 } };
                bytes = 0; shown = 0; build = 0.0; loss = (0, 0);
            }
        }
        let mut alive = true;
        out(&mut |o| alive = o.again());
        if !alive && why.is_none() { why = Some(Err("Консоль перестала отвечать".into())) }
    }
    // прощаемся, пока консоль не подтвердит: иначе она ещё долго считает дистанционную игру занятой
    out(&mut |o| o.bye());
    let (t, mut again) = (Instant::now(), Instant::now());
    let mut heard = false;
    while t.elapsed() < Duration::from_millis(1500) {
        if let Some(n) = receive(&s, &mut b, 10) {
            if b[0] & 15 == 0 { if let Some((3, _, p)) = message(&b[..n], me) { if p.len() >= 4 { let q = be32(p, 0); out(&mut |o| o.acked(q)) } } }
        }
        let left = link.out.lock().unwrap().as_ref().is_some_and(|o| !o.wait.is_empty());
        if !left { heard = true; break }
        if again.elapsed() > Duration::from_millis(60) { again = Instant::now(); out(&mut |o| for w in &o.wait { let _ = o.s.send(&w.1); }) }
    }
    crate::journal::note(format!("прощание {} за {} мс", if heard { "подтверждено" } else { "НЕ подтверждено" }, t.elapsed().as_millis()));
    *link.out.lock().unwrap() = None;
    why.unwrap_or(Ok(()))
}
fn act(a: Vec<Act>, out: &dyn Fn(&mut dyn FnMut(&mut Out)), sinks: &Sinks, shown: &mut u32, build: &mut f32) {
    for a in a {
        match a {
            Act::Show(f) => { *shown += 1; *build += f.done.duration_since(f.first).as_secs_f32() * 1000.0; let _ = sinks.video.send(f); }
            Act::Corrupt(x, y) => out(&mut |o| o.say(2, W::kind(5).msg(6, W::default().int(1, x as u32).int(2, y as u32)))),
            Act::Refresh => out(&mut |o| o.say(2, W::kind(25))),
        }
    }
}
fn describe(d: &[u8]) -> Option<(Vec<Profile>, Vec<u8>)> {
    let m = proto::read(d)?;
    let i = proto::read(proto::sub(&m, 15)?)?;
    let head = proto::sub(&i, 2)?.to_vec();
    if head.len() != 14 { return None }
    let p: Vec<Profile> = i.iter().filter(|f| f.id == 1).filter_map(|f| {
        let r = proto::read(f.bytes)?;
        Some(Profile { width: proto::int(&r, 1)?, height: proto::int(&r, 2)?, head: Arc::new(proto::sub(&r, 3)?.to_vec()) })
    }).collect();
    if p.is_empty() { None } else { Some((p, head)) }
}
