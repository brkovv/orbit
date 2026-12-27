//! Сеанс и канал управления (TCP 9295). По lib/src/{session,ctrl}.c из chiaki-ng.
use crate::crypt::{self, Rp};
use crate::find::{Paired, PORT};
use crate::http;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, SocketAddr, TcpStream};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Codec { H264, Hevc, HevcHdr }
#[derive(Clone, Debug)]
pub struct Want { pub width: u32, pub height: u32, pub fps: u32, pub kbps: u32, pub codec: Codec }

pub enum Order { Send(u16, Vec<u8>), Stop }
pub enum News { Session(String), NeedPin(bool), PinOk, Lost(String) }

/// Запрос сеанса: консоль отдаёт одноразовое число, из него и ключа привязки получаются ключи сеанса.
pub fn open(ip: IpAddr, port: u16, p: &Paired) -> Result<Rp, String> {
    let at = SocketAddr::new(ip, port);
    let regist: Vec<u8> = crypt::unhex(&p.regist).ok_or("Повреждена запись о консоли")?.into_iter().take_while(|b| *b != 0).collect();
    let key: [u8; 16] = crypt::unhex(&p.key).and_then(|k| k.try_into().ok()).ok_or("Повреждена запись о консоли")?;
    let gen = if p.ps5 { "ps5" } else { "ps4" };
    let mut s = crate::http::dial(at, Duration::from_secs(5)).map_err(|_| "Консоль не отвечает. Проверьте, что она включена и на ней разрешена дистанционная игра".to_string())?;
    let q = format!("GET /sie/{gen}/rp/sess/init HTTP/1.1\r\nHost: {ip}:{PORT}\r\nUser-Agent: remoteplay Windows\r\nConnection: close\r\nContent-Length: 0\r\nRP-Registkey: {}\r\nRp-Version: {}\r\n\r\n",
        crypt::hex(&regist), if p.ps5 { "1.0" } else { "10.0" });
    s.write_all(q.as_bytes()).map_err(|e| e.to_string())?;
    let (r, _) = http::read(&mut s, Duration::from_secs(5))?;
    crate::journal::note(format!("запрос сеанса: ответ {}{}", r.code, r.get("RP-Application-Reason").map(|c| format!(", причина {c}")).unwrap_or_default()));
    if r.code != 200 { return Err(http::reason(&r)) }
    let nonce: [u8; 16] = r.get("RP-Nonce").and_then(crypt::unb64).and_then(|n| n.try_into().ok()).ok_or("Консоль не прислала ключ сеанса")?;
    Ok(Rp::auth(p.ps5, &nonce, &key))
}

pub struct Ctrl { s: TcpStream, rp: Rp, out: u64, inn: u64, buf: Vec<u8>, pub kind: u8 }
impl Ctrl {
    pub fn connect(ip: IpAddr, port: u16, p: &Paired, rp: &Rp, want: &Want, stop: &std::sync::atomic::AtomicBool) -> Result<Ctrl, String> {
        let at = SocketAddr::new(ip, port);
        let enc = |n: u64, d: &[u8]| { let mut b = d.to_vec(); rp.encrypt(n, &mut b); crypt::b64(&b) };
        let mut key = crypt::unhex(&p.regist).unwrap_or_default();
        key.resize(16, 0);
        let mut did = vec![0, 0x18, 0, 0, 0, 7, 0, 0x40, 0, 0x80];
        let mut r = [0u8; 16];
        crypt::random(&mut r);
        did.extend_from_slice(&r); did.resize(32, 0);
        let kind: u32 = match want.codec { Codec::H264 => 1, Codec::Hevc => 2, Codec::HevcHdr => 3 };
        let mut q = format!("GET /sie/{}/rp/sess/ctrl HTTP/1.1\r\nHost: {ip}:{PORT}\r\nUser-Agent: remoteplay Windows\r\nConnection: keep-alive\r\nContent-Length: 0\r\nRP-Auth: {}\r\nRP-Version: {}\r\nRP-Did: {}\r\nRP-ControllerType: 3\r\nRP-ClientType: 11\r\nRP-OSType: {}\r\nRP-ConPath: 1\r\n",
            if p.ps5 { "ps5" } else { "ps4" }, enc(0, &key), if p.ps5 { "1.0" } else { "10.0" }, enc(1, &did), enc(2, b"Win10.0.0\0"));
        if p.ps5 { q += "RP-PadProcNo: 3\r\n" }
        q += &format!("RP-StartBitrate: {}\r\n", enc(3, &[0; 4]));
        if p.ps5 { q += &format!("RP-StreamingType: {}\r\n", enc(4, &kind.to_le_bytes())) }
        q += "\r\n";
        // Сеанс уже выдан. Если бросить его сейчас, консоль полминуты отвечает «занято», поэтому стучимся с тем же ключом, пока она не будет готова
        let (begin, mut tries) = (Instant::now(), 0);
        let mut last;
        loop {
            // консоль открывает этот канал не сразу после ответа на запрос сеанса
            std::thread::sleep(Duration::from_millis(if tries == 0 { 30 } else { (100 * tries).min(500) }));
            if stop.load(std::sync::atomic::Ordering::Relaxed) { return Err("Подключение отменено".into()) }
            tries += 1;
            let got = crate::http::dial(at, Duration::from_secs(5)).and_then(|mut s| { let _ = s.set_nodelay(true); s.write_all(q.as_bytes())?; Ok(s) });
            let got = got.map_err(|e| format!("Консоль не приняла соединение управления: {e}")).and_then(|mut s| http::read(&mut s, Duration::from_secs(5)).map(|r| (s, r)));
            match got {
                Ok((s, (r, rest))) => {
                    crate::journal::note(format!("канал управления: ответ {}, попытка {tries}{}", r.code, r.get("RP-Application-Reason").map(|c| format!(", причина {c}")).unwrap_or_default()));
                    if r.code != 200 { return Err(http::reason(&r)) }
                    let mut c = Ctrl { s, rp: rp.clone(), out: if p.ps5 { 5 } else { 4 }, inn: 0, buf: rest, kind: if p.ps5 { 2 } else { 0 } };
                    if let Some(mut t) = r.get("RP-Server-Type").and_then(crypt::unb64).filter(|t| t.len() == 16) { rp.decrypt(0, &mut t); c.inn = 1; c.kind = t[0] }
                    return Ok(c);
                }
                Err(e) => { if tries == 1 { crate::journal::note(format!("канал управления не открылся, повторяю: {e}")) } last = e }
            }
            if begin.elapsed() > Duration::from_secs(8) { return Err(last) }
        }
    }
    fn send(&mut self, kind: u16, data: &[u8]) -> std::io::Result<()> {
        let mut b = (data.len() as u32).to_be_bytes().to_vec();
        b.extend_from_slice(&kind.to_be_bytes()); b.extend_from_slice(&[0, 0]);
        if !data.is_empty() { let mut d = data.to_vec(); self.rp.encrypt(self.out, &mut d); self.out += 1; b.extend_from_slice(&d) }
        self.s.write_all(&b)
    }
    /// Живёт весь сеанс: отвечает на проверки связи и передаёт просьбы консоли.
    pub fn run(mut self, orders: Receiver<Order>, tell: Sender<News>) {
        let (start, mut session, mut asked) = (Instant::now(), false, false);
        let mut b = [0u8; 4096];
        let why = 'l: loop {
            while self.buf.len() >= 8 {
                let n = u32::from_be_bytes(self.buf[..4].try_into().unwrap()) as usize;
                if n > 1 << 16 { break 'l "Канал управления прислал непонятные данные".to_string() }
                if self.buf.len() < 8 + n { break }
                let kind = u16::from_be_bytes([self.buf[4], self.buf[5]]);
                let mut d = self.buf[8..8 + n].to_vec();
                self.buf.drain(..8 + n);
                if n > 0 { self.rp.decrypt(self.inn, &mut d); self.inn += 1 }
                let r = match kind {
                    0x33 => {
                        // первый байт — 0x4a, дальше буквы и цифры
                        let id: String = d.iter().skip(1).map(|c| *c as char).collect();
                        if !session {
                            session = true;
                            let _ = tell.send(News::Session(if d.first() == Some(&0x4a) && id.len() >= 24 && id.len() < 79 && id.bytes().all(|c| c.is_ascii_alphanumeric()) { id } else { spare() }));
                        }
                        self.features()
                    }
                    0xfe => self.send(0x1fe, &[]),
                    4 => { let _ = tell.send(News::NeedPin(asked)); asked = true; Ok(()) }
                    5 => { if d.first() == Some(&0) { let _ = tell.send(News::PinOk); } Ok(()) }
                    _ => Ok(()),
                };
                if let Err(e) = r { break 'l format!("Канал управления прервался: {e}") }
            }
            if !session && !asked && start.elapsed() > Duration::from_secs(8) { session = true; let _ = tell.send(News::Session(spare())); }
            while let Ok(o) = orders.try_recv() {
                match o { Order::Stop => return self.close(), Order::Send(k, d) => if let Err(e) = self.send(k, &d) { break 'l format!("Канал управления прервался: {e}") } }
            }
            if !crate::http::ready(&self.s, 20) { continue }
            match self.s.read(&mut b) {
                Ok(0) => break "Консоль завершила сеанс".into(),
                Ok(n) => self.buf.extend_from_slice(&b[..n]),
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                Err(e) => break format!("Канал управления прервался: {e}"),
            }
        };
        let _ = tell.send(News::Lost(why));
    }
    /// Закрыть соединение по-хорошему: сказать, что больше ничего не пошлём, и дождаться того же от консоли.
    fn close(&mut self) {
        let _ = self.s.shutdown(std::net::Shutdown::Write);
        let (t, mut b) = (Instant::now(), [0u8; 4096]);
        let mut clean = false;
        while t.elapsed() < Duration::from_millis(800) {
            if crate::http::ready(&self.s, 50) && matches!(self.s.read(&mut b), Ok(0) | Err(_)) { clean = true; break }
        }
        crate::journal::note(format!("канал управления закрыт {} за {} мс", if clean { "консолью" } else { "только нами" }, t.elapsed().as_millis()));
    }
    fn features(&mut self) -> std::io::Result<()> {
        if self.kind == 2 {
            self.send(0x13, &[0, 0x40, 0])?;
            self.send(0x11, &[0xa0, 0xab, 0x51, 0xbd, 0xd1, 0x7e, 0, 0, 0xff, 0xff, 0xff, 0xff, 0xff, 0, 0, 0])?;
        }
        for _ in 0..2 { self.send(0x36, &[0, 1, 1, 89])? }
        self.send(0x910, &[0; 4])
    }
}
fn spare() -> String {
    let mut r = [0u8; 48];
    crypt::random(&mut r);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() % 1_000_000).unwrap_or(0);
    format!("{t}{}", crypt::b64(&r))
}
