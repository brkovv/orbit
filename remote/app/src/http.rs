//! Разбор ответов консоли в виде заголовков HTTP.
use std::io::{ErrorKind, Read};
use std::net::TcpStream;
use std::time::{Duration, Instant};

#[derive(Debug, Default, Clone)]
pub struct Reply { pub code: u32, pub head: Vec<(String, String)> }
impl Reply {
    pub fn get(&self, key: &str) -> Option<&str> { self.head.iter().find(|h| h.0.eq_ignore_ascii_case(key)).map(|h| h.1.as_str()) }
    pub fn parse(text: &str) -> Option<Reply> {
        let (first, rest) = text.split_once('\n')?;
        if !first.starts_with("HTTP/") { return None }
        let code = first.split_whitespace().nth(1)?.parse().ok()?;
        Some(Reply { code, head: fields(rest) })
    }
}
pub fn fields(text: &str) -> Vec<(String, String)> {
    text.lines().filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_string(), v.trim().trim_end_matches('\0').to_string())).collect()
}
/// Соединиться; мимолётный сбой повторяем, отказ консоли — нет.
pub fn dial(at: std::net::SocketAddr, wait: Duration) -> std::io::Result<TcpStream> {
    let mut n = 0;
    loop {
        match TcpStream::connect_timeout(&at, wait) {
            Err(e) if n < 2 && !matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::ConnectionRefused) => { n += 1; #[cfg(test)] println!("соединение: {e}"); std::thread::sleep(Duration::from_millis(150)) }
            r => { #[cfg(test)] if let Err(e) = &r { println!("соединение, отказ: {e}") } return r }
        }
    }
}
/// Ждать данных не дольше ms. Обычный срок ожидания у чтения Windows изредка завершает ложной ошибкой 997, и связь казалась оборванной.
pub fn ready(s: &impl std::os::windows::io::AsRawSocket, ms: i32) -> bool {
    use windows::Win32::Networking::WinSock::*;
    let mut p = WSAPOLLFD { fd: SOCKET(s.as_raw_socket() as usize), events: POLLRDNORM, revents: WSAPOLL_EVENT_FLAGS(0) };
    unsafe { WSAPoll(&mut p, 1, ms) > 0 }
}
/// Читает заголовок; второй результат — байты, пришедшие следом за ним.
pub fn read(s: &mut TcpStream, wait: Duration) -> Result<(Reply, Vec<u8>), String> {
    let end = Instant::now() + wait;
    let (mut buf, mut b) = (vec![], [0u8; 2048]);
    loop {
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let r = Reply::parse(&String::from_utf8_lossy(&buf[..p + 2])).ok_or("Консоль прислала непонятный ответ")?;
            return Ok((r, buf[p + 4..].to_vec()));
        }
        if Instant::now() > end { return Err("Консоль не ответила вовремя".into()) }
        if buf.len() > 16384 { return Err("Ответ консоли слишком длинный".into()) }
        if !ready(s, 200) { continue }
        match s.read(&mut b) {
            Ok(0) => return Err("Консоль закрыла соединение".into()),
            Ok(n) => buf.extend_from_slice(&b[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(e) => return Err(format!("Связь прервалась: {e}")),
        }
    }
}
pub const BUSY: &str = "К консоли уже подключено другое устройство";
/// С такими отказами повторять бесполезно: нужен человек.
pub fn hopeless(e: &str) -> bool { ["Консоль не приняла код", "Консоль не узнала", "Консоль использует другую версию", "Пока поддерживается", "Повреждена", "Windows не"].iter().any(|t| e.starts_with(t)) }
/// Причина отказа словами.
pub fn reason(r: &Reply) -> String {
    let code = r.get("RP-Application-Reason").and_then(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).ok()).unwrap_or(0);
    match code {
        0x80108b09 => "Консоль не приняла код. Проверьте 8 цифр: код действует несколько минут".into(),
        0x80108b02 => "Консоль не узнала учётную запись PSN. Проверьте код учётной записи".into(),
        0x80108b10 => BUSY.into(),
        0x80108b15 => "На консоли сбой дистанционной игры. Если не пройдёт, перезагрузите её".into(),
        0x80108b11 => "Консоль использует другую версию дистанционной игры".into(),
        0 => format!("Консоль отказала (ответ {})", r.code),
        c => format!("Консоль отказала (причина {c:08x})"),
    }
}
