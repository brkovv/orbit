//! Интерфейс Orbit: состояние, навигация и отрисовка.
use crate::{advice, boot, caps::{self, KEYS, PADS}, catalog::*, clip::{self, Clip}, gfx::*, intro, load::*, output::Outputs, services, shot, skin, stats, steam::*, system::*, toast::*};
pub mod case;
pub mod metro;
pub mod ps2;
mod dress;
mod market;
mod themed;
pub mod xmb;
mod year;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    rc::Rc,
};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sheet {
    Quick,
    System,
    Look,
    Startup,
    Apps,
    Power,
    Search,
    Library,
    ShellAsk,
    Running,
    Task(isize),
    Strict,
    StrictAsk,
    More(usize),
    /// Что открыть об этой игре на втором экране
    Guides(usize),
    Shot(usize),
    Backdrop,
    Cups,
    Gallery(Pick),
    /// Подсказки кнопок
    Keys,
    /// Экран и звук
    Output,
    /// Оставить новый экран или вернуть прежний
    Keep,
    Profile(usize),
    /// Какие программы не приостанавливать с этой игрой
    GameApps(usize),
    Stats,
    /// Папки игры
    Shelves(usize),
    /// Настройки графики под нужный FPS
    Advice(usize),
    /// Предложение продолжить последнюю игру
    Resume(usize),
    /// Удалить снимок?
    ShotAsk(usize),
    /// Снимки, показатели, кнопка PS
    Extra,
    /// Программы с правами администратора без вопроса
    Admin,
    /// Что качает Steam; одна загрузка; куда ставить игру
    Loads,
    Load(u32),
    Put(usize),
    /// Поставить игру, которой нет в списке покупок
    Get(u32),
    /// Магазин Steam и страница игры в нём
    Shop,
    Ware(u32),
    /// Магазин и игры Epic
    Epic,
    /// Музыка и подключение Spotify
    Music,
    Spotify,
    /// Вид уведомлений
    Toasts,
    /// Что показывать на остальных мониторах
    Sides,
    /// Место на диске и удаление одной игры
    Disk,
    Drop(usize),
    /// Кнопки геймпада вместо клавиш в одной игре
    Binds(usize),
    Update,
    /// Эмуляторы и RetroAchievements
    Emus,
}
/// Для чего выбирают картинку
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    /// Общий задний фон
    Wall,
    /// Фон одной игры
    Game(usize),
    Cup(usize),
}
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    None,
    /// Гайд об игре на втором экране; None — убрать
    Guide(usize, Option<usize>),
    Tab(usize),
    Card(usize),
    Game(usize),
    Launch(usize),
    Star(usize),
    Open(Sheet),
    Back,
    Pref(&'static str),
    Level,
    /// Щелчок по шкале: начало и ширина шкалы
    LevelAt(i32, i32),
    Mute,
    /// Папка с играми для эмуляторов: добавить, убрать
    Roms,
    RomsOff(String),
    /// Вставить имя (false) или ключ RetroAchievements
    Paste(bool),
    /// Пауза, следующая, предыдущая
    Song(usize),
    /// Включить плейлист по номеру
    Tune(usize),
    /// Поиск музыки
    Tunes,
    /// Поставить игру Steam в выбранную папку; через окно самого Steam
    SetUp(usize, usize),
    PutSteam(usize),
    /// Отдать установку самому Steam
    Fetch(u32),
    /// Отменить установку
    Undo(u32),
    /// Приостановить загрузки или продолжить
    Flow(bool),
    /// Библиотека сразу на папке «Не установлены»
    Absent,
    /// Магазин: полка, поиск, игра, снимок, страница Steam, перечитать покупки
    Rack(usize),
    Seek,
    Ware(u32),
    Peek(usize),
    Buy(u32),
    Paid,
    /// Страница сайта Epic по номеру; установка через окно лаунчера: какую игру искать
    EpicSite(usize),
    EpicPut(Option<usize>),
    /// Разрешить программе права администратора или забрать
    Admin(usize),
    /// Адрес возврата, Client ID, вход и выход из Spotify
    SpotCopy,
    SpotPaste,
    SpotIn,
    SpotOut,
    ToastTest,
    Awake(String),
    Boot(usize),
    BootClean,
    BootRestore,
    Shell,
    ShellDo(bool),
    Autorun,
    Strict,
    /// Включить строгий режим; true — оставить VPN и прокси
    StrictDo(bool),
    StrictApply,
    Vpn,
    Lean,
    Allow(usize),
    Intro,
    Go(isize),
    End(isize),
    /// Страница игры сразу с нужным разделом
    GameAt(usize, usize),
    Desktop,
    Quit,
    /// Закрыть меню, но остаться в фоне
    Quiet,
    Power(usize),
    Refresh,
    Add,
    Swap(usize),
    WallReset(usize),
    /// Картинка из списка по номеру
    Take(usize),
    /// Выбор файла в окне Windows
    Browse(Pick),
    CupsReset,
    Random,
    Link(&'static str),
    Key(usize),
    Erase,
    Lang,
    Pick(usize),
    Filter(usize),
    Badge(usize),
    Row(usize),
    Screen(usize),
    Speaker(usize),
    AllScreens,
    Tv,
    Keep(bool),
    Prof(usize, &'static str),
    ProfAwake(usize, String),
    ProfReset(usize),
    StatTab(usize),
    Stat(usize),
    /// Соседняя папка библиотеки
    Shelf(i32),
    ShelfAt(usize),
    /// Положить игру в папку или убрать
    Put(usize, u8),
    DelShot(usize),
    /// Удалить игру через Steam
    Drop(usize),
    Web(String),
    /// Клавиша для кнопки геймпада
    Bind(usize, u16),
    /// Поставить обновление; true — вернуть прошлую версию
    Update(bool),
    UpdateDir,
    YearSave,
    /// Что показывать на мониторе
    Side(usize),
    /// Перенести окно на другой монитор
    Shift(isize),
    /// Раздел и пункт в виде PlayStation 3
    Cat(usize),
    Item(usize),
    /// Страница, ряд карточек и место в видах Xbox 360 и PlayStation 2
    Page(usize),
    Deck(usize),
    Spot(usize),
    /// 0 пауза или продолжить, 1 следующая, 2 предыдущая
    Music(usize),
    /// Страница достижений сразу с нужным разделом
    StatOpen(usize),
}
/// Действия, которые выполняет главное окно
pub enum Cmd {
    Music(usize),
    Spot(crate::spotify::Job),
    Depot(crate::depot::Job),
    Shop(crate::shop::Job),
    /// Открыть сайт магазина внутри Orbit: название и адрес
    Site(String, String),
    /// Открыть библиотеку лаунчера Epic
    Epic,
    Launch(usize),
    /// Больше не ждать запуска
    Unwait,
    /// Поставить игру через Steam
    Install(u32),
    Desktop,
    Quit,
    /// Закрыть меню, но остаться в фоне
    Quiet,
    Power(usize),
    Reload,
    Add,
    /// Выбрать папку с играми для эмуляторов
    Roms,
    Browse(Pick),
    Link(&'static str),
    /// Адрес, который открывает Windows
    Web(String),
    Year,
    Update(bool),
    Toast,
    /// Перейти в запущенную программу
    Go(isize),
    /// Закрыть программу; true — принудительно
    End(isize, bool),
    /// Музыка заставки
    Intro,
    Hush,
    Level(i32),
    Sound(usize),
    Elevated(windows::Win32::Foundation::HANDLE),
    /// Сделать монитор главным
    Screen(String),
    AllScreens,
    Speaker(String),
    /// Перейти на телевизор или обратно
    Tv(bool),
    /// Оставить новый экран или вернуть прежний
    Keep(bool),
}
/// Ответы из интернета об играх эмуляторов
enum Emu {
    Ach(String),
    Art(String, PathBuf),
    Check(Result<u64, &'static str>),
}
/// Плитка на странице достижений
enum Cell {
    Game(stats::Game),
    Ach(stats::Item),
    Play(String, i64, Option<usize>),
}
#[derive(Clone, Copy, PartialEq)]
enum Zone {
    Top,
    Rail,
    Panel,
    Dock,
}
enum Kind {
    Nav,
    Val(String),
    Switch(bool),
    Slide,
    /// Строка с картинкой кубка
    Cup(usize),
}
struct Row {
    icon: char,
    title: String,
    sub: String,
    kind: Kind,
    act: Act,
}
fn row(icon: char, title: &str, sub: impl Into<String>, kind: Kind, act: Act) -> Row {
    Row {
        icon,
        title: title.into(),
        sub: sub.into(),
        kind,
        act,
    }
}
#[derive(Clone)]
struct Tex {
    b: ID2D1Bitmap1,
    hue: u32,
    full: bool,
    pale: bool,
    at: f32,
}
struct WallPic {
    key: String,
    img: Option<ID2D1Bitmap1>,
    blur: Option<ID2D1Bitmap1>,
    hue: u32,
    at: f32,
}
#[derive(Clone, Copy)]
struct Pal {
    fg: C,
    dim: C,
    glass: C,
    edge: C,
    sheet: C,
    cell: C,
    hot: C,
    light: bool,
}
const NIGHT: Pal = Pal {
    fg: C(0xffffff, 1.),
    dim: C(0xd3dae6, 0.86),
    glass: C(0x10151f, 0.58),
    edge: C(0xffffff, 0.34),
    sheet: C(0x141922, 0.80),
    cell: C(0xffffff, 0.075),
    hot: C(0xffffff, 1.),
    light: false,
};
/// Вид PlayStation 5: тёмные плоские поверхности без стеклянных бликов
const THREE: Pal = Pal {
    fg: C(0xffffff, 1.),
    dim: C(0xffffff, 0.74),
    glass: C(0x0d1c30, 0.55),
    edge: C(0xffffff, 0.26),
    sheet: C(0x0c131f, 0.9),
    cell: C(0xffffff, 0.045),
    hot: C(0xffffff, 1.),
    light: false,
};
const XBOX: Pal = Pal { sheet: C(0x101410, 0.96), glass: C(0x101410, 0.72), edge: C(0xffffff, 0.16), cell: C(0xffffff, 0.07), ..THREE };
/// Строки белого списка настроек: обычная и выбранная
const PAPER: Pal = Pal { fg: C(0x1b1e1f, 1.), dim: C(0x1b1e1f, 0.62), cell: C(0, 0.), ..THREE };
const GREEN: Pal = Pal { dim: C(0xffffff, 0.85), cell: C(0, 0.), ..THREE };
const TWO: Pal = Pal { fg: C(0xdcdee2, 1.), dim: C(0xa3a7b4, 1.), sheet: C(0x110d20, 0.95), glass: C(0x14102a, 0.7), edge: C(0x9f95d8, 0.3), cell: C(0xb8b0ff, 0.06), hot: C(0x8fdcff, 1.), ..THREE };
const AQUA: Pal = Pal { fg: C(0x8fdcff, 1.), dim: C(0xb9dcee, 0.9), cell: C(0, 0.), ..THREE };
const FIVE: Pal = Pal {
    fg: C(0xffffff, 1.),
    dim: C(0xffffff, 0.68),
    glass: C(0x171c28, 0.66),
    edge: C(0xffffff, 0.13),
    sheet: C(0x141822, 0.95),
    cell: C(0xffffff, 0.06),
    hot: C(0xffffff, 1.),
    light: false,
};
const DAY: Pal = Pal {
    fg: C(0x141a26, 1.),
    dim: C(0x3f4a5e, 0.95),
    glass: C(0xf7f9fd, 0.80),
    edge: C(0xffffff, 0.95),
    sheet: C(0xf4f6fb, 0.88),
    cell: C(0x1b2a45, 0.07),
    hot: C(0x141a26, 1.),
    light: true,
};
pub const THEMES: [&str; 2] = ["Тёмная", "Светлая"];
/// Имена картинок в папке «Кубки» рядом с программой
pub const CUPS: [&str; 5] = ["Бронза", "Серебро", "Золото", "Платина", "Не получено"];
const COLS: usize = 5;
const STATS: [&str; 5] = ["Игры", "Самые редкие", "Почти получено", "Неделя", "Год"];
pub const LAYOUTS: [&str; 6] = ["Карточки", "Консоль", "PlayStation 5", "PlayStation 3", "Xbox 360", "PlayStation 2"];
const TABS: [&str; 3] = ["Игры", "Программы", "Избранное"];
const EN: &str = "1234567890qwertyuiopasdfghjkl-zxcvbnm.,_'&!?+:/#() ";
const RU: &str = "1234567890йцукенгшщзхъфывапролджэячсмитьбюё.,-!?:& ";

/// Место, на которое можно нажать, и форма подсветки под курсором (радиус 0 — не подсвечивать)
#[derive(Clone)]
struct Hit {
    b: R,
    act: Act,
    show: R,
    rad: f32,
    view: Option<R>,
}
type Tip = (String, Result<advice::Facts, ()>);
pub struct Ui {
    pub p: Prefs,
    pub lib: Vec<Entry>,
    pub cmds: Vec<Cmd>,
    pub st: Status,
    /// Запущенные сейчас игры и программы
    pub run: Vec<Task>,
    pub power: Option<crate::pad::Power>,
    asked: HashMap<isize, f32>,
    pub ps: bool,
    pub pad: bool,
    pub preview: bool,
    steam: Option<Steam>,
    ids: Vec<usize>,
    tab: usize,
    pos: usize,
    zone: Zone,
    ti: usize,
    pi: usize,
    di: usize,
    game: Option<usize>,
    gz: usize,
    gi: usize,
    filter: usize,
    sel: usize,
    stack: Vec<(Sheet, usize)>,
    closing: Option<Sheet>,
    boot: Vec<boot::Item>,
    shell_on: bool,
    auto_on: bool,
    apps: Vec<Group>,
    svc: Vec<services::Item>,
    query: String,
    /// Поиск открыт для музыки, а не для игр
    tune: bool,
    /// Поиск открыт для магазина Steam
    seek: bool,
    pub shop: crate::shop::State,
    rack: usize,
    racked: Spring,
    peek: usize,
    pub spot: crate::spotify::State,
    /// Чем занят Steam по просьбе Orbit; папки для игр и свободное место
    pub depot: crate::depot::State,
    places: Vec<(PathBuf, u64)>,
    /// Программы, которые просят права администратора; None — ещё ищем
    progs: Option<Vec<crate::trust::Prog>>,
    progs_rx: Option<std::sync::mpsc::Receiver<Vec<crate::trust::Prog>>>,
    /// Кому сейчас меняют разрешение
    prog_ask: Option<(std::path::PathBuf, bool)>,
    client: String,
    ki: usize,
    picking: bool,
    ru: bool,
    t: f32,
    since: f32,
    moved: f32,
    /// Когда последний раз трогали геймпад, клавиши или мышь, и часы живого фона
    stirred: f32,
    drift: f32,
    scroll: Spring,
    page: Spring,
    sheet: Spring,
    gscroll: Spring,
    lscroll: Spring,
    thumb: Spring,
    ring: [Spring; 5],
    ring_at: Option<(R, f32)>,
    ring_layer: u32,
    ring_t: f32,
    ring_id: (u32, usize, usize, usize),
    press: Spring,
    switches: HashMap<String, Spring>,
    level: Spring,
    last_game: usize,
    pics: HashMap<String, Tex>,
    load: Loader,
    info: HashMap<u32, Rc<Info>>,
    walls: Vec<WallPic>,
    hits: Vec<Hit>,
    /// Где курсор мыши; None — управляют с геймпада или клавиатуры
    x: xmb::Cross,
    m: metro::Metro,
    w: ps2::Two,
    /// Нарисованные коробки дисков: номер игры и крупная ли
    boxes: HashMap<(usize, bool), case::Paper>,
    /// Цвета строки списка: 0 обычные, 1 тёмным по белому, 2 белым по зелёному, 3 голубым
    ink: u8,
    /// Минут в играх сегодня и за неделю
    span: (i64, i64),
    /// Ждём ответа Windows о правах и первое число от датчика
    heat_ask: bool,
    heat_at: Option<f32>,
    pub music: crate::media::Now,
    /// Обложка песни и номер, под которым она загружена
    song: Option<(ID2D1Bitmap1, f32)>,
    song_turn: u32,
    /// Включённые мониторы
    mons: Vec<crate::multi::Mon>,
    pub mouse: Option<(f32, f32)>,
    /// Подсветка под курсором: последняя запись — нынешняя, остальные гаснут
    hover: Vec<(Hit, f32)>,
    /// Видимая часть списка: за её краями ничего не нажимается
    view: Option<R>,
    /// Положение ленты папок, список игр каждой и место, на котором её оставили
    swipe: Spring,
    racks: Vec<Vec<usize>>,
    spots: [(usize, f32); 6],
    stabs: Spring,
    /// Картинки, найденные на компьютере
    photos: Vec<PathBuf>,
    cups: [Option<PathBuf>; 5],
    fresh_cups: bool,
    /// Меняется вместе со своим фоном, чтобы старая картинка не вернулась
    own_n: usize,
    click_x: f32,
    note: (String, f32),
    launch: Option<(usize, f32)>,
    /// Команда на запуск уже ушла, ждём окно игры
    sent: bool,
    pub wait: &'static str,
    /// Открытая папка библиотеки и игры в ней
    shelf: usize,
    lids: Vec<usize>,
    pub loads: Vec<Loading>,
    /// Последний кадр: чей и где лежит; показан ли уже
    last: Option<(usize, PathBuf)>,
    offer: bool,
    rig: advice::Rig,
    /// Сведения для советов: None — ещё загружаются, Err — нет связи
    /// Сколько минут в среднем играют: номер в Steam
    spans: HashMap<u32, Option<u32>>,
    /// RetroAchievements: имя и ключ, подошли ли они, когда спрашивали об игре
    ra: crate::emu::Account,
    ra_ok: Option<bool>,
    retro: HashMap<String, f32>,
    emu_ch: (std::sync::mpsc::Sender<Emu>, std::sync::mpsc::Receiver<Emu>),
    spans_ch: (std::sync::mpsc::Sender<(u32, Option<u32>)>, std::sync::mpsc::Receiver<(u32, Option<u32>)>),
    room: Option<crate::disk::Room>,
    room_rx: Option<std::sync::mpsc::Receiver<crate::disk::Room>>,
    /// Версии: ждёт установки и прошлая
    vers: (Option<String>, Option<String>),
    /// Игра, проверенная на античит, и есть ли он
    banned: (String, bool),
    /// Движется только фон: можно рисовать реже
    pub soft: bool,
    /// Рисовать без фона
    bare: bool,
    tips: HashMap<String, Option<Result<advice::Facts, ()>>>,
    tips_ch: (std::sync::mpsc::Sender<Tip>, std::sync::mpsc::Receiver<Tip>),
    /// Средний FPS, который намерил Orbit: значение, ширина, высота
    pub fps: HashMap<String, (u32, u32, u32)>,
    live: bool,
    /// Заставка: вид, начало, длительность, пропущена ли
    show: (usize, f32, f32, bool),
    pub out: Outputs,
    /// Когда экран переключён и ждёт подтверждения
    keep: Option<std::time::Instant>,
    clip: Option<Clip>,
    /// Ролик этой игры уже показан, пока она выбрана
    clip_was: u32,
    pub log: stats::Log,
    sum: Option<Rc<stats::Sum>>,
    sum_rx: Option<std::sync::mpsc::Receiver<stats::Sum>>,
    stab: usize,
}
/// Номер дня по местному времени
pub fn day(t: i64) -> i64 {
    (t + tz()).div_euclid(86400)
}
fn span(m: i64) -> String {
    match (m / 60, m % 60) {
        (0, m) => format!("{m} мин"),
        (h, 0) => format!("{h} ч"),
        (h, m) => format!("{h} ч {m} мин"),
    }
}

pub fn plural(n: i64, f: [&str; 3]) -> String {
    let (a, b) = (n % 10, n % 100);
    let k = if a == 1 && b != 11 {
        0
    } else if (2..5).contains(&a) && !(12..15).contains(&b) {
        1
    } else {
        2
    };
    format!("{n} {}", f[k])
}
fn tz() -> i64 {
    use windows::Win32::System::SystemInformation::*;
    unsafe {
        let (a, b) = (GetLocalTime(), GetSystemTime());
        let s = |t: windows::Win32::Foundation::SYSTEMTIME| t.wHour as i64 * 60 + t.wMinute as i64;
        let mut d = s(a) - s(b);
        if a.wDay != b.wDay {
            d += if d < 0 { 1440 } else { -1440 };
        }
        d * 60
    }
}
pub fn civil(t: i64) -> (i64, usize, i64) {
    let z = (t + tz()).div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m as usize, d)
}
/// Сегодня: «27/12»
pub fn today() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{}/{}", t.wDay, t.wMonth)
}
fn month() -> usize {
    unsafe { windows::Win32::System::SystemInformation::GetLocalTime().wMonth as usize - 1 }
}
/// «воскресенье, 27 декабря»
pub fn long_day() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let d = ["воскресенье", "понедельник", "вторник", "среда", "четверг", "пятница", "суббота"][t.wDayOfWeek as usize % 7];
    format!("{d}, {} {}", t.wDay, MONTHS[(t.wMonth as usize).clamp(1, 12) - 1])
}
/// Дата по номеру дня
fn date_of(d: i64) -> String {
    let (_, m, d) = civil(d * 86400 + 43200 - tz());
    format!("{d} {}", MONTHS[m.clamp(1, 12) - 1])
}
/// Начало года в секундах
pub fn day_start(year: i64) -> i64 {
    let mut d = (year - 1970) * 365 + (year - 1969) / 4;
    while civil(d * 86400 - tz()).0 < year {
        d += 1
    }
    while civil((d - 1) * 86400 - tz()).0 >= year {
        d -= 1
    }
    d * 86400 - tz()
}
/// «7 января» по номеру дня
pub fn day_name(d: i64) -> String {
    let (_, m, n) = civil(d * 86400 - tz() + 43200);
    format!("{n} {}", MONTHS[m.clamp(1, 12) - 1])
}
const MONTHS: [&str; 12] = [
    "января", "февраля", "марта", "апреля", "мая", "июня", "июля", "августа", "сентября", "октября", "ноября", "декабря",
];
pub fn date(t: i64) -> String {
    let (y, m, d) = civil(t);
    let days = (now() + tz()).div_euclid(86400) - (t + tz()).div_euclid(86400);
    match days {
        0 => return "сегодня".into(),
        1 => return "вчера".into(),
        2..=6 => return format!("{} назад", plural(days, ["день", "дня", "дней"])),
        _ => {}
    }
    let mon = MONTHS[m.clamp(1, 12) - 1];
    if y == civil(now()).0 {
        format!("{d} {mon}")
    } else {
        format!("{d} {mon} {y}")
    }
}
fn hours(m: i64) -> String {
    match m {
        0 => "Ещё не запускалась".into(),
        1..=59 => format!("{m} мин в игре"),
        _ if m >= 6000 || m % 60 == 0 => format!("{} ч в игре", m / 60),
        _ => format!("{} ч {} мин в игре", m / 60, m % 60),
    }
}
pub fn clock() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{}:{:02}", t.wHour, t.wMinute)
}

fn thumb(p: &Path) -> String {
    format!("w{}", p.display())
}
const PICS: [&str; 6] = ["jpg", "jpeg", "png", "bmp", "webp", "jfif"];
pub fn is_pic(p: &Path) -> bool {
    p.extension().is_some_and(|e| PICS.contains(&e.to_string_lossy().to_lowercase().as_str()))
}
/// Картинка с таким именем, расширение любое
fn named(d: &Path, name: &str) -> Option<PathBuf> {
    PICS.iter().map(|e| d.join(format!("{name}.{e}"))).find(|p| p.is_file())
}
/// Копирует картинку в данные Orbit вместо прежней
fn keep(from: &Path, to: &Path, name: &str) -> Option<PathBuf> {
    let ext = from.extension()?.to_string_lossy().to_lowercase();
    std::fs::create_dir_all(to).ok()?;
    let tmp = to.join(format!("{name}.new"));
    std::fs::copy(from, &tmp).ok()?;
    while let Some(old) = named(to, name) {
        std::fs::remove_file(old).ok()?
    }
    let p = to.join(format!("{name}.{ext}"));
    std::fs::rename(tmp, &p).ok()?;
    Some(p)
}

/// Сколько секунд без нажатий фон ещё движется
const NAP: f32 = 90.;
impl Ui {
    pub fn new(p: Prefs, lib: Vec<Entry>) -> Self {
        let mut u = Self {
            p,
            lib: vec![],
            cmds: vec![],
            st: Status { level: -1, ..Default::default() },
            ps: false,
            pad: false,
            preview: false,
            run: vec![],
            power: None,
            asked: HashMap::new(),
            steam: None,
            ids: vec![],
            tab: 0,
            pos: 0,
            zone: Zone::Rail,
            ti: 0,
            pi: 0,
            di: 0,
            game: None,
            gz: 0,
            gi: 0,
            filter: 0,
            sel: 0,
            stack: vec![],
            closing: None,
            boot: vec![],
            shell_on: false,
            auto_on: false,
            apps: vec![],
            svc: vec![],
            query: String::new(),
            tune: false,
            seek: false,
            shop: Default::default(),
            rack: 0,
            racked: Spring::at(0.),
            peek: 0,
            spot: Default::default(),
            depot: Default::default(),
            places: vec![],
            progs: None,
            progs_rx: None,
            prog_ask: None,
            client: String::new(),
            ki: 10,
            picking: false,
            ru: true,
            t: 0.,
            since: 0.,
            moved: 0.,
            stirred: 0.,
            drift: 0.,
            scroll: Spring::at(0.),
            page: Spring::at(0.),
            sheet: Spring::at(0.),
            gscroll: Spring::at(0.),
            lscroll: Spring::at(0.),
            thumb: Spring::at(0.),
            ring: Default::default(),
            ring_at: None,
            ring_layer: 0,
            ring_t: 0.,
            ring_id: (0, 0, 0, 0),
            press: Spring::at(1.),
            switches: HashMap::new(),
            level: Spring::at(0.),
            last_game: 0,
            pics: HashMap::new(),
            load: Loader::new(),
            info: HashMap::new(),
            walls: vec![],
            hits: vec![],
            photos: vec![],
            cups: Default::default(),
            fresh_cups: true,
            own_n: 0,
            click_x: 0.,
            note: Default::default(),
            launch: None,
            sent: false,
            wait: "",
            shelf: 0,
            lids: vec![],
            loads: vec![],
            last: None,
            offer: false,
            rig: Default::default(),
            spans: HashMap::new(),
            ra: crate::emu::Account::read(),
            ra_ok: None,
            retro: HashMap::new(),
            emu_ch: std::sync::mpsc::channel(),
            spans_ch: std::sync::mpsc::channel(),
            room: None,
            room_rx: None,
            vers: Default::default(),
            soft: false,
            bare: false,
            banned: Default::default(),
            tips: HashMap::new(),
            tips_ch: std::sync::mpsc::channel(),
            fps: std::fs::read(dir().join("fps.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(),
            live: true,
            show: (0, 0., 0., false),
            out: Default::default(),
            keep: None,
            clip: None,
            clip_was: 0,
            m: Default::default(),
            w: Default::default(),
            boxes: HashMap::new(),
            ink: 0,
            span: (0, 0),
            heat_ask: false,
            heat_at: None,
            x: xmb::Cross { cat: xmb::GAMES, cs: Spring::at(xmb::GAMES as f32), ..Default::default() },
            music: Default::default(),
            song: None,
            song_turn: 0,
            mons: vec![],
            mouse: None,
            hover: vec![],
            view: None,
            swipe: Spring::at(0.),
            racks: vec![],
            spots: Default::default(),
            stabs: Spring::at(0.),
            log: stats::Log::read(),
            sum: None,
            sum_rx: None,
            stab: 0,
        };
        u.p.pads = u.p.pads.min(PADS.len() - 1);
        u.p.keys = u.p.keys.min(KEYS.len() - 1);
        u.p.intro = u.p.intro.min(2);
        let forced = std::env::var("ORBIT_INTRO").ok().and_then(|v| v.parse().ok());
        let again = std::env::args().any(|a| a == "--again").then_some(2);
        u.play_intro(again.or(forced).unwrap_or(u.p.intro).min(2));
        u.p.theme = if u.p.theme == 1 { 1 } else { 0 };
        u.p.layout = u.p.layout.min(LAYOUTS.len() - 1);
        u.p.mode = u.p.mode.min(2);
        u.guard();
        u.find_cups();
        u.set_lib(lib);
        if u.p.resume {
            u.last = shot::last().and_then(|(id, p)| Some((u.lib.iter().position(|e| e.id == id && !e.absent)?, p)));
            u.offer = u.last.is_some();
            // игру удалили с диска: её кадр уже никому не нужен
            if !u.offer && !cfg!(test) && std::env::args().nth(1).as_deref() != Some("--preview") {
                shot::forget()
            }
        }
        u
    }
    /// Дописывает в конец купленные, но не установленные игры: номера остальных не меняются
    pub fn add_absent(&mut self, v: Vec<Entry>) {
        let n = self.lib.iter().position(|e| e.absent).unwrap_or(self.lib.len());
        let old: Vec<String> = self.lib.iter().map(|e| e.id.clone()).collect();
        self.lib.truncate(n);
        self.lib.extend(v.into_iter().filter(|e| !self.lib[..n].iter().any(|x| x.id == e.id || e.app > 0 && x.app == e.app)).collect::<Vec<_>>());
        self.relink(&old);
        if self.tab == 2 {
            let at = self.pos;
            self.filter_tab(2);
            self.pos = at.min(self.ids.len().saturating_sub(1));
            self.scroll.set(self.pos as f32)
        }
        self.fill()
    }
    pub fn loading(&self, i: usize) -> Option<&Loading> {
        self.loads.iter().find(|l| l.app > 0 && l.app == self.lib[i].app)
    }
    /// Игра показалась: экран запуска больше не нужен
    pub fn started(&mut self) {
        (self.launch, self.sent) = (None, false)
    }
    pub fn launching(&self) -> bool {
        self.launch.is_some()
    }
    /// Новый снимок: список на странице игры читается заново
    pub fn fresh_shots(&mut self) {
        self.info.clear();
        let old: Vec<String> = self.pics.keys().filter(|k| (k.starts_with('s') || k.starts_with('S')) && k.contains(':')).cloned().collect();
        for k in old {
            self.pics.remove(&k);
            self.load.forget(&k)
        }
    }
    pub fn put_fps(&mut self, id: String, v: (u32, u32, u32)) {
        self.fps.insert(id, v);
        let _ = std::fs::write(dir().join("fps.json"), serde_json::to_vec(&self.fps).unwrap());
    }
    /// Названия папок библиотеки. Первая — всё, что в текущем разделе.
    fn shelves(&self) -> Vec<&'static str> {
        if self.tab == 0 { vec!["Все", SHELF[0], SHELF[1], SHELF[2], "Не установлены", "Скрытые"] } else { vec!["Все"] }
    }
    fn fill(&mut self) {
        self.shelf = self.shelf.min(self.shelves().len() - 1);
        self.racks = (0..self.shelves().len()).map(|n| self.rack(n)).collect();
        self.lids = self.racks[self.shelf].clone();
        if let Some((Sheet::Library, at)) = self.stack.last_mut() {
            *at = (*at).min(self.lids.len().saturating_sub(1))
        }
    }
    /// Игры одной папки
    fn rack(&self, n: usize) -> Vec<usize> {
        let p = &self.p;
        if n == 0 && (self.old() || self.three()) && self.tab == 0 {
            // в этих видах лента зависит от раздела, а в библиотеке всегда все игры
            let mut v = self.pool(true);
            self.order(&mut v);
            v
        } else if n == 0 {
            self.ids.clone()
        } else {
            let mut v: Vec<usize> = (0..self.lib.len())
                .filter(|i| {
                    let e = &self.lib[*i];
                    let b = p.shelf(&e.id);
                    match n {
                        4 => e.absent && b & HIDDEN == 0,
                        5 => b & HIDDEN != 0,
                        n => e.game && b & HIDDEN == 0 && b >> (n - 1) & 1 == 1,
                    }
                })
                .collect();
            if n == 4 {
                v.sort_by_key(|i| -self.lib[*i].last)
            }
            self.order(&mut v);
            v
        }
    }
    /// Перелистывает папки на d; лента бесконечная, после последней снова первая
    fn turn(&mut self, d: i32) {
        let all = self.shelves().len() as i32;
        if let Some((Sheet::Library, at)) = self.stack.last() {
            self.spots[self.shelf] = (*at, self.lscroll.v)
        }
        let to = self.shelf as i32 + d;
        self.shelf = to.rem_euclid(all) as usize;
        self.swipe.to += d as f32;
        self.swipe.shift(self.shelf as f32 - self.swipe.to);
        self.fill();
        let (at, y) = self.spots[self.shelf];
        self.top_sel(at.min(self.lids.len().saturating_sub(1)));
        self.lscroll.set(y)
    }
    fn order(&self, v: &mut [usize]) {
        match self.p.sort {
            1 => v.sort_by_key(|i| -self.lib[*i].minutes),
            2 => v.sort_by_key(|i| self.lib[*i].name.to_lowercase()),
            _ => {}
        }
    }
    pub fn set_lib(&mut self, lib: Vec<Entry>) {
        let keep = self.item().map(|e| e.id.clone());
        // купленные, но не установленные остаются на месте, пока их список не прочитан заново
        let old: Vec<String> = self.lib.iter().map(|e| e.id.clone()).collect();
        let none: Vec<Entry> = std::mem::take(&mut self.lib).into_iter().filter(|e| e.absent && !lib.iter().any(|x| x.id == e.id || e.app > 0 && x.app == e.app)).collect();
        self.lib = lib;
        self.lib.extend(none);
        self.run.clear();
        self.steam = Steam::open();
        self.drop_pics();
        self.info.clear();
        self.last = None;
        self.offer = false;
        self.relink(&old);
        self.filter_tab(self.tab);
        self.fill();
        if let Some(k) = keep {
            if let Some(n) = self.ids.iter().position(|i| self.lib[*i].id == k) {
                self.pos = n;
                self.scroll.set(n as f32)
            }
        }
        self.x.is.set(self.cross_at() as f32);
        self.ask_covers();
        self.sync_log()
    }
    /// Дописывает в журнал время, сыгранное с прошлого раза
    fn sync_log(&mut self) {
        let Some(s) = &self.steam else { return };
        let lib = &self.lib;
        let name = |app: u32| lib.iter().find(|e| e.app == app).map(|e| e.name.clone()).or_else(|| s.names().remove(&app)).unwrap_or_default();
        if self.log.sync(&s.played(), name, day(now()), day) && !self.preview && !cfg!(test) {
            self.log.save()
        }
    }
    /// Освобождает картинки (перед игрой и после смены библиотеки)
    pub fn drop_pics(&mut self) {
        self.pics.clear();
        caps::clear();
        self.load.clear();
        self.walls.clear();
        self.clip = None;
        self.clip_was = 0;
    }
    pub fn returned(&mut self) {
        self.stir();
        self.started();
        self.offer = false;
        self.live = true;
        self.info.clear();
        if let Some(s) = &self.steam {
            let p = s.played();
            for e in &mut self.lib {
                if let Some(v) = p.get(&e.app) {
                    (e.minutes, e.last) = (v.0, v.1.max(e.last))
                }
            }
        }
        self.sync_log();
        self.sum = None;
        self.clip = None;
    }
    fn pop_to_loads(&mut self) {
        self.close_all();
        self.open(Sheet::Loads)
    }
    /// Установка игры Epic: её делает только собственный лаунчер
    pub fn epic_put(&mut self, i: Option<usize>) {
        if !self.preview && !crate::epic::installed() {
            return self.note("Лаунчер Epic не установлен. Его можно скачать на сайте Epic");
        }
        let name = i.and_then(|i| self.lib.get(i)).map(|e| e.name.clone());
        self.cmds.push(Cmd::Epic);
        self.note(name.map_or("Открываю библиотеку Epic…".into(), |n| format!("Открываю Epic. Найдите там «{n}» и нажмите «Установить»")))
    }
    /// На сайте Steam нажали «Установить» или «Играть»
    pub fn fetch(&mut self, app: u32) {
        self.close_all();
        self.sound(1);
        match self.lib.iter().position(|e| e.app == app && e.emu.is_none()) {
            Some(i) if self.lib[i].absent => self.act(Act::Launch(i), 1),
            Some(i) => self.act(Act::Game(i), 1),
            None => self.open(Sheet::Get(app)),
        }
    }
    /// Номера игр поменялись: открытые страницы остаются со своими играми
    fn relink(&mut self, old: &[String]) {
        let now = |i: usize| old.get(i).and_then(|id| self.lib.iter().position(|e| e.id == *id));
        let mut lost = false;
        let mut v = self.stack.clone();
        for (s, _) in &mut v {
            use Sheet::*;
            let mut to = |i: usize, f: fn(usize) -> Sheet| match now(i) {
                Some(n) => f(n),
                None => {
                    lost = true;
                    f(i)
                }
            };
            *s = match *s {
                More(i) => to(i, More),
                Guides(i) => to(i, Guides),
                Gallery(Pick::Game(i)) => to(i, |n| Gallery(Pick::Game(n))),
                Profile(i) => to(i, Profile),
                GameApps(i) => to(i, GameApps),
                Shelves(i) => to(i, Shelves),
                Advice(i) => to(i, Advice),
                Resume(i) => to(i, Resume),
                Put(i) => to(i, Put),
                Drop(i) => to(i, Drop),
                Binds(i) => to(i, Binds),
                x => x,
            }
        }
        let (game, last) = (self.game.and_then(now), now(self.last_game));
        if lost {
            self.close_all()
        } else {
            self.stack = v
        }
        if self.game.is_some() && game.is_none() {
            self.page.set(0.)
        }
        if game.is_some() {
            (self.gz, self.gi, self.sel) = (0, 0, 0);
            self.gscroll.set(0.)
        }
        (self.game, self.last_game) = (game, last.unwrap_or(0))
    }
    /// Steam перезапускается на каждую просьбу, поэтому они идут по одной
    fn ask_steam(&mut self, j: crate::depot::Job, say: &str) {
        self.sound(1);
        if self.depot.busy {
            return self.note("Steam ещё занят прошлой просьбой");
        }
        if !self.preview {
            self.depot = crate::depot::State { busy: true, say: say.into() };
            self.cmds.push(Cmd::Depot(j))
        }
        self.note(say.to_string())
    }
    /// Страницы с выдуманными данными для снимков
    fn sample(&mut self, name: &str, best: usize) {
        match name {
            "loads" => {
                self.loads = vec![Loading { app: 1, name: "Hollow Knight".into(), got: 3 << 30, all: 7 << 30, ..Default::default() }];
                self.open(Sheet::Loads)
            }
            "put" => self.open(Sheet::Put(best)),
            // Steam промолчал об игре, а сверху — сообщение
            "blank" => {
                self.sample_shop(true);
                (self.shop.page, self.shop.say) = (None, "Steam не ответил. Проверьте интернет".into());
                self.note("Открываю установку в Steam…")
            }
            "get" => {
                self.sample_shop(true);
                self.open(Sheet::Get(900_000_000))
            }
            "shop" | "ware" => self.sample_shop(name == "ware"),
            "epic" => {
                if !self.lib.iter().any(|e| e.absent) {
                    self.add_absent(absent())
                }
                self.open(Sheet::Epic)
            }
            "admin" => {
                let a = |s: &str, on, bad| crate::trust::Prog { name: s.into(), exe: "x".into(), on, bad };
                self.progs = Some(vec![a("CPU-Z", true, None), a("Thunder Master", false, None), a("Старая программа", false, Some("Нельзя: «settings.ini» может изменить любая программа".into()))]);
                self.open(Sheet::Admin)
            }
            _ => {}
        }
    }
    /// Список собирается в стороне: ярлыков бывает много
    fn find_progs(&mut self) {
        let (tx, rx) = std::sync::mpsc::channel();
        let lib: Vec<Entry> = self.lib.iter().filter(|e| !e.game && !e.absent).cloned().collect();
        std::thread::spawn(move || tx.send(crate::trust::scan(&lib)));
        self.progs_rx = Some(rx)
    }
    fn admin_flip(&mut self, n: usize) {
        self.sound(1);
        let Some(a) = self.progs.as_ref().and_then(|l| l.get(n)).cloned() else { return };
        if self.prog_ask.is_some() {
            return self.note("Сначала ответьте на прошлый вопрос Windows");
        }
        if let Some(why) = a.bad.filter(|_| !a.on) {
            return self.note(why);
        }
        if self.preview {
            return;
        }
        match crate::trust::ask(&a.exe, !a.on) {
            Some(h) => {
                self.prog_ask = Some((a.exe, !a.on));
                self.cmds.push(Cmd::Elevated(h))
            }
            None => self.note("Windows не получила разрешения. Всё осталось как было"),
        }
    }
    /// Включает температуру процессора. Права спрашиваются, только если датчик ещё не поставлен.
    fn heat_flip(&mut self) {
        self.sound(1);
        if self.p.heat || self.preview {
            self.p.heat ^= true;
            self.heat_at = None;
            return self.save();
        }
        if !crate::heat::intel() || !crate::heat::driver() {
            return self.note(if crate::heat::intel() { "Не найден драйвер PawnIO" } else { crate::heat::reason(1) });
        }
        if crate::heat::installed() {
            return self.heat_on();
        }
        match crate::heat::ask(true) {
            Some(h) => {
                self.heat_ask = true;
                self.cmds.push(Cmd::Elevated(h));
                self.note("Ставлю датчик температуры…")
            }
            None => self.note("Без разрешения Windows температуру процессора не прочитать"),
        }
    }
    fn heat_on(&mut self) {
        self.p.heat = true;
        self.save();
        self.heat_at = Some(self.t);
        self.note("Проверяю датчик…")
    }
    /// Идёт проверка только что включённого датчика
    pub fn heating(&self) -> bool {
        self.heat_at.is_some()
    }
    pub fn heat_said(&mut self, v: Option<Result<u32, u32>>) {
        let Some(at) = self.heat_at else { return };
        match v {
            Some(Ok(t)) => {
                self.heat_at = None;
                self.note(format!("Датчик работает: процессор {t}°"))
            }
            Some(Err(n)) if n > 0 || self.t - at > 8. => {
                (self.heat_at, self.p.heat) = (None, false);
                self.save();
                self.note(crate::heat::reason(n))
            }
            _ => {}
        }
    }
    pub fn note(&mut self, s: impl Into<String>) {
        self.note = (s.into(), self.t)
    }
    fn play_intro(&mut self, k: usize) {
        self.show = (k, self.t, [intro::LEN, 1.05, 0.][k], false);
        if k == 0 && self.p.volume > 0 {
            self.cmds.push(Cmd::Intro)
        }
    }
    /// Любая кнопка во время большой заставки сразу открывает меню
    pub fn skip(&mut self) -> bool {
        let at = self.t - self.show.1;
        let on = self.show.0 == 0 && !self.preview && at < self.show.2;
        if on {
            self.show.2 = at;
            self.show.3 = true;
            self.cmds.push(Cmd::Hush)
        }
        on
    }
    /// Передаёт настройку защиты остальным частям программы
    fn guard(&self) {
        use std::sync::atomic::Ordering::Relaxed;
        services::STRICT.store(self.p.strict, Relaxed);
        services::VPN.store(self.p.vpn, Relaxed);
    }
    /// Разрешено ли службе работать при текущих настройках
    fn allowed(&self, i: &services::Item) -> bool {
        i.fixed() || self.p.allow.contains(&i.raw.id) || self.p.vpn && i.class == services::Class::Net || !self.p.lean && i.class == services::Class::System
    }
    fn to_park(&self) -> Vec<String> {
        self.svc.iter().filter(|i| !self.allowed(i)).map(|i| i.raw.id.clone()).collect()
    }
    /// (будет остановлено, будет возвращено)
    fn pending(&self) -> (usize, usize) {
        let stop = |i: &&services::Item| !self.allowed(i) && (!i.parked || i.raw.start == 2);
        (
            self.svc.iter().filter(stop).count(),
            self.svc.iter().filter(|i| i.parked && self.allowed(i)).count(),
        )
    }
    fn strict_set(&mut self, on: bool, vpn: bool) {
        if self.preview {
            return;
        }
        let old = (self.p.strict, self.p.vpn);
        (self.p.strict, self.p.vpn) = (on, vpn);
        self.guard();
        // что считается лишним, зависит от режима, поэтому список читается заново
        let mut items: Vec<(boot::Item, bool)> = vec![];
        for i in boot::list() {
            let ours = self.p.parked.contains(&i.id());
            if on && i.on && !i.keep {
                items.push((i, false))
            } else if ours && !i.on && (!on || i.keep) {
                items.push((i, true))
            }
        }
        self.svc = services::items(&mut services::Real);
        let park = if on { self.to_park() } else { vec![] };
        match boot::order(&items, Some(park)) {
            Ok(h) => {
                if on {
                    for (i, up) in &items {
                        self.p.parked.retain(|x| *x != i.id());
                        if !up {
                            self.p.parked.push(i.id())
                        }
                    }
                    self.p.awake.retain(|n| n != "discord");
                } else {
                    self.p.parked.clear()
                }
                self.save();
                if let Some(h) = h {
                    self.cmds.push(Cmd::Elevated(h))
                }
                self.note(if on { "Останавливаю лишние службы…" } else { "Возвращаю службы и автозапуск…" })
            }
            Err(()) => {
                (self.p.strict, self.p.vpn) = old;
                self.guard();
                self.note("Без прав администратора службы изменить нельзя. Всё осталось как было")
            }
        }
        self.boot_refresh();
    }
    /// Повышенная копия закончила работу
    pub fn elevated_done(&mut self) {
        if std::mem::take(&mut self.heat_ask) {
            return if crate::heat::installed() { self.heat_on() } else { self.note("Не удалось поставить датчик температуры") };
        }
        if let Some((exe, on)) = self.prog_ask.take() {
            let l = crate::trust::scan(&self.lib);
            let now = l.iter().any(|p| p.exe == exe && p.on);
            self.progs = Some(l);
            return self.note(match (now == on, on) {
                (true, true) => "Готово. Программа откроется без вопроса",
                (true, _) => "Разрешение убрано",
                _ => "Не получилось. Разрешения остались прежними",
            });
        }
        self.boot_refresh();
        self.svc = services::items(&mut services::Real);
        if self.note.0.ends_with('…') {
            let n = self.svc.iter().filter(|i| i.parked).count();
            self.note(match (self.p.strict, n) {
                (true, 0) => "Не удалось остановить службы".to_string(),
                (true, n) => format!("Отключено служб и задач: {n}"),
                (_, 0) => "Всё возвращено как было".into(),
                (_, n) => format!("Не удалось вернуть: {n}"),
            })
        }
    }
    pub fn boot_refresh(&mut self) {
        self.boot = boot::list();
        self.shell_on = boot::shell();
        self.auto_on = boot::autorun();
    }
    fn filter_tab(&mut self, t: usize) {
        self.tab = t;
        self.ids = (0..self.lib.len())
            .filter(|i| {
                let e = &self.lib[*i];
                if self.p.shelf(&e.id) & HIDDEN != 0 {
                    false
                } else if t == 2 {
                    self.p.favorites.contains(&e.id)
                } else {
                    e.game == (t == 0) && !e.absent
                }
            })
            .collect();
        if t == 0 {
            let mut v = std::mem::take(&mut self.ids);
            self.order(&mut v);
            self.ids = v
        }
        self.pos = 0;
        self.scroll.set(0.);
        self.since = self.t;
        self.moved = self.t;
        self.cross_ids()
    }
    fn item(&self) -> Option<&Entry> {
        self.cur().map(|i| &self.lib[i])
    }
    fn cur(&self) -> Option<usize> {
        self.ids.get(self.pos).copied()
    }
    fn sound(&mut self, n: usize) {
        if self.p.volume > 0 {
            self.cmds.push(Cmd::Sound(n))
        }
    }
    fn info_of(&mut self, i: usize) -> Rc<Info> {
        let (key, app) = (self.ikey(i), self.lib[i].app);
        if let Some(v) = self.info.get(&key) {
            return v.clone();
        }
        let mut v = self.steam.as_ref().filter(|_| app > 0).map(|s| s.info(app)).unwrap_or_default();
        if self.lib[i].emu.is_some() {
            v = crate::emu::info(&self.lib[i]);
            self.ask_retro(i)
        }
        if self.lib[i].game {
            // сначала снимки Orbit, за ними снимки Steam
            let mut all = shot::of(&self.lib[i].name);
            all.append(&mut v.shots);
            v.shots = all
        }
        let v = Rc::new(v);
        self.info.insert(key, v.clone());
        v
    }
    /// Номер для сведений об игре: у игр не из Steam своего номера нет
    fn ikey(&self, i: usize) -> u32 {
        if self.lib[i].app > 0 { self.lib[i].app } else { u32::MAX - i as u32 }
    }
    fn dock(&self) -> Vec<(char, String, u32, u32, Act, Option<usize>)> {
        let mut v = vec![
            ('\u{E71D}', "Вся библиотека".to_string(), 0x8f86ff, 0x5a4be0, Act::Open(Sheet::Library), None),
            ('\u{E721}', "Поиск".into(), 0x4fd6e8, 0x1683d8, Act::Open(Sheet::Search), None),
            ('\u{E8B1}', "Случайная игра".into(), 0xffb65c, 0xf2603f, Act::Random, None),
            ('\u{1}', "Достижения и итоги недели".into(), 0x4f5f86, 0x232d47, Act::Open(Sheet::Stats), None),
        ];
        let mut apps: Vec<usize> = (0..self.lib.len()).filter(|i| !self.lib[*i].game).collect();
        apps.sort_by_key(|i| {
            let e = &self.lib[*i];
            (
                !self.p.favorites.contains(&e.id),
                e.source != "Big Picture",
                e.source != "Браузер",
            )
        });
        for i in apps.into_iter().take(6) {
            v.push(('\0', self.lib[i].name.clone(), 0, 0, Act::Launch(i), Some(i)))
        }
        v.push(('\u{E790}', "Оформление".into(), 0xff8fc9, 0xb14be0, Act::Open(Sheet::Look), None));
        v.push(('\u{E713}', "Система".into(), 0xaab4c4, 0x5d6878, Act::Open(Sheet::System), None));
        v.push(('\u{E7E8}', "Питание".into(), 0xff7d78, 0xd8323f, Act::Open(Sheet::Power), None));
        v
    }
    fn running(&self, i: usize) -> Option<&Task> {
        self.run.iter().find(|t| t.entry == Some(i))
    }
    /// Надпись на главной кнопке
    fn verb(&self, i: usize) -> &'static str {
        if self.lib[i].absent {
            return if self.loading(i).is_some() { "Ставится" } else { "Установить" };
        }
        match (self.lib[i].game, self.running(i).is_some()) {
            (true, true) => "Продолжить",
            (true, _) => "Играть",
            (_, true) => "Перейти",
            _ => "Открыть",
        }
    }
    /// Где сейчас фокус: по смене места понятно, что нажатие сработало
    pub fn spot(&self) -> impl PartialEq {
        let z = match self.zone {
            Zone::Top => 0,
            Zone::Rail => 1,
            Zone::Panel => 2,
            Zone::Dock => 3,
        };
        ((z, self.pos, self.ti, self.pi, self.di), (self.gz, self.gi, self.sel, self.ki), self.stack.last().map(|s| s.1), self.stack.len(), self.tab)
    }
    /// Зелёная метка на плитке запущенной игры или программы
    fn mark(&self, g: &mut G, i: usize, b: R) {
        if self.running(i).is_none() {
            return;
        }
        let c = C(0x4cd964, 1.);
        if b.w > 220. {
            let w = g.width("Запущено", 17., 600) + 46.;
            let q = r(b.x + 14., b.y + 14., w, 34.);
            g.rect(q, 17., C(0x0b0f19, 0.86));
            g.dot(q.x + 18., q.cy(), 5.5, c);
            g.text("Запущено", q.x + 32., q.cy(), 17., 600, WHITE, w, Al::L);
        } else {
            g.dot(b.x + b.w - 18., b.y + 18., 11., C(0x0b0f19, 0.9));
            g.dot(b.x + b.w - 18., b.y + 18., 7., c)
        }
    }
    /// Пример запущенных программ для снимков экрана
    pub fn mock(&mut self) {
        let find = |n: &str| self.lib.iter().position(|e| e.name == n);
        let one = |h, n: &str, game, minutes| find(n).map(|i| Task { h, pid: h as u32, title: n.into(), path: self.lib[i].icon.clone(), entry: Some(i), game, minutes });
        self.run = [
            one(1, "Grand Theft Auto III - The Definitive Edition", true, 72),
            one(2, "Deadlock", true, 9),
            one(3, "Firefox", false, 198),
            one(4, "Google Chrome", false, 31),
        ]
        .into_iter()
        .flatten()
        .collect();
        self.power = Some(crate::pad::Power { pct: 65, charging: false, rough: false })
    }
    /// Для второго экрана: игра, которая идёт, иначе выбранная в меню
    pub fn side_data(&mut self, id: Option<&str>) -> crate::side::Data {
        let i = id.and_then(|id| self.lib.iter().position(|e| e.id == id)).or(self.game).or(self.cur());
        let info = i.map(|i| self.info_of(i)).unwrap_or_default();
        let near = |n: usize| self.ids.get(n).and_then(|i| self.lib.get(*i)).filter(|e| e.game).cloned();
        let next = if id.is_none() && self.game.is_none() { [self.pos + 1, self.pos.wrapping_sub(1)].into_iter().filter_map(near).collect() } else { vec![] };
        crate::side::Data { next, e: i.map(|i| self.lib[i].clone()), info, hue: self.walls.last().map_or(0, |w| w.hue), music: self.music.clone(), look: self.p.layout, wave: (self.wave_hue().0, self.p.wave == 0), ram: (self.st.used, self.st.ram), near: self.sum.as_ref().map_or(vec![], |s| s.near.iter().take(4).cloned().collect()), power: self.power, played: self.span, ..Default::default() }
    }
    /// Меню сейчас листают
    pub fn flicking(&self) -> bool {
        self.t - self.moved < 0.16
    }
    /// Для сводки на втором экране: общий счёт достижений и время за неделю
    pub fn tally(&mut self, again: bool) {
        if again {
            self.count()
        }
        if let Some(s) = self.sum_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.sum = Some(Rc::new(s));
            self.sum_rx = None
        }
        if !again {
            return;
        }
        let w = self.log.week(day(now()));
        self.span = (w.days[6], w.days.iter().sum())
    }
    /// Установленные игры Steam: для них скачиваются ролики
    pub fn apps(&self) -> Vec<u32> {
        self.lib.iter().filter(|e| e.game && !e.absent && e.app > 0).map(|e| e.app).collect()
    }
    /// Можно ли сейчас обновить список, не сбив пользователя
    pub fn idle(&self) -> bool {
        self.stack.is_empty() && self.game.is_none() && !self.launching()
    }
    pub fn year(&self) -> Option<i64> {
        self.sum.as_ref().map(|s| s.year.year)
    }
    /// Цвет для подсветки геймпада
    pub fn glow(&self) -> u32 {
        match self.p.layout {
            _ if self.game.is_some() => self.hue().0,
            3 if self.x.art.v < 0.5 => self.wave_hue().0,
            4 => 0x2fb52f,
            5 => 0x3f7fe0,
            _ => self.hue().0,
        }
    }
    pub fn look(&self) -> skin::Look {
        skin::Look::new(skin::pair(self.p.skin, self.p.layout), self.p.spot, self.p.stay, self.p.tint)
    }
    /// Понятное имя монитора: его название и сторона относительно главного
    fn mon_name(&self, n: usize) -> String {
        let m = &self.mons[n];
        let main = self.mons.iter().find(|m| m.main);
        let side = match main {
            _ if m.main => "главный",
            Some(q) if m.x >= q.x + q.w => "справа",
            Some(q) if m.x + m.w <= q.x => "слева",
            Some(q) if m.y < q.y => "сверху",
            _ => "снизу",
        };
        let name = self.out.screens.iter().find(|s| s.gdi == m.gdi).map_or("Монитор", |s| &s.name);
        format!("{name}, {side}")
    }
    /// Виды Xbox 360 и PlayStation 2 сами ведут выбор и рисуют экран
    fn old(&self) -> bool {
        self.p.layout > 3
    }
    /// Вид PlayStation 5
    fn five(&self) -> bool {
        self.p.layout == 2
    }
    /// Скругление: у PlayStation 5 углы строже
    fn rd(&self, v: f32) -> f32 {
        match self.p.layout {
            1 => v * 0.2,
            2 => v * 0.5,
            3 => v * 0.24,
            4 => 0.,
            5 => v * 0.12,
            _ => v,
        }
    }
    /// Мест в ленте: в виде PlayStation 5 последней стоит плитка библиотеки
    fn slots(&self) -> usize {
        self.ids.len() + (self.five() && !self.ids.is_empty()) as usize
    }
    /// Карточки под кнопкой «Играть»: 0 прогресс, 1 следующее достижение, 3 скриншоты
    fn cards(&self) -> Vec<(usize, Act)> {
        let Some(i) = self.cur().filter(|_| self.five()) else { return vec![] };
        let Some(f) = self.info.get(&self.ikey(i)).filter(|_| self.lib[i].game) else { return vec![] };
        let mut v = vec![];
        if !f.ach.is_empty() {
            v.push((0, Act::GameAt(i, 0)));
            if f.ach.iter().any(|a| !a.done) {
                v.push((1, Act::GameAt(i, 2)))
            }
        }
        if !f.shots.is_empty() {
            v.push((3, Act::GameAt(i, 3)))
        }
        v
    }
    fn top(&self) -> Vec<Act> {
        if self.five() {
            return vec![
                Act::Tab(0),
                Act::Tab(1),
                Act::Tab(2),
                Act::Open(Sheet::Search),
                Act::Open(Sheet::System),
                Act::Open(Sheet::Power),
            ];
        }
        vec![
            Act::Tab(0),
            Act::Tab(1),
            Act::Tab(2),
            Act::Open(Sheet::Search),
            Act::Open(Sheet::Quick),
            Act::Open(Sheet::System),
            Act::Open(Sheet::Power),
        ]
    }
    fn panel(&self) -> Vec<Act> {
        let Some(i) = self.cur() else { return vec![] };
        let mut v = vec![Act::Launch(i)];
        if self.five() {
            v.push(Act::Open(Sheet::More(i)));
            v.extend(self.cards().into_iter().map(|c| c.1));
            return v;
        }
        if self.lib[i].game {
            v.push(Act::Game(i))
        }
        v.push(Act::Star(i));
        v.push(Act::Open(Sheet::More(i)));
        v
    }

    // ---------- меню ----------
    fn rows(&self) -> Vec<Row> {
        let Some((s, _)) = self.stack.last() else {
            return vec![];
        };
        self.rows_of(*s)
    }
    fn rows_of(&self, s: Sheet) -> Vec<Row> {
        use Kind::*;
        let p = &self.p;
        let val = |s: &str| Val(s.to_string());
        let mode = || {
            row(
                '\u{E7FC}',
                "Во время игры",
                [
                    "Фоновые программы работают как обычно",
                    "Лишние программы получают процессор последними",
                    "Лишние программы приостановлены и не тратят процессор",
                ][p.mode],
                val(["Ничего не трогать", "Низкий приоритет", "Заморозка"][p.mode]),
                Act::Pref("mode"),
            )
        };
        let sounds = || {
            row(
                '\u{E8D6}',
                "Звуки меню",
                "",
                val(["Выкл", "Тихо", "Средне", "Громко", "Максимум"][p.volume.min(4)]),
                Act::Pref("volume"),
            )
        };
        match s {
            Sheet::Quick => vec![
                row('\u{E7C4}', "Запущено сейчас", "", val(&self.run.len().to_string()), Act::Open(Sheet::Running)),
                row('\u{E767}', "Громкость", "", Slide, Act::Level),
                row('\u{E74F}', "Без звука", "", Switch(self.st.mute), Act::Mute),
                row('\u{E7F4}', "Экран и звук", "", Nav, Act::Open(Sheet::Output)),
                sounds(),
                row('\u{E7BF}', "Магазин Steam", "Скидки, новинки, поиск и покупка", Nav, Act::Open(Sheet::Shop)),
                row('\u{E7BF}', "Epic Games", "Магазин, бесплатные игры недели и установка", Nav, Act::Open(Sheet::Epic)),
                row('\u{E896}', "Загрузки", "Установка игр Steam без его окон", if self.loads.is_empty() { Nav } else { val(&self.loads.len().to_string()) }, Act::Open(Sheet::Loads)),
                row('\u{E8D6}', "Музыка", if self.spot.linked { "Плейлисты и поиск Spotify" } else { "Пауза, песни, подключение Spotify" }, Nav, Act::Open(Sheet::Music)),
                row('\u{E701}', "Сеть", "", val(self.st.net), Act::Link("ms-settings:network")),
                row('\u{E702}', "Bluetooth", "", val(self.st.bt), Act::Link("ms-settings:bluetooth")),
                mode(),
                row('\u{E7F4}', "Рабочий стол", "Стик двигает курсор", Nav, Act::Desktop),
                row('\u{E823}', "Таймер сна", "За минуту до сна Orbit предупредит", val(&crate::nap::text()), Act::Pref("nap")),
                row('\u{E708}', "Сон", "", Nav, Act::Power(0)),
            ],
            Sheet::Running => {
                let mut v: Vec<Row> = self
                    .run
                    .iter()
                    .map(|t| row(if t.game { '\u{E7FC}' } else { '\u{E7AC}' }, &t.title, if t.game { "Игра" } else { "" }, Nav, Act::Open(Sheet::Task(t.h))))
                    .collect();
                if v.is_empty() {
                    v.push(row('\u{E7AC}', "Ничего не запущено", "", Nav, Act::Back))
                }
                v
            }
            Sheet::Task(h) => {
                let slow = self.asked.get(&h).is_some_and(|t| self.t - t > 5.);
                let mut v = vec![
                    row('\u{E8AB}', "Перейти", "", Nav, Act::Go(h)),
                    row(
                        '\u{E711}',
                        if slow { "Закрыть принудительно" } else { "Закрыть" },
                        if slow { "Программа не ответила на просьбу закрыться" } else { "Несохранённое может пропасть" },
                        Nav,
                        Act::End(h),
                    ),
                ];
                if crate::multi::all().len() > 1 {
                    v.insert(1, row('\u{E7F4}', "На другой монитор", "", Nav, Act::Shift(h)))
                }
                v
            }
            Sheet::System => vec![
                row('\u{E945}', "Запуск Windows", "Orbit вместо рабочего стола, автозапуск программ", Nav, Act::Open(Sheet::Startup)),
                row('\u{EA18}', "Только Windows, антивирус и вентиляторы", if p.strict { "Включено: сторонние службы не запускаются" } else { "Отключить сторонние службы и обновления" }, Nav, Act::Open(Sheet::Strict)),
                mode(),
                row('\u{E71D}', "Фоновые программы", "Что можно приостанавливать во время игры", Nav, Act::Open(Sheet::Apps)),
                row('\u{E7EF}', "Права администратора", "Какие программы открывать без вопроса Windows", Nav, Act::Open(Sheet::Admin)),
                row('\u{E722}', "Геймпад, окна, снимки и FPS", "Тачпад, «Только Orbit», показатели, меню Steam", Nav, Act::Open(Sheet::Extra)),
                row('\u{EA8F}', "Уведомления", format!("Как на {}: место, размер, цвет и звук", skin::SKINS[p.skin.min(7)]), Nav, Act::Open(Sheet::Toasts)),
                row('\u{E790}', "Оформление", "", Nav, Act::Open(Sheet::Look)),
                row('\u{E7F4}', "Экран и звук", "Главный монитор, вывод звука, телевизор", Nav, Act::Open(Sheet::Output)),
                row('\u{EDA2}', "Место на диске", "Сколько занимают игры и давно ли в них играли", Nav, Act::Open(Sheet::Disk)),
                row('\u{E895}', "Обновление Orbit", self.vers.0.as_ref().map_or(format!("Версия {}", crate::update::NOW), |v| format!("Готова версия {v}")), Nav, Act::Open(Sheet::Update)),
                row('\u{E7FC}', "Эмуляторы", "Игры PS1, PS2, PS3, PS4 и Switch, достижения RetroAchievements", Nav, Act::Open(Sheet::Emus)),
                row('\u{E710}', "Добавить программу или игру", "Файл .exe или ярлык", Nav, Act::Add),
                row('\u{E72C}', "Обновить библиотеку", "", Nav, Act::Refresh),
                row('\u{E7F4}', "Рабочий стол", "Стик двигает курсор", Nav, Act::Desktop),
                row('\u{E73F}', "Свернуть Orbit в фон", "Кнопка PS вернёт меню, лишние программы работают экономно", Nav, Act::Quiet),
                row('\u{E711}', "Закрыть Orbit", "", Nav, Act::Quit),
            ],
            Sheet::Disk => {
                let Some(m) = &self.room else { return vec![row('\u{E823}', "Считаю…", "", Nav, Act::None)] };
                let mut v: Vec<Row> = m.drives.iter().map(|(d, free, all)| row('\u{EDA2}', &format!("Диск {}", d.trim_end_matches('\\')), format!("Всего {}", crate::disk::size(*all)), val(&format!("свободно {}", crate::disk::size(*free))), Act::None)).collect();
                let mut l: Vec<(usize, u64)> = self.lib.iter().enumerate().filter(|e| e.1.game && !e.1.absent).filter_map(|(i, e)| Some((i, *m.games.get(&e.id)?))).collect();
                l.sort_by_key(|x| std::cmp::Reverse(x.1));
                v.extend(l.into_iter().map(|(i, n)| row('\u{E7FC}', &self.lib[i].name, crate::disk::idle(self.lib[i].last, now()), val(&crate::disk::size(n)), Act::Open(Sheet::Drop(i)))));
                v
            }
            Sheet::Drop(i) => {
                let Some(e) = self.lib.get(i) else { return vec![] };
                let mut v = vec![row('\u{E72B}', "Оставить", "", Nav, Act::Back), row('\u{E7FC}', "Страница игры", "", Nav, Act::Game(i))];
                v.push(if e.app > 0 {
                    let n = self.room.as_ref().and_then(|m| m.games.get(&e.id)).map_or(String::new(), |b| format!("Освободится {}. ", crate::disk::size(*b)));
                    row('\u{E74D}', "Удалить", n + "Вся папка игры, вместе с модами. Вернуть её нельзя", Nav, Act::Drop(i))
                } else {
                    row('\u{E74D}', "Открыть список программ Windows", "Эту игру ставил не Steam, удалить её можно там", Nav, Act::Link("ms-settings:appsfeatures"))
                });
                v
            }
            Sheet::Binds(i) => {
                let Some(e) = self.lib.get(i) else { return vec![] };
                let x = p.profiles.get(&e.id).cloned().unwrap_or_default();
                crate::keys::PADS.iter().map(|(bit, n)| row('\u{E7FC}', n, "", val(crate::keys::name(crate::keys::bound(x.mouse, &x.keys, *bit))), Act::Bind(i, *bit))).collect()
            }
            Sheet::Update => {
                let mut v = vec![];
                match &self.vers.0 {
                    Some(n) => v.push(row('\u{E895}', &format!("Поставить версию {n}"), "Orbit перезапустится. Если новая не заработает, прежняя вернётся сама", Nav, Act::Update(false))),
                    None => v.push(row('\u{E73E}', "Новой версии нет", "Положите новый Orbit.exe в папку «Обновление»", Nav, Act::UpdateDir)),
                }
                if let Some(n) = &self.vers.1 {
                    v.push(row('\u{E7A7}', "Вернуть прошлую версию", format!("Версия {n}. Настройки останутся"), Nav, Act::Update(true)))
                }
                v.push(row('\u{E8B7}', "Открыть папку «Обновление»", "", Nav, Act::UpdateDir));
                v
            }
            Sheet::Sides => {
                let mut v: Vec<Row> = (0..self.mons.len())
                    .filter(|n| !self.mons[*n].main)
                    .map(|n| {
                        let m = &self.mons[n];
                        row('\u{E7F4}', &self.mon_name(n), format!("{} × {}", m.w, m.h), val(crate::side::MODES[crate::side::mode(p, &m.gdi)]), Act::Side(n))
                    })
                    .collect();
                if v.is_empty() {
                    v.push(row('\u{E7F4}', "Подключён один монитор", "Подключите второй, и он появится здесь", Nav, Act::Back))
                } else {
                    v.push(row('\u{E768}', "Движение", "Во время игры движется реже, чтобы не тратить процессор", val(["Всегда", "Только в меню", "Нет"][p.motion.min(2)]), Act::Pref("motion")));
                    v.push(row('\u{EA8F}', "Где показывать уведомления", "", Nav, Act::Open(Sheet::Toasts)))
                }
                v
            }
            Sheet::Toasts => {
                let mut v = vec![
                    row('\u{E768}', "Показать пример", "", Nav, Act::ToastTest),
                    row('\u{EA8F}', "Вид", "", val(skin::SKINS[p.skin.min(7)]), Act::Pref("skin")),
                    row('\u{E81D}', "Место на экране", "", val(skin::SPOTS[p.spot.min(6)]), Act::Pref("spot")),
                    row('\u{E740}', "Размер", "", val(skin::ZOOMS[p.zoom.min(3)].0), Act::Pref("zoom")),
                    row('\u{E790}', "Цвет", "", val(skin::TINTS[p.tint.min(6)].0), Act::Pref("tint")),
                    row('\u{E916}', "Сколько показывать", "", val(skin::STAYS[p.stay.min(3)].0), Act::Pref("stay")),
                    row('\u{E767}', "Звук", "Свой звук: файл trophy.wav в папке Sounds рядом с Orbit", Switch(p.chime), Act::Pref("chime")),
                    row('\u{E734}', "Достижения поверх игры", "", Switch(p.trophies), Act::Pref("trophies")),
                ];
                if self.mons.len() > 1 {
                    let at = self.mons.iter().position(|m| m.gdi == p.toast_on);
                    v.insert(6, row('\u{E7F4}', "Монитор", "", val(&at.map_or("Где игра".into(), |n| self.mon_name(n))), Act::Pref("toast-on")))
                }
                v
            }
            Sheet::Loads => {
                let mut v = vec![];
                if self.depot.busy {
                    v.push(row('\u{E823}', &self.depot.say, "Это займёт до минуты", Nav, Act::None))
                }
                for l in &self.loads {
                    let sub = if l.all > 0 { format!("{} из {}", crate::disk::size(l.got), crate::disk::size(l.all)) } else { "Steam готовит загрузку".into() };
                    v.push(row('\u{E896}', &l.name, sub, val(&format!("{:.0}%", l.share() * 100.)), Act::Open(Sheet::Load(l.app))))
                }
                if !self.loads.is_empty() {
                    v.push(if self.preview || crate::steam::awake() {
                        row('\u{E769}', "Приостановить", "Steam закроется, скачанное сохранится", Nav, Act::Flow(false))
                    } else {
                        row('\u{E768}', "Продолжить", "Steam откроется в фоне", Nav, Act::Flow(true))
                    })
                }
                let n = self.lib.iter().filter(|e| e.absent).count();
                v.push(row('\u{E71D}', "Поставить игру", "Купленные игры, которых нет на диске", val(&n.to_string()), Act::Absent));
                v.push(row('\u{E7BF}', "Магазин Steam", "Скидки, новинки, поиск и покупка", Nav, Act::Open(Sheet::Shop)));
                v.push(row('\u{EDA2}', "Место на диске", "Сколько занимают игры и удаление", Nav, Act::Open(Sheet::Disk)));
                v
            }
            Sheet::Epic => {
                let n = self.lib.iter().filter(|e| e.absent && e.app == 0).count();
                vec![
                    row('\u{E7BF}', "Магазин Epic Games", "Сайт Epic внутри Orbit: поиск, скидки и покупка", Nav, Act::EpicSite(0)),
                    row('\u{E735}', "Бесплатные игры недели", "Заберите их на сайте своим аккаунтом", Nav, Act::EpicSite(1)),
                    row('\u{E71D}', "Игры, которых нет на диске", "Из списка лаунчера Epic", val(&n.to_string()), Act::Absent),
                    row('\u{E896}', "Библиотека Epic", "Окно лаунчера: установка, загрузки, удаление", Nav, Act::EpicPut(None)),
                ]
            }
            Sheet::Load(app) => vec![
                row('\u{E72B}', "Оставить", "", Nav, Act::Back),
                row('\u{E711}', "Отменить установку", "Скачанное удалится, Steam перезапустится в фоне", Nav, Act::Undo(app)),
            ],
            Sheet::Get(app) => vec![
                row('\u{E896}', "Установить через Steam", "Steam проверит, что игра ваша, и спросит, куда её поставить", Nav, Act::Fetch(app)),
                row('\u{E72C}', "Обновить список покупок", "Если игру купили только что. Steam перезапустится в фоне", Nav, Act::Paid),
                row('\u{E774}', "Страница в Steam", "Купить или получить бесплатно", Nav, Act::Buy(app)),
            ],
            Sheet::Put(i) => {
                let mut v: Vec<Row> = self
                    .places
                    .iter()
                    .enumerate()
                    .map(|(n, (p, free))| row('\u{EDA2}', &format!("Установить на диск {}", p.to_string_lossy().chars().take(2).collect::<String>().to_uppercase()), p.display().to_string(), val(&format!("Свободно {}", crate::disk::size(*free))), Act::SetUp(i, n)))
                    .collect();
                v.push(row('\u{E7AC}', "Через окно Steam", "Если нужны язык, дополнения или размер игры", Nav, Act::PutSteam(i)));
                v
            }
            Sheet::Admin => {
                let Some(l) = &self.progs else { return vec![row('\u{E823}', "Ищу программы…", "", Nav, Act::None)] };
                if l.is_empty() {
                    return vec![row('\u{E73E}', "Таких программ нет", "Ни одна программа из Program Files не просит прав администратора", Nav, Act::Back)];
                }
                l.iter()
                    .enumerate()
                    .map(|(n, a)| {
                        let sub = match (&a.bad, a.on) {
                            (Some(s), _) => s.as_str(),
                            (_, true) => "Открывается без вопроса",
                            _ => "Windows спросит один раз, ответьте мышью или клавиатурой",
                        };
                        row('\u{E7EF}', &a.name, sub, if a.bad.is_some() && !a.on { Nav } else { Switch(a.on) }, Act::Admin(n))
                    })
                    .collect()
            }
            Sheet::Music => {
                let mut v = vec![];
                if let Some(t) = &self.music.track {
                    let by = if t.artist.is_empty() { t.app.clone() } else { format!("{}  ·  {}", t.artist, t.app) };
                    v.push(row(if t.playing { '\u{E769}' } else { '\u{E768}' }, &t.title, by, val(if t.playing { "Пауза" } else { "Играть" }), Act::Song(0)));
                    v.push(row('\u{E893}', "Следующая", "", Nav, Act::Song(1)));
                    v.push(row('\u{E892}', "Предыдущая", "", Nav, Act::Song(2)))
                }
                if self.spot.linked {
                    v.push(row('\u{E721}', "Найти музыку", self.spot.say.clone(), Nav, Act::Tunes));
                    v.extend(self.spot.lists.iter().enumerate().map(|(n, c)| row('\u{E8D6}', &c.name, c.sub.clone(), Nav, Act::Tune(n))));
                    v.push(row('\u{E713}', "Подключение Spotify", "", Nav, Act::Open(Sheet::Spotify)))
                } else {
                    v.push(row('\u{E8D6}', "Подключить Spotify", "Плейлисты и поиск прямо в Orbit, сам Spotify останется в фоне", Nav, Act::Open(Sheet::Spotify)))
                }
                v
            }
            Sheet::Spotify if self.spot.linked => vec![
                row('\u{E73E}', "Spotify подключён", self.spot.say.clone(), Nav, Act::Back),
                row('\u{E711}', "Отключить", "Ключ доступа удалится с этого компьютера", Nav, Act::SpotOut),
            ],
            Sheet::Spotify => vec![
                row('\u{E774}', "1. Открыть сайт Spotify для разработчиков", "Войдите там сами и нажмите Create app, имя любое", Nav, Act::Web("https://developer.spotify.com/dashboard".into())),
                row('\u{E8C8}', "2. Скопировать адрес возврата", format!("В поле Redirect URI вставьте {}", crate::spotify::BACK), Nav, Act::SpotCopy),
                row('\u{E77F}', "3. Вставить Client ID", "Отметьте на сайте Web API, сохраните и скопируйте Client ID", val(if self.client.is_empty() { "Не указан" } else { "Сохранён" }), Act::SpotPaste),
                row('\u{E77B}', "4. Войти", if self.spot.say.is_empty() { "Откроется страница Spotify. Пароль Orbit не видит".into() } else { self.spot.say.clone() }, Nav, Act::SpotIn),
            ],
            Sheet::Extra => vec![
                row('\u{E7C4}', "Только Orbit", "Окна Steam видны, только если ждут ответа", Switch(p.solo), Act::Pref("solo")),
                row('\u{E962}', "Тачпад DualSense как мышь", "Касание — щелчок, два пальца — прокрутка и правая кнопка", val(["Нет", "Везде, кроме игр", "Всегда"][p.glass.min(2)]), Act::Pref("glass")),
                row('\u{E768}', "Предлагать продолжить игру", "Хранится один последний кадр. Он удаляется, когда вы заходите в игру", Switch(p.resume), Act::Pref("resume")),
                row('\u{E714}', "Запись последних 30 секунд", "Сжимает видеокарта, хранится в памяти. Сохранить: кнопка PS, значок плёнки", val(["Выключена", "30 кадров", "60 кадров"][p.tape.min(2)]), Act::Pref("tape")),
                row('\u{E9D9}', "FPS и температура поверх игры", "Плашка в углу. В соревновательных играх лучше не включать", Switch(p.meter), Act::Pref("meter")),
                row(
                    '\u{E9CA}',
                    "Температура процессора",
                    match (crate::heat::intel(), crate::heat::driver()) {
                        (false, _) => "Пока только для процессоров Intel",
                        (_, false) => "Нужен драйвер PawnIO с сайта pawnio.eu",
                        _ => "Читает драйвер PawnIO. Windows один раз спросит разрешение",
                    },
                    Switch(p.heat),
                    Act::Pref("heat"),
                ),
                row('\u{E7FC}', "Меню Steam по кнопке PS", "Выключите там «Кнопка Guide открывает Steam»", Nav, Act::Link("steam://settings/controller")),
            ],
            Sheet::Emus => {
                let all = crate::emu::found();
                let mut v: Vec<Row> = all
                    .iter()
                    .map(|f| {
                        let sub = match (f.lost.first(), f.ach) {
                            (Some(d), _) if f.games == 0 => format!("Нет папки {}", d.display()),
                            (_, Some(false)) => "Чтобы получать достижения, войдите в RetroAchievements в самом эмуляторе".into(),
                            _ => f.exe.parent().map_or(String::new(), |p| p.display().to_string()),
                        };
                        let name = if f.kind == crate::emu::Kind::Switch { f.exe.file_stem().unwrap_or_default().to_string_lossy().to_string() } else { f.kind.name().into() };
                        row('\u{E7FC}', &name, sub, val(&format!("игр: {}", f.games)), Act::None)
                    })
                    .collect();
                if v.is_empty() {
                    v.push(row('\u{E7FC}', "Эмуляторы не найдены", "Запустите эмулятор один раз или добавьте его .exe в разделе «Система»", Nav, Act::None))
                }
                v.push(row('\u{E8B7}', "Добавить папку с играми", "Orbit сам разберёт, какой игре какой эмулятор нужен", Nav, Act::Roms));
                v.extend(p.roms.iter().map(|d| row('\u{E74D}', d, "Нажмите, чтобы убрать папку из Orbit. Файлы останутся", Nav, Act::RomsOff(d.clone()))));
                v.push(row('\u{E91B}', "Обложки PS1 и PS2 из интернета", "По номеру диска, с GitHub", Switch(p.covers), Act::Pref("covers")));
                let site = "Откроется страница настроек, нужен раздел с Web API Key";
                v.push(row('\u{E734}', "RetroAchievements: открыть сайт", site, Nav, Act::Web("https://retroachievements.org/settings".into())));
                v.push(row('\u{E77B}', "Вставить имя", "Скопируйте своё имя на сайте и нажмите здесь", val(if self.ra.user.is_empty() { "Не указано" } else { &self.ra.user }), Act::Paste(false)));
                let state = match (self.ra.key.is_empty(), self.ra_ok) {
                    (true, _) => "Не указан",
                    (_, Some(true)) => "Подключён",
                    (_, Some(false)) => "Не подошёл",
                    _ => "Сохранён",
                };
                v.push(row('\u{E8D7}', "Вставить ключ", "Хранится только на этом компьютере, зашифрован Windows", val(state), Act::Paste(true)));
                v
            }
            Sheet::Shelves(i) => {
                let Some(e) = self.lib.get(i) else { return vec![] };
                let b = p.shelf(&e.id);
                let mut v: Vec<Row> = SHELF.iter().enumerate().map(|(n, s)| row(['\u{E768}', '\u{E716}', '\u{E73E}'][n], s, "", Switch(b >> n & 1 == 1), Act::Put(i, 1 << n))).collect();
                v.push(row('\u{ED1A}', "Скрыть из библиотеки", "Останется в папке «Скрытые»", Switch(b & HIDDEN != 0), Act::Put(i, HIDDEN)));
                v
            }
            Sheet::ShotAsk(n) => vec![
                row('\u{E72B}', "Отмена", "", Nav, Act::Back),
                row('\u{E74D}', "Удалить", "Снимок уйдёт в корзину Windows", Nav, Act::DelShot(n)),
            ],
            Sheet::Advice(i) => {
                let Some(e) = self.lib.get(i) else { return vec![] };
                let r = &self.rig;
                let (w, h) = self.want_size();
                let size = if p.want.1 == 0 { format!("{w} × {h}, как у экрана") } else { format!("{w} × {h}") };
                let mut v = vec![
                    row('\u{E916}', "Нужный FPS", "", val(&p.want.0.to_string()), Act::Pref("want-fps")),
                    row('\u{E7F4}', "Разрешение", "", val(&size), Act::Pref("want-size")),
                ];
                match self.tips.get(&e.id) {
                    Some(Some(Ok(f))) => {
                        if let Some((n, fw, fh)) = self.fps.get(&e.id) {
                            v.push(row('\u{E73E}', "Намерено у вас", format!("Среднее за последнюю игру при {fw} × {fh}"), val(&format!("{n} FPS")), Act::None))
                        }
                        v.extend(advice::lines(f, r, (w, h), p.want.0).into_iter().map(|(c, t, x, s)| row(c, t, s, val(&x), Act::None)));
                        let from = match (f.store, f.wiki) {
                            (true, true) => "Магазин Steam и PCGamingWiki (CC BY-NC-SA)",
                            (true, _) => "Магазин Steam",
                            _ => "PCGamingWiki (CC BY-NC-SA)",
                        };
                        let need = if f.rec_gpu.is_empty() { &f.min_gpu } else { &f.rec_gpu };
                        v.push(row('\u{E946}', "Откуда данные", if need.is_empty() { from.into() } else { format!("{from}. Просят {need}") }, Nav, Act::None))
                    }
                    Some(Some(Err(()))) => v.push(row('\u{E783}', "Об этой игре ничего не нашлось", "Нет связи или игры нет в открытых источниках", Nav, Act::None)),
                    _ => v.push(row('\u{E895}', "Ищу сведения об игре…", "", Nav, Act::None)),
                }
                v
            }
            Sheet::Look => vec![
                row('\u{E706}', "Тема", if p.layout > 1 && p.theme == 1 { "Светлая тема есть только у видов «Карточки» и «Консоль»" } else { "" }, val(THEMES[p.theme]), Act::Pref("theme")),
                row('\u{E80A}', "Вид", "", val(LAYOUTS[p.layout]), Act::Pref("layout")),
                if self.three() {
                    row('\u{E790}', "Цвет волны", "", val(xmb::WAVES[p.wave.min(7)].0), Act::Pref("wave"))
                } else {
                    row('\u{E793}', "Подсветка карточки", "", val(["Выкл", "Мягкая", "Яркая"][p.glow.min(2)]), Act::Pref("glow"))
                },
                row('\u{E91B}', "Задний фон", if p.own { "Своя картинка" } else { "Картинка выбранной игры" }, Nav, Act::Open(Sheet::Backdrop)),
                row('\u{E734}', "Кубки", if p.cups == 1 { "Картинки" } else { "Рисует Orbit" }, Nav, Act::Open(Sheet::Cups)),
                row('\u{E714}', "Ролики игр на фоне", "Ролик или кадры из Steam без звука, если задержаться на игре", Switch(p.clips), Act::Pref("clips")),
                row('\u{E706}', "Частицы на фоне", if self.three() || self.two() { "В этом виде движется свой фон" } else { "Только в меню, во время игры их нет" }, val(year::MOTES[p.dust.min(4)]), Act::Pref("dust")),
                row('\u{E7FC}', "Подсветка DualSense", "В цвет обложки, красная при низком заряде. В игре не трогаем", Switch(p.light), Act::Pref("light")),
                row('\u{E7FC}', "Значки кнопок", format!("{}  ·  {}", PADS[p.pads], KEYS[p.keys]), Nav, Act::Open(Sheet::Keys)),
                row('\u{E877}', "Вибрация в меню", "", Switch(p.rumble), Act::Pref("rumble")),
                sounds(),
                row('\u{E714}', "Заставка при запуске", "", val(["Классическая", "Короткая", "Без заставки"][p.intro.min(2)]), Act::Pref("intro")),
                row('\u{E768}', "Показать заставку", "", Nav, Act::Intro),
            ],
            Sheet::Keys => {
                let has = |d: &str| caps::home().join(d).is_dir();
                let mut v = vec![row('\u{E7FC}', "Геймпад", "Какие кнопки показывать в подсказках", val(["Авто", "DualSense", "Xbox"][p.controller.min(2)]), Act::Pref("controller"))];
                if has("PS5") || has("Xbox") {
                    v.push(row('\u{E790}', "Значки геймпада", "Zacksly: PS5 и Xbox Series, CC BY 3.0", val(PADS[p.pads]), Act::Pref("pads")))
                }
                if has("SimpleKeys") {
                    v.push(row('\u{E765}', "Значки клавиатуры", "SimpleKeys. Видны, когда Orbit управляют с клавиатуры", val(KEYS[p.keys]), Act::Pref("keys")))
                }
                v
            }
            Sheet::Output => {
                let o = &self.out;
                let screen = |id: &str| o.screens.iter().find(|s| s.id == id);
                let speaker = |id: &str| o.speakers.iter().find(|s| s.id == id);
                let tv = screen(&p.tv.screen);
                let mut v = vec![];
                if let Some(s) = tv {
                    let sound = speaker(&p.tv.speaker).map_or("звук не меняется".into(), |s| format!("звук: {}", s.name));
                    v.push(row('\u{E7F4}', "Телевизор", format!("Картинка на {}, {sound}", s.name), Switch(s.main), Act::Tv))
                }
                for (n, s) in o.screens.iter().enumerate() {
                    let mut sub = format!("Экран  ·  {}×{}, {} Гц", s.w, s.h, s.hz);
                    if s.hdr == Some(true) {
                        sub += ", HDR"
                    }
                    v.push(row('\u{E7F8}', &s.name, sub, if s.main { val("Главный") } else { Nav }, if s.main { Act::None } else { Act::Screen(n) }))
                }
                if o.off > 0 {
                    v.push(row('\u{E710}', "Включить все экраны", format!("Подключены, но выключены: {}", o.off), Nav, Act::AllScreens))
                }
                for (n, s) in o.speakers.iter().enumerate() {
                    v.push(row('\u{E767}', &s.name, "Звук", if s.main { val("Выбран") } else { Nav }, if s.main { Act::None } else { Act::Speaker(n) }))
                }
                v.push(row('\u{E7F4}', "Второй экран", "Часы, достижения или показатели, пока вы играете", Nav, Act::Open(Sheet::Sides)));
                let none = if p.tv.screen.is_empty() { "Не выбран" } else { "Не подключён" };
                v.push(row('\u{E713}', "Какой экран считать телевизором", "", val(tv.map_or(none, |s| &s.name)), Act::Pref("tv-screen")));
                if !p.tv.screen.is_empty() {
                    v.push(row('\u{E713}', "Куда выводить звук телевизора", "", val(speaker(&p.tv.speaker).map_or("Не менять", |s| &s.name)), Act::Pref("tv-speaker")))
                }
                v
            }
            Sheet::Keep => {
                let left = self.keep.map_or(0, |t| crate::KEEP.saturating_sub(t.elapsed().as_secs()));
                vec![
                    row('\u{E73E}', "Оставить", "", Nav, Act::Keep(true)),
                    row('\u{E7A7}', "Вернуть как было", format!("Само вернётся через {left} с"), Nav, Act::Keep(false)),
                ]
            }
            Sheet::Profile(i) => {
                let Some(e) = self.lib.get(i) else { return vec![] };
                let x = p.profiles.get(&e.id).cloned().unwrap_or_default();
                let same = || val("Не менять");
                let sound = x.speaker.as_ref().map(|id| self.out.speakers.iter().find(|s| s.id == *id).map_or("Не подключён", |s| &s.name));
                let mut v = vec![
                    row('\u{E767}', "Громкость", "", x.volume.map_or(same(), |v| val(&format!("{v}%"))), Act::Prof(i, "volume")),
                    row('\u{E7F5}', "Куда выводить звук", "", sound.map_or(same(), |s| val(s)), Act::Prof(i, "speaker")),
                    row('\u{E7F4}', "Частота экрана", "", x.hz.map_or(same(), |v| val(&format!("{v} Гц"))), Act::Prof(i, "hz")),
                    if self.out.screen().is_some_and(|s| s.hdr.is_some()) {
                        row('\u{E706}', "HDR", "", x.hdr.map_or(same(), |v| val(if v { "Включить" } else { "Выключить" })), Act::Prof(i, "hdr"))
                    } else {
                        row('\u{E706}', "HDR", "Главный экран его не поддерживает", val("Недоступен"), Act::None)
                    },
                    row(
                        '\u{E7FC}',
                        "Фоновые программы",
                        "",
                        val(x.mode.map_or("Как в других играх", |m| ["Ничего не трогать", "Низкий приоритет", "Заморозка"][m.min(2)])),
                        Act::Prof(i, "mode"),
                    ),
                    row('\u{E71D}', "Не приостанавливать с этой игрой", if x.awake.is_empty() { String::new() } else { format!("Выбрано: {}", x.awake.len()) }, Nav, Act::Open(Sheet::GameApps(i))),
                ];
                if self.banned.0 == e.id && self.banned.1 {
                    v.push(row('\u{E7FC}', "Геймпад как мышь и клавиатура", "В игре есть античит: за подмену ввода могут заблокировать", val("Недоступно"), Act::None))
                } else {
                    v.push(row('\u{E7FC}', "Геймпад как мышь и клавиатура", "Для игр без поддержки геймпада. В сетевых играх не включайте", val(crate::keys::MODES[x.mouse.min(2)]), Act::Prof(i, "mouse")));
                    if x.mouse > 0 {
                        v.push(row('\u{E765}', "Кнопки", if x.keys.is_empty() { "Обычная раскладка" } else { "Своя раскладка" }, Nav, Act::Open(Sheet::Binds(i))));
                        v.push(row('\u{E962}', "Скорость мыши", "", val(crate::keys::PACES[x.pace.min(2)]), Act::Prof(i, "pace")))
                    }
                }
                if x != Profile::default() {
                    v.push(row('\u{E7A7}', "Сбросить профиль", "", Nav, Act::ProfReset(i)))
                }
                v
            }
            Sheet::GameApps(i) => {
                let Some(e) = self.lib.get(i) else { return vec![] };
                let mine = p.profiles.get(&e.id).map(|x| x.awake.clone()).unwrap_or_default();
                let mut v: Vec<Row> = self
                    .apps
                    .iter()
                    .filter(|g| !g.keep)
                    .map(|g| {
                        let n = g.name.to_lowercase();
                        let always = p.awake.contains(&n);
                        row(
                            '\u{E7AC}',
                            &g.name,
                            if always { "Работает во время любой игры".into() } else { format!("{} МБ", g.mb) },
                            if always { val("Всегда") } else { Switch(mine.contains(&n)) },
                            if always { Act::None } else { Act::ProfAwake(i, n) },
                        )
                    })
                    .collect();
                if v.is_empty() {
                    v.push(row('\u{E7AC}', "Лишних программ сейчас нет", "", Nav, Act::Back))
                }
                v
            }
            Sheet::Backdrop => {
                let mut v = vec![
                    row('\u{E91B}', "Своя картинка на фоне", "Видна вместо картинок игр", Switch(p.own), Act::Pref("own")),
                    row('\u{E8B9}', if p.wall.is_empty() { "Выбрать картинку" } else { "Выбрать другую картинку" }, "", Nav, Act::Open(Sheet::Gallery(Pick::Wall))),
                ];
                if let Some(i) = self.cur() {
                    v.push(row('\u{E7FC}', "Фон только для одной игры", &self.lib[i].name, Nav, Act::Open(Sheet::Gallery(Pick::Game(i)))));
                    if p.backgrounds.contains_key(&self.lib[i].id) {
                        v.push(row('\u{E7A7}', "Вернуть исходный фон игры", &self.lib[i].name, Nav, Act::WallReset(i)))
                    }
                }
                v
            }
            Sheet::Cups => {
                let mut v = vec![row('\u{E734}', "Вид кубков", "", val(["Рисует Orbit", "Картинки"][p.cups.min(1)]), Act::Pref("cups"))];
                if p.cups == 1 {
                    let mine = |n: usize| self.cups[n].as_ref().is_some_and(|p| p.starts_with(dir()));
                    for (n, name) in CUPS.iter().enumerate() {
                        let sub = if mine(n) { "Выбрана вами" } else if self.cups[n].is_some() { "Из папки «Кубки»" } else { "Картинки нет, рисует Orbit" };
                        v.push(row(' ', name, sub, Cup(n), Act::Open(Sheet::Gallery(Pick::Cup(n)))))
                    }
                    if (0..5).any(mine) {
                        v.push(row('\u{E7A7}', "Вернуть картинки из папки «Кубки»", "", Nav, Act::CupsReset))
                    }
                }
                v
            }
            Sheet::Startup => {
                let extra = self.boot.iter().filter(|i| i.on && !i.keep).count();
                let mut v = vec![
                    row(
                        '\u{E770}',
                        "Orbit вместо рабочего стола",
                        if self.shell_on {
                            "Windows сразу открывает Orbit, лишнее не запускается"
                        } else {
                            "Сейчас Windows запускается как обычно"
                        },
                        Switch(self.shell_on),
                        Act::Shell,
                    ),
                    row('\u{E7B5}', "Открывать Orbit при входе", "Поверх обычного рабочего стола", Switch(self.auto_on), Act::Autorun),
                    row(
                        '\u{E74D}',
                        "Отключить лишний автозапуск",
                        if extra > 0 {
                            format!("Сейчас включено лишних: {extra}")
                        } else {
                            "Лишних записей нет".into()
                        },
                        Nav,
                        Act::BootClean,
                    ),
                ];
                if !p.parked.is_empty() {
                    v.push(row(
                        '\u{E7A7}',
                        "Вернуть отключённое",
                        format!("Записей: {}", p.parked.len()),
                        Nav,
                        Act::BootRestore,
                    ))
                }
                for (n, i) in self.boot.iter().enumerate() {
                    let mut sub = if i.keep { "Нужное: защита, звук, сеть или устройства" } else { "Лишнее" }.to_string();
                    if i.admin() {
                        sub += "  ·  нужны права администратора"
                    }
                    v.push(row(if i.keep { '\u{EA18}' } else { '\u{E7AC}' }, &i.title(), sub, Switch(i.on), Act::Boot(n)))
                }
                v
            }
            Sheet::Strict => {
                let (stop, back) = self.pending();
                let mut v = vec![
                    row(
                        '\u{EA18}',
                        "Строгий режим",
                        if p.strict { "Выключите, чтобы вернуть всё как было" } else { "Работают только Windows, антивирус и вентиляторы" },
                        Switch(p.strict),
                        Act::Strict,
                    ),
                    row('\u{E705}', "Оставлять VPN и прокси", "Нужно, если интернет или игры работают через них", Switch(p.vpn), Act::Vpn),
                    row('\u{E950}', "Отключать лишнее в самой Windows", "Телеметрия, индексация, виджеты, карты, функции ИИ", Switch(p.lean), Act::Lean),
                ];
                if p.strict && stop + back > 0 {
                    v.push(row(
                        '\u{E73E}',
                        "Применить изменения",
                        format!("Остановить: {stop}, вернуть: {back}  ·  нужны права администратора"),
                        Nav,
                        Act::StrictApply,
                    ))
                }
                for (n, i) in self.svc.iter().enumerate() {
                    use services::Class::*;
                    let on = self.allowed(i);
                    let task = i.raw.id.starts_with('T');
                    let what = match i.class {
                        Virus => "Антивирус",
                        Fan => "Управление вентиляторами",
                        Driver => "Драйвер устройства",
                        Game => "Нужна играм или геймпаду",
                        Net => "VPN или прокси",
                        Device => "Программа устройства",
                        System => "Часть Windows",
                        Extra if task => "Задача по расписанию",
                        Extra => "Сторонняя служба",
                    };
                    let mut sub = what.to_string();
                    let own = services::spare(&i.raw.id);
                    let h = own.map_or_else(|| services::hint(&i.raw.id, &i.raw.path), |o| o.1);
                    if !i.fixed() && !h.is_empty() {
                        sub = h.into()
                    }
                    if i.parked {
                        sub += "  ·  отключено"
                    }
                    let name = i.raw.title.split("-S-1-5").next().unwrap_or_default().split("_{").next().unwrap_or_default();
                    let name = own.map_or(name, |o| o.0);
                    v.push(row(
                        if i.fixed() { '\u{EA18}' } else if task { '\u{E823}' } else { '\u{E9F5}' },
                        name,
                        sub,
                        if i.fixed() { val("Нужно") } else { Switch(on) },
                        if i.fixed() { Act::None } else { Act::Allow(n) },
                    ))
                }
                v
            }
            Sheet::StrictAsk => {
                let net = self.svc.iter().filter(|i| i.class == services::Class::Net && !i.fixed() && !p.allow.contains(&i.raw.id)).count();
                let all = self.svc.iter().filter(|i| !i.fixed() && !p.allow.contains(&i.raw.id) && (p.lean || i.class != services::Class::System)).count();
                vec![
                    row('\u{E73E}', "Включить", format!("Отключить служб и задач: {all}, вместе с VPN и прокси"), Nav, Act::StrictDo(false)),
                    row('\u{E705}', "Включить, но оставить VPN и прокси", format!("Отключить служб и задач: {}", all - net.min(all)), Nav, Act::StrictDo(true)),
                    row('\u{E72B}', "Отмена", "", Nav, Act::Back),
                ]
            }
            Sheet::Apps => {
                let mut v = vec![mode()];
                for g in &self.apps {
                    let name = g.name.to_lowercase();
                    let stop = !g.keep && !p.awake.contains(&name);
                    v.push(row(
                        if g.keep {
                            '\u{EA18}'
                        } else if stop {
                            '\u{E769}'
                        } else {
                            '\u{E768}'
                        },
                        &g.name,
                        format!(
                            "{}  ·  {} МБ",
                            if g.keep {
                                "Не трогаем: защита, сеть, устройства или лаунчер"
                            } else if stop {
                                "Приостанавливается во время игры"
                            } else {
                                "Продолжает работать"
                            },
                            g.mb
                        ),
                        if g.keep { val("Нужно") } else { Switch(!stop) },
                        if g.keep { Act::None } else { Act::Awake(name) },
                    ))
                }
                v
            }
            Sheet::Power => vec![
                row('\u{E708}', "Сон", "", Nav, Act::Power(0)),
                row('\u{E777}', "Перезагрузить", "", Nav, Act::Power(1)),
                row('\u{E7E8}', "Выключить компьютер", "", Nav, Act::Power(2)),
                row('\u{E7F4}', "Рабочий стол", "", Nav, Act::Desktop),
                row('\u{E73F}', "Свернуть Orbit в фон", "Кнопка PS вернёт меню, лишние программы работают экономно", Nav, Act::Quiet),
                row('\u{E711}', "Закрыть Orbit", "", Nav, Act::Quit),
            ],
            Sheet::ShellAsk => vec![
                row('\u{E73E}', "Включить", "Сработает при следующем входе в Windows", Nav, Act::ShellDo(true)),
                row('\u{E74D}', "Включить и отключить лишний автозапуск", "Можно вернуть одной кнопкой", Nav, Act::ShellDo(false)),
                row('\u{E72B}', "Отмена", "", Nav, Act::Back),
            ],
            Sheet::Guides(i) => {
                let Some(e) = self.lib.get(i) else { return vec![] };
                if self.mons.len() < 2 && !self.preview {
                    return vec![row('\u{E7F4}', "Второй экран не подключён", "Гайд открывается на соседнем мониторе", Nav, Act::None)];
                }
                let mut v: Vec<Row> = crate::web::PAGES.iter().enumerate().filter(|x| x.0 > 0 || crate::web::saved(&e.id)).map(|(n, x)| row(x.1, x.0, x.2, Nav, Act::Guide(i, Some(n)))).collect();
                if crate::web::open() {
                    v.push(row('\u{E711}', "Убрать со второго экрана", "Место запомнится", Nav, Act::Guide(i, None)))
                }
                v
            }
            Sheet::More(i) => {
                let Some(e) = self.lib.get(i) else { return vec![] };
                let mut v = vec![];
                if e.game {
                    v.push(row('\u{E7FC}', "Страница игры", "", Nav, Act::Game(i)));
                    let b = p.shelf(&e.id);
                    let list: Vec<&str> = SHELF.iter().enumerate().filter(|x| b >> x.0 & 1 == 1).map(|x| *x.1).collect();
                    let sub = if b & HIDDEN != 0 { "Скрыта".into() } else if list.is_empty() { "Прохожу, с друзьями, пройдено, скрыть".into() } else { list.join(", ") };
                    v.push(row('\u{E8B7}', "Папки", sub, Nav, Act::Open(Sheet::Shelves(i))));
                    v.push(row('\u{E9D9}', "Настройки графики под FPS", "Что поставить, чтобы получить 60, 120, 144…", Nav, Act::Open(Sheet::Advice(i))));
                }
                if e.game {
                    v.push(row('\u{E736}', "Гайды на втором экране", "Прохождение, карта или видео рядом с игрой", Nav, Act::Open(Sheet::Guides(i))));
                    v.push(row('\u{E823}', "За сколько проходят", "HowLongToBeat в браузере", Nav, Act::Web(advice::how_long(&e.name))));
                    if !e.absent {
                        v.push(row('\u{EDA2}', "Удалить", "", Nav, Act::Open(Sheet::Drop(i))))
                    }
                }
                if e.absent {
                    v.push(row('\u{E896}', self.verb(i), if e.app > 0 { "Steam скачает её в фоне" } else { "Откроется окно Epic Games" }, Nav, Act::Launch(i)))
                } else if e.game {
                    let has = p.profiles.contains_key(&e.id);
                    v.push(row('\u{E713}', "Профиль игры", if has { "Настроен" } else { "Громкость, частота экрана, HDR и фоновые программы" }, Nav, Act::Open(Sheet::Profile(i))));
                }
                v.push(row('\u{E734}', "В избранном", "", Switch(p.favorites.contains(&e.id)), Act::Star(i)));
                if !e.absent {
                    v.push(row('\u{E8AB}', if e.game { "Перенести в программы" } else { "Перенести в игры" }, "", Nav, Act::Swap(i)));
                }
                if let Some(t) = self.running(i) {
                    v.push(row('\u{E711}', "Закрыть", "Несохранённое может пропасть", Nav, Act::End(t.h)))
                }
                v.push(row('\u{E91B}', "Выбрать свой фон", "", Nav, Act::Open(Sheet::Gallery(Pick::Game(i)))));
                if p.backgrounds.contains_key(&e.id) {
                    v.push(row('\u{E7A7}', "Вернуть исходный фон", "", Nav, Act::WallReset(i)));
                }
                v
            }
            _ => vec![],
        }
    }
    pub fn known(&self, i: usize) -> crate::steam::Info {
        self.info.get(&self.ikey(i)).map(|x| (**x).clone()).unwrap_or_default()
    }
    pub fn tone(&self) -> C {
        self.wave_hue()
    }
    fn title_of(&self, s: Sheet) -> (String, &'static str) {
        match s {
            Sheet::Quick => (clock(), ""),
            Sheet::Running => ("Запущено сейчас".into(), ""),
            Sheet::Get(app) => (self.ware_name(app), "Этой игры пока нет в списке ваших покупок"),
            Sheet::Epic => ("Epic Games".into(), "Вход и оплату вы подтверждаете сами на сайте Epic"),
            Sheet::Loads => ("Загрузки".into(), "Качает сам Steam в фоне. Пока Steam перезапускается, играть в его игры нельзя"),
            Sheet::Load(app) => (self.loads.iter().find(|l| l.app == app).map_or("Загрузка".into(), |l| l.name.clone()), ""),
            Sheet::Put(i) => (self.lib.get(i).map_or(String::new(), |e| e.name.clone()), "Скачает Steam в фоне. Если он открыт, то перезапустится"),
            Sheet::Admin => ("Права администратора".into(), "Только из Program Files. Геймпад в их окнах не работает"),
            Sheet::Music => ("Музыка".into(), ""),
            Sheet::Spotify => ("Spotify".into(), "Нужна подписка Premium: без неё Spotify не разрешает включать музыку из других программ"),
            Sheet::Task(h) => (self.run.iter().find(|t| t.h == h).map_or(String::new(), |t| t.title.clone()), ""),
            Sheet::System => ("Система".into(), ""),
            Sheet::Look => ("Оформление".into(), ""),
            Sheet::Disk => ("Место на диске".into(), "Выберите игру, чтобы удалить её"),
            Sheet::Drop(i) => {
                (format!("Удалить {}?", self.lib.get(i).map_or("", |e| &e.name)), "Вместе с игрой могут пропасть сохранения, если их нет в облаке Steam")
            }
            Sheet::Binds(_) => ("Кнопки".into(), "Влево и вправо меняют клавишу. Кнопка PS, как всегда, открывает панель"),
            Sheet::Update => ("Обновление Orbit".into(), "Настройки, обложки и снимки не меняются"),
            Sheet::Sides => ("Второй экран".into(), "Create + треугольник (View + Y) переводит туда геймпад и обратно, в том числе в игре"),
            Sheet::Toasts => ("Уведомления".into(), "После каждого изменения показывается пример"),
            Sheet::Backdrop => ("Задний фон".into(), ""),
            Sheet::Cups => ("Кубки".into(), "Любую картинку можно заменить своей: выберите строку"),
            Sheet::Keys => ("Значки кнопок".into(), "Подсказки внизу экрана меняются сразу"),
            Sheet::Output => ("Экран и звук".into(), ""),
            Sheet::Keep => ("Оставить этот экран?".into(), ""),
            Sheet::Profile(i) => (self.lib.get(i).map_or(String::new(), |e| e.name.clone()), "Включается вместе с игрой. После возврата в Orbit всё становится как было"),
            Sheet::GameApps(_) => ("Не приостанавливать".into(), "Эти программы продолжат работать только с этой игрой"),
            Sheet::Startup => ("Запуск Windows".into(), ""),
            Sheet::Apps => ("Фоновые программы".into(), "Процессы Windows сюда не входят и никогда не затрагиваются"),
            Sheet::Strict => ("Только Windows".into(), "Включите то, что должно работать. Защита, сеть и звук не затрагиваются"),
            Sheet::StrictAsk => (
                "Оставить только Windows?".into(),
                "Остановятся сторонние службы, обновления и автозапуск. Autodesk и Office могут попросить свою службу обратно: её можно включить в этом же разделе. Возврат одним переключателем",
            ),
            Sheet::Power => ("Питание".into(), ""),
            Sheet::Extra => ("Геймпад, окна, снимки и FPS".into(), "Снимок делает квадрат / X в панели поверх игры. Он появится на странице этой игры"),
            Sheet::Shelves(i) => (self.lib.get(i).map_or(String::new(), |e| e.name.clone()), "Папки открываются в «Вся библиотека», курки L2 и R2"),
            Sheet::Emus => ("Эмуляторы".into(), "Списки игр берутся из настроек самих эмуляторов, Orbit в них ничего не меняет"),
            Sheet::ShotAsk(_) => ("Удалить снимок?".into(), ""),
            Sheet::Advice(i) => (self.lib.get(i).map_or(String::new(), |e| e.name.clone()), "Оценка, а не точный замер. Влево и вправо меняют цель"),
            Sheet::ShellAsk => (
                "Orbit вместо рабочего стола?".into(),
                "Windows откроет Orbit вместо Проводника. Рабочий стол запускается из Orbit в любой момент. Удерживайте Shift при входе, чтобы открыть обычный рабочий стол",
            ),
            Sheet::Guides(i) => (self.lib.get(i).map_or(String::new(), |e| e.name.clone()), "В игре гайд открывается из меню по кнопке PlayStation"),
            Sheet::More(i) => (self.lib.get(i).map_or(String::new(), |e| e.name.clone()), ""),
            _ => (String::new(), ""),
        }
    }
    fn matches(&self) -> Vec<usize> {
        if self.tune {
            return (0..self.spot.found.len()).collect();
        }
        if self.seek {
            return (0..self.shop.found.len()).collect();
        }
        let q = self.query.trim().to_lowercase();
        let mut v: Vec<usize> = (0..self.lib.len())
            .filter(|i| self.lib[*i].name.to_lowercase().contains(&q))
            .collect();
        v.sort_by_key(|i| (!self.lib[*i].name.to_lowercase().starts_with(&q), !self.lib[*i].game));
        v
    }
    fn keys(&self) -> Vec<char> {
        if self.ru { RU } else { EN }.chars().collect()
    }
    fn open(&mut self, s: Sheet) {
        match s {
            Sheet::Search => {
                self.query.clear();
                self.tune = false;
                self.seek = false;
                self.ki = 10;
                self.picking = false
            }
            Sheet::Admin if !self.preview => self.find_progs(),
            Sheet::Put(_) => self.places = if self.preview { vec![("C:\\Program Files (x86)\\Steam".into(), 305 << 30), ("D:\\Steam".into(), 542 << 30)] } else { crate::depot::places() },
            Sheet::Shop if !self.preview => self.cmds.push(Cmd::Shop(crate::shop::Job::Front)),
            Sheet::Music if !self.preview => self.cmds.push(Cmd::Spot(crate::spotify::Job::Lists)),
            Sheet::Spotify if !self.preview => self.client = crate::spotify::client(),
            Sheet::Startup if !self.preview => self.boot_refresh(),
            Sheet::Strict if !self.preview => self.svc = services::items(&mut services::Real),
            Sheet::Apps if !self.preview => self.apps = background(),
            Sheet::Library => {
                self.shelf = 0;
                self.swipe.set(0.);
                self.spots = Default::default();
                self.fill();
                if self.ids.is_empty() && self.tab != 0 {
                    return;
                }
            }
            Sheet::Advice(i) => self.ask_tips(i),
            Sheet::Gallery(_) => self.photos = pictures(),
            Sheet::Profile(i) => {
                self.out = Outputs::read();
                if let Some(e) = self.lib.get(i).filter(|e| self.banned.0 != e.id) {
                    self.banned = (e.id.clone(), crate::keys::guarded(e))
                }
            }
            Sheet::Disk if !self.preview => {
                let (tx, rx) = std::sync::mpsc::channel();
                let list = self.lib.iter().filter(|e| e.game && !e.absent).map(|e| (e.id.clone(), e.app, e.dir.clone())).collect();
                std::thread::spawn(move || tx.send(crate::disk::measure(list)));
                self.room_rx = Some(rx)
            }
            Sheet::System | Sheet::Update => self.vers = (crate::update::ready(), crate::update::old()),
            Sheet::Output => self.out = Outputs::read(),
            Sheet::Guides(_) => self.mons = crate::multi::all(),
            Sheet::Toasts | Sheet::Sides => (self.out, self.mons) = (Outputs::read(), crate::multi::all()),
            Sheet::GameApps(_) if !self.preview => self.apps = background(),
            Sheet::Stats => self.count(),
            _ => {}
        }
        let at = if s == Sheet::Library { self.pos.min(self.ids.len().saturating_sub(1)) } else { 0 };
        if self.stack.is_empty() {
            self.sheet.set(0.);
        }
        self.sheet.v = self.sheet.v.min(0.55);
        self.sheet.to = 1.;
        self.closing = None;
        self.stack.push((s, at));
        self.lscroll.set(0.);
        self.sound(3);
    }
    fn close(&mut self) {
        if let Some((s, _)) = self.stack.pop() {
            self.lscroll.set(0.);
            if s == Sheet::Keep && self.keep.take().is_some() {
                self.cmds.push(Cmd::Keep(false))
            }
            if matches!(s, Sheet::Gallery(_)) {
                // превью больше не нужны
                let old: Vec<String> = self.photos.iter().map(|p| thumb(p)).collect();
                for k in old {
                    self.pics.remove(&k);
                    self.load.forget(&k)
                }
            }
            let shop = |s: &Sheet| matches!(s, Sheet::Shop | Sheet::Ware(_)) || *s == Sheet::Search && self.seek;
            if shop(&s) && !self.stack.iter().any(|x| shop(&x.0)) {
                // картинки магазина больше не нужны
                let old: Vec<String> = self.pics.keys().filter(|k| k.starts_with(market::PICS)).cloned().collect();
                for k in old {
                    self.pics.remove(&k);
                    self.load.forget(&k)
                }
            }
            if self.stack.is_empty() {
                self.closing = Some(s);
                self.sheet.to = 0.
            } else {
                self.sheet.v = 0.7
            }
        }
    }
    fn close_all(&mut self) {
        while !self.stack.is_empty() {
            self.close()
        }
    }

    /// Спрашивает, видно ли картинку на новом экране
    pub fn ask_keep(&mut self) {
        self.close_all();
        self.keep = Some(std::time::Instant::now());
        self.open(Sheet::Keep)
    }
    /// Прежний экран вернулся сам
    pub fn keep_over(&mut self) {
        self.keep = None;
        if matches!(self.stack.last(), Some((Sheet::Keep, _))) {
            self.close()
        }
        self.out = Outputs::read()
    }
    /// Достижения всех игр считаются в стороне: файлов может быть больше сотни
    fn count(&mut self) {
        self.sync_log();
        if self.sum.is_some() || self.sum_rx.is_some() {
            return;
        }
        let Some(s) = self.steam.clone() else {
            self.sum = Some(Default::default());
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(stats::collect(&s)));
        self.sum_rx = Some(rx)
    }
    fn want_size(&self) -> (u32, u32) {
        let own = (self.rig.w.max(1280), self.rig.h.max(720));
        advice::SIZES.get((self.p.want.1 as usize).wrapping_sub(1)).copied().unwrap_or(own)
    }
    /// Сведения об игре запрашиваются, только когда открыт раздел советов
    fn ask_tips(&mut self, i: usize) {
        if !self.preview {
            self.rig = advice::Rig::read()
        }
        let e = &self.lib[i];
        let (id, app, name) = (e.id.clone(), e.app, e.name.clone());
        if self.preview || self.tips.get(&id).is_some_and(|t| !matches!(t, Some(Err(())))) {
            return;
        }
        self.tips.insert(id.clone(), None);
        let tx = self.tips_ch.0.clone();
        std::thread::spawn(move || {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            }
            let _ = tx.send((id, advice::fetch(app, &name).ok_or(())));
        });
    }
    /// Среднее время в игре спрашивается один раз в месяц
    fn ask_span(&mut self, i: usize) {
        let app = self.lib[i].app;
        if self.preview || app == 0 || self.spans.contains_key(&app) {
            return;
        }
        self.spans.insert(app, None);
        let tx = self.spans_ch.0.clone();
        std::thread::spawn(move || tx.send((app, advice::span(app))));
    }
    /// Достижения с RetroAchievements обновляются не чаще раза в пять минут
    fn ask_retro(&mut self, i: usize) {
        let e = self.lib[i].clone();
        let new = self.retro.get(&e.id).is_none_or(|t| self.t - t > 300.);
        if self.preview || cfg!(test) || !new || !self.ra.ready() || !e.emu.as_ref().is_some_and(|g| g.retro()) {
            return;
        }
        self.retro.insert(e.id.clone(), self.t);
        let tx = self.emu_ch.0.clone();
        std::thread::spawn(move || {
            crate::emu::fetch(&e);
            let _ = tx.send(Emu::Ach(e.id));
        });
    }
    /// Недостающие обложки скачиваются по одной
    fn ask_covers(&self) {
        let v: Vec<Entry> = self.lib.iter().filter(|e| e.emu.is_some() && e.art.as_os_str().is_empty()).cloned().collect();
        if v.is_empty() || !self.p.covers || self.preview || cfg!(test) {
            return;
        }
        let tx = self.emu_ch.0.clone();
        std::thread::spawn(move || {
            for e in v {
                if let Some(p) = crate::emu::cover(&e) {
                    let _ = tx.send(Emu::Art(e.id, p));
                }
            }
        });
    }
    fn heard(&mut self, m: Emu) {
        let find = |u: &Self, id: &str| u.lib.iter().position(|e| e.id == id);
        match m {
            Emu::Ach(id) => {
                if let Some(i) = find(self, &id) {
                    let k = self.ikey(i);
                    self.info.remove(&k);
                }
            }
            Emu::Art(id, p) => {
                if let Some(i) = find(self, &id) {
                    self.lib[i].art = p;
                    for k in [format!("a{i}"), format!("i{i}")] {
                        self.pics.remove(&k);
                        self.load.forget(&k)
                    }
                }
            }
            Emu::Check(r) => {
                self.ra_ok = Some(r.is_ok());
                self.info.clear();
                self.retro.clear();
                self.note(match r {
                    Ok(n) => format!("RetroAchievements подключён. Очков: {n}"),
                    Err(s) => s.into(),
                })
            }
        }
    }
    /// Имя или ключ вставляются из буфера обмена
    fn paste(&mut self, key: bool) {
        let s = crate::emu::pasted();
        let ok = if key { crate::emu::good_key(&s) } else { crate::emu::good_user(&s) };
        if !ok {
            return self.note(if key { "В буфере нет ключа. Скопируйте его на странице сайта" } else { "В буфере нет имени. Скопируйте его на сайте" });
        }
        if key {
            self.ra.key = s
        } else {
            self.ra.user = s
        }
        self.ra.save();
        self.ra_ok = None;
        if !self.ra.ready() {
            return self.note(if key { "Ключ сохранён. Теперь вставьте имя" } else { "Имя сохранено. Теперь вставьте ключ" });
        }
        self.note("Проверяю связь с RetroAchievements…");
        let (a, tx) = (self.ra.clone(), self.emu_ch.0.clone());
        std::thread::spawn(move || tx.send(Emu::Check(crate::emu::check(&a))));
    }
    fn cells_of(&self) -> Vec<Cell> {
        let Some(s) = &self.sum else { return vec![] };
        let ach = |v: &[stats::Item]| v.iter().cloned().map(Cell::Ach).collect::<Vec<_>>();
        match self.stab {
            0 => s.games.iter().cloned().map(Cell::Game).collect(),
            1 => ach(&s.rare),
            2 => ach(&s.near),
            4 => vec![],
            _ => {
                let w = self.log.week(day(now()));
                let mut v: Vec<Cell> = w.games.into_iter().map(|(k, n, m)| {
                    let i = self.lib.iter().position(|e| stats::key(e) == k);
                    Cell::Play(i.map_or(n, |i| self.lib[i].name.clone()), m, i)
                }).collect();
                v.extend(ach(&s.week));
                v
            }
        }
    }
    fn profile(&mut self, i: usize, k: &str, d: i32) {
        /// Перебирает «не менять» и значения списка по кругу
        fn turn<T: Clone + PartialEq>(v: &mut Option<T>, list: &[T], d: i32) {
            let at = v.as_ref().and_then(|x| list.iter().position(|y| y == x)).map_or(0, |n| n as i32 + 1);
            let n = (at + d).rem_euclid(list.len() as i32 + 1);
            *v = (n > 0).then(|| list[n as usize - 1].clone())
        }
        let id = self.lib[i].id.clone();
        let mut x = self.p.profiles.remove(&id).unwrap_or_default();
        match k {
            "volume" => turn(&mut x.volume, &(1..=10).map(|v| v * 10).collect::<Vec<_>>(), d),
            "speaker" => turn(&mut x.speaker, &self.out.speakers.iter().map(|s| s.id.clone()).collect::<Vec<_>>(), d),
            "hz" => turn(&mut x.hz, &self.out.rates.clone(), d),
            "hdr" => turn(&mut x.hdr, &[true, false], d),
            "mode" => turn(&mut x.mode, &[0, 1, 2], d),
            "mouse" => x.mouse = (x.mouse as i32 + d).rem_euclid(3) as usize,
            "pace" => x.pace = (x.pace as i32 + d).rem_euclid(3) as usize,
            _ => {}
        }
        self.set_profile(id, x);
        self.sound(1)
    }
    fn set_profile(&mut self, id: String, x: Profile) {
        if x == Profile::default() {
            self.p.profiles.remove(&id);
        } else {
            self.p.profiles.insert(id, x);
        }
        self.save()
    }

    // ---------- действия ----------
    fn pref(&mut self, k: &str, d: i32) {
        let cyc = |v: &mut usize, n: usize| *v = (*v as i32 + d).rem_euclid(n as i32) as usize;
        match k {
            "theme" => cyc(&mut self.p.theme, 2),
            "own" => {
                if !self.p.own && !Path::new(&self.p.wall).is_file() {
                    return self.open(Sheet::Gallery(Pick::Wall));
                }
                self.p.own ^= true
            }
            "cups" => {
                cyc(&mut self.p.cups, 2);
                self.find_cups()
            }
            "layout" => {
                cyc(&mut self.p.layout, LAYOUTS.len());
                (self.ti, self.pi, self.di) = (0, 0, 0);
                self.zone = Zone::Rail;
                self.pos = self.pos.min(self.ids.len().saturating_sub(1));
                self.scroll.set(self.pos as f32);
                self.cross_sync()
            }
            "skin" | "spot" | "zoom" | "tint" | "stay" | "chime" | "toast-on" => {
                match k {
                    "skin" => cyc(&mut self.p.skin, skin::SKINS.len()),
                    "spot" => cyc(&mut self.p.spot, 7),
                    "zoom" => cyc(&mut self.p.zoom, 4),
                    "tint" => cyc(&mut self.p.tint, 7),
                    "stay" => cyc(&mut self.p.stay, 4),
                    "chime" => self.p.chime ^= true,
                    _ => {
                        let mut n = self.mons.iter().position(|m| m.gdi == self.p.toast_on).map_or(0, |n| n + 1);
                        cyc(&mut n, self.mons.len() + 1);
                        self.p.toast_on = if n == 0 { String::new() } else { self.mons[n - 1].gdi.clone() }
                    }
                }
                self.cmds.push(Cmd::Toast)
            }
            "tape" => cyc(&mut self.p.tape, 3),
            "motion" => cyc(&mut self.p.motion, 3),
            "dust" => cyc(&mut self.p.dust, 5),
            "light" => self.p.light ^= true,
            "wave" => cyc(&mut self.p.wave, xmb::WAVES.len()),
            "nap" => crate::nap::turn(d, !self.loads.is_empty()),
            "glow" => cyc(&mut self.p.glow, 3),
            "intro" => cyc(&mut self.p.intro, 3),
            "volume" => cyc(&mut self.p.volume, 5),
            "controller" => cyc(&mut self.p.controller, 3),
            "pads" => cyc(&mut self.p.pads, PADS.len()),
            "keys" => cyc(&mut self.p.keys, KEYS.len()),
            "clips" => {
                self.p.clips ^= true;
                self.clip_was = 0
            }
            "tv-screen" => {
                let v: Vec<String> = std::iter::once(String::new()).chain(self.out.screens.iter().map(|s| s.id.clone())).collect();
                let at = v.iter().position(|x| *x == self.p.tv.screen).unwrap_or(0) as i32;
                self.p.tv.screen = v[(at + d).rem_euclid(v.len() as i32) as usize].clone();
                // строк стало больше или меньше: фокус остаётся на этой же
                self.save();
                if let Some(n) = self.rows().iter().position(|r| r.act == Act::Pref("tv-screen")) {
                    self.top_sel(n)
                }
            }
            "tv-speaker" => {
                let v: Vec<String> = std::iter::once(String::new()).chain(self.out.speakers.iter().map(|s| s.id.clone())).collect();
                let at = v.iter().position(|x| *x == self.p.tv.speaker).unwrap_or(0) as i32;
                self.p.tv.speaker = v[(at + d).rem_euclid(v.len() as i32) as usize].clone()
            }
            "mode" => cyc(&mut self.p.mode, 3),
            "trophies" => self.p.trophies ^= true,
            "meter" => self.p.meter ^= true,
            "solo" => self.p.solo ^= true,
            "glass" => cyc(&mut self.p.glass, 3),
            "covers" => {
                self.p.covers ^= true;
                self.ask_covers()
            }
            "heat" => return self.heat_flip(),
            "resume" => {
                self.p.resume ^= true;
                if !self.p.resume {
                    self.last = None;
                    if !self.preview {
                        shot::forget()
                    }
                }
            }
            "want-fps" => {
                let v = advice::RATES;
                let at = v.iter().position(|x| *x == self.p.want.0).unwrap_or(2) as i32 + d;
                self.p.want.0 = v[at.rem_euclid(v.len() as i32) as usize]
            }
            "want-size" => self.p.want.1 = (self.p.want.1 as i32 + d).rem_euclid(advice::SIZES.len() as i32 + 1) as u32,
            "sort" => {
                let id = self.lids.get(self.stack.last().map_or(0, |s| s.1)).map(|i| self.lib[*i].id.clone());
                cyc(&mut self.p.sort, 3);
                let was = self.item().map(|e| e.id.clone());
                self.filter_tab(self.tab);
                if let Some(n) = self.ids.iter().position(|i| Some(&self.lib[*i].id) == was.as_ref()) {
                    self.pos = n;
                    self.scroll.set(n as f32)
                }
                self.fill();
                let at = self.lids.iter().position(|i| Some(&self.lib[*i].id) == id.as_ref()).unwrap_or(0);
                self.top_sel(at)
            }
            "rumble" => self.p.rumble ^= true,
            _ => {}
        }
        self.save();
        self.sound(1);
    }
    /// Свои картинки лежат в данных Orbit, остальные — в папке «Кубки» рядом с программой
    fn find_cups(&mut self) {
        let mine = dir().join("Cups");
        let near = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("Кубки"))).unwrap_or_default();
        let on = self.p.cups == 1;
        self.cups = std::array::from_fn(|n| if on { named(&mine, &n.to_string()).or_else(|| named(&near, CUPS[n])) } else { None });
        self.fresh_cups = true
    }
    /// Применяет выбранную картинку. Файл копируется, поэтому исходный можно удалить.
    pub fn take(&mut self, to: Pick, p: &Path) {
        if decode(p, 64).is_none() {
            return self.note("Эту картинку не получилось открыть");
        }
        let ok = match to {
            Pick::Wall => keep(p, &dir().join("Backgrounds"), "own").map(|p| {
                self.p.wall = p.to_string_lossy().into();
                self.p.own = true;
                self.own_n += 1
            }),
            Pick::Game(i) => {
                self.p.backgrounds.insert(self.lib[i].id.clone(), p.to_string_lossy().into());
                self.repaint(i);
                Some(())
            }
            Pick::Cup(n) => keep(p, &dir().join("Cups"), &n.to_string()).map(|_| {
                self.p.cups = 1;
                self.find_cups()
            }),
        };
        if ok.is_none() {
            return self.note("Не получилось сохранить картинку");
        }
        self.save();
        if matches!(self.stack.last(), Some((Sheet::Gallery(_), _))) {
            self.close()
        }
        self.sound(1);
        self.note("Готово")
    }
    fn save(&self) {
        if !self.preview {
            self.p.save()
        }
    }
    fn boot_set(&mut self, items: Vec<boot::Item>, on: bool) {
        if self.preview || items.is_empty() {
            return;
        }
        if let Some(h) = boot::set(&items, on) {
            self.cmds.push(Cmd::Elevated(h))
        }
        self.boot_refresh();
    }
    fn boot_clean(&mut self) {
        let v: Vec<_> = self.boot.iter().filter(|i| i.on && !i.keep).cloned().collect();
        if v.is_empty() {
            self.note("Лишних записей в автозапуске нет");
            return;
        }
        for i in &v {
            if !self.p.parked.contains(&i.id()) {
                self.p.parked.push(i.id())
            }
        }
        self.save();
        self.note(format!("Отключено записей: {}", v.len()));
        self.boot_set(v, false);
    }
    pub fn act(&mut self, a: Act, d: i32) {
        if self.launch.is_some() {
            return;
        }
        self.press.v = 0.955;
        self.press.to = 1.;
        match a {
            Act::None => {}
            Act::Row(n) => {
                if let Some(t) = self.stack.last_mut() {
                    t.1 = n
                }
                if let Some(r) = self.rows().into_iter().nth(n) {
                    self.act(r.act, 1)
                }
            }
            Act::Tab(i) => {
                self.close_all();
                self.game = None;
                self.page.to = 0.;
                self.filter_tab(i);
                self.ti = i;
                self.sound(0)
            }
            Act::Card(n) => {
                self.zone = Zone::Rail;
                if n == self.pos {
                    if let Some(i) = self.cur() {
                        self.act(if self.lib[i].game { Act::Game(i) } else { Act::Launch(i) }, 1)
                    } else {
                        self.open(Sheet::Library)
                    }
                } else {
                    self.go(n)
                }
            }
            Act::Game(i) => {
                self.close_all();
                self.game = Some(i);
                self.last_game = i;
                self.page.to = 1.;
                (self.gz, self.gi, self.sel) = (0, 0, 0);
                self.filter = self.filters(i).first().copied().unwrap_or(0);
                self.gscroll.set(0.);
                self.ask_span(i);
                self.sound(3)
            }
            Act::Launch(i) => {
                if i >= self.lib.len() {
                    return;
                }
                if self.lib[i].absent {
                    if self.loading(i).is_some() {
                        return self.open(Sheet::Load(self.lib[i].app));
                    }
                    // игры Epic ставит только его лаунчер
                    if self.lib[i].app == 0 {
                        return self.act(Act::EpicPut(Some(i)), 1);
                    }
                    return self.open(Sheet::Put(i));
                }
                // Steam сейчас закрывается или открывается: запуск потерялся бы
                if self.depot.busy && self.lib[i].id.starts_with("steam://") {
                    self.sound(1);
                    return self.note("Steam перезапускается. Попробуйте через минуту");
                }
                self.close_all();
                (self.sent, self.wait) = (false, "Запускаем…");
                self.launch = Some((i, self.t));
                self.sound(4)
            }
            Act::Star(i) => {
                let id = self.lib[i].id.clone();
                let on = !self.p.favorites.contains(&id);
                Prefs::toggle(&mut self.p.favorites, id);
                self.save();
                self.note(if on { "Добавлено в избранное" } else { "Убрано из избранного" });
                if self.tab == 2 && self.game.is_none() {
                    let n = self.pos;
                    self.filter_tab(2);
                    self.pos = n.min(self.ids.len().saturating_sub(1));
                    self.scroll.set(self.pos as f32)
                }
                self.fill();
                self.sound(1)
            }
            Act::Shelf(d) => {
                if self.shelves().len() > 1 {
                    self.turn(d);
                    self.sound(0)
                }
            }
            Act::ShelfAt(n) => {
                self.turn(n as i32 - self.shelf as i32);
                self.sound(0)
            }
            Act::Put(i, bit) => {
                let id = self.lib[i].id.clone();
                let v = self.p.shelf(&id) ^ bit;
                if v == 0 {
                    self.p.shelves.remove(&id);
                } else {
                    self.p.shelves.insert(id, v);
                }
                self.save();
                if bit == HIDDEN {
                    let at = self.pos;
                    self.filter_tab(self.tab);
                    self.pos = at.min(self.ids.len().saturating_sub(1));
                    self.scroll.set(self.pos as f32)
                }
                self.fill();
                self.sound(1)
            }
            Act::DelShot(n) => {
                self.close();
                let Some(i) = self.game else { return };
                let p = self.info_of(i).shots.get(n).cloned();
                if p.is_some_and(|p| shot::ours(&p, &self.lib[i].name) && !self.preview && shot::bin(&p)) {
                    self.close();
                    self.fresh_shots();
                    self.sel = 0;
                    let set = self.filters(i);
                    if !set.contains(&self.filter) {
                        (self.filter, self.gz) = (set.first().copied().unwrap_or(0), 0)
                    }
                    self.gz = self.gz.min(1);
                    self.note("Снимок удалён")
                } else {
                    self.note("Не получилось удалить снимок")
                }
            }
            Act::Open(s) => self.open(s),
            Act::Back => self.back(),
            Act::Pref(k) => self.pref(k, if d == 0 { 1 } else { d }),
            Act::Level => {
                if self.st.level >= 0 {
                    self.st.level = (self.st.level + d * 2).clamp(0, 100);
                    self.st.mute = false;
                    self.cmds.push(Cmd::Level(self.st.level))
                }
            }
            Act::LevelAt(x, w) => {
                if self.st.level >= 0 {
                    self.st.level = ((self.click_x - x as f32) / w as f32 * 100.).round().clamp(0., 100.) as i32;
                    self.st.mute = false;
                    self.cmds.push(Cmd::Level(self.st.level))
                }
            }
            Act::Mute => {
                self.st.mute ^= true;
                self.cmds.push(Cmd::Level(-2))
            }
            Act::ToastTest => self.cmds.push(Cmd::Toast),
            Act::Awake(n) => {
                Prefs::toggle(&mut self.p.awake, n);
                self.save();
                self.sound(1)
            }
            Act::Boot(n) => {
                if let Some(i) = self.boot.get(n).cloned() {
                    let on = !i.on;
                    let id = i.id();
                    self.p.parked.retain(|x| *x != id);
                    self.boot_set(vec![i], on);
                    self.sound(1)
                }
            }
            Act::BootClean => self.boot_clean(),
            Act::BootRestore => {
                let v: Vec<_> = self.boot.iter().filter(|i| self.p.parked.contains(&i.id())).cloned().collect();
                self.p.parked.clear();
                self.save();
                self.boot_set(v, true);
                if let Some(t) = self.stack.last_mut() {
                    t.1 = 2
                }
                self.note("Автозапуск возвращён")
            }
            Act::Shell => {
                if self.shell_on {
                    if !self.preview {
                        boot::set_shell(false);
                    }
                    self.boot_refresh();
                    self.note("Windows снова запускается как обычно")
                } else {
                    self.open(Sheet::ShellAsk)
                }
            }
            Act::ShellDo(only) => {
                self.close();
                if !self.preview {
                    let ok = boot::set_shell(true);
                    self.boot_refresh();
                    self.note(if ok {
                        "Готово. Orbit откроется при следующем входе"
                    } else {
                        "Уже установлена другая оболочка Windows, Orbit её не меняет"
                    });
                    if ok && !only {
                        self.boot_clean()
                    }
                }
            }
            Act::Autorun => {
                if !self.preview {
                    boot::set_autorun(!self.auto_on);
                }
                self.boot_refresh();
                self.sound(1)
            }
            Act::Strict => {
                if self.p.strict {
                    self.strict_set(false, self.p.vpn)
                } else {
                    self.open(Sheet::StrictAsk)
                }
            }
            Act::StrictDo(vpn) => {
                self.close();
                self.strict_set(true, vpn)
            }
            Act::StrictApply => self.strict_set(true, self.p.vpn),
            Act::Go(h) => {
                self.close_all();
                self.cmds.push(Cmd::Go(h))
            }
            Act::End(h) => {
                let slow = self.asked.get(&h).is_some_and(|t| self.t - t > 5.);
                if !slow {
                    self.asked.insert(h, self.t);
                }
                self.cmds.push(Cmd::End(h, slow));
                self.close();
                self.note("Закрываю…")
            }
            Act::Intro => {
                self.close_all();
                self.play_intro(0)
            }
            Act::Vpn => {
                self.p.vpn ^= true;
                self.guard();
                self.save();
                self.sound(1)
            }
            Act::Lean => {
                self.p.lean ^= true;
                self.save();
                self.sound(1)
            }
            Act::Allow(n) => {
                if let Some(i) = self.svc.get(n) {
                    let id = i.raw.id.clone();
                    if self.p.vpn && i.class == services::Class::Net {
                        self.note("Сейчас оставлены все VPN и прокси: выключите общий переключатель выше");
                        return;
                    }
                    if !self.p.lean && i.class == services::Class::System {
                        self.note("Части Windows сейчас не отключаются: включите общий переключатель выше");
                        return;
                    }
                    Prefs::toggle(&mut self.p.allow, id);
                    self.save();
                    self.sound(1)
                }
            }
            Act::GameAt(i, f) => {
                self.act(Act::Game(i), 1);
                if self.filters(i).contains(&f) {
                    (self.filter, self.gz) = (f, 1)
                }
            }
            Act::Desktop => {
                self.close_all();
                self.cmds.push(Cmd::Desktop)
            }
            Act::Quit => self.cmds.push(Cmd::Quit),
            Act::Quiet => self.cmds.push(Cmd::Quiet),
            Act::Power(k) => {
                self.close_all();
                self.cmds.push(Cmd::Power(k))
            }
            Act::Refresh => {
                self.close_all();
                self.cmds.push(Cmd::Reload);
                self.note("Библиотека обновлена")
            }
            Act::Add => self.cmds.push(Cmd::Add),
            Act::Roms => self.cmds.push(Cmd::Roms),
            Act::RomsOff(d) => {
                self.p.roms.retain(|x| *x != d);
                self.save();
                self.cmds.push(Cmd::Reload)
            }
            Act::Paste(key) => self.paste(key),
            Act::Swap(i) => {
                self.close_all();
                let id = self.lib[i].id.clone();
                Prefs::toggle(&mut self.p.swap, id);
                self.save();
                self.cmds.push(Cmd::Reload)
            }
            Act::Browse(k) => self.cmds.push(Cmd::Browse(k)),
            Act::Take(n) => {
                if let (Some((Sheet::Gallery(k), _)), Some(p)) = (self.stack.last().copied(), self.photos.get(n).cloned()) {
                    self.take(k, &p)
                }
            }
            Act::CupsReset => {
                if !self.preview {
                    for n in 0..5 {
                        while let Some(p) = named(&dir().join("Cups"), &n.to_string()) {
                            if std::fs::remove_file(p).is_err() {
                                break;
                            }
                        }
                    }
                }
                self.find_cups();
                self.top_sel(0);
                self.note("Картинки кубков возвращены")
            }
            Act::WallReset(i) => {
                self.p.backgrounds.remove(&self.lib[i].id);
                self.save();
                self.repaint(i);
                self.close_all()
            }
            Act::Drop(i) => {
                let app = self.lib[i].app;
                self.close_all();
                self.ask_steam(crate::depot::Job::Drop(app), "Удаляю игру…")
            }
            Act::Guide(i, None) => {
                let _ = i;
                crate::web::close()
            }
            Act::Guide(i, Some(n)) => {
                let Some(e) = self.lib.get(i).cloned() else { return };
                match crate::web::spot(crate::multi::front_window()) {
                    Some(m) => {
                        let info = self.info.get(&self.ikey(i)).cloned().unwrap_or_default();
                        crate::web::show(m, Some(n), &e, &info, self.p.layout)
                    }
                    None => self.note("Второй экран не подключён"),
                }
            }
            Act::Web(s) => {
                self.close_all();
                self.cmds.push(Cmd::Web(s))
            }
            Act::Bind(i, bit) => {
                use crate::keys::{bound, usual, LIST};
                let id = self.lib[i].id.clone();
                let mut x = self.p.profiles.remove(&id).unwrap_or_default();
                let at = LIST.iter().position(|l| l.0 == bound(x.mouse, &x.keys, bit)).unwrap_or(0) as i32;
                let new = LIST[(at + if d == 0 { 1 } else { d }).rem_euclid(LIST.len() as i32) as usize].0;
                if new == usual(x.mouse, bit) {
                    x.keys.remove(&bit);
                } else {
                    x.keys.insert(bit, new);
                }
                self.set_profile(id, x);
                self.sound(0)
            }
            Act::Update(back) => {
                self.close_all();
                self.cmds.push(Cmd::Update(back))
            }
            Act::UpdateDir => {
                let d = crate::update::folder();
                self.act(Act::Web(d.to_string_lossy().into()), 1)
            }
            Act::YearSave => self.cmds.push(Cmd::Year),
            Act::Side(n) => {
                if let Some(m) = self.mons.get(n) {
                    let v = self.p.sides.entry(m.gdi.clone()).or_default();
                    *v = (*v as i32 + if d == 0 { 1 } else { d }).rem_euclid(crate::side::MODES.len() as i32) as usize;
                    self.save();
                    self.sound(0)
                }
            }
            Act::Shift(h) => {
                self.close_all();
                self.note(if crate::multi::shift(h) { "Окно перенесено на другой монитор" } else { "Это окно не переносится. Попробуйте включить в игре режим «в окне» или «без рамки»" })
            }
            Act::Page(n) => self.metro_page(n),
            Act::Deck(n) => {
                self.metro_deck(Some(n));
                self.sound(1)
            }
            Act::Spot(n) => {
                if self.two() {
                    self.two_spot(n)
                } else {
                    self.metro_spot(n)
                }
            }
            Act::Cat(n) => {
                if n != self.x.cat {
                    self.cross_cat(n);
                    self.sound(0)
                }
            }
            Act::Item(n) => {
                if n == self.cross_at() {
                    self.cross_ok()
                } else {
                    self.cross_to(n)
                }
            }
            Act::Music(n) => {
                self.cmds.push(Cmd::Music(n));
                self.sound(1)
            }
            Act::StatOpen(n) => {
                self.open(Sheet::Stats);
                self.stab = n;
                self.stabs.set(n as f32)
            }
            Act::Random => {
                let g: Vec<usize> = (0..self.lib.len()).filter(|i| self.lib[*i].game && !self.lib[*i].absent && self.p.shelf(&self.lib[*i].id) & HIDDEN == 0 && Some(*i) != self.cur()).collect();
                if !g.is_empty() {
                    let i = g[(self.t * 977.) as usize % g.len()];
                    self.act(Act::Pick(i), 1)
                }
            }
            Act::Screen(n) => {
                if let Some(s) = self.out.screens.get(n) {
                    self.cmds.push(Cmd::Screen(s.id.clone()))
                }
            }
            Act::Speaker(n) => {
                if let Some(s) = self.out.speakers.get(n) {
                    self.cmds.push(Cmd::Speaker(s.id.clone()));
                    self.sound(1)
                }
            }
            Act::AllScreens => self.cmds.push(Cmd::AllScreens),
            Act::Tv => {
                let on = self.out.screen().is_some_and(|s| s.id == self.p.tv.screen);
                self.cmds.push(Cmd::Tv(!on))
            }
            Act::Keep(ok) => {
                if self.keep.take().is_some() {
                    self.cmds.push(Cmd::Keep(ok))
                }
                self.close()
            }
            Act::Prof(i, k) => self.profile(i, k, if d == 0 { 1 } else { d }),
            Act::ProfAwake(i, name) => {
                let id = self.lib[i].id.clone();
                let mut x = self.p.profiles.remove(&id).unwrap_or_default();
                Prefs::toggle(&mut x.awake, name);
                self.set_profile(id, x);
                self.sound(1)
            }
            Act::ProfReset(i) => {
                let id = self.lib[i].id.clone();
                self.set_profile(id, Default::default());
                self.top_sel(0);
                self.note("Профиль сброшен")
            }
            Act::StatTab(n) => {
                self.stab = n;
                self.top_sel(0);
                self.lscroll.set(0.);
                self.sound(0)
            }
            Act::Stat(n) => {
                self.top_sel(n);
                let find = |app: u32| self.lib.iter().position(|e| app > 0 && e.app == app);
                let a = match self.cells_of().get(n) {
                    Some(Cell::Game(x)) => find(x.app).map(Act::Game),
                    Some(Cell::Ach(x)) => find(x.app).map(|i| Act::GameAt(i, if x.a.done { 1 } else { 2 })),
                    Some(Cell::Play(_, _, i)) => i.map(Act::Game),
                    None => return,
                };
                match a {
                    Some(a) => self.act(a, 1),
                    None => self.note("Эта игра сейчас не установлена"),
                }
            }
            Act::Link(s) => {
                self.close_all();
                self.cmds.push(Cmd::Link(s))
            }
            Act::Key(n) => {
                self.ki = n;
                self.picking = false;
                if let Some(c) = self.keys().get(n) {
                    self.typed(*c)
                }
                self.sound(1)
            }
            Act::Erase => {
                self.query.pop();
                self.hum();
                self.top_sel(0);
                self.sound(2)
            }
            Act::Lang => {
                self.ru ^= true;
                self.sound(1)
            }
            Act::Pick(i) if self.seek => {
                if let Some(app) = self.shop.found.get(i).map(|x| x.app) {
                    self.see_ware(app);
                    self.sound(1)
                }
            }
            Act::Rack(n) => self.shop_turn(n as i32 - self.rack as i32),
            Act::Seek => {
                self.open(Sheet::Search);
                self.seek = true;
                (self.shop.found, self.shop.query) = (vec![], String::new());
                self.sound(1)
            }
            Act::Ware(app) => {
                self.see_ware(app);
                self.sound(1)
            }
            Act::Peek(n) => {
                self.peek = n;
                self.sound(0)
            }
            Act::Buy(app) => {
                let name = self.shop.page.as_ref().map_or(String::new(), |p| p.good.name.clone());
                self.cmds.push(Cmd::Site(name, crate::shop::address(app)));
                self.sound(1)
            }
            Act::EpicSite(n) => {
                self.cmds.push(Cmd::Site("Epic Games".into(), crate::epic::SITES[n.min(1)].into()));
                self.sound(1)
            }
            Act::EpicPut(i) => {
                self.sound(1);
                self.epic_put(i)
            }
            Act::Paid => self.ask_steam(crate::depot::Job::Paid, "Спрашиваю Steam о покупках…"),
            Act::Pick(i) if self.tune => {
                if let Some(c) = self.spot.found.get(i).cloned() {
                    self.cmds.push(Cmd::Spot(crate::spotify::Job::Play(c)));
                    self.close();
                    self.sound(1)
                }
            }
            Act::Song(n) => {
                self.cmds.push(Cmd::Music(n));
                self.sound(1)
            }
            Act::Tune(n) => {
                if let Some(c) = self.spot.lists.get(n).cloned() {
                    self.cmds.push(Cmd::Spot(crate::spotify::Job::Play(c)));
                    self.sound(1)
                }
            }
            Act::Tunes => {
                self.open(Sheet::Search);
                self.tune = true;
                self.spot.found.clear();
                self.sound(1)
            }
            Act::SetUp(i, n) => {
                let (Some(e), Some(p)) = (self.lib.get(i), self.places.get(n)) else { return };
                let j = crate::depot::Job::Put(e.app, p.0.clone());
                self.pop_to_loads();
                self.ask_steam(j, "Передаю игру Steam…")
            }
            Act::Fetch(app) => {
                self.cmds.push(Cmd::Install(app));
                self.close_all();
                self.sound(1);
                self.note("Открываю установку в Steam…")
            }
            Act::PutSteam(i) => {
                let Some(e) = self.lib.get(i) else { return };
                self.cmds.push(Cmd::Install(e.app));
                self.close_all();
                self.note("Открываю установку в Steam…")
            }
            Act::Undo(app) => {
                self.pop_to_loads();
                self.ask_steam(crate::depot::Job::Drop(app), "Отменяю установку…")
            }
            Act::Flow(on) => self.ask_steam(if on { crate::depot::Job::Go } else { crate::depot::Job::Hold }, if on { "Открываю Steam…" } else { "Закрываю Steam…" }),
            Act::Absent => {
                self.close_all();
                self.tab = 0;
                self.open(Sheet::Library);
                self.shelf = self.shelves().iter().position(|s| *s == "Не установлены").unwrap_or(0)
            }
            Act::Admin(n) => self.admin_flip(n),
            Act::SpotCopy => {
                let ok = crate::spotify::copy(crate::spotify::BACK);
                self.note(if ok { "Адрес скопирован" } else { "Буфер обмена занят. Попробуйте ещё раз" })
            }
            Act::SpotPaste => {
                let s = crate::emu::pasted();
                if crate::spotify::good_client(&s) {
                    crate::spotify::set_client(&s);
                    self.client = s;
                    self.note("Client ID сохранён. Осталось войти")
                } else {
                    self.note("В буфере нет Client ID. Это 32 буквы и цифры на странице приложения")
                }
            }
            Act::SpotIn if self.client.is_empty() => self.note("Сначала вставьте Client ID"),
            Act::SpotIn => self.cmds.push(Cmd::Spot(crate::spotify::Job::Login)),
            Act::SpotOut => {
                self.cmds.push(Cmd::Spot(crate::spotify::Job::Forget));
                self.close()
            }
            // игры, которых нет в ленте, открываются сразу страницей
            Act::Pick(i) if self.lib[i].game && (self.lib[i].absent || self.p.shelf(&self.lib[i].id) & HIDDEN != 0) => self.act(Act::Game(i), 1),
            Act::Pick(i) => {
                self.close_all();
                self.game = None;
                self.page.to = 0.;
                if self.old() {
                    let game = self.lib[i].game;
                    if self.two() {
                        self.w.at[ps2::CARDS] = !game as usize;
                        self.two_go(ps2::ICONS)
                    } else {
                        self.metro_deck(Some(if game { 0 } else { 2 }))
                    }
                    self.pos = self.ids.iter().position(|x| *x == i).unwrap_or(0);
                    self.m.scroll.set((self.pos as f32 - 2.).max(0.));
                    self.sound(0);
                    return;
                }
                let t = if self.tab == 2 && self.ids.contains(&i) { 2 } else { !self.lib[i].game as usize };
                let same = t == self.tab;
                if !same {
                    self.filter_tab(t)
                }
                self.pos = self.ids.iter().position(|x| *x == i).unwrap_or(0);
                if !same {
                    self.scroll.set(self.pos as f32 - 1.)
                }
                self.zone = Zone::Rail;
                self.go(self.pos);
            }
            Act::Filter(n) => {
                (self.gz, self.filter, self.sel) = (1, n, 0);
                self.sound(0)
            }
            Act::Badge(n) => {
                (self.gz, self.sel) = (2, n);
                if self.filter == 3 {
                    self.open(Sheet::Shot(n))
                }
            }
        }
    }
    fn top_sel(&mut self, v: usize) {
        if let Some(t) = self.stack.last_mut() {
            t.1 = v
        }
    }
    pub fn repaint(&mut self, i: usize) {
        let k = format!("h{i}");
        self.pics.remove(&k);
        self.load.forget(&k);
        self.walls.clear();
    }
    fn go(&mut self, n: usize) {
        self.pos = n;
        self.scroll.to = n as f32;
        // далёкий прыжок (через край ленты) не прокручиваем насквозь
        if (self.scroll.v - self.scroll.to).abs() > 7. {
            self.scroll.v = self.scroll.to + 2.5 * (self.scroll.v - self.scroll.to).signum();
        }
        self.moved = self.t;
        self.pi = 0;
        self.sound(0)
    }
    pub fn typed(&mut self, c: char) {
        if matches!(self.stack.last(), Some((Sheet::Search, _))) && !c.is_control() && self.query.chars().count() < 40 {
            self.query.push(c);
            self.top_sel(0);
            self.hum()
        }
    }
    /// Набранное уходит в поиск Spotify
    fn hum(&mut self) {
        if self.tune {
            self.cmds.push(Cmd::Spot(crate::spotify::Job::Find(self.query.clone())))
        } else if self.seek {
            self.cmds.push(Cmd::Shop(crate::shop::Job::Find(self.query.clone())))
        }
    }
    /// Enter на клавиатуре в поиске открывает выбранный результат
    pub fn pick_first(&mut self) {
        let at = self.stack.last().map_or(0, |s| s.1);
        if let Some(i) = self.matches().get(at).copied() {
            self.act(Act::Pick(i), 1)
        }
    }
    /// Открыт раздел, где видно, что играет
    pub fn wants_music(&self) -> bool {
        matches!(self.stack.last(), Some((Sheet::Music, _))) || self.three() && self.x.cat == 2 || self.box360() && self.m.page == 4
    }
    pub fn in_library(&self) -> bool {
        matches!(self.stack.last(), Some((Sheet::Library, _)))
    }
    pub fn searching(&self) -> bool {
        matches!(self.stack.last(), Some((Sheet::Search, _)))
    }
    pub fn back(&mut self) {
        if self.skip() {
            return;
        }
        if self.launch.is_some() {
            if self.sent {
                self.started();
                self.cmds.push(Cmd::Unwait);
                self.sound(2)
            }
            return;
        }
        if !self.stack.is_empty() {
            self.close();
            self.sound(2)
        } else if self.game.is_some() {
            if self.gz > 0 {
                self.gz = 0;
            } else {
                self.game = None;
                self.page.to = 0.
            }
            self.sound(2)
        } else if self.old() {
            if self.two() { self.two_back() } else { self.metro_back() }
        } else if self.zone != Zone::Rail {
            self.zone = Zone::Rail;
            self.sound(2)
        } else if self.tab != 0 {
            self.act(Act::Tab(0), 1)
        }
    }
    fn list(&mut self, i: usize) -> Vec<usize> {
        // индексы достижений под текущим фильтром
        let inf = self.info_of(i);
        (0..inf.ach.len())
            .filter(|n| match self.filter {
                1 => inf.ach[*n].done,
                2 => !inf.ach[*n].done,
                _ => true,
            })
            .collect()
    }
    fn cells(&mut self, i: usize) -> usize {
        if self.filter == 3 {
            self.info_of(i).shots.len()
        } else {
            self.list(i).len()
        }
    }
    /// Доступные разделы страницы: 0 все, 1 получены, 2 впереди, 3 скриншоты
    fn filters(&mut self, i: usize) -> Vec<usize> {
        let f = self.info_of(i);
        let mut v = if f.ach.is_empty() { vec![] } else { vec![0, 1, 2] };
        if !f.shots.is_empty() {
            v.push(3)
        }
        v
    }
    fn shift_filter(&mut self, i: usize, d: i32, wrap: bool) {
        let v = self.filters(i);
        if v.is_empty() {
            return;
        }
        let at = v.iter().position(|x| *x == self.filter).unwrap_or(0) as i32 + d;
        let n = v.len() as i32;
        self.filter = v[if wrap { at.rem_euclid(n) } else { at.clamp(0, n - 1) } as usize];
    }
    pub fn nav(&mut self, x: i32, y: i32) {
        if self.skip() {
            return;
        }
        if self.launch.is_some() {
            return;
        }
        let step = |v: usize, d: i32, n: usize| (v as i32 + d).clamp(0, n.max(1) as i32 - 1) as usize;
        let before = self.focus_id();
        if let Some(&(s, at)) = self.stack.last() {
            match s {
                Sheet::Search => {
                    let n = self.matches().len();
                    if self.picking {
                        if x < 0 {
                            self.picking = false
                        } else {
                            self.top_sel(step(at, y, n.min(8)))
                        }
                    } else {
                        let k = self.keys().len();
                        let col = self.ki % 10;
                        if x > 0 && (col == 9 || self.ki + 1 >= k) && n > 0 {
                            self.picking = true
                        } else {
                            let v = self.ki as i32 + x + y * 10;
                            if v >= 0 && (v as usize) < k {
                                self.ki = v as usize
                            } else if y > 0 {
                                self.ki = k - 1
                            }
                        }
                    }
                }
                Sheet::Library => {
                    let n = self.lids.len();
                    self.top_sel(step(at, x + y * self.lib_cols() as i32, n))
                }
                Sheet::Resume(_) => self.top_sel(step(at, x, 2)),
                Sheet::Shop => {
                    let n = self.shelf_goods().len();
                    self.top_sel(step(at, x + y * self.shop_cols() as i32, n));
                    self.moved = self.t
                }
                Sheet::Ware(app) => self.top_sel(step(at, y, self.deals(app).len())),
                Sheet::Gallery(_) => self.top_sel(step(at, x + y * COLS as i32, self.photos.len() + 1)),
                Sheet::Stats => {
                    let n = self.cells_of().len();
                    self.top_sel(step(at, x + y * self.stat_cols() as i32, n))
                }
                Sheet::Shot(k) => {
                    let n = self.game.map_or(0, |i| self.info_of(i).shots.len());
                    let k = step(k, x + y, n);
                    self.sel = k;
                    *self.stack.last_mut().unwrap() = (Sheet::Shot(k), 0)
                }
                _ => {
                    let rows = self.rows();
                    if y != 0 && !rows.is_empty() {
                        self.top_sel((at as i32 + y).rem_euclid(rows.len() as i32) as usize)
                    } else if let Some(r) = rows.into_iter().nth(at) {
                        match r.kind {
                            Kind::Val(_) if matches!(r.act, Act::Pref(_) | Act::Prof(..) | Act::Side(_) | Act::Bind(..)) => self.act(r.act, x),
                            Kind::Slide => self.act(r.act, x),
                            _ => {}
                        }
                    }
                }
            }
        } else if let Some(i) = self.game {
            let n = self.cells(i);
            match self.gz {
                0 => {
                    if y > 0 {
                        if !self.filters(i).is_empty() {
                            self.gz = 1
                        }
                    } else {
                        self.gi = step(self.gi, x, 4)
                    }
                }
                1 => {
                    if y < 0 {
                        self.gz = 0
                    } else if y > 0 {
                        if n > 0 {
                            self.gz = 2;
                            self.sel = 0
                        }
                    } else {
                        self.shift_filter(i, x, false)
                    }
                }
                _ => {
                    let cols = self.ach_cols();
                    if y < 0 && self.sel < cols {
                        self.gz = 1
                    } else {
                        let v = self.sel as i32 + x + y * cols as i32;
                        if v >= 0 && (v as usize) < n {
                            self.sel = v as usize
                        } else if y > 0 && self.sel / cols < (n - 1) / cols {
                            self.sel = n - 1
                        }
                    }
                }
            }
        } else if self.three() {
            return self.cross_nav(x, y);
        } else if self.two() {
            return self.two_nav(x, y);
        } else if self.box360() {
            return self.metro_nav(x, y);
        } else {
            match self.zone {
                Zone::Top => {
                    if y > 0 {
                        self.zone = Zone::Rail
                    } else if x != 0 {
                        self.ti = step(self.ti, x, self.top().len())
                    }
                }
                Zone::Rail => {
                    if y < 0 {
                        self.zone = Zone::Top;
                        self.ti = self.tab
                    } else if y > 0 {
                        self.zone = if self.panel().is_empty() { Zone::Dock } else { Zone::Panel };
                        self.pi = 0
                    } else if !self.ids.is_empty() {
                        let n = self.slots() as i32;
                        self.go((self.pos as i32 + x).rem_euclid(n) as usize);
                        return;
                    }
                }
                Zone::Panel if self.five() => {
                    let n = self.panel().len();
                    let low = self.pi >= 2;
                    if y < 0 {
                        if low {
                            self.pi = 0
                        } else {
                            self.zone = Zone::Rail
                        }
                    } else if y > 0 {
                        if low || n <= 2 {
                            self.zone = Zone::Dock
                        } else {
                            self.pi = 2
                        }
                    } else if low {
                        self.pi = 2 + step(self.pi - 2, x, n - 2)
                    } else {
                        self.pi = step(self.pi, x, 2)
                    }
                }
                Zone::Panel => {
                    if y < 0 {
                        self.zone = Zone::Rail
                    } else if y > 0 {
                        self.zone = Zone::Dock
                    } else {
                        self.pi = step(self.pi, x, self.panel().len())
                    }
                }
                Zone::Dock => {
                    if y < 0 {
                        self.zone = if self.panel().is_empty() { Zone::Rail } else { Zone::Panel };
                        self.pi = self.pi.min(self.panel().len().saturating_sub(1))
                    } else {
                        self.di = step(self.di, x, self.dock().len())
                    }
                }
            }
        }
        if self.focus_id() != before {
            self.sound(0)
        }
    }
    pub fn ok(&mut self) {
        if self.skip() {
            return;
        }
        if let Some(&(s, at)) = self.stack.last() {
            match s {
                Sheet::Search => {
                    if self.picking {
                        if let Some(i) = self.matches().get(at) {
                            self.act(Act::Pick(*i), 1)
                        }
                    } else {
                        self.act(Act::Key(self.ki), 1)
                    }
                }
                Sheet::Library => {
                    if let Some(i) = self.lids.get(at).copied() {
                        self.act(Act::Pick(i), 1)
                    }
                }
                Sheet::Shop => {
                    if let Some(app) = self.shelf_goods().get(at).map(|x| x.app) {
                        self.act(Act::Ware(app), 1)
                    }
                }
                Sheet::Ware(app) => {
                    if let Some(d) = self.deals(app).into_iter().nth(at) {
                        self.act(d.2, 1)
                    }
                }
                Sheet::Shot(_) => self.back(),
                Sheet::Resume(i) => self.act(if at == 0 { Act::Launch(i) } else { Act::Back }, 1),
                Sheet::Stats if self.stab == 4 => self.act(Act::YearSave, 1),
                Sheet::Stats => self.act(Act::Stat(at), 1),
                Sheet::Gallery(k) => self.act(if at == 0 { Act::Browse(k) } else { Act::Take(at - 1) }, 1),
                _ => {
                    if let Some(r) = self.rows().into_iter().nth(at) {
                        self.act(if r.act == Act::Level { Act::Mute } else { r.act }, 1)
                    }
                }
            }
            return;
        }
        if let Some(i) = self.game {
            match self.gz {
                0 => self.act([Act::Launch(i), Act::Star(i), Act::Open(Sheet::Advice(i)), Act::Open(Sheet::More(i))][self.gi.min(3)].clone(), 1),
                1 => {
                    if self.cells(i) > 0 {
                        self.gz = 2;
                        self.sel = 0;
                        self.sound(1)
                    }
                }
                _ => self.act(Act::Badge(self.sel), 1),
            }
            return;
        }
        if self.three() {
            return self.cross_ok();
        }
        if self.old() {
            return if self.two() { self.two_ok() } else { self.metro_ok() };
        }
        let a = match self.zone {
            Zone::Top => self.top().get(self.ti).cloned().unwrap_or(Act::None),
            Zone::Rail => Act::Card(self.pos),
            Zone::Panel => self.panel().get(self.pi).cloned().unwrap_or(Act::None),
            Zone::Dock => self.dock().get(self.di).map_or(Act::None, |d| d.4.clone()),
        };
        self.act(a, 1)
    }
    /// Кнопки геймпада (маска XInput; 1024/2048 — курки)
    pub fn button(&mut self, hit: u16) {
        if self.skip() {
            return;
        }
        for (b, x, y) in [(1, 0, -1), (2, 0, 1), (4, -1, 0), (8, 1, 0)] {
            if hit & b != 0 {
                return self.nav(x, y);
            }
        }
        if hit & 4096 != 0 {
            return self.ok();
        }
        if hit & 8192 != 0 {
            return self.back();
        }
        let d = if hit & 512 != 0 {
            1
        } else if hit & 256 != 0 {
            -1
        } else {
            0
        };
        if let Some(&(s, at)) = self.stack.last() {
            match s {
                Sheet::Search => {
                    if hit & 16384 != 0 {
                        self.act(Act::Erase, 1)
                    } else if hit & 32768 != 0 {
                        self.act(Act::Lang, 1)
                    } else if d != 0 && !self.matches().is_empty() {
                        self.picking = d > 0;
                        self.sound(0)
                    }
                }
                Sheet::Library if hit & 3072 != 0 => self.act(Act::Shelf(if hit & 2048 != 0 { 1 } else { -1 }), 1),
                Sheet::Library if hit & 16384 != 0 => self.act(Act::Pref("sort"), 1),
                Sheet::Library if hit & 32768 != 0 => {
                    if let Some(i) = self.lids.get(at).copied() {
                        self.open(Sheet::More(i))
                    }
                }
                Sheet::Shot(n) if hit & 16384 != 0 && self.mine(n) => self.open(Sheet::ShotAsk(n)),
                Sheet::Library if d != 0 => {
                    let v = (at as i32 + d * 3 * self.lib_cols() as i32).clamp(0, self.lids.len().max(1) as i32 - 1);
                    self.top_sel(v as usize);
                    self.sound(0)
                }
                Sheet::Shop if hit & 32768 != 0 => self.act(Act::Seek, 1),
                Sheet::Shop if hit & 16384 != 0 => self.act(Act::Open(Sheet::Epic), 1),
                Sheet::Shop if d != 0 => self.shop_turn(d),
                Sheet::Ware(_) if d != 0 => {
                    let n = self.shop.page.as_ref().map_or(1, |p| p.shots.len().max(1)) as i32;
                    self.act(Act::Peek((self.peek as i32 + d).rem_euclid(n) as usize), 1)
                }
                Sheet::Gallery(_) if d != 0 => {
                    let v = (at as i32 + d * 3 * COLS as i32).clamp(0, self.photos.len() as i32);
                    self.top_sel(v as usize);
                    self.sound(0)
                }
                Sheet::Stats if d != 0 => self.act(Act::StatTab((self.stab as i32 + d).rem_euclid(STATS.len() as i32) as usize), 1),
                Sheet::Quick if hit & 32 != 0 => self.back(),
                _ => {}
            }
            return;
        }
        if hit & 32 != 0 {
            return self.open(Sheet::Quick);
        }
        if let Some(i) = self.game {
            if d != 0 {
                (self.gz, self.sel) = (1, 0);
                self.shift_filter(i, d, true);
                self.sound(0)
            } else if hit & 32768 != 0 {
                self.act(Act::Star(i), 1)
            }
            return;
        }
        if self.old() {
            return if self.two() { self.two_button(hit, d) } else { self.metro_button(hit, d) };
        }
        if self.three() && (d != 0 || hit & 32768 != 0) {
            if d != 0 {
                self.cross_nav(d, 0)
            } else if let Some(i) = self.cur() {
                self.open(Sheet::More(i))
            }
            return;
        }
        if d != 0 {
            let t = (self.tab as i32 + d).rem_euclid(3) as usize;
            self.zone = Zone::Rail;
            return self.act(Act::Tab(t), 1);
        }
        let i = self.cur();
        match hit {
            h if h & 16 != 0 => self.open(Sheet::Search),
            h if h & 16384 != 0 => self.act(Act::Desktop, 1),
            h if h & 32768 != 0 => {
                if let Some(i) = i {
                    self.act(Act::Star(i), 1)
                }
            }
            h if h & 128 != 0 => {
                if let Some(i) = i {
                    self.open(Sheet::More(i))
                }
            }
            h if h & 64 != 0 => self.open(Sheet::Library),
            h if h & 2048 != 0 => self.act(Act::Random, 1),
            _ => {}
        }
    }
    /// Снимок сделал Orbit, а не Steam
    fn mine(&mut self, n: usize) -> bool {
        self.game.is_some_and(|i| self.info_of(i).shots.get(n).is_some_and(|p| shot::ours(p, &self.lib[i].name)))
    }
    pub fn click(&mut self, x: f32, y: f32) {
        if self.skip() {
            return;
        }
        self.click_x = x;
        if let Some(h) = self.hits.iter().rev().find(|h| h.b.has(x, y)).cloned() {
            self.act(h.act, 1)
        }
    }
    pub fn wheel(&mut self, up: bool) {
        if self.skip() {
            return;
        }
        let d = if up { -1 } else { 1 };
        if self.stack.is_empty() && self.game.is_none() {
            if self.three() {
                self.cross_nav(0, d)
            } else if self.box360() {
                self.metro_nav(d, 0)
            } else if self.two() {
                if self.w.stage == ps2::CARDS { self.two_nav(d, 0) } else { self.two_nav(0, d) }
            } else if self.zone == Zone::Rail && !self.ids.is_empty() {
                let n = (self.pos as i32 + d).clamp(0, self.ids.len() as i32 - 1) as usize;
                if n != self.pos {
                    self.go(n)
                }
            }
        } else {
            self.nav(0, d)
        }
    }

    // ---------- картинки ----------
    fn pic(&mut self, key: &str, src: impl FnOnce() -> Src) -> Option<(Tex, f32)> {
        if let Some(t) = self.pics.get(key) {
            let a = ease((self.t - t.at) / 0.28);
            if a < 1. {
                self.live = true
            }
            return Some((t.clone(), if self.preview { 1. } else { a }));
        }
        self.load.ask(key, src());
        None
    }
    fn art(&mut self, i: usize) -> Option<(Tex, f32)> {
        if self.lib[i].art.as_os_str().is_empty() {
            return None;
        }
        let p = self.lib[i].art.clone();
        self.pic(&format!("a{i}"), || Src::File(p, 600))
    }
    fn hero_src(&self, i: usize) -> Option<PathBuf> {
        let e = &self.lib[i];
        self.p
            .backgrounds
            .get(&e.id)
            .map(PathBuf::from)
            .filter(|p| p.is_file())
            .or_else(|| (e.hero.is_file() || crate::load::awaited(&e.hero)).then(|| e.hero.clone()))
    }
    /// Чем закрыть задний фон: ключ и источник
    fn wall_src(&self, who: Option<usize>) -> Option<(String, Src)> {
        let own = || (self.p.own && !self.p.wall.is_empty()).then(|| PathBuf::from(&self.p.wall)).filter(|p| p.is_file());
        // фон, выбранный для одной игры, важнее общего
        let picked = who.filter(|i| self.p.backgrounds.contains_key(&self.lib[*i].id));
        let (key, p) = match (picked, own()) {
            (None, Some(p)) => (format!("own{}", self.own_n), p),
            _ => who.and_then(|i| Some((i.to_string(), self.hero_src(i)?)))?,
        };
        Some((format!("h{key}"), Src::File(p, 2560)))
    }
    pub fn waiting(&self) -> bool {
        self.live
    }
    /// Готовит фон и подгрузку. Вызывается до начала кадра.
    pub fn update(&mut self, g: &mut G, dt: f32) -> bool {
        self.t += dt;
        // перед сном фон замедляется, а не обрывается
        self.drift += dt * (1. - ease((self.t - self.stirred - NAP) / 3.));
        if self.t - self.show.1 < self.show.2 && !self.preview {
            // сообщение дождётся конца заставки
            self.note.1 = self.t
        }
        self.live = false;
        let mut m = false;
        if let Some(l) = self.progs_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            (self.progs, self.progs_rx) = (Some(l), None);
            m = true
        }
        if std::mem::take(&mut self.fresh_cups) {
            g.cups = Default::default();
            for n in 0..5 {
                self.load.forget(&format!("cup{n}"))
            }
        }
        for n in 0..5 {
            if let (None, Some(p)) = (&g.cups[n], &self.cups[n]) {
                self.load.ask(&format!("cup{n}"), Src::Cup(p.clone()))
            }
        }
        while let Some(p) = self.load.take() {
            if let Ok(b) = g.upload(&p.px, p.w, p.h) {
                if let Some(n) = p.key.strip_prefix("cup").and_then(|n| n.parse::<usize>().ok()) {
                    g.cups[n] = self.cups[n].is_some().then_some(b);
                    m = true;
                    continue;
                }
                self.pics.insert(
                    p.key,
                    Tex { b, hue: p.hue, full: p.full, pale: p.pale, at: self.t },
                );
            }
            m = true
        }
        if let Some(s) = self.sum_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.sum = Some(Rc::new(s));
            self.sum_rx = None;
        }
        m |= self.sum_rx.is_some();
        while let Ok(v) = self.emu_ch.1.try_recv() {
            self.heard(v);
            m = true
        }
        while let Ok((app, n)) = self.spans_ch.1.try_recv() {
            self.spans.insert(app, n);
            m = true
        }
        if let Some(v) = self.room_rx.as_ref().and_then(|r| r.try_recv().ok()) {
            self.room = Some(v);
            self.room_rx = None;
            m = true
        }
        while let Ok((id, f)) = self.tips_ch.1.try_recv() {
            self.tips.insert(id, Some(f));
            m = true
        }
        if self.offer && !self.preview {
            // предлагаем один раз, после заставки, если пользователь ещё ничего не открыл
            let calm = self.stack.is_empty() && self.launch.is_none() && self.game.is_none() && self.moved <= self.show.1 + self.show.2;
            if !calm {
                self.offer = false
            } else if self.t > self.show.1 + self.show.2 + 0.9 {
                self.offer = false;
                if let Some((i, _)) = &self.last {
                    self.open(Sheet::Resume(*i))
                }
            } else {
                m = true
            }
        }
        m |= self.roll(g);
        m |= self.cross_step(dt);
        if self.old() {
            m |= if self.two() { self.two_step(dt) } else { self.metro_step(dt) }
        }
        m |= self.cases(g);
        if self.song_turn != self.music.turn {
            self.song_turn = self.music.turn;
            self.song = self.music.art.as_ref().and_then(|a| g.upload(&a.0, a.1, a.2).ok()).map(|b| (b, 1.));
            m = true
        }
        m |= self.scroll.step(dt, 190., 0.86);
        m |= self.swipe.step(dt, 170., 0.9);
        self.stabs.to = self.stab as f32;
        m |= self.stabs.step(dt, 200., 0.92);
        self.racked.to = self.rack as f32;
        m |= self.racked.step(dt, 200., 0.92);
        let n = self.hover.len();
        for (k, h) in self.hover.iter_mut().enumerate() {
            let to = (k + 1 == n) as u32 as f32;
            if (h.1 - to).abs() > 0.004 {
                h.1 += (to - h.1) * (dt * 20.).min(1.);
                m = true
            }
        }
        let mut k = 0;
        self.hover.retain(|h| {
            k += 1;
            k == n || h.1 > 0.01
        });
        m |= self.page.step(dt, 150., 0.95);
        m |= self.sheet.step(dt, 300., 0.82);
        m |= self.gscroll.step(dt, 170., 1.);
        m |= self.lscroll.step(dt, 260., 1.);
        self.thumb.to = self.tab as f32;
        m |= self.thumb.step(dt, 320., 0.8);
        m |= self.press.step(dt, 700., 0.6);
        self.level.to = self.st.level.max(0) as f32 / 100.;
        m |= self.level.step(dt, 400., 1.);
        for s in self.switches.values_mut() {
            m |= s.step(dt, 420., 0.85)
        }
        for s in &mut self.ring {
            m |= s.step(dt, 620., 0.84)
        }
        if self.sheet.v < 0.02 && self.sheet.to == 0. {
            self.closing = None
        }
        // фон: картинка игры, иначе размытая обложка или цвет значка
        let who = self.game.or(self.cur());
        let wall = self.wall_src(who);
        if who.is_some() || wall.is_some() {
            let settled = self.t - self.moved > 0.13 || self.preview;
            let keys: Vec<String> = match (&wall, who) {
                (Some(w), _) => vec![w.0.clone()],
                (_, Some(i)) => vec![format!("a{i}"), format!("i{i}")],
                _ => vec![],
            };
            if settled {
                if let Some((k, s)) = wall {
                    self.pic(&k, || s);
                }
                if let Some(i) = who.filter(|i| !self.lib[*i].logo.as_os_str().is_empty()) {
                    let p = self.lib[i].logo.clone();
                    self.pic(&format!("l{i}"), || Src::File(p, 900));
                }
            }
            let key = keys.into_iter().find(|k| self.pics.contains_key(k));
            if let Some(k) = key.filter(|k| self.walls.last().is_none_or(|w| w.key != *k)) {
                let t = self.pics[&k].clone();
                let sharp = k.starts_with('h');
                let blur = g.blurred(&t.b, if sharp { 11. } else { 26. }).ok();
                if self.walls.len() > 1 {
                    self.walls.remove(0);
                }
                self.walls.push(WallPic {
                    key: k,
                    img: sharp.then_some(t.b),
                    blur,
                    hue: t.hue,
                    at: self.t,
                });
                m = true
            }
            // крупные фоны держим только для соседних карточек
            if self.pics.keys().filter(|k| k.starts_with('h')).count() > 5 {
                let keep: Vec<String> = self.walls.iter().map(|w| w.key.clone()).collect();
                let old: Vec<String> = self.pics.keys().filter(|k| k.starts_with('h') && !keep.contains(k)).cloned().collect();
                for k in old {
                    self.pics.remove(&k);
                    self.load.forget(&k)
                }
            }
            m |= !settled
        }
        let n = self.walls.len();
        if n > 1 && self.t - self.walls[n - 1].at > 0.8 {
            self.walls.remove(0);
        }
        let t = self.t;
        g.blur = self
            .walls
            .iter()
            .enumerate()
            .filter_map(|(k, w)| {
                let a = if k == 0 { 1. } else { ease((t - w.at) / 0.7) };
                w.blur.clone().map(|b| (b, a))
            })
            .collect();
        if self.three() && self.x.art.v < 0.5 && self.game.is_none() {
            g.blur.clear()
        }
        let m = m
            || t - self.moved < 1.4
            || t - self.ring_t < 1.4
            || t - self.show.1 < self.show.2 + 1.6
            || self.launch.is_some()
            || (!self.note.0.is_empty() && t - self.note.1 < 3.2)
            || self.walls.last().is_some_and(|w| t - w.at < 1.6);
        // под картинкой игры волны не видно, и перерисовывать нечего
        let wave = self.three() && self.x.art.v.max(self.page.v) < 0.5;
        self.soft = !m && (wave || self.two() || self.p.dust > 0 && !self.three());
        m
    }

    /// Живой фон: если задержаться на игре, начинается её ролик, а без ролика — кадры из магазина
    fn roll(&mut self, g: &G) -> bool {
        let t = self.t;
        let i = self.cur().filter(|i| self.lib[*i].game && !self.p.backgrounds.contains_key(&self.lib[*i].id));
        let app = i.map_or(0, |i| self.lib[i].app);
        let calm = self.stack.is_empty() && self.launch.is_none() && self.game.is_none() && t - self.moved > 1.3;
        let on = self.p.clips && !self.two() && !self.p.own && !self.preview && app > 0 && calm && t - self.show.1 > self.show.2 + 0.5;
        if app != self.clip_was && self.clip.is_none() {
            self.clip_was = 0
        }
        if on && self.clip.is_none() && self.clip_was == 0 {
            // ролик соседней игры скачивается заранее, пока показывается этот
            let next = self.ids.get(self.pos + 1).map_or(0, |i| if self.lib[*i].game { self.lib[*i].app } else { 0 });
            self.clip = Some(Clip::start(app, next));
            self.clip_was = app
        }
        let Some(c) = &mut self.clip else { return false };
        if !on || c.app != app {
            if !c.leaving() {
                // прервали на середине: в другой раз покажем снова
                self.clip_was = 0
            }
            c.leave(t)
        }
        let m = c.step(g, t);
        if c.over(t) {
            self.clip = None
        }
        // картинки декодируются заранее, на одну вперёд
        if let Some((list, at)) = self.clip.as_ref().and_then(|c| c.reel(t)) {
            let n = (at / clip::STILL) as usize;
            for f in list.into_iter().skip(n).take(2) {
                self.pic(&format!("r{}", f.display()), || Src::File(f, 1920));
            }
        }
        m
    }
    /// Кадры из магазина: медленно приближаются и сменяют друг друга
    fn draw_reel(&mut self, g: &mut G, f: R) {
        let Some((list, at)) = self.clip.as_ref().and_then(|c| c.reel(self.t)) else { return };
        let Some(all) = self.clip.as_ref().map(|c| c.fade(self.t)) else { return };
        for (n, p) in list.into_iter().enumerate() {
            let u = at - n as f32 * clip::STILL;
            if !(0. ..clip::STILL + 1.).contains(&u) {
                continue;
            }
            let Some((t, k)) = self.pic(&format!("r{}", p.display()), || Src::File(p, 1920)) else { continue };
            let z = 0.02 + 0.05 * u / clip::STILL;
            // направление движения чередуется
            let side = [(-1., -0.5), (1., 0.4), (-0.6, 1.), (0.8, -1.)][n % 4];
            let to = r(f.x - f.w * z * (1. + side.0 * 0.6), f.y - f.h * z * (1. + side.1 * 0.6), f.w * (1. + 2. * z), f.h * (1. + 2. * z));
            g.image(&t.b, to, 0., ease(u / 1.) * k * all)
        }
    }

    // ---------- отрисовка ----------
    fn pal(&self) -> Pal {
        if self.five() {
            FIVE
        } else if self.ink > 0 {
            [PAPER, GREEN, AQUA][self.ink as usize - 1]
        } else if self.box360() {
            XBOX
        } else if self.two() {
            TWO
        } else if self.three() {
            THREE
        } else if self.p.theme == 1 {
            DAY
        } else {
            NIGHT
        }
    }
    fn hue(&self) -> C {
        C(self.walls.last().map_or(0x6aa8ff, |w| w.hue), 1.)
    }
    fn focus_id(&self) -> (u32, usize, usize, usize) {
        if let Some((s, at)) = self.stack.last() {
            let k = match s {
                Sheet::Search => 1000 + self.ki + self.picking as usize * 500,
                Sheet::Shot(n) => *n,
                _ => 0,
            };
            (3 + self.stack.len() as u32, *at, k, 0)
        } else if self.game.is_some() {
            (2, self.gz, [self.gi, self.filter, self.sel][self.gz.min(2)], 0)
        } else {
            match self.zone {
                Zone::Top => (1, 1, self.ti, 0),
                Zone::Rail => (1, 0, self.pos, self.tab),
                Zone::Panel => (1, 2, self.pi, 0),
                Zone::Dock => (1, 3, self.di, 0),
            }
        }
    }
    fn focus(&mut self, b: R, rad: f32) {
        self.ring_at = Some((b, rad))
    }
    fn hit(&mut self, b: R, a: Act) {
        self.hit_as(b, a, b, if b.h <= 80. { b.h / 2. } else { self.rd(28.) })
    }
    /// b — куда нажимать, show и rad — что подсвечивать
    fn hit_as(&mut self, b: R, act: Act, show: R, rad: f32) {
        let b = match self.view {
            Some(v) => {
                let (y0, y1) = (b.y.max(v.y), (b.y + b.h).min(v.y + v.h));
                if y1 <= y0 {
                    return;
                }
                r(b.x, y0, b.w, y1 - y0)
            }
            None => b,
        };
        self.hits.push(Hit { b, act, show, rad, view: self.view })
    }
    /// Под курсором есть работающая кнопка
    pub fn hovering(&self) -> bool {
        self.mouse.is_some() && self.under().is_some()
    }
    fn under(&self) -> Option<&Hit> {
        let (x, y) = self.mouse?;
        self.hits.iter().rev().find(|h| h.b.has(x, y)).filter(|h| h.rad > 0. && h.b.w < 3000. && h.act != Act::None)
    }
    fn draw_hover(&mut self, g: &mut G) {
        let now = self.under().cloned();
        match (now, self.hover.last_mut()) {
            (Some(h), Some(l)) if l.0.act == h.act => l.0 = h,
            (Some(h), _) => {
                self.hover.push((h, 0.));
                self.live = true
            }
            (None, Some(l)) if l.0.rad > 0. => {
                // пустая запись: всё прежнее гаснет
                let mut h = l.0.clone();
                (h.act, h.rad) = (Act::None, 0.);
                self.hover.push((h, 1.));
                self.live = true
            }
            _ => {}
        }
        let hot = self.pal().hot;
        for (h, a) in self.hover.iter().filter(|h| h.0.rad > 0.) {
            if let Some(v) = h.view {
                g.clip(v)
            }
            g.rect(h.show, h.rad, hot.a(0.13 * a));
            g.stroke(h.show.grow(1.5), h.rad + 1.5, 3., self.hue().mix(hot, 0.72).a(0.8 * a));
            if h.view.is_some() {
                g.unclip()
            }
        }
    }
    /// Рамка фокуса перетекает между элементами, по ней пробегает блик
    fn draw_ring(&mut self, g: &mut G, layer: u32) {
        let Some((b, rad)) = self.ring_at.take() else { return };
        let to = [b.x, b.y, b.w, b.h, rad];
        let id = self.focus_id();
        if self.ring_layer != layer || self.ring[2].v < 1. {
            for (s, v) in self.ring.iter_mut().zip(to) {
                s.set(v)
            }
            self.ring_layer = layer;
        }
        if id != self.ring_id {
            self.ring_id = id;
            self.ring_t = self.t
        }
        for (s, v) in self.ring.iter_mut().zip(to) {
            s.to = v
        }
        let v = self.ring.map(|s| s.v);
        let b = r(v[0], v[1], v[2].max(4.), v[3].max(4.)).grow(6.);
        let rad = v[4] + 6.;
        let hot = self.pal().hot;
        g.stroke(b, rad, 3.5, hot.a(0.96));
        let k = (self.t - self.ring_t) / 1.1;
        if k < 1. {
            let c = self.hue().mix(WHITE, 0.35);
            let x = b.x + b.w * (k * 1.7 - 0.35);
            let q = (b.w * 0.35).max(60.);
            let f = (1. - k).min(0.6) / 0.6;
            g.grad_stroke(b.grow(1.), rad + 1., 6., (x - q, b.y), (x + q, b.y + b.h * 0.4), &[(0., c.a(0.)), (0.5, c.a(0.85 * f)), (1., c.a(0.))]);
        }
    }
    /// Неподвижное меню двумя слоями: фон и всё, что поверх частиц
    pub fn still(&mut self, g: &mut G, w: u32, h: u32) -> windows::core::Result<[ID2D1Bitmap1; 2]> {
        let out = [g.offscreen(w, h)?, g.offscreen(w, h)?];
        g.begin(&out[0], w as f32, h as f32, Some(BLACK));
        self.bare = true;
        self.draw_wall(g);
        g.end()?;
        g.begin(&out[1], w as f32, h as f32, None);
        self.draw(g);
        self.bare = false;
        g.end()?;
        Ok(out)
    }
    /// Кадр из готовых слоёв: заново рисуются только частицы
    pub fn draw_still(&self, g: &mut G, s: &[ID2D1Bitmap1; 2]) {
        g.layer(&s[0]);
        if self.three() {
            self.draw_ribbons(g)
        }
        self.draw_motes(g);
        g.layer(&s[1])
    }
    /// Меню кто-то трогает: фон снова живой
    pub fn stir(&mut self) {
        self.stirred = self.t
    }
    /// Для проверок: полторы минуты прошли
    pub fn doze(&mut self) {
        self.stirred -= NAP
    }
    /// Меню не трогают больше полутора минут: фон замер и рисовать нечего
    pub fn asleep(&self) -> bool {
        self.t - self.stirred > NAP + 3. && !self.preview
    }
    /// Меню давно не трогали
    pub fn resting(&self) -> bool {
        self.t - self.moved > 3.
    }
    pub fn layered(&self) -> bool {
        self.soft && !self.two()
    }
    pub fn draw(&mut self, g: &mut G) {
        self.hits.clear();
        self.view = None;
        let intro = if self.preview { 1. } else { ease((self.t - self.show.1 - self.show.2) / 0.8) };
        if !self.bare {
            self.draw_wall(g);
            self.draw_motes(g)
        }
        // при запуске меню растворяется, остаётся фон игры
        let gone = self.launch.map_or(0., |l| if self.sent { 1. } else { ease((self.t - l.1) / 0.55) });
        if gone >= 1. {
            if let Some((i, at)) = self.launch {
                self.hits.clear();
                self.draw_launch(g, i, self.t - at)
            }
            return;
        }
        g.push(1., 0., 0., 0., 0., 1. - gone);
        let pg = self.page.v;
        let covered = !self.stack.is_empty();
        if pg < 0.995 {
            let k = 1. - 0.05 * pg + 0.04 * (1. - intro);
            g.push(k, W / 2., H / 2., 0., 0., (1. - pg * 1.6) * intro);
            self.draw_home(g);
            if self.game.is_none() && !covered {
                self.draw_ring(g, 1)
            }
            g.pop()
        }
        if self.game.is_some() {
            self.hits.clear()
        }
        if pg > 0.005 {
            let i = self.game.unwrap_or(self.last_game);
            if i < self.lib.len() {
                self.draw_game(g, i, pg);
                if self.game.is_some() && !covered {
                    self.draw_ring(g, 2)
                }
            }
        }
        if !covered {
            if pg > 0.01 {
                let f = g.full();
                let d = if self.pal().light { C(0xeef2f8, 1.) } else { C(0x070a10, 1.) };
                let y = match self.style() {
                    themed::Style::Own => 890.,
                    themed::Style::Five | themed::Style::Three => 944.,
                    // у этих видов своя подложка на всю страницу
                    _ => f.y + f.h,
                };
                g.grad(r(f.x, y, f.w, f.y + f.h - y), 0., (0., y), (0., f.y + f.h), &[(0., d.a(0.)), (0.5, d.a(0.93 * pg)), (1., d.a(pg))])
            }
            self.footer(g, intro)
        }
        self.ring_at = None;
        let s = self.stack.last().map(|s| s.0).or(self.closing);
        if let Some(s) = s {
            self.hits.clear();
            self.hit(r(-2000., -2000., 6000., 6000.), Act::Back);
            self.draw_sheet(g, s);
            self.footer(g, 1.);
        }
        self.draw_hover(g);
        self.draw_note(g);
        g.pop();
        if let Some((i, at)) = self.launch {
            self.draw_launch(g, i, self.t - at)
        }
        if !self.preview {
            self.draw_intro(g)
        }
    }
    fn draw_wall(&mut self, g: &mut G) {
        let f = g.full();
        let p = self.pal();
        if self.old() {
            if self.two() { self.two_wall(g) } else { self.metro_wall(g) }
            if self.game.is_some() || self.page.v > 0.01 {
                if let Some(i) = self.walls.last().and_then(|w| w.img.clone().or(w.blur.clone())) {
                    g.image(&i, f, 0., self.page.v.clamp(0., 1.))
                }
                g.rect(f, 0., C(0x05070c, 0.35 * self.page.v.clamp(0., 1.)));
                self.dim_page(g)
            }
            return;
        }
        let base = self.hue();
        let (a, b) = if p.light {
            (base.mix(WHITE, 0.72), base.mix(WHITE, 0.9))
        } else {
            (base.mix(BLACK, 0.62), base.mix(C(0x05070c, 1.), 0.88))
        };
        g.grad(f, 0., (f.x, f.y), (f.x + f.w, f.y + f.h), &[(0., a), (1., b)]);
        if self.three() {
            self.draw_wave(g);
            let a = self.x.art.v.max(self.page.v).clamp(0., 1.);
            if let Some(w) = self.walls.last().filter(|_| a > 0.01) {
                if let Some(i) = w.img.as_ref().or(w.blur.as_ref()) {
                    g.image(i, f, 0., a)
                }
            }
            if let Some((b, a)) = self.clip.as_ref().and_then(|c| c.show(self.t)) {
                g.image(b, f, 0., a)
            }
            self.draw_reel(g, f);
            let d = C(0x05070c, 1.);
            g.rect(f, 0., d.a(0.24 * a));
            g.grad(f, 0., (f.x, 0.), (f.x + f.w, 0.), &[(0., d.a(0.6 * a)), (0.6, d.a(0.3 * a)), (1., d.a(0.))]);
            self.dim_page(g);
            return;
        }
        let cards = self.p.layout == 0 && self.game.is_none();
        for (k, w) in self.walls.iter().enumerate() {
            let t = self.t - w.at;
            let al = if k == 0 && self.walls.len() > 1 || self.preview { 1. } else { ease(t / 0.7) };
            let z = f.w * 0.035 * (1. - ease(t / 1.6));
            let to = r(f.x - z, f.y - z * f.h / f.w, f.w + 2. * z, f.h + 2. * z * f.h / f.w);
            if let Some(b) = &w.blur {
                g.image(b, to, 0., al)
            }
            if let Some(i) = &w.img {
                g.image(i, to, 0., al)
            }
        }
        if let Some((b, a)) = self.clip.as_ref().and_then(|c| c.show(self.t)) {
            g.image(b, f, 0., a)
        }
        self.draw_reel(g, f);
        if self.five() && self.game.is_none() && self.walls.last().is_none_or(|w| w.img.is_none()) {
            self.draw_dust(g)
        }
        // затемнение, чтобы текст читался на любой картинке
        let d = if p.light { C(0xf3f6fb, 1.) } else { C(0x05070c, 1.) };
        g.rect(f, 0., d.a(if cards { 0.22 } else { 0.1 }));
        g.grad(f, 0., (0., f.y), (0., f.y + f.h), &[(0., d.a(0.62)), (0.2, d.a(0.12)), (0.5, d.a(0.12)), (0.82, d.a(0.72)), (1., d.a(0.92))]);
        if !cards {
            g.grad(f, 0., (f.x, 0.), (f.x + f.w, 0.), &[(0., d.a(0.78)), (0.42, d.a(0.32)), (0.8, d.a(0.))])
        }
        self.dim_page(g)
    }
    fn dim_page(&self, g: &mut G) {
        let (f, d) = (g.full(), if self.pal().light { C(0xf3f6fb, 1.) } else { C(0x05070c, 1.) });
        let v = self.page.v;
        if v > 0.01 {
            let b = if let Some(w) = self.walls.last() { w.blur.clone() } else { None };
            if let Some(b) = b {
                g.image(&b, f, 0., v * 0.55)
            }
            g.rect(f, 0., d.a(0.42 * v))
        }
    }
    /// Синий фон с золотистой пылью для программ без своей картинки
    fn draw_dust(&self, g: &mut G) {
        let f = g.full();
        g.grad(f, 0., (f.x, f.y), (f.x + f.w * 0.6, f.y + f.h), &[(0., C(0x123a7c, 0.94)), (0.55, C(0x0a1c45, 0.96)), (1., C(0x050a1a, 0.98))]);
        g.radial(f, f.x + f.w * 0.72, f.y + f.h * 0.38, 760., &[(0., C(0x4a86e8, 0.34)), (1., C(0x4a86e8, 0.))]);
        for i in 0..70 {
            let h = |k: u32| ((i as u32).wrapping_mul(2654435761u32.wrapping_mul(k)).rotate_left(k * 5) % 1000) as f32 / 1000.;
            let x = f.x + h(3) * f.w;
            // пыль лежит волной
            let y = f.y + f.h * (0.44 + 0.13 * (x / 300.).sin() + 0.34 * (h(7) - 0.5));
            let q = 1.2 + 3.4 * h(11).powi(3);
            g.dot(x, y + 5. * (self.t * 0.5 + i as f32).sin(), q, C(0xffe2a8, 0.10 + 0.42 * h(13)))
        }
    }
    fn logo_mark(&self, g: &G, x: f32, y: f32, k: f32, spin: f32, c: C) {
        g.arc(x, y, 17. * k, 5. * k, 0., 1., c);
        g.ellipse(x, y, 29. * k, 9. * k, -0.6 + spin, 3. * k, c);
    }
    fn draw_intro(&mut self, g: &mut G) {
        let t = self.t - self.show.1;
        if t > self.show.2 + 0.7 || self.show.0 == 2 {
            return;
        }
        let f = g.full();
        let out = ease((t - self.show.2) / 0.65);
        if self.show.0 == 0 {
            if self.show.3 {
                g.rect(f, 0., C(0, 1. - out))
            } else {
                intro::draw(g, t)
            }
            return;
        }
        let a = 1. - out;
        g.rect(f, 0., C(0x05070c, a));
        let inn = ease(t / 0.7);
        g.push(0.8 + 0.2 * inn + 0.5 * out, W / 2., H / 2., 0., 0., inn * a);
        let c = WHITE;
        g.radial(r(W / 2. - 420., H / 2. - 420., 840., 840.), W / 2., H / 2. - 30., 400., &[(0., C(0x7bb7ff, 0.22)), (1., C(0x7bb7ff, 0.))]);
        self.logo_mark(g, W / 2., H / 2. - 40., 3.2, (1. - inn) * 2.4, c);
        g.text("ORBIT", W / 2., H / 2. + 110., 44., 600, c.a(ease((t - 0.3) / 0.6)), 500., Al::M);
        g.pop()
    }
    fn tile(&mut self, g: &mut G, i: usize, b: R) {
        let e = &self.lib[i];
        let (path, name) = (e.icon.clone(), e.name.clone());
        let got = if self.lib[i].source == "Steam" || !self.lib[i].art.as_os_str().is_empty() { self.art(i) } else { self.pic(&format!("i{i}"), || Src::Icon(path)) };
        g.shadow(b.dy(b.h * 0.06), b.w * 0.3, b.w * 0.08, C(0, 0.4));
        match got {
            Some((t, a)) if t.full || !t.pale && self.lib[i].source == "Steam" => {
                g.squircle(b, C(t.hue, 0.6), C(t.hue, 0.3).mix(BLACK, 0.4));
                g.squircle_img(&t.b, b, a)
            }
            Some((t, a)) => {
                let h = C(t.hue, 1.);
                if t.pale {
                    g.squircle(b, h.mix(C(0x39414f, 1.), 0.82), h.mix(C(0x12161e, 1.), 0.9))
                } else {
                    g.squircle(b, h.mix(WHITE, 0.97), h.mix(WHITE, 0.8))
                }
                let q = b.w * 0.155;
                g.contain(&t.b, b.grow(-q), false, a);
            }
            None => {
                g.squircle(b, C(0x4b5870, 1.), C(0x232b3a, 1.));
                let s: String = name.chars().take(1).collect::<String>().to_uppercase();
                g.text(&s, b.cx(), b.cy(), b.w * 0.42, 600, WHITE.a(0.85), b.w, Al::M);
            }
        }
        g.squircle_line(b.grow(-0.75), 1.5, WHITE.a(0.5), WHITE.a(0.08));
    }
    fn glyph_tile(&self, g: &mut G, ch: char, b: R, hi: u32, lo: u32) {
        g.shadow(b.dy(b.h * 0.08), b.w * 0.3, b.w * 0.1, C(lo, 0.55).mix(BLACK, 0.35).a(0.9));
        g.squircle(b, C(hi, 1.), C(lo, 1.));
        g.squircle_line(b.grow(-0.75), 1.5, WHITE.a(0.6), WHITE.a(0.06));
        g.glyph(ch, b.cx(), b.cy() + 1.5, b.w * 0.46, C(0, 0.18));
        g.glyph(ch, b.cx(), b.cy(), b.w * 0.46, WHITE);
    }
    fn header5(&mut self, g: &mut G) {
        let y = 66.;
        let mut x = 96.;
        for (i, n) in TABS.iter().enumerate() {
            let on = 1. - (self.thumb.v - i as f32).abs().min(1.);
            let w = g.text(n, x, y, 29., 600, WHITE.a(0.55 + 0.45 * on), 300., Al::L);
            let b = r(x - 18., y - 28., w + 36., 56.);
            self.hit(b, Act::Tab(i));
            if self.zone == Zone::Top && self.ti == i {
                self.focus(b, 28.)
            }
            x += w + 52.
        }
        let mut x = 1824.;
        x -= g.text(&clock(), x, y, 30., 500, WHITE, 160., Al::R) + 34.;
        // профиль: ваш аватар Steam, если он есть на компьютере
        let me = self.steam.as_ref().map(|s| s.root.join(format!("config/avatarcache/{}.png", s.user + 76561197960265728)));
        for (n, a) in [(5, Act::Open(Sheet::Power)), (4, Act::Open(Sheet::System)), (3, Act::Open(Sheet::Search))] {
            let b = r(x - 56., y - 28., 56., 56.);
            let mut face = false;
            if n == 5 {
                if let Some(p) = me.clone().filter(|p| p.is_file()) {
                    if let Some((t, k)) = self.pic("me", || Src::File(p, 128)) {
                        g.image(&t.b, b.grow(-2.), 26., k);
                        g.stroke(b.grow(-2.), 26., 2., WHITE.a(0.5));
                        face = true
                    }
                }
            }
            if !face {
                g.glyph(['\u{E721}', '\u{E713}', '\u{E77B}'][n - 3], b.cx(), b.cy(), 30., WHITE)
            }
            self.hit(b, a);
            if self.zone == Zone::Top && self.ti == n {
                self.focus(b, 28.)
            }
            x -= 82.
        }
        if let Some(p) = self.power {
            crate::panel::battery(g, x + 6., y, p);
        }
    }
    /// Плитка «Вся библиотека»: цельный значок-полка на синем стекле
    fn shelf5(&mut self, g: &mut G, b: R, rad: f32, f: f32) {
        g.grad(b, rad, (b.x, b.y), (b.x + b.w * 0.75, b.y + b.h), &[(0., C(0x2f7de6, 1.)), (0.5, C(0x1b4fb4, 1.)), (1., C(0x0f2a6b, 1.))]);
        // свет сверху и мягкое сияние под значком
        g.glow(b, rad, b.x + b.w * 0.2, b.y - b.h * 0.1, b.w * 0.95, &[(0., C(0xa9d4ff, 0.5)), (1., C(0xa9d4ff, 0.))]);
        g.glow(b, rad, b.cx(), b.cy() + b.h * 0.12, b.w * 0.55, &[(0., C(0x7cc4ff, mix(0.16, 0.42, f))), (1., C(0x7cc4ff, 0.))]);
        let u = b.w / 100.;
        let foot = b.y + 71. * u;
        // корешки стоят на полке, последний прислонён к остальным
        for (x, h, a) in [(27., 40., 0.96f32), (39.5, 34., 0.78), (52., 43., 0.96)] {
            let q = r(b.x + x * u, foot - h * u, 9.5 * u, h * u);
            g.grad(q, 2.6 * u, (0., q.y), (0., q.y + q.h), &[(0., WHITE.a(a)), (1., C(0xd3e6ff, a * 0.9))])
        }
        let lean = mix(-0.26, -0.34, f);
        g.tilted(b.x + 78. * u, foot, lean, |g| {
            let q = r(-9.5 * u, -39. * u, 9.5 * u, 39. * u);
            g.grad(q, 2.6 * u, (0., q.y), (0., 0.), &[(0., WHITE.a(0.9)), (1., C(0xd3e6ff, 0.8))])
        });
        g.rect(r(b.x + 23. * u, foot + 3.6 * u, 58. * u, 3.6 * u), 1.8 * u, WHITE.a(0.95));
        g.stroke(b.grow(-0.75), rad, 1.5, WHITE.a(0.26))
    }
    /// Квадратная плитка ленты
    fn tile5(&mut self, g: &mut G, n: usize, b: R, f: f32) {
        let rad = mix(18., 24., f);
        g.shadow(b.dy(8.), rad, 16., C(0, 0.4));
        g.rect(b, rad, C(0x1d2434, 0.96));
        let Some(i) = self.ids.get(n).copied() else {
            return self.shelf5(g, b, rad, f);
        };
        if let Some((t, a)) = self.art(i) {
            g.image(&t.b, b, rad, a)
        } else {
            let p = self.lib[i].icon.clone();
            if let Some((t, a)) = self.pic(&format!("i{i}"), || Src::Icon(p)) {
                let h = C(t.hue, 1.);
                let (hi, lo) = if t.pale { (h.mix(C(0x39414f, 1.), 0.8), C(0x161b26, 1.)) } else { (h.mix(WHITE, 0.95), h.mix(WHITE, 0.72)) };
                g.grad(b, rad, (b.x, b.y), (b.x, b.y + b.h), &[(0., hi), (1., lo)]);
                g.contain(&t.b, b.grow(-b.w * 0.2), false, a);
            } else {
                let s: String = self.lib[i].name.chars().take(1).collect::<String>().to_uppercase();
                g.text(&s, b.cx(), b.cy(), b.w * 0.42, 600, WHITE.a(0.85), b.w, Al::M);
            }
        }
        g.stroke(b.grow(-0.75), rad, 1.5, WHITE.a(0.16));
        self.mark(g, i, b)
    }
    fn draw_home5(&mut self, g: &mut G) {
        let p = self.pal();
        self.header5(g);
        let mut v = self.rail();
        v.sort_by(|a, b| a.2.total_cmp(&b.2));
        let ap = if self.preview { 1. } else { ease((self.t - self.moved - 0.05) / 0.34) };
        let name = match self.cur() {
            Some(i) => self.lib[i].name.clone(),
            None => "Библиотека".into(),
        };
        for (n, b, f) in v {
            let on = n == self.pos && self.zone == Zone::Rail;
            let k = if on { self.press.v } else { 1. };
            g.push(k, b.cx(), b.cy(), 0., 0., 1.);
            self.tile5(g, n, b, f);
            g.pop();
            self.hit(b, Act::Card(n));
            if on {
                self.focus(b, 24.)
            }
            if n == self.pos {
                // название стоит справа от выбранной плитки, под соседними
                g.text(&name, b.x + b.w + 24., 140. + 172. - 21., 27., 600, WHITE.a(ap * f), 1200., Al::L);
            }
        }
        let sp = self.switches.entry("center".into()).or_insert(Spring::at(0.));
        sp.to = (self.zone == Zone::Dock) as u32 as f32;
        let cc = sp.v.clamp(0., 1.);
        let slide = 26. * (1. - ap);
        g.push(1., 0., 0., slide, 0., ap);
        let e = self.cur().map(|i| self.lib[i].clone());
        let calm = self.t - self.moved > 0.12 || self.preview;
        if let (Some(i), true) = (self.cur(), calm) {
            self.info_of(i);
        }
        let logo = self.cur().and_then(|i| self.pics.get(&format!("l{i}")).cloned());
        if let Some(t) = logo {
            g.contain(&t.b, r(96., 440., 620., 190.), true, 1.);
        } else {
            let mut size = 76.;
            while g.width(&name, size, 700) > 1100. && size > 40. {
                size -= 6.
            }
            g.text(&name, 94., 566., size, 700, p.fg, 1200., Al::L);
        }
        let mut meta = vec![];
        if let Some(e) = &e {
            meta.push(e.source.clone());
            if (e.app > 0 || e.minutes > 0) && e.game {
                meta.push(hours(e.minutes))
            }
            if e.last > 0 {
                meta.push(format!("Последний запуск: {}", date(e.last)))
            }
        } else if self.ids.is_empty() {
            meta.push(if self.tab == 2 { "Добавьте игру или программу в избранное, и она появится здесь" } else { "Добавьте программу в разделе «Система»" }.into())
        } else {
            meta.push(format!("Всё из раздела «{}»: {}", TABS[self.tab], self.ids.len()))
        }
        g.text(&meta.join("   ·   "), 98., 664., 21., 450, p.dim, 1100., Al::L);
        g.pop();
        if let (Some(i), Some(e)) = (self.cur(), e) {
            let on = |u: &Self, n: usize| u.zone == Zone::Panel && u.pi == n;
            let (a, b) = (on(self, 0), on(self, 1));
            self.button_pill(g, r(96., 700., 300., 70.), '\u{F5B0}', self.verb(i), a, a, Act::Launch(i));
            self.button_pill(g, r(414., 700., 70., 70.), '\u{E712}', "", b, b, Act::Open(Sheet::More(i)));
            g.push(1., 0., 0., slide, 40. * cc, ap * (1. - cc));
            let inf = self.info.get(&self.ikey(i)).cloned().unwrap_or_default();
            for (n, (kind, act)) in self.cards().into_iter().enumerate() {
                let c = r(96. + n as f32 * 436., 816., 416., 156.);
                self.card5(g, e.app, &inf, kind, c);
                self.hit(c, act);
                if on(self, n + 2) {
                    self.focus(c, 18.)
                }
            }
            g.pop()
        }
        if cc > 0.01 {
            self.center5(g, cc)
        }
    }
    fn card5(&mut self, g: &mut G, app: u32, inf: &Info, kind: usize, c: R) {
        let p = self.pal();
        g.glass(c, 18., p.glass, p.edge);
        let x = c.x + 24.;
        match kind {
            0 => {
                let (n, all) = (inf.done(), inf.ach.len());
                let best = inf.ach.iter().filter(|a| a.done).map(|a| a.tier()).max().unwrap_or(0);
                if n == 0 {
                    cup_left(g, x + 34., c.y + 60., 68., 0)
                } else {
                    cup(g, x + 34., c.y + 60., 68., if n == all { 3 } else { best })
                }
                g.text("Прогресс", x + 92., c.y + 42., 24., 600, p.fg, 260., Al::L);
                g.text(&format!("Достижения: {n} из {all}"), x + 92., c.y + 76., 18.5, 450, p.dim, 270., Al::L);
                let q = r(x, c.y + 119., c.w - 48. - 66., 8.);
                g.rect(q, 4., WHITE.a(0.18));
                let k = n as f32 / all.max(1) as f32;
                g.rect(r(q.x, q.y, (q.w * k).max(8.), q.h), 4., WHITE);
                g.text(&format!("{:.0}%", k * 100.), c.x + c.w - 24., q.cy(), 20., 600, p.fg, 80., Al::R);
            }
            1 => {
                let next = inf.ach.iter().filter(|a| !a.done && !a.hidden).max_by(|a, b| a.rarity.unwrap_or(0.).total_cmp(&b.rarity.unwrap_or(0.)));
                let Some(a) = next.or(inf.ach.iter().find(|a| !a.done)) else { return };
                self.badge(g, app, a, r(x, c.y + 32., 92., 92.), 14.);
                let w = c.w - 164.;
                g.text("Следующее достижение", x + 112., c.y + 42., 17., 500, p.dim, w, Al::L);
                g.text(if a.hidden { "Скрытое" } else { &a.name }, x + 112., c.y + 74., 22., 600, p.fg, w, Al::L);
                if let Some(v) = a.rarity {
                    g.text(&format!("есть у {v:.0}% игроков"), x + 112., c.y + 108., 17., 450, p.dim, w, Al::L);
                }
            }
            _ => {
                let s = inf.shots[0].clone();
                if let Some((t, k)) = self.pic(&format!("s{app}:0"), || Src::File(s, 700)) {
                    g.image(&t.b, c, 18., k)
                }
                g.grad(c, 18., (0., c.y), (0., c.y + c.h), &[(0., C(0, 0.05)), (1., C(0, 0.8))]);
                g.text(&format!("Скриншоты: {}", inf.shots.len()), x, c.y + c.h - 30., 22., 600, WHITE, 300., Al::L);
                g.stroke(c.grow(-0.75), 18., 1.5, WHITE.a(0.16))
            }
        }
    }
    /// Центр управления: ряд круглых кнопок выезжает снизу
    fn center5(&mut self, g: &mut G, k: f32) {
        let f = g.full();
        g.grad(r(f.x, 700., f.w, f.y + f.h - 700.), 0., (0., 700.), (0., 960.), &[(0., C(0x04060c, 0.)), (1., C(0x04060c, 0.94 * k))]);
        let d = self.dock();
        let (s, step) = (68., 96.);
        let mut x = W / 2. - (d.len() as f32 * step - (step - s)) / 2.;
        g.push(1., 0., 0., 0., 130. * (1. - k), k);
        for (n, (ch, name, _, _, act, app)) in d.into_iter().enumerate() {
            let on = self.zone == Zone::Dock && self.di == n;
            let q = r(x, 896., s, s);
            let icon = app.and_then(|i| {
                let p = self.lib[i].icon.clone();
                if self.lib[i].source == "Steam" || !self.lib[i].art.as_os_str().is_empty() { self.art(i) } else { self.pic(&format!("i{i}"), || Src::Icon(p)) }
            });
            match icon {
                Some((t, a)) if t.full => g.image(&t.b, q, s / 2., a),
                Some((t, a)) => {
                    g.rect(q, s / 2., if t.pale { C(0x2a3142, 1.) } else { C(0xf2f5fa, 1.) });
                    g.contain(&t.b, q.grow(-15.), false, a);
                }
                None => {
                    g.rect(q, s / 2., if on { WHITE } else { WHITE.a(0.12) });
                    if ch == '\u{1}' {
                        cup(g, q.cx(), q.cy(), 42., 2)
                    } else {
                        g.glyph(if ch == '\0' { '\u{E7AC}' } else { ch }, q.cx(), q.cy(), 27., if on { C(0x0d1119, 1.) } else { WHITE })
                    }
                }
            }
            if on {
                g.text(&name, q.cx(), q.y - 34., 22., 600, WHITE, 420., Al::M);
                self.focus(q, s / 2.)
            }
            if self.zone == Zone::Dock {
                self.hit(q, act)
            }
            x += step
        }
        g.pop()
    }
    fn header(&mut self, g: &mut G) {
        let p = self.pal();
        let y = 66.;
        self.logo_mark(g, 124., y, 1., 0., p.fg);
        g.text("ORBIT", 166., y, 27., 700, p.fg, 200., Al::L);
        // вкладки: сегментированный переключатель
        let (x0, w, h) = (300., 176., 60.);
        g.glass(r(x0, y - h / 2., w * 3. + 12., h), h / 2., p.glass, p.edge);
        g.rect(r(x0 + 6. + self.thumb.v * w, y - h / 2. + 6., w, h - 12.), h / 2., p.fg.a(0.94));
        for (i, n) in TABS.iter().enumerate() {
            let b = r(x0 + 6. + i as f32 * w, y - h / 2. + 6., w, h - 12.);
            let on = 1. - (self.thumb.v - i as f32).abs().min(1.);
            let c = p.fg.mix(if p.light { WHITE } else { C(0x0d1119, 1.) }, on);
            g.text(n, b.cx(), y, 21., 600, c, w, Al::M);
            self.hit(b, Act::Tab(i));
            if self.zone == Zone::Top && self.ti == i {
                self.focus(b, (h - 12.) / 2.)
            }
        }
        // справа: часы, кнопки, состояние
        let mut x = 1824.;
        x -= g.text(&clock(), x, y, 30., 600, p.fg, 160., Al::R) + 28.;
        for (n, (ch, a)) in [
            ('\u{E7E8}', Act::Open(Sheet::Power)),
            ('\u{E713}', Act::Open(Sheet::System)),
            ('\u{E9E9}', Act::Open(Sheet::Quick)),
            ('\u{E721}', Act::Open(Sheet::Search)),
        ]
        .into_iter()
        .enumerate()
        {
            let b = r(x - 60., y - 30., 60., 60.);
            g.glass(b, 30., p.glass, p.edge);
            g.glyph(ch, b.cx(), b.cy(), 23., p.fg);
            self.hit(b, a);
            if self.zone == Zone::Top && self.ti == 6 - n {
                self.focus(b, 30.)
            }
            x -= 72.;
        }
        let vol = if self.st.level < 0 { "—".into() } else { format!("{}%", self.st.level) };
        let mut parts = vec![
            (if self.st.mute { '\u{E74F}' } else { '\u{E767}' }, vol),
            ('\u{E950}', format!("{}%", self.st.ram)),
            (if self.st.net == "Wi-Fi" { '\u{E701}' } else { '\u{E839}' }, self.st.net.to_string()),
            ('\u{E702}', self.st.bt.to_string()),
        ];
        if let Some(p) = self.power {
            parts.insert(0, ('\u{E7FC}', p.text()))
        }
        let ws: Vec<f32> = parts.iter().map(|q| g.width(&q.1, 19., 500) + 56.).collect();
        let tw = ws.iter().sum::<f32>() + 20.;
        let b = r(x - tw - 2., y - 30., tw, 60.);
        g.glass(b, 30., p.glass, p.edge);
        let mut cx = b.x + 20.;
        for (q, w) in parts.iter().zip(ws) {
            g.glyph(q.0, cx + 11., y, 19., p.fg);
            g.text(&q.1, cx + 30., y, 19., 500, p.fg, 160., Al::L);
            cx += w
        }
        self.hit(b, Act::Open(Sheet::Quick));
    }
    fn card(&mut self, g: &mut G, i: usize, b: R, f: f32) {
        let rad = if self.p.layout == 0 { 30. } else { 34. };
        let p = self.pal();
        if f > 0.02 && self.p.glow > 0 {
            let c = self.hue().mix(WHITE, 0.12);
            g.shadow(b, rad, 34. + 26. * self.p.glow as f32, c.a(f * 0.34 * self.p.glow as f32))
        }
        g.shadow(b.dy(12.), rad, 26., C(0, 0.42));
        let has = !self.lib[i].art.as_os_str().is_empty();
        if has {
            g.rect(b, rad, C(0x1a202c, 0.9));
            if let Some((t, a)) = self.art(i) {
                g.image(&t.b, b, rad, a);
            }
            if self.p.layout == 0 {
                // лёгкий блик сверху, как на глянцевой коробке
                g.grad(b, rad, (b.x, b.y), (b.x + b.w * 0.4, b.y + b.h * 0.5), &[(0., WHITE.a(0.10 + 0.05 * f)), (1., WHITE.a(0.))]);
            }
            g.grad_stroke(b.grow(-1.), rad - 1., 2., (b.x, b.y), (b.x, b.y + b.h), &[(0., WHITE.a(0.42)), (1., WHITE.a(0.10))]);
        } else if self.p.layout == 0 {
            g.glass(b, rad, p.glass.a(0.85), p.edge);
            let q = b.w * 0.56;
            self.tile(g, i, r(b.cx() - q / 2., b.y + b.h * 0.13, q, q));
            let e = &self.lib[i];
            let (n, s) = (e.name.clone(), e.source.clone());
            g.text(&n, b.cx(), b.y + b.h * 0.72, 22. + 2. * f, 600, p.fg, b.w - 36., Al::M);
            g.text(&s, b.cx(), b.y + b.h * 0.80, 18., 400, p.dim, b.w - 36., Al::M);
        } else {
            self.tile(g, i, b)
        }
        self.mark(g, i, b)
    }
    /// Положение карточки n при текущей прокрутке
    fn rail(&self) -> Vec<(usize, R, f32)> {
        let (nw, nh, aw, ah, gap, cy, back, slots) = if self.p.layout == 0 {
            (256., 384., 300., 450., 28., 352., 150., 1.)
        } else if self.five() {
            (112., 112., 172., 172., 14., 226., 0., 0.)
        } else {
            (132., 132., 178., 178., 24., 216., 156., 2.)
        };
        let (five, total) = (self.five(), self.slots());
        let s = self.scroll.v;
        let n = s.floor();
        let fr = s - n;
        let f = |i: i32| (1. - (i as f32 - s).abs()).clamp(0., 1.);
        let w = |i: i32| mix(nw, aw, f(i));
        let mut out = vec![];
        let x0 = 96. + s.clamp(0., slots) * back - fr * (nw + gap);
        let mut add = |i: i32, x: f32| {
            if i >= 0 && (i as usize) < total && x < W + 400. && x > -700. {
                let h = mix(nh, ah, f(i));
                // появление ленты после смены раздела — волной
                let k = if self.preview { 1. } else { ease((self.t - self.since - 0.035 * (i as f32 - s).max(0.)) / 0.45) };
                out.push((i as usize, r(x + 60. * (1. - k), if five { cy - ah / 2. } else { cy - h / 2. }, w(i), h), f(i)))
            }
        };
        let mut x = x0;
        for i in 0..18 {
            let i = n as i32 + i;
            add(i, x);
            x += w(i) + gap
        }
        let mut x = x0;
        for i in 1..6 {
            let i = n as i32 - i;
            x -= w(i) + gap;
            add(i, x)
        }
        out
    }
    fn button_pill(&mut self, g: &mut G, b: R, ch: char, s: &str, main: bool, on: bool, a: Act) {
        let p = self.pal();
        let k = if on { self.press.v } else { 1. };
        g.push(k, b.cx(), b.cy(), 0., 0., 1.);
        let ink = if main {
            g.shadow(b.dy(5.), b.h / 2., 14., C(0, 0.3));
            g.rect(b, b.h / 2., p.fg);
            if p.light { WHITE } else { C(0x0d1119, 1.) }
        } else {
            g.glass(b, b.h / 2., p.glass, p.edge);
            g.rect(b, b.h / 2., p.cell.a(1.3));
            p.fg
        };
        if s.is_empty() {
            g.glyph(ch, b.cx(), b.cy(), 25., ink)
        } else {
            let w = g.width(s, 24., 600);
            let x = b.cx() - (w + 36.) / 2.;
            g.glyph(ch, x + 11., b.cy(), 21., ink);
            g.text(s, x + 36., b.cy(), 24., 600, ink, b.w, Al::L);
        }
        g.pop();
        self.hit(b, a);
        if on {
            self.focus(b, b.h / 2.)
        }
    }
    fn draw_home(&mut self, g: &mut G) {
        if self.three() {
            return self.draw_cross(g);
        }
        if self.old() {
            return if self.two() { self.draw_two(g) } else { self.draw_metro(g) };
        }
        if self.five() {
            return self.draw_home5(g);
        }
        let p = self.pal();
        self.header(g);
        // лента: сначала дальние карточки, выбранная — поверх
        let mut v = self.rail();
        v.sort_by(|a, b| a.2.total_cmp(&b.2));
        for (n, b, f) in v {
            let i = self.ids[n];
            let on = n == self.pos && self.zone == Zone::Rail;
            let k = if on { self.press.v } else { 1. };
            g.push(k, b.cx(), b.cy(), 0., 0., 1.);
            self.card(g, i, b, f);
            g.pop();
            let rad = if self.p.layout == 0 { 30. } else { 34. };
            self.hit_as(b, Act::Card(n), b, rad);
            if on {
                self.focus(b, rad)
            }
        }
        let Some(i) = self.cur() else {
            let b = r(96., 160., 900., 220.);
            g.glass(b, 40., p.glass, p.edge);
            g.text("Здесь пока пусто", 144., 240., 38., 650, p.fg, 800., Al::L);
            let s = if self.tab == 2 { "Добавьте игру или программу в избранное, и она появится здесь" } else { "Добавьте программу в разделе «Система»" };
            g.text(s, 144., 300., 23., 400, p.dim, 800., Al::L);
            self.draw_dock(g);
            return;
        };
        let e = self.lib[i].clone();
        let calm = self.t - self.moved > 0.12 || self.preview;
        let inf = if calm { self.info_of(i) } else { self.info.get(&self.ikey(i)).cloned().unwrap_or_default() };
        let ap = if self.preview { 1. } else { ease((self.t - self.moved - 0.05) / 0.34) };
        let slide = 22. * (1. - ap);
        let mut meta = vec![e.source.clone()];
        if (e.app > 0 || e.minutes > 0) && e.game {
            meta.push(hours(e.minutes));
        }
        if e.last > 0 {
            meta.push(format!("Последний запуск: {}", date(e.last)))
        }
        let meta = meta.join("   ·   ");
        let acts = self.panel();
        let on = |u: &Self, n: usize| u.zone == Zone::Panel && u.pi == n;
        let btn = |u: &mut Self, g: &mut G, x: f32, y: f32| {
            let mut x = x;
            for (n, a) in acts.iter().enumerate() {
                let f = on(u, n);
                let (ch, s, w) = match a {
                    Act::Launch(n) => ('\u{F5B0}', u.verb(*n), 236.),
                    Act::Game(_) => ('\u{E946}', "Об игре", 206.),
                    Act::Star(_) => (if u.p.favorites.contains(&e.id) { '\u{E735}' } else { '\u{E734}' }, "", 66.),
                    _ => ('\u{E712}', "", 66.),
                };
                u.button_pill(g, r(x, y, w, 66.), ch, s, n == 0, f, a.clone());
                x += w + 16.
            }
        };
        if self.p.layout == 0 {
            let b = r(96., 614., 1728., 206.);
            g.glass(b, 44., p.glass, p.edge);
            g.push(1., 0., 0., slide, 0., ap);
            let q = r(b.x + 32., b.y + 28., 72., 72.);
            self.tile(g, i, q);
            g.text(&e.name, q.x + 94., b.y + 46., 35., 650, p.fg, 820., Al::L);
            g.text(&meta, q.x + 94., b.y + 86., 20., 450, p.dim, 860., Al::L);
            g.pop();
            btn(self, g, b.x + 32., b.y + 118.);
            self.trophies(g, i, &inf, r(b.x + 1080., b.y, 648., b.h), ap);
        } else {
            g.push(1., 0., 0., slide, 0., ap);
            let logo = self.pics.get(&format!("l{i}")).cloned();
            if let Some(t) = logo {
                g.contain(&t.b, r(100., 384., 640., 170.), true, 1.);
            } else {
                let mut size = 72.;
                while g.width(&e.name, size, 700) > 1050. && size > 40. {
                    size -= 6.
                }
                g.text(&e.name, 98., 480., size, 700, p.fg, 1100., Al::L);
            }
            g.text(&meta, 100., 602., 22., 500, p.dim, 1000., Al::L);
            g.pop();
            btn(self, g, 98., 650.);
            if !inf.ach.is_empty() {
                let b = r(1176., 614., 648., 206.);
                g.glass(b, 44., p.glass, p.edge);
                self.trophies(g, i, &inf, b, ap)
            }
        }
        self.draw_dock(g);
    }
    fn badge(&mut self, g: &mut G, app: u32, a: &Ach, b: R, rad: f32) {
        let name = if a.done || a.gray.is_empty() { a.icon.clone() } else { a.gray.clone() };
        g.rect(b, rad, C(0x1a202c, 0.75));
        if let Some((t, k)) = self.pic(&format!("b{app}/{name}"), || Src::Badge(app, name.clone())) {
            g.image(&t.b, b, rad, k * if a.done { 1. } else { 0.72 })
        } else {
            g.glyph(if a.done { '\u{E73E}' } else { '\u{E72E}' }, b.cx(), b.cy(), b.w * 0.34, WHITE.a(0.5))
        }
        g.stroke(b.grow(-0.75), rad, 1.5, WHITE.a(0.22))
    }
    fn ring_progress(&self, g: &mut G, x: f32, y: f32, q: f32, done: usize, all: usize) {
        let p = self.pal();
        let k = done as f32 / all.max(1) as f32;
        g.arc(x, y, q, q * 0.17, 0., 1., p.fg.a(0.14));
        g.arc(x, y, q, q * 0.17, 0., k, if p.light { self.hue().mix(BLACK, 0.25) } else { self.hue().mix(WHITE, 0.45) });
        g.text(&format!("{:.0}%", k * 100.), x, y, q * 0.52, 650, p.fg, q * 2., Al::M);
    }
    fn trophies(&mut self, g: &mut G, i: usize, inf: &Info, b: R, ap: f32) {
        if inf.ach.is_empty() {
            return;
        }
        let p = self.pal();
        let (n, all) = (inf.done(), inf.ach.len());
        g.rect(r(b.x, b.y + 34., 1.5, b.h - 68.), 1., p.fg.a(if self.p.layout == 0 { 0.16 } else { 0. }));
        g.push(1., 0., 0., 26. * (1. - ap), 0., ap);
        self.ring_progress(g, b.x + 98., b.cy(), 50., n, all);
        let x = b.x + 184.;
        g.text("Достижения", x, b.y + 48., 24., 600, p.fg, 260., Al::L);
        g.text(&format!("{n} из {all}"), b.x + b.w - 36., b.y + 48., 22., 500, p.dim, 200., Al::R);
        let app = self.lib[i].app;
        for (k, a) in inf.ach.iter().take(5).enumerate() {
            self.badge(g, app, a, r(x + k as f32 * 86., b.y + 88., 74., 74.), 20.)
        }
        g.pop();
        self.hit(b, Act::Game(i));
    }
    fn draw_dock(&mut self, g: &mut G) {
        let p = self.pal();
        let d = self.dock();
        let (s, gap) = (78., 20.);
        let seps = [4, d.len() - 3];
        let w = d.len() as f32 * (s + gap) - gap + 56. + seps.len() as f32 * 26.;
        let b = r(W / 2. - w / 2., 846., w, 118.);
        g.glass(b, 42., p.glass, p.edge);
        let mut x = b.x + 28.;
        for (n, (ch, name, hi, lo, act, app)) in d.into_iter().enumerate() {
            if seps.contains(&n) {
                g.rect(r(x + 2., b.y + 34., 1.5, 50.), 1., p.fg.a(0.2));
                x += 26.
            }
            let on = self.zone == Zone::Dock && self.di == n;
            let key = format!("dock{n}");
            let sp = self.switches.entry(key).or_insert(Spring::at(0.));
            sp.to = on as u32 as f32;
            let k = sp.v;
            let q = r(x, b.y + 20. - 14. * k, s, s).grow(5. * k);
            match app {
                Some(i) => self.tile(g, i, q),
                None if ch == '\u{1}' => {
                    self.glyph_tile(g, ' ', q, hi, lo);
                    cup(g, q.cx(), q.cy(), q.w * 0.62, 2)
                }
                None => self.glyph_tile(g, ch, q, hi, lo),
            }
            if k > 0.02 {
                let tw = g.width(&name, 20., 600).min(360.) + 40.;
                let t = r(q.cx() - tw / 2., q.y - 64. + 8. * (1. - k), tw, 44.);
                g.push(1., 0., 0., 0., 0., k);
                g.shadow(t.dy(4.), 22., 10., C(0, 0.35));
                g.rect(t, 22., if p.light { C(0xffffff, 0.98) } else { C(0x1b212c, 0.98) });
                g.text(&name, t.cx(), t.cy(), 20., 600, p.fg, 340., Al::M);
                g.pop()
            }
            self.hit_as(q, act, q, q.w * 0.31);
            if on {
                self.focus(q, q.w * 0.31)
            }
            x += s + gap
        }
    }

    /// Откуда игра, сколько сыграно и установлена ли
    fn about(&self, i: usize) -> Vec<String> {
        let e = &self.lib[i];
        let mut m = vec![e.source.clone()];
        if e.app > 0 || e.minutes > 0 {
            m.push(hours(e.minutes))
        }
        if e.last > 0 {
            m.push(format!("Последний запуск: {}", date(e.last)))
        }
        if let Some(n) = self.spans.get(&e.app).copied().flatten().filter(|n| *n >= 60) {
            m.push(format!("В среднем играют {} ч", n / 60))
        }
        if e.absent {
            m.push(match self.loading(i) {
                Some(l) if l.paused => format!("Загрузка на паузе: {:.0}%", l.share() * 100.),
                Some(l) if l.all > 0 => format!("Загрузка: {:.0}%", l.share() * 100.),
                Some(_) => "Готовится к загрузке".into(),
                None => "Не установлена".into(),
            })
        }
        m
    }
    // ---------- страница игры ----------
    fn draw_game(&mut self, g: &mut G, i: usize, v: f32) {
        if self.style() != themed::Style::Own {
            return self.game_page(g, i, v);
        }
        let p = self.pal();
        let e = self.lib[i].clone();
        let inf = self.info_of(i);
        self.gscroll.to = match self.gz {
            2 => 470. + ((self.sel / 3) as f32 - 1.).max(0.) * if self.filter == 3 { 330. } else { 142. },
            _ => 0.,
        };
        let sy = self.gscroll.v;
        let a = ((v - 0.25) / 0.75).clamp(0., 1.);
        let live = self.game.is_some();
        // обложка перелетает с ленты на страницу
        let to = r(96., 96., 296., 444.).dy(-sy);
        let from = self.rail().into_iter().find(|x| self.ids.get(x.0) == Some(&i)).map_or(to, |x| x.1);
        let c = from.mix(to, v.clamp(0., 1.1));
        g.push(1., 0., 0., 0., 0., (v * 4.).min(1.));
        let cr = self.rd(30.);
        g.shadow(c.dy(14.), cr, 34., C(0, 0.5));
        if e.art.as_os_str().is_empty() {
            g.glass(c, cr, p.glass, p.edge);
            let q = (c.w * 0.6).min(c.h * 0.8);
            self.tile(g, i, r(c.cx() - q / 2., c.cy() - q / 2., q, q))
        } else if let Some((t, k)) = self.art(i) {
            g.image(&t.b, c, cr, k);
            g.stroke(c.grow(-1.), cr - 1., 2., WHITE.a(0.2))
        }
        g.pop();
        g.push(1., 0., 0., 60. * (1. - a), -sy, a);
        let x = 448.;
        if let Some(t) = self.pics.get(&format!("l{i}")).cloned() {
            g.contain(&t.b, r(x, 104., 640., 170.), true, 1.);
        } else {
            let mut s = 64.;
            while g.width(&e.name, s, 700) > 800. && s > 34. {
                s -= 4.
            }
            g.text(&e.name, x, 200., s, 700, p.fg, 820., Al::L);
        }
        g.text(&e.name, x, 322., 30., 600, p.fg, 800., Al::L);
        let m = self.about(i);
        g.text(&m.join("   ·   "), x, 366., 21., 450, p.dim, 820., Al::L);
        let star = self.p.favorites.contains(&e.id);
        let f = |u: &Self, n| live && u.gz == 0 && u.gi == n;
        let (f0, f1, f2, f3) = (f(self, 0), f(self, 1), f(self, 2), f(self, 3));
        let play = if e.absent { '\u{E896}' } else { '\u{F5B0}' };
        self.button_pill(g, r(x, 432., 260., 72.), play, self.verb(i), true, f0, Act::Launch(i));
        self.button_pill(g, r(x + 278., 432., 72., 72.), if star { '\u{E735}' } else { '\u{E734}' }, "", false, f1, Act::Star(i));
        self.button_pill(g, r(x + 368., 432., 72., 72.), '\u{E9D9}', "", false, f2, Act::Open(Sheet::Advice(i)));
        self.button_pill(g, r(x + 458., 432., 72., 72.), '\u{E712}', "", false, f3, Act::Open(Sheet::More(i)));
        let tip = ["", if star { "Убрать из избранного" } else { "В избранное" }, "Графика под нужный FPS", "Ещё"][if live && self.gz == 0 { self.gi.min(3) } else { 0 }];
        g.text(tip, x + 552., 468., 20., 550, p.dim, 300., Al::L);
        if !inf.ach.is_empty() {
            let b = r(1304., 96., 520., 444.);
            g.glass(b, self.rd(44.), p.glass, p.edge);
            let (n, all) = (inf.done(), inf.ach.len());
            self.ring_progress(g, b.x + 110., b.y + 118., 66., n, all);
            g.text("Достижения", b.x + 212., b.y + 84., 28., 650, p.fg, 280., Al::L);
            g.text(&format!("Получено {n} из {all}"), b.x + 212., b.y + 124., 21., 450, p.dim, 290., Al::L);
            if let Some(l) = inf.ach.iter().find(|a| a.done && a.time > 0) {
                g.text(&format!("Последнее: {}", date(l.time)), b.x + 212., b.y + 156., 19., 450, p.dim, 290., Al::L);
            }
            let mut count = [0usize; 4];
            for a in inf.ach.iter().filter(|a| a.done) {
                count[a.tier()] += 1
            }
            count[3] = count[3].max((n == all) as usize);
            for (k, t) in [3usize, 2, 1, 0].into_iter().enumerate() {
                let cx = b.x + 77. + k as f32 * 122.;
                let on = if count[t] > 0 { 1. } else { 0.32 };
                g.push(1., 0., 0., 0., 0., on);
                cup(g, cx, b.y + 270., 62., t);
                g.pop();
                g.text(&count[t].to_string(), cx, b.y + 330., 28., 650, p.fg.a(on.max(0.5)), 100., Al::M);
                g.text(crate::toast::TIERS[t].2, cx, b.y + 366., 17., 450, p.dim, 120., Al::M);
            }
        }
        // фильтр
        let names = [
            format!("Все  {}", inf.ach.len()),
            format!("Получены  {}", inf.done()),
            format!("Впереди  {}", inf.ach.len() - inf.done()),
            format!("Скриншоты  {}", inf.shots.len()),
        ];
        let set = self.filters(i);
        let nf = set.len();
        let mut fx = 96.;
        let mut fr = None;
        for (n, s) in names.iter().enumerate().filter(|x| set.contains(&x.0)) {
            let w = g.width(s, 21., 600) + 56.;
            let b = r(fx, 588., w, 56.);
            let on = self.filter == n;
            if on {
                g.rect(b, 28., p.fg.a(0.94))
            } else {
                g.glass(b, 28., p.glass, p.edge)
            }
            g.text(s, b.cx(), b.cy(), 21., 600, if on { if p.light { WHITE } else { C(0x0d1119, 1.) } } else { p.fg }, w, Al::M);
            if live {
                self.hit(b.dy(-sy), Act::Filter(n));
                if on && self.gz == 1 {
                    fr = Some(b.dy(-sy))
                }
            }
            fx += w + 14.
        }
        if let Some(b) = fr {
            self.focus(b, 28.)
        }
        if live && self.gz == 0 {
            if let Some((b, q)) = self.ring_at {
                self.focus(b.dy(-sy), q)
            }
        }
        let cw = 562.;
        if self.filter == 3 {
            let shots = inf.shots.clone();
            for (n, s) in shots.into_iter().enumerate() {
                let b = r(96. + (n % 3) as f32 * (cw + 21.), 676. + (n / 3) as f32 * 330., cw, 312.);
                if b.y - sy > H || b.y + b.h - sy < 0. {
                    continue;
                }
                g.rect(b, 26., C(0x1a202c, 0.8));
                if let Some((t, k)) = self.pic(&format!("s{}:{n}", self.ikey(i)), || Src::File(s, 700)) {
                    g.image(&t.b, b, 26., k)
                }
                g.stroke(b.grow(-1.), 25., 2., WHITE.a(0.2));
                if live {
                    self.hit_as(b.dy(-sy), Act::Badge(n), b.dy(-sy), 26.);
                    if self.gz == 2 && self.sel == n {
                        self.focus(b.dy(-sy), 26.)
                    }
                }
            }
        } else {
            let list = self.list(i);
            if inf.ach.is_empty() {
                let s = if e.emu.is_some() {
                    crate::emu::why(&e)
                } else if e.app > 0 {
                    "Steam ещё не сохранил достижения этой игры на компьютере или их у неё нет"
                } else {
                    "Достижения показываются для игр из Steam"
                };
                g.text(s, 98., if nf > 0 { 710. } else { 620. }, 23., 450, p.dim, 1500., Al::L);
            }
            for (n, k) in list.into_iter().enumerate() {
                let b = r(96. + (n % 3) as f32 * (cw + 21.), 676. + (n / 3) as f32 * 142., cw, 124.);
                if b.y - sy > H || b.y + b.h - sy < -20. {
                    continue;
                }
                let ac = &inf.ach[k];
                g.glass(b, cr, if ac.done { p.glass } else { p.glass.a(0.75) }, p.edge.a(if ac.done { 1. } else { 0.5 }));
                self.badge(g, e.app, ac, r(b.x + 18., b.y + 20., 84., 84.), cr * 0.73);
                let tx = b.x + 122.;
                let tw = b.w - 122. - 78.;
                let secret = ac.hidden && !ac.done;
                let fade = if ac.done { 1. } else { 0.86 };
                g.text(if secret { "Скрытое достижение" } else { &ac.name }, tx, b.y + 30., 22., 600, p.fg.a(fade), tw, Al::L);
                let d = if secret { "Описание откроется после получения" } else { &ac.desc };
                g.para(d, tx, b.y + 46., 17., 450, p.dim, tw, 2);
                let mut foot = vec![];
                if ac.done && ac.time > 0 {
                    foot.push(date(ac.time))
                }
                if !ac.done && ac.max > 1 {
                    foot.push(format!("{} / {}", ac.cur, ac.max))
                }
                if let Some(v) = ac.rarity {
                    foot.push(format!("есть у {v:.0}% игроков"))
                }
                g.text(&foot.join("  ·  "), tx, b.y + 106., 15.5, 500, p.dim.a(0.9), tw, Al::L);
                if !ac.done && ac.max > 1 {
                    let q = r(b.x + b.w - 66., b.y + 104., 46., 5.);
                    g.rect(q, 3., p.fg.a(0.18));
                    g.rect(r(q.x, q.y, q.w * ac.cur as f32 / ac.max as f32, q.h), 3., p.fg)
                }
                if ac.done {
                    cup(g, b.x + b.w - 43., b.y + 58., 46., ac.tier())
                } else {
                    cup_left(g, b.x + b.w - 43., b.y + 58., 46., ac.tier())
                }
                if live {
                    self.hit_as(b.dy(-sy), Act::Badge(n), b.dy(-sy), cr);
                    if self.gz == 2 && self.sel == n {
                        self.focus(b.dy(-sy), cr)
                    }
                }
            }
        }
        g.pop();
    }

    // ---------- листы ----------
    fn draw_sheet(&mut self, g: &mut G, s: Sheet) {
        let p = self.pal();
        let f = g.full();
        let v = self.sheet.v;
        let a = v.clamp(0., 1.);
        g.rect(f, 0., if p.light { C(0x6b7890, 0.42 * a) } else { C(0x03050a, 0.58 * a) });
        let live = !self.stack.is_empty();
        let sel = self.stack.last().map_or(0, |s| s.1);
        match s {
            Sheet::Search => self.draw_search(g, a, live, sel),
            Sheet::Library => self.draw_library(g, a, live, sel),
            Sheet::Shop => self.draw_shop(g, a, live, sel),
            Sheet::Ware(app) => self.draw_ware(g, app, a, live, sel),
            Sheet::Gallery(_) => self.draw_gallery(g, a, live, sel),
            Sheet::Stats => self.draw_stats(g, a, live, sel),
            Sheet::Resume(i) => self.draw_resume(g, i, a, live, sel),
            Sheet::Shot(n) => {
                let Some(i) = self.game else { return };
                let app = self.ikey(i);
                let inf = self.info_of(i);
                let Some(path) = inf.shots.get(n).cloned() else { return };
                g.push(0.9 + 0.1 * v, W / 2., H / 2., 0., 0., a);
                let small = self.pics.get(&format!("s{app}:{n}")).cloned();
                let big = self.pic(&format!("S{app}:{n}"), || Src::File(path, 1920)).map(|t| t.0);
                if let Some(t) = big.or(small) {
                    let sz = unsafe { t.b.GetSize() };
                    let k = (1660. / sz.width).min(900. / sz.height);
                    let b = r(W / 2. - sz.width * k / 2., 500. - sz.height * k / 2., sz.width * k, sz.height * k);
                    let rad = self.rd(28.);
                    g.shadow(b.dy(16.), rad, 40., C(0, 0.6));
                    if self.box360() {
                        g.rect(b.grow(8.), 0., C(0xe9ebe9, 1.))
                    }
                    g.image(&t.b, b, rad, 1.);
                }
                g.pop()
            }
            _ if self.box360() => self.draw_list360(g, s, v, a, live, sel),
            _ => {
                let rows = self.rows_of(s);
                let (title, help) = self.title_of(s);
                // в виде PlayStation 3 всё, что состоит из строк, выезжает справа
                let side = self.drawer3(s);
                let quick = s == Sheet::Quick;
                let drawer = quick || side;
                let rh = 82.;
                // настройки PlayStation 5 занимают весь экран, вопросы остаются окном
                let deck = self.style() == themed::Style::Deck;
                let flat = (self.five() || self.two() || deck) && !drawer && !matches!(s, Sheet::ShellAsk | Sheet::StrictAsk | Sheet::More(_) | Sheet::Power | Sheet::Keep | Sheet::ShotAsk(_) | Sheet::Shelves(_));
                let rad = self.rd(48.);
                let hh = if help.is_empty() {
                    0.
                } else if matches!(s, Sheet::ShellAsk | Sheet::StrictAsk) {
                    78.
                } else {
                    46.
                };
                let w = if side { 800. } else if drawer { 620. } else if flat { 1460. } else if matches!(s, Sheet::Advice(_)) { 1240. } else { 920. };
                let full = rows.len() as f32 * (rh + 8.) + 150. + hh;
                let h = if side { f.h + 8. } else if drawer { 1032. } else if flat { 920. } else { full.min(920.) };
                let b = if side { r(f.x + f.w - w, f.y - 4., w + 8., h) } else if drawer { r(W - w - 24., 24., w, h) } else { r(W / 2. - w / 2., 500. - h / 2., w, h) };
                if drawer {
                    g.push(1., 0., 0., (w + 60.) * (1. - v), 0., (a * 2.).min(1.))
                } else {
                    g.push(0.92 + 0.08 * v, W / 2., 500., 0., 30. * (1. - v), a)
                }
                if flat && !self.five() {
                    self.page_back(g, 1.);
                    if deck {
                        g.rect(r(74., b.y + if help.is_empty() { 104. } else { 134. }, W - 148., 1.2), 0., p.fg.a(0.5))
                    }
                } else if flat {
                    let v = [C(0x141c2e, 0.985), C(0x0b0f19, 0.985), C(0x07090f, 0.985)];
                    g.grad(f.grow(200.), 0., (0., f.y), (0., f.y + f.h), &[(0., v[0]), (0.5, v[1]), (1., v[2])]);
                } else {
                    g.shadow(b.dy(18.), rad, 50., C(0, 0.5));
                    if deck {
                        g.rect(b, rad, if p.light { C(0xebebed, 1.) } else { C(0x2b2c30, 1.) });
                        g.stroke(b.grow(-0.75), rad, 1.5, p.fg.a(0.22))
                    } else {
                        g.glass(b, rad, p.sheet, p.edge)
                    }
                }
                if quick {
                    g.text(&title, b.x + 40., b.y + 62., 46., 650, p.fg, 300., Al::L);
                    let used = format!("Память: {:.1} ГБ, {}%", self.st.used, self.st.ram);
                    g.text(&used, b.x + b.w - 40., b.y + 66., 20., 450, p.dim, 320., Al::R);
                } else {
                    self.say(g, &title, b.x + 44., b.y + 62., 36., 650, if self.two() { C(0xe8dc4a, 1.) } else { p.fg }, w - 88., Al::L);
                }
                if !help.is_empty() {
                    g.para(help, b.x + 44., b.y + 96., 19., 450, p.dim, w - 88., 3);
                }
                let top = b.y + 114. + hh;
                let view = b.h - 114. - hh - if side { 104. } else { 28. };
                let step = rh + 8.;
                let max = (rows.len() as f32 * step - 8. - view).max(0.);
                if live {
                    self.lscroll.to = (sel as f32 * step - (view - rh) / 2.).clamp(0., max);
                    if self.lscroll.v == 0. && self.preview {
                        self.lscroll.set(self.lscroll.to)
                    }
                }
                let sy = self.lscroll.v;
                g.clip(r(b.x, top - 10., b.w, view + 20.));
        self.view = Some(r(b.x, top - 10., b.w, view + 20.));
                for (n, q) in rows.into_iter().enumerate() {
                    let c = r(b.x + 28., top + n as f32 * step - sy, b.w - 56., rh);
                    if c.y > b.y + b.h || c.y + c.h < top - 20. {
                        continue;
                    }
                    if live {
                        // строка без действия не подсвечивается: сразу видно, что она просто для сведения
                        self.hit_as(c, Act::Row(n), c, if q.act == Act::None { 0. } else { self.rd(26.) });
                    }
                    self.ink = if self.two() && live && n == sel { 3 } else { 0 };
                    self.draw_row(g, q, c, live && n == sel, flat);
                    self.ink = 0;
                }
                if live {
                    self.draw_ring(g, 3 + self.stack.len() as u32);
                }
                g.unclip();
                self.view = None;
                if max > 0. {
                    let t = view * view / (view + max);
                    g.rect(r(b.x + b.w - 14., top + (view - t) * sy / max, 5., t), 3., p.fg.a(0.3))
                }
                g.pop()
            }
        }
    }
    /// В виде PlayStation 3 страницы из строк выезжают справа
    fn drawer3(&self, s: Sheet) -> bool {
        self.three() && !matches!(s, Sheet::ShellAsk | Sheet::StrictAsk | Sheet::Advice(_) | Sheet::Keep | Sheet::Search | Sheet::Library | Sheet::Shop | Sheet::Ware(_) | Sheet::Gallery(_) | Sheet::Stats | Sheet::Resume(_) | Sheet::Shot(_))
    }
    fn draw_row(&mut self, g: &mut G, q: Row, c: R, on: bool, flat: bool) {
        let p = self.pal();
        let rad = self.rd(26.);
        let ic = r(c.x + 16., c.cy() - 25., 50., 50.);
        if flat {
            if on {
                g.rect(c, rad, p.cell.a(1.6))
            } else if self.ink == 0 {
                g.rect(r(c.x + 16., c.y + c.h + 3., c.w - 32., 1.), 0., p.fg.a(0.09))
            }
        } else {
            g.rect(c, rad, if on { p.cell.a(2.1) } else { p.cell });
            g.rect(ic, self.rd(16.), p.fg.a(0.09));
        }
        match q.kind {
            Kind::Cup(4) => cup_left(g, ic.cx(), ic.cy(), 56., 0),
            Kind::Cup(n) => cup(g, ic.cx(), ic.cy(), 56., n),
            _ => g.glyph(q.icon, ic.cx(), ic.cy(), 22., p.fg),
        }
        let x = c.x + 86.;
        let right = c.x + c.w - 26.;
        let mut room = c.w - 86. - 40.;
        match &q.kind {
            Kind::Nav | Kind::Cup(_) => {
                if q.act != Act::None {
                    g.glyph('\u{E76C}', right - 6., c.cy(), 16., p.dim)
                }
                room -= 30.
            }
            Kind::Val(s) => {
                let arrows = matches!(q.act, Act::Pref(_) | Act::Prof(..) | Act::Side(_) | Act::Bind(..));
                let off = if arrows { 26. } else { 0. };
                if arrows {
                    g.glyph('\u{E76C}', right - 6., c.cy(), 14., p.dim)
                }
                let w = self.say(g, s, right - off, c.cy(), 21., 550, p.fg.a(0.85), 330., Al::R);
                if arrows {
                    g.glyph('\u{E76B}', right - off - w - 20., c.cy(), 14., p.dim)
                }
                room -= w + off + 40.
            }
            Kind::Switch(v) => {
                let k = self.switches.entry(q.title.clone()).or_insert(Spring::at(*v as u32 as f32));
                k.to = *v as u32 as f32;
                let k = k.v;
                let b = r(right - 70., c.cy() - 20., 70., 40.);
                g.rect(b, 20., p.fg.a(0.2).mix(if self.five() { C(0x2f7bff, 1.) } else { C(0x34c759, 1.) }, k.clamp(0., 1.)));
                let d = r(b.x + 3. + 30. * k, b.y + 3., 34., 34.);
                g.shadow(d.dy(2.), 17., 5., C(0, 0.35));
                g.rect(d, 17., WHITE);
                room -= 90.
            }
            Kind::Slide => {
                let v = self.level.v;
                let b = r(x, c.cy() + 14., right - x, 10.);
                g.rect(b, 5., p.fg.a(0.18));
                self.hit(b.grow(16.), Act::LevelAt(b.x as i32, b.w as i32));
                g.rect(r(b.x, b.y, b.w * v, b.h), 5., p.fg);
                g.shadow(r(b.x + b.w * v - 13., b.y - 6., 26., 24.), 13., 5., C(0, 0.35));
                g.dot(b.x + b.w * v, b.cy(), 12., WHITE);
                g.text(&format!("{:.0}%", v * 100.), right, c.y + 26., 20., 550, p.fg, 100., Al::R);
                g.text(&q.title, x, c.y + 26., 22., 600, p.fg, 300., Al::L);
                if on && matches!(self.ink, 0 | 3) {
                    self.focus(c, rad)
                }
                return;
            }
        }
        if q.sub.is_empty() {
            self.say(g, &q.title, x, c.cy(), 23., 600, p.fg, room, Al::L);
        } else {
            self.say(g, &q.title, x, c.cy() - 13., 23., 600, p.fg, room, Al::L);
            self.say(g, &q.sub, x, c.cy() + 17., 17.5, 450, p.dim, room, Al::L);
        }
        if on && matches!(self.ink, 0 | 3) {
            self.focus(c, rad)
        }
    }
    fn draw_search(&mut self, g: &mut G, a: f32, live: bool, sel: usize) {
        let p = self.pal();
        let own = self.style() == themed::Style::Own;
        let b = if own { r(150., 110., 1620., 800.) } else { r(if self.box360() { 102. } else { 70. }, 116., if self.box360() { 1716. } else { 1780. }, 800.) };
        if own {
            g.push(0.94 + 0.06 * a, W / 2., 500., 0., 0., a);
            self.window(g, b)
        } else {
            self.page_begin(g, a, if self.tune { "Поиск музыки" } else if self.seek { "Поиск в магазине Steam" } else { "Поиск" }, "")
        }
        let q = r(b.x + 40., b.y + 40., b.w - 80., 84.);
        let (rq, rk) = if own { (42., 22.) } else { (self.rd(60.), self.rd(26.)) };
        let ink = self.field(g, q, rq);
        g.glyph('\u{E721}', q.x + 46., q.cy(), 26., ink.a(0.62));
        let w = if self.query.is_empty() {
            self.say(g, if self.tune { "Песня, исполнитель, альбом или плейлист" } else if self.seek { "Игра в магазине Steam" } else { "Название игры или программы" }, q.x + 90., q.cy(), 28., 450, ink.a(0.6).a(0.7), 1200., Al::L);
            0.
        } else {
            let s = self.query.clone();
            self.say(g, &s, q.x + 90., q.cy(), 28., 600, ink, 1300., Al::L)
        };
        g.rect(r(q.x + 92. + w, q.y + 24., 3., 36.), 1.5, self.hue().mix(ink, 0.4));
        let (ks, gap) = (70., 10.);
        for (n, c) in self.keys().into_iter().enumerate() {
            let wide = if c == ' ' { ks * 4. + gap * 3. } else { ks };
            let k = r(b.x + 40. + (n % 10) as f32 * (ks + gap), b.y + 160. + (n / 10) as f32 * (ks + 12.), wide, ks);
            let on = live && !self.picking && n == self.ki;
            let ink = self.plate(g, k, rk, on, false);
            let s = if c == ' ' { "Пробел".to_string() } else { c.to_uppercase().to_string() };
            self.say(g, &s, k.cx(), k.cy(), if c == ' ' { 21. } else { 26. }, 550, ink, wide, Al::M);
            self.hit_as(k, Act::Key(n), k, rk.max(0.5));
            self.frame_on(on, k, rk)
        }
        let y = b.y + 160. + 5. * (ks + 12.);
        for (n, (s, act)) in [(if self.ru { "EN" } else { "РУ" }, Act::Lang), ("Стереть", Act::Erase)].into_iter().enumerate() {
            let k = r(b.x + 40. + (4 + n * 3) as f32 * (ks + gap), y, 3. * ks + 2. * gap, ks);
            let ink = self.plate(g, k, rk, false, false);
            self.say(g, s, k.cx(), k.cy(), 22., 600, ink, 160., Al::M);
            self.hit_as(k, act, k, rk.max(0.5))
        }
        let m = self.matches();
        if m.is_empty() {
            let none = match (self.tune, self.query.trim().is_empty(), self.spot.say.is_empty()) {
                (true, true, _) => "Начните вводить",
                (true, _, false) => &self.spot.say,
                (true, ..) if self.spot.query != self.query => "Ищу…",
                _ if self.seek && self.query.trim().is_empty() => "Начните вводить",
                _ if self.seek && !self.shop.say.is_empty() => &self.shop.say,
                _ if self.seek && self.shop.query != self.query => "Ищу…",
                _ => "Ничего не найдено",
            };
            self.say(g, none, b.x + 900., b.y + 200., 24., 450, p.dim, 600., Al::L);
        }
        for (n, i) in m.into_iter().take(7).enumerate() {
            let c = r(b.x + 880., b.y + 156. + n as f32 * 86., b.w - 920., 78.);
            let on = live && self.picking && n == sel;
            let ink = self.plate(g, c, rk, on, false);
            let (name, src) = if self.tune {
                g.glyph('\u{E8D6}', c.x + 41., c.cy(), 26., ink.a(0.62));
                (self.spot.found[i].name.clone(), self.spot.found[i].sub.clone())
            } else if self.seek {
                let x = self.shop.found[i].clone();
                self.thumb_of(g, &x, r(c.x + 10., c.cy() - 13., 69., 26.));
                let now = self.cost(&x);
                (x.name, if x.off > 0 { format!("−{}%  {now}", x.off) } else { now })
            } else {
                self.tile(g, i, r(c.x + 14., c.y + 12., 54., 54.));
                (self.lib[i].name.clone(), if self.lib[i].absent { "Не установлена".into() } else { self.lib[i].source.clone() })
            };
            let w = self.say(g, &src, c.x + c.w - 24., c.cy(), 18., 450, ink.a(0.66), if self.tune { 290. } else { 200. }, Al::R);
            self.say(g, &name, c.x + 88., c.cy(), 23., 600, ink, c.w - 130. - w, Al::L);
            self.hit_as(c, Act::Pick(i), c, rk.max(0.5));
            self.frame_on(on, c, rk)
        }
        if live {
            self.draw_ring(g, 3 + self.stack.len() as u32)
        }
        g.pop()
    }
    fn draw_library(&mut self, g: &mut G, a: f32, live: bool, sel: usize) {
        if self.style() != themed::Style::Own {
            return self.library_page(g, a, live, sel);
        }
        let p = self.pal();
        let b = r(96., 60., 1728., 890.);
        g.push(0.94 + 0.06 * a, W / 2., 500., 0., 0., a);
        self.window(g, b);
        g.text(TABS[self.tab], b.x + 48., b.y + 58., 36., 650, p.fg, 300., Al::L);
        let names = self.shelves();
        let all = names.len() as i32;
        let v = self.swipe.v;
        let (low, part) = (v.floor() as i32, v - v.floor());
        if all > 1 {
            let mut x = b.x + 210.;
            let pills: Vec<R> = names
                .iter()
                .map(|s| {
                    let w = g.width(s, 20., 600) + 40.;
                    x += w + 10.;
                    r(x - w - 10., b.y + 34., w, 48.)
                })
                .collect();
            for q in &pills {
                g.rect(*q, 24., p.cell.a(1.2))
            }
            // светлая плашка едет между названиями вместе с лентой
            let (m, n) = (pills[low.rem_euclid(all) as usize], pills[(low + 1).rem_euclid(all) as usize]);
            if n.x > m.x {
                g.rect(r(mix(m.x, n.x, part), m.y, mix(m.w, n.w, part), m.h), 24., p.fg.a(0.94))
            } else {
                g.rect(m, 24., p.fg.a(0.94 * (1. - part)));
                g.rect(n, 24., p.fg.a(0.94 * part))
            }
            for (n, (s, q)) in names.iter().zip(pills).enumerate() {
                let far = (v - n as f32).rem_euclid(all as f32);
                let on = (1. - far.min(all as f32 - far)).clamp(0., 1.);
                g.text(s, q.cx(), q.cy(), 20., 600, p.fg.mix(if p.light { WHITE } else { C(0x0d1119, 1.) }, on), q.w, Al::M);
                if live {
                    self.hit(q, Act::ShelfAt(n))
                }
            }
        }
        let sort = ["сначала недавние", "по времени в игре", "по названию"][self.p.sort.min(2)];
        let at = if self.lids.is_empty() { 0 } else { sel + 1 };
        g.text(&format!("{sort}   ·   {at} / {}", self.lids.len()), b.x + b.w - 48., b.y + 58., 20., 500, p.dim, 420., Al::R);
        let (cw, ch) = (232., 238.);
        let view = b.h - 130.;
        if live {
            let rows = self.lids.len().div_ceil(7);
            self.lscroll.to = ((sel / 7) as f32 * ch - (view - ch) / 2.).clamp(0., (rows as f32 * ch - view).max(0.));
        }
        g.clip(r(b.x, b.y + 104., b.w, view + 12.));
        self.view = Some(r(b.x, b.y + 104., b.w, view + 12.));
        let racks = std::mem::take(&mut self.racks);
        for n in [low, low + 1] {
            let off = n as f32 - v;
            if off.abs() > 0.985 || racks.is_empty() {
                continue;
            }
            let k = n.rem_euclid(all) as usize;
            let here = k == self.shelf;
            let sy = if here { self.lscroll.v } else { self.spots[k].1 };
            g.push(1., 0., 0., 0., 0., 1. - 0.75 * off.abs());
            if racks[k].is_empty() {
                let s = ["Здесь пока пусто", "Добавьте игру в эту папку: меню «⋯» игры, пункт «Папки»"][(1..4).contains(&k) as usize];
                g.text(s, b.x + 52. + off * 1760., b.y + 180., 24., 450, p.dim, 1500., Al::L);
            }
            for (n, i) in racks[k].iter().copied().enumerate() {
                let (col, row) = (n % 7, n / 7);
                let home = r(b.x + 52. + col as f32 * cw, b.y + 116. + row as f32 * ch - sy, cw, ch);
                if home.y > b.y + b.h || home.y + home.h < b.y + 90. {
                    continue;
                }
                // дальние плитки чуть отстают: лента тянется, а не сдвигается доской
                let lag = if off > 0. { col as f32 } else { 6. - col as f32 };
                let dx = off * (1760. + 70. * lag);
                if home.x + dx > b.x + b.w || home.x + dx + cw < b.x {
                    continue;
                }
                self.shelf_tile(g, i, home, dx, here && live, here && live && n == sel);
            }
            g.pop()
        }
        self.racks = racks;
        if live {
            self.draw_ring(g, 3 + self.stack.len() as u32)
        }
        g.unclip();
        self.view = None;
        g.pop()
    }
    /// Плитка библиотеки. Выбранная вырастает, и рост перетекает к соседней вместе с рамкой.
    fn shelf_tile(&mut self, g: &mut G, i: usize, home: R, dx: f32, live: bool, on: bool) {
        let p = self.pal();
        let base = r(home.cx() - 70., home.y + 14., 140., 140.);
        let near = if live && self.ring_layer == 3 + self.stack.len() as u32 {
            let (x, y) = (self.ring[0].v + self.ring[2].v / 2. - base.cx(), self.ring[1].v + self.ring[3].v / 2. - base.cy());
            (1. - (x * x + y * y).sqrt() / 200.).clamp(0., 1.)
        } else {
            on as u32 as f32
        };
        let near = near * near * (3. - 2. * near);
        let q = r(base.x + dx, base.y, base.w, base.h).grow(9. * near);
        if near > 0.02 && self.p.glow > 0 {
            let c = self.hue().mix(WHITE, 0.12);
            g.shadow(q, 46., 30. + 14. * self.p.glow as f32, c.a(near * 0.3 * self.p.glow as f32))
        }
        let (none, share) = (self.lib[i].absent, self.loading(i).map(|l| l.share()));
        g.push(1., 0., 0., 0., 0., if none { 0.5 + 0.4 * near } else { 1. });
        self.tile(g, i, q);
        g.pop();
        if let Some(v) = share {
            let t = r(q.x + 14., q.y + q.h - 22., q.w - 28., 8.);
            g.rect(t, 4., C(0x05070c, 0.8));
            g.rect(r(t.x, t.y, (t.w * v).max(8.), t.h), 4., C(0x4cd964, 1.))
        } else if none {
            g.dot(q.x + q.w - 22., q.y + q.h - 22., 17., C(0x0b0f19, 0.85));
            g.glyph('\u{E896}', q.x + q.w - 22., q.y + q.h - 22., 16., WHITE)
        }
        let s = self.lib[i].name.clone();
        g.text(&s, home.cx() + dx, home.y + 186. + 5. * near, 20. + near, if on { 650 } else { 500 }, p.dim.mix(p.fg, near), home.w - 24., Al::M);
        if live {
            self.hit_as(home, Act::Pick(i), q, 43.)
        }
        if on {
            self.focus(base.grow(9.), 47.)
        }
    }
    /// После включения: последний кадр и вопрос, продолжать ли
    fn draw_resume(&mut self, g: &mut G, i: usize, a: f32, live: bool, sel: usize) {
        let f = g.full();
        let s = self.style();
        if s == themed::Style::Own {
            g.rect(f, 0., C(0x05070c, 0.55 * a))
        } else {
            self.page_back(g, a)
        }
        g.push(0.94 + 0.06 * a, W / 2., H / 2., 0., 0., a);
        let b = r(W / 2. - 560., 110., 1120., 630.);
        let rad = self.rd(44.);
        g.shadow(b.dy(20.), rad, 60., C(0, 0.6));
        if s == themed::Style::Xbox {
            g.rect(b.grow(8.), 0., C(0xe9ebe9, 1.))
        }
        g.rect(b, rad, C(0x1a202c, 1.));
        if let Some((_, p)) = self.last.clone() {
            if let Some((t, k)) = self.pic("last", || Src::File(p, 1280)) {
                g.image(&t.b, b, rad, k)
            }
        }
        g.grad(b, rad, (0., b.y + 330.), (0., b.y + 630.), &[(0., C(0x05070c, 0.)), (1., C(0x05070c, 0.88))]);
        g.stroke(b.grow(-1.), rad, 2., WHITE.a(0.2));
        let e = self.lib[i].clone();
        self.say(g, "Продолжить игру?", b.x + 48., b.y + 512., 21., 550, WHITE.a(0.75), 900., Al::L);
        self.say(g, &e.name, b.x + 48., b.y + 566., 44., if s == themed::Style::Own { 700 } else { 500 }, if s == themed::Style::Two { ps2::GOLD } else { WHITE }, b.w - 96., Al::L);
        let y = b.y + b.h + 40.;
        self.choice(g, r(W / 2. - 330., y, 380., 76.), '\u{F5B0}', "Продолжить", true, live && sel == 0, Act::Launch(i));
        self.choice(g, r(W / 2. + 70., y, 260., 76.), '\u{E711}', "Не сейчас", false, live && sel == 1, Act::Back);
        if live {
            self.draw_ring(g, 3 + self.stack.len() as u32)
        }
        g.pop()
    }
    /// Картинки с компьютера плитками, чтобы выбирать геймпадом
    fn draw_gallery(&mut self, g: &mut G, a: f32, live: bool, sel: usize) {
        let p = self.pal();
        let b = r(96., 60., 1728., 890.);
        let s = self.style();
        self.page_begin(g, a, "Выберите картинку", "Изображения, загрузки и рабочий стол");
        let (cw, ch) = (326., 246.);
        let n = self.photos.len() + 1;
        let view = b.h - 130.;
        if live {
            self.lscroll.to = ((sel / COLS) as f32 * ch - (view - ch) / 2.).clamp(0., (n.div_ceil(COLS) as f32 * ch - view).max(0.));
        }
        let sy = self.lscroll.v;
        let rad = self.rd(22.);
        g.clip(r(b.x, b.y + 104., b.w, view + 12.));
        self.view = Some(r(b.x, b.y + 104., b.w, view + 12.));
        for k in 0..n {
            let c = r(b.x + 49. + (k % COLS) as f32 * cw, b.y + 116. + (k / COLS) as f32 * ch - sy, cw, ch);
            if c.y > b.y + b.h || c.y + c.h < b.y + 90. {
                continue;
            }
            let q = r(c.x + 14., c.y + 10., cw - 28., 168.);
            let on = live && k == sel;
            let ink = if s == themed::Style::Xbox {
                // бумажная карточка с подписью, как у обложек
                let k = r(q.x - 6., q.y - 6., q.w + 12., q.h + 54.);
                g.rect(k, 0., C(0xe9ebe9, 1.));
                if on {
                    g.stroke(k.grow(3.), 0., 6., C(0x4fb51f, 1.))
                }
                C(0x1b1e1f, 1.)
            } else {
                if on && s == themed::Style::Two {
                    g.radial(q.grow(60.), q.cx(), q.cy(), q.w * 0.66, &[(0., WHITE.a(0.4)), (1., WHITE.a(0.))])
                }
                if s == themed::Style::Two { if on { C(0x9fe2ff, 1.) } else { ps2::PALE } } else { p.fg }
            };
            g.rect(q, rad, if s == themed::Style::Xbox { C(0xb9bfbd, 1.) } else { p.cell.a(1.6) });
            let (name, act) = if k == 0 {
                g.glyph('\u{E838}', q.cx(), q.cy(), 52., ink);
                let Some((Sheet::Gallery(to), _)) = self.stack.last().copied() else {
                    continue;
                };
                ("Выбрать файл в Windows".to_string(), Act::Browse(to))
            } else {
                let f = self.photos[k - 1].clone();
                let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
                if let Some((t, k)) = self.pic(&thumb(&f), || Src::File(f, 420)) {
                    let s = unsafe { t.b.GetSize() };
                    // кубки и значки видны целиком, снимки заполняют плитку
                    if s.width < s.height * 1.25 {
                        g.contain(&t.b, q.grow(-8.), false, k);
                    } else {
                        g.image(&t.b, q, rad, k)
                    }
                }
                (name, Act::Take(k - 1))
            };
            if on && matches!(s, themed::Style::Two | themed::Style::Three) {
                g.stroke(q.grow(3.), rad, 3., if s == themed::Style::Two { ps2::BLUE } else { WHITE })
            } else {
                g.stroke(q.grow(-0.75), rad, 1.5, p.fg.a(0.16))
            }
            self.say(g, &name, q.cx(), c.y + 206., 18., if on { 600 } else { 450 }, ink.a(if on { 1. } else { 0.66 }), cw - 40., Al::M);
            if live {
                self.hit_as(c, act, q, rad)
            }
            self.frame_on(on, q, rad)
        }
        if live {
            self.draw_ring(g, 3 + self.stack.len() as u32)
        }
        g.unclip();
        self.view = None;
        g.pop()
    }
    /// Все достижения и итоги недели
    fn draw_stats(&mut self, g: &mut G, a: f32, live: bool, sel: usize) {
        if self.style() != themed::Style::Own {
            return self.stats_page(g, a, live, sel);
        }
        let p = self.pal();
        let b = r(96., 60., 1728., 890.);
        g.push(0.94 + 0.06 * a, W / 2., 500., 0., 0., a);
        self.window(g, b);
        g.text(["Достижения", "Достижения", "Достижения", "Итоги недели", "Итоги года"][self.stab.min(4)], b.x + 48., b.y + 58., 36., 650, p.fg, 600., Al::L);
        let mut pills = vec![];
        let mut x = b.x + b.w - 48.;
        for n in (0..STATS.len()).rev() {
            let w = g.width(STATS[n], 21., 600) + 48.;
            x -= w;
            pills.insert(0, r(x, b.y + 34., w, 48.));
            g.rect(pills[0], 24., p.cell.a(1.4));
            x -= 12.
        }
        let v = self.stabs.v.clamp(0., STATS.len() as f32 - 1.);
        let (m, n, k) = (pills[v.floor() as usize], pills[v.ceil() as usize], v.fract());
        g.rect(r(mix(m.x, n.x, k), m.y, mix(m.w, n.w, k), m.h), 24., p.fg);
        for n in 0..STATS.len() {
            let q = pills[n];
            let on = (1. - (v - n as f32).abs()).clamp(0., 1.);
            g.text(STATS[n], q.cx(), q.cy(), 21., 600, p.fg.mix(if p.light { WHITE } else { C(0x0d1119, 1.) }, on), q.w, Al::M);
            if live {
                self.hit(q, Act::StatTab(n))
            }
        }
        let Some(s) = self.sum.clone() else {
            g.text("Считаю достижения…", W / 2., 500., 26., 550, p.dim, 800., Al::M);
            return g.pop();
        };
        if self.stab == 4 {
            // та же картинка, что сохраняется в файл, только меньше
            let k = 0.68;
            let q = r(W / 2. - W * k / 2., b.y + 112., W * k, H * k);
            g.push(k, 0., 0., q.x, q.y, 1.);
            self.draw_year(g);
            g.pop();
            g.stroke(q.grow(1.), 0., 2., p.fg.a(0.25));
            if live {
                self.hit(q, Act::YearSave)
            }
            return g.pop();
        }
        let hue = if p.light { self.hue().mix(BLACK, 0.25) } else { self.hue().mix(WHITE, 0.45) };
        let h = r(b.x + 48., b.y + 108., b.w - 96., 150.);
        g.rect(h, self.rd(30.), p.cell);
        if self.stab < 3 {
            let (n, have, need) = stats::level(s.points);
            let (cx, cy) = (h.x + 90., h.cy());
            g.arc(cx, cy, 50., 8., 0., 1., p.fg.a(0.14));
            g.arc(cx, cy, 50., 8., 0., have as f32 / need as f32, hue);
            g.text(&n.to_string(), cx, cy, 34., 700, p.fg, 90., Al::M);
            g.text("Уровень Orbit", h.x + 170., cy - 16., 26., 650, p.fg, 400., Al::L);
            g.text(&format!("До следующего: {} из {need}", need - have), h.x + 170., cy + 20., 19., 450, p.dim, 400., Al::L);
            for (k, n) in s.cups.iter().enumerate().rev() {
                let x = h.x + h.w - 200. - (3 - k) as f32 * 230.;
                cup(g, x, cy, 84., k);
                g.text(&n.to_string(), x + 60., cy - 12., 32., 650, p.fg, 120., Al::L);
                g.text(["Бронза", "Серебро", "Золото", "Платина"][k], x + 60., cy + 22., 17., 500, p.dim, 120., Al::L);
            }
        } else {
            let today = day(now());
            let w = self.log.week(today);
            let top = w.days.iter().copied().max().unwrap_or(0).max(60) as f32;
            for (k, m) in w.days.iter().enumerate() {
                let x = h.x + 36. + k as f32 * 112.;
                let seen = k as i64 >= 7 - w.full;
                let q = 78. * *m as f32 / top;
                g.rect(r(x, h.y + 114. - 3., 88., 3.), 1.5, p.fg.a(if seen { 0.16 } else { 0.07 }));
                if *m > 0 {
                    g.rect(r(x, h.y + 114. - q.max(6.), 88., q.max(6.)), 6., if k == 6 { hue } else { hue.a(0.6) });
                    g.text(&if *m < 60 { format!("{m} мин") } else { format!("{}:{:02} ч", m / 60, m % 60) }, x + 44., h.y + 114. - q.max(6.) - 14., 16., 600, p.fg, 110., Al::M);
                }
                let name = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"][(today - 6 + k as i64 + 3).rem_euclid(7) as usize];
                g.text(name, x + 44., h.y + 132., 16., 500, if seen { p.dim } else { p.dim.a(0.5) }, 88., Al::M);
            }
            let x = h.x + 860.;
            let all: i64 = w.days.iter().sum();
            g.text(&span(all), x, h.y + 44., 36., 700, p.fg, 420., Al::L);
            g.text("Сыграно за неделю", x, h.y + 80., 19., 450, p.dim, 420., Al::L);
            g.text(&s.week.len().to_string(), x + 440., h.y + 44., 36., 700, p.fg, 200., Al::L);
            g.text("Новых достижений", x + 440., h.y + 80., 19., 450, p.dim, 300., Al::L);
            let mut more = vec![];
            if w.full < 7 {
                more.push(format!("Orbit ведёт счёт с {}", date_of(self.log.since)))
            }
            if s.fortnight > 0 {
                more.push(format!("Steam за две недели: {}", span(s.fortnight)))
            }
            g.text(&more.join("   ·   "), x, h.y + 118., 17., 450, p.dim, 740., Al::L);
        }
        let cells = self.cells_of();
        if cells.is_empty() {
            let s = match self.stab {
                0 | 1 => "Здесь появятся достижения из Steam",
                2 => "Почти готовых достижений пока нет",
                _ => "За эту неделю пока нет записей",
            };
            g.text(s, W / 2., b.y + 540., 24., 500, p.dim, 900., Al::M);
        }
        let top = b.y + 280.;
        let view = b.h - 280. - 24.;
        let (cw, ch) = (816., 112.);
        let max = (cells.len().div_ceil(2) as f32 * ch - view).max(0.);
        if live {
            self.lscroll.to = ((sel / 2) as f32 * ch - (view - ch) / 2.).clamp(0., max);
        }
        let sy = self.lscroll.v;
        let rad = self.rd(24.);
        g.clip(r(b.x, top - 8., b.w, view + 16.));
        self.view = Some(r(b.x, top - 8., b.w, view + 16.));
        for (n, x) in cells.into_iter().enumerate() {
            let c = r(b.x + 48. + (n % 2) as f32 * (cw + 0.), top + (n / 2) as f32 * ch - sy, cw - if n % 2 == 0 { 8. } else { 0. }, ch - 12.);
            let c = if n % 2 == 1 { r(c.x + 8., c.y, c.w - 8., c.h) } else { c };
            if c.y > b.y + b.h || c.y + c.h < top - 20. {
                continue;
            }
            let on = live && n == sel;
            g.rect(c, rad, if on { p.cell.a(2.1) } else { p.cell });
            let q = r(c.x + 16., c.cy() - 36., 72., 72.);
            let x0 = c.x + 108.;
            let right = c.x + c.w - 24.;
            match x {
                Cell::Game(x) => {
                    self.face(g, x.app, &x.name, q);
                    let full = x.done == x.all;
                    if full {
                        cup(g, right - 28., c.cy(), 60., 3)
                    }
                    let end = if full { right - 80. } else { right };
                    g.text(&x.name, x0, c.y + 30., 22., 600, p.fg, end - x0 - 120., Al::L);
                    g.text(&format!("{} из {}", x.done, x.all), end, c.y + 30., 19., 550, p.dim, 120., Al::R);
                    let l = r(x0, c.y + 64., end - x0, 8.);
                    g.rect(l, 4., p.fg.a(0.14));
                    g.rect(r(l.x, l.y, (l.w * x.done as f32 / x.all.max(1) as f32).max(8.), l.h), 4., hue);
                }
                Cell::Ach(x) => {
                    self.badge(g, x.app, &x.a, q, self.rd(18.));
                    let show = x.a.done || !x.a.hidden;
                    g.text(if show { &x.a.name } else { "Скрытое достижение" }, x0, c.y + 28., 21., 600, p.fg, right - x0 - 80., Al::L);
                    g.text(&x.game, x0, c.y + 55., 17., 500, p.dim, right - x0 - 80., Al::L);
                    let mut s = vec![];
                    if x.a.max > 0 && !x.a.done {
                        s.push(format!("{} из {}", x.a.cur, x.a.max))
                    }
                    if let Some(v) = x.a.rarity {
                        s.push(if v < 1. { format!("есть у {v:.1}% игроков") } else { format!("есть у {v:.0}% игроков") })
                    }
                    if x.a.done && x.a.time > 0 {
                        s.push(date(x.a.time))
                    }
                    g.text(&s.join("  ·  "), x0, c.y + 79., 16., 450, p.dim, right - x0 - 80., Al::L);
                    if x.a.done {
                        cup(g, right - 28., c.cy(), 56., x.a.tier())
                    } else {
                        cup_left(g, right - 28., c.cy(), 56., x.a.tier())
                    }
                }
                Cell::Play(name, m, i) => {
                    match i {
                        Some(i) => self.tile(g, i, q),
                        None => self.face(g, 0, &name, q),
                    }
                    g.text(&name, x0, c.cy() - 13., 22., 600, p.fg, right - x0, Al::L);
                    g.text(&span(m), x0, c.cy() + 17., 19., 500, p.dim, right - x0, Al::L);
                }
            }
            if live {
                self.hit_as(c, Act::Stat(n), c, rad)
            }
            if on {
                self.focus(c, rad)
            }
        }
        if live {
            self.draw_ring(g, 3 + self.stack.len() as u32)
        }
        g.unclip();
        self.view = None;
        g.pop()
    }
    /// Значок игры, а для неустановленной первая буква названия
    fn face(&mut self, g: &mut G, app: u32, name: &str, q: R) {
        if let Some(i) = self.lib.iter().position(|e| app > 0 && e.app == app) {
            return self.tile(g, i, q);
        }
        let p = self.pal();
        g.rect(q, self.rd(22.), p.fg.a(0.12));
        let s: String = name.chars().take(1).collect::<String>().to_uppercase();
        g.text(&s, q.cx(), q.cy(), 32., 650, p.fg.a(0.8), q.w, Al::M);
    }
    fn draw_note(&mut self, g: &mut G) {
        let t = self.t - self.note.1;
        if self.note.0.is_empty() || t > 3.2 {
            return;
        }
        let p = self.pal();
        let a = ease(t / 0.3) * (1. - ease((t - 2.8) / 0.35));
        let s = self.note.0.clone();
        let w = g.width(&s, 22., 600).min(1200.) + 72.;
        let b = r(W / 2. - w / 2., 120. - 30. * (1. - a), w, 62.);
        let (rad, back, ink): (f32, C, C) = match self.style() {
            themed::Style::Xbox => (0., C(0x107c10, 0.98), WHITE),
            themed::Style::Two => (3., C(0x0b0918, 0.96), ps2::PALE),
            themed::Style::Three => (5., C(0x0b1626, 0.97), WHITE),
            themed::Style::Deck => (6., if p.light { WHITE } else { C(0x3a3b40, 1.) }, p.fg),
            themed::Style::Five => (18., C(0x1e2531, 0.98), p.fg),
            _ => (31., if p.light { WHITE } else { C(0x1e2531, 0.98) }, p.fg),
        };
        g.push(1., 0., 0., 0., 0., a);
        g.shadow(b.dy(8.), rad.max(2.), 20., C(0, 0.4));
        g.rect(b, rad, back);
        self.say(g, &s, b.cx(), b.cy(), 22., 600, ink, 1200., Al::M);
        g.pop()
    }
    fn draw_launch(&mut self, g: &mut G, i: usize, t: f32) {
        let k = if self.sent { 1. } else { ease(t / 0.55) };
        self.launch_back(g, k);
        let (s, ink) = (self.style(), if self.style() == themed::Style::Deck { self.pal().fg } else { WHITE });
        g.push(0.9 + 0.1 * k, W / 2., H / 2., 0., 0., k);
        let name = self.lib[i].name.clone();
        if let Some(t) = self.pics.get(&format!("l{i}")).cloned() {
            g.contain(&t.b, r(W / 2. - 420., H / 2. - 260., 840., 330.), false, 1.);
        } else if self.lib[i].art.as_os_str().is_empty() {
            self.tile(g, i, r(W / 2. - 110., H / 2. - 170., 220., 220.))
        } else if let Some((b, a)) = self.art(i) {
            let q = r(W / 2. - 150., H / 2. - 330., 300., 450.);
            let rad = self.rd(30.);
            g.shadow(q, rad.max(4.), if s == themed::Style::Own { 90. } else { 40. }, if s == themed::Style::Own { C(b.hue, 0.5) } else { BLACK.a(0.6) });
            if s == themed::Style::Xbox {
                g.rect(q.grow(7.), 0., C(0xe9ebe9, 1.))
            }
            g.image(&b.b, q, rad, a)
        }
        self.say(g, &name, W / 2., H / 2. + 180., 34., if s == themed::Style::Own { 650 } else { 500 }, if s == themed::Style::Two { ps2::GOLD } else { ink }, 1400., Al::M);
        self.launch_wait(g, W / 2., H / 2. + 268.);
        self.say(g, self.wait, W / 2., H / 2. + 334., 22., 500, ink.a(0.75), 1200., Al::M);
        g.pop();
        if self.sent && t > 4. {
            let y = 1022.;
            let w = g.width("Вернуться в меню", 20., 500);
            let x = W / 2. - w / 2. - 24.;
            let q = x + self.key(g, "B", x, y);
            g.text("Вернуться в меню", q + 12., y, 20., 500, ink.a(0.8), 400., Al::L);
            self.hit(r(x - 20., y - 30., w + 100., 60.), Act::Back)
        }
        if !self.sent && t > 0.75 {
            // команда уходит один раз, отсчёт начинается заново
            self.sent = true;
            self.launch = Some((i, self.t));
            self.cmds.push(Cmd::Launch(i))
        }
    }

    // ---------- подсказки ----------
    /// Чем управляют и какие значки выбраны
    pub fn caps(&self) -> caps::Look {
        let ps = match self.p.controller {
            1 => true,
            2 => false,
            _ => self.ps,
        };
        caps::Look { pads: self.p.pads, keys: self.p.keys, ps, pad: self.pad || self.p.controller != 0 }
    }
    fn key(&mut self, g: &mut G, k: &str, x: f32, y: f32) -> f32 {
        caps::key(g, self.caps(), k, x, y, self.pal().light)
    }
    fn footer(&mut self, g: &mut G, a: f32) {
        let p = self.pal();
        let y = 1022.;
        let back = (vec!["B"], "Назад");
        let hints: Vec<(Vec<&str>, &str)> = match self.stack.last().map(|s| s.0) {
            Some(Sheet::Quick) if !self.box360() => return,
            None if (self.three() || self.old()) && self.game.is_none() => return,
            Some(_) if self.box360() && self.stack.last().is_some_and(|s| s.0 == Sheet::Quick) => vec![(vec!["A"], "Выбрать"), back],
            Some(Sheet::Search) if self.pad => vec![(vec!["A"], "Ввод"), (vec!["X"], "Стереть"), (vec!["Y"], "Язык"), (vec!["RB"], "К результатам"), back],
            Some(Sheet::Search) => vec![(vec!["A"], "Открыть"), back],
            Some(Sheet::Shot(n)) if self.mine(n) => vec![(vec!["X"], "Удалить"), back],
            Some(Sheet::Shot(_)) => vec![back],
            Some(Sheet::Library) => {
                let mut v = vec![(vec!["A"], "Открыть"), (vec!["Y"], "Меню"), (vec!["X"], "Порядок"), (vec!["LB", "RB"], "Листать")];
                if self.shelves().len() > 1 {
                    v.push((vec!["LT", "RT"], "Папки"))
                }
                v.push(back);
                v
            }
            Some(Sheet::Stats) => vec![(vec!["A"], if self.stab == 4 { "Сохранить картинку" } else { "Открыть игру" }), (vec!["LB", "RB"], "Разделы"), back],
            Some(Sheet::Shop) => vec![(vec!["A"], "Открыть"), (vec!["Y"], "Поиск"), (vec!["X"], "Epic Games"), (vec!["LB", "RB"], "Разделы"), back],
            Some(Sheet::Ware(_)) => vec![(vec!["A"], "Выбрать"), (vec!["LB", "RB"], "Снимки"), back],
            Some(Sheet::Gallery(_)) => vec![(vec!["A"], "Выбрать"), (vec!["LB", "RB"], "Листать"), back],
            Some(_) => vec![(vec!["A"], "Выбрать"), back],
            None if self.closing.is_some() && a >= 1. && self.sheet.to > 0. => return,
            None if self.game.is_some() => vec![(vec!["A"], "Выбрать"), (vec!["LB", "RB"], "Фильтр"), (vec!["Y"], "В избранное"), back],
            None => vec![
                (vec!["A"], "Выбрать"),
                (vec!["LB", "RB"], "Разделы"),
                (vec!["Y"], "В избранное"),
                (vec!["X"], "Рабочий стол"),
                (vec!["menu"], "Поиск"),
                (vec!["view"], "Быстрые настройки"),
            ],
        };
        g.push(1., 0., 0., 0., 0., a);
        caps::line(g, self.caps(), &hints, (if self.stack.last().is_some_and(|s| self.drawer3(s.0)) { W - 400. } else { W / 2. }, y), Al::M, 1., p.fg.a(0.88), p.light);
        g.pop()
    }
    // ---------- сцены для проверки ----------
    pub fn scene(&mut self, name: &str) {
        self.stack.clear();
        self.closing = None;
        self.game = None;
        self.page.to = 0.;
        self.started();
        self.p.theme = 0;
        self.p.layout = 0;
        self.zone = Zone::Rail;
        self.note.0.clear();
        self.filter_tab(0);
        let best = self.lib.iter().position(|e| e.app == 488790).unwrap_or(0);
        // own-…: та же сцена со своим фоном
        self.p.own = name.starts_with("own-");
        if let Some(n) = name.strip_prefix("own-") {
            self.scene(n);
            self.p.own = true;
            return;
        }
        if let Some(n) = name.strip_prefix("x360") {
            self.p.layout = 4;
            self.cross_sync();
            self.m.ds.set(0.);
            let page = match n { "-me" => 1, "-games" => 2, "-apps" => 3, "-music" => 4, "-set" => 5, _ => 0 };
            self.metro_page(page);
            self.m.ps.set(page as f32);
            self.m.at[page] = 0;
            if n == "-music" {
                self.music.track = Some(crate::media::Track { title: "Ночной поезд".into(), artist: "Орбита".into(), app: "Spotify".into(), playing: true })
            }
            match n {
                "-me" => {
                    if let Some(s) = self.sum_rx.take().and_then(|r| r.recv().ok()) {
                        self.sum = Some(Rc::new(s))
                    }
                }
                "-deck" => {
                    self.metro_deck(Some(0));
                    self.m.ds.set(1.);
                    self.pos = 1
                }
                "-look" => self.open(Sheet::Look),
                "-quick" => self.open(Sheet::Quick),
                "-lib" => self.open(Sheet::Library),
                "-more" => self.open(Sheet::More(self.cur().unwrap_or(0))),
                "-game" => self.act(Act::Game(self.cur().unwrap_or(0)), 1),
                _ => {}
            }
            return;
        }
        if let Some(n) = name.strip_prefix("ps2") {
            self.p.layout = 5;
            self.cross_sync();
            self.w.at[ps2::CARDS] = (n == "-apps") as usize;
            let stage = match n { "-cards" => ps2::CARDS, "-icons" | "-apps" | "-more" | "-game" => ps2::ICONS, "-save" => ps2::SAVE, "-set" | "-look" | "-quick" => ps2::SETUP, "-about" => ps2::ABOUT, _ => ps2::ROOT };
            self.two_go(stage);
            self.w.turn.set(self.w.at[ps2::SETUP] as f32);
            if n == "-about" {
                self.rig = advice::Rig::read()
            }
            match n {
                "-look" => self.open(Sheet::Look),
                "-quick" => self.open(Sheet::Quick),
                "-more" => self.open(Sheet::More(self.cur().unwrap_or(0))),
                "-game" => self.act(Act::Game(self.cur().unwrap_or(0)), 1),
                _ => {}
            }
            return;
        }
        if let Some(n) = name.strip_prefix("ps3") {
            self.p.layout = 3;
            self.cross_sync();
            let cat = match n { "-set" => 1, "-music" => 2, "-apps" => 5, "-cups" => 7, "-power" => 0, _ => xmb::GAMES };
            self.cross_cat(cat);
            self.x.cs.set(cat as f32);
            self.cross_to(1);
            if n == "-music" {
                self.music.track = Some(crate::media::Track { title: "Ночной поезд".into(), artist: "Орбита".into(), app: "Spotify".into(), playing: true });
                self.cross_to(0)
            }
            match n {
                "-more" => self.open(Sheet::More(self.cur().unwrap_or(0))),
                "-quick" => self.open(Sheet::Quick),
                "-lib" => self.open(Sheet::Library),
                "-game" => self.act(Act::Game(self.cur().unwrap_or(0)), 1),
                "-toasts" => self.open(Sheet::Toasts),
                _ => {}
            }
            return;
        }
        // t:вид:страница — одна и та же страница в разных видах
        if let Some((n, page)) = name.strip_prefix("t:").and_then(|x| x.split_once(':')) {
            self.scene("home");
            self.p.layout = n.parse().unwrap_or(0);
            if self.p.layout > 2 {
                self.cross_sync()
            }
            match page {
                "stats" | "rare" | "week" | "year" => {
                    if let Some(s) = self.sum_rx.take().and_then(|r| r.recv().ok()) {
                        self.sum = Some(Rc::new(s))
                    }
                    self.open(Sheet::Stats);
                    if let Some(s) = self.sum_rx.take().and_then(|r| r.recv().ok()) {
                        self.sum = Some(Rc::new(s))
                    }
                    self.stab = match page { "rare" => 1, "week" => 3, "year" => 4, _ => 0 };
                    self.stabs.set(self.stab as f32);
                    self.top_sel(1)
                }
                "lib" => {
                    self.open(Sheet::Library);
                    self.top_sel(2)
                }
                "game" | "list" | "shots" => {
                    self.act(Act::Game(best), 1);
                    (self.gz, self.filter, self.sel) = match page { "list" => (2, 0, 4), "shots" => (2, 3, 1), _ => (0, 0, 0) }
                }
                "sys" => self.open(Sheet::System),
                "emus" => self.open(Sheet::Emus),
                "quick" => self.open(Sheet::Quick),
                "more" => self.open(Sheet::More(best)),
                "ask" => self.open(Sheet::ShellAsk),
                "search" => self.open(Sheet::Search),
                "gallery" => self.open(Sheet::Gallery(Pick::Wall)),
                "loads" | "put" | "get" | "blank" | "admin" | "shop" | "ware" | "epic" => self.sample(page, best),
                // остальные страницы открываются так же, как в обычной сцене
                _ => {
                    let n = self.p.layout;
                    self.scene(page);
                    self.p.layout = n;
                    if n > 2 {
                        self.cross_sync()
                    }
                }
            }
            return;
        }
        match name {
            "toasts" => self.open(Sheet::Toasts),
            "motes-1" | "motes-2" | "motes-3" | "motes-4" => self.p.dust = name[6..].parse().unwrap(),
            "sides" => self.open(Sheet::Sides),
            "disk" | "drop" => {
                let l = self.lib.iter().filter(|e| e.game && !e.absent).map(|e| (e.id.clone(), e.app, e.dir.clone())).collect();
                self.room = Some(crate::disk::measure(l));
                self.open(if name == "disk" { Sheet::Disk } else { Sheet::Drop(best) })
            }
            "binds" | "profile-keys" => {
                let id = self.lib[best].id.clone();
                self.p.profiles.entry(id).or_default().mouse = 2;
                self.open(if name == "binds" { Sheet::Binds(best) } else { Sheet::Profile(best) })
            }
            "update" => {
                self.open(Sheet::Update);
                self.vers = (Some("1.9.0".into()), Some("1.7.0".into()))
            }
            "home" => self.go(1.min(self.ids.len().saturating_sub(1))),
            "panel" => {
                self.zone = Zone::Panel;
                self.pi = 1
            }
            "apps" => {
                self.filter_tab(1);
                self.go(2.min(self.ids.len().saturating_sub(1)))
            }
            "dock" => {
                self.zone = Zone::Dock;
                self.di = 4
            }
            "console" => {
                self.p.layout = 1;
                self.go(2.min(self.ids.len().saturating_sub(1)))
            }
            "left" => {
                self.act(Act::Game(best), 1);
                (self.gz, self.filter, self.sel) = (2, 2, 0)
            }
            "light" => self.p.theme = 1,
            "look" => self.open(Sheet::Look),
            "cups-sheet" => self.open(Sheet::Cups),
            "backdrop" => self.open(Sheet::Backdrop),
            "keys" | "keys-kb" | "keys-xbox" => {
                self.p.controller = 2 * (name == "keys-xbox") as usize;
                self.open(Sheet::Keys)
            }
            "output" => self.open(Sheet::Output),
            "extra" => self.open(Sheet::Extra),
            "loads" | "put" | "get" | "admin" | "shop" | "ware" | "epic" => self.sample(name, best),
            "spotify" => self.open(Sheet::Spotify),
            "music" | "tunes" => {
                let c = |a: &str, b: &str| crate::spotify::Card { name: a.into(), sub: b.into(), ..Default::default() };
                self.spot = crate::spotify::State { linked: true, lists: vec![c("Для дороги", "Плейлист  ·  Орбита"), c("Тихий вечер", "Плейлист  ·  Орбита"), c("Гонки", "Плейлист  ·  Орбита")], ..Default::default() };
                self.music.track = Some(crate::media::Track { title: "Ночной поезд".into(), artist: "Орбита".into(), app: "Spotify".into(), playing: true });
                if name == "music" {
                    self.open(Sheet::Music)
                } else {
                    self.act(Act::Tunes, 1);
                    self.query = "поезд".into();
                    self.spot.query = self.query.clone();
                    self.spot.found = vec![c("Ночной поезд", "Песня  ·  Орбита"), c("Поезд на север, который никогда не приходит вовремя", "Песня  ·  Очень Длинное Имя"), c("Поезда", "Альбом  ·  Орбита")]
                }
            }
            "shelves" => self.open(Sheet::Shelves(best)),
            "advice" | "advice-fast" => {
                self.rig = advice::Rig { gpu: "NVIDIA GeForce RTX 4070 Ti".into(), cpu: "Intel(R) Core(TM) i7-14700KF".into(), vram: 12, w: 1920, h: 1080, hz: 144 };
                self.p.want = if name == "advice" { (60, 5) } else { (144, 3) };
                let f = advice::Facts {
                    store: true,
                    wiki: true,
                    rec_gpu: "GeForce RTX 2060 SUPER".into(),
                    rec_cpu: "Core i7-12700".into(),
                    upscale: vec!["DLSS".into(), "FSR".into(), "XeSS".into()],
                    framegen: true,
                    rays: true,
                    fast: Some(true),
                    ..Default::default()
                };
                self.tips.insert(self.lib[best].id.clone(), Some(Ok(f)));
                self.open(Sheet::Advice(best))
            }
            "resume" => {
                let p = self.lib[best].hero.clone();
                self.last = Some((best, p));
                self.open(Sheet::Resume(best))
            }
            "launching" => {
                self.go(self.ids.iter().position(|i| *i == best).unwrap_or(0));
                (self.sent, self.wait) = (true, "Ждём Steam…");
                self.launch = Some((best, self.t - 5.))
            }
            "absent" | "absent-game" => {
                if !self.lib.iter().any(|e| e.absent) {
                    self.add_absent(absent())
                }
                if let Some(i) = self.lib.iter().position(|e| e.absent) {
                    self.loads = vec![Loading { app: self.lib[i + 2].app, got: 45, all: 100, ..Default::default() }];
                    if name == "absent" {
                        self.open(Sheet::Library);
                        self.shelf = 4;
                        self.swipe.set(4.);
                        self.fill()
                    } else {
                        self.act(Act::Game(i + 2), 1)
                    }
                }
            }
            "keep" => self.ask_keep(),
            "profile" => self.open(Sheet::Profile(best)),
            "game-apps" => {
                self.apps = background();
                self.open(Sheet::GameApps(best))
            }
            "stats" | "stats-rare" | "stats-near" | "stats-week" | "stats-year" => {
                self.open(Sheet::Stats);
                self.stab = ["stats", "stats-rare", "stats-near", "stats-week", "stats-year"].iter().position(|n| *n == name).unwrap_or(0);
                if let Some(s) = self.sum_rx.take().and_then(|r| r.recv().ok()) {
                    self.sum = Some(Rc::new(s))
                }
                if self.stab == 3 {
                    let t = day(now());
                    self.log = Default::default();
                    for (d, n, m) in [(6, 1, 95), (4, 0, 140), (3, 1, 30), (1, 2, 210), (1, 0, 45), (0, 0, 80)] {
                        let e = &self.lib[self.ids[n]];
                        self.log.add(t - d, &stats::key(e), &e.name, m)
                    }
                }
            }
            "gallery" => {
                self.open(Sheet::Gallery(Pick::Wall));
                self.top_sel(2)
            }
            "light-system" => {
                self.p.theme = 1;
                self.open(Sheet::System)
            }
            "game" | "game-list" | "shots" | "flight" => {
                self.act(Act::Game(best), 1);
                if name == "game-list" {
                    (self.gz, self.sel) = (2, 7)
                }
                if name == "shots" {
                    if let Some(i) = (0..self.lib.len()).find(|i| self.lib[*i].app > 0 && !self.info_of(*i).shots.is_empty()) {
                        self.act(Act::Game(i), 1);
                        (self.gz, self.filter) = (1, 3)
                    }
                }
            }
            "quick" => self.open(Sheet::Quick),
            "system" => self.open(Sheet::System),
            "startup" => {
                self.boot = boot::list();
                self.open(Sheet::Startup)
            }
            "background" => {
                self.apps = background();
                self.open(Sheet::Apps)
            }
            "shell" => self.open(Sheet::ShellAsk),
            "running" | "task" => {
                self.mock();
                self.open(Sheet::Running);
                if name == "task" {
                    self.open(Sheet::Task(1))
                }
            }
            "strict" | "strict-ask" => {
                self.svc = services::items(&mut services::Real);
                self.open(if name == "strict" { Sheet::Strict } else { Sheet::StrictAsk })
            }
            "search" => {
                self.open(Sheet::Search);
                self.query = "mi".into()
            }
            // search-5-en: поиск в виде PlayStation 2 с английскими буквами
            n if n.starts_with("search-") => {
                self.p.layout = n.bytes().find(u8::is_ascii_digit).map_or(0, |c| (c - b'0') as usize);
                self.cross_sync();
                self.open(Sheet::Search);
                self.ru = !n.ends_with("en");
                self.query = "mi".into()
            }
            "library" => {
                self.filter_tab(1);
                self.open(Sheet::Library)
            }
            n if n.starts_with("ps-") => {
                if n == "ps-run" {
                    self.mock()
                }
                self.p.layout = 2;
                self.go(1.min(self.ids.len().saturating_sub(1)));
                if let Some(i) = self.cur() {
                    self.info_of(i);
                }
                match n {
                    "ps-play" => self.zone = Zone::Panel,
                    "ps-cards" => {
                        if let Some(k) = (0..self.ids.len()).find(|k| !self.info_of(self.ids[*k]).shots.is_empty()) {
                            self.go(k)
                        }
                        (self.zone, self.pi) = (Zone::Panel, 2)
                    }
                    "ps-center" => (self.zone, self.di) = (Zone::Dock, 1),
                    "ps-apps" => {
                        self.filter_tab(1);
                        self.go(2)
                    }
                    "ps-end" => self.go(self.ids.len()),
                    "ps-game" => self.act(Act::Game(best), 1),
                    "ps-system" => self.open(Sheet::System),
                    "ps-stats" => {
                        self.scene("stats");
                        self.p.layout = 2
                    }
                    "ps-output" => self.open(Sheet::Output),
                    "ps-advice" | "ps-absent" | "ps-resume" | "ps-launching" => {
                        self.scene(&n[3..]);
                        self.p.layout = 2;
                        return;
                    }
                    "ps-quick" => self.open(Sheet::Quick),
                    "ps-library" => {
                        self.filter_tab(1);
                        self.open(Sheet::Library)
                    }
                    "ps-strict" | "ps-ask" => {
                        self.svc = services::items(&mut services::Real);
                        self.open(if n == "ps-ask" { Sheet::StrictAsk } else { Sheet::Strict })
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        self.cmds.clear();
        self.ring[2].set(0.);
    }
    /// Доводит анимации до конца (для снимков)
    pub fn settle(&mut self) {
        for s in [&mut self.scroll, &mut self.page, &mut self.sheet, &mut self.gscroll, &mut self.lscroll, &mut self.thumb, &mut self.press, &mut self.level, &mut self.swipe, &mut self.stabs, &mut self.racked] {
            s.set(s.to)
        }
        for s in self.switches.values_mut().chain(self.ring.iter_mut()) {
            s.set(s.to)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// «Пробел» стоит в начале последнего ряда: справа от него «EN» или «РУ» и «Стереть»
    #[test]
    fn letters_leave_room_for_the_last_row() {
        for s in [EN, RU] {
            assert_eq!(s.chars().count(), 51);
            assert_eq!(s.chars().position(|c| c == ' '), Some(50));
        }
    }
    /// При листании правые карточки едут только в одну сторону, без рывка в конце
    #[test]
    fn rail_moves_without_jerks() {
        for layout in 0..3 {
            let lib: Vec<Entry> = (0..14).map(|i| Entry { name: format!("{i}"), id: format!("{i}"), game: true, ..Default::default() }).collect();
            let mut u = Ui::new(Prefs { layout, ..Default::default() }, vec![]);
            u.lib = lib;
            u.filter_tab(0);
            u.t = 5.;
            for step in [1, 1, 1, -1] {
                let to = (u.pos as i32 + step) as usize;
                u.go(to);
                let mut last: HashMap<usize, f32> = u.rail().into_iter().map(|c| (c.0, c.1.x)).collect();
                for _ in 0..150 {
                    u.t += 0.007;
                    u.scroll.step(0.007, 190., 0.86);
                    for (n, b, _) in u.rail() {
                        if let Some(x) = last.insert(n, b.x) {
                            // пружина может вернуться на пару точек, но не прыгнуть
                            assert!((b.x - x) * step as f32 <= 0.6, "вид {layout}, карточка {n}: {x} -> {}", b.x)
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn own_pictures() {
        let d = std::env::temp_dir().join(format!("orbit-pics-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.png"), d.join("b.JPG"));
        std::fs::write(&a, b"one").unwrap();
        std::fs::write(&b, b"two").unwrap();
        let box_ = d.join("box");
        // новая картинка заменяет прежнюю, даже если расширение другое
        keep(&a, &box_, "own").unwrap();
        let p = keep(&b, &box_, "own").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(&box_).unwrap().count(), 1);
        // повторный выбор того же файла его не портит
        assert_eq!(keep(&p, &box_, "own"), Some(p.clone()));
        assert_eq!(std::fs::read(&p).unwrap(), b"two");
        assert!(is_pic(&b) && !is_pic(&d.join("x.exe")) && !is_pic(&d));
        std::fs::remove_dir_all(d).unwrap()
    }
}
#[cfg(feature = "film")]
impl Ui {
    /// Съёмка ролика: вымышленные достижения вместо сведений Steam
    pub fn demo(&mut self, mut info: impl FnMut(usize, &Entry) -> Info) {
        self.steam = None;
        for i in 0..self.lib.len() {
            let v = info(i, &self.lib[i]);
            self.info.insert(self.ikey(i), Rc::new(v));
        }
        self.show = (0, 0., 0., false);
        self.t = 10.;
        self.moved = 0.;
        self.stirred = 1e6
    }
    pub fn demo_run(&mut self, v: Vec<Task>, music: crate::media::Track) {
        self.run = v;
        self.music.track = Some(music)
    }
}
