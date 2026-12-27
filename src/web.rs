//! Гайды на втором экране: страница браузера рядом с игрой.
//! Страницу показывает WebView2, он уже есть в Windows 11. Окно живёт в своём потоке:
//! пока гайд закрыт, не работает ничего, а зависшая страница не задевает Orbit.
#![allow(non_snake_case, clippy::missing_safety_doc)]
use crate::{catalog::{self, Entry}, multi::{self, Mon}, pad, side::guide, steam::{Ach, Info}};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    fs,
    sync::{mpsc::{channel, Receiver, Sender}, Mutex},
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::*},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
/// Что можно открыть: название, значок, пояснение
pub const PAGES: [(&str, char, &str); 7] = [
    ("Продолжить чтение", '\u{E81C}', "Страница этой игры, на которой остановились"),
    ("Прохождение", '\u{E736}', "Статьи и советы из поиска"),
    ("Руководства игроков", '\u{E716}', "Steam, а для старых игр GameFAQs"),
    ("Видео", '\u{E714}', "Прохождения на YouTube"),
    ("Карта", '\u{E707}', "Карты мира и тайников"),
    ("Следующее достижение", '\u{E734}', "Как его получить"),
    ("Поиск в интернете", '\u{E721}', "Свой запрос с экранной клавиатуры"),
];
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hand {
    Scroll(i32),
    /// Выбрать следующую или предыдущую ссылку
    Link(i32),
    /// Открыть выбранную ссылку
    Open,
    Back,
    Again,
    Zoom(i32),
}
enum Cmd {
    Go { id: String, url: String },
    /// Спрятать сайт: на экране стартовая страница
    Home,
    Hand(Hand),
    /// Попал ли щелчок в поле для текста
    Probe,
    /// Найти на странице строку поиска; true — если её нет, открыть поисковик
    Find(bool),
    Close,
}
#[derive(Serialize, Deserialize, Default)]
struct Saved {
    #[serde(default)]
    zoom: f64,
    /// Последняя страница каждой игры
    #[serde(default)]
    pages: HashMap<String, String>,
}
#[derive(Default)]
struct Shared {
    to: Option<Sender<Cmd>>,
    /// Номер окна: старое не трогает сведения о новом
    turn: u32,
    h: isize,
    mon: Option<Mon>,
    /// Окно, которое было впереди до щелчка по странице
    prev: isize,
    ready: bool,
    title: String,
    /// Игра, о которой гайд, и вид меню
    game: Option<(Entry, Info)>,
    look: usize,
    /// На экране стартовая страница; раздел; сайт ещё открывается
    home: bool,
    /// Страница магазина на основном экране: без разделов и без памяти о страницах
    shop: bool,
    cur: usize,
    loading: bool,
    mouse: Vec<(f32, f32, bool)>,
    fail: Option<&'static str>,
    /// Просят геймпад и просят клавиатуру
    want: bool,
    typing: bool,
    /// На сайте магазина нажали «Установить»
    call: Option<Call>,
    saved: Option<Saved>,
}
static NOW: Mutex<Option<Shared>> = Mutex::new(None);
fn with<T>(f: impl FnOnce(&mut Shared) -> T) -> T {
    f(NOW.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Shared::default))
}
fn file() -> std::path::PathBuf {
    catalog::dir().join("guides.json")
}
fn kept<T>(f: impl FnOnce(&mut Saved) -> T) -> T {
    with(|s| f(s.saved.get_or_insert_with(|| fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default())))
}
fn keep() {
    if let Ok(b) = kept(|s| serde_json::to_vec(s)) {
        let _ = fs::write(file(), b);
    }
}
pub fn open() -> bool {
    with(|s| s.to.is_some())
}
/// Монитор занят страницей: рисовать под ней незачем
pub fn covers(gdi: &str) -> bool {
    with(|s| s.ready && s.mon.as_ref().is_some_and(|m| m.gdi == gdi))
}
pub fn saved(id: &str) -> bool {
    kept(|s| s.pages.contains_key(id))
}
/// Почему страница не открылась; говорится один раз
pub fn trouble() -> Option<&'static str> {
    with(|s| s.fail.take())
}
/// Окно страницы и окно, которое было до него
pub fn window() -> (isize, isize) {
    with(|s| (s.h, s.prev))
}
/// Свободный монитор: не тот, где это окно
pub fn spot(h: isize) -> Option<Mon> {
    let mine = multi::of(HWND(h as _)).map(|m| m.gdi);
    multi::all().into_iter().find(|m| Some(&m.gdi) != mine.as_ref())
}
pub fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}
/// Значки ™ и ® только мешают поиску
fn plain(s: &str) -> String {
    s.chars().filter(|c| !"™®©".contains(*c)).collect::<String>().trim().to_string()
}
pub fn address(n: usize, e: &Entry, info: &Info) -> String {
    // проверки открывают свою страницу вместо настоящих сайтов
    if let Ok(s) = std::env::var("ORBIT_WEB") {
        return format!("{s}/{n}?q={}", enc(&plain(&e.name)));
    }
    let name = plain(&e.name);
    // Google встречает встроенный браузер проверкой «Я не робот», DuckDuckGo — нет
    let find = |s: String| format!("https://duckduckgo.com/?q={}&kl=ru-ru&kae=d&kak=-1&kax=-1&kaq=-1&kap=-1&kao=-1&kau=-1", enc(&s));
    match n {
        0 => kept(|s| s.pages.get(&e.id).cloned()).unwrap_or_else(|| address(1, e, info)),
        2 if e.app > 0 => format!("https://steamcommunity.com/app/{}/guides/?browsefilter=toprated&l=russian", e.app),
        2 if e.emu.is_some() => format!("https://gamefaqs.gamespot.com/search?game={}", enc(&name)),
        2 => find(format!("{name} гайд руководство")),
        3 => format!("https://www.youtube.com/results?search_query={}", enc(&format!("{name} прохождение"))),
        4 => find(format!("{name} интерактивная карта")),
        6 => "https://duckduckgo.com/?kl=ru-ru&kae=d&kak=-1&kax=-1&kaq=-1&kap=-1&kao=-1&kau=-1".into(),
        5 => {
            find(next(info).map_or(format!("{name} все достижения гайд"), |a| format!("{name} достижение «{}» как получить", a.name)))
        }
        _ => find(format!("{name} прохождение")),
    }
}
/// Что сейчас на втором экране: по этому рисуется оформление
#[derive(Clone)]
pub struct View {
    pub h: isize,
    pub mon: Mon,
    pub id: String,
    pub game: Entry,
    /// Следующее достижение игры
    pub next: Option<Ach>,
    pub home: bool,
    pub shop: bool,
    pub cur: usize,
    pub title: String,
    pub loading: bool,
    pub saved: bool,
}
pub fn view() -> Option<View> {
    let mut v = with(|s| {
        s.to.as_ref()?;
        let (e, i) = s.game.as_ref()?;
        Some(View { h: s.h, mon: s.mon.clone()?, id: e.id.clone(), game: e.clone(), next: next(i).cloned(), home: s.home, shop: s.shop, cur: s.cur, title: s.title.clone(), loading: s.loading, saved: false })
    })?;
    v.saved = saved(&v.id);
    Some(v)
}
/// Вид меню, под который сделано окно
pub fn look() -> usize {
    with(|s| s.look)
}
pub fn at_home() -> bool {
    with(|s| s.home)
}
/// Движения и щелчки мыши по оформлению
pub fn mouse() -> Vec<(f32, f32, bool)> {
    with(|s| std::mem::take(&mut s.mouse))
}
/// Первый кадр готов: окно можно показывать
pub fn dressed() {
    let h = with(|s| if std::mem::replace(&mut s.ready, true) { 0 } else { s.h });
    if h != 0 {
        unsafe {
            let _ = SetWindowPos(HWND(h as _), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS);
        }
    }
}
fn next(i: &Info) -> Option<&Ach> {
    i.ach.iter().filter(|a| !a.done && !a.hidden).max_by(|a, b| a.rarity.unwrap_or(0.).total_cmp(&b.rarity.unwrap_or(0.)))
}
/// Открывает на мониторе m страницу n об игре; None — стартовую
pub fn show(m: Mon, n: Option<usize>, e: &Entry, info: &Info, look: usize) {
    if with(|s| s.to.is_some() && (s.shop || s.mon.as_ref() != Some(&m) || s.look != look)) {
        close()
    }
    begin(m, e, info, look);
    match n {
        Some(n) => go(n),
        None => home(),
    }
}
/// Страница магазина на мониторе меню. Адрес виден наверху, вход и оплата — дело человека.
pub fn shop(m: Mon, name: &str, url: &str, look: usize) {
    close();
    begin(m, &Entry { name: name.into(), ..Default::default() }, &Info::default(), look);
    with(|s| (s.shop, s.home, s.loading) = (true, false, true));
    // проверки открывают свою страницу вместо настоящей
    let url = std::env::var("ORBIT_WEB").map_or_else(|_| url.to_string(), |s| format!("{s}/site"));
    say(Cmd::Go { id: String::new(), url })
}
fn begin(m: Mon, e: &Entry, info: &Info, look: usize) {
    let fresh = with(|s| {
        (s.want, s.typing, s.look) = (true, false, look);
        s.game = Some((e.clone(), info.clone()));
        if s.to.is_some() {
            return None;
        }
        let (tx, rx) = channel();
        s.turn += 1;
        (s.to, s.mon, s.ready, s.h, s.fail) = (Some(tx), Some(m.clone()), false, 0, None);
        (s.home, s.shop, s.cur, s.loading) = (true, false, 0, false);
        s.title.clear();
        s.mouse.clear();
        s.prev = unsafe { GetForegroundWindow().0 as isize };
        Some((rx, s.turn))
    });
    let Some((rx, turn)) = fresh else { return };
    std::thread::spawn(move || {
        let bad = unsafe { live(m, rx, turn, look) }.is_err();
        with(|s| {
            // за это время могло открыться новое окно
            if s.turn == turn {
                (s.to, s.mon, s.ready, s.h) = (None, None, false, 0);
                if bad {
                    s.fail = Some("В Windows нет компонента WebView2 или он не запустился")
                }
            }
        })
    });
}
/// Настоящий сайт страницы; незащищённый виден по http
fn site(u: &str) -> String {
    let (head, rest) = match u.strip_prefix("https://") {
        Some(r) => ("", r),
        None => ("http://", u.strip_prefix("http://").unwrap_or_default()),
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default();
    if host.is_empty() { String::new() } else { format!("{head}{host}") }
}
/// Открывает раздел n об игре, которая уже выбрана
pub fn go(n: usize) {
    let Some((e, i)) = with(|s| s.game.clone()) else { return };
    let url = address(n, &e, &i);
    with(|s| {
        if s.home {
            s.title.clear()
        }
        (s.home, s.cur, s.loading) = (false, n, s.home || s.loading)
    });
    say(Cmd::Go { id: e.id, url })
}
pub fn home() {
    // у магазина нет стартовой страницы: дальше назад только Orbit
    if with(|s| s.shop && s.to.is_some()) {
        return close();
    }
    with(|s| (s.home, s.loading) = (true, false));
    say(Cmd::Home)
}
/// Следующий или предыдущий раздел
pub fn turn(d: i32) {
    if with(|s| s.shop) {
        // разделов у магазина нет
        return hand(Hand::Again);
    }
    let n = with(|s| s.cur) as i32;
    go(if (1..=5).contains(&n) { (n - 1 + d).rem_euclid(5) + 1 } else if d > 0 { 1 } else { 5 } as usize)
}
pub fn hand(h: Hand) {
    say(Cmd::Hand(h))
}
fn say(c: Cmd) {
    if with(|s| s.to.as_ref().is_some_and(|t| t.send(c).is_ok())) {
        wake()
    }
}
/// Монитор, где открыта страница
pub fn screen() -> Option<Mon> {
    with(|s| s.mon.clone())
}
/// Что просит сайт магазина у своего лаунчера
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Call {
    /// Поставить или запустить игру Steam
    Steam(u32),
    Epic,
}
/// Ссылка лаунчеру. Браузер сам показал бы вопрос, на который с геймпада не ответить
fn call(u: &str) -> Option<Call> {
    let u = u.to_ascii_lowercase();
    if u.starts_with("com.epicgames.launcher:") {
        return Some(Call::Epic);
    }
    let mut p = u.strip_prefix("steam://")?.split(['/', '?']);
    let ("install" | "run" | "rungameid") = p.next()? else { return None };
    p.next()?.parse().ok().filter(|n| *n > 0).map(Call::Steam)
}
/// true — ссылка принята, браузеру открывать её не нужно
fn heed(u: &str) -> bool {
    with(|s| {
        let c = call(u).filter(|_| s.shop);
        s.call = c.or(s.call.take());
        c.is_some()
    })
}
/// Просьба сайта; сама она ничего не ставит, человек ещё выбирает в меню
pub fn called() -> Option<Call> {
    with(|s| s.call.take())
}
/// Страницу только что открыли: геймпад должен перейти к ней
pub fn wanted() -> bool {
    with(|s| std::mem::take(&mut s.want))
}
/// Что сделать главному окну
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask {
    /// Показать экранную клавиатуру
    Type,
    Click,
    /// Управление закончилось, вперёд вернуть окно
    Done(isize),
    /// Закончилось, но пользователь сам ушёл в другое окно
    Left,
}
/// Геймпад управляет страницей на втором экране: стик водит курсор
#[derive(Default)]
pub struct Pilot {
    pub on: bool,
    /// Окно, куда вернуться
    pub back: isize,
    since: Option<std::time::Instant>,
    seized: bool,
    was: POINT,
    at: (f32, f32),
    held: bool,
    probe: Option<u64>,
    /// До какого времени ждать строку поиска и когда проверить снова
    seek: Option<(u64, u64)>,
    /// Был ли на экране сайт: при его открытии курсор встаёт посередине
    site: bool,
    last: u64,
    roll: f32,
}
impl Pilot {
    pub fn start(&mut self, back: isize) {
        *self = Pilot { on: true, back, since: Some(std::time::Instant::now()), ..Default::default() }
    }
    /// Ждёт строку поиска на открывающейся странице
    pub fn seek(&mut self, ms: u64) {
        self.seek = Some((ms + 9000, ms + 500))
    }
    /// Отпускает курсор и кнопку мыши
    pub fn stop(&mut self) {
        if !self.on {
            return;
        }
        unsafe {
            pad::release(&mut self.held);
            if self.seized {
                let _ = SetCursorPos(self.was.x, self.was.y);
            }
        }
        self.on = false
    }
    pub fn tick(&mut self, s: pad::State, hit: u16, ms: u64, typing: bool) -> Vec<Ask> {
        let mut out = vec![];
        let (h, _) = window();
        let mon = with(|s| s.mon.clone());
        let (true, Some(m)) = (open(), mon) else {
            self.stop();
            return vec![Ask::Done(self.back)];
        };
        if h == 0 {
            return out;
        }
        unsafe {
            if !self.seized {
                let _ = GetCursorPos(&mut self.was);
                (self.seized, self.since) = (true, Some(std::time::Instant::now()));
                self.at = ((m.x + m.w / 2) as f32, (m.y + m.h / 2) as f32);
                pad::home(HWND(h as _));
                let _ = SetCursorPos(self.at.0 as i32, self.at.1 as i32);
                self.last = ms;
                return out;
            }
            if GetForegroundWindow().0 as isize != h {
                // первые мгновения Windows ещё переключает окна
                if self.since.is_some_and(|t| t.elapsed().as_millis() > 700) {
                    self.stop();
                    return vec![Ask::Left];
                }
                pad::home(HWND(h as _));
                return out;
            }
            let dt = (ms.saturating_sub(self.last) as f32 / 1000.).min(0.05);
            self.last = ms;
            if with(|s| std::mem::take(&mut s.typing)) && !typing {
                self.seek = None;
                out.push(Ask::Type)
            }
            if let Some((end, at)) = self.seek.filter(|s| ms > s.1) {
                self.seek = (ms < end).then_some((end, at + 500));
                say(Cmd::Find(false))
            }
            if self.probe.is_some_and(|t| ms > t) {
                self.probe = None;
                say(Cmd::Probe)
            }
            if typing {
                return out;
            }
            if at_home() {
                // по стартовой странице ходит рамка, а курсор ждёт в углу
                if self.site || self.at.0 < (m.x + m.w - 4) as f32 {
                    self.at = ((m.x + m.w - 1) as f32, (m.y + m.h - 1) as f32);
                    let _ = SetCursorPos(self.at.0 as i32, self.at.1 as i32);
                }
                self.site = false;
                match hit {
                    _ if hit & (pad::B | 16) != 0 => {
                        self.stop();
                        out.push(Ask::Done(self.back))
                    }
                    _ if hit & pad::Y != 0 => close(),
                    _ => {}
                }
                return out;
            }
            if !std::mem::replace(&mut self.site, true) {
                self.at = ((m.x + m.w / 2) as f32, (m.y + m.h / 2) as f32);
                let _ = SetCursorPos(self.at.0 as i32, self.at.1 as i32);
            }
            // мышь и тачпад тоже могли сдвинуть курсор
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            if (p.x - self.at.0 as i32).abs() + (p.y - self.at.1 as i32).abs() > 2 {
                self.at = (p.x as f32, p.y as f32)
            }
            let new = glide(self.at, (s.x, s.y), dt, &m);
            if new != self.at {
                self.at = new;
                let _ = SetCursorPos(new.0 as i32, new.1 as i32);
            }
            // колёсико копится дробно: страница едет ровно, а не рывками
            if s.z.abs() > 0.2 {
                self.roll -= s.z.signum() * ((s.z.abs() - 0.2) / 0.8).powf(1.5) * 2600. * dt
            }
            if self.roll.abs() >= 24. {
                mouse_event(MOUSEEVENTF_WHEEL, 0, 0, self.roll as i32, 0);
                self.roll = 0.
            }
            if hit & pad::A != 0 {
                mouse_event(MOUSEEVENTF_LEFTDOWN, 0, 0, 0, 0);
                self.held = true;
                out.push(Ask::Click)
            }
            if s.k & pad::A == 0 && self.held {
                pad::release(&mut self.held);
                self.probe = Some(ms + 220)
            }
        }
        match hit {
            _ if hit & pad::B != 0 => hand(Hand::Back),
            _ if hit & pad::X != 0 => {
                let shop = with(|s| s.shop);
                say(Cmd::Find(!shop));
                if !shop {
                    self.seek(ms)
                }
            }
            _ if hit & pad::Y != 0 => out.push(Ask::Type),
            _ if hit & 1024 != 0 => hand(Hand::Scroll(-1)),
            _ if hit & 2048 != 0 => hand(Hand::Scroll(1)),
            _ if hit & 256 != 0 => turn(-1),
            _ if hit & 512 != 0 => turn(1),
            _ if hit & 4 != 0 && s.k & 4 != 0 => hand(Hand::Zoom(-1)),
            _ if hit & 8 != 0 && s.k & 8 != 0 => hand(Hand::Zoom(1)),
            // крестовина листает понемногу; наклон стика сюда не попадает
            _ if hit & 1 != 0 && s.k & 1 != 0 => self.roll = 240.,
            _ if hit & 2 != 0 && s.k & 2 != 0 => self.roll = -240.,
            _ if hit & 16 != 0 => {
                self.stop();
                out.push(Ask::Done(self.back))
            }
            _ => {}
        }
        out
    }
}
/// Куда ушёл курсор за dt секунд; за край монитора он не выходит
pub fn glide(at: (f32, f32), stick: (f32, f32), dt: f32, m: &Mon) -> (f32, f32) {
    let v = |a: f32| a.signum() * ((a.abs() - 0.14).max(0.) / 0.86).powf(1.8) * 1500. * m.h as f32 / 1080. * dt;
    let (x, y) = (v(stick.0), v(stick.1));
    if x == 0. && y == 0. {
        return at;
    }
    ((at.0 + x).clamp(m.x as f32 + 2., (m.x + m.w) as f32 - 3.), (at.1 + y).clamp(m.y as f32 + 2., (m.y + m.h) as f32 - 3.))
}
pub fn close() {
    let h = with(|s| {
        let t = s.to.take();
        (s.mon, s.ready, s.home) = (None, false, false);
        t.map(|t| t.send(Cmd::Close));
        std::mem::take(&mut s.h)
    });
    poke(h)
}
fn wake() {
    poke(with(|s| s.h))
}
fn poke(h: isize) {
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as _)), WM_APP, WPARAM(0), LPARAM(0));
        }
    }
}

// ---------- WebView2: только нужные вызовы, остальные — пустые места таблицы ----------
type Raw = *mut c_void;
type R0 = HRESULT;
#[interface("76eceacb-0462-4d94-ac83-423a6793775e")]
unsafe trait IWeb: IUnknown {
    fn Settings(&self, v: *mut Option<ISet>) -> R0;
    fn Source(&self, v: *mut PWSTR) -> R0;
    fn Navigate(&self, u: PCWSTR) -> R0;
    fn NavigateToString(&self, s: PCWSTR) -> R0;
    fn AddStarting(&self, h: Raw, t: *mut i64) -> R0;
    fn a5(&self) -> R0;
    fn a6(&self) -> R0;
    fn a7(&self) -> R0;
    fn a8(&self) -> R0;
    fn a9(&self) -> R0;
    fn a10(&self) -> R0;
    fn a11(&self) -> R0;
    fn a12(&self) -> R0;
    fn a13(&self) -> R0;
    fn a14(&self) -> R0;
    fn a15(&self) -> R0;
    fn a16(&self) -> R0;
    fn a17(&self) -> R0;
    fn a18(&self) -> R0;
    fn a19(&self) -> R0;
    fn a20(&self) -> R0;
    fn a21(&self) -> R0;
    fn a22(&self) -> R0;
    fn a23(&self) -> R0;
    fn a24(&self) -> R0;
    fn a25(&self) -> R0;
    fn ExecuteScript(&self, s: PCWSTR, done: Raw) -> R0;
    fn a27(&self) -> R0;
    fn Reload(&self) -> R0;
    fn a29(&self) -> R0;
    fn a30(&self) -> R0;
    fn a31(&self) -> R0;
    fn a32(&self) -> R0;
    fn a33(&self) -> R0;
    fn a34(&self) -> R0;
    fn CanGoBack(&self, v: *mut BOOL) -> R0;
    fn a36(&self) -> R0;
    fn GoBack(&self) -> R0;
    fn GoForward(&self) -> R0;
    fn a39(&self) -> R0;
    fn Stop(&self) -> R0;
    fn AddNewWindow(&self, h: Raw, t: *mut i64) -> R0;
    fn a42(&self) -> R0;
    fn a43(&self) -> R0;
    fn a44(&self) -> R0;
    fn Title(&self, v: *mut PWSTR) -> R0;
}
#[interface("4d00c0d1-9434-4eb6-8078-8697a560334f")]
unsafe trait ICtl: IUnknown {
    fn c0(&self) -> R0;
    fn SetVisible(&self, v: BOOL) -> R0;
    fn c2(&self) -> R0;
    fn SetBounds(&self, b: RECT) -> R0;
    fn c4(&self) -> R0;
    fn SetZoom(&self, z: f64) -> R0;
    fn c6(&self) -> R0;
    fn c7(&self) -> R0;
    fn c8(&self) -> R0;
    fn MoveFocus(&self, why: i32) -> R0;
    fn c10(&self) -> R0;
    fn c11(&self) -> R0;
    fn c12(&self) -> R0;
    fn c13(&self) -> R0;
    fn c14(&self) -> R0;
    fn c15(&self) -> R0;
    fn c16(&self) -> R0;
    fn c17(&self) -> R0;
    fn c18(&self) -> R0;
    fn c19(&self) -> R0;
    fn c20(&self) -> R0;
    fn Close(&self) -> R0;
    fn Web(&self, v: *mut Option<IWeb>) -> R0;
}
#[interface("b96d755e-0319-4e92-a296-23436f46a1fc")]
unsafe trait IEnv: IUnknown {
    fn Create(&self, h: HWND, done: Raw) -> R0;
}
#[interface("e562e4f0-d7fa-43ac-8d71-c05150499f00")]
unsafe trait ISet: IUnknown {
    fn s0(&self) -> R0;
    fn s1(&self) -> R0;
    fn s2(&self) -> R0;
    fn s3(&self) -> R0;
    fn s4(&self) -> R0;
    fn s5(&self) -> R0;
    fn s6(&self) -> R0;
    fn SetStatusBar(&self, v: BOOL) -> R0;
    fn s8(&self) -> R0;
    fn SetDevTools(&self, v: BOOL) -> R0;
}
#[interface("34acb11c-fc37-4418-9132-f9c21d1eafb9")]
unsafe trait INewArgs: IUnknown {
    fn Uri(&self, v: *mut PWSTR) -> R0;
    fn n1(&self) -> R0;
    fn n2(&self) -> R0;
    fn SetHandled(&self, v: BOOL) -> R0;
}
#[interface("4e8a3389-c9d8-4bd2-b6b5-124fee6cc14d")]
unsafe trait IEnvDone: IUnknown {
    fn Invoke(&self, e: HRESULT, v: Ref<'_, IEnv>) -> R0;
}
#[interface("6c4819f3-c9b7-4260-8127-c9f5bde7f68c")]
unsafe trait ICtlDone: IUnknown {
    fn Invoke(&self, e: HRESULT, v: Ref<'_, ICtl>) -> R0;
}
#[interface("d4c185fe-c81c-4989-97af-2d3fa7ab5651")]
unsafe trait INewDone: IUnknown {
    fn Invoke(&self, w: Ref<'_, IWeb>, a: Ref<'_, INewArgs>) -> R0;
}
#[interface("5b495469-e119-438a-9b18-7604f25f2e49")]
unsafe trait IGoArgs: IUnknown {
    fn Uri(&self, v: *mut PWSTR) -> R0;
    fn g1(&self) -> R0;
    fn g2(&self) -> R0;
    fn g3(&self) -> R0;
    fn g4(&self) -> R0;
    fn SetCancel(&self, v: BOOL) -> R0;
}
#[interface("9adbe429-f36d-432b-9ddc-f8881fbd76e3")]
unsafe trait IGoDone: IUnknown {
    fn Invoke(&self, w: Ref<'_, IWeb>, a: Ref<'_, IGoArgs>) -> R0;
}
#[interface("49511172-cc67-4bca-9923-137112f4c4cc")]
unsafe trait IScriptDone: IUnknown {
    fn Invoke(&self, e: HRESULT, json: PCWSTR) -> R0;
}
#[implement(IScriptDone)]
struct ScriptDone;
impl IScriptDone_Impl for ScriptDone_Impl {
    unsafe fn Invoke(&self, _: HRESULT, json: PCWSTR) -> R0 {
        if !json.is_null() && json.to_string().is_ok_and(|s| s == "true") {
            with(|s| s.typing = true)
        }
        S_OK
    }
}
#[implement(IEnvDone)]
struct EnvDone;
impl IEnvDone_Impl for EnvDone_Impl {
    unsafe fn Invoke(&self, e: HRESULT, v: Ref<'_, IEnv>) -> R0 {
        let done: ICtlDone = CtlDone.into();
        let ok = e.is_ok() && v.as_ref().is_some_and(|v| v.Create(HWND(page(|p| p.h) as _), done.as_raw()).is_ok());
        if !ok {
            page(|p| p.bad = true);
            PostQuitMessage(1)
        }
        S_OK
    }
}
#[implement(ICtlDone)]
struct CtlDone;
impl ICtlDone_Impl for CtlDone_Impl {
    unsafe fn Invoke(&self, e: HRESULT, v: Ref<'_, ICtl>) -> R0 {
        let v = v.cloned();
        let mut w = None;
        if let Some(c) = v.as_ref().filter(|_| e.is_ok()) {
            let _ = c.Web(&mut w);
        }
        let (Some(c), Some(w)) = (v, w) else {
            page(|p| p.bad = true);
            PostQuitMessage(1);
            return S_OK;
        };
        let mut set = None;
        let _ = w.Settings(&mut set);
        if let Some(s) = set {
            let _ = s.SetStatusBar(false.into());
            let _ = s.SetDevTools(false.into());
        }
        let mut token = 0;
        let done: INewDone = NewDone.into();
        let _ = w.AddNewWindow(done.as_raw(), &mut token);
        let go: IGoDone = GoDone.into();
        let _ = w.AddStarting(go.as_raw(), &mut token);
        let (b, z, url) = page(|p| {
            (p.ctl, p.web) = (Some(c.clone()), Some(w.clone()));
            (p.area(), p.zoom, p.url.clone())
        });
        let _ = c.SetBounds(b);
        let _ = c.SetZoom(z);
        let _ = c.SetVisible(false.into());
        darken(&w, &c);
        page(|p| p.wait = Some((String::new(), std::time::Instant::now())));
        let _ = w.Navigate(PCWSTR(HSTRING::from(url).as_ptr()));
        S_OK
    }
}
/// Ссылки на лаунчер забирает Orbit
#[implement(IGoDone)]
struct GoDone;
impl IGoDone_Impl for GoDone_Impl {
    unsafe fn Invoke(&self, _: Ref<'_, IWeb>, a: Ref<'_, IGoArgs>) -> R0 {
        if let Some(a) = a.as_ref() {
            let mut u = PWSTR::null();
            if a.Uri(&mut u).is_ok() && heed(&take(u)) {
                let _ = a.SetCancel(true.into());
            }
        }
        S_OK
    }
}
/// Ссылки «в новом окне» открываются здесь же
#[implement(INewDone)]
struct NewDone;
impl INewDone_Impl for NewDone_Impl {
    unsafe fn Invoke(&self, w: Ref<'_, IWeb>, a: Ref<'_, INewArgs>) -> R0 {
        if let (Some(w), Some(a)) = (w.as_ref(), a.as_ref()) {
            let mut u = PWSTR::null();
            let _ = a.SetHandled(true.into());
            if a.Uri(&mut u).is_ok() {
                let s = take(u);
                if !heed(&s) && (s.starts_with("https://") || s.starts_with("http://")) {
                    let _ = w.Navigate(PCWSTR(HSTRING::from(s).as_ptr()));
                }
            }
        }
        S_OK
    }
}
unsafe fn take(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0.cast()));
    s
}

// ---------- окно ----------
struct Page {
    h: isize,
    size: (i32, i32),
    look: usize,
    rx: Receiver<Cmd>,
    ctl: Option<ICtl>,
    web: Option<IWeb>,
    /// Браузер уже запускается
    born: bool,
    id: String,
    url: String,
    title: String,
    zoom: f64,
    /// Сайт спрятан, пока не загрузится: адрес до перехода и когда начали
    wait: Option<(String, std::time::Instant)>,
    bad: bool,
}
impl Page {
    fn area(&self) -> RECT {
        guide::area(self.look, self.size.0, self.size.1)
    }
}
thread_local! {
    static PAGE: RefCell<Option<Page>> = const { RefCell::new(None) };
}
/// Замыкание не должно звать Windows: оттуда может прийти новое сообщение
fn page<T>(f: impl FnOnce(&mut Page) -> T) -> T {
    PAGE.with(|p| f(p.borrow_mut().as_mut().unwrap()))
}
type Make = unsafe extern "system" fn(PCWSTR, PCWSTR, Raw, Raw) -> HRESULT;
/// Загрузчик Microsoft лежит внутри Orbit.exe и кладётся рядом с настройками
unsafe fn loader() -> Result<Make> {
    let own = include_bytes!("../assets/WebView2Loader.dll");
    let p = catalog::dir().join("web").join("WebView2Loader.dll");
    if fs::read(&p).ok().as_deref() != Some(own) {
        let _ = fs::create_dir_all(p.parent().unwrap());
        fs::write(&p, own).map_err(|_| Error::from(E_ACCESSDENIED))?
    }
    let m = LoadLibraryExW(&HSTRING::from(p.as_os_str()), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
    let f = GetProcAddress(m, s!("CreateCoreWebView2EnvironmentWithOptions")).ok_or(Error::from(E_NOINTERFACE))?;
    Ok(std::mem::transmute::<unsafe extern "system" fn() -> isize, Make>(f))
}
unsafe fn live(m: Mon, rx: Receiver<Cmd>, turn: u32, look: usize) -> Result<()> {
    CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    let out = window_loop(m, rx, turn, look);
    let left = PAGE.with(|p| p.borrow_mut().take());
    if let Some(p) = left {
        if let Some(c) = &p.ctl {
            let _ = c.Close();
        }
        let _ = DestroyWindow(HWND(p.h as _));
        drop(p)
    }
    CoUninitialize();
    out
}
unsafe fn window_loop(m: Mon, rx: Receiver<Cmd>, turn: u32, look: usize) -> Result<()> {
    let inst: HINSTANCE = GetModuleHandleW(None)?.into();
    RegisterClassW(&WNDCLASSW { hInstance: inst, lpszClassName: w!("OrbitGuide"), lpfnWndProc: Some(proc), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
    let h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("OrbitGuide"), w!("Orbit — гайд"), WS_POPUP | WS_CLIPCHILDREN, m.x, m.y, m.w, m.h, None, None, Some(inst), None)?;
    let zoom = kept(|s| if s.zoom > 0. { s.zoom } else { 1.25 });
    PAGE.with(|p| {
        *p.borrow_mut() = Some(Page {
            h: h.0 as isize,
            size: (m.w, m.h),
            look,
            rx,
            ctl: None,
            web: None,
            born: false,
            id: String::new(),
            url: String::new(),
            title: String::new(),
            zoom,
            wait: None,
            bad: false,
        })
    });
    with(|s| {
        // пока окно создавалось, его могли закрыть
        if s.to.is_some() && s.turn == turn {
            s.h = h.0 as isize
        }
    });
    SetTimer(Some(h), 1, 300, None);
    run_cmds();
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).0 > 0 {
        let _ = TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    let _ = KillTimer(Some(h), 1);
    note();
    if page(|p| p.bad) { Err(E_FAIL.into()) } else { Ok(()) }
}
/// Запускает браузер, когда понадобился первый сайт: стартовая страница обходится без него
unsafe fn birth() -> Result<()> {
    let make = loader()?;
    let done: IEnvDone = EnvDone.into();
    let data = HSTRING::from(catalog::dir().join("web").as_os_str());
    make(PCWSTR::null(), PCWSTR(data.as_ptr()), std::ptr::null_mut(), done.as_raw()).ok()
}
/// Сайты, у которых есть тёмный вид, открываются тёмными, а пустая страница не вспыхивает белым
unsafe fn darken(w: &IWeb, c: &ICtl) {
    let call = |p: Raw, slot: usize| *(*(p as *const *const *const c_void)).add(slot);
    let mut p: Raw = std::ptr::null_mut();
    // ICoreWebView2Controller2::put_DefaultBackgroundColor
    if c.query(&GUID::from_u128(0xc979903e_d4ca_4228_92eb_47ee3fa96eab), &mut p).is_ok() {
        let f: unsafe extern "system" fn(Raw, u32) -> HRESULT = std::mem::transmute(call(p, 27));
        let _ = f(p, 0x1d1714ff);
        drop(IUnknown::from_raw(p))
    }
    // ICoreWebView2_13::get_Profile, затем ICoreWebView2Profile::put_PreferredColorScheme
    if w.query(&GUID::from_u128(0xf75f09a8_667e_4983_88d6_c8773f315e84), &mut p).is_ok() {
        let mut q: Raw = std::ptr::null_mut();
        let f: unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT = std::mem::transmute(call(p, 105));
        if f(p, &mut q).is_ok() && !q.is_null() {
            let f: unsafe extern "system" fn(Raw, i32) -> HRESULT = std::mem::transmute(call(q, 9));
            let _ = f(q, 2);
            drop(IUnknown::from_raw(q))
        }
        drop(IUnknown::from_raw(p))
    }
}
/// Выполняет накопленные команды
unsafe fn run_cmds() {
    loop {
        // открыватель исчез вместе со своей командой закрытия
        let c = match page(|p| p.rx.try_recv()) {
            Ok(c) => c,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(_) => return PostQuitMessage(0),
        };
        match c {
            Cmd::Close => return PostQuitMessage(0),
            Cmd::Go { id, url } => {
                let hidden = with(|s| s.loading);
                let (w, first) = page(|p| {
                    (p.id, p.url) = (id, url.clone());
                    (p.web.clone(), !std::mem::replace(&mut p.born, true))
                });
                if let Some(w) = w {
                    let mut u = PWSTR::null();
                    let _ = w.Source(&mut u);
                    let was = take(u);
                    if was == url && hidden {
                        // та же страница: она уже готова, осталось показать
                        reveal()
                    } else {
                        if hidden {
                            page(|p| p.wait = Some((was, std::time::Instant::now())))
                        }
                        let _ = w.Navigate(PCWSTR(HSTRING::from(url).as_ptr()));
                    }
                } else if first && birth().is_err() {
                    page(|p| p.bad = true);
                    return PostQuitMessage(1);
                }
            }
            Cmd::Home => {
                if let Some(c) = page(|p| {
                    p.wait = None;
                    p.ctl.clone()
                }) {
                    let _ = c.SetVisible(false.into());
                }
                // спрятанный ролик не должен играть и звучать
                if let Some(w) = page(|p| p.web.clone()) {
                    let done: IScriptDone = ScriptDone.into();
                    let _ = w.ExecuteScript(w!("document.querySelectorAll('video,audio').forEach(v=>v.pause());0"), done.as_raw());
                }
            }
            Cmd::Hand(h) => act(h),
            Cmd::Probe | Cmd::Find(_) => {
                if let Some(w) = page(|p| p.web.clone()) {
                    let js = match c {
                        Cmd::Find(far) => HSTRING::from(FIND.replace("FAR", if far { "true" } else { "false" })),
                        _ => HSTRING::from(PROBE),
                    };
                    let done: IScriptDone = ScriptDone.into();
                    let _ = w.ExecuteScript(PCWSTR(js.as_ptr()), done.as_raw());
                }
            }
        }
    }
}
/// Сайт готов: показать его вместо заставки
unsafe fn reveal() {
    let c = page(|p| {
        p.wait = None;
        p.ctl.clone()
    });
    if with(|s| {
        s.loading = false;
        s.home
    }) {
        return;
    }
    if let Some(c) = c {
        let _ = c.SetVisible(true.into());
        if GetForegroundWindow().0 as isize == page(|p| p.h) {
            let _ = c.MoveFocus(0);
        }
    }
}
unsafe fn act(h: Hand) {
    let (w, c) = page(|p| (p.web.clone(), p.ctl.clone()));
    let (Some(w), Some(c)) = (w, c) else { return };
    let js = |s: String| {
        let _ = w.ExecuteScript(PCWSTR(HSTRING::from(s).as_ptr()), std::ptr::null_mut());
    };
    match h {
        Hand::Scroll(d) => js(format!("{HELP}O.scroll({d})}})()")),
        Hand::Link(d) => js(format!("{HELP}O.link({d})}})()")),
        Hand::Open => js(format!("{HELP}O.go()}})()")),
        Hand::Back => {
            let mut can = BOOL(0);
            let _ = w.CanGoBack(&mut can);
            if can.as_bool() {
                let _ = w.GoBack();
            } else {
                // дальше назад только стартовая страница
                home()
            }
        }
        Hand::Again => {
            let _ = w.Reload();
        }
        Hand::Zoom(d) => {
            let z = page(|p| {
                p.zoom = (p.zoom + d as f64 * 0.15).clamp(0.5, 3.);
                p.zoom
            });
            let _ = c.SetZoom(z);
            kept(|s| s.zoom = z);
            keep()
        }
    }
}
/// Помощник на странице: листает и водит рамку по ссылкам. Ничего никуда не отправляет.
const HELP: &str = r#"(()=>{let O=window.__orbitPad;if(!O){O=window.__orbitPad={at:null,box:null,
area(){let e=document.scrollingElement;if(e&&e.scrollHeight>e.clientHeight+40)return e;let n=document.elementFromPoint(innerWidth/2,innerHeight/2);while(n&&n!==document.body){let s=getComputedStyle(n).overflowY;if((s==='auto'||s==='scroll')&&n.scrollHeight>n.clientHeight+40)return n;n=n.parentElement}return e},
scroll(d){let e=this.area();if(e)e.scrollBy({top:d*innerHeight*.7,behavior:'smooth'});this.hide()},
hide(){if(this.box)this.box.style.display='none';this.at=null},
list(){let v=[];for(const e of document.querySelectorAll('a[href],button,[role=button],summary,input[type=submit]')){const r=e.getBoundingClientRect();if(r.width<8||r.height<8||r.bottom<4||r.top>innerHeight-4||r.right<4||r.left>innerWidth-4)continue;const x=Math.min(Math.max(r.left+r.width/2,1),innerWidth-2),y=Math.min(Math.max(r.top+r.height/2,1),innerHeight-2),t=document.elementFromPoint(x,y);if(t&&(e===t||e.contains(t)||t.contains(e)))v.push(e)}return v},
link(d){const v=this.list();if(!v.length)return;let n=v.indexOf(this.at);n=n<0?(d>0?0:v.length-1):n+d;if(n<0||n>=v.length){const e=this.area();if(e)e.scrollBy({top:d*innerHeight*.7});this.hide();const w=this.list();if(!w.length)return;this.mark(w[d>0?0:w.length-1]);return}this.mark(v[n])},
mark(e){this.at=e;if(!this.box||!this.box.isConnected){const b=this.box=document.createElement('div');b.style.cssText='position:fixed;z-index:2147483647;pointer-events:none;border:4px solid #2f7bff;border-radius:8px;box-shadow:0 0 0 2px #fff;box-sizing:border-box';(document.body||document.documentElement).appendChild(b);addEventListener('scroll',()=>this.put(),true)}this.put()},
put(){if(!this.at||!this.box)return;const r=this.at.getBoundingClientRect(),s=this.box.style;s.display='block';s.left=r.left-7+'px';s.top=r.top-7+'px';s.width=r.width+14+'px';s.height=r.height+14+'px'},
go(){if(this.at&&this.at.isConnected){const e=this.at;this.hide();e.click()}}}}"#;
/// Стоит ли текстовый курсор в поле, куда можно печатать
const PROBE: &str = r#"(()=>{let e=document.activeElement;while(e&&e.shadowRoot&&e.shadowRoot.activeElement)e=e.shadowRoot.activeElement;return !!e&&(e.isContentEditable||e.tagName==='TEXTAREA'||e.tagName==='INPUT'&&!/^(button|checkbox|radio|submit|reset|file|range|color|image|hidden)$/.test(e.type))})()"#;
/// Строка поиска этой страницы; если её нет — поисковик
const FIND: &str = r#"(()=>{for(const e of document.querySelectorAll('input[type=search],input[name=q],textarea[name=q],input[name=search_query],input[type=text]')){const r=e.getBoundingClientRect();if(r.width>40&&r.height>8){e.scrollIntoView({block:'center'});e.focus();if(e.select)e.select();return true}}if(FAR)location.href='https://duckduckgo.com/?kl=ru-ru&kae=d&kak=-1&kax=-1&kaq=-1&kap=-1&kao=-1&kau=-1';return false})()"#;
/// Запоминает страницу и заголовок
unsafe fn note() {
    let Some(w) = page(|p| p.web.clone()) else { return };
    let (mut u, mut t) = (PWSTR::null(), PWSTR::null());
    let _ = w.Source(&mut u);
    let _ = w.Title(&mut t);
    let (u, mut t) = (take(u), take(t));
    if with(|s| s.shop) {
        t = site(&u)
    }
    let (new, id, done) = page(|p| {
        let new = p.title != t;
        p.title = t.clone();
        let done = p.wait.as_ref().is_some_and(|(old, at)| *old != u && u != "about:blank" && !p.title.is_empty() && at.elapsed().as_millis() > 500 || at.elapsed().as_secs() >= 4);
        (new, p.id.clone(), done)
    });
    if done {
        reveal()
    }
    if new {
        with(|s| s.title = t)
    }
    // свои страницы ошибок не запоминаем
    if (u.starts_with("https://") || u.starts_with("http://127.0.0.1:")) && !id.is_empty() && !u.starts_with("https://duckduckgo.com/?kl=") && kept(|s| s.pages.get(&id) != Some(&u)) {
        kept(|s| s.pages.insert(id, u));
        keep()
    }
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if PAGE.with(|p| p.try_borrow().map_or(true, |p| p.is_none())) {
        return DefWindowProcW(h, m, w, l);
    }
    let at = |l: LPARAM| ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
    match m {
        WM_APP => run_cmds(),
        WM_TIMER => {
            let f = GetForegroundWindow().0 as isize;
            if f != 0 && f != h.0 as isize && !panel(f) {
                with(|s| s.prev = f)
            }
            run_cmds();
            note()
        }
        // щелчок по полоске не отбирает у игры клавиатуру и геймпад
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // клавиатура нужна самой странице, а не полоске
        WM_SETFOCUS => {
            if let Some(c) = page(|p| p.ctl.clone()) {
                let _ = c.MoveFocus(0);
            }
        }
        WM_CLOSE => PostQuitMessage(0),
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEMOVE | WM_LBUTTONUP => {
            let (x, y) = at(l);
            with(|s| {
                if s.mouse.len() < 64 {
                    s.mouse.push((x as f32, y as f32, m == WM_LBUTTONUP))
                }
            })
        }
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}
/// Меню Orbit поверх игры: возвращаться надо не в него
unsafe fn panel(h: isize) -> bool {
    let mut v = [0u16; 32];
    let n = GetClassNameW(HWND(h as _), &mut v).max(0) as usize;
    String::from_utf16_lossy(&v[..n]) == "OrbitPanel"
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cursor_stays_on_its_monitor() {
        let m = Mon { x: 2560, y: 363, w: 1920, h: 1080, ..Default::default() };
        let mut at = (3000., 800.);
        // лёгкое дрожание стика курсор не двигает
        assert_eq!(glide(at, (0.1, -0.12), 0.016, &m), at);
        for _ in 0..400 {
            at = glide(at, (1., 1.), 0.016, &m)
        }
        assert!(at.0 < 4480. && at.0 > 4470. && at.1 < 1443. && at.1 > 1430., "{at:?}");
        for _ in 0..400 {
            at = glide(at, (-1., -1.), 0.016, &m)
        }
        assert!(at.0 >= 2560. && at.1 >= 363., "{at:?}")
    }
    /// Настоящий магазин в окне Orbit; запускать на невидимом рабочем столе
    fn visit(url: &str, host: &str) {
        shop(Mon { w: 1920, h: 1080, ..Default::default() }, "Проверка", url, 2);
        let t = std::time::Instant::now();
        while t.elapsed().as_secs() < 25 && view().is_none_or(|v| v.loading || v.title.is_empty()) {
            std::thread::sleep(std::time::Duration::from_millis(100))
        }
        let v = view().expect("окно закрылось");
        println!("{} за {:?}, загрузка {}", v.title, t.elapsed(), v.loading);
        assert!(v.shop && !v.home && !v.loading && v.title == host);
        dressed();
        std::thread::sleep(std::time::Duration::from_secs(12));
        // у первой страницы назад только Orbit
        for _ in 0..4 {
            hand(Hand::Back);
            std::thread::sleep(std::time::Duration::from_secs(1))
        }
        assert!(!open() && trouble().is_none());
        assert!(!file().exists(), "страницы магазина не запоминаются")
    }
    #[test]
    #[ignore]
    fn steam_live() {
        visit(&crate::shop::address(367520), "store.steampowered.com")
    }
    #[test]
    #[ignore]
    fn epic_live() {
        visit(crate::epic::SITES[0], "store.epicgames.com")
    }
    /// Любая страница магазина: ORBIT_VISIT=адрес
    #[test]
    #[ignore]
    fn any_live() {
        let u = std::env::var("ORBIT_VISIT").unwrap();
        visit(&u, &site(&u))
    }
    #[test]
    #[ignore]
    fn epic_free_live() {
        visit(crate::epic::SITES[1], "store.epicgames.com")
    }
    #[test]
    fn install_links_come_to_orbit() {
        assert_eq!(call("steam://install/570"), Some(Call::Steam(570)));
        assert_eq!(call("steam://run/570//-x/"), Some(Call::Steam(570)));
        assert_eq!(call("STEAM://rungameid/570?a"), Some(Call::Steam(570)));
        assert_eq!(call("com.epicgames.launcher://apps/x?action=install"), Some(Call::Epic));
        for u in ["steam://store/570", "steam://install/x", "steam://install/0", "steam://run/99999999999", "steam://uninstall/570", "https://a.b/steam://install/5", ""] {
            assert_eq!(call(u), None, "{u}")
        }
    }
    /// Нажатие «Установить» на странице внутри настоящего браузера
    #[test]
    #[ignore]
    fn install_link_live() {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let mut c = c;
                let _ = c.read(&mut [0; 4096]);
                let b = "<title>t</title><a href='steam://install/570'>x</a><script>setTimeout(()=>document.querySelector('a').click(),1500)</script>";
                let _ = write!(c, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len());
            }
        });
        shop(Mon { w: 1920, h: 1080, ..Default::default() }, "Проверка", &format!("http://{at}/"), 2);
        let t = std::time::Instant::now();
        let mut got = None;
        while got.is_none() && t.elapsed().as_secs() < 20 {
            got = called();
            std::thread::sleep(std::time::Duration::from_millis(50))
        }
        close();
        assert_eq!(got, Some(Call::Steam(570)));
        println!("ссылка пришла за {:?}", t.elapsed())
    }
    #[test]
    fn shop_shows_the_real_site() {
        assert_eq!(site("https://store.steampowered.com/app/7/?l=russian"), "store.steampowered.com");
        assert_eq!(site("https://store.steampowered.com@evil.org/a"), "evil.org");
        assert_eq!(site("http://evil.org?x"), "http://evil.org");
        assert_eq!(site("about:blank"), "")
    }
    #[test]
    fn addresses_are_clean() {
        let e = Entry { id: "steam:1".into(), name: "Ведьмак™ 3: A&B".into(), app: 292030, ..Default::default() };
        let i = Info::default();
        let a = address(3, &e, &i);
        assert!(a.is_ascii() && a.starts_with("https://www.youtube.com/") && a.contains("A%26B") && !a.contains("%E2%84%A2"), "{a}");
        assert!(address(2, &e, &i).contains("/app/292030/guides"));
        assert!(!address(2, &Entry { app: 0, ..e.clone() }, &i).contains("steamcommunity"));
        for n in 1..PAGES.len() {
            assert!(address(n, &e, &i).starts_with("https://"), "{n}")
        }
    }
}
