//! Панель поверх игры, как центр управления PlayStation 5: карточки и ряд круглых кнопок снизу.
use crate::{caps, catalog::*, gfx::*, load::*, pad, steam::*, system::*, toast::{cup, cup_left}};
mod looks;
use std::{
    cell::RefCell,
    collections::HashMap,
    sync::mpsc::{channel, Receiver},
    time::Instant,
};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Direct2D::ID2D1Bitmap1,
        UI::WindowsAndMessaging::*,
    },
};
/// Высота окна панели в координатах 1080
pub const PH: f32 = 720.;
const DARK: C = C(0x1a2030, 0.96);
const DIM: C = C(0xffffff, 0.66);

/// Что панель просит сделать
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    None,
    Resume,
    Home,
    Go(isize),
    /// true — принудительно
    End(isize, bool),
    /// Страница игры в Orbit с нужным разделом
    Game(usize, usize),
    Desktop,
    Level(i32),
    Mute,
    Rumble,
    Power(usize),
    Sound(usize),
    /// Снимок экрана игры
    Shot,
    /// Плашка с показателями поверх игры
    Meter,
    /// 0 пауза или продолжить, 1 следующая, 2 предыдущая
    Music(usize),
    /// Включить плейлист Spotify
    Tune(crate::spotify::Card),
    /// Громкость одной программы
    Voice(String, f32),
    /// Таймер сна
    Nap,
    /// Сохранить последние 30 секунд
    Film,
    /// Что открыть на втором экране; None — убрать
    Guide(Option<usize>),
    /// Передать геймпад странице на втором экране
    Pilot,
    /// Курсор на втором экране, что бы там ни было открыто
    Reach,
    /// Листать страницу на втором экране
    Web(crate::web::Hand),
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Icon {
    Home,
    Switch,
    Sound,
    Pad,
    Stats,
    Music,
    Guide,
    Desktop,
    Shot,
    Film,
    End,
    Power,
}
#[derive(Clone, PartialEq, Debug)]
enum Pop {
    Switch,
    Sound,
    Pad,
    Stats,
    Music,
    Guide,
    Power,
    /// Подтверждение закрытия
    End(isize),
}
enum Card {
    Now(usize),
    Progress,
    Next(Ach),
    App(usize),
}
enum Side {
    None,
    Text(String),
    Switch(bool),
    Level,
    /// Громкость программы
    Voice(f32),
}
/// Цвет волны выбранного вида
#[derive(Clone, Copy)]
pub struct Tone(pub C);
impl Default for Tone {
    fn default() -> Self {
        Tone(C(0x3b6fd0, 1.))
    }
}
struct Row {
    icon: char,
    task: Option<usize>,
    title: String,
    sub: String,
    side: Side,
    act: Do,
}
#[derive(Clone)]
struct Tex {
    b: ID2D1Bitmap1,
    pale: bool,
    full: bool,
    at: f32,
}
pub enum Ev {
    Key(u16),
    Click(f32, f32),
    Move(f32, f32),
}
thread_local! { static EVENTS: RefCell<Vec<Ev>> = const { RefCell::new(vec![]) }; }
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let add = |e| EVENTS.with(|v| v.borrow_mut().push(e));
    match m {
        WM_KEYDOWN => add(Ev::Key(w.0 as u16)),
        WM_LBUTTONUP => add(Ev::Click((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32)),
        WM_MOUSEMOVE => add(Ev::Move((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32)),
        // закрывать отдельно от Orbit панель нельзя
        WM_CLOSE => add(Ev::Key(27)),
        _ => return DefWindowProcW(h, m, w, l),
    }
    LRESULT(0)
}

#[derive(Default)]
pub struct Panel {
    h: HWND,
    pic: Option<ID2D1Bitmap1>,
    mon: crate::multi::Mon,
    k: f32,
    pub open: bool,
    /// Окно, поверх которого открыта панель
    pub back: isize,
    /// Вернуть фокус окну под панелью, когда она скроется
    give: bool,
    t: f32,
    shown: f32,
    moved: f32,
    alpha: Spring,
    popped: Spring,
    ring: [Spring; 5],
    slide: Spring,
    level: Spring,
    cards: Vec<Card>,
    icons: Vec<Icon>,
    /// Фокус на карточках, а не на кнопках
    top: bool,
    ci: usize,
    ii: usize,
    pop: Option<Pop>,
    pi: usize,
    pub tasks: Vec<Task>,
    now: Option<usize>,
    lib: Vec<Entry>,
    pub info: Info,
    facts: Option<Receiver<Info>>,
    st: Status,
    touched: Option<Instant>,
    charge: Option<pad::Power>,
    rumble: bool,
    /// Что играет и громкость программ
    music: crate::media::Now,
    song: Option<ID2D1Bitmap1>,
    song_turn: u32,
    /// Показатели: подпись и не слишком ли горячо
    pub stats: Vec<(String, bool)>,
    /// Идёт ли запись последних 30 секунд
    pub tape: bool,
    /// Вид меню и цвет волны
    pub look: usize,
    pub hue: Tone,
    /// Есть ли второй экран и открыт ли на нём гайд
    pub guide: Option<bool>,
    /// Плейлисты Spotify, если он подключён
    pub tunes: Vec<crate::spotify::Card>,
    /// Раздел, место в каждом разделе и когда раздел сменился — для видов со списками
    bi: usize,
    at: [usize; 4],
    turned: f32,
    turn: Spring,
    /// Включена ли плашка поверх игры
    pub meter: bool,
    /// Кого уже просили закрыться
    asked: HashMap<u32, Instant>,
    load: Option<Loader>,
    pics: HashMap<String, Tex>,
    ring_at: Option<(R, f32)>,
    /// Последнее место курсора: Windows присылает его и без движения мыши
    mouse: Option<(f32, f32)>,
    hits: Vec<(R, Do, (u8, usize))>,
    live: bool,
}
fn spell(m: i64) -> String {
    match m {
        0 => "открыто только что".into(),
        1..=59 => format!("открыто {m} мин"),
        _ if m % 60 == 0 => format!("открыто {} ч", m / 60),
        _ => format!("открыто {} ч {} мин", m / 60, m % 60),
    }
}
impl Panel {
    /// Собирает содержимое. Окно создаётся отдельно, чтобы то же самое можно было нарисовать в файл.
    pub fn fill(&mut self, back: isize, tasks: Vec<Task>, lib: &[Entry], st: Status, charge: Option<pad::Power>, rumble: bool) {
        let asked = std::mem::take(&mut self.asked);
        let (tape, look, hue, guide) = (self.tape, self.look, self.hue, self.guide);
        let (h, k) = (self.h, self.k);
        *self = Self { h, k, back, asked, tape, look, hue, guide, open: true, st, charge, rumble, ..Default::default() };
        self.asked.retain(|_, t| t.elapsed().as_secs() < 60);
        // копируются только записи запущенных программ
        self.set_tasks(tasks, lib);
        self.icons = vec![Icon::Home, Icon::Switch, Icon::Sound, Icon::Pad, Icon::Stats, Icon::Music];
        if guide.is_some() {
            self.icons.push(Icon::Guide)
        }
        self.icons.push(Icon::Desktop);
        if self.now.is_some() {
            self.icons.push(Icon::Shot);
            if tape {
                self.icons.push(Icon::Film)
            }
            self.icons.push(Icon::End)
        }
        self.icons.push(Icon::Power);
        self.load = Some(Loader::new());
        if let Some(app) = self.entry(self.now).map(|e| e.app).filter(|a| *a > 0) {
            let (tx, rx) = channel();
            std::thread::spawn(move || {
                let _ = tx.send(Steam::open().map(|s| s.info(app)).unwrap_or_default());
            });
            self.facts = Some(rx)
        } else if let Some(e) = self.entry(self.now).filter(|e| e.emu.is_some()).cloned() {
            let (tx, rx) = channel();
            std::thread::spawn(move || tx.send(crate::emu::info(&e)));
            self.facts = Some(rx)
        }
        self.deal();
        self.top = !self.cards.is_empty();
        self.sync();
        self.level.set(self.st.level.max(0) as f32 / 100.)
    }
    pub fn set_tasks(&mut self, mut tasks: Vec<Task>, lib: &[Entry]) {
        self.lib.clear();
        for t in &mut tasks {
            // номер в большой библиотеке меняем на номер в своей маленькой, исходный нужен странице игры
            if let Some(i) = t.entry {
                self.lib.push(lib[i].clone());
                self.lib.last_mut().unwrap().minutes = i as i64;
                t.entry = Some(self.lib.len() - 1)
            }
        }
        self.now = tasks.iter().position(|t| t.h == self.back).or_else(|| {
            // у игры бывает несколько окон одного процесса
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(HWND(self.back as _), Some(&mut pid)) };
            tasks.iter().position(|t| pid != 0 && t.pid == pid)
        });
        self.tasks = tasks;
    }
    /// Игра, поверх которой открыто меню
    pub fn played(&self) -> Option<Entry> {
        self.entry(self.now).cloned()
    }
    fn entry(&self, t: Option<usize>) -> Option<&Entry> {
        self.lib.get(self.tasks.get(t?)?.entry?)
    }
    fn deal(&mut self) {
        self.cards.clear();
        if let Some(n) = self.now {
            self.cards.push(Card::Now(n));
            if !self.info.ach.is_empty() {
                self.cards.push(Card::Progress);
                let next = self.info.ach.iter().filter(|a| !a.done && !a.hidden).max_by(|a, b| a.rarity.unwrap_or(0.).total_cmp(&b.rarity.unwrap_or(0.)));
                if let Some(a) = next {
                    self.cards.push(Card::Next(a.clone()))
                }
            }
        }
        let mut v: Vec<usize> = (0..self.tasks.len()).filter(|n| Some(*n) != self.now).collect();
        // сначала игры, внутри — в порядке последнего использования
        v.sort_by_key(|n| !self.tasks[*n].game);
        self.cards.extend(v.into_iter().map(Card::App));
        self.ci = self.ci.min(self.cards.len().saturating_sub(1));
        if self.cards.is_empty() {
            self.top = false
        }
        self.sync()
    }
    /// Показывает панель поверх окна, которое сейчас впереди.
    pub fn show(&mut self, inst: HINSTANCE) -> Result<()> {
        unsafe {
            // панель открывается на том мониторе, где игра
            self.mon = crate::multi::of(HWND(self.back as _)).unwrap_or_default();
            let (w, hh) = (self.mon.w, self.mon.h);
            if self.h.is_invalid() {
                let cls = w!("OrbitPanel");
                RegisterClassW(&WNDCLASSW {
                    hInstance: inst,
                    lpszClassName: cls,
                    lpfnWndProc: Some(proc),
                    hCursor: LoadCursorW(None, IDC_ARROW)?,
                    ..Default::default()
                });
                self.h = CreateWindowExW(
                    WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                    cls,
                    w!("Orbit — панель"),
                    WS_POPUP,
                    0,
                    0,
                    10,
                    10,
                    None,
                    None,
                    Some(inst),
                    None,
                )?;
            }
            self.k = (w as f32 / W).min(hh as f32 / H);
            let ph = (self.tall() * self.k) as i32;
            let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), self.mon.x, self.mon.y + hh - ph, w, ph, SWP_NOACTIVATE);
            EVENTS.with(|v| v.borrow_mut().clear());
        }
        Ok(())
    }
    pub fn window(&self) -> HWND {
        self.h
    }
    /// give — вернуть фокус окну под панелью
    pub fn close(&mut self, give: bool) {
        if self.open {
            self.open = false;
            self.give = give;
            self.moved = self.t;
        }
    }
    /// Ещё видна: открыта или скрывается
    pub fn busy(&self) -> bool {
        self.open || self.pic.is_some()
    }
    /// Что играет сейчас
    fn track_rows(&self) -> Vec<Row> {
        let row = |icon, title: &str, sub: String, side, act| Row { icon, task: None, title: title.into(), sub, side, act };
        match &self.music.track {
                Some(t) => vec![
                    row(if t.playing { '\u{E769}' } else { '\u{E768}' }, &t.title, if t.artist.is_empty() { t.app.clone() } else { format!("{}  ·  {}", t.artist, t.app) }, Side::Text(if t.playing { "Играет" } else { "Пауза" }.into()), Do::Music(0)),
                    row('\u{E893}', "Следующая", String::new(), Side::None, Do::Music(1)),
                    row('\u{E892}', "Предыдущая", String::new(), Side::None, Do::Music(2)),
                ],
                None => vec![row('\u{E8D6}', "Ничего не играет", "Включите музыку в Spotify, браузере или другой программе".into(), Side::None, Do::None)],
        }
    }
    fn rows(&self) -> Vec<Row> {
        let row = |icon, title: &str, sub: String, side, act| Row { icon, task: None, title: title.into(), sub, side, act };
        match &self.pop {
            Some(Pop::Switch) => self
                .tasks
                .iter()
                .enumerate()
                .map(|(n, t)| Row {
                    icon: '\u{E7AC}',
                    task: Some(n),
                    title: t.title.clone(),
                    sub: match self.asked.get(&t.pid) {
                        Some(_) => "закрывается…".into(),
                        None => format!("{}{}", if t.game { "Игра  ·  " } else { "" }, spell(t.minutes)),
                    },
                    side: if Some(n) == self.now { Side::Text("Сейчас".into()) } else { Side::None },
                    act: if Some(n) == self.now { Do::Resume } else { Do::Go(t.h) },
                })
                .collect(),
            Some(Pop::Sound) => {
                let mut v = vec![
                    row('\u{E767}', "Громкость", String::new(), Side::Level, Do::None),
                    row('\u{E74F}', "Без звука", String::new(), Side::Switch(self.st.mute), Do::Mute),
                ];
                v.extend(self.music.voices.iter().map(|q| row(if self.is_game(q) { '\u{E7FC}' } else { '\u{E8D6}' }, &q.name, String::new(), Side::Voice(q.level), Do::None)));
                v
            }
            Some(Pop::Guide) => {
                let mut v = vec![];
                if self.guide == Some(true) {
                    v.push(row('\u{E7FC}', "Управлять с джойстика", "Курсор, поиск и клавиатура на втором экране".into(), Side::None, Do::Pilot))
                }
                if self.guide != Some(true) {
                    let keys = if caps::now().ps { "Create + треугольник, без этого меню" } else { "View + Y, без этого меню" };
                    v.push(row('\u{E7FC}', "Перейти на второй экран", keys.into(), Side::None, Do::Reach))
                }
                v.extend(crate::web::PAGES.iter().enumerate().filter(|p| p.0 > 0 || self.entry(self.now).is_some_and(|e| crate::web::saved(&e.id))).map(|(n, p)| row(p.1, p.0, p.2.into(), Side::None, Do::Guide(Some(n)))));
                if self.guide == Some(true) {
                    v.push(row('\u{E8A3}', "Крупнее", String::new(), Side::None, Do::Web(crate::web::Hand::Zoom(1))));
                    v.push(row('\u{E71F}', "Мельче", String::new(), Side::None, Do::Web(crate::web::Hand::Zoom(-1))));
                    v.push(row('\u{E711}', "Убрать со второго экрана", "Место на странице запомнится".into(), Side::None, Do::Guide(None)))
                }
                v
            }
            Some(Pop::Music) => {
                let mut v = self.track_rows();
                v.extend(self.tunes.iter().map(|c| row('\u{E8D6}', &c.name, c.sub.clone(), Side::None, Do::Tune(c.clone()))));
                v
            }
            Some(Pop::Pad) => {
                let (s, sub) = match self.charge {
                    Some(p) => (p.text(), if p.charging { "Заряжается" } else { "Работает от аккумулятора" }),
                    None => ("—".into(), "Геймпад не сообщает заряд"),
                };
                vec![
                    row('\u{E83F}', "Заряд", sub.into(), Side::Text(s), Do::None),
                    row('\u{E877}', "Вибрация в меню", String::new(), Side::Switch(self.rumble), Do::Rumble),
                ]
            }
            Some(Pop::Stats) => {
                let mut v = vec![row('\u{E9D9}', "Показывать поверх игры", "FPS, температура и загрузка в углу экрана".into(), Side::Switch(self.meter), Do::Meter)];
                v.extend(self.stats.iter().map(|(s, hot)| row('\u{E950}', s, if *hot { "На пределе" } else { "" }.into(), Side::None, Do::None)));
                v
            }
            Some(Pop::Power) => vec![
                row('\u{E823}', "Таймер сна", String::new(), Side::Text(crate::nap::text()), Do::Nap),
                row('\u{E708}', "Сон", String::new(), Side::None, Do::Power(0)),
                row('\u{E72C}', "Перезагрузить", String::new(), Side::None, Do::Power(1)),
                row('\u{E7E8}', "Выключить", String::new(), Side::None, Do::Power(2)),
            ],
            Some(Pop::End(h)) => {
                let slow = self.tasks.iter().find(|t| t.h == *h).and_then(|t| self.asked.get(&t.pid)).is_some_and(|t| t.elapsed().as_secs() >= 5);
                vec![
                    row('\u{E72B}', "Отмена", String::new(), Side::None, Do::None),
                    if slow {
                        row('\u{E711}', "Закрыть принудительно", "Программа не ответила на просьбу закрыться".into(), Side::None, Do::End(*h, true))
                    } else {
                        row('\u{E711}', "Закрыть", "Несохранённое может пропасть".into(), Side::None, Do::End(*h, false))
                    },
                ]
            }
            None => vec![],
        }
    }
    fn enter(&mut self, p: Pop) {
        self.pi = if p == Pop::Switch && self.now == Some(0) && self.tasks.len() > 1 { 1 } else { 0 };
        self.pop = Some(p);
        self.popped.set(0.);
        self.slide.set(0.);
        self.moved = self.t
    }
    fn press(&mut self, out: &mut Vec<Do>) {
        out.push(Do::Sound(1));
        if self.pop.is_some() {
            let Some(row) = self.rows().into_iter().nth(self.pi) else { return };
            match (&self.pop, &row.act) {
                (Some(Pop::End(_)), Do::None) => self.pop = None,
                (_, Do::Mute) => {
                    self.st.mute ^= true;
                    self.touched = Some(Instant::now())
                }
                (_, Do::Rumble) => self.rumble ^= true,
                (_, Do::Meter) => self.meter ^= true,
                _ => {}
            }
            if let Do::End(h, _) = row.act {
                if let Some(t) = self.tasks.iter().find(|t| t.h == h) {
                    self.asked.entry(t.pid).or_insert_with(Instant::now);
                }
                self.pop = None
            }
            out.push(row.act);
            return;
        }
        if self.top {
            let act = match self.cards.get(self.ci) {
                Some(Card::Now(_)) => Do::Resume,
                Some(Card::Progress) => self.game(0),
                Some(Card::Next(_)) => self.game(2),
                Some(Card::App(n)) => Do::Go(self.tasks[*n].h),
                None => Do::None,
            };
            out.push(act);
            return;
        }
        match self.icons[self.ii] {
            Icon::Home => out.push(Do::Home),
            Icon::Desktop => out.push(Do::Desktop),
            Icon::Switch => self.enter(Pop::Switch),
            Icon::Sound => self.enter(Pop::Sound),
            Icon::Pad => self.enter(Pop::Pad),
            Icon::Stats => self.enter(Pop::Stats),
            Icon::Music => self.enter(Pop::Music),
            Icon::Guide => self.enter(Pop::Guide),
            Icon::Shot => out.push(Do::Shot),
            Icon::Film => out.push(Do::Film),
            Icon::Power => self.enter(Pop::Power),
            Icon::End => {
                if let Some(n) = self.now {
                    self.enter(Pop::End(self.tasks[n].h))
                }
            }
        }
    }
    /// Название того, поверх чего открыта панель
    pub fn title(&self) -> String {
        self.now.and_then(|n| self.tasks.get(n)).map_or("Рабочий стол".into(), |t| t.title.clone())
    }
    fn game(&self, filter: usize) -> Do {
        self.entry(self.now).map_or(Do::None, |e| Do::Game(e.minutes as usize, filter))
    }
    /// Перерисовать при следующем кадре
    pub fn touch(&mut self) {
        self.live = true
    }
    /// Кнопки геймпада в обозначениях XInput
    pub fn button(&mut self, hit: u16) -> Vec<Do> {
        let mut out = vec![];
        if !self.open || hit == 0 {
            return out;
        }
        let before = (self.top, self.ci, self.ii, self.pi);
        let (x, y) = ((hit >> 3 & 1) as i32 - (hit >> 2 & 1) as i32, (hit >> 1 & 1) as i32 - (hit & 1) as i32);
        let step = |v: usize, d: i32, n: usize| (v as i32 + d).clamp(0, n.max(1) as i32 - 1) as usize;
        if hit & pad::B != 0 {
            out.push(Do::Sound(2));
            if self.pop.take().is_none() {
                out.push(Do::Resume)
            }
        } else if self.guide == Some(true) && (hit & 3072 != 0 || self.pop == Some(Pop::Guide) && hit & (768 | pad::X | pad::Y) != 0) {
            use crate::web::Hand;
            out.push(Do::Web(match hit {
                _ if hit & 1024 != 0 => Hand::Scroll(-1),
                _ if hit & 2048 != 0 => Hand::Scroll(1),
                _ if hit & 256 != 0 => Hand::Link(-1),
                _ if hit & 512 != 0 => Hand::Link(1),
                _ if hit & pad::X != 0 => Hand::Open,
                _ => Hand::Back,
            }))
        } else if hit & pad::A != 0 {
            self.press(&mut out)
        } else if hit & pad::X != 0 {
            if self.now.is_some() {
                out.push(Do::Shot)
            }
        } else if hit & pad::Y != 0 {
            // треугольник на запущенной программе предлагает её закрыть
            let n = match (&self.pop, self.top.then(|| self.cards.get(self.ci)).flatten()) {
                (Some(Pop::Switch), _) => Some(self.pi),
                (None, Some(Card::Now(n) | Card::App(n))) => Some(*n),
                _ => None,
            };
            if let Some(t) = n.and_then(|n| self.tasks.get(n)) {
                let h = t.h;
                out.push(Do::Sound(3));
                self.enter(Pop::End(h))
            }
        } else if self.pop.is_some() {
            if x != 0 && self.pop == Some(Pop::Sound) && self.pi == 0 && self.st.level >= 0 {
                self.st.level = (self.st.level + x * 4).clamp(0, 100);
                self.st.mute = false;
                self.touched = Some(Instant::now());
                out.push(Do::Level(self.st.level))
            }
            if x != 0 && self.pop == Some(Pop::Sound) && self.pi >= 2 {
                if let Some(q) = self.music.voices.get_mut(self.pi - 2) {
                    q.level = ((q.level * 20.).round() / 20. + x as f32 * 0.05).clamp(0., 1.);
                    self.touched = Some(Instant::now());
                    out.push(Do::Voice(q.name.clone(), q.level))
                }
            }
            self.pi = step(self.pi, y, self.rows().len())
        } else if self.cross() {
            self.glide(x, y)
        } else if y < 0 && !self.cards.is_empty() {
            self.top = true
        } else if y > 0 {
            self.top = false
        } else if self.top {
            self.ci = step(self.ci, x, self.cards.len())
        } else {
            self.ii = step(self.ii, x, self.icons.len())
        }
        if before != (self.top, self.ci, self.ii, self.pi) {
            out.push(Do::Sound(0));
            self.moved = self.t
        }
        self.live = true;
        out
    }
    /// Клавиатура и мышь
    pub fn events(&mut self) -> Vec<Do> {
        let mut out = vec![];
        for e in EVENTS.with(|v| std::mem::take(&mut *v.borrow_mut())) {
            match e {
                Ev::Key(k) => {
                    let hit = match k {
                        37 => 4,
                        38 => 1,
                        39 => 8,
                        40 => 2,
                        13 => pad::A,
                        27 => pad::B,
                        46 => pad::Y,
                        83 => pad::X,
                        _ => 0,
                    };
                    out.extend(self.button(hit))
                }
                Ev::Move(x, y) => {
                    let new = self.mouse.replace((x, y)).is_some_and(|m| m != (x, y));
                    if !new || !self.open {
                        continue;
                    }
                    let dx = (self.mon.w as f32 / self.k - W) / 2.;
                    let (x, y) = (x / self.k - dx, y / self.k);
                    let was = (self.top, self.ci, self.ii, self.pi);
                    match (self.hits.iter().rev().find(|h| h.0.has(x, y)).map(|h| h.2), self.pop.is_some()) {
                        (Some((0, n)), false) => (self.top, self.ci) = (true, n),
                        (Some((1, n)), false) => (self.top, self.ii) = (false, n),
                        (Some((2, n)), true) => self.pi = n,
                        _ => {}
                    }
                    if was != (self.top, self.ci, self.ii, self.pi) && self.cross() {
                        self.adopt()
                    }
                    if was != (self.top, self.ci, self.ii, self.pi) {
                        self.live = true
                    }
                }
                Ev::Click(x, y) => {
                    let dx = (self.mon.w as f32 / self.k - W) / 2.;
                    let (x, y) = (x / self.k - dx, y / self.k);
                    match self.hits.iter().rev().find(|h| h.0.has(x, y)).map(|h| h.2) {
                        Some((0, n)) => (self.top, self.ci) = (true, n),
                        Some((1, n)) => (self.top, self.ii) = (false, n),
                        Some((3, n)) => {
                            self.pop = None;
                            self.blade(n);
                            self.live = true;
                            continue;
                        }
                        Some((_, n)) => self.pi = n,
                        None => {
                            // мимо: сначала закрывается вложенное окно
                            out.extend(self.button(pad::B));
                            continue;
                        }
                    }
                    if self.cross() && self.pop.is_none() {
                        self.adopt()
                    }
                    out.extend(self.button(pad::A))
                }
            }
        }
        out
    }
    fn is_game(&self, q: &crate::media::Voice) -> bool {
        self.now.and_then(|n| self.tasks.get(n)).is_some_and(|t| t.game && t.path == q.path)
    }
    /// Музыка и громкость программ: игра первой
    pub fn hear(&mut self, g: &G, mut m: crate::media::Now) {
        if self.touched.is_some_and(|t| t.elapsed().as_millis() < 1500) {
            m.voices = std::mem::take(&mut self.music.voices)
        } else {
            m.voices.sort_by_key(|q| !self.is_game(q))
        }
        if m.track != self.music.track || m.voices != self.music.voices {
            self.live = true
        }
        if m.turn != self.song_turn {
            self.song_turn = m.turn;
            self.song = m.art.as_ref().and_then(|a| g.upload(&a.0, a.1, a.2).ok());
            self.live = true
        }
        self.music = m;
        if matches!(self.pop, Some(Pop::Sound | Pop::Music)) {
            self.pi = self.pi.min(self.rows().len().saturating_sub(1))
        }
    }
    /// Раз в секунду: громкость, заряд и список программ
    pub fn refresh(&mut self, st: Status, charge: Option<pad::Power>, tasks: Vec<Task>, lib: &[Entry]) {
        if self.touched.is_none_or(|t| t.elapsed().as_secs() >= 3) && !st.net.is_empty() {
            self.st = st
        }
        self.charge = charge;
        let ids = |v: &[Task]| v.iter().map(|t| t.h).collect::<Vec<_>>();
        if ids(&tasks) != ids(&self.tasks) {
            // порядок внизу не важен: сравниваем и сохраняем место на экране, если набор не изменился
            let (mut a, mut b) = (ids(&tasks), ids(&self.tasks));
            a.sort();
            b.sort();
            if a != b {
                self.set_tasks(tasks, lib);
                if let Some(Pop::End(h)) = self.pop {
                    if !a.contains(&h) {
                        self.pop = None
                    }
                }
                if self.now.is_none() && self.icons.contains(&Icon::End) {
                    self.icons.retain(|i| ![Icon::End, Icon::Shot, Icon::Film].contains(i));
                    self.ii = self.ii.min(self.icons.len() - 1)
                }
                self.deal();
                self.pi = self.pi.min(self.rows().len().saturating_sub(1))
            }
        }
        self.live = true
    }
    /// Продвигает движение. false — кадр не изменился.
    pub fn update(&mut self, g: &mut G, dt: f32) -> bool {
        self.t += dt;
        let mut m = std::mem::take(&mut self.live);
        while let Some(p) = self.load.as_ref().and_then(|l| l.take()) {
            if let Ok(b) = g.upload(&p.px, p.w, p.h) {
                self.pics.insert(p.key, Tex { b, pale: p.pale, full: p.full, at: self.t });
            }
            m = true
        }
        if let Some(i) = self.facts.as_ref().and_then(|r| r.try_recv().ok()) {
            self.info = i;
            self.facts = None;
            self.deal();
            self.shown = self.t;
            m = true
        }
        m |= self.pics.values().any(|p| self.t - p.at < 0.35) || self.t - self.shown < 0.6;
        self.alpha.to = self.open as u32 as f32;
        m |= self.alpha.step(dt, if self.open { 210. } else { 420. }, 1.);
        self.popped.to = self.pop.is_some() as u32 as f32;
        m |= self.popped.step(dt, 340., 0.9);
        m |= self.slide.step(dt, 260., 1.);
        m |= self.turn.step(dt, 210., 0.96);
        // огоньки и подсветка живут, пока меню открыто
        m |= self.cross() && (self.look != 4 && self.open || self.t - self.turned < 0.4);
        self.level.to = self.st.level.max(0) as f32 / 100.;
        m |= self.level.step(dt, 400., 1.);
        for s in &mut self.ring {
            m |= s.step(dt, 520., 0.86)
        }
        m
    }
    /// Рисует и отдаёт кадр окну. Возвращает true, когда панель полностью скрылась.
    pub fn frame(&mut self, g: &mut G) -> Result<bool> {
        let (w, h) = (self.mon.w as f32, (self.tall() * self.k).floor());
        let first = self.pic.is_none();
        if first {
            self.pic = Some(g.offscreen(w as u32, h as u32)?)
        }
        let s = self.pic.clone().unwrap();
        g.begin(&s, w, h, None);
        g.raw_scale(self.k);
        let dx = (w / self.k - W) / 2.;
        g.push(1., 0., 0., dx, 0., 1.);
        self.paint(g, dx);
        g.pop();
        g.end()?;
        let (px, pw, ph) = g.read(&s)?;
        unsafe { crate::toast::show(self.h, &px, pw as i32, ph as i32)? };
        if first {
            unsafe {
                let _ = ShowWindow(self.h, SW_SHOWNOACTIVATE);
                pad::home(self.h);
            }
        }
        Ok(!self.open && self.alpha.v < 0.01)
    }
    /// Убирает окно и освобождает память. Возвращает окно, которому нужно вернуть фокус.
    pub fn hide(&mut self) -> Option<isize> {
        self.pic = None;
        self.pics.clear();
        self.load = None;
        unsafe {
            let _ = ShowWindow(self.h, SW_HIDE);
        }
        self.give.then_some(self.back)
    }

    // ---------- рисование ----------
    fn pic(&mut self, key: &str, src: Src) -> Option<(Tex, f32)> {
        if let Some(t) = self.pics.get(key) {
            return Some((t.clone(), ease((self.t - t.at) / 0.25)));
        }
        if let Some(l) = &mut self.load {
            l.ask(key, src)
        }
        None
    }
    /// Значок программы или обложка игры в квадрате
    fn face(&mut self, g: &mut G, n: usize, b: R, rad: f32) {
        g.rect(b, rad, C(0x2a3142, 1.));
        let (key, src) = match self.entry(Some(n)).filter(|e| !e.art.as_os_str().is_empty()) {
            Some(e) => (format!("a{}", e.id), Src::File(e.art.clone(), 400)),
            None => {
                let p = self.tasks[n].path.clone();
                (format!("i{}", p.display()), Src::Icon(p))
            }
        };
        let art = key.starts_with('a');
        match self.pic(&key, src) {
            Some((t, a)) if art || t.full => g.image(&t.b, b, rad, a),
            Some((t, a)) => {
                if !t.pale {
                    g.rect(b, rad, C(0xf2f5fa, a))
                }
                g.contain(&t.b, b.grow(-b.w * 0.18), false, a);
            }
            None => g.glyph('\u{E7AC}', b.cx(), b.cy(), b.w * 0.4, WHITE.a(0.6)),
        }
    }
    fn focus(&mut self, b: R, rad: f32) {
        self.ring_at = Some((b, rad))
    }
    /// dx — запас по краям на широких экранах
    pub fn paint(&mut self, g: &mut G, dx: f32) {
        self.hits.clear();
        let a = self.alpha.v.clamp(0., 1.);
        if self.cross() {
            self.ring_at = None;
            return self.paint_cross(g, dx, a);
        }
        let all = r(-dx, 0., W + dx * 2., PH);
        let deck = self.look == 1;
        if deck {
            // «Консоль»: сплошная панель с тонкой линией
            g.grad(all, 0., (0., 0.), (0., 222.), &[(0., C(0x04060c, 0.)), (1., C(0x04060c, 0.6 * a))]);
            g.push(1., 0., 0., 0., 120. * (1. - a), a);
            g.rect(r(-dx, 222., W + dx * 2., PH + 200.), 0., C(0x2b2c30, 0.98));
            g.rect(r(74., 556., W - 148., 1.2), 0., WHITE.a(0.35));
        } else {
            g.grad(all, 0., (0., 0.), (0., PH), &[(0., C(0x04060c, 0.)), (0.42, C(0x04060c, 0.72 * a)), (1., C(0x04060c, 0.97 * a))]);
            g.push(1., 0., 0., 0., 120. * (1. - a), a);
        }
        let pop = self.popped.v.clamp(0., 1.);
        if pop < 0.99 {
            self.paint_cards(g, 1. - pop)
        }
        self.paint_icons(g);
        if self.pop.is_some() {
            self.paint_pop(g, pop)
        }
        if let Some((b, rad)) = self.ring_at.take() {
            let to = [b.x, b.y, b.w, b.h, rad];
            let start = self.ring[2].v < 1.;
            for (s, v) in self.ring.iter_mut().zip(to) {
                if start {
                    s.set(v)
                }
                if s.to != v {
                    s.to = v;
                    self.live = true
                }
            }
            let v = self.ring.map(|s| s.v);
            g.stroke(r(v[0], v[1], v[2].max(4.), v[3].max(4.)).grow(6.), v[4] + 6., 3.5, WHITE.a(0.96));
        }
        g.pop()
    }
    fn paint_cards(&mut self, g: &mut G, a: f32) {
        let (w, h, gap) = (396., 226., 20.);
        // выбранная карточка всегда видна целиком
        let max = (self.cards.len() as f32 * (w + gap) - gap - 1728.).max(0.);
        let want = ((self.ci as f32 - 1.) * (w + gap)).clamp(0., max);
        if self.pop.is_none() && self.slide.to != want {
            self.slide.to = want;
            self.live = true
        }
        let mut x = 96.;
        for (s, hot) in self.stats.clone() {
            let w = g.width(&s, 18., 600) + 32.;
            let q = r(x, 240., w, 38.);
            g.rect(q, 19., C(0x0b0f19, 0.72 * a));
            g.text(&s, q.cx(), q.cy(), 18., 600, if hot { C(0xff6a5c, a) } else { WHITE.a(0.9 * a) }, w, Al::M);
            x += w + 10.
        }
        let cards = std::mem::take(&mut self.cards);
        for (n, c) in cards.iter().enumerate() {
            let on = self.top && self.ci == n && self.pop.is_none();
            let k = ease((self.t - self.shown - 0.04 * n as f32) / 0.35);
            let b = r(96. + n as f32 * (w + gap) - self.slide.v, 296., w, h);
            if b.x > W + 100. || b.x + b.w < -100. {
                continue;
            }
            g.push(1., 0., 0., 0., 30. * (1. - k) + 20. * (1. - a), a * k);
            let rad = self.rad();
            g.rect(b, rad, if self.look == 1 { C(0x3a3c42, 1.) } else { DARK });
            let x = b.x + 24.;
            match c {
                Card::Now(t) | Card::App(t) => {
                    let task = self.tasks[*t].clone();
                    let e = self.entry(Some(*t)).cloned();
                    let hero = e.as_ref().filter(|e| !e.hero.as_os_str().is_empty()).map(|e| (e.id.clone(), e.hero.clone()));
                    if let Some((t, k)) = hero.and_then(|(id, p)| self.pic(&format!("h{id}"), Src::File(p, 900))) {
                        g.image(&t.b, b, rad, k)
                    }
                    g.grad(b, rad, (0., b.y), (0., b.y + b.h), &[(0., C(0x0a0e18, 0.25)), (1., C(0x0a0e18, 0.93))]);
                    self.face(g, *t, r(x, b.y + 24., 76., 76.), 14.);
                    let now = matches!(c, Card::Now(_));
                    let head = if self.asked.contains_key(&task.pid) {
                        "Закрывается…"
                    } else if now {
                        "Продолжить"
                    } else {
                        "Переключиться"
                    };
                    g.text(head, x, b.y + 130., 17., 600, DIM, w - 48., Al::L);
                    g.text(&task.title, x, b.y + 160., 24., 600, WHITE, w - 48., Al::L);
                    g.text(&spell(task.minutes), x, b.y + 192., 17., 450, DIM, w - 48., Al::L);
                }
                Card::Progress => {
                    let (n, all) = (self.info.done(), self.info.ach.len().max(1));
                    let best = self.info.ach.iter().filter(|a| a.done).map(|a| a.tier()).max().unwrap_or(0);
                    if n == 0 {
                        cup_left(g, x + 38., b.y + 62., 76., 0)
                    } else {
                        cup(g, x + 38., b.y + 62., 76., if n == all { 3 } else { best })
                    }
                    g.text("Достижения", x, b.y + 130., 17., 600, DIM, w - 48., Al::L);
                    g.text(&format!("{n} из {all}"), x, b.y + 160., 24., 600, WHITE, w - 48., Al::L);
                    let f = n as f32 / all as f32;
                    g.text(&format!("{:.0}%", f * 100.), b.x + w - 24., b.y + 160., 24., 600, WHITE, 100., Al::R);
                    let q = r(x, b.y + 190., w - 48., 8.);
                    g.rect(q, 4., WHITE.a(0.18));
                    g.rect(r(q.x, q.y, (q.w * f).max(8.), 8.), 4., WHITE)
                }
                Card::Next(ach) => {
                    let q = r(x, b.y + 24., 76., 76.);
                    g.rect(q, 14., C(0x2a3142, 1.));
                    let app = self.entry(self.now).map_or(0, |e| e.app);
                    let name = if ach.gray.is_empty() { ach.icon.clone() } else { ach.gray.clone() };
                    if let Some((t, k)) = self.pic(&format!("b{name}"), Src::Badge(app, name.clone())) {
                        g.image(&t.b, q, 14., k)
                    }
                    g.text("Следующее достижение", x, b.y + 130., 17., 600, DIM, w - 48., Al::L);
                    g.text(&ach.name, x, b.y + 160., 24., 600, WHITE, w - 48., Al::L);
                    let s = ach.rarity.map_or(String::new(), |v| format!("есть у {v:.0}% игроков"));
                    g.text(&s, x, b.y + 192., 17., 450, DIM, w - 48., Al::L);
                }
            }
            g.stroke(b.grow(-0.75), rad, 1.5, WHITE.a(0.14));
            g.pop();
            self.hits.push((b, Do::None, (0, n)));
            if on {
                self.focus(b, rad)
            }
        }
        self.cards = cards
    }
    fn named(&self, i: Icon) -> (char, &'static str) {
        let (ch, name) = match i {
                Icon::Home => ('\u{E80F}', "Orbit"),
                Icon::Switch => ('\u{E7C4}', "Переключиться"),
                Icon::Sound => (if self.st.mute { '\u{E74F}' } else { '\u{E767}' }, "Звук"),
                Icon::Pad => ('\u{E7FC}', "Геймпад"),
                Icon::Stats => ('\u{E9D9}', "Показатели"),
                Icon::Guide => ('\u{E736}', "Гайд на втором экране"),
                Icon::Music => ('\u{E8D6}', "Музыка"),
                Icon::Shot => ('\u{E722}', "Снимок экрана"),
                Icon::Film => ('\u{E714}', "Сохранить последние 30 секунд"),
                Icon::Desktop => ('\u{E7F4}', "Рабочий стол"),
                Icon::End => ('\u{E711}', "Закрыть игру"),
                Icon::Power => ('\u{E7E8}', "Питание"),
            };
            let game = self.now.is_some_and(|n| self.tasks[n].game);
            let name = if i == Icon::End && !game { "Закрыть программу" } else { name };
            (ch, name)
    }
    /// Скругление карточек в этом виде
    fn rad(&self) -> f32 {
        [28., 5., 18.][self.look.min(2)]
    }
    fn pop_title(&self) -> String {
        match &self.pop {
            Some(Pop::Switch) => "Запущено сейчас".to_string(),
            Some(Pop::Sound) => "Звук".into(),
            Some(Pop::Pad) => "Геймпад".into(),
            Some(Pop::Stats) => "Показатели".into(),
            Some(Pop::Music) => "Музыка".into(),
            Some(Pop::Guide) => "Гайд на втором экране".into(),
            Some(Pop::Power) => "Питание".into(),
            Some(Pop::End(h)) => format!("Закрыть «{}»?", self.tasks.iter().find(|t| t.h == *h).map_or("", |t| &t.title)),
            None => String::new(),
        }
    }
    /// Содержимое строки: значок, подписи и переключатель или ползунок справа
    fn row(&mut self, g: &mut G, n: usize, q: Row, c: R, ink: C, dim: C) {
            let ic = r(c.x + 14., c.cy() - 24., 48., 48.);
            match q.task {
                Some(t) => self.face(g, t, ic, 11.),
                None if self.pop == Some(Pop::Music) && n == 0 && self.song.is_some() => g.image(self.song.as_ref().unwrap(), ic.grow(4.), 8., 1.),
                None => g.glyph(q.icon, ic.cx(), ic.cy(), 24., ink),
            }
            let (x, tw) = (c.x + 80., match q.side {
                Side::None => c.w - 100.,
                Side::Voice(_) => 150.,
                Side::Text(ref s) => c.w - 130. - g.width(s, 20., 600),
                _ => c.w - 210.,
            });
            if q.sub.is_empty() {
                g.text(&q.title, x, c.cy(), 21., 600, ink, tw, Al::L);
            } else {
                g.text(&q.title, x, c.cy() - 12., 21., 600, ink, tw, Al::L);
                g.text(&q.sub, x, c.cy() + 15., 16.5, 450, dim, tw + 60., Al::L);
            }
            let rx = c.x + c.w - 20.;
            match q.side {
                Side::Text(s) => {
                    g.text(&s, rx, c.cy(), 20., 600, dim, 180., Al::R);
                }
                Side::Switch(v) => {
                    let t = r(rx - 66., c.cy() - 19., 66., 38.);
                    g.rect(t, 19., if v { C(0x2f7bff, 1.) } else { ink.a(0.2) });
                    g.dot(if v { t.x + 47. } else { t.x + 19. }, t.cy(), 15., ink)
                }
                Side::Voice(v) => {
                    let t = r(rx - 330., c.cy() - 4., 250., 8.);
                    g.rect(t, 4., ink.a(0.2));
                    g.rect(r(t.x, t.y, (t.w * v).max(8.), 8.), 4., C(0x7fb2ff, 1.));
                    g.dot(t.x + t.w * v, t.cy(), 11., ink);
                    g.text(&format!("{:.0}%", v * 100.), rx, c.cy(), 20., 600, ink, 80., Al::R);
                }
                Side::Level => {
                    let t = r(rx - 330., c.cy() - 5., 250., 10.);
                    g.rect(t, 5., ink.a(0.2));
                    g.rect(r(t.x, t.y, (t.w * self.level.v).max(10.), 10.), 5., ink);
                    g.dot(t.x + t.w * self.level.v, t.cy(), 13., ink);
                    let s = if self.st.level < 0 { "—".into() } else { format!("{}%", self.st.level) };
                    g.text(&s, rx, c.cy(), 20., 600, ink, 80., Al::R);
                }
                Side::None => {}
            }
    }
    fn paint_icons(&mut self, g: &mut G) {
        let (s, step) = (68., 100.);
        let y = 602.;
        let mut x = W / 2. - (self.icons.len() as f32 * step - (step - s)) / 2.;
        if self.look == 0 {
            // в «Карточках» кнопки лежат на стеклянной полке, как в меню Orbit
            let b = r(x - 22., y - 14., self.icons.len() as f32 * step - (step - s) + 44., s + 28.);
            g.rect(b, 34., C(0x1b2233, 0.8));
            g.stroke(b.grow(-0.75), 34., 1.5, WHITE.a(0.18))
        }
        for (n, i) in self.icons.clone().into_iter().enumerate() {
            let (ch, name) = self.named(i);
            let b = r(x, y, s, s);
            let on = !self.top && self.ii == n;
            if self.look == 1 {
                g.rect(b, s / 2., C(0x47494f, 1.));
                g.glyph(ch, b.cx(), b.cy(), 27., if on { C(0x00c3e3, 1.) } else { WHITE })
            } else {
                g.rect(b, s / 2., if on { WHITE } else { WHITE.a(0.13) });
                g.glyph(ch, b.cx(), b.cy(), 27., if on { C(0x0d1119, 1.) } else { WHITE })
            }
            if on && self.pop.is_none() {
                g.text(name, b.cx(), if self.look == 1 { 580. } else { y - 34. }, 22., 600, if self.look == 1 { C(0x00c3e3, 1.) } else { WHITE }, 420., Al::M);
                self.focus(b, s / 2.)
            }
            self.hits.push((b, Do::None, (1, n)));
            x += step
        }
        let mut x = 1824.;
        x -= g.text(&crate::ui::clock(), x, y + s / 2., 28., 600, WHITE, 160., Al::R) + 30.;
        if let Some(p) = self.charge {
            x -= battery(g, x, y + s / 2., p) + 30.;
        }
        let _ = x;
        let hint = match (self.pop.is_some(), self.now.is_some()) {
            (true, _) => (vec!["B"], "Назад"),
            (_, true) => (vec!["X"], "Снимок экрана"),
            _ => (vec!["B"], "Закрыть панель"),
        };
        caps::line(g, caps::now(), &[hint], (96., y + s / 2.), Al::L, 0.86, WHITE.a(0.6), false);
    }
    fn paint_pop(&mut self, g: &mut G, a: f32) {
        let rows = self.rows();
        let (w, rh, top) = (620., 78., 70.);
        let view = rows.len().clamp(1, 5) as f32 * rh;
        let hint = matches!(self.pop, Some(Pop::Switch | Pop::Guide));
        let h = top + view + if hint { 52. } else { 16. };
        let (s, step) = (68., 100.);
        let x0 = W / 2. - (self.icons.len() as f32 * step - (step - s)) / 2.;
        let cx = if self.top { W / 2. } else { x0 + self.ii as f32 * step + s / 2. };
        let b = r((cx - w / 2.).clamp(96., 1824. - w), 566. - h, w, h);
        g.push(0.96 + 0.04 * a, cx, 566., 0., 14. * (1. - a), a);
        let rad = self.rad() * 1.2;
        g.shadow(b.dy(12.), rad, 40., C(0, 0.55));
        g.rect(b, rad, if self.look == 1 { C(0x3a3c42, 1.) } else { C(0x1b2131, 0.985) });
        g.stroke(b.grow(-0.75), rad, 1.5, WHITE.a(0.13));
        let title = self.pop_title();
        g.text(&title, b.x + 28., b.y + 38., 24., 650, WHITE, w - 56., Al::L);
        if rows.is_empty() {
            g.text("Других программ нет", b.x + 28., b.y + top + rh / 2., 20., 450, DIM, w - 56., Al::L);
        }
        let want = ((self.pi as f32 - 2.) * rh).clamp(0., (rows.len() as f32 * rh - view).max(0.));
        if self.slide.to != want {
            self.slide.to = want;
            self.live = true
        }
        g.clip(r(b.x, b.y + top - 8., b.w, view + 16.));
        for (n, q) in rows.into_iter().enumerate() {
            let c = r(b.x + 16., b.y + top + n as f32 * rh - self.slide.v + 3., w - 32., rh - 6.);
            if c.y > b.y + b.h || c.y + c.h < b.y {
                continue;
            }
            let on = self.pi == n;
            if on {
                let q = self.rad() * 0.7;
                g.rect(c, q, WHITE.a(0.1));
                self.focus(c.grow(-4.), (q - 3.).max(2.))
            }
            self.row(g, n, q, c, WHITE, DIM);
            self.hits.push((c, Do::None, (2, n)))
        }
        g.unclip();
        if hint {
            let v = if self.pop == Some(Pop::Guide) {
                vec![(vec!["LT", "RT"], "Листать"), (vec!["LB", "RB"], "Ссылки"), (vec!["X"], "Открыть"), (vec!["Y"], "Назад")]
            } else {
                vec![(vec!["A"], "Перейти"), (vec!["Y"], "Закрыть программу")]
            };
            caps::line(g, caps::now(), &v, (b.x + 28., b.y + b.h - 27.), Al::L, 0.72, WHITE.a(0.7), false);
        }
        g.pop()
    }
}
/// Батарейка с подписью, прижатая вправо. Возвращает занятую ширину.
pub fn battery(g: &mut G, right: f32, y: f32, p: pad::Power) -> f32 {
    let c = if p.low() { C(0xff5a4d, 1.) } else { WHITE };
    let tw = if p.rough { 0. } else { g.text(&p.text(), right, y, 19., 600, c, 120., Al::R) + 10. };
    let b = r(right - tw - 40., y - 10., 36., 20.);
    g.stroke(b, 6., 2., c.a(0.9));
    g.rect(r(b.x + b.w + 2., y - 4., 3., 8.), 1.5, c.a(0.9));
    let q = b.grow(-4.);
    g.rect(r(q.x, q.y, (q.w * p.pct as f32 / 100.).max(3.), q.h), 2.5, if p.charging { C(0x4cd964, 1.) } else { c });
    g.glyph('\u{E7FC}', b.x - 22., y, 22., c);
    tw + 76.
}
#[cfg(test)]
mod tests {
    use super::*;
    fn panel() -> Panel {
        let lib = [Entry { name: "Игра".into(), game: true, id: "g".into(), ..Default::default() }];
        let t = |h, pid, entry: Option<usize>| Task { h, pid, title: format!("окно {h}"), entry, game: entry.is_some(), ..Default::default() };
        let mut p = Panel::default();
        p.fill(10, vec![t(10, 1, Some(0)), t(20, 2, None), t(30, 3, None)], &lib, Status { level: 50, ..Default::default() }, None, true);
        p
    }
    fn act(p: &mut Panel, hit: u16) -> Vec<Do> {
        p.button(hit).into_iter().filter(|d| !matches!(d, Do::Sound(_))).collect()
    }
    const DOWN: u16 = 2;
    const RIGHT: u16 = 8;
    #[test]
    fn resume_switch_and_close() {
        // первое нажатие сразу возвращает в игру, круг тоже
        assert_eq!(act(&mut panel(), pad::A), [Do::Resume]);
        assert_eq!(act(&mut panel(), pad::B), [Do::Resume]);
        // карточка соседней программы
        let mut p = panel();
        act(&mut p, RIGHT);
        assert_eq!(act(&mut p, pad::A), [Do::Go(20)]);
        // переключатель начинает с другой программы, а не с текущей
        let mut p = panel();
        act(&mut p, DOWN);
        act(&mut p, RIGHT);
        assert_eq!(act(&mut p, pad::A), []);
        assert_eq!(p.pop, Some(Pop::Switch));
        assert_eq!(act(&mut p, pad::A), [Do::Go(20)]);
        // закрытие спрашивает, и по умолчанию выбрана отмена
        let mut p = panel();
        act(&mut p, pad::Y);
        assert_eq!(p.pop, Some(Pop::End(10)));
        assert_eq!(act(&mut p, pad::A), [Do::None]);
        assert_eq!(p.pop, None);
        act(&mut p, pad::Y);
        act(&mut p, DOWN);
        assert_eq!(act(&mut p, pad::A), [Do::End(10, false)]);
        // принудительно — только если программа не закрылась сама за 5 секунд
        act(&mut p, pad::Y);
        act(&mut p, DOWN);
        assert_eq!(act(&mut p, pad::A), [Do::End(10, false)]);
        p.asked.insert(1, Instant::now() - std::time::Duration::from_secs(6));
        act(&mut p, pad::Y);
        act(&mut p, DOWN);
        assert_eq!(act(&mut p, pad::A), [Do::End(10, true)]);
        // квадрат снимает экран, когда панель открыта поверх программы
        assert_eq!(act(&mut p, pad::X), [Do::Shot]);
        // игра закрылась: карточка и кнопка закрытия исчезают
        let left = p.tasks[1..].to_vec();
        p.refresh(Status::default(), None, left, &[]);
        assert!(p.now.is_none() && !p.icons.contains(&Icon::End) && !p.icons.contains(&Icon::Shot) && p.cards.len() == 2);
    }
    #[test]
    fn volume() {
        let mut p = panel();
        for k in [DOWN, RIGHT, RIGHT, pad::A] {
            act(&mut p, k);
        }
        assert_eq!(act(&mut p, RIGHT), [Do::Level(54)]);
        assert_eq!(act(&mut p, 4), [Do::Level(50)]);
        act(&mut p, DOWN);
        assert_eq!(act(&mut p, pad::A), [Do::Mute]);
        // круг закрывает сначала вложенное окно, потом панель
        assert_eq!(act(&mut p, pad::B), []);
        assert_eq!(act(&mut p, pad::B), [Do::Resume]);
    }
}
