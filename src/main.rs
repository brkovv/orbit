#![cfg_attr(not(test), windows_subsystem = "windows")]
mod audio;
mod backs;
mod boot;
mod caps;
mod catalog;
mod clip;
mod depot;
mod disk;
mod emu;
mod epic;
mod fresh;
mod gfx;
mod intro;
mod heat;
mod keys;
mod load;
mod nap;
mod output;
mod pad;
mod panel;
mod advice;
mod board;
mod media;
mod meter;
mod multi;
mod quiet;
mod reach;
mod rec;
mod update;
mod services;
mod shop;
mod shot;
mod side;
mod skin;
mod spotify;
mod start;
mod stats;
mod steam;
mod stores;
mod system;
mod toast;
mod trust;
mod ui;
mod web;
#[cfg(feature = "film")]
mod film;
use catalog::*;
use std::{
    cell::RefCell,
    fs,
    path::Path,
    process::Command,
    sync::{
        atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};
use ui::{Cmd, Ui};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::*, ProcessStatus::EmptyWorkingSet, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
/// Сколько секунд новый экран ждёт подтверждения
pub const KEEP: u64 = 15;
type Any<T> = std::result::Result<T, Box<dyn std::error::Error>>;

enum Ev {
    Key(u16),
    Char(char),
    Click(f32, f32),
    Wheel(bool),
    Close,
}
thread_local! { static EVENTS: RefCell<Vec<Ev>> = const { RefCell::new(vec![]) }; }
/// Кнопка мыши и клавиша нажаты именно в этом окне
static PRESSED: AtomicBool = AtomicBool::new(false);
static OURS: AtomicBool = AtomicBool::new(false);
/// Windows сменила размер или расположение экранов
static MOVED: AtomicBool = AtomicBool::new(false);
static NO_CURSOR: AtomicBool = AtomicBool::new(true);
/// Под курсором кнопка: показываем руку
static HAND: AtomicBool = AtomicBool::new(false);
static MOUSE: AtomicIsize = AtomicIsize::new(-1);
/// Нажатие, присланное проверочным скриптом (только при ORBIT_TEST=1)
static TEST: AtomicU32 = AtomicU32::new(0);
fn hide_cursor() {
    if !NO_CURSOR.swap(true, Ordering::Relaxed) {
        unsafe { SetCursor(None) };
    }
}
/// Кнопки, зажатые в момент возврата в Orbit, не действуют, пока их не отпустят
#[derive(Default)]
struct Hush {
    front: bool,
    since: u64,
    held: u16,
}
impl Hush {
    fn pass(&mut self, front: bool, k: u16, hit: u16, ms: u64) -> u16 {
        if front && !self.front {
            self.since = ms;
            self.held = 0
        }
        self.front = front;
        if !front {
            return hit;
        }
        if ms - self.since < 120 {
            self.held |= k
        }
        let hit = hit & !self.held;
        self.held &= k;
        hit
    }
}
#[test]
fn closing_press_is_not_ours() {
    let a = pad::A;
    let mut u = Hush::default();
    assert_eq!(u.pass(false, a, a, 1000), a);
    // окно вернулось вместе с нажатием
    assert_eq!([u.pass(true, a, a, 1033), u.pass(true, a, 0, 1500), u.pass(true, 0, 0, 1600), u.pass(true, a, a, 1700)], [0, 0, 0, a]);
    // нажатие заметили чуть позже окна
    assert_eq!([u.pass(false, 0, 0, 2000), u.pass(true, 0, 0, 2033), u.pass(true, a, a, 2050), u.pass(true, 0, 0, 2100), u.pass(true, a, a, 2300)], [0, 0, 0, 0, a]);
    // служебная кнопка срабатывает на отпускание: тоже не наша
    assert_eq!([u.pass(false, 16, 0, 3000), u.pass(true, 16, 0, 3033), u.pass(true, 0, 16, 3300)], [0, 0, 0]);
}
fn emit(e: Ev) {
    EVENTS.with(|v| v.borrow_mut().push(e))
}
unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_INPUT => pad::raw(l),
        WM_DISPLAYCHANGE => MOVED.store(true, Ordering::Relaxed),
        _ if msg == WM_APP + 7 && std::env::var_os("ORBIT_TEST").is_some() => TEST.store(w.0 as u32, Ordering::Relaxed),
        WM_KEYDOWN => {
            let again = l.0 >> 30 & 1 == 1;
            let arrows = (37..=40).contains(&w.0) || w.0 == 8;
            // клавиша, зажатая ещё в другой программе, сюда не относится
            if !again {
                OURS.store(true, Ordering::Relaxed)
            }
            if !again || arrows && OURS.load(Ordering::Relaxed) {
                emit(Ev::Key(w.0 as u16))
            }
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(w.0 as u32) {
                emit(Ev::Char(c))
            }
        }
        WM_LBUTTONDOWN => PRESSED.store(true, Ordering::Relaxed),
        WM_KILLFOCUS => {
            PRESSED.store(false, Ordering::Relaxed);
            OURS.store(false, Ordering::Relaxed)
        }
        // кнопку могли нажать в окне, которое от этого закрылось
        WM_LBUTTONUP if !PRESSED.swap(false, Ordering::Relaxed) => {}
        WM_LBUTTONUP => emit(Ev::Click((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32)),
        WM_MOUSEWHEEL => emit(Ev::Wheel((w.0 >> 16 & 0xffff) as i16 > 0)),
        WM_MOUSEMOVE => {
            // курсор прячется при управлении с геймпада и клавиатуры
            let at = l.0 as isize;
            if MOUSE.swap(at, Ordering::Relaxed) != at {
                NO_CURSOR.store(false, Ordering::Relaxed)
            }
        }
        WM_SETCURSOR if HAND.load(Ordering::Relaxed) && !NO_CURSOR.load(Ordering::Relaxed) => {
            SetCursor(LoadCursorW(None, IDC_HAND).ok());
            return LRESULT(1);
        }
        WM_SETCURSOR if NO_CURSOR.load(Ordering::Relaxed) => {
            SetCursor(None);
            return LRESULT(1);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_CLOSE => {
            emit(Ev::Close);
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(h, msg, w, l)
}

/// Игра, в которую ушёл пользователь
struct Play {
    id: String,
    app: u32,
    h: isize,
    end: Option<Instant>,
    /// Когда последний раз сохраняли временный кадр и проверяли окна
    shot: Instant,
    look: Instant,
    since: Instant,
    /// В игре античит: ввод не подменяем
    shut: bool,
    /// Сумма и число замеров FPS
    fps: (u64, u32),
}
impl Play {
    fn new(e: &Entry, h: isize) -> Self {
        let now = Instant::now();
        // первый кадр — через минуту: сразу после запуска на экране заставки
        let shot = now.checked_sub(Duration::from_secs(FRAME - 60)).unwrap_or(now);
        Self { id: e.id.clone(), app: e.app, h, end: None, shot, look: now, since: now, shut: keys::guarded(e), fps: (0, 0) }
    }
    /// Впереди сейчас окно этой игры
    fn front(&self) -> bool {
        unsafe {
            let f = GetForegroundWindow();
            let (mut a, mut b) = (0, 0);
            GetWindowThreadProcessId(f, Some(&mut a));
            GetWindowThreadProcessId(HWND(self.h as _), Some(&mut b));
            f.0 as isize == self.h || a != 0 && a == b
        }
    }
}
/// Как часто обновляется временный кадр, секунды
const FRAME: u64 = 300;
type Playing = Option<Play>;
/// Игра, которую открыли не отсюда или до перезапуска Orbit: её окно сейчас впереди
unsafe fn adopt(ui: &Ui, front: isize) -> Playing {
    let mut pid = 0;
    GetWindowThreadProcessId(HWND(front as _), Some(&mut pid));
    let t = system::tasks(&ui.lib).into_iter().find(|t| t.game && (t.h == front || pid != 0 && t.pid == pid))?;
    Some(Play::new(&ui.lib[t.entry?], front))
}
/// Сколько миллисекунд не трогали мышь и клавиатуру
fn untouched() -> u32 {
    use windows::Win32::{System::SystemInformation::GetTickCount, UI::Input::KeyboardAndMouse::*};
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    unsafe { if GetLastInputInfo(&mut i).as_bool() { GetTickCount().wrapping_sub(i.dwTime) } else { u32::MAX } }
}
/// Папки игр, которые нельзя приостанавливать вместе с остальными программами
fn games(ui: &Ui) -> Vec<String> {
    let known = ui.lib.iter().filter(|e| e.game && !e.absent && !e.dir.is_empty()).map(|e| e.dir.clone());
    let open = system::tasks(&ui.lib).into_iter().filter(|t| t.game);
    let open = open.filter_map(|t| Some(t.path.parent()?.to_string_lossy().to_lowercase() + "\\"));
    known.chain(open).collect()
}
/// Тема для Orbit Play: он открывается на том же экране и в том же виде
unsafe fn look_of(h: HWND, ui: &Ui) -> String {
    let mut r = RECT::default();
    let _ = GetWindowRect(h, &mut r);
    let light = if ui.p.theme == 1 && ui.p.layout < 2 { " --light" } else { "" };
    format!("--inside --go --look {}{light} --hue {:06x} --at {},{}", ui.p.layout, ui.tone().0, (r.left + r.right) / 2, (r.top + r.bottom) / 2)
}
/// Переходит в запущенную игру или программу. Возвращает, за какой игрой следить и нужен ли курсор.
unsafe fn go(h: HWND, t: &system::Task, ui: &mut Ui, g: &mut gfx::G, focus: &mut system::Focus, before: &mut output::Before) -> (Playing, bool) {
    let e = t.entry.map(|i| ui.lib[i].clone()).unwrap_or_default();
    let id = e.id.clone();
    entered(&id);
    if t.game {
        focus.reduce(&ui.p.with(&id), &games(ui));
        before.apply(&ui.p.profiles.get(&id).cloned().unwrap_or_default());
    } else {
        before.restore();
        // программа могла быть приостановлена на время игры
        focus.restore()
    }
    pad::home(HWND(t.h as _));
    // Orbit остаётся под окном: после выхода виден он, а не рабочий стол
    if !IsIconic(h).as_bool() {
        ui.drop_pics();
        g.trim();
    }
    (t.game.then(|| Play::new(&e, t.h)), !t.game)
}
/// Зашли в игру: её временный кадр больше не нужен
fn entered(id: &str) {
    if shot::last().is_some_and(|l| l.0 == id) {
        shot::forget()
    }
}
/// Купленные, но не установленные игры ищутся в стороне: кэш Steam большой
fn find_absent(tx: &std::sync::mpsc::Sender<Vec<Entry>>) {
    let tx = tx.clone();
    std::thread::spawn(move || tx.send(absent()));
}
unsafe fn desktop_on(h: HWND) {
    if !boot::desktop_ready() {
        std::thread::spawn(boot::start_desktop);
    }
    let _ = ShowWindow(h, SW_MINIMIZE);
}
fn arg(k: &str) -> bool {
    std::env::args().any(|a| a == k)
}
unsafe fn run() -> Any<()> {
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    let cls = w!("OrbitHome");
    if let Ok(old) = FindWindowW(cls, PCWSTR::null()) {
        pad::home(old);
        return Ok(());
    }
    quiet::stop();
    let woke = system::Focus::recover();
    output::Before::recover();
    RegisterClassW(&WNDCLASSW {
        hInstance: inst,
        lpszClassName: cls,
        lpfnWndProc: Some(proc),
        hCursor: LoadCursorW(None, IDC_ARROW)?,
        ..Default::default()
    });
    let (mut sw, mut sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    let h = CreateWindowExW(
        WS_EX_APPWINDOW,
        cls,
        w!("Orbit"),
        WS_POPUP | WS_MINIMIZEBOX | WS_SYSMENU,
        0,
        0,
        sw,
        sh,
        None,
        None,
        Some(inst),
        None,
    )?;
    let mut g = gfx::G::new()?;
    let mut surf = g.surface(h, sw as u32, sh as u32)?;
    let prefs = Prefs::read();
    let mut sound = audio::Audio::new();
    if prefs.intro == 0 && prefs.volume > 0 {
        sound.prepare()
    }
    let lib = scan(&prefs);
    let mut toasts = toast::Toasts::new(inst)?;
    let mut focus = system::Focus::default();
    let mut before = output::Before::default();
    // прежнее расположение экранов и звук, пока новое не подтверждено
    let mut undo: Option<(Instant, output::Layout, Option<String>)> = None;
    let mut minute = Instant::now();
    let mut watch = steam::Watch::default();
    let mut trophies = emu::Watch::default();
    let mut ui = Ui::new(prefs, lib);
    if woke > 0 {
        ui.note("Orbit был закрыт аварийно, приостановленные программы снова работают")
    }
    let status = Arc::new(Mutex::new(system::Status { level: -1, ..Default::default() }));
    let idle = Arc::new(AtomicBool::new(false));
    system::watch(status.clone(), idle.clone());
    pad::register(h);
    let _ = ShowWindow(h, SW_SHOW);
    let _ = SetForegroundWindow(h);
    if arg("--home") && !arg("--again") && !boot::desktop_ready() {
        // система без Проводника: запускаем только нужное для работы, один раз за вход
        std::thread::spawn(|| {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            std::thread::sleep(Duration::from_secs(3));
            boot::start_essential();
        });
    }
    let start = Instant::now();
    let (mut prev, mut repeat, mut wheel, mut second) = (0u16, 0u64, 0u64, 0u64);
    let (mut held, mut desktop, mut away) = (false, false, false);
    // уходим в это окно: пока оно не вышло вперёд, Orbit не считает, что к нему вернулись
    let mut leave: Option<(Instant, isize, bool)> = None;
    // игра, запущенная из Orbit: (appid, уже видели работающей, когда закрылась)
    let mut playing: Playing = None;
    // игра или программа, окна которой ждём
    let mut starting: Option<start::Start> = None;
    let mut lazy = Instant::now();
    let mut media = media::Media::new();
    let mut heard = Instant::now();
    let mut spot = spotify::Spotify::new();
    let mut market = shop::Shop::new();
    let mut store = depot::Depot::new();
    let cam = shot::Cam::new();
    // снимок по кнопке ждёт, пока панель уйдёт с экрана
    let mut snap: Option<(Instant, isize, String)> = None;
    let mut board = board::Board::default();
    let mut btime = Instant::now();
    let mut meter: Option<meter::Meter> = None;
    let mut badge = meter::Badge::default();
    let mut counting = 0isize;
    // окно, которое записывается, и частота
    let (mut taping, mut trate, mut held_tape) = (0isize, 0u32, false);
    let (more, none) = std::sync::mpsc::channel();
    find_absent(&more);
    let calm = Arc::new(AtomicBool::new(false));
    let loads = steam::Loads::start(calm.clone());
    // новые программы и игры
    let news = fresh::watch();
    let mut looking: Option<std::sync::mpsc::Receiver<Vec<Entry>>> = None;
    let mut found: Option<Vec<Entry>> = None;
    let gather = |ui: &Ui, calm: &Arc<AtomicBool>| {
        if ui.p.clips && (std::env::var_os("ORBIT_TEST").is_none() || std::env::var_os("ORBIT_GATHER").is_some()) {
            clip::gather(ui.apps(), calm.clone())
        }
    };
    gather(&ui, &calm);
    let mut map = keys::Map::default();
    // цвет подсветки и когда его отправляли, когда рисовали меню
    let (mut lit, mut painted) = ((0u32, Instant::now()), Instant::now());
    let mut tried = false;
    // готовые слои неподвижного меню
    let mut still = None;
    if let Some(v) = update::ready() {
        toasts.tell('\u{E895}', "Готово обновление Orbit", format!("Версия {v}: Система, «Обновление Orbit»"))
    }
    let mut sides = side::Sides::default();
    let (mut side_at, mut side_id, mut side_now) = (Instant::now(), String::new(), String::new());
    let (mut side_d, mut side_move, mut side_face) = (side::Data::default(), Instant::now(), Instant::now());
    // когда считали достижения и время для сводки
    let mut tallied = Instant::now().checked_sub(Duration::from_secs(100)).unwrap_or_else(Instant::now);
    let mut panel = panel::Panel::default();
    // когда панель рисовалась в последний раз и была ли она впереди
    let (mut plast, mut had) = (Instant::now(), false);
    // о низком заряде предупреждаем один раз
    let mut cost: Vec<f32> = vec![];
    let (mut warned, mut asked) = (false, None::<Instant>);
    let mut elevated: Option<HANDLE> = None;
    let mut warm = false;
    // геймпад управляет гайдом на втором экране; сочетание нажато и ещё не отпущено
    let (mut pilot, mut chord) = (web::Pilot::default(), false);
    // курсор на втором экране поверх чего угодно
    let mut reach = reach::Reach::default();
    // тачпад вдавлен; дробные остатки пути курсора и прокрутки
    let (mut tack, mut trest) = (false, (0f32, 0f32, 0f32));
    // рабочий стол открыли нарочно: второй экран тоже нужен ему
    let mut desk = false;
    let home = arg("--home");
    let mut guard = start::Guard::default();
    // окно, которое уже проверили: не игра ли это
    let mut known = (0isize, Instant::now());
    let mut guide_look = side::guide::Guide::default();
    let mut last = Instant::now();
    let mut dirty = true;
    let mut quit = false;
    let mut hush = Hush::default();
    // просьба перейти на второй экран
    let mut cross = false;
    // после закрытия окна запустить обновлённую программу
    let mut renew = false;
    let mut probe = std::env::var("ORBIT_PROBE").ok().map(|f| Probe { file: f, ..Default::default() });
    while !quit {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_QUIT {
                quit = true
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let ms = start.elapsed().as_millis() as u64;
        let s = pad::poll();
        let k = s.nav();
        let mut hit = k & !prev;
        if hit != 0 {
            ui.ps = s.ps
        }
        // значки одни и те же в меню, на втором экране, в меню поверх игры и на клавиатуре
        if caps::set(ui.caps()) {
            board.touch();
            panel.touch()
        }
        // View + Menu / Create + Options: вернуться в Orbit из любого места. В сеансе Orbit Play это кнопки консоли
        let theirs = system::remote_live();
        let combo = k & 48 == 48 && !theirs;
        let test = TEST.swap(0, Ordering::Relaxed);
        hit |= (test & 0xffff) as u16;
        // нажатие именно сейчас, без повторов от удержания
        let mut fresh = hit & !48 != 0;
        let guide = match test >> 16 {
            1 => Some(pad::Guide::Short),
            2 => Some(pad::Guide::Long),
            n => {
                // проверка на живой программе: те же действия, что у строк меню
                match n {
                    3 => ui.act(ui::Act::Update(false), 1),
                    4 => ui.act(ui::Act::Update(true), 1),
                    5 => ui.act(ui::Act::StatOpen(4), 1),
                    6 => ui.act(ui::Act::YearSave, 1),
                    7 => ui.act(ui::Act::Open(ui::Sheet::Toasts), 1),
                    9 => ui.doze(),
                    _ => {}
                }
                pad::guide().filter(|_| !theirs || panel.busy())
            }
        };
        if combo && prev & 48 != 48 || guide == Some(pad::Guide::Long) {
            pad::release(&mut held);
            if let Some(p) = playing.as_mut().filter(|p| ui.p.resume && !panel.busy() && p.front()) {
                cam.last(p.h, &p.id, true);
                p.shot = Instant::now()
            }
            panel.close(false);
            pilot.stop();
            reach.stop();
            board.open = false;
            pad::home(h);
        }
        if hit & 15 != 0 {
            repeat = ms + 340
        } else if k & 15 != 0 && ms > repeat {
            hit |= k & 15;
            repeat = ms + 95
        }
        // служебные кнопки срабатывают на отпускание, чтобы не мешать комбинации
        hit &= !48;
        if !combo && prev & 48 != 48 {
            hit |= prev & !k & 48;
            fresh |= hit & 48 != 0
        }
        if chord && k & 32 == 0 {
            chord = false;
            hit &= !32
        }
        prev = k;
        let front = GetForegroundWindow() == h && !IsIconic(h).as_bool();
        // нажатие, которым закрыли другую программу, здесь ничего не открывает
        hit = hush.pass(front, k, hit, ms);
        // View / Create + Y / треугольник: управление переходит на второй экран и обратно
        if k & 32 != 0 && hit & pad::Y != 0 || test >> 16 == 8 {
            (chord, hit) = (k & 32 != 0, 0);
            // куда возвращаться и свободный монитор рядом
            let f = if panel.busy() { panel.back } else { GetForegroundWindow().0 as isize };
            if reach.on {
                reach.stop();
                board.open = false;
                pad::home(if IsWindow(Some(HWND(reach.back as _))).as_bool() { HWND(reach.back as _) } else { h })
            } else if pilot.on {
                pilot.stop();
                board.open = false;
                pad::home(if IsWindow(Some(HWND(pilot.back as _))).as_bool() { HWND(pilot.back as _) } else { h })
            } else if web::open() {
                let (page, game) = web::window();
                panel.close(false);
                pilot.start(if f == page { game } else { f })
            } else {
                cross = true
            }
        }
        if std::mem::take(&mut cross) {
            let f = if panel.busy() { panel.back } else { GetForegroundWindow().0 as isize };
            if let Some(m) = web::spot(f) {
                if playing.is_none() && f != h.0 as isize {
                    playing = adopt(&ui, f)
                }
                let game = playing.as_ref().filter(|p| p.h == f || p.front()).and_then(|p| ui.lib.iter().position(|e| e.id == p.id));
                // программа, которую там открыли, важнее всего остального
                match (reach::top(&m), game) {
                    (Some(w), _) => {
                        panel.close(false);
                        reach.start(f, m, w)
                    }
                    (None, Some(i)) => {
                        let info = if panel.busy() { panel.info.clone() } else { ui.known(i) };
                        web::show(m, None, &ui.lib[i].clone(), &info, ui.p.layout)
                    }
                    (None, None) => {
                        if let Some(w) = sides.window(&m.gdi) {
                            panel.close(false);
                            reach.start(f, m, w)
                        }
                    }
                }
            }
        }
        if let Some(c) = web::called() {
            web::close();
            match c {
                web::Call::Steam(app) => ui.fetch(app),
                web::Call::Epic => ui.epic_put(None),
            }
            dirty = true
        }
        if web::wanted() {
            let back = if panel.busy() { panel.back } else { web::window().1 };
            panel.close(false);
            pilot.start(back)
        }
        if web::open() {
            let d = side::Data { look: web::look(), wave: (ui.tone().0, ui.p.wave == 0), ..Default::default() };
            let keys = pilot.on.then_some(if board.open { 0 } else { hit });
            for b in guide_look.tick(&mut g, &d, keys) {
                use side::guide::Btn;
                sound.play(1, ui.p.volume);
                match b {
                    Btn::Page(n) => {
                        web::go(n);
                        if n == 6 {
                            pilot.seek(ms)
                        }
                    }
                    Btn::Home => web::home(),
                    Btn::Back => web::hand(web::Hand::Back),
                    Btn::Again => web::hand(web::Hand::Again),
                    Btn::Zoom(d) => web::hand(web::Hand::Zoom(d)),
                    Btn::Close => web::close(),
                }
                // кнопка уже сработала: сайту она не достанется
                hit = 0
            }
        } else {
            guide_look.tick(&mut g, &Default::default(), None);
        }
        // пока геймпад у гайда, меню Orbit его не слышит
        let front = front && !pilot.on && !reach.on;
        // тачпад — мышь; в игре и в сеансе PS5 он принадлежит им
        let t = pad::touch();
        let mine = match ui.p.glass {
            0 => false,
            1 => panel.busy() || !playing.as_ref().is_some_and(|p| p.front()),
            _ => true,
        };
        if mine && !system::remote_live() {
            if pad::slide(t, &mut tack, &mut trest) && ui.p.rumble {
                tick(0)
            }
        } else {
            pad::release(&mut tack)
        }
        // чужое окно вышло поверх меню само
        let busy = !ui.p.solo || starting.is_some() || leave.is_some() || desktop || away || panel.busy() || pilot.on || reach.on || snap.is_some() || elevated.is_some();
        if busy {
            guard.rest()
        } else {
            let f = GetForegroundWindow().0 as isize;
            if guard.look(h.0 as isize, f, untouched() > 700, || system::wins(&ui.lib), &ui.lib) {
                let name = system::tasks(&ui.lib).into_iter().find(|t| t.h == f).map(|t| t.title);
                pad::home(h);
                if let Some(n) = name {
                    toasts.tell('\u{E7AC}', "Окно осталось под Orbit", format!("{n}: меню, «Запущено сейчас»"))
                }
            }
        }
        if guide == Some(pad::Guide::Short) && !(front && ui.skip()) {
            let piloted = pilot.on.then_some(pilot.back).or(reach.on.then_some(reach.back));
            pilot.stop();
            reach.stop();
            if panel.open {
                panel.close(true)
            } else if !panel.busy() {
                pad::release(&mut held);
                let mut st = status.lock().unwrap().clone();
                if let Ok(v) = system::volume(-1) {
                    (st.level, st.mute) = v
                }
                let mut back = GetForegroundWindow().0 as isize;
                let (page, game) = web::window();
                let game = piloted.unwrap_or(game);
                if (back == page || piloted.is_some()) && IsWindow(Some(HWND(game as _))).as_bool() {
                    // щёлкали по гайду: возвращаться надо в игру
                    back = game
                }
                board.open = false;
                if playing.is_none() && starting.is_none() && back != h.0 as isize {
                    playing = adopt(&ui, back)
                }
                if let Some(p) = playing.as_mut().filter(|p| ui.p.resume && p.front()) {
                    // кадр снимается до панели, чтобы она в него не попала
                    cam.last(back, &p.id, true);
                    p.shot = Instant::now()
                }
                panel.tape = taping != 0;
                (panel.look, panel.hue) = (ui.p.layout, panel::Tone(ui.tone()));
                panel.guide = web::spot(back).map(|_| web::open());
                panel.fill(back, system::tasks(&ui.lib), &ui.lib, st, pad::power(), ui.p.rumble);
                cam.hold(true);
                panel.meter = ui.p.meter;
                panel.tunes = ui.spot.lists.clone();
                if panel.tunes.is_empty() {
                    spot.tell(spotify::Job::Lists)
                }
                if warm != ui.p.heat {
                    (warm, meter) = (ui.p.heat, None)
                }
                meter.get_or_insert_with(|| meter::Meter::new(warm));
                panel.show(inst)?;
                (plast, had) = (Instant::now(), false);
                sound.play(3, ui.p.volume);
                if ui.p.rumble {
                    tick(3)
                }
            }
        }
        // геймпад вместо мыши и клавиатуры: только пока впереди сама игра
        let own = playing.as_ref().filter(|p| !p.shut && !front && !panel.busy() && !board.open && p.front());
        let own = own.and_then(|p| ui.p.profiles.get(&p.id)).filter(|x| x.mouse > 0);
        let mapping = own.is_some();
        match own {
            Some(x) => {
                let mut s = s;
                s.k |= (test & 0xffff) as u16;
                map.drive(x.mouse, x.pace, &x.keys, &s)
            }
            None => map.free(),
        }
        if front && ui.p.light {
            let c = if ui.power.is_some_and(|p| p.low()) { 0xff1000 } else { pad::vivid(ui.glow()) };
            if c != lit.0 || lit.1.elapsed().as_secs() >= 2 {
                lit = (c, Instant::now());
                pad::light(c)
            }
        }
        if !tried && ms > 8000 {
            // программа проработала: сторож обновления может уходить
            tried = true;
            update::alive()
        }
        media.watch(panel.open || front && ui.wants_music() || sides.wants(4) || sides.wants(side::ALL));
        if heard.elapsed().as_millis() >= 250 && (panel.busy() || front) {
            heard = Instant::now();
            let n = media.now();
            if panel.busy() {
                panel.hear(&g, n)
            } else if n.track != ui.music.track || n.turn != ui.music.turn {
                ui.music = n;
                dirty = true
            }
        }
        if let Some(s) = spot.news() {
            if panel.busy() {
                panel.tunes = s.lists.clone();
                panel.touch();
                if !s.say.is_empty() && s.say != ui.spot.say {
                    toasts.tell('\u{E8D6}', "Spotify", s.say.clone())
                }
            }
            ui.spot = s;
            dirty = true
        }
        if let Some(s) = store.news() {
            if !s.busy {
                ui.note(s.say.clone());
                // удалённая игра уходит из списка
                if !ui.launching() {
                    let l = scan(&ui.p);
                    ui.set_lib(l);
                    find_absent(&more)
                }
            }
            ui.depot = s;
            dirty = true
        }
        if let Some(s) = market.news() {
            ui.shop = s;
            dirty = true
        }
        if spot.returned() {
            pad::home(h)
        }
        // второй экран: раз в секунду, а при смене игры сразу
        for t in sides.taps() {
            match t {
                side::Tap::Music(n) => media.act(n),
                side::Tap::Louder(n) => {
                    let _ = system::volume((ui.st.level.max(0) + n * 4).clamp(0, 100)).map(|_| ui.st.level = (ui.st.level.max(0) + n * 4).clamp(0, 100));
                }
            }
            side_at -= Duration::from_secs(1)
        }
        // между сменами данных движется только картинка: в меню 30 кадров в секунду, в игре 15
        let step = match ui.p.motion {
            0 if !front => 66,
            0 | 1 if front && !ui.asleep() => 33,
            _ => 1000,
        };
        sides.sleep = front && ui.asleep();
        // во время смены игры кадры идут чаще, чтобы переход был гладким
        let step = if sides.fading() { if front { 15 } else { 33 } } else { step };
        let late = match (front, sides.waiting()) {
            (true, true) => 60,
            (true, false) => 200,
            _ => 1000,
        };
        // пока игры быстро листают, новая не запрашивается
        let due = (sides.any() || side_id.is_empty()) && side_at.elapsed().as_millis() >= late && !(front && ui.flicking() && sides.any());
        if !due && (sides.alive() && step < 1000 || sides.fading()) && side_move.elapsed().as_millis() >= step {
            side_move = Instant::now();
            sides.frame(&mut g, &side_d, 0)?
        }
        if due {
            if sides.wants(side::ALL) {
                ui.tally(tallied.elapsed().as_secs() >= 60);
                if tallied.elapsed().as_secs() >= 60 {
                    tallied = Instant::now()
                }
            }
            let mut d = ui.side_data(playing.as_ref().map(|p| p.id.as_str()));
            d.now = meter.as_ref().map(|m| m.now()).unwrap_or_default();
            d.fps = cam.fps();
            d.ram = system::ram();
            d.live = playing.as_ref().map(|p| p.since.elapsed().as_secs() / 60);
            if !front {
                d.music = media.now()
            }
            let new = sides.feed(&g, &d);
            let d = sides.settle(d);
            let song = d.music.track.as_ref().map(|t| (&t.title, &t.artist));
            let id = format!("{} {} {:?} {song:?}", d.e.as_ref().map_or("", |e| &e.id), d.look, d.wave);
            let now = format!("{} {:?}", ui::clock(), d.music.track.as_ref().map(|t| t.playing));
            sides.log(&d);
            let fresh = if new || id != side_id {
                2
            } else if now != side_now || side_face.elapsed().as_millis() >= 950 {
                1
            } else {
                0
            };
            if sides.any() && (fresh > 0 || !front || step < 1000) {
                side_move = Instant::now();
                if fresh > 0 {
                    side_face = Instant::now()
                }
                sides.frame(&mut g, &d, fresh)?
            }
            side_d = d;
            (side_id, side_now) = (id, now);
            side_at = Instant::now()
        }
        idle.store(!front && !panel.open, Ordering::Relaxed);
        calm.store(playing.is_some() && !front, Ordering::Relaxed);
        if ms > second {
            second = ms + 1000;
            let now = steam::running();
            if ui.p.trophies {
                for (app, a) in watch.poll(now) {
                    toasts.push(app, a)
                }
                let e = playing.as_ref().and_then(|p| ui.lib.iter().find(|e| e.emu.is_some() && e.id == p.id));
                for a in trophies.poll(e) {
                    toasts.push(0, a)
                }
            }
            match nap::tick(!ui.loads.is_empty()) {
                Some(nap::Ring::Warn) => toasts.tell('\u{E823}', "Через минуту компьютер уснёт", "Отменить можно в таймере сна".into()),
                Some(nap::Ring::Sleep) => {
                    panel.close(false);
                    focus.restore();
                    system::power(0)
                }
                None => {}
            }
            let mut over = false;
            // игру могли открыть из лаунчера, или Orbit перезапустился, пока она шла
            let f = GetForegroundWindow().0 as isize;
            if playing.is_none() && starting.is_none() && !front && !panel.busy() && f != 0 && (f != known.0 || known.1.elapsed().as_secs() >= 5) {
                known = (f, Instant::now());
                playing = adopt(&ui, f);
                // лаунчер мог открыться и позже: без мыши его окно с геймпада не нажать
                if !desktop && playing.is_none() && !web::open() {
                    desktop = system::wins(&[]).iter().any(|w| w.h == f && !w.small && w.share < 0.95 && start::launcher(&w.path))
                }
            }
            if playing.is_some() {
                desk = false
            }
            if let Some(p) = &mut playing {
                let mut alive = p.app > 0 && now == p.app;
                // Steam знает только об одной игре, об остальных говорят их окна
                if !alive && p.look.elapsed().as_secs() >= if p.end.is_some() { 1 } else { 3 } || !IsWindow(Some(HWND(p.h as _))).as_bool() {
                    p.look = Instant::now();
                    let t = system::tasks(&ui.lib).into_iter().find(|t| t.entry.is_some_and(|i| ui.lib[i].id == p.id));
                    if let Some(t) = &t {
                        p.h = t.h
                    }
                    alive |= t.is_some()
                } else {
                    alive |= p.end.is_none()
                }
                if alive {
                    p.end = None
                } else {
                    // после игры вперёд выходит окно лаунчера, а не меню
                    if ui.p.solo && p.end.is_none() && !front && !panel.busy() {
                        pad::home(h)
                    }
                    over = p.end.get_or_insert_with(Instant::now).elapsed().as_secs() >= 3
                }
                let top = p.front() && !panel.busy();
                if top && ui.p.resume && p.shot.elapsed().as_secs() >= FRAME {
                    p.shot = Instant::now();
                    cam.last(p.h, &p.id, false)
                }
                if top && ui.p.meter && cam.fps() > 0 {
                    p.fps = (p.fps.0 + cam.fps() as u64, p.fps.1 + 1)
                }
            }
            if over {
                if let Some(p) = playing.take().filter(|p| p.fps.1 >= 60) {
                    ui.put_fps(p.id, ((p.fps.0 / p.fps.1 as u64) as u32, sw as u32, sh as u32))
                }
                cam.rest();
                (counting, taping, held_tape) = (0, 0, false);
                panel.close(false);
                pad::home(h)
            }
            // показатели опрашиваются, только пока их кто-то видит
            let shown = ui.p.meter && playing.as_ref().is_some_and(|p| p.front()) && !panel.busy();
            if shown || panel.busy() || sides.wants(3) || sides.wants(side::ALL) || ui.heating() {
                if warm != ui.p.heat {
                    (warm, meter) = (ui.p.heat, None)
                }
                meter.get_or_insert_with(|| meter::Meter::new(warm));
            } else {
                meter = None
            }
            let want = if ui.p.meter { playing.as_ref().filter(|p| p.front() || panel.busy()).map_or(0, |p| p.h) } else { 0 };
            if want != counting {
                counting = want;
                cam.count(want)
            }
            let f = [0, 30, 60][ui.p.tape.min(2)];
            let w = if f > 0 { playing.as_ref().map_or(0, |p| p.h) } else { 0 };
            if (w, f) != (taping, trate) && (w != 0 || taping != 0) {
                (taping, trate, held_tape) = (w, f, false);
                cam.tape(w, f)
            }
            // свёрнутая игра и панель в запись не попадают
            let hold = taping != 0 && (panel.busy() || !playing.as_ref().is_some_and(|p| p.front()));
            if hold != held_tape {
                held_tape = hold;
                cam.hold(hold)
            }
            let n = meter.as_ref().map(|m| m.now()).unwrap_or_default();
            ui.heat_said(n.heat);
            if shown {
                badge.show(&mut g, meter::words(n, cam.fps(), true))?
            } else {
                badge.hide()
            }
            panel.stats = meter::words(n, cam.fps(), false);
            // меню по кнопке PS ничего на втором экране не меняет
            let away = panel.busy() || reach.on;
            let used = front || playing.is_some() || starting.is_some() || away && sides.any() || web::open() && web::window().0 == GetForegroundWindow().0 as isize;
            let on = shown_beside(home, boot::desktop_ready(), desk, desktop && !away, used);
            if (desk || desktop && !home) && web::open() {
                web::close()
            }
            if let Some(s) = web::trouble() {
                toasts.tell('\u{E783}', "Гайд не открылся", s.into())
            }
            if panel.open {
                panel.guide = panel.guide.map(|_| web::open())
            }
            if let Ok(true) = sides.arrange(&g, &ui.p, h, on) {
                side_id.clear()
            }
            if news.try_iter().count() > 0 {
                // список собирается в стороне, меню не замирает
                let (tx, rx) = std::sync::mpsc::channel();
                let p = ui.p.clone();
                std::thread::spawn(move || {
                    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                    let _ = tx.send(scan(&p));
                });
                looking = Some(rx)
            }
            if let Some(v) = looking.as_ref().and_then(|r| r.try_recv().ok()) {
                looking = None;
                found = Some(v)
            }
            if found.is_some() && playing.is_none() && ui.idle() {
                let v = found.take().unwrap();
                let was: std::collections::HashSet<&str> = ui.lib.iter().filter(|e| !e.absent).map(|e| e.id.as_str()).collect();
                let new: Vec<String> = v.iter().filter(|e| !was.contains(e.id.as_str())).map(|e| e.name.clone()).collect();
                if !new.is_empty() || v.len() != was.len() {
                    if std::env::var_os("ORBIT_TEST").is_some() {
                        let _ = fs::write(dir().join("new.txt"), new.join("\n"));
                    }
                    ui.set_lib(v);
                    find_absent(&more);
                    gather(&ui, &calm);
                    dirty = true
                }
                if !new.is_empty() {
                    toasts.tell('\u{E710}', "Новое в меню Orbit", fresh::names(&new))
                }
            }
            if let Ok(v) = none.try_recv() {
                ui.add_absent(v);
                dirty = true
            }
            if let Some((now, done)) = loads.poll() {
                ui.loads = now;
                for l in &done {
                    toasts.tell('\u{E896}', "Игра готова", l.name.clone())
                }
                // список игр меняется, только когда ничего не запускается
                if !done.is_empty() && !ui.launching() {
                    let l = scan(&ui.p);
                    ui.set_lib(l);
                    find_absent(&more);
                    gather(&ui, &calm)
                }
                dirty = true
            }
            if asked.is_none_or(|t| t.elapsed().as_secs() >= if front || panel.open { 1 } else { 20 }) {
                asked = Some(Instant::now());
                ui.power = pad::power();
                let low = ui.power.is_some_and(|p| p.low());
                if low && !warned {
                    toasts.tell('\u{E7FC}', "Геймпад скоро разрядится", format!("Заряд: {}", ui.power.unwrap().text()))
                }
                // пропавший сигнал не считается зарядкой
                if ui.power.is_some() {
                    warned = low
                }
            }
            if front {
                ui.run = system::tasks(&ui.lib)
            }
            if undo.as_ref().is_some_and(|u| u.0.elapsed().as_secs() >= KEEP) {
                back_to(undo.take());
                ui.keep_over()
            }
            // время Steam считает сам, остальные игры записываем поминутно
            if minute.elapsed().as_secs() >= 60 {
                minute = Instant::now();
                let list = if front { ui.run.clone() } else { system::tasks(&ui.lib) };
                let mut seen: Vec<usize> = list.iter().filter(|t| t.game).filter_map(|t| t.entry).filter(|i| ui.lib[*i].app == 0).collect();
                seen.sort();
                seen.dedup();
                for i in &seen {
                    let e = &ui.lib[*i];
                    ui.log.add(ui::day(catalog::now()), &stats::key(e), &e.name, 1)
                }
                if !seen.is_empty() {
                    ui.log.save()
                }
            }
            if panel.open {
                let st = status.lock().unwrap().clone();
                panel.refresh(st, ui.power, system::tasks(&ui.lib), &ui.lib)
            }
            if let Some(p) = elevated {
                if WaitForSingleObject(p, 0) == WAIT_OBJECT_0 {
                    let _ = CloseHandle(p);
                    elevated = None;
                    ui.elevated_done();
                    dirty = true
                }
            }
            if front {
                let st = status.lock().unwrap().clone();
                if st != ui.st && !st.net.is_empty() {
                    ui.st = st;
                }
                dirty = true
            }
        }
        if !toasts.busy() {
            toasts.setup(ui.look(), skin::ZOOMS[ui.p.zoom.min(3)].1, ui.p.toast_on.clone())
        }
        if toasts.tick(&mut g).unwrap_or(false) && ui.p.chime {
            sound.play(5, ui.p.volume.max(2))
        }
        board.frame(&mut g, btime.elapsed().as_secs_f32().min(0.05))?;
        btime = Instant::now();
        if let Some((_, w, name)) = snap.take_if(|s| !panel.busy() && s.0.elapsed().as_millis() >= 350) {
            cam.save(w, &name)
        }
        if panel.busy() {
            if let Some(s) = &mut snap {
                s.0 = Instant::now()
            }
        }
        while let Ok(p) = cam.films.try_recv() {
            match p {
                Some(p) => toasts.tell('\u{E714}', "Последние 30 секунд сохранены", format!("Изображения\\Orbit\\{}", p.parent().and_then(|d| d.file_name()).unwrap_or_default().to_string_lossy())),
                None => toasts.tell('\u{E783}', "Видео не получилось", "Попробуйте ещё раз через несколько секунд".into()),
            }
        }
        while let Ok(p) = cam.done.try_recv() {
            let name = p.as_ref().and_then(|p| Some(p.parent()?.file_name()?.to_string_lossy().into_owned()));
            match name {
                Some(n) => toasts.tell('\u{E722}', "Снимок сохранён", n),
                None => toasts.tell('\u{E783}', "Снимок не получился", "Игра не дала снять экран".into()),
            }
            ui.fresh_shots()
        }
        if let Some(s) = &mut starting {
            if !panel.busy() {
                match s.step(h, &ui.lib) {
                    start::Step::Wait => ui.wait = s.word(),
                    start::Step::Done(w) => {
                        let s = starting.take().unwrap();
                        if GetForegroundWindow() == h {
                            pad::home(HWND(w as _))
                        }
                        let e = ui.lib.iter().find(|e| e.id == s.id).cloned();
                        if let Some(e) = e.as_ref().filter(|_| s.game) {
                            playing = Some(Play::new(e, w));
                            if ui.p.resume {
                                cam.warm(w)
                            }
                            entered(&e.id)
                        }
                        if s.quiet && s.wait > Duration::from_secs(60) {
                            // курсор сразу на окне лаунчера: крестик нажимает то, на что он показывает
                            let mut r = RECT::default();
                            if GetWindowRect(HWND(w as _), &mut r).is_ok() {
                                let _ = SetCursorPos((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                            }
                            toasts.tell('\u{E7FC}', "Окно лаунчера", format!("Левый стик двигает курсор, {} нажимает", if ui.ps { "крестик" } else { "A" }))
                        }
                        desktop = !s.game && e.as_ref().is_none_or(|e| e.source != "Big Picture");
                        away = true;
                        leave = Some((Instant::now(), w, false));
                        ui.started();
                        if !s.quiet {
                            // пока идёт игра, Orbit почти не занимает память
                            ui.drop_pics();
                            g.trim();
                            let _ = EmptyWorkingSet(GetCurrentProcess());
                        }
                    }
                    start::Step::Fail(why) => {
                        starting = None;
                        if !why.is_empty() {
                            focus.restore();
                            before.restore();
                            ui.returned();
                            ui.note(why);
                            pad::home(h)
                        }
                        dirty = true
                    }
                }
            }
        }
        if panel.busy() {
            let top = GetForegroundWindow() == panel.window();
            had |= top;
            if had && !top {
                // пользователь сам перешёл в другое окно
                panel.close(false)
            }
            let mut list = panel.button(hit);
            if ui.p.rumble && fresh && !list.iter().any(|d| matches!(d, panel::Do::Sound(_) | panel::Do::Rumble | panel::Do::None)) {
                tick(0)
            }
            list.extend(panel.events());
            for d in list {
                use panel::Do;
                match d {
                    Do::None => {}
                    Do::Resume => panel.close(true),
                    Do::Home => {
                        panel.close(false);
                        pad::home(h)
                    }
                    Do::Game(i, f) => {
                        panel.close(false);
                        pad::home(h);
                        ui.act(ui::Act::GameAt(i, f), 1)
                    }
                    Do::Go(id) => {
                        if let Some(t) = system::tasks(&ui.lib).into_iter().find(|t| t.h == id) {
                            panel.close(false);
                            (playing, desktop) = go(h, &t, &mut ui, &mut g, &mut focus, &mut before);
                            leave = Some((Instant::now(), t.h, false));
                            away = true
                        }
                    }
                    Do::End(id, force) => {
                        if let Some(t) = system::tasks(&ui.lib).into_iter().find(|t| t.h == id) {
                            if !t.game {
                                focus.restore()
                            }
                            if force {
                                system::kill(&t);
                            } else {
                                system::close(&t)
                            }
                        }
                    }
                    Do::Desktop => {
                        panel.close(false);
                        focus.restore();
                        before.restore();
                        (desktop, away, playing, desk) = (true, true, None, true);
                        desktop_on(h);
                        if boot::desktop_ready() {
                            pad::tap(77, 91)
                        }
                    }
                    Do::Level(v) => {
                        let _ = system::volume(v);
                    }
                    Do::Mute => {
                        let _ = system::volume(-2);
                    }
                    Do::Rumble => {
                        ui.p.rumble ^= true;
                        ui.p.save();
                        if ui.p.rumble {
                            pad::buzz(0.5, 60)
                        }
                    }
                    Do::Power(k) => {
                        panel.close(false);
                        focus.restore();
                        system::power(k)
                    }
                    Do::Shot => {
                        let name = panel.title();
                        snap = Some((Instant::now(), panel.back, name));
                        panel.close(true)
                    }
                    Do::Music(n) => media.act(n),
                    Do::Tune(c) => spot.tell(spotify::Job::Play(c)),
                    Do::Voice(n, v) => media.level(&n, v),
                    Do::Nap => nap::turn(1, !ui.loads.is_empty()),
                    Do::Guide(None) => web::close(),
                    Do::Guide(Some(n)) => {
                        if let (Some(m), Some(e)) = (web::spot(panel.back), panel.played()) {
                            web::show(m, Some(n), &e, &panel.info, ui.p.layout);
                        }
                    }
                    Do::Web(x) => web::hand(x),
                    Do::Reach => cross = true,
                    Do::Pilot => {
                        panel.close(false);
                        pilot.start(panel.back)
                    }
                    Do::Film => {
                        cam.film(&panel.title());
                        panel.close(true)
                    }
                    Do::Meter => {
                        ui.p.meter ^= true;
                        ui.p.save()
                    }
                    Do::Sound(n) => {
                        sound.play(n, ui.p.volume);
                        if ui.p.rumble && hit != 0 {
                            tick(n)
                        }
                    }
                }
            }
            let now = Instant::now();
            let moved = panel.update(&mut g, (now - plast).as_secs_f32().min(0.05));
            plast = now;
            let mut done = false;
            if moved {
                let t = Instant::now();
                done = panel.frame(&mut g)?;
                cost.push(t.elapsed().as_secs_f32() * 1000.)
            }
            // кнопку, закрывшую панель, игра увидеть не должна
            if done || !panel.open && k & 0xf000 == 0 && !moved {
                if std::env::var_os("ORBIT_TEST").is_some() {
                    cost.sort_by(f32::total_cmp);
                    let at = |q: f32| cost.get((cost.len() as f32 * q) as usize).copied().unwrap_or(0.);
                    let _ = fs::write(dir().join("panel.txt"), format!("кадров {}, медиана {:.2} мс, 95% {:.2} мс", cost.len(), at(0.5), at(0.95)));
                }
                cost.clear();
                if let Some(back) = panel.hide() {
                    let w = HWND(back as _);
                    pad::home(if IsWindow(Some(w)).as_bool() { w } else { h })
                }
            }
            last = Instant::now();
            MsgWaitForMultipleObjects(None, false, if moved { 1 } else { 8 }, QS_ALLINPUT & !QS_RAWINPUT);
            continue;
        }
        if !front {
            still = None;
            leave = None;
            if pilot.on || reach.on {
                // печатают на втором экране
                let mut s = s;
                s.k |= (test & 0xffff) as u16;
                let key = if board.open { 0 } else { hit };
                let list = if reach.on { reach.tick(s, key, ms, board.open) } else { pilot.tick(s, key, ms, board.open) };
                for a in list {
                    match a {
                        web::Ask::Type => {
                            board.on = if reach.on { Some(reach.mon.clone()) } else { web::screen() };
                            board.start();
                            sound.play(3, ui.p.volume)
                        }
                        web::Ask::Click => {
                            sound.play(1, ui.p.volume);
                            if ui.p.rumble {
                                tick(1)
                            }
                        }
                        web::Ask::Done(w) => {
                            board.open = false;
                            pad::home(if IsWindow(Some(HWND(w as _))).as_bool() { HWND(w as _) } else { h })
                        }
                        web::Ask::Left => board.open = false,
                    }
                }
            }
            if board.open {
                let mut list = board.button(hit);
                list.extend(board.hold(k, ms));
                list.extend(board.clicks());
                for o in list {
                    if let board::Out::Sound(n) = o {
                        sound.play(n, ui.p.volume);
                        if ui.p.rumble {
                            tick(n)
                        }
                    }
                    board.apply(o)
                }
            } else if !pilot.on && !reach.on && (desktop || starting.is_some()) && pad::pointer(s, hit, &mut held, &mut wheel, ms) {
                board.on = None;
                board.start();
                sound.play(3, ui.p.volume)
            }
            // под окном лаунчера экран запуска продолжает жить
            if starting.as_ref().is_some_and(|s| !s.quiet) && !IsIconic(h).as_bool() && lazy.elapsed().as_millis() >= 33 {
                let dt = lazy.elapsed().as_secs_f32().min(0.05);
                lazy = Instant::now();
                ui.update(&mut g, dt);
                g.begin_on(&surf, Some(gfx::BLACK));
                ui.draw(&mut g);
                g.end()?;
                g.present(&surf)?
            }
            EVENTS.with(|v| v.borrow_mut().retain(|e| matches!(e, Ev::Close)));
            let closing = EVENTS.with(|v| !v.borrow().is_empty());
            if closing {
                quit = true
            }
            last = Instant::now();
            // в игре опрашиваем геймпад реже, чтобы не тратить процессор
            let nap = if toasts.busy() || desktop || starting.is_some() || pilot.on || reach.on || board.open || snap.is_some() || mapping || pad::holding() || mine && pad::touching() { 8 } else { 33 };
            // DualSense присылает 250 отчётов в секунду: разбираем их пачкой, а не просыпаемся на каждый
            MsgWaitForMultipleObjects(None, false, nap, QS_ALLINPUT & !QS_RAWINPUT);
            continue;
        }
        board.open = false;
        if let Some((at, w, again)) = &mut leave {
            let ms = at.elapsed().as_millis();
            if ms < 1500 {
                if ms > 400 && !*again {
                    *again = true;
                    pad::home(HWND(*w as _))
                }
                MsgWaitForMultipleObjects(None, false, 8, QS_ALLINPUT & !QS_RAWINPUT);
                continue;
            }
            leave = None
        }
        if away {
            pad::release(&mut held);
            away = false;
            desktop = false;
            desk = false;
            focus.restore();
            before.restore();
            ui.returned();
            ui.run = system::tasks(&ui.lib);
            dirty = true;
            last = Instant::now()
        }
        if MOVED.swap(false, Ordering::Relaxed) {
            let new = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let mut at = RECT::default();
            let _ = GetWindowRect(h, &mut at);
            if new != (sw, sh) || at != (RECT { left: 0, top: 0, right: new.0, bottom: new.1 }) {
                (sw, sh) = new;
                let _ = SetWindowPos(h, None, 0, 0, sw, sh, SWP_NOZORDER | SWP_FRAMECHANGED);
                g.resize(&mut surf, sw as u32, sh as u32)?;
                dirty = true
            }
        }
        if hit != 0 {
            ui.pad = true;
            hide_cursor();
            let spot = ui.spot();
            ui.stir();
            ui.button(hit);
            if ui.p.rumble {
                // каждое нажатие отзывается, а удержание только пока фокус движется
                if hit & (pad::A | pad::B | pad::X | pad::Y) != 0 {
                    tick(1)
                } else if fresh || spot != ui.spot() {
                    tick(0)
                }
            }
            dirty = true
        }
        for e in EVENTS.with(|v| std::mem::take(&mut *v.borrow_mut())) {
            dirty = true;
            ui.stir();
            match e {
                Ev::Close => ui.cmds.push(Cmd::Quit),
                Ev::Click(x, y) => {
                    let k = (sw as f32 / gfx::W).min(sh as f32 / gfx::H);
                    ui.click(
                        (x - (sw as f32 - gfx::W * k) / 2.) / k,
                        (y - (sh as f32 - gfx::H * k) / 2.) / k,
                    )
                }
                Ev::Wheel(up) => ui.wheel(up),
                Ev::Char(c) => ui.typed(c),
                Ev::Key(k) => {
                    ui.pad = false;
                    hide_cursor();
                    let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                    let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                    let find = ui.searching();
                    match k {
                        37 => ui.nav(-1, 0),
                        38 => ui.nav(0, -1),
                        39 => ui.nav(1, 0),
                        40 => ui.nav(0, 1),
                        13 if find => ui.pick_first(),
                        13 => ui.ok(),
                        27 => ui.back(),
                        8 if find => ui.button(16384),
                        9 if !find => ui.button(if shift { 256 } else { 512 }),
                        70 if ctrl => ui.button(16),
                        _ if find || ctrl => {}
                        70 => ui.button(32768),
                        68 => ui.button(16384),
                        86 => ui.button(32),
                        81 | 69 if ui.in_library() => ui.button(if k == 81 { 1024 } else { 2048 }),
                        71 => ui.button(64),
                        82 => ui.button(2048),
                        116 => ui.act(ui::Act::Refresh, 1),
                        113 => ui.act(ui::Act::Open(ui::Sheet::System), 1),
                        _ => {}
                    }
                }
            }
        }
        for c in std::mem::take(&mut ui.cmds) {
            dirty = true;
            match c {
                Cmd::Sound(n) => {
                    sound.play(n, ui.p.volume);
                }
                Cmd::Go(id) => {
                    if let Some(t) = system::tasks(&ui.lib).into_iter().find(|t| t.h == id) {
                        (playing, desktop) = go(h, &t, &mut ui, &mut g, &mut focus, &mut before);
                        leave = Some((Instant::now(), t.h, false));
                        away = true
                    } else {
                        ui.note("Эта программа уже закрыта")
                    }
                }
                Cmd::End(id, force) => {
                    if let Some(t) = system::tasks(&ui.lib).into_iter().find(|t| t.h == id) {
                        if force {
                            system::kill(&t);
                        } else {
                            system::close(&t)
                        }
                    }
                }
                Cmd::Intro => {
                    let t = Instant::now();
                    sound.intro(ui.p.volume);
                    if let Some(p) = &mut probe {
                        p.out += &format!("ожидание музыки {:?}\n", t.elapsed())
                    }
                }
                Cmd::Hush => sound.hush(),
                Cmd::Quiet => {
                    quit = std::env::var_os("ORBIT_TEST").is_some() || quiet::open();
                    if !quit {
                        ui.note("Не получилось уйти в фон")
                    }
                }
                Cmd::Quit => {
                    quit = true;
                }
                Cmd::Music(n) => media.act(n),
                Cmd::Spot(j) => spot.tell(j),
                Cmd::Depot(j) => store.tell(j),
                Cmd::Shop(j) => market.tell(j),
                Cmd::Site(name, url) => {
                    if let Some(m) = multi::of(h) {
                        web::shop(m, &name, &url, ui.p.layout)
                    }
                }
                Cmd::Toast => {
                    let a = steam::Ach {
                        name: "Добро пожаловать на орбиту".into(),
                        desc: "Так будут выглядеть уведомления".into(),
                        rarity: Some(5.),
                        done: true,
                        ..Default::default()
                    };
                    toasts.clear();
                    // очередь уже занята примером, поэтому новый вид задаётся здесь, а не в общем цикле
                    toasts.setup(ui.look(), skin::ZOOMS[ui.p.zoom.min(3)].1, ui.p.toast_on.clone());
                    toasts.push(0, a)
                }
                Cmd::Level(v) => {
                    let _ = system::volume(v);
                }
                Cmd::Elevated(p) => elevated = Some(p),
                Cmd::Speaker(id) => {
                    if !output::set_speaker(&id) {
                        ui.note("Windows не смогла переключить звук")
                    }
                    ui.out = output::Outputs::read()
                }
                Cmd::Screen(_) | Cmd::AllScreens | Cmd::Tv(_) => {
                    let was = output::Outputs::read();
                    let here = Place { screen: was.screen().map_or(String::new(), |s| s.id.clone()), speaker: was.speaker().map_or(String::new(), |s| s.id.clone()) };
                    let (screen, speaker) = match &c {
                        Cmd::Screen(id) => (id.clone(), String::new()),
                        Cmd::Tv(true) => {
                            ui.p.desk = here.clone();
                            ui.p.save();
                            (ui.p.tv.screen.clone(), ui.p.tv.speaker.clone())
                        }
                        Cmd::Tv(false) => {
                            // раньше с телевизора не уходили: берём любой другой экран
                            let other = was.screens.iter().find(|s| !s.main).map_or(String::new(), |s| s.id.clone());
                            let known = was.screens.iter().any(|s| s.id == ui.p.desk.screen && !s.main);
                            (if known { ui.p.desk.screen.clone() } else { other }, ui.p.desk.speaker.clone())
                        }
                        _ => Default::default(),
                    };
                    let old = if matches!(c, Cmd::AllScreens) { output::all_on() } else { output::set_main(&screen) };
                    if let Some(old) = old {
                        let sound = !speaker.is_empty() && speaker != here.speaker && was.speakers.iter().any(|s| s.id == speaker) && output::set_speaker(&speaker);
                        undo = Some((Instant::now(), old, sound.then_some(here.speaker)));
                        pad::home(h);
                        ui.ask_keep();
                        ui.out = output::Outputs::read()
                    } else {
                        ui.note("Windows не смогла переключить экран")
                    }
                }
                Cmd::Keep(ok) => {
                    let u = undo.take();
                    if !ok {
                        back_to(u);
                        pad::home(h)
                    }
                    ui.out = output::Outputs::read()
                }
                Cmd::Power(k) => {
                    focus.restore();
                    system::power(k)
                }
                Cmd::Reload => {
                    let l = scan(&ui.p);
                    ui.set_lib(l);
                    find_absent(&more)
                }
                Cmd::Unwait => {
                    starting = None;
                    focus.restore();
                    before.restore();
                    ui.returned()
                }
                Cmd::Install(app) => {
                    starting = Some(start::Start::store());
                    if std::env::var_os("ORBIT_TEST").is_some() || !system::open(h, &format!("steam://install/{app}")) {
                        starting = None;
                        ui.note("Steam не отвечает")
                    }
                }
                Cmd::Epic => {
                    starting = Some(start::Start::store());
                    if std::env::var_os("ORBIT_TEST").is_some() || !system::open(h, epic::LIBRARY) {
                        starting = None;
                        ui.note("Лаунчер Epic не отвечает")
                    }
                }
                Cmd::Roms => {
                    if let Ok(p) = system::choose(h, true) {
                        let id = p.to_string_lossy().to_string();
                        if !ui.p.roms.contains(&id) {
                            ui.p.roms.push(id)
                        }
                        ui.p.save();
                        let l = scan(&ui.p);
                        let n = l.iter().filter(|e| e.emu.is_some()).count();
                        ui.set_lib(l);
                        find_absent(&more);
                        ui.note(format!("Папка добавлена. Игр для эмуляторов: {n}"))
                    }
                    last = Instant::now()
                }
                Cmd::Add | Cmd::Browse(_) => {
                    if let Ok(p) = system::choose(h, false) {
                        let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
                        match c {
                            Cmd::Add if ["exe", "lnk"].contains(&ext.as_str()) => {
                                let id = p.to_string_lossy().to_string();
                                if !ui.p.extra.contains(&id) {
                                    ui.p.extra.push(id)
                                }
                                ui.p.save();
                                let l = scan(&ui.p);
                                ui.set_lib(l);
                                find_absent(&more);
                                ui.note("Программа добавлена")
                            }
                            Cmd::Browse(k) if ui::is_pic(&p) => ui.take(k, &p),
                            _ => ui.note("Этот тип файла не подходит"),
                        }
                    }
                    last = Instant::now()
                }
                // окно настроек открывается поверх Orbit
                Cmd::Link(u) => {
                    starting = Some(start::Start::new("", false, 0, true));
                    system::open(h, u);
                }
                Cmd::Web(u) => {
                    if std::env::var_os("ORBIT_TEST").is_some() {
                        let _ = fs::write(dir().join("web.txt"), &u);
                    } else {
                        starting = Some(start::Start::new("", false, 0, true));
                        system::open(h, &u);
                    }
                }
                Cmd::Year => {
                    let ok = save_year(&mut g, &mut ui);
                    match ok {
                        Some(p) => toasts.tell('\u{E722}', "Итоги года сохранены", format!("Изображения\\Orbit\\{}", p.file_name().unwrap_or_default().to_string_lossy())),
                        None => ui.note("Не получилось сохранить картинку"),
                    }
                }
                Cmd::Update(back) => {
                    if update::install(back) {
                        renew = true;
                        quit = true
                    } else {
                        ui.note("Не получилось заменить файл. Проверьте, что папка Orbit не только для чтения")
                    }
                }
                Cmd::Desktop => {
                    desktop = true;
                    desk = true;
                    away = true;
                    desktop_on(h);
                    if boot::desktop_ready() {
                        pad::tap(77, 91)
                    }
                }
                Cmd::Launch(i) => {
                    let e = ui.lib[i].clone();
                    // проверка никогда не запускает настоящие игры
                    if std::env::var_os("ORBIT_TEST").is_some() && !e.id.ends_with(".lnk") && std::env::var_os("ORBIT_EMU").is_none_or(|_| e.emu.is_none()) && !(e.remote() && std::env::var_os("ORBIT_PLAY_DATA").is_some()) {
                        ui.returned();
                        continue;
                    }
                    // уже запущено: переходим туда, а не открываем второй раз
                    let open = system::tasks(&ui.lib).into_iter().find(|t| t.entry == Some(i));
                    if let Some(t) = open.filter(|_| e.source != "Big Picture") {
                        (playing, desktop) = go(h, &t, &mut ui, &mut g, &mut focus, &mut before);
                        ui.started();
                        leave = Some((Instant::now(), t.h, false));
                        away = true;
                        continue;
                    }
                    // приложениям Microsoft Store нужен Проводник
                    if e.id.starts_with("shell:") && !boot::desktop_ready() {
                        boot::start_desktop()
                    }
                    if e.app > 0 {
                        watch.start(steam::Steam::open(), e.app)
                    }
                    // сначала освобождаем систему, потом запускаем: сама игра под заморозку не попадёт
                    if e.game {
                        focus.reduce(&ui.p.with(&e.id), &games(&ui));
                        before.apply(&ui.p.profiles.get(&e.id).cloned().unwrap_or_default());
                    }
                    // список окон запоминается до запуска, чтобы отличить новые
                    let mut wait = start::Start::new(&e.id, e.game, e.app, false);
                    wait.solo = ui.p.solo;
                    // лаунчеру разрешается самому выйти вперёд
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                    // разрешённая программа открывается с правами администратора без вопроса
                    let raised = if e.game || e.emu.is_some() || std::env::var_os("ORBIT_TEST").is_some() { None } else { trust::run(&e.id) };
                    if let Some(p) = &raised {
                        wait.exe = p.to_string_lossy().to_lowercase()
                    }
                    let ok = raised.is_some() || match &e.emu {
                        Some(m) => m.open(h),
                        None if e.remote() => system::open_with(h, &e.id, &look_of(h, &ui)),
                        // сам Steam открывается без своего окна
                        None => match catalog::steam_root().filter(|_| ui.p.solo && e.id.starts_with("steam://rungameid/") && e.app > 0 && !steam::awake()) {
                            Some(d) => system::open_with(h, &d.join("steam.exe").to_string_lossy(), &format!("-silent -applaunch {}", e.app)),
                            None => system::open(h, &e.id),
                        },
                    };
                    if ok {
                        if e.game {
                            playing = None;
                            ui.lib[i].last = now();
                            ui.p.recent.retain(|x| *x != e.id);
                            ui.p.recent.insert(0, e.id.clone());
                            ui.p.recent.truncate(16);
                            ui.p.ran.insert(e.id.clone(), now());
                            ui.p.save()
                        }
                        // меню не сворачивается: на экране «Запускаем…», пока не появится окно
                        desktop = false;
                        starting = Some(wait);
                    } else {
                        focus.restore();
                        before.restore();
                        ui.returned();
                        ui.note("Windows не удалось открыть программу")
                    }
                }
            }
        }
        if let Some(p) = &mut probe {
            if !p.step(&mut ui, start.elapsed().as_secs_f32()) {
                quit = true
            }
        }
        let now = Instant::now();
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;
        let at = MOUSE.load(Ordering::Relaxed);
        let mouse = (!NO_CURSOR.load(Ordering::Relaxed) && at != -1).then(|| {
            let k = (sw as f32 / gfx::W).min(sh as f32 / gfx::H);
            let (x, y) = ((at & 0xffff) as i16 as f32, (at >> 16 & 0xffff) as i16 as f32);
            ((x - (sw as f32 - gfx::W * k) / 2.) / k, (y - (sh as f32 - gfx::H * k) / 2.) / k)
        });
        if ui.mouse != mouse {
            ui.mouse = mouse;
            ui.stir();
            dirty = true
        }
        let hand = ui.hovering();
        if HAND.swap(hand, Ordering::Relaxed) != hand && mouse.is_some() {
            SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).ok());
        }
        let moving = ui.update(&mut g, dt);
        // когда движется только фон, хватает 60 кадров в секунду, а если меню не трогают — тридцати
        let gap = if ui.resting() { 31 } else { 15 };
        if moving || dirty || ui.waiting() || ui.soft && !ui.asleep() && painted.elapsed().as_millis() >= gap {
            // часы и показатели обновляют слои, а не возвращают к обычной отрисовке: иначе тени едва заметно мерцают
            let calm = !moving && !ui.waiting() && ui.layered();
            let new = std::mem::take(&mut dirty);
            painted = Instant::now();
            if !calm || new {
                still = None
            }
            if calm && still.is_none() {
                still = Some(ui.still(&mut g, sw as u32, sh as u32)?)
            }
            g.begin_on(&surf, Some(gfx::BLACK));
            match &still {
                Some(s) => ui.draw_still(&mut g, s),
                None => ui.draw(&mut g),
            }
            g.end()?;
            if let Some(p) = &mut probe {
                p.cost.push(now.elapsed().as_secs_f32() * 1000.);
                p.gaps.push(dt * 1000.)
            }
            g.present(&surf)?;
        } else {
            // DualSense присылает 250 отчётов в секунду: разбираем их пачкой
            MsgWaitForMultipleObjects(None, false, 8, QS_ALLINPUT & !QS_RAWINPUT);
        }
    }
    pad::release(&mut held);
    pad::release(&mut tack);
    // картинки кнопок живут в памяти потока: без этого они освобождались бы уже после видеодрайвера
    caps::clear();
    badge.hide();
    focus.restore();
    before.restore();
    back_to(undo.take());
    map.free();
    let _ = DestroyWindow(h);
    if renew && home {
        update::hand_over();
        leave_now(update::AGAIN)
    }
    if renew {
        update::guard()
    }
    Ok(())
}
/// Рисует итоги года в полном размере и кладёт в «Изображения»
unsafe fn save_year(g: &mut gfx::G, ui: &mut Ui) -> Option<std::path::PathBuf> {
    let bmp = g.offscreen(1920, 1080).ok()?;
    g.begin(&bmp, 1920., 1080., Some(gfx::BLACK));
    ui.draw_year(g);
    g.end().ok()?;
    let (px, w, h) = g.read(&bmp).ok()?;
    let d = shot::folder("x")?.parent()?.to_path_buf();
    fs::create_dir_all(&d).ok()?;
    let p = d.join(format!("Итоги {}.png", ui.year()?));
    load::save_png(&p, &px, w, h).ok()?;
    Some(p)
}
/// Возвращает прежнее расположение экранов и звук
fn back_to(u: Option<(Instant, output::Layout, Option<String>)>) {
    if let Some((_, l, s)) = u {
        l.apply();
        if let Some(s) = s {
            output::set_speaker(&s);
        }
    }
}
/// Лёгкий отклик геймпада: перемещение, выбор, открытие
fn tick(n: usize) {
    match n {
        0 => pad::buzz(0.34, 34),
        1 | 2 => pad::buzz(0.5, 42),
        _ => pad::buzz(0.62, 52),
    }
}
/// Замер плавности: сам листает меню, пишет время кадров и закрывает Orbit (ORBIT_PROBE=файл).
#[derive(Default)]
struct Probe {
    file: String,
    n: usize,
    cost: Vec<f32>,
    gaps: Vec<f32>,
    out: String,
    cpu: f64,
}
impl Probe {
    fn cpu() -> f64 {
        let mut t = [FILETIME::default(); 4];
        let [a, b, c, d] = &mut t;
        unsafe {
            let _ = GetProcessTimes(GetCurrentProcess(), a, b, c, d);
        }
        let s = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64 / 1e7;
        s(t[2]) + s(t[3])
    }
    fn step(&mut self, ui: &mut Ui, t: f32) -> bool {
        // 3..9 с — непрерывная навигация, 10..13 с — покой
        let plan = [8u16, 8, 8, 4096, 2, 2, 2, 2, 8192, 8192, 8192, 512, 8, 8, 8, 32, 2, 2, 8192, 256, 2, 2, 8, 8, 8, 1, 1, 8];
        let say = |s: &mut Self, name: &str| {
            let mut v = std::mem::take(&mut s.cost);
            let mut g = std::mem::take(&mut s.gaps);
            v.sort_by(f32::total_cmp);
            g.sort_by(f32::total_cmp);
            let at = |v: &[f32], q: f32| v.get(((v.len() as f32 * q) as usize).min(v.len().saturating_sub(1))).copied().unwrap_or(0.);
            s.out += &format!(
                "{name}: кадров {}, подготовка кадра медиана {:.2} мс, 99% {:.2} мс; интервал медиана {:.2} мс, 99% {:.2} мс\n",
                v.len(), at(&v, 0.5), at(&v, 0.99), at(&g, 0.5), at(&g, 0.99)
            );
        };
        // отдельный прогон большой заставки: целиком, затем повтор с пропуском
        if std::env::var("ORBIT_INTRO").is_ok_and(|v| v == "0") {
            match self.n {
                0 if t > 10.6 => say(self, "заставка"),
                1 if t > 12.5 => ui.act(ui::Act::Intro, 1),
                2 if t > 15. => ui.button(4096),
                3 if t > 17. => {
                    let _ = fs::write(&self.file, &self.out);
                    return false;
                }
                _ => return true,
            }
            self.n += 1;
            return true;
        }
        if t > 3. && self.n < plan.len() && t > 3. + self.n as f32 * 0.21 {
            if self.n == 0 {
                say(self, "запуск")
            }
            ui.button(plan[self.n]);
            self.n += 1
        } else if t >= 10.5 && self.n == plan.len() {
            say(self, "навигация");
            self.cpu = Self::cpu();
            self.n += 1
        } else if t >= 13.5 && self.n == plan.len() + 1 {
            self.out += &format!("покой: процессор {:.2}% одного ядра\n", (Self::cpu() - self.cpu) / 3. * 100.);
            say(self, "покой");
            unsafe {
                let mut m = windows::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS::default();
                let _ = windows::Win32::System::ProcessStatus::GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size_of_val(&m) as u32);
                self.out += &format!("память: {} МБ\n", m.WorkingSetSize / 1048576);
            }
            ui.act(ui::Act::ToastTest, 1);
            self.n += 1
        } else if t >= 21.5 {
            say(self, "уведомление");
            let _ = fs::write(&self.file, &self.out);
            return false;
        }
        true
    }
}
/// Снимки всех экранов в папку, без окна и без изменений в системе.
unsafe fn preview(out: &Path) -> Any<()> {
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    fs::create_dir_all(out)?;
    let mut g = gfx::G::new()?;
    let (w, h) = (1920, 1080);
    let bmp = g.offscreen(w, h)?;
    let p = Prefs::read();
    let lib = scan(&p);
    let mut ui = Ui::new(p, lib);
    ui.preview = true;
    ui.st = system::Status { level: 64, mute: false, net: "Wi-Fi", bt: "Вкл", ram: 31, used: 9.8 };
    let only = std::env::args().nth(3);
    let all = [
        "home", "panel", "apps", "dock", "console", "light", "light-system", "game", "game-list", "shots", "quick", "system", "startup",
        "background", "shell", "strict", "strict-ask", "search", "search-en", "search-1-en", "search-2-en", "search-3-en", "search-4-en", "search-5-en", "search-5", "library", "flight", "ps-home", "ps-play", "ps-cards", "ps-center", "ps-apps", "ps-end",
        "ps-game", "ps-system", "ps-strict", "ps-quick", "ps-ask", "ps-library", "running", "task", "ps-run",
        "look", "cups-sheet", "backdrop", "gallery", "own-console", "own-ps-home",
        "left", "keys", "keys-kb", "keys-xbox", "output", "keep", "profile", "game-apps", "stats", "stats-rare", "stats-near", "stats-week", "ps-stats", "ps-output",
        "extra", "admin", "loads", "put", "shop", "ware", "epic", "music", "tunes", "spotify", "shelves", "advice", "advice-fast", "resume", "launching", "absent", "absent-game", "ps-advice", "ps-absent", "ps-resume", "ps-launching",
        "motes-1", "motes-2", "motes-3", "motes-4", "sides", "disk", "drop", "binds", "profile-keys", "update", "stats-year", "x360", "x360-me", "x360-games", "x360-apps", "x360-music", "x360-set", "x360-deck", "x360-look", "x360-quick", "x360-lib", "x360-more", "x360-game", "ps2", "ps2-cards", "ps2-icons", "ps2-apps", "ps2-save", "ps2-set", "ps2-about", "ps2-look", "ps2-quick", "ps2-more", "ps2-game", "ps3", "ps3-set", "ps3-music", "ps3-apps", "ps3-cups", "ps3-power", "ps3-more", "ps3-quick", "ps3-lib", "ps3-game", "ps3-toasts", "toasts",
    ];
    // «сцена~2048~m900x500@6»: кнопки и мышь после сцены, затем столько кадров движения
    let own: Vec<String> = only.iter().flat_map(|o| o.split(',')).filter(|x| x.contains('~') || x.starts_with("t:")).map(String::from).collect();
    for full in all.iter().map(|s| s.to_string()).chain(own) {
        if only.as_ref().is_some_and(|o| !o.split(',').any(|x| x == full)) {
            continue;
        }
        let (body, stop) = full.split_once('@').map_or((full.as_str(), None), |x| (x.0, x.1.parse::<usize>().ok()));
        let mut acts = body.split('~');
        let name = acts.next().unwrap_or_default();
        ui.pad = !["search", "keys-kb"].contains(&name);
        ui.ps = name != "console";
        ui.mouse = None;
        ui.scene(name);
        let mut run = |ui: &mut Ui, steps: usize, settle: bool| -> Any<()> {
            for n in 0..steps {
                if n == steps - 1 && settle {
                    ui.settle()
                }
                ui.update(&mut g, 0.016);
                g.begin(&bmp, w as f32, h as f32, Some(gfx::BLACK));
                ui.draw(&mut g);
                g.end()?;
                std::thread::sleep(Duration::from_millis(8));
            }
            // сверка: тот же кадр, собранный из готовых слоёв
            if std::env::var_os("ORBIT_STILL").is_some() && ui.p.layout != 5 {
                let full = g.read(&bmp)?.0;
                let s = ui.still(&mut g, w as u32, h as u32)?;
                g.begin(&bmp, w as f32, h as f32, Some(gfx::BLACK));
                ui.draw_still(&mut g, &s);
                g.end()?;
                let part = g.read(&bmp)?.0;
                let v: Vec<u8> = full.iter().zip(&part).map(|(a, b)| a.abs_diff(*b)).collect();
                println!("{name}: наибольшая разница {} из 255, заметных точек {}", v.iter().max().unwrap_or(&0), v.iter().filter(|d| **d > 3).count());
            }
            Ok(())
        };
        run(&mut ui, if name == "flight" { 5 } else { 70 }, name != "flight")?;
        for a in acts {
            if let Some((x, y)) = a.strip_prefix('m').and_then(|m| m.split_once('x')) {
                ui.mouse = Some((x.parse()?, y.parse()?));
                ui.pad = false
            } else {
                ui.button(a.parse()?)
            }
            run(&mut ui, stop.unwrap_or(60), stop.is_none())?
        }
        let (px, w, h) = g.read(&bmp)?;
        load::save_png(&out.join(format!("{}.png", full.replace(['~', ':'], "_"))), &px, w, h)?;
    }
    caps::set(ui.caps());
    // панель поверх игры
    let mut views: Vec<(String, usize, Vec<u16>)> = [("over", vec![]), ("over-icons", vec![2u16, 8, 8]), ("over-switch", vec![2, 8, pad::A]), ("over-sound", vec![2, 8, 8, pad::A]), ("over-end", vec![pad::Y, 2]), ("over-pad", vec![2, 8, 8, 8, pad::A]), ("over-stats", vec![2, 8, 8, 8, 8, pad::A]), ("over-music", vec![2, 8, 8, 8, 8, 8, pad::A])].into_iter().map(|(n, k)| (n.to_string(), 2, k)).collect();
    // over-4-sound: то же меню в стиле Xbox 360
    for l in [0, 1] {
        views.push((format!("over-{l}"), l, vec![]));
        views.push((format!("over-{l}-sound"), l, vec![2, 8, 8, pad::A]))
    }
    for l in [3, 4, 5] {
        views.push((format!("over-{l}"), l, vec![]));
        views.push((format!("over-{l}-next"), l, vec![2, 2]));
        views.push((format!("over-{l}-set"), l, vec![8, 8]));
        views.push((format!("over-{l}-sound"), l, vec![8, 8, pad::A]));
        views.push((format!("over-{l}-guide"), l, vec![8, 8, 2, 2, 2, 2, pad::A]));
        views.push((format!("over-{l}-end"), l, vec![pad::Y]))
    }
    views.push(("over-guide".into(), 2, vec![2, 8, 8, 8, 8, 8, 8, pad::A]));
    for (n, look, keys) in views {
        if only.as_ref().is_some_and(|o| !o.split(',').any(|x| x == n || x == "over-all")) {
            continue;
        }
        ui.mock();
        let hero = ui.run.first().and_then(|t| t.entry).map(|i| ui.lib[i].hero.clone()).and_then(|p| load::decode(&p, 1920)).and_then(|(b, w, h)| g.upload(&b, w, h).ok());
        let mut p = panel::Panel::default();
        (p.look, p.guide) = (look, Some(true));
        p.fill(1, ui.run.clone(), &ui.lib, ui.st.clone(), ui.power, true);
        p.stats = meter::words(meter::Now { gpu: Some((64, 97)), vram: Some((7300, 12282)), cpu: Some(35), heat: Some(Ok(54)) }, 118, false);
        let voice = |n: &str, level| media::Voice { name: n.into(), level, ..Default::default() };
        p.hear(&g, media::Now {
            track: Some(media::Track { title: "Ночной поезд".into(), artist: "Орбита".into(), app: "Spotify".into(), playing: true }),
            voices: vec![voice("South Park", 1.), voice("Spotify", 0.45)],
            ..Default::default()
        });
        for step in 0..130 {
            if let Some(k) = keys.get(step / 4).filter(|_| step >= 60 || step % 4 == 0) {
                if step % 4 == 0 {
                    p.button(*k);
                }
            }
            p.update(&mut g, 0.016);
            std::thread::sleep(Duration::from_millis(6));
            g.begin(&bmp, w as f32, h as f32, Some(gfx::C(0x3a4a60, 1.)));
            if let Some(b) = &hero {
                g.image(b, gfx::r(0., 0., gfx::W, gfx::H), 0., 1.)
            }
            g.push(1., 0., 0., 0., gfx::H - p.tall(), 1.);
            p.paint(&mut g, 0.);
            g.pop();
            g.end()?;
        }
        let (px, w, h) = g.read(&bmp)?;
        load::save_png(&out.join(format!("{n}.png")), &px, w, h)?;
    }
    // второй экран
    for (n, look) in (0..6).flat_map(|l| [1, 2, 3, 4, 5, 7].map(|n| (n, l))) {
        // side-7-3: режим 7 в виде PlayStation 3
        let name = if look == 0 { format!("side-{n}") } else { format!("side-{n}-{look}") };
        if only.as_ref().is_some_and(|o| !o.split(',').any(|x| x == name || x == "side" && look == 0)) {
            continue;
        }
        ui.scene("home");
        ui.p.sides.clear();
        ui.p.layout = look;
        ui.tally(true);
        std::thread::sleep(Duration::from_millis(400));
        ui.tally(true);
        let mut d = ui.side_data(None);
        (d.live, d.fps, d.ram, d.played) = (Some(74), 118, (14.2, 45), (80, 600));
        d.power = Some(pad::Power { pct: 65, charging: false, rough: false });
        d.music.track = Some(media::Track { title: "Ночной поезд".into(), artist: "Орбита".into(), app: "Spotify".into(), playing: true });
        let mut s = side::Sides::default();
        for i in 0..60 {
            let v = |a: f32, b: f32| (a + b * (i as f32 * 0.31).sin() * (i as f32 * 0.13).cos()) as u32;
            d.now = meter::Now { gpu: Some((64, v(88., 11.))), vram: Some((7300, 12282)), cpu: Some(v(35., 22.)), heat: Some(Ok(54)) };
            s.push(&d);
        }
        for _ in 0..40 {
            s.feed(&g, &d);
            g.begin(&bmp, w as f32, h as f32, Some(gfx::BLACK));
            s.paint(&mut g, n, &d);
            g.end()?;
            std::thread::sleep(Duration::from_millis(12))
        }
        let (px, w, h) = g.read(&bmp)?;
        load::save_png(&out.join(format!("{name}.png")), &px, w, h)?;
    }
    // гайды на втором экране: guide-4 стартовая страница, guide-4-site рамка вокруг сайта, guide-4-load ожидание
    for (look, kind) in (0..6).flat_map(|l| ["", "-site", "-load", "-shop"].map(|k| (l, k))) {
        let name = format!("guide-{look}{kind}");
        if only.as_ref().is_some_and(|o| !o.split(',').any(|x| x == name || x == "guides")) {
            continue;
        }
        ui.scene("home");
        let e = ui.lib.iter().find(|e| e.app == 488790).or(ui.lib.first()).cloned().unwrap_or_default();
        let i = ui.lib.iter().position(|x| x.id == e.id).unwrap_or(0);
        ui.tally(true);
        let next = steam::Ach { name: "Следующее достижение игры".into(), ..Default::default() };
        let next = ui.known(i).ach.iter().find(|a| !a.done && !a.hidden).cloned().or(Some(next));
        let mon = multi::Mon { w: w as i32, h: h as i32, ..Default::default() };
        let v = web::View { h: 1, mon, id: e.id.clone(), game: e, next, home: kind.is_empty(), shop: kind == "-shop", cur: 3, title: if kind == "-shop" { "store.steampowered.com" } else { "Прохождение на 100% — YouTube" }.into(), loading: kind == "-load", saved: true };
        let d = side::Data { look, wave: (ui.tone().0, true), ..Default::default() };
        let mut p = side::guide::Guide::default();
        for _ in 0..50 {
            p.feed(&g);
            g.begin(&bmp, w as f32, h as f32, Some(gfx::BLACK));
            p.paint(&mut g, &v, &d, true, 0.016);
            g.end()?;
            std::thread::sleep(Duration::from_millis(12))
        }
        let (px, w, h) = g.read(&bmp)?;
        load::save_png(&out.join(format!("{name}.png")), &px, w, h)?;
    }
    // экранная клавиатура
    for (n, keys) in [("board", vec![]), ("board-en", vec![64u16, 1024, 2, 2, 2])] {
        if only.as_ref().is_some_and(|o| !o.split(',').any(|x| x == n)) {
            continue;
        }
        let mut b = board::Board::default();
        b.start();
        for k in keys {
            b.button(k);
        }
        b.still();
        g.begin(&bmp, w as f32, h as f32, Some(gfx::C(0x3a4a60, 1.)));
        g.push(1., 0., 0., 0., 580., 1.);
        b.paint(&mut g, 0.);
        g.pop();
        g.end()?;
        let (px, w, h) = g.read(&bmp)?;
        load::save_png(&out.join(format!("{n}.png")), &px, w, h)?;
    }
    // кубки крупно и в рабочих размерах
    if only.as_ref().is_none_or(|o| o.contains("cups")) {
        g.begin(&bmp, w as f32, h as f32, Some(gfx::C(0x1a2030, 1.)));
        for n in 0..4 {
            let x = 270. + n as f32 * 460.;
            toast::cup(&g, x, 330., 400., n);
            for (dx, s) in [(-120., 100.), (-20., 68.), (60., 50.), (120., 36.), (160., 24.)] {
                toast::cup(&g, x + dx, 760., s, n)
            }
        }
        g.end()?;
        let (px, w, h) = g.read(&bmp)?;
        load::save_png(&out.join("cups.png"), &px, w, h)?;
    }
    // раскадровка заставки
    if only.as_ref().is_none_or(|o| o.contains("intro")) {
        for (n, t) in [0.9, 1.9, 2.3, 2.6, 2.9, 3.5, 6.6, 6.75, 6.95, 7.6, 9., 10.6].into_iter().enumerate() {
            g.begin(&bmp, w as f32, h as f32, Some(gfx::BLACK));
            intro::draw(&mut g, t);
            g.end()?;
            let (px, w, h) = g.read(&bmp)?;
            load::save_png(&out.join(format!("intro-{n:02}.png")), &px, w, h)?;
        }
    }
    // раскадровка уведомления
    if only.as_ref().is_none_or(|o| o.contains("toast")) {
        let a = steam::Steam::open().and_then(|s| s.achievements(488790)).and_then(|v| v.into_iter().find(|a| a.done)).unwrap_or_default();
        let icon = load::badge(488790, &a.icon).and_then(|p| load::decode(&p, 192)).and_then(|(b, w, h)| g.upload(&b, w, h).ok());
        // «toast-5» — один вид крупно, «toast» — все сразу
        for skin in 0..7 {
            if only.as_ref().is_some_and(|o| !o.split(',').any(|x| x == format!("toast-{skin}") || x == "toast")) {
                continue;
            }
            let l = skin::Look::new(skin, 0, 1, 0);
            let sheet = g.offscreen(1560, 1000)?;
            g.begin(&sheet, 1560., 1000., Some(gfx::C(0x3a4a60, 1.)));
            for (n, t) in [0.12, 0.3, 0.6, 1.0, 1.25, 1.8, 3.0, 4.6, 5.4, 5.9].into_iter().enumerate() {
                g.raw_scale(1.);
                g.push(1., 0., 0., (n % 2) as f32 * 780., (n / 2) as f32 * 200., 1.);
                g.clip(gfx::r(0., 0., 780., 200.));
                if n == 6 {
                    let low = steam::Ach { name: "Заряд: 15%".into(), ..Default::default() };
                    skin::draw(&mut g, &l, &low, None, Some(('\u{E7FC}', "Геймпад скоро разрядится")), 2.)
                } else {
                    skin::draw(&mut g, &l, &a, icon.as_ref(), None, t)
                }
                g.unclip();
                g.pop();
            }
            g.end()?;
            let (px, w, h) = g.read(&sheet)?;
            load::save_png(&out.join(format!("toast-{skin}.png")), &px, w, h)?;
        }
    }
    Ok(())
}
/// Видно ли второй экран Orbit. used — открыт Orbit, игра или меню поверх неё
fn shown_beside(home: bool, explorer: bool, desk: bool, program: bool, used: bool) -> bool {
    if home {
        // без Проводника на том мониторе была бы чернота; программы ложатся поверх
        return !explorer || !desk;
    }
    used && !desk && !program
}
#[test]
fn second_screen_stays() {
    // Orbit вместо рабочего стола: уступает только открытому нарочно рабочему столу
    assert!(shown_beside(true, false, true, true, false) && shown_beside(true, true, false, true, false));
    assert!(!shown_beside(true, true, true, true, true));
    // обычный запуск: в чужих программах монитор свободен, в игре и под меню PS нет
    assert!(shown_beside(false, true, false, false, true));
    assert!(!shown_beside(false, true, false, false, false) && !shown_beside(false, true, false, true, true));
}
/// Завершает программу сразу. Обычный выход выгружал бы видеодрайвер, пока его ещё держат, и падал,
/// а сторож принимал это за сбой и открывал Orbit заново.
fn leave_now(code: u32) -> ! {
    unsafe {
        let _ = TerminateProcess(GetCurrentProcess(), code);
    }
    std::process::exit(code as i32)
}
/// Сторож режима «вместо рабочего стола»: при сбоях возвращает обычную Windows.
fn shell() {
    let safe = unsafe {
        std::thread::sleep(Duration::from_millis(400));
        GetAsyncKeyState(VK_SHIFT.0 as i32) < 0
    };
    if safe {
        return boot::start_desktop();
    }
    let Ok(exe) = std::env::current_exe() else {
        return boot::start_desktop();
    };
    let mut fails: Vec<Instant> = vec![];
    loop {
        let mut c = Command::new(&exe);
        c.arg("--home");
        if !fails.is_empty() {
            c.arg("--again");
        }
        let end = c.status();
        if end.as_ref().is_ok_and(|s| s.code() == Some(update::AGAIN as i32)) {
            fails.clear();
            continue;
        }
        let ok = end.is_ok_and(|s| s.success());
        if ok {
            // пользователь сам закрыл Orbit
            return boot::start_desktop();
        }
        system::Focus::recover();
        fails.retain(|t| t.elapsed().as_secs() < 90);
        fails.push(Instant::now());
        // два сбоя подряд сразу после обновления: дело в новой версии
        if fails.len() == 2 && update::undo() {
            fails.clear();
            continue;
        }
        if fails.len() >= 3 {
            boot::set_shell(false);
            return boot::start_desktop();
        }
        std::thread::sleep(Duration::from_millis(700));
    }
}
fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--approve") => return boot::approve_from(args.get(2).map_or("", |s| s)),
        Some("--heat") => return heat::serve(),
        Some("--sensor") => return heat::setup(args.get(2).is_some_and(|a| a == "on")),
        Some("--trust") => return trust::apply(args.get(2).is_some_and(|a| a == "on"), args.get(3).map_or("", |s| s)),
        Some("--quiet") => return quiet::serve(),
        Some("--shell") => return shell(),
        #[cfg(feature = "film")]
        Some("--film") => unsafe { film::shoot() }.unwrap_or_else(|e| eprintln!("{e:?}")),
        Some("--restore") => {
            boot::set_shell(false);
            boot::set_autorun(false);
            system::Focus::recover();
            // службы и автозапуск, отключённые строгим режимом
            use services::Host;
            let mut p = Prefs::read();
            if p.strict || !p.parked.is_empty() || !services::Real.saved().is_empty() {
                let v: Vec<_> = boot::list().into_iter().filter(|i| p.parked.contains(&i.id())).map(|i| (i, true)).collect();
                if let Ok(h) = boot::order(&v, Some(vec![])) {
                    if let Some(h) = h {
                        unsafe { WaitForSingleObject(h, 60000) };
                    }
                    p.strict = false;
                    p.parked.clear();
                    p.save()
                }
            }
            // разрешения запускать программы с правами администратора
            if trust::any() {
                if let Some(h) = trust::ask(Path::new(""), false) {
                    unsafe { WaitForSingleObject(h, 20000) };
                }
            }
            if heat::installed() {
                if let Some(h) = heat::ask(false) {
                    unsafe { WaitForSingleObject(h, 20000) };
                }
                p.heat = false;
                p.save()
            }
            return;
        }
        _ => {}
    }
    let test = args.get(1).is_some_and(|a| a == "--preview");
    let ret = unsafe {
        if test {
            preview(Path::new(args.get(2).map_or("shots", |s| s)))
        } else {
            run()
        }
    };
    if let Err(e) = ret {
        output::Before::recover();
        // видеодрайвер перезапустился: открываемся заново
        let lost = e.downcast_ref::<Error>().is_some_and(|e| {
            [0x8899000cu32, 0x887a0005, 0x887a0007, 0x887a0020].contains(&(e.code().0 as u32))
        });
        if lost && !test && args.len() == 1 {
            if let Ok(exe) = std::env::current_exe() {
                let _ = Command::new(exe).arg("--again").spawn();
                leave_now(0)
            }
        }
        let _ = fs::create_dir_all(dir());
        let _ = fs::write(dir().join("last-error.txt"), e.to_string());
        if !test && !arg("--home") {
            unsafe {
                MessageBoxW(None, &HSTRING::from(e.to_string()), w!("Orbit"), MB_OK);
            }
        }
        leave_now(1)
    }
    leave_now(0)
}
