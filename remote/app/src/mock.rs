//! Поддельная консоль для проверок без PS5: отвечает по тому же протоколу и умеет терять и путать пакеты.
use crate::crypt::{self, Ecdh, Gk, Rp};
use crate::fec;
use crate::find::Paired;
use crate::play::Ports;
use crate::proto::{self, W};
use crate::stream::{be16, be32, control, sign};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default, Debug)]
pub struct Seen { pub spec: String, pub events: Vec<u8>, pub states: u32, pub corrupt: u32, pub idr: u32, pub bad: u32, pub beats: u32, pub bye: bool, pub pin: String, pub ctrl: Vec<u16>, pub congestion: u32, /// Канал управления закрыт как положено, а не оборван.
    pub clean: bool }
pub struct Feed { pub head: Vec<u8>, pub frames: Vec<Vec<u8>>, pub sound: Vec<Vec<u8>>, pub width: u32, pub height: u32, pub fps: f32, pub loss: u32, pub swap: bool, pub pin: bool, pub repeat: bool }
pub const NONCE: [u8; 16] = [9, 8, 7, 200, 5, 4, 3, 2, 1, 0, 11, 22, 33, 44, 55, 66];
pub fn paired() -> Paired { Paired { name: "Проверка".into(), mac: "aabbccddeeff".into(), regist: "3132333461626364".into(), key: "000102030405060708090a0b0c0d0e0f".into(), ps5: true, ip: "127.0.0.1".into() } }

/// Чем занята консоль: 0 — работает, 1 — пропала связь, 2 — прощается, 3 — спит, 4 — занята.
pub static MODE: AtomicU8 = AtomicU8::new(0);
static RST: AtomicU8 = AtomicU8::new(0);
/// Сколько раз в этом режиме просили сеанс: второй раз консоль отвечает «занято».
pub static GIVEN: AtomicU8 = AtomicU8::new(0);
pub static WOKEN: AtomicU8 = AtomicU8::new(0);
/// Спящая консоль: ждёт правильный сигнал пробуждения и просыпается не сразу.
#[cfg(feature = "mock")]
pub fn sleeper() {
    MODE.store(3, Relaxed);
    let u = UdpSocket::bind("127.0.0.1:9302").unwrap();
    std::thread::spawn(move || {
        let mut b = [0u8; 1500];
        loop {
            let Ok((n, _)) = u.recv_from(&mut b) else { continue };
            let t = String::from_utf8_lossy(&b[..n]).to_string();
            if t.starts_with("WAKEUP * HTTP/1.1\n") && t.contains(&format!("user-credential:{}\n", 0x1234abcdu32)) && WOKEN.fetch_add(1, Relaxed) == 1 { std::thread::spawn(|| { std::thread::sleep(Duration::from_secs(3)); MODE.store(0, Relaxed) }); }
        }
    });
}
fn head(s: &mut TcpStream) -> String {
    let (mut d, mut b) = (vec![], [0u8; 1]);
    while !d.ends_with(b"\r\n\r\n") { if s.read(&mut b).unwrap_or(0) == 0 { break } d.push(b[0]) }
    String::from_utf8_lossy(&d).to_string()
}
pub fn start(feed: Feed) -> (Ports, Arc<Mutex<Seen>>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let u = UdpSocket::bind("127.0.0.1:0").unwrap();
    let ports = Ports { ctrl: l.local_addr().unwrap().port(), stream: u.local_addr().unwrap().port() };
    let seen = Arc::new(Mutex::new(Seen::default()));
    let (a, b) = (seen.clone(), seen.clone());
    let pin = feed.pin;
    let key: [u8; 16] = crypt::unhex(&paired().key).unwrap().try_into().unwrap();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let Ok(mut s) = s else { return };
            if !matches!(MODE.load(Relaxed), 0 | 4 | 5 | 6) { continue }
            // 6: сеанс выдан, а канал управления первые три раза обрывается, как у настоящей PS5
            if RST.load(Relaxed) > 0 && MODE.load(Relaxed) == 6 { RST.fetch_sub(1, Relaxed); std::thread::sleep(Duration::from_millis(20)); drop(s); continue }
            let h = head(&mut s);
            if MODE.load(Relaxed) == 4 { let _ = s.write_all(b"HTTP/1.1 403 Forbidden\r\nRP-Application-Reason: 80108b10\r\n\r\n"); continue }
            if h.contains("/sess/init") {
                if MODE.load(Relaxed) == 6 { if GIVEN.fetch_add(1, Relaxed) > 0 { let _ = s.write_all(b"HTTP/1.1 403 Forbidden\r\nRP-Application-Reason: 80108b10\r\n\r\n"); continue } RST.store(3, Relaxed) }
                let ok = h.contains("RP-Registkey: 3132333461626364\r\n");
                let _ = s.write_all(if ok { format!("HTTP/1.1 200 OK\r\nRP-Nonce: {}\r\nRP-Version: 1.0\r\n\r\n", crypt::b64(&NONCE)) } else { "HTTP/1.1 403 Forbidden\r\nRP-Application-Reason: 80108b10\r\n\r\n".into() }.as_bytes());
            } else if h.contains("/sess/ctrl") {
                let a = a.clone();
                std::thread::spawn(move || control_channel(s, h, Rp::auth(true, &NONCE, &key), pin, &a));
            }
        }
    });
    let port = ports.stream;
    std::thread::spawn(move || { let mut u = Some(u); loop {
        let s = match u.take() { Some(u) => u, None => match UdpSocket::bind(("127.0.0.1", port)) { Ok(u) => u, Err(_) => { std::thread::sleep(Duration::from_millis(20)); continue } } };
        // 5: управление открыто, а поток консоль ещё не даёт
        s.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        while MODE.load(Relaxed) == 5 { let _ = s.recv_from(&mut [0; 2048]); }
        s.set_read_timeout(None).unwrap();
        stream(s, &feed, Rp::auth(true, &NONCE, &key), &b);
        if !feed.repeat { return }
    } });
    (ports, seen)
}
fn control_channel(mut s: TcpStream, h: String, rp: Rp, pin: bool, seen: &Mutex<Seen>) {
    let get = |k: &str, n: u64| { let v = h.split(&format!("{k}: ")).nth(1).unwrap().split('\r').next().unwrap(); let mut d = crypt::unb64(v).unwrap(); rp.decrypt(n, &mut d); d };
    assert_eq!(&get("RP-Auth", 0)[..8], b"1234abcd");
    assert_eq!(get("RP-OSType", 2), b"Win10.0.0\0");
    assert_eq!(get("RP-StartBitrate", 3), [0; 4]);
    let mut t = vec![2u8; 16];
    let (mut out, mut inn) = (0u64, 5u64);
    rp.encrypt(out, &mut t); out += 1;
    let _ = s.write_all(format!("HTTP/1.1 200 OK\r\nRP-Server-Type: {}\r\n\r\n", crypt::b64(&t)).as_bytes());
    let mut send = |s: &mut TcpStream, k: u16, d: &[u8]| {
        let mut d = d.to_vec();
        if !d.is_empty() { rp.encrypt(out, &mut d); out += 1 }
        let mut b = (d.len() as u32).to_be_bytes().to_vec(); b.extend_from_slice(&k.to_be_bytes()); b.extend_from_slice(&[0, 0]); b.extend_from_slice(&d);
        s.write_all(&b).is_ok()
    };
    if pin { send(&mut s, 4, &[]); } else { send(&mut s, 0x33, b"\x4aabcdefghijklmnopqrstuvwxyz0123"); }
    let _ = s.set_read_timeout(Some(Duration::from_millis(500)));
    loop {
        let mut b = [0u8; 8];
        match s.read_exact(&mut b) {
            Ok(_) => {
                let mut d = vec![0u8; be32(&b, 0) as usize];
                if s.read_exact(&mut d).is_err() { return }
                if !d.is_empty() { rp.decrypt(inn, &mut d); inn += 1 }
                let k = be16(&b, 4);
                seen.lock().unwrap().ctrl.push(k);
                if k == 0x8004 {
                    let ok = d == b"1234";
                    seen.lock().unwrap().pin = String::from_utf8_lossy(&d).to_string();
                    if ok { send(&mut s, 5, &[0]); send(&mut s, 0x33, b"\x4aabcdefghijklmnopqrstuvwxyz0123"); } else { send(&mut s, 5, &[1]); send(&mut s, 4, &[]); }
                }
            }
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => { if !send(&mut s, 0xfe, &[]) { return } }
            Err(e) => { seen.lock().unwrap().clean = e.kind() == std::io::ErrorKind::UnexpectedEof; return }
        }
    }
}
struct Tx { u: UdpSocket, gk: Option<Gk>, pos: u64, tag: u32, seq: u32 }
impl Tx {
    fn step(&mut self, n: usize) -> u64 { if self.gk.is_none() { return 0 } let p = self.pos; self.pos += (n + n % 16) as u64; p }
    fn data(&mut self, m: W) { self.raw(0, &m.0) }
    fn raw(&mut self, kind: u8, m: &[u8]) {
        let pos = self.step(m.len());
        let mut p = self.seq.to_be_bytes().to_vec(); self.seq = self.seq.wrapping_add(1);
        p.extend_from_slice(&[0, 1, 0, 0, kind]); p.extend_from_slice(m);
        let mut b = control(self.tag, pos, 0, 1, &p);
        self.sealed(&mut b, 5, pos);
    }
    fn sealed(&mut self, b: &mut [u8], at: usize, pos: u64) {
        if let Some(g) = &mut self.gk { let t = sign(g, b, pos).unwrap(); b[at..at + 4].copy_from_slice(&t) }
        let _ = self.u.send(b);
    }
    fn av(&mut self, kind: u8, index: u16, frame: u16, word: u32, body: &[u8]) -> Vec<u8> {
        let video = kind == 0;
        let pos = self.step(body.len() + 16);
        let mut b = vec![if video { 2 } else { 3 }];
        b.extend_from_slice(&index.to_be_bytes()); b.extend_from_slice(&frame.to_be_bytes()); b.extend_from_slice(&word.to_be_bytes());
        b.push(if video { 3 } else { 5 }); b.extend_from_slice(&[0; 4]); b.extend_from_slice(&(pos as u32).to_be_bytes());
        b.extend_from_slice(&[0, kind, 0][..if video { 3 } else { 2 }]);
        let at = b.len();
        b.extend_from_slice(body);
        // у видео первые байты полезной части идут уже после трёх служебных
        let g = self.gk.as_mut().unwrap();
        g.crypt(pos + 16, &mut b[at..]);
        let t = sign(g, &mut b, pos).unwrap();
        b[10..14].copy_from_slice(&t);
        b
    }
}
fn stream(u: UdpSocket, f: &Feed, rp: Rp, seen: &Mutex<Seen>) {
    let mut b = vec![0u8; 4096];
    // рукопожатие
    // от прошлого сеанса могли остаться пакеты
    let peer = loop { if let Ok((33, p)) = u.recv_from(&mut b) { if b[0] == 0 && b[13] == 1 { break p } } };
    u.connect(peer).unwrap();
    let theirs = be32(&b, 17);
    let me = crypt::rand32();
    let mut p = me.to_be_bytes().to_vec(); p.extend_from_slice(&[0, 1, 0x90, 0, 0, 0x64, 0, 0x64]); p.extend_from_slice(&me.to_be_bytes()); p.extend_from_slice(&[7; 32]);
    u.send(&control(theirs, 0, 2, 0, &p)).unwrap();
    loop { let Ok(n) = u.recv(&mut b) else { return }; if b[13] == 0xa { assert_eq!(&b[17..n], &[7; 32]); break } }
    u.send(&control(theirs, 0, 0xb, 0, &[])).unwrap();
    let mut tx = Tx { u: u.try_clone().unwrap(), gk: None, pos: 0, tag: theirs, seq: me };
    let mut rx: Option<Gk> = None;
    u.set_nonblocking(true).unwrap();
    let nap = crate::app::Nap::new().unwrap();
    let (mut big, mut next, mut playing) = (vec![], theirs, None::<Instant>);
    let (mut index, mut sent, mut heard) = (0u16, 0usize, 0usize);
    let mut rnd = 12345u32;
    let mut random = move |n: u32| { rnd ^= rnd << 13; rnd ^= rnd >> 17; rnd ^= rnd << 5; rnd % n };
    let (mut quiet, mut lose) = (Instant::now(), f.loss > 0);
    loop {
        if quiet.elapsed() > Duration::from_secs(3) || MODE.load(Relaxed) == 1 { return }
        if MODE.load(Relaxed) == 2 { tx.data(W::kind(8).msg(10, W::default().bytes(1, b"Bye"))); return }
        let got = u.recv(&mut b);
        if got.is_err() { nap.wait(Duration::from_micros(300)) }
        if let Ok(n) = got {
            quiet = Instant::now();
            let mut p = b[..n].to_vec();
            let (m, k) = match p[0] { 0 => (5, 9), 5 => (7, 11), 1 | 6 => (8, 4), _ => { seen.lock().unwrap().bad += 1; continue } };
            let pos = be32(&p, k) as u64;
            if let Some(g) = &mut rx {
                let was = p[m..m + 4].to_vec();
                let t = if p[0] == 1 || p[0] == 6 { p[m..m + 4].fill(0); g.gmac(pos, &p) } else { sign(g, &mut p, pos).unwrap() };
                if t[..] != was[..] { seen.lock().unwrap().bad += 1; continue }
                if p[0] == 1 || p[0] == 6 { g.crypt(pos + 16, &mut p[12..]) }
            }
            // первое прощание теряется в сети: программа должна повторить
            if lose && p.windows(6).any(|w| w == b"Client") { lose = false; continue }
            let mut s = seen.lock().unwrap();
            match p[0] {
                5 => s.congestion += 1,
                6 => { assert_eq!((p.len(), p[12], p[39]), (40, 0xa0, 1)); s.states += 1 }
                1 => { let e = p[12..].to_vec(); s.events.extend_from_slice(&e[..if e[0] == 0x80 && e[1] >= 0x8c { 2 } else if e[0] == 0x80 { 3 } else { 5 }]) }
                0 if p[13] == 0 => {
                    let seq = be32(&p, 17);
                    if seq != next { continue }
                    next = next.wrapping_add(1);
                    let pos = tx.step(29);
                    let mut a = seq.to_be_bytes().to_vec(); a.extend_from_slice(&[0, 1, 0x90, 0, 0, 0, 0, 0]);
                    let mut a = control(theirs, pos, 3, 0, &a);
                    tx.sealed(&mut a, 5, pos);
                    if rx.is_none() {
                        big.extend_from_slice(&p[if big.is_empty() { 26 } else { 25 }..]);
                        if p[14] & 1 == 0 { continue }
                        let m = proto::read(&big).unwrap();
                        let q = proto::read(proto::sub(&m, 2).unwrap()).unwrap();
                        let mut t = crypt::unb64(std::str::from_utf8(proto::sub(&q, 3).unwrap()).unwrap()).unwrap();
                        let mut mask = vec![0; t.len()]; rp.encrypt(0, &mut mask);
                        for (a, b) in t.iter_mut().zip(&mask) { *a ^= b }
                        let text = String::from_utf8(t).unwrap();
                        assert_eq!(proto::sub(&q, 2).unwrap(), b"abcdefghijklmnopqrstuvwxyz0123");
                        let hs: [u8; 16] = crypt::unb64(text.split("\"handshakeKey\":\"").nth(1).unwrap().split('"').next().unwrap()).unwrap().try_into().unwrap();
                        s.spec = text.trim_end_matches('\0').to_string();
                        let key = proto::sub(&q, 5).unwrap();
                        assert_eq!(crypt::hmac(&hs, key)[..], *proto::sub(&q, 6).unwrap());
                        let ec = Ecdh::new().unwrap();
                        let mine = ec.public().unwrap();
                        let secret = ec.secret(key).unwrap();
                        let info = || W::kind(13).msg(15, W::default().msg(1, W::default().int(1, f.width).int(2, f.height).bytes(3, &f.head)).bytes(2, &[2, 16, 0, 0, 0xbb, 0x80, 0, 0, 1, 0xe0, 0, 0, 0, 1]));
                        tx.data(W::kind(1).msg(3, W::default().int(1, 12).int(2, 1).int(3, 1).int(4, 1).bytes(5, b"x").bytes(8, &mine).bytes(9, &crypt::hmac(&hs, &mine))));
                        tx.gk = Some(Gk::new(3, &hs, &secret));
                        rx = Some(Gk::new(2, &hs, &secret));
                        tx.data(info());
                        playing = Some(Instant::now() + Duration::from_millis(30));
                    } else if let Some(m) = proto::read(&p[26..]) {
                        match proto::int(&m, 1) { Some(3) => s.beats += 1, Some(5) => s.corrupt += 1, Some(25) => s.idr += 1, Some(8) => { s.bye = true; return }  _ => {} }
                    }
                }
                _ => {}
            }
        }
        let Some(t0) = playing else { continue };
        while Instant::now() >= t0 + Duration::from_secs_f32(sent as f32 / f.fps) && (f.repeat || sent < f.frames.len()) && !f.frames.is_empty() {
            let d = &f.frames[sent % f.frames.len()];
            sent += 1;
            let unit = 1400;
            let k = d.len().div_ceil(unit - 2);
            let m = (k / 8).max(1);
            let mut src = vec![0u8; k * unit];
            for (i, c) in d.chunks(unit - 2).enumerate() { let q = &mut src[i * unit..]; q[..2].copy_from_slice(&((unit - 2 - c.len()) as u16).to_be_bytes()); q[2..2 + c.len()].copy_from_slice(c) }
            let par = if k + m <= 256 { fec::encode(&src, unit, k, m) } else { vec![0; m * unit] };
            let mut out = vec![];
            for i in 0..k + m {
                let c = if i < k { let c = &src[i * unit..(i + 1) * unit]; &c[..unit - be16(c, 0) as usize] } else { &par[(i - k) * unit..(i - k + 1) * unit] };
                out.push(tx.av(0, index, sent as u16, (i as u32) << 21 | ((k + m - 1) as u32) << 10 | m as u32, c));
                index = index.wrapping_add(1);
            }
            if f.swap { for i in 1..out.len() { if random(6) == 0 { out.swap(i - 1, i) } } }
            for (i, p) in out.iter().enumerate() { if f.loss > 0 && random(1000) < f.loss { continue } let _ = tx.u.send(p); if i % 24 == 23 { std::thread::sleep(Duration::from_micros(200)) } }
        }
        while !f.sound.is_empty() && Instant::now() >= t0 + Duration::from_millis(heard as u64 * 10) && (f.repeat || heard < f.sound.len()) {
            // один свежий кусочек и повторы двух прошлых
            let size = f.sound[0].len();
            let old: Vec<usize> = (heard.saturating_sub(2)..heard).collect();
            let mut body = f.sound[heard % f.sound.len()].clone();
            for o in &old { body.extend_from_slice(&f.sound[o % f.sound.len()]) }
            let total = 1 + old.len();
            let p = tx.av(1, heard as u16, heard as u16, ((total - 1) as u32) << 16 | (size as u32) << 8 | (old.len() as u32) << 4 | 1, &body);
            if f.loss == 0 || random(1000) >= f.loss * 3 { let _ = tx.u.send(&p); }
            heard += 1;
            // тонкая вибрация и отдача, как в игре: каждые 10 мс волна, раз в секунду толчок и курки
            let mut w = vec![]; for i in 0..30 { for v in [((heard * 30 + i) as f32 * 0.4).sin() * 9000.0, 0.0] { w.extend_from_slice(&(v as i16).to_le_bytes()) } }
            let p = tx.av(2, heard as u16, heard as u16, 120 << 8 | 1, &w);
            let _ = tx.u.send(&p);
            if heard % 100 == 5 {
                tx.raw(7, &[0, 120, 60]);
                let mut t = [0u8; 25]; t[1] = 0x21; t[2] = 0x26; t[5] = 7; t[15] = 8; tx.raw(11, &t);
                let mut i = [0u8; 25]; i[20] = 1; i[21] = 2; tx.raw(9, &i);
            }
            if heard % 100 == 25 { tx.raw(7, &[0, 0, 0]) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ctrl::{Codec, Want};
    use crate::play::{Play, Tell};
    use crate::stream::{Event, Sound};
    use crate::pad::{self, Pad};
    use std::sync::mpsc::channel;
    fn session(loss: u32, swap: bool, pin: bool) -> (Vec<(u16, Vec<u8>)>, Arc<Mutex<Seen>>, usize, u64) {
        // каждый кадр — отдельная картинка (тип IDR), поэтому потери не тянут соседей
        let frames: Vec<Vec<u8>> = (0..90u32).map(|i| { let mut v = vec![0, 0, 0, 1, 0x26, 1]; v.extend((0..20000 + i * 137).map(|x| (x * 7 + i) as u8)); v }).collect();
        let feed = Feed { head: vec![0, 0, 0, 1, 0x40, 1], frames, sound: (0..150).map(|i| vec![i as u8; 200]).collect(), width: 1920, height: 1080, fps: 60.0, loss, swap, pin, repeat: false };
        let (ports, seen) = start(feed);
        let ((vt, vr), (st, sr)) = (channel(), channel());
        let p = Play::start("127.0.0.1".parse().unwrap(), ports, paired(), Want { width: 1920, height: 1080, fps: 60, kbps: 50000, codec: Codec::Hevc }, vt, st);
        let (mut on, mut keys) = (None, crate::stream::Buttons::new());
        let begin = Instant::now();
        while begin.elapsed() < Duration::from_secs(6) {
            match p.tell.recv_timeout(Duration::from_millis(5)) {
                Ok(Tell::Pin(again)) => p.pin(if again { "1234" } else { "0000" }),
                Ok(Tell::Event(Event::Connected)) => on = Some(Instant::now()),
                Ok(Tell::Closed(e, _)) => panic!("закрылось: {e:?}"),
                _ => {}
            }
            if let (Some(t), Some(o)) = (on, p.link.out.lock().unwrap().as_mut()) {
                let mut s = Pad::default();
                if (300..500).contains(&t.elapsed().as_millis()) { s.k = pad::CROSS }
                if t.elapsed().as_millis() > 600 { s.stick[0] = 1000 }
                keys.send(&s, o);
                if t.elapsed() > Duration::from_millis(2000) { break }
            }
        }
        let st = *p.link.stats.lock().unwrap();
        println!("{st:?}");
        p.stop();
        while !matches!(p.tell.recv_timeout(Duration::from_secs(2)), Ok(Tell::Closed(None, _)) | Err(_)) {}
        std::thread::sleep(Duration::from_millis(50));
        let sound = sr.try_iter().filter_map(|s| match s { Sound::Data(i, d) => { assert!(d.iter().all(|b| *b == i as u8)); Some(i) } _ => None }).collect::<std::collections::BTreeSet<_>>().len();
        (vr.try_iter().map(|f| (f.index, f.data)).collect(), seen, sound, st.lost)
    }
    #[test]
    fn whole_session() {
        let (v, seen, sound, lost) = session(0, false, true);
        let s = seen.lock().unwrap();
        assert_eq!((v.len(), sound, lost), (90, 150, 0));
        for (i, d) in &v { assert_eq!(d.len(), 20006 + (*i as usize - 1) * 137) }
        assert_eq!((s.bad, s.pin.as_str(), s.corrupt, s.bye), (0, "1234", 0, true));
        assert!(s.clean);
        let h = crate::feel::HEARD.lock().unwrap();
        for t in ["вибрация 120 60", "вибрация 0 0", "курки [38, 8, 0, 0] [33, 7, 0, 0]", "сила 1 2"] { assert!(h.iter().any(|x| x == t), "нет «{t}»") }
        assert!(h.iter().filter(|x| x.starts_with("волна 30 ")).count() > 100);
        assert_eq!(s.events[..6], [0x80, 0x88, 0xff, 0x80, 0x88, 0xff]); // нажатие и его повтор
        assert!(s.events.ends_with(&[0x80, 0x88, 0]));
        assert!(s.states > 5 && s.beats >= 1 && s.congestion > 5);
        assert!(s.ctrl.starts_with(&[0x8004, 0x8004, 0x13, 0x11, 0x36, 0x36, 0x910]));
        assert!(s.spec.contains("\"bwKbpsSent\":50000") && serde_json::from_str::<serde_json::Value>(&s.spec).is_ok());
    }
    /// Сотни подключений подряд: ловит ошибки, которые зависят от случайных ключей.
    #[test]
    fn many_connections() {
        let bad = Mutex::new(vec![]);
        std::thread::scope(|sc| for _ in 0..10 { sc.spawn(|| for n in 0..12 {
            let (ports, _seen) = start(Feed { head: vec![0, 0, 0, 1, 0x40, 1], frames: vec![], sound: vec![], width: 1920, height: 1080, fps: 60.0, loss: 0, swap: false, pin: n % 2 == 0, repeat: false });
            let p = Play::start("127.0.0.1".parse().unwrap(), ports, paired(), Want { width: 1920, height: 1080, fps: 60, kbps: 50000, codec: Codec::Hevc }, channel().0, channel().0);
            loop { match p.tell.recv_timeout(Duration::from_secs(15)) { Ok(Tell::Pin(again)) => p.pin(if again { "1234" } else { "0000" }), Ok(Tell::Event(Event::Connected)) => break, Ok(Tell::Closed(e, _)) => { bad.lock().unwrap().push(format!("{e:?}")); break } Err(e) => { bad.lock().unwrap().push(format!("{e:?}")); break } _ => {} } }
        }); });
        let b = bad.into_inner().unwrap();
        assert!(b.is_empty(), "{} из 120: {b:?}", b.len());
    }
    #[test]
    fn bad_network() {
        let (v, seen, sound, lost) = session(30, true, false);
        { let s = seen.lock().unwrap(); println!("кадров {} из 90, звука {sound} из 150, потеряно {lost}, просьб {} {}", v.len(), s.corrupt, s.idr); }
        assert!(v.len() >= 80 && sound >= 146);
        assert!(v.windows(2).all(|w| w[1].0 > w[0].0));
        assert_eq!(seen.lock().unwrap().bad, 0);
    }
}
