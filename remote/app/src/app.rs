//! Окно программы: список консолей, привязка, игра с меню поверх и сравнением картинки.
use crate::ctrl::{Codec, Want};
use crate::draw::Screen;
use crate::gfx::R;
use crate::find::{self, Found, Paired};
use crate::frames::Frame;
use crate::feel;
use crate::pad::{self, Pad};
use crate::play::{Play, Ports, Tell};
use crate::gen::{Cadence, Gen, Pace, Same};
use crate::retry::{Do, Retry, Sight};
use crate::sound::{self, Speaker};
use crate::store::{self, Options};
use crate::stream::{Event, Link, Stats};
use crate::video::{Decoder, Gpu, Mode, Picture, Scaler};
use crate::{crypt, login};
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum In { Key(u16, bool), Char(char), Move(f32, f32), Click(f32, f32), Wheel(f32), Size(u32, u32), Focus(bool), Full, Close }
static TX: OnceLock<Mutex<Sender<In>>> = OnceLock::new();
static HIDE: AtomicBool = AtomicBool::new(false);
const FULL: u32 = WM_APP + 1;
pub fn send(e: In) { if let Some(t) = TX.get() { let _ = t.lock().unwrap().send(e); } }

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let (x, y) = ((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32);
    match m {
        WM_SIZE => { if w.0 as u32 != SIZE_MINIMIZED { send(In::Size((l.0 & 0xffff) as u32, (l.0 >> 16 & 0xffff) as u32)) } }
        WM_SYSKEYDOWN if w.0 as u16 == VK_RETURN.0 => { send(In::Full); return LRESULT(0) }
        WM_SYSCHAR if w.0 == 13 => return LRESULT(0),
        WM_KEYDOWN => if l.0 >> 30 & 1 == 0 || !HIDE.load(Relaxed) { send(In::Key(w.0 as u16, true)) },
        WM_KEYUP => send(In::Key(w.0 as u16, false)),
        WM_CHAR => if let Some(c) = char::from_u32(w.0 as u32) { send(In::Char(c)) },
        WM_MOUSEMOVE => send(In::Move(x, y)),
        WM_LBUTTONDOWN => send(In::Click(x, y)),
        WM_MOUSEWHEEL => send(In::Wheel((w.0 >> 16) as i16 as f32 / 120.0)),
        WM_ACTIVATE => send(In::Focus(w.0 & 0xffff != 0)),
        WM_SETCURSOR if HIDE.load(Relaxed) && l.0 & 0xffff == HTCLIENT as isize => { SetCursor(None); return LRESULT(1) }
        WM_ERASEBKGND => return LRESULT(1),
        FULL => { fullscreen(h, w.0 != 0); return LRESULT(0) }
        WM_CLOSE => { send(In::Close); return LRESULT(0) }
        // Windows выключается: успеть попрощаться с консолью
        WM_ENDSESSION if w.0 != 0 => { send(In::Close); std::thread::sleep(Duration::from_millis(1500)); return LRESULT(0) }
        WM_DESTROY => { PostQuitMessage(0); return LRESULT(0) }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
/// Сразу отдать экран Orbit: с консолью прощаемся уже за его окном.
fn home(h: HWND) { unsafe {
    if let Ok(o) = FindWindowW(w!("OrbitHome"), None) { let _ = SetForegroundWindow(o); let _ = ShowWindowAsync(h, SW_HIDE); }
} }
unsafe fn fullscreen(h: HWND, on: bool) {
    static OLD: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);
    if on {
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        OLD.lock().unwrap().get_or_insert((r.left, r.top, r.right - r.left, r.bottom - r.top));
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
        SetWindowLongPtrW(h, GWL_STYLE, if IsWindowVisible(h).as_bool() { WS_POPUP | WS_VISIBLE } else { WS_POPUP }.0 as isize);
        let r = m.rcMonitor;
        let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED | SWP_NOZORDER);
    } else if let Some((x, y, w, hh)) = OLD.lock().unwrap().take() {
        SetWindowLongPtrW(h, GWL_STYLE, (WS_OVERLAPPEDWINDOW | WS_VISIBLE).0 as isize);
        let _ = SetWindowPos(h, None, x, y, w, hh, SWP_FRAMECHANGED | SWP_NOZORDER);
    }
}

/// С чем программу запустил Orbit: вид меню, цвет, монитор и сразу ли подключаться.
#[derive(Default, Debug, PartialEq, Clone)]
pub struct Asked { pub look: Option<u32>, pub light: bool, pub hue: Option<u32>, pub inside: bool, pub go: bool, pub at: Option<(i32, i32)> }
impl Asked {
    pub fn read(a: &[String]) -> Asked {
        let val = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1));
        let has = |k: &str| a.iter().any(|x| x == k);
        Asked {
            look: val("--look").and_then(|v| v.parse().ok()).filter(|v| *v < 6), light: has("--light"), hue: val("--hue").and_then(|v| u32::from_str_radix(v, 16).ok()).map(|v| v & 0xffffff),
            inside: has("--inside"), go: has("--go"), at: val("--at").and_then(|v| v.split_once(',')).and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))),
        }
    }
}
/// Готовая консоль для проверок: адрес и порты вместо поиска в сети.
pub type Direct = Option<(IpAddr, Ports, Paired, bool)>;
pub fn run(direct: Direct, script: Option<Receiver<Order>>, asked: Asked) -> Result<()> { unsafe {
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    let (tx, rx) = channel();
    let _ = TX.set(Mutex::new(tx));
    let inst = GetModuleHandleW(None)?;
    let c = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: w!("OrbitPlay"), hCursor: LoadCursorW(None, IDC_ARROW)?, style: CS_HREDRAW | CS_VREDRAW, ..Default::default() };
    RegisterClassW(&c);
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = GetMonitorInfoW(MonitorFromPoint(asked.at.map(|(x, y)| POINT { x, y }).unwrap_or_default(), if asked.at.is_some() { MONITOR_DEFAULTTONEAREST } else { MONITOR_DEFAULTTOPRIMARY }), &mut m);
    let (sw, sh) = (m.rcWork.right - m.rcWork.left, m.rcWork.bottom - m.rcWork.top);
    let (w, h) = (sw * 3 / 4, sh * 3 / 4);
    let h = CreateWindowExW(Default::default(), w!("OrbitPlay"), w!("Orbit Play"), WS_OVERLAPPEDWINDOW, m.rcWork.left + (sw - w) / 2, m.rcWork.top + (sh - h) / 2, w, h, None, None, Some(inst.into()), None)?;
    let dark = BOOL(1);
    let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
    if asked.inside { fullscreen(h, true) }
    let wnd = h.0 as usize;
    let t = std::thread::spawn(move || {
        let h = HWND(wnd as _);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let r = App::new(h, direct, script, asked).and_then(|mut a| a.main(rx));
        if let Err(e) = &r { MessageBoxW(None, &HSTRING::from(format!("Программа остановилась: {}", e.message())), w!("Orbit Play"), MB_ICONERROR); }
        let _ = PostMessageW(Some(h), WM_QUIT, WPARAM(0), LPARAM(0));
        r
    });
    // проверки не должны мешать тому, кто сейчас играет
    if std::env::var_os("ORBIT_PLAY_QUIET").is_some() { let _ = SetWindowPos(h, Some(HWND_BOTTOM), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); } else { let _ = ShowWindow(h, SW_SHOW); }
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
    let _ = t.join();
    Ok(())
} }
/// Команды для автоматической проверки окна.
pub enum Order { Ports(u16, u16), Look(u32), Page(u32), See(Vec<Found>), Shot(String), Mode(Mode), Gen(u32), Way(bool), Numbers, Menu, Again, Quit }

#[derive(Clone, PartialEq, Debug)]
enum Act { Host(usize), Search, Address, Quit, Browser, Paste, Account, Pin, Pair, Back, Mode, Compare, Sharp, Quality, Stats, Full, Volume, Home, Rest, Leave, Close, Setup, Forget, Codec, Gen, Calm, Shake, Trigger, Way }
struct Row { act: Act, title: String, hint: String, value: String, pick: bool }
fn row(act: Act, title: &str, hint: &str, value: &str, pick: bool) -> Row { Row { act, title: title.into(), hint: hint.into(), value: value.into(), pick } }
#[derive(Clone, PartialEq)]
enum Page { Home, Setup, Pair(usize) }
struct Host { name: String, ip: IpAddr, id: String, ready: bool, seen: bool, known: Option<usize> }
struct Edit { what: Act, title: String, text: String, digits: bool, max: usize, cur: usize }
struct Live { play: Option<Play>, retry: Option<Retry>, paired: Paired, ip: IpAddr, seen: Instant, video: Receiver<Frame>, sp: Arc<Speaker>, dec: Option<Decoder>, codec: Codec, head: Vec<u8>, size: (u32, u32), pic: Option<Picture>, step: String, on: bool, n: i64, errs: u32, build: f32, show: f32, total: f32, name: String, vsr: Option<bool>, tried: Option<Instant>, dull: u32 }
impl Live {
    /// Картинка идёт прямо сейчас.
    fn ok(&self) -> bool { self.on && self.retry.is_none() }
    fn drop_play(&mut self) -> Option<Play> { let p = self.play.take(); if let Some(p) = &p { p.stop() } p }
}
enum Job { Found(Vec<Found>), Pair(std::result::Result<Paired, String>), Account(std::result::Result<String, String>) }

#[path = "face.rs"]
mod face;
struct App {
    h: HWND, g: Gpu, sc: Scaler, scr: Screen, opt: Options, known: Vec<Paired>, hosts: Vec<Host>, extra: Option<IpAddr>, page: Page, focus: usize, rows: Vec<(R, Row)>, scroll: f32,
    toast: Option<(String, Instant, bool)>, edit: Option<Edit>, live: Option<Live>, menu: bool, compare: bool, slide: f32, pair_pin: String, busy: Option<String>, ports: (u16, u16),
    jobs: (Sender<Job>, Receiver<Job>), link: Arc<Mutex<Option<Arc<Link>>>>, looking: Arc<AtomicBool>, addr: Arc<Mutex<Option<IpAddr>>>, active: bool, old: Pad, rep: Instant, keys: u32, half: [Option<(u32, u32, ID3D11Texture2D)>; 2],
    direct: Direct, script: Option<Receiver<Order>>, full: bool, quit: bool, born: Instant, mouse: (f32, f32), alive: Instant, last: Instant,
    /// Есть ли на компьютере Lossless Scaling.
    ls: bool, claimed: bool, gen: Option<Gen>, same: Option<Same>, cad: Cadence, pace: Pace, t: f32, due: Duration, hz: u32, stamp: Option<(Instant, Instant)>, soon: Option<(Instant, Instant)>, count: (u32, Instant, u32), nap: Nap, shown: Instant, last_play: Option<Play>, tick_at: Instant, /// Запущено из Orbit: весь экран, выход ведёт обратно.
    inside: bool, /// Подключиться, как только консоль найдётся.
    auto: bool,
}
/// Короткое точное ожидание: обычное в Windows округляется до 15 мс.
pub struct Nap(HANDLE);
impl Nap {
    pub fn new() -> Result<Nap> { unsafe { Ok(Nap(CreateWaitableTimerExW(None, None, CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, TIMER_ALL_ACCESS.0)?)) } }
    pub fn wait(&self, d: Duration) { unsafe { let t = -((d.as_nanos() / 100).max(1) as i64); if SetWaitableTimer(self.0, &t, 0, None, None, false).is_ok() { WaitForSingleObject(self.0, 50); } } }
}
/// Частота монитора, на котором стоит окно.
fn refresh(h: HWND) -> u32 { unsafe {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut d = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    if !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut i as *mut _ as _).as_bool() || !EnumDisplaySettingsW(PCWSTR(i.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut d).as_bool() { return 60 }
    d.dmDisplayFrequency.clamp(30, 500)
} }
fn split(hz: f32, a: &mut f32) { *a = if *a == 0.0 { hz } else { *a * 0.9 + hz * 0.1 } }
fn ms(v: f32) -> String { format!("{v:.1}").replace('.', ",") }

impl App {
    fn new(h: HWND, direct: Direct, script: Option<Receiver<Order>>, asked: Asked) -> Result<App> {
        let g = Gpu::new()?;
        let mut r = RECT::default();
        unsafe { GetClientRect(h, &mut r)?; }
        let scr = Screen::new(&g, h, r.right.max(1) as u32, r.bottom.max(1) as u32)?;
        let sc = Scaler::new(&g)?;
        let mut opt = store::options();
        if !g.nvidia && opt.mode == Mode::Nvidia { opt.mode = Mode::Fsr }
        if let Some(l) = asked.look { opt.look = l; opt.light = asked.light }
        if let Some(c) = asked.hue { opt.hue = c }
        let link = Arc::new(Mutex::new(None));
        let known = store::consoles();
        pad::start(link.clone());
        feel::SHAKE.store(opt.shake, Relaxed); feel::TRIGGERS.store(opt.trigger, Relaxed);
        feel::start(&pad::LIVE);
        Ok(App { h, g, sc, scr, opt, auto: asked.go && known.len() == 1, inside: asked.inside, known, hosts: vec![], extra: None, page: Page::Home, focus: 0, rows: vec![], scroll: 0.0, toast: None, edit: None, live: None, menu: false, compare: false, slide: 0.0,
            pair_pin: String::new(), busy: None, ports: (Ports::default().ctrl, Ports::default().stream), jobs: channel(), link, looking: Arc::new(AtomicBool::new(true)), addr: Arc::new(Mutex::new(None)), active: true, old: Pad::default(), rep: Instant::now(), keys: 0, half: [None, None],
            direct, script, full: asked.inside, quit: false, born: Instant::now(), mouse: (0.0, 0.0), alive: Instant::now(), last: Instant::now(),
            ls: crate::lsfg::find().is_some(), claimed: false, gen: None, same: None, cad: Cadence::default(), pace: Pace::new(), t: 1.0, due: Duration::from_millis(8), hz: 60, stamp: None, soon: None, count: (0, Instant::now(), 0), nap: Nap::new()?, shown: Instant::now(), last_play: None, tick_at: Instant::now() })
    }
    /// Чем картинка увеличивается на самом деле: без улучшения NVIDIA подставляется FSR.
    fn way(&self) -> Mode { if self.opt.mode == Mode::Nvidia && self.live.as_ref().is_some_and(|l| l.vsr == Some(false)) { Mode::Fsr } else { self.opt.mode } }
    fn say(&mut self, t: impl Into<String>, bad: bool) { self.toast = Some((t.into(), Instant::now(), bad)) }
    fn go(&mut self, p: Page) { self.page = p; self.focus = 0; self.scroll = 0.0 }

    fn main(&mut self, rx: Receiver<In>) -> Result<()> {
        // поиск консолей идёт отдельно и только пока открыт список
        let (tx, on, at) = (self.jobs.0.clone(), self.looking.clone(), self.addr.clone());
        if self.direct.is_none() && self.script.is_none() { std::thread::spawn(move || loop {
            if on.load(Relaxed) { let x = *at.lock().unwrap(); if tx.send(Job::Found(find::search(x, Duration::from_millis(1200)))).is_err() { return } }
            std::thread::sleep(Duration::from_millis(1500));
        }); }
        crate::journal::note(format!("программа открыта{}", if self.inside { " из Orbit" } else { "" }));
        self.refresh(vec![]);
        if let Some((ip, ports, p, wake)) = self.direct.take() { self.ports = (ports.ctrl, ports.stream); self.start(ip, p, wake) }
        while !self.quit {
            let mut shot = None;
            if let Some(s) = &self.script { if let Ok(o) = s.try_recv() { match o { Order::See(f) => self.refresh(f), Order::Gen(n) => self.opt.gen = n, Order::Way(b) => self.opt.lsfg = b, Order::Shot(p) => shot = Some(p), Order::Mode(m) => { self.opt.mode = m; if let Some(l) = &mut self.live { l.vsr = None; l.tried = None; l.dull = 0; l.total = 0.0; l.show = 0.0 } } Order::Menu => { self.menu ^= true; self.focus = 3 } Order::Numbers => if self.live.is_some() && self.opt.gen > 0 && !self.count_line().is_empty() { println!("{} (монитор {} Гц); до экрана {:.1}", self.count_line(), self.hz, self.live.as_ref().unwrap().total) } else if self.live.is_none() { println!("нет сеанса: {:?}", self.toast.as_ref().map(|t| &t.0)) } else if let Some(l) = &self.live { print!("картинка идёт: {}; ", l.ok() && l.seen.elapsed().as_millis() < 100); println!("{}: до экрана {:.2}, приём {:.2}, распаковка и вывод {:.2}, звук {} мс, {:?}", self.way().name(), l.total, l.build, l.show, l.sp.hear.load(Relaxed), l.play.as_ref().map(|p| *p.link.stats.lock().unwrap())) }, Order::Ports(a, b) => self.ports = (a, b), Order::Look(n) => { self.opt.look = n % 10; self.opt.light = n >= 10 } Order::Page(n) => { self.menu = false; match n { 0 => self.go(Page::Home), 1 => self.go(Page::Setup), 2 => self.go(Page::Pair(0)), _ => self.edit = Some(Edit { what: Act::Pin, title: "Код с экрана PS5".into(), text: "4821".into(), digits: true, max: 8, cur: 5 }) } } Order::Again => { let k = self.live.as_ref().map(|l| (l.ip, l.paired.clone())); self.stop(); if let Some((ip, p)) = k { self.start(ip, p, false) } } Order::Quit => self.quit = true } } }
            while let Ok(e) = rx.try_recv() { self.input(e)? }
            self.pad();
            self.work();
            self.again();
            self.meet();
            self.listen();
            self.looking.store(self.live.as_ref().is_none_or(|l| l.retry.is_some()), Relaxed);
            HIDE.store(self.live.as_ref().is_some_and(|l| l.ok()) && !self.menu && self.edit.is_none(), Relaxed);
            self.claim();
            pad::LIVE.store(self.active && !self.menu && self.edit.is_none() && self.live.is_some(), Relaxed);
            let to = if self.menu { 1.0 } else { 0.0 };
            let moving = (self.slide - to).abs() > 0.002;
            self.slide = if moving { self.slide + (to - self.slide) * 0.2 } else { to };
            if self.live.as_ref().is_some_and(|l| l.on) {
                let mut fresh = self.frame()?;
                let step = self.tick(&mut fresh)?;
                let over = moving || self.live.as_ref().is_some_and(|l| l.retry.is_some() || l.seen.elapsed() > Duration::from_millis(1200)) || self.menu || self.edit.is_some() || self.toast.is_some() || shot.is_some();
                if step || shot.is_some() || (over && (self.opt.gen == 0 || self.live.as_ref().is_some_and(|l| l.seen.elapsed() > Duration::from_millis(60))) && self.last.elapsed() > Duration::from_millis(18)) { self.last = Instant::now(); self.paint(fresh, shot)? }
            } else { self.paint(None, shot)?; if !self.active { std::thread::sleep(Duration::from_millis(80)) } }
        }
        if self.inside { home(self.h) } else { unsafe { let _ = ShowWindowAsync(self.h, SW_HIDE); } }
        self.stop();
        self.ended(Duration::from_secs(4));
        feel::rest();
        crate::journal::note("программа закрыта");
        Ok(())
    }
    fn refresh(&mut self, f: Vec<Found>) {
        let keep = self.hosts.get(self.focus).map(|h| h.id.clone());
        let mut o: Vec<Host> = f.into_iter().map(|f| Host { known: self.known.iter().position(|k| k.mac.eq_ignore_ascii_case(&f.id)), name: f.name, ip: f.ip, id: f.id, ready: f.ready, seen: true }).collect();
        for (i, k) in self.known.iter().enumerate() {
            if !o.iter().any(|h| h.known == Some(i)) { o.push(Host { name: k.name.clone(), ip: k.ip.parse().unwrap_or(IpAddr::from([0, 0, 0, 0])), id: k.mac.clone(), ready: false, seen: false, known: Some(i) }) }
        }
        o.sort_by_key(|h| (h.known.is_none(), h.name.clone()));
        self.hosts = o;
        if self.page == Page::Home && self.menu_free() { if let Some(i) = keep.and_then(|k| self.hosts.iter().position(|h| h.id == k)) { self.focus = i } }
    }
    /// Консоль найдена — подключаемся сами; нет её восемь секунд — показываем список.
    fn meet(&mut self) {
        if !self.auto || !self.menu_free() { return }
        if let Some(i) = self.hosts.iter().position(|h| h.seen && h.known.is_some()) { self.connect(i) }
        else if self.born.elapsed() > Duration::from_secs(8) { self.auto = false; self.say("Консоль не видна в сети. Проверьте, что она включена или в режиме покоя", true) }
    }
    fn menu_free(&self) -> bool { self.live.is_none() && self.edit.is_none() }

    // ---------- игра ----------
    fn connect(&mut self, i: usize) {
        let Some(h) = self.hosts.get(i) else { return };
        let Some(k) = h.known else { self.pair_pin.clear(); return self.go(Page::Pair(i)) };
        let p = self.known[k].clone();
        let (ip, ready) = (h.ip, h.ready);
        self.start(ip, p, !ready);
    }
    fn start(&mut self, ip: IpAddr, p: Paired, wake: bool) {
        self.live = Some(Live { play: None, retry: wake.then(|| Retry::new(true, Instant::now())), name: p.name.clone(), paired: p, ip, seen: Instant::now(), video: channel().1, sp: Speaker::new(), dec: None, codec: Codec::Hevc, head: vec![], size: (1920, 1080), pic: None,
            step: if wake { "Бужу консоль" } else { "Соединяюсь" }.into(), on: false, n: 0, errs: 0, build: 0.0, show: 0.0, total: 0.0, vsr: None, tried: None, dull: 0 });
        self.menu = false; self.busy = None;
        self.cad = Cadence::default(); self.pace.rate(60.0);
        if let Some(g) = &mut self.gen { g.wide = false }
        if !wake { self.dial() }
        self.auto = false;
        let full = self.opt.full || self.inside;
        if full != self.full { self.window(full) }
    }
    /// Одна попытка подключения; прежняя картинка остаётся на экране.
    fn dial(&mut self) {
        self.ended(Duration::from_millis(2600));
        crate::journal::note("подключаюсь");
        let hevc = self.opt.hevc && Decoder::new(&self.g, Codec::Hevc, 1920, 1080, 60).is_ok();
        let Some(l) = &mut self.live else { return };
        l.drop_play();
        l.codec = if hevc { Codec::Hevc } else { Codec::H264 };
        let ((vt, video), (st, sr)) = (channel(), channel());
        l.sp = Speaker::new();
        l.sp.volume.store(self.opt.volume, Relaxed);
        sound::receive(sr, l.sp.clone());
        let play = Play::start(l.ip, Ports { ctrl: self.ports.0, stream: self.ports.1 }, l.paired.clone(), Want { width: 1920, height: 1080, fps: 60, kbps: self.opt.mbit * 1000, codec: l.codec }, vt, st);
        *self.link.lock().unwrap() = Some(play.link.clone());
        l.video = video; l.dec = None; l.head.clear(); l.play = Some(play);
    }
    /// Пробуждение и восстановление связи.
    fn again(&mut self) {
        let Some(l) = &mut self.live else { return };
        if l.play.is_some() { return }
        let host = self.hosts.iter().find(|h| h.id.eq_ignore_ascii_case(&l.paired.mac) && h.seen);
        if let Some(h) = host { l.ip = h.ip }
        let see = match host { Some(h) if h.ready => Sight::Awake, Some(_) => Sight::Asleep, None => Sight::Nothing };
        let Some(r) = &mut l.retry else { return };
        match r.step(see, Instant::now()) {
            Do::Wait => {}
            Do::Wake => { let _ = find::wake(l.ip, &l.paired); }
            Do::Dial => { if !l.on { l.step = "Консоль проснулась, подключаюсь".into() } self.dial() }
            Do::Stop(t) => { crate::journal::note(format!("больше не пробую: {t}")); self.stop(); self.say(t, true) }
        }
    }
    /// Дождаться, пока прошлый сеанс попрощается с консолью.
    fn ended(&mut self, wait: Duration) {
        let Some(p) = self.last_play.take() else { return };
        let end = Instant::now() + wait;
        loop { match p.tell.recv_timeout(end.saturating_duration_since(Instant::now())) { Ok(Tell::Closed(..)) | Err(_) => return, _ => {} } }
    }
    /// Пока идёт сеанс, PS и Create + Options принадлежат консоли: Orbit видит метку на окне и не вмешивается.
    fn claim(&mut self) {
        let on = self.live.is_some();
        if on != self.claimed { self.claimed = on; unsafe { if on { let _ = SetPropW(self.h, w!("OrbitPlayLive"), Some(HANDLE(1 as _))); } else { let _ = RemovePropW(self.h, w!("OrbitPlayLive")); } } }
    }
    fn stop(&mut self) {
        if let Some(mut l) = self.live.take() { self.last_play = l.drop_play().or(self.last_play.take()) }
        *self.link.lock().unwrap() = None;
        feel::send(feel::Job::Rest(None));
        self.menu = false; self.slide = 0.0; self.edit = None; self.focus = 0;
        unsafe { SetThreadExecutionState(ES_CONTINUOUS); }
    }
    fn window(&mut self, full: bool) { self.full = full; unsafe { let _ = PostMessageW(Some(self.h), FULL, WPARAM(full as usize), LPARAM(0)); } }
    /// Взять все пришедшие кадры: распаковать каждый, показать самый свежий.
    fn frame(&mut self) -> Result<Option<(Instant, Instant)>> {
        let quick = self.menu || self.toast.is_some() || self.slide > 0.0;
        let l = self.live.as_mut().unwrap();
        let mut next = if self.opt.gen > 0 {
            let end = Instant::now() + self.due.min(Duration::from_millis(8));
            loop {
                if let Ok(f) = l.video.try_recv() { break Some(f) }
                let left = end.saturating_duration_since(Instant::now());
                if left.is_zero() { break None }
                self.nap.wait(left.min(Duration::from_millis(1)));
            }
        } else { match l.video.recv_timeout(Duration::from_millis(if quick { 5 } else { 8 })) { Ok(f) => Some(f), Err(RecvTimeoutError::Timeout) => None, Err(_) => { std::thread::sleep(Duration::from_millis(5)); None } } };
        let mut fresh = None;
        while let Some(f) = next.take() {
            if let Some(p) = &f.head { l.head = p.head.to_vec(); l.size = (p.width, p.height); l.dec = None }
            let mut data = vec![];
            if l.dec.is_none() {
                match Decoder::new(&self.g, l.codec, l.size.0, l.size.1, 60) { Ok(d) => l.dec = Some(d), Err(e) => { l.errs += 1; if l.errs > 20 { let t = format!("Видеокарта не распаковывает видео: {}", e.message()); self.stop(); self.say(t, true); return Ok(None) } } }
                data.extend_from_slice(&l.head);
            }
            data.extend_from_slice(&f.data);
            l.n += 1;
            if let Some(d) = &mut l.dec {
                match d.decode(&data, l.n * 166_667) {
                    Ok(Some(p)) => { l.seen = Instant::now(); l.pic = Some(p); fresh = Some((f.first, f.done)); l.errs = 0 }
                    Ok(None) => {}
                    // декодер споткнулся: начинаем заново с полного кадра
                    Err(_) => { l.dec = None; l.errs += 1; if let Some(p) = &l.play { p.link.refresh.store(true, Relaxed) } }
                }
            }
            next = l.video.try_recv().ok();
        }
        Ok(fresh)
    }
    /// Генерация кадров: пора ли показывать и что именно.
    fn tick(&mut self, fresh: &mut Option<(Instant, Instant)>) -> Result<bool> {
        if self.opt.gen == 0 { if fresh.is_some() { self.count.0 += 1 } return Ok(fresh.is_some()) }
        if self.gen.is_none() { match Gen::new(&self.g) { Ok(g) => self.gen = Some(g), Err(e) => { self.opt.gen = 0; self.say(format!("Генерация кадров не запустилась: {}", e.message()), true); return Ok(fresh.is_some()) } } }
        self.model();
        if let Some(f) = fresh.take().filter(|_| !self.repeat()) {
            self.soon = Some(f);
            self.pace.arrive(Instant::now());
            if self.opt.gen > 1 { self.stamp = self.soon.take(); self.feed()? }
        }
        if self.opt.gen == 1 {
            // закрытое другим окном Windows не придерживает: держим частоту монитора сами
            let left = Duration::from_secs_f64(0.92 / self.hz as f64).saturating_sub(self.shown.elapsed());
            if !left.is_zero() { self.nap.wait(left) }
        }
        let now = Instant::now();
        let t = if self.opt.gen == 1 {
            if self.pace.turn(now) { *fresh = std::mem::replace(&mut self.stamp, self.soon.take()); self.feed()? } // прошлый кадр виден целиком именно сейчас
            let t = self.pace.free(now);
            self.due = Duration::from_millis(if t.is_some() { 0 } else { 1 });
            t
        } else { let (t, d) = self.pace.times(self.opt.gen * if self.cad.half { 2 } else { 1 }, now); self.due = d; t };
        if let Some(t) = t { self.t = t; self.shown = now; self.count.0 += 1; if t >= 1.0 && self.opt.gen > 1 { *fresh = self.stamp.take() } }
        Ok(t.is_some())
    }
    /// Включить или выключить модель LSFG 4. Не вышло — говорим почему и строим кадры сами.
    fn model(&mut self) {
        let Some(g) = &mut self.gen else { return };
        if g.lsfg.is_some() == self.opt.lsfg { return }
        if !self.opt.lsfg { g.lsfg = None; g.reset(); return }
        match crate::lsfg::Lsfg::new(&self.g) {
            Ok(l) => { g.lsfg = Some(l); g.reset(); crate::journal::note("кадры строит LSFG 4") }
            Err(e) => self.no_lsfg(&e),
        }
    }
    fn no_lsfg(&mut self, e: &str) {
        crate::journal::note(format!("LSFG 4 не запустилась: {e}"));
        self.opt.lsfg = false;
        if let Some(g) = &mut self.gen { g.lsfg = None; g.reset() }
        self.say(format!("LSFG 4 не запустилась: {e}. Кадры строит Orbit"), true);
    }
    /// Игры в 30 к/с приходят с консоли как 60 с повторами. Между одинаковыми картинками строить нечего: повтор пропускаем, а движение ищем между настоящими.
    fn repeat(&mut self) -> bool {
        let Some(p) = self.live.as_ref().and_then(|l| l.pic.as_ref()) else { return false };
        if self.same.is_none() { self.same = Same::new(&self.g).ok() }
        let Some(v) = self.same.as_mut().and_then(|s| s.moved(&self.g, &mut self.sc, p).ok()) else { return false };
        let was = self.cad.half;
        let skip = self.cad.repeat(v);
        if was != self.cad.half {
            self.pace.rate(if self.cad.half { 30.0 } else { 60.0 });
            if let Some(g) = &mut self.gen { g.wide = self.cad.half }
            crate::journal::note(if self.cad.half { "игра идёт в 30 к/с: повторы пропускаю" } else { "игра идёт в 60 к/с" });
        }
        skip
    }
    /// Отдать генератору новый настоящий кадр.
    fn feed(&mut self) -> Result<()> {
        let Some(mut n) = self.gen.take() else { return Ok(()) };
        let mut r = Ok(());
        if let Some(p) = self.live.as_mut().and_then(|l| l.pic.take()) {
            let (g, size) = (self.g.clone(), (self.scr.w, self.scr.h));
            r = n.push(&g, size, |to| self.draw(&p, to));
            if let Some(l) = &mut self.live { l.pic = Some(p) }
        }
        self.gen = Some(n);
        if let (Err(e), true) = (&r, self.opt.lsfg) { let t = e.message(); self.no_lsfg(&t); return Ok(()) }
        r
    }
    fn count_line(&self) -> String {
        if self.opt.gen == 0 { return format!("{}, без генерации", self.count.2) }
        format!("{} из {}{}, расчёт {} мс", self.count.2, (1.0 / self.pace.period).round(), if self.opt.lsfg { ", LSFG 4" } else { "" }, ms(self.gen.as_ref().map_or(0.0, |g| g.clock.ms)))
    }
    fn listen(&mut self) {
        let (mut end, mut back) = (None, false);
        let mut pin = None;
        let Some(l) = &mut self.live else { return };
        let Some(play) = &l.play else { return };
        while let Ok(t) = play.tell.try_recv() {
            match t {
                Tell::Step(s) => if l.retry.is_none() { l.step = s.into() },
                Tell::Pin(again) => pin = Some(again),
                Tell::Event(Event::Connected) => { back = l.retry.take().is_some_and(|r| !r.wake) && l.on; l.on = true; l.seen = Instant::now() }
                Tell::Closed(e, more) => end = Some((e, more)),
            }
        }
        if let Some(again) = pin { self.edit = Some(Edit { what: Act::Home, title: if again { "Код не подошёл. Код входа в профиль на консоли" } else { "Код входа в профиль на консоли" }.into(), text: String::new(), digits: true, max: 4, cur: 0 }) }
        if back { self.say("Связь восстановлена", false) }
        if let Some((e, more)) = end {
            let l = self.live.as_mut().unwrap();
            let busy = e.as_deref() == Some(crate::http::BUSY);
            // первая попытка сразу после отключения часто неудачна: консоль ещё закрывает прошлый сеанс
            if (more || !l.on) && e.as_deref().is_some_and(|e| !crate::http::hopeless(e)) {
                l.drop_play();
                if !l.on { l.step = if busy { "PS5 ещё закрывает прошлый сеанс, это до 40 секунд. Подключусь сама" } else { "PS5 ещё не готова, пробую снова" }.into() }
                let r = l.retry.get_or_insert_with(|| Retry::new(false, Instant::now()));
                r.busy = busy; r.first = !l.on;
                r.failed(Instant::now());
                *self.link.lock().unwrap() = None;
                feel::send(feel::Job::Rest(None));
                self.menu = false;
            } else { self.stop(); if let Some(e) = e { self.say(e, true) } }
        }
        if self.live.as_ref().is_some_and(|l| l.on) && self.alive.elapsed() > Duration::from_secs(20) { self.alive = Instant::now(); unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED); } }
    }
    fn work(&mut self) {
        while let Ok(j) = self.jobs.1.try_recv() {
            match j {
                Job::Found(f) => {
                    // роутер мог выдать консоли другой адрес
                    let mut moved = false;
                    for x in &f { if let Some(k) = self.known.iter_mut().find(|k| k.mac.eq_ignore_ascii_case(&x.id)) { if k.ip != x.ip.to_string() { k.ip = x.ip.to_string(); moved = true } } }
                    if moved { store::save_consoles(&self.known); }
                    self.refresh(f);
                }
                Job::Pair(r) => { self.busy = None; match r {
                    Ok(p) => { self.known.retain(|k| k.mac != p.mac); let t = format!("Готово: {} привязана", p.name); self.known.push(p); if !store::save_consoles(&self.known) { self.say("Привязка есть, но сохранить её не удалось", true) } else { self.say(t, false) } self.refresh(vec![]); self.go(Page::Home) }
                    Err(e) => self.say(e, true),
                } }
                Job::Account(r) => { self.busy = None; match r { Ok(a) => { self.opt.account = a; store::save(&self.opt); self.say("Учётная запись определена. Теперь введите код с экрана PS5", false); self.focus = 3 } Err(e) => self.say(e, true) } }
            }
        }
        if self.toast.as_ref().is_some_and(|t| t.1.elapsed() > Duration::from_secs(if t.2 { 7 } else { 4 })) { self.toast = None }
    }

    // ---------- управление ----------
    fn list(&self) -> Vec<Row> {
        let o = &self.opt;
        let on = |b: bool| if b { "Включено" } else { "Выключено" };
        let shake = ["Выключена", "Слабая", "Обычная", "Сильная"][o.shake.min(3) as usize];
        if self.live.is_some() {
            if !self.menu { return vec![] }
            let l = self.live.as_ref().unwrap();
            let nv = if o.mode != Mode::Nvidia { "Способ увеличения" } else { match l.vsr { Some(false) => "Выключено в NVIDIA app", Some(true) => "Улучшение работает", None => "Проверяю" } };
            let mut v = vec![row(Act::Mode, "Картинка", nv, o.mode.name(), true), row(Act::Compare, "Сравнение", "Слева обычная", on(self.compare), true)];
            if o.mode == Mode::Fsr { v.push(row(Act::Calm, "Очистка от шума", "Убирает рябь сжатия", ["Выключена", "Слабая", "Средняя", "Сильная"][o.calm.min(3) as usize], true)); v.push(row(Act::Sharp, "Резкость FSR", "", &format!("{} из 10", o.sharp), true)) }
            let hint = match o.gen { n if n > 0 && self.cad.half => format!("Игра 30 к/с, +{} мс", [41, 25, 28, 30][n as usize - 1]), 0 => "Достраивает промежуточные кадры".to_string(), 1 => format!("Самая плавная, {} Гц, +24 мс", self.hz), n if n * 60 > self.hz + 2 => format!("Монитор {} Гц покажет не все", self.hz), n => format!("Плавнее, задержка +{} мс", [8, 11, 13][n as usize - 2]) };
            v.push(row(Act::Gen, "Генерация кадров", &hint, &match o.gen { 0 => "Выключена".to_string(), 1 => "Под монитор".into(), n => format!("x{n}, {} к/с", n * 60) }, true));
            if o.gen > 0 { v.push(row(Act::Way, "Чем строить кадры", if !self.ls { "LSFG 4 — из Lossless Scaling" } else if o.lsfg { "Для быстрых сцен" } else { "Легче для видеокарты" }, if o.lsfg { "LSFG 4" } else { "Orbit" }, true)) }
            v.extend([row(Act::Stats, "Цифры на экране", "Задержка, потери, поток", on(o.stats), true), row(Act::Volume, "Громкость", "", &format!("{} %", o.volume), true),
                row(Act::Shake, "Вибрация", "Геймпад на компьютере", shake, true), row(Act::Trigger, "Упругие курки", "Только DualSense", on(o.trigger), true),
                row(Act::Quality, "Качество потока", "Со следующего подключения", &format!("{} Мбит/с", o.mbit), true), row(Act::Full, "Полный экран", "Alt + Enter", on(self.full), true),
                row(Act::Home, "Кнопка PS", "Нажать её на консоли", "", false), row(Act::Rest, "Усыпить консоль", "Режим покоя и отключение", "", false), row(Act::Leave, if self.inside { "Вернуться в Orbit" } else { "Отключиться" }, "Консоль останется включённой", "", false), row(Act::Close, "Вернуться в игру", "", "", false)]);
            return v;
        }
        match &self.page {
            Page::Home => {
                let mut v: Vec<Row> = self.hosts.iter().enumerate().map(|(i, h)| row(Act::Host(i), &h.name, match (h.known.is_some(), h.seen, h.ready) { (true, true, true) => "Включена. Нажмите, чтобы играть", (true, true, false) => "В режиме покоя. Нажмите, чтобы разбудить и играть", (true, false, _) => "Не видна в сети. Нажмите, чтобы попробовать разбудить", (false, _, true) => "Новая консоль. Нажмите, чтобы привязать", _ => "Новая консоль в режиме покоя: сначала включите её" }, if h.known.is_some() { "" } else { "Привязать" }, false)).collect();
                v.extend([row(Act::Address, "Указать адрес консоли", "Если она не нашлась сама", &self.extra.map(|a| a.to_string()).unwrap_or_default(), false), row(Act::Setup, "Настройки", "", "", false), row(Act::Quit, if self.inside { "Вернуться в Orbit" } else { "Выход" }, "", "", false)]);
                v
            }
            Page::Setup => {
                let mut v = vec![row(Act::Mode, "Картинка", "Как увеличивать картинку до размера экрана", o.mode.name(), true), row(Act::Quality, "Качество потока", "Для проводной сети — 50, для слабого Wi-Fi — 15–30", &format!("{} Мбит/с", o.mbit), true),
                    row(Act::Codec, "Сжатие видео", "H.265 чище при том же потоке", if o.hevc { "H.265" } else { "H.264" }, true), row(Act::Stats, "Цифры на экране", "Задержка, потери, поток", on(o.stats), true), row(Act::Full, "Полный экран в игре", "", on(o.full), true)];
                v.extend([row(Act::Shake, "Вибрация", "Геймпад на компьютере", shake, true), row(Act::Trigger, "Упругие курки", "Только DualSense", on(o.trigger), true)]);
                if !self.known.is_empty() { v.push(row(Act::Forget, "Забыть консоли", "Удалить все привязки с этого компьютера", &self.known.len().to_string(), false)) }
                v.push(row(Act::Back, "Назад", "", "", false));
                v
            }
            Page::Pair(_) => vec![row(Act::Browser, "1. Войти в PSN", "Откроется сайт Sony в браузере. Пароль программа не видит", "", false), row(Act::Paste, "2. Вставить адрес после входа", "Скопируйте адрес страницы, где написано redirect, и нажмите сюда", "", false),
                row(Act::Account, "Номер учётной записи", "Заполнится сам или введите вручную", if o.account.is_empty() { "нет" } else { "есть" }, false), row(Act::Pin, "3. Код с экрана PS5", "Восемь цифр", &self.pair_pin, false), row(Act::Pair, "Привязать", "", "", false), row(Act::Back, "Назад", "", "", false)],
        }
    }
    fn act(&mut self, a: Act, dir: i32) {
        let o = &mut self.opt;
        let step = |v: u32, by: i32, lo: i32, hi: i32| (v as i32 + by).clamp(lo, hi) as u32;
        let turn = if dir == 0 { 1 } else { dir };
        match a {
            Act::Mode => {
                let all: Vec<Mode> = Mode::ALL.into_iter().filter(|m| self.g.nvidia || *m != Mode::Nvidia).collect();
                let i = all.iter().position(|m| *m == o.mode).unwrap_or(0) as i32;
                o.mode = all[(i + turn).rem_euclid(all.len() as i32) as usize];
                if let Some(l) = &mut self.live { l.vsr = None; l.tried = None; l.dull = 0 }
            }
            Act::Compare => self.compare ^= true,
            Act::Calm => o.calm = (o.calm as i32 + turn).rem_euclid(4) as u32,
            Act::Gen => { o.gen = (o.gen as i32 + turn).rem_euclid(5) as u32; if let Some(g) = &mut self.gen { g.reset() } }
            Act::Way if !o.lsfg && crate::lsfg::find().is_none() => { self.ls = false; return self.say("Для LSFG 4 нужна программа Lossless Scaling. Купите и установите её в Steam, запускать не надо", true) }
            Act::Way => { o.lsfg ^= true; self.ls = true }
            Act::Sharp => o.sharp = step(o.sharp, turn, 0, 10),
            Act::Shake => { o.shake = (o.shake as i32 + turn).rem_euclid(4) as u32; feel::SHAKE.store(o.shake, Relaxed) }
            Act::Trigger => { o.trigger ^= true; feel::TRIGGERS.store(o.trigger, Relaxed) }
            Act::Stats => o.stats ^= true,
            Act::Codec => o.hevc ^= true,
            Act::Volume => { o.volume = step(o.volume, turn * 5, 0, 100); if let Some(l) = &self.live { l.sp.volume.store(o.volume, Relaxed) } }
            Act::Quality => { let all = [10, 15, 20, 30, 40, 50, 65, 80]; let i = all.iter().position(|m| *m == o.mbit).unwrap_or(5) as i32; o.mbit = all[(i + turn).rem_euclid(8) as usize] }
            Act::Full => { o.full ^= true; let f = o.full; if self.live.is_some() { self.window(f) } }
            _ if dir != 0 => return,
            Act::Host(i) => return self.connect(i),
            Act::Search => return,
            Act::Address => { self.edit = Some(Edit { what: a, title: "Адрес консоли в домашней сети, например 192.168.1.5".into(), text: self.extra.map(|a| a.to_string()).unwrap_or_default(), digits: false, max: 40, cur: 0 }); return }
            Act::Setup => return self.go(Page::Setup),
            Act::Quit => { self.quit = true; return }
            Act::Back => return self.back(),
            Act::Forget => { self.known.clear(); store::save_consoles(&self.known); self.refresh(vec![]); return self.say("Привязки удалены", false) }
            Act::Browser => { unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(login::page()), None, None, SW_SHOWNORMAL); } return self.say("Войдите, скопируйте адрес страницы со словом redirect и нажмите второй пункт", false) }
            Act::Paste => {
                let t = clipboard(self.h).unwrap_or_default();
                if login::code(&t).is_none() { return self.say("В буфере обмена нет нужного адреса. Он начинается с https://remoteplay.dl.playstation.net", true) }
                self.busy = Some("Узнаю номер учётной записи".into());
                let tx = self.jobs.0.clone();
                std::thread::spawn(move || { let _ = tx.send(Job::Account(login::account(&t))); });
                return;
            }
            Act::Account => { self.edit = Some(Edit { what: a, title: "Номер учётной записи PSN".into(), text: String::new(), digits: false, max: 24, cur: 0 }); return }
            Act::Pin => { self.edit = Some(Edit { what: a, title: "Код с экрана PS5".into(), text: self.pair_pin.clone(), digits: true, max: 8, cur: 0 }); return }
            Act::Pair => {
                let Page::Pair(i) = self.page else { return };
                let (Some(h), Some(acc)) = (self.hosts.get(i), find::account(&self.opt.account)) else { return self.say("Сначала нужен номер учётной записи: пункты 1 и 2", true) };
                if self.pair_pin.len() != 8 { return self.say("Введите восемь цифр с экрана PS5", true) }
                let (ip, name, id, pin, tx) = (h.ip, h.name.clone(), h.id.clone(), self.pair_pin.parse().unwrap_or(0), self.jobs.0.clone());
                self.busy = Some("Привязываю".into());
                std::thread::spawn(move || { let r = find::pair(ip, true, &acc, pin).map(|mut p| { if p.name.is_empty() { p.name = name } if p.mac.is_empty() { p.mac = id } p.ip = ip.to_string(); p }); let _ = tx.send(Job::Pair(r)); });
                return;
            }
            Act::Home => { self.menu = false; pad::KEYS.fetch_or(pad::PS, Relaxed); std::thread::spawn(|| { std::thread::sleep(Duration::from_millis(250)); pad::KEYS.fetch_and(!pad::PS, Relaxed) }); return }
            Act::Rest => { if let Some(p) = self.live.as_ref().and_then(|l| l.play.as_ref()) { p.sleep() } std::thread::sleep(Duration::from_millis(150)); self.stop(); return self.say("Консоль уходит в режим покоя", false) }
            Act::Leave => { if self.inside { self.quit = true; return } return self.stop() }
            Act::Close => { self.menu = false; return }
        }
        store::save(&self.opt);
    }
    fn back(&mut self) {
        if self.edit.is_some() { if self.live.is_some() && !self.live.as_ref().unwrap().on { self.stop() } self.edit = None; return }
        if self.live.is_some() { if self.live.as_ref().unwrap().ok() { self.menu ^= true; self.focus = 0; self.scroll = 0.0 } else { self.stop() } return }
        if self.auto { self.auto = false; return }
        if self.page != Page::Home { self.go(Page::Home) } else if self.inside { self.quit = true }
    }
    fn done(&mut self) {
        let Some(e) = self.edit.take() else { return };
        match e.what {
            Act::Pin => { self.pair_pin = e.text; if self.pair_pin.len() == 8 { self.focus = 4 } }
            Act::Home => { if let Some(p) = self.live.as_ref().and_then(|l| l.play.as_ref()) { p.pin(&e.text) } }
            Act::Account => if let Some(a) = find::account(&e.text) { self.opt.account = crypt::b64(&a); store::save(&self.opt); } else if !e.text.is_empty() { self.say("Это не похоже на номер учётной записи", true) },
            Act::Address => if e.text.trim().is_empty() { self.extra = None; *self.addr.lock().unwrap() = None } else if let Ok(a) = e.text.trim().parse() { self.extra = Some(a); *self.addr.lock().unwrap() = Some(a); self.say("Ищу консоль по этому адресу", false) } else { self.say("Адрес должен быть вида 192.168.1.5", true) },
            _ => {}
        }
    }
    fn put(&mut self, c: char) {
        let Some(e) = &mut self.edit else { return };
        if c == '\u{8}' { e.text.pop(); return }
        if c == '\u{16}' { let t = clipboard(self.h).unwrap_or_default(); for c in t.trim().chars().take(64) { if c != '\u{16}' && c != '\u{8}' { self.put(c) } } return }
        if c.is_control() || e.text.chars().count() >= e.max || (e.digits && !c.is_ascii_digit()) { return }
        e.text.push(c);
        if e.digits && e.text.len() == e.max { self.done() }
    }
    fn nav(&mut self, dx: i32, dy: i32) {
        if let Some(e) = &mut self.edit { if e.digits { e.cur = (e.cur as i32 + dx + 11).rem_euclid(11) as usize } return }
        let n = self.rows.len();
        if n == 0 { return }
        if dy != 0 { self.focus = (self.focus as i32 + dy).rem_euclid(n as i32) as usize }
        if dx != 0 { if let Some((_, r)) = self.rows.get(self.focus) {
            if r.pick { let a = r.act.clone(); self.act(a, dx) }
            // у PlayStation 3 разделы стоят в ряд
            else if self.opt.look == 3 && self.live.is_none() { match self.page { Page::Home if dx < 0 => self.go(Page::Setup), Page::Setup if dx > 0 => self.back(), _ => {} } }
        } }
    }
    fn ok(&mut self) {
        if let Some(e) = &self.edit { if e.digits { let c = if e.cur == 10 { '\u{8}' } else { (b'0' + e.cur as u8) as char }; self.put(c) } else { self.done() } return }
        if self.busy.is_some() || self.auto { return }
        if let Some((_, r)) = self.rows.get(self.focus) { let a = r.act.clone(); self.act(a, 0) }
    }
    fn input(&mut self, e: In) -> Result<()> {
        let playing = self.live.as_ref().is_some_and(|l| l.ok()) && !self.menu && self.edit.is_none();
        match e {
            In::Size(w, h) => self.scr.resize(&self.g, w, h)?,
            In::Focus(f) => { self.active = f; if !f { self.keys = 0; pad::KEYS.store(0, Relaxed) } }
            In::Close => self.quit = true,
            In::Full => { let f = !self.full; self.window(f); if self.live.is_some() { self.opt.full = f; store::save(&self.opt); } }
            In::Char(c) => if self.edit.is_some() { self.put(c) },
            In::Move(x, y) => { let (x, y) = self.point(x, y); if (x, y) != self.mouse { self.mouse = (x, y); if self.edit.is_none() { if let Some(i) = self.rows.iter().position(|r| r.0.has(x, y)) { self.focus = i } } } }
            In::Click(x, y) => if self.edit.is_none() { let (x, y) = self.point(x, y); if let Some(i) = self.rows.iter().position(|r| r.0.has(x, y)) { self.focus = i; self.ok() } },
            In::Wheel(d) => if !playing { self.nav(0, if d > 0.0 { -1 } else { 1 }) },
            In::Key(k, down) => {
                let vk = VIRTUAL_KEY(k);
                if playing {
                    let bit = match vk { VK_UP => pad::UP, VK_DOWN => pad::DOWN, VK_LEFT => pad::LEFT, VK_RIGHT => pad::RIGHT, VK_RETURN | VK_K => pad::CROSS, VK_BACK | VK_L => pad::CIRCLE, VK_J => pad::SQUARE, VK_I => pad::TRIANGLE, VK_Q => pad::L1, VK_E => pad::R1, VK_O => pad::OPTIONS, VK_TAB => pad::SHARE, VK_T => pad::TOUCH, VK_HOME => pad::PS, _ => 0 };
                    if bit != 0 { if down { self.keys |= bit } else { self.keys &= !bit } pad::KEYS.store(self.keys, Relaxed) }
                    if down { match vk {
                        VK_ESCAPE => self.back(),
                        VK_F1 | VK_F2 | VK_F3 => { let m = Mode::ALL[(k - VK_F1.0) as usize]; if m != Mode::Nvidia || self.g.nvidia { self.opt.mode = m; store::save(&self.opt); if let Some(l) = &mut self.live { l.vsr = None; l.tried = None; l.dull = 0 } self.say(m.name(), false) } }
                        VK_F4 => self.compare ^= true,
                        VK_F5 => { self.opt.stats ^= true; store::save(&self.opt); }
                        _ => {}
                    } }
                } else if down {
                    if self.keys != 0 { self.keys = 0; pad::KEYS.store(0, Relaxed) }
                    match vk { VK_UP => self.nav(0, -1), VK_DOWN => self.nav(0, 1), VK_LEFT => self.nav(-1, 0), VK_RIGHT => self.nav(1, 0), VK_ESCAPE => self.back(), VK_RETURN => if self.edit.is_some() { self.done() } else { self.ok() }, VK_F11 => self.input(In::Full)?, _ => {} }
                }
            }
        }
        Ok(())
    }
    fn pad(&mut self) {
        let p = pad::now();
        let ask = pad::MENU.swap(false, Relaxed);
        if !self.active { self.old = p; return }
        if ask && self.live.as_ref().is_some_and(|l| l.ok()) { if self.edit.is_none() { self.back() } self.old = p; return }
        if self.live.as_ref().is_some_and(|l| l.ok()) && !self.menu && self.edit.is_none() { self.old = p; return }
        let way = |p: &Pad| { let (x, y) = (p.stick[0] as i32, p.stick[1] as i32); let mut k = p.k; if x < -18000 { k |= pad::LEFT } if x > 18000 { k |= pad::RIGHT } if y < -18000 { k |= pad::UP } if y > 18000 { k |= pad::DOWN } k };
        let (now, was) = (way(&p), way(&self.old));
        // от клавиатуры эти же кнопки приходят отдельными событиями
        let now = now & !self.keys;
        let mut hit = now & !was;
        let dirs = pad::UP | pad::DOWN | pad::LEFT | pad::RIGHT;
        if hit & dirs != 0 { self.rep = Instant::now() + Duration::from_millis(380) } else if now & dirs != 0 && Instant::now() > self.rep { hit |= now & dirs; self.rep = Instant::now() + Duration::from_millis(95) }
        self.old = p;
        if hit & pad::UP != 0 { self.nav(0, -1) } if hit & pad::DOWN != 0 { self.nav(0, 1) } if hit & pad::LEFT != 0 { self.nav(-1, 0) } if hit & pad::RIGHT != 0 { self.nav(1, 0) }
        if hit & pad::CROSS != 0 { self.ok() } if hit & pad::CIRCLE != 0 { self.back() }
        if hit & pad::OPTIONS != 0 && self.edit.is_some() { self.done() }
    }

    // ---------- картинка ----------
    fn place(&self, p: &Picture) -> RECT {
        let (w, h) = (self.scr.w as f32, self.scr.h as f32);
        let k = (w / p.width as f32).min(h / p.height as f32);
        let (pw, ph) = ((p.width as f32 * k).round() as i32, (p.height as f32 * k).round() as i32);
        let (x, y) = ((w as i32 - pw) / 2, (h as i32 - ph) / 2);
        RECT { left: x, top: y, right: x + pw, bottom: y + ph }
    }
    fn picture(&mut self) -> Result<()> {
        let Some(l) = &mut self.live else { return Ok(()) };
        let Some(p) = l.pic.take() else { return Ok(()) };
        let size = (self.scr.w, self.scr.h);
        let r = if self.opt.gen > 0 && self.gen.as_ref().is_some_and(|g| g.has(size)) { let to = self.scr.view().clone(); self.gen.as_mut().unwrap().make(&self.g, self.t, &to); Ok(()) }
            else { self.scr.clear(&self.g); let to = self.scr.target().clone(); self.draw(&p, &to) };
        // раз в секунду, пока не ясно: действительно ли работает улучшение NVIDIA
        let l = self.live.as_mut().unwrap();
        if self.opt.mode == Mode::Nvidia && l.vsr != Some(true) && l.tried.is_none_or(|t| t.elapsed() > Duration::from_millis(1500)) {
            l.tried = Some(Instant::now());
            let (w, h) = (self.scr.w, self.scr.h);
            if w >= 512 && h >= 512 { match self.sc.works(&self.g, &p, w, h) { Ok(Some(true)) => { l.vsr = Some(true); l.dull = 0 } Ok(Some(false)) => { l.dull += 1; if l.dull == 3 { l.vsr = Some(false); self.say("Улучшение выключено в NVIDIA app (Система → Видео → RTX Video). Пока показываю FSR", true) } } _ => {} } }
        }
        self.live.as_mut().unwrap().pic = Some(p);
        r
    }
    fn draw(&mut self, p: &Picture, to: &ID3D11Texture2D) -> Result<()> { unsafe {
        let at = self.place(p);
        let mode = self.way();
        self.sc.calm = self.opt.calm.min(3);
        let sharp = (10 - self.opt.sharp) as f32 * 0.2;
        if !self.compare || mode == Mode::Plain { return self.sc.show(&self.g, p, mode, sharp, to, at) }
        let (w, h) = (self.scr.w, self.scr.h);
        for (i, m) in [Mode::Plain, mode].into_iter().enumerate() {
            if self.half[i].as_ref().is_none_or(|x| (x.0, x.1) != (w, h)) { self.half[i] = Some((w, h, self.g.texture(w, h, DXGI_FORMAT_B8G8R8A8_UNORM, D3D11_BIND_RENDER_TARGET, false)?)) }
            let t = self.half[i].as_ref().unwrap().2.clone();
            self.sc.show(&self.g, p, m, sharp, &t, at)?;
            let (a, b) = if i == 0 { (0, w / 2) } else { (w / 2, w) };
            self.g.ctx.CopySubresourceRegion(to, 0, a, 0, 0, &t, 0, Some(&D3D11_BOX { left: a, top: 0, front: 0, right: b, bottom: h, back: 1 }));
        }
        Ok(())
    } }
    fn paint(&mut self, fresh: Option<(Instant, Instant)>, shot: Option<String>) -> Result<()> {
        let game = self.live.as_ref().is_some_and(|l| l.pic.is_some());
        if game { self.picture()? }
        let mut ink = self.scr.begin();
        self.paint_all(&mut ink, game);
        self.scr.end(ink)?;
        if let Some(p) = shot { let (w, h, d) = self.g.pixels(self.scr.target())?; let _ = std::fs::write(format!("{p}_{w}x{h}.bgra"), d); }
        self.scr.show(!game || (self.opt.gen == 1 && self.live.as_ref().is_some_and(|l| l.ok())))?;
        if self.count.1.elapsed() > Duration::from_secs(1) { self.count = (0, Instant::now(), (self.count.0 as f32 / self.count.1.elapsed().as_secs_f32()).round() as u32); self.hz = refresh(self.h) }
        if let (Some((a, b)), Some(l)) = (fresh, &mut self.live) {
            split(b.duration_since(a).as_secs_f32() * 1000.0, &mut l.build);
            split(b.elapsed().as_secs_f32() * 1000.0, &mut l.show);
            split(a.elapsed().as_secs_f32() * 1000.0, &mut l.total);
        }
        Ok(())
    }
}
fn clipboard(h: HWND) -> Option<String> { unsafe {
    OpenClipboard(Some(h)).ok()?;
    let r = GetClipboardData(13).ok().and_then(|d| {
        let g = HGLOBAL(d.0);
        let p = GlobalLock(g) as *const u16;
        if p.is_null() { return None }
        let n = (0..GlobalSize(g) / 2).take_while(|i| *p.add(*i) != 0).count().min(8000);
        let t = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
        let _ = GlobalUnlock(g);
        Some(t)
    });
    let _ = CloseClipboard();
    r
} }

#[cfg(test)]
mod asked {
    use super::Asked;
    fn read(s: &str) -> Asked { Asked::read(&s.split(' ').map(String::from).collect::<Vec<_>>()) }
    #[test]
    fn theme_comes_from_orbit() {
        assert_eq!(read("--look 5 --hue 3b6fd0 --at -1920,40 --inside --go"), Asked { look: Some(5), light: false, hue: Some(0x3b6fd0), inside: true, go: true, at: Some((-1920, 40)) });
        // чужое и испорченное не мешает запуску
        assert_eq!(read("--look 9 --hue zz --at 5 --что-то"), Asked::default());
        assert_eq!(read(""), Asked::default());
        assert_eq!(read("--look"), Asked::default());
    }
}
