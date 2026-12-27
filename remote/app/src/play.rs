//! Весь сеанс: управление, поток, причины завершения.
use crate::ctrl::{self, Ctrl, News, Order, Want};
use crate::find::Paired;
use crate::stream::{self, Event, Link, Sinks};
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Ports { pub ctrl: u16, pub stream: u16 }
impl Default for Ports { fn default() -> Ports { Ports { ctrl: 9295, stream: 9296 } } }
pub enum Tell { Step(&'static str), Pin(bool), Event(Event), /// Причина (None — отключились сами) и стоит ли подключаться снова.
    Closed(Option<String>, bool) }
pub struct Play { pub link: Arc<Link>, pub tell: Receiver<Tell>, orders: Arc<Mutex<Option<Sender<Order>>>> }
impl Play {
    pub fn start(ip: IpAddr, ports: Ports, p: Paired, want: Want, video: Sender<crate::frames::Frame>, sound: Sender<stream::Sound>) -> Play {
        let link = Link::new();
        let (tx, tell) = channel();
        let orders = Arc::new(Mutex::new(None));
        let (l, o) = (link.clone(), orders.clone());
        std::thread::spawn(move || {
            let mut ctrl = None;
            let r = go(ip, ports, &p, &want, &l, &o, &tx, video, sound, &mut ctrl);
            if let Some(o) = o.lock().unwrap().take() { let _ = o.send(Order::Stop); }
            // «закрыто» говорим, только когда закрыто на самом деле
            if let Some(c) = ctrl { let _ = c.join(); }
            crate::journal::note(format!("сеанс закрыт: {}", match &r { Ok(()) => "отключились сами", Err(e) if e.is_empty() => "отменили при подключении", Err(e) => e }));
            let _ = tx.send(Tell::Closed(r.err().filter(|e| !e.is_empty()), !l.over.load(Ordering::Relaxed)));
        });
        Play { link, tell, orders }
    }
    pub fn stop(&self) { self.link.stop.store(true, Ordering::Relaxed) }
    fn order(&self, kind: u16, d: Vec<u8>) { if let Some(o) = self.orders.lock().unwrap().as_ref() { let _ = o.send(Order::Send(kind, d)); } }
    /// Код входа в профиль консоли, если он на ней включён.
    pub fn pin(&self, text: &str) { self.order(0x8004, text.as_bytes().to_vec()) }
    /// Перевести консоль в режим покоя.
    pub fn sleep(&self) { self.order(0x50, vec![]) }
}
impl Drop for Play { fn drop(&mut self) { self.stop() } }

#[allow(clippy::too_many_arguments)]
fn go(ip: IpAddr, ports: Ports, p: &Paired, want: &Want, link: &Arc<Link>, orders: &Mutex<Option<Sender<Order>>>, tx: &Sender<Tell>, video: Sender<crate::frames::Frame>, sound: Sender<stream::Sound>, ctrl: &mut Option<std::thread::JoinHandle<()>>) -> Result<(), String> {
    unsafe {
        use windows::Win32::System::Threading::*;
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
    }
    let _ = tx.send(Tell::Step("Соединяюсь с консолью"));
    let rp = ctrl::open(ip, ports.ctrl, p)?;
    let c = Ctrl::connect(ip, ports.ctrl, p, &rp, want, &link.stop)?;
    if c.kind != 2 { link.over.store(true, Ordering::Relaxed); return Err("Пока поддерживается только PS5".into()) }
    let _ = tx.send(Tell::Step("Жду разрешения консоли"));
    let ((otx, orx), (ntx, nrx)) = (channel(), channel());
    *orders.lock().unwrap() = Some(otx);
    *ctrl = Some(std::thread::spawn(move || c.run(orx, ntx)));
    let mut end = Instant::now() + Duration::from_secs(12);
    let session = loop {
        if link.stop.load(Ordering::Relaxed) { return Ok(()) }
        match nrx.recv_timeout(Duration::from_millis(100)) {
            Ok(News::Session(s)) => break s,
            Ok(News::NeedPin(again)) => { let _ = tx.send(Tell::Pin(again)); end = Instant::now() + Duration::from_secs(120) }
            Ok(News::PinOk) => end = Instant::now() + Duration::from_secs(12),
            Ok(News::Lost(e)) => return Err(e),
            Err(RecvTimeoutError::Timeout) if Instant::now() < end => {}
            Err(_) => return Err("Консоль не открыла сеанс".into()),
        }
    };
    let _ = tx.send(Tell::Step("Запускаю картинку и звук"));
    // канал управления оборвался — сеанс закончен; событие потока пересылаем дальше
    let lost = Arc::new(Mutex::new(None));
    let (l2, k2) = (lost.clone(), link.clone());
    std::thread::spawn(move || while let Ok(n) = nrx.recv() { if let News::Lost(e) = n { *l2.lock().unwrap() = Some(e); /* прощание консоли идёт другим путём и может чуть отстать */ std::thread::sleep(Duration::from_millis(400)); k2.stop.store(true, Ordering::Relaxed) } });
    let (etx, erx) = channel();
    let t2 = tx.clone();
    std::thread::spawn(move || while let Ok(e) = erx.recv() { if t2.send(Tell::Event(e)).is_err() { break } });
    let r = stream::run(SocketAddr::new(ip, ports.stream), &rp, &session, want, link, &Sinks { video, sound, news: etx });
    if !link.over.load(Ordering::Relaxed) { if let Some(e) = lost.lock().unwrap().take() { return Err(e) } }
    r
}
