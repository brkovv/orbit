//! Поиск консолей в домашней сети, пробуждение и привязка. По lib/src/{discovery,regist}.c из chiaki-ng.
use crate::crypt::{self, Rp};
use crate::http::{self, Reply};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

pub const PORT: u16 = 9295;
const VER5: &str = "00030010";
const VER4: &str = "00020020";

#[derive(Clone, Debug, PartialEq)]
pub struct Found { pub ip: IpAddr, pub name: String, pub id: String, pub ready: bool, pub ps5: bool, pub version: String, pub app: String }

/// Привязанная консоль. Ключи лежат только в файле настроек на этом компьютере, зашифрованные Windows.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Paired { pub name: String, pub mac: String, pub regist: String, pub key: String, pub ps5: bool, #[serde(default)] pub ip: String }

pub fn parse(ip: IpAddr, text: &str) -> Option<Found> {
    let r = Reply::parse(text)?;
    let g = |k: &str| r.get(k).unwrap_or("").to_string();
    Some(Found { ip, name: g("host-name"), id: g("host-id").to_lowercase(), ready: r.code == 200,
        ps5: r.get("device-discovery-protocol-version") == Some(VER5) || r.get("host-type") == Some("PS5"), version: g("system-version"), app: g("running-app-name") })
}
fn socket(ip: Ipv4Addr) -> Option<UdpSocket> {
    let s = (9303..=9319).chain([0]).find_map(|p| UdpSocket::bind((ip, p)).ok())?;
    s.set_broadcast(true).ok()?;
    s.set_read_timeout(Some(Duration::from_millis(40))).ok()?;
    Some(s)
}
fn mine() -> Vec<Ipv4Addr> {
    let host = std::env::var("COMPUTERNAME").unwrap_or_default();
    (host.as_str(), 0).to_socket_addrs().map(|a| a.filter_map(|a| match a.ip() { IpAddr::V4(v) if !v.is_loopback() => Some(v), _ => None }).collect()).unwrap_or_default()
}
/// Опрос всей домашней сети; `extra` — адрес, введённый вручную.
pub fn search(extra: Option<IpAddr>, wait: Duration) -> Vec<Found> {
    let mut from = mine();
    if from.is_empty() { from.push(Ipv4Addr::UNSPECIFIED) }
    let socks: Vec<_> = from.iter().filter_map(|ip| Some((*ip, socket(*ip)?))).collect();
    let mut out: Vec<Found> = vec![];
    let (end, mut next) = (Instant::now() + wait, Instant::now());
    while Instant::now() < end {
        if Instant::now() >= next {
            next += Duration::from_millis(500);
            for (ip, s) in &socks {
                let o = ip.octets();
                let mut to = vec![IpAddr::from([255, 255, 255, 255]), IpAddr::from([o[0], o[1], o[2], 255])];
                to.extend(extra);
                for t in to { for (v, p) in [(VER5, 9302), (VER4, 987)] {
                    let _ = s.send_to(format!("SRCH * HTTP/1.1\ndevice-discovery-protocol-version:{v}\n\0").as_bytes(), (t, p));
                } }
            }
        }
        let mut b = [0u8; 1500];
        for (_, s) in &socks {
            while let Ok((n, a)) = s.recv_from(&mut b) {
                if let Some(f) = parse(a.ip(), &String::from_utf8_lossy(&b[..n])) {
                    match out.iter_mut().find(|o| o.ip == f.ip) { Some(o) => *o = f, None => out.push(f) }
                }
            }
        }
    }
    out
}
pub fn wake(ip: IpAddr, p: &Paired) -> Result<(), String> {
    let key = crypt::unhex(&p.regist).ok_or("Повреждена запись о консоли")?;
    let text: String = key.iter().take_while(|b| **b != 0).map(|b| *b as char).collect();
    let cred = u64::from_str_radix(&text, 16).map_err(|_| "Повреждена запись о консоли")?;
    let (v, port) = if p.ps5 { (VER5, 9302) } else { (VER4, 987) };
    let s = socket(Ipv4Addr::UNSPECIFIED).ok_or("Нет доступа к сети")?;
    let m = format!("WAKEUP * HTTP/1.1\nclient-type:vr\nauth-type:R\nmodel:w\napp-type:r\nuser-credential:{cred}\ndevice-discovery-protocol-version:{v}\n\0");
    for _ in 0..3 { s.send_to(m.as_bytes(), (ip, port)).map_err(|e| e.to_string())?; }
    Ok(())
}

pub fn payload(ps5: bool, ambassador: &[u8; 16], account: &[u8; 8], pin: u32) -> (Vec<u8>, Rp) {
    let mut b = vec![b'A'; 0x1e0];
    let (k0, k1) = ((b[0x18d] & 0x1f) as usize, (b[0] >> 3) as usize);
    let rp = Rp::regist(ps5, ambassador, k0, pin);
    let a = Rp::aeropause(ps5, k1, ambassador);
    b[0xc7..0xcf].copy_from_slice(&a[8..]);
    b[0x191..0x199].copy_from_slice(&a[..8]);
    let mut inner = format!("Client-Type: dabfa2ec873de5839bee8d3f4c0239c4282c07c25c6077a2931afcf0adc0d34f\r\nNp-AccountId: {}\r\n", crypt::b64(account)).into_bytes();
    rp.encrypt(0, &mut inner);
    b.extend_from_slice(&inner);
    (b, rp)
}
/// Привязка по восьмизначному коду с экрана консоли.
pub fn pair(ip: IpAddr, ps5: bool, account: &[u8; 8], pin: u32) -> Result<Paired, String> { pair_at(SocketAddr::new(ip, PORT), ps5, account, pin) }
pub fn pair_at(at: SocketAddr, ps5: bool, account: &[u8; 8], pin: u32) -> Result<Paired, String> {
    let any: IpAddr = if at.is_ipv4() { Ipv4Addr::UNSPECIFIED.into() } else { std::net::Ipv6Addr::UNSPECIFIED.into() };
    let u = UdpSocket::bind((any, 0)).map_err(|e| e.to_string())?;
    let _ = u.set_read_timeout(Some(Duration::from_millis(300)));
    let (ask, want): (&[u8], &[u8]) = if ps5 { (b"SRC3\0", b"RES3") } else { (b"SRC2\0", b"RES2") };
    let end = Instant::now() + Duration::from_secs(4);
    let mut b = [0u8; 256];
    loop {
        let _ = u.send_to(ask, at);
        if let Ok((n, a)) = u.recv_from(&mut b) { if a.ip() == at.ip() && b[..n].starts_with(want) { break } }
        if Instant::now() > end { return Err("Консоль не ждёт привязки. Откройте на ней экран с кодом и повторите".into()) }
    }
    std::thread::sleep(Duration::from_millis(100));
    let mut am = [0u8; 16];
    crypt::random(&mut am);
    let (body, rp) = payload(ps5, &am, account, pin);
    let gen = if ps5 { ("ps5", "1.0") } else { ("ps4", "10.0") };
    let head = format!("POST /sie/{}/rp/sess/rgst HTTP/1.1\r\n HTTP/1.1\r\nHOST: 10.0.2.15\r\nUser-Agent: remoteplay Windows\r\nConnection: close\r\nContent-Length: {}\r\nRP-Version: {}\r\n\r\n", gen.0, body.len(), gen.1);
    let mut s = crate::http::dial(at, Duration::from_secs(3)).map_err(|_| "Не удалось соединиться с консолью".to_string())?;
    s.write_all(head.as_bytes()).and_then(|_| s.write_all(&body)).map_err(|e| e.to_string())?;
    let (r, mut data) = http::read(&mut s, Duration::from_secs(6))?;
    if r.code != 200 { return Err(http::reason(&r)) }
    let want: usize = r.get("Content-Length").and_then(|v| v.parse().ok()).unwrap_or(0);
    if want == 0 || want > 4096 { return Err("Консоль прислала пустой ответ".into()) }
    let end = Instant::now() + Duration::from_secs(3);
    while data.len() < want && Instant::now() < end {
        let mut b = [0u8; 2048];
        if !http::ready(&s, 100) { continue }
        match s.read(&mut b) { Ok(0) => break, Ok(n) => data.extend_from_slice(&b[..n]), Err(_) => {} }
    }
    if data.len() < want { return Err("Ответ консоли пришёл не полностью".into()) }
    data.truncate(want);
    rp.decrypt(0, &mut data);
    let f = http::fields(&String::from_utf8_lossy(&data));
    let g = |k: &str| f.iter().find(|x| x.0 == k).map(|x| x.1.clone());
    let p = if ps5 { "PS5" } else { "PS4" };
    let regist = g(&format!("{p}-RegistKey")).filter(|v| crypt::unhex(v).is_some_and(|k| !k.is_empty() && k.len() <= 16));
    let key = g("RP-Key").filter(|v| crypt::unhex(v).is_some_and(|k| k.len() == 16));
    let (Some(regist), Some(key)) = (regist, key) else { return Err("В ответе консоли нет ключей".into()) };
    Ok(Paired { name: g(&format!("{p}-Nickname")).unwrap_or_else(|| p.into()), mac: g(&format!("{p}-Mac")).unwrap_or_default().to_lowercase(), regist, key, ps5, ip: at.ip().to_string() })
}
/// Код учётной записи: 8 байт в base64 либо само число.
pub fn account(text: &str) -> Option<[u8; 8]> {
    let t = text.trim();
    if t.len() >= 15 && t.bytes().all(|c| c.is_ascii_digit()) { return t.parse::<u64>().ok().map(|v| v.to_le_bytes()) }
    crypt::unb64(t)?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    #[test]
    fn console_reply() {
        let t = "HTTP/1.1 620 Server Standby\nhost-id:AABBCCDDEEFF\nhost-type:PS5\nhost-name:Моя PS5\nhost-request-port:997\ndevice-discovery-protocol-version:00030010\nsystem-version:11600000\n\0";
        let f = parse([10, 0, 0, 5].into(), t).unwrap();
        assert!(f.ps5 && !f.ready && f.name == "Моя PS5" && f.id == "aabbccddeeff");
        assert!(parse([10, 0, 0, 5].into(), "мусор").is_none());
        assert_eq!(account("AQIDBAUGBwg=").unwrap(), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(account("578437695752307201").unwrap(), [1, 2, 3, 4, 5, 6, 7, 8]);
        assert!(account("AQID").is_none());
    }
    /// Привязка к поддельной консоли: она проверяет запрос теми же ключами.
    #[test]
    fn pairing() {
        for good in [true, false] {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let at = l.local_addr().unwrap();
            let u = UdpSocket::bind(at).unwrap();
            let t = std::thread::spawn(move || {
                let mut b = [0u8; 4096];
                let (n, a) = u.recv_from(&mut b).unwrap();
                assert_eq!(&b[..n], b"SRC3\0");
                u.send_to(b"RES3", a).unwrap();
                let (mut s, _) = l.accept().unwrap();
                let mut d = vec![];
                let (p, len) = loop {
                    let n = s.read(&mut b).unwrap(); d.extend_from_slice(&b[..n]);
                    if let Some(p) = d.windows(4).position(|w| w == b"\r\n\r\n") {
                        let h = String::from_utf8_lossy(&d[..p]).to_string();
                        assert!(h.starts_with("POST /sie/ps5/rp/sess/rgst HTTP/1.1"));
                        break (p + 4, h.split("Content-Length: ").nth(1).unwrap().split('\r').next().unwrap().parse::<usize>().unwrap());
                    }
                };
                while d.len() < p + len { let n = s.read(&mut b).unwrap(); d.extend_from_slice(&b[..n]) }
                let body = &d[p..];
                // восстановить ambassador из aeropause
                let mut e = [0u8; 16]; e[8..].copy_from_slice(&body[0xc7..0xcf]); e[..8].copy_from_slice(&body[0x191..0x199]);
                let zero = Rp::aeropause(true, (body[0] >> 3) as usize, &[0; 16]);
                let am: [u8; 16] = std::array::from_fn(|i| { let k = 0x2du8.wrapping_sub(i as u8); e[i].wrapping_add(k) ^ zero[i].wrapping_add(k) });
                let rp = Rp::regist(true, &am, (body[0x18d] & 0x1f) as usize, if good { 12345678 } else { 11111111 });
                let mut inner = body[0x1e0..].to_vec(); rp.decrypt(0, &mut inner);
                if !String::from_utf8_lossy(&inner).contains("Np-AccountId: AQIDBAUGBwg=") {
                    s.write_all(b"HTTP/1.1 403 Forbidden\r\nRP-Application-Reason: 80108b09\r\n\r\n").unwrap(); return
                }
                let mut r = b"PS5-Mac: aabbccddeeff\r\nPS5-Nickname: PS5-Test\r\nPS5-RegistKey: 3132333461626364\r\nRP-KeyType: 2\r\nRP-Key: 000102030405060708090a0b0c0d0e0f\r\n".to_vec();
                rp.encrypt(0, &mut r);
                s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", r.len()).as_bytes()).unwrap();
                s.write_all(&r).unwrap();
            });
            let r = pair_at(at, true, &[1, 2, 3, 4, 5, 6, 7, 8], 12345678);
            t.join().unwrap();
            if good { let p = r.unwrap(); assert_eq!((p.name.as_str(), p.mac.as_str(), p.regist.as_str()), ("PS5-Test", "aabbccddeeff", "3132333461626364")) }
            else { assert!(r.unwrap_err().contains("не приняла код")) }
        }
    }
    #[test]
    #[ignore]
    fn home() { for f in search(None, Duration::from_secs(4)) { println!("{} {} готова={} версия={}", if f.ps5 { "PS5" } else { "PS4" }, f.ip.is_ipv4(), f.ready, f.version) } }
}
