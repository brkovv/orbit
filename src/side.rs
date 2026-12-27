//! Второй экран: пока на главном мониторе Orbit или игра, на остальных — часы, достижения, показатели.
use crate::{catalog::{Entry, Prefs}, gfx::*, load::*, media, meter, multi::{self, Mon}, pad, stats::Item, steam::*, toast::cup, ui::{self, ps2, xmb}};
use std::{collections::{HashMap, HashSet, VecDeque}, rc::Rc, sync::Mutex, time::Instant};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Direct2D::ID2D1Bitmap1,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
};
pub mod guide;
pub const MODES: [&str; 8] = ["Не трогать", "Игра и достижения", "Часы", "Показатели ПК", "Музыка", "Картинка игры", "Чёрный экран", "Всё сразу"];
/// Режим, где всё на одном экране
pub const ALL: usize = 7;
/// Щелчки и колёсико на втором экране: окно, место, шаг колёсика (0 — щелчок)
static TAPS: Mutex<Vec<(isize, f32, f32, i32)>> = Mutex::new(vec![]);
static MOUSE: Mutex<(isize, f32, f32)> = Mutex::new((0, 0., 0.));
/// Что сделать по щелчку
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tap {
    /// 0 пауза или продолжить, 1 следующая, 2 предыдущая
    Music(usize),
    /// Громкость на шаг вверх или вниз
    Louder(i32),
}

/// Что показывать: собирается главным окном
#[derive(Clone, Default)]
pub struct Data {
    pub e: Option<Entry>,
    pub info: Rc<Info>,
    /// Сколько минут идёт игра; None — игра только выбрана в меню
    pub live: Option<u64>,
    pub music: media::Now,
    pub hue: u32,
    /// Вид меню и цвет волны: второй экран оформлен так же
    pub look: usize,
    pub wave: (u32, bool),
    pub now: meter::Now,
    pub fps: u32,
    /// Занятая память: ГБ и проценты
    pub ram: (f32, u32),
    /// Почти полученные достижения всех игр
    pub near: Vec<Item>,
    pub power: Option<pad::Power>,
    /// Минут сегодня и за неделю
    pub played: (i64, i64),
    /// Соседние игры в меню: их картинки готовятся заранее
    pub next: Vec<Entry>,
}
struct One {
    h: HWND,
    mon: Mon,
    mode: usize,
    s: Surface,
    /// Готовые карточки, движущиеся части поверх них и кнопки
    face: Option<Face>,
    /// Прежние карточки, пока они перетекают в новые, и начало перехода
    past: Option<(ID2D1Bitmap1, Instant)>,
    /// Меняется ли в этом переходе игра
    other: bool,
    /// Подложки карточек и вид, для которого они нарисованы
    base: Option<(ID2D1Bitmap1, usize)>,
    /// Место, где складываются прежние и новые карточки
    mix: Option<ID2D1Bitmap1>,
    /// Отложено до конца перехода: 1 обновить, 2 обновить плавно
    want: u8,
}
type Face = (ID2D1Bitmap1, Vec<Live>, Vec<(R, Tap)>);
/// Сколько длятся смена игры и смена карточек, секунды
const TURN: f32 = 0.6;
const MIX: f32 = 0.6;
/// Где на экране сведения об игре и где всё остальное
fn zones(mode: usize, f: R) -> (Vec<R>, Vec<R>) {
    let cut = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let (x0, y0, x1, y1) = (if x0 <= 0. { f.x } else { x0 }, if y0 <= 0. { f.y } else { y0 }, if x1 >= W { f.x + f.w } else { x1 }, if y1 >= H { f.y + f.h } else { y1 });
        r(x0, y0, x1 - x0, y1 - y0)
    };
    match mode {
        1 => (vec![cut(0., 0., 1500., 560.), cut(0., 560., W, H)], vec![cut(1500., 0., W, 560.)]),
        ALL => (vec![cut(0., 150., 1192., H)], vec![cut(0., 0., W, 150.), cut(1192., 150., W, H)]),
        _ => (vec![], vec![f]),
    }
}
fn soft(t: Instant, long: f32) -> f32 {
    let k = (t.elapsed().as_secs_f32() / long).min(1.);
    k * k * (3. - 2. * k)
}
/// Непрозрачность прежней и новой картинки, чтобы вместе они всё время закрывали фон на a
fn swap(k: f32, a: f32) -> (f32, f32) {
    let new = a * k;
    (if new >= 1. { 0. } else { (a - new) / (1. - new) }, new)
}
#[derive(Default)]
pub struct Sides {
    v: Vec<One>,
    load: Option<Loader>,
    pics: HashMap<String, (ID2D1Bitmap1, u64)>,
    /// Счётчик обращений: давно не нужные картинки убираются первыми
    used: u64,
    /// Картинки, без которых уже пришлось рисовать
    missed: HashSet<String>,
    /// Показанные данные, игра в ожидании картинок и идущая смена с прежней картинкой
    shown: Option<Data>,
    wait: Option<(String, Instant)>,
    turn: Option<(Instant, Option<ID2D1Bitmap1>)>,
    /// Цвет фона, плавно догоняющий цвет игры
    tint: Option<[f32; 3]>,
    song: Option<(u32, Option<ID2D1Bitmap1>)>,
    /// Последние показания: процессор, видеокарта, видеопамять, память
    log: [VecDeque<f32>; 4],
    logged: Option<Instant>,
    born: Option<Instant>,
    clock: f32,
    /// Меню давно не трогают: картинка стоит, меняются только числа
    pub sleep: bool,
    /// Кнопки на экране, который рисуется
    hits: Vec<(R, Tap)>,
    /// Где мышь в координатах рисунка
    at: Option<(f32, f32)>,
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        // щелчок по второму экрану не уводит фокус из игры
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP | WM_MOUSEMOVE => {
            let (x, y) = ((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32);
            *MOUSE.lock().unwrap() = (h.0 as isize, x, y);
            if m == WM_LBUTTONUP {
                TAPS.lock().unwrap().push((h.0 as isize, x, y, 0))
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let (n, x, y) = *MOUSE.lock().unwrap();
            if n == h.0 as isize {
                TAPS.lock().unwrap().push((n, x, y, if (w.0 >> 16 & 0xffff) as i16 > 0 { 1 } else { -1 }))
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_CLOSE => LRESULT(0),
        _ => DefWindowProcW(h, m, w, l),
    }
}
pub fn mode(p: &Prefs, gdi: &str) -> usize {
    p.sides.get(gdi).copied().unwrap_or(0).min(MODES.len() - 1)
}
impl Sides {
    pub fn any(&self) -> bool {
        !self.v.is_empty()
    }
    /// Окно второго экрана на этом мониторе
    pub fn window(&self, gdi: &str) -> Option<isize> {
        self.v.iter().find(|o| o.mon.gdi == gdi).map(|o| o.h.0 as isize)
    }
    pub fn wants(&self, mode: usize) -> bool {
        self.v.iter().any(|o| o.mode == mode)
    }
    /// Создаёт и убирает окна под настройки и подключённые мониторы. on — Orbit или игра на экране.
    pub fn arrange(&mut self, g: &G, p: &Prefs, own: HWND, on: bool) -> Result<bool> {
        if !on || p.sides.is_empty() {
            let had = !self.v.is_empty();
            self.close();
            return Ok(had);
        }
        // экран, где сам Orbit, никогда не закрываем
        let mine = multi::of(own).map(|m| m.gdi);
        let want: Vec<(Mon, usize)> = multi::all().into_iter().filter(|m| Some(&m.gdi) != mine.as_ref() && !crate::web::covers(&m.gdi)).map(|m| (mode(p, &m.gdi), m)).filter(|x| x.0 > 0).map(|x| (x.1, x.0)).collect();
        if want.len() == self.v.len() && want.iter().zip(&self.v).all(|(a, b)| a.0 == b.mon) {
            let mut new = false;
            for (a, b) in want.iter().zip(&mut self.v) {
                new |= b.mode != a.1;
                if b.mode != a.1 {
                    b.mode = a.1;
                    (b.face, b.past, b.base) = (None, None, None)
                }
            }
            return Ok(new);
        }
        self.close();
        unsafe {
            let inst: HINSTANCE = GetModuleHandleW(None)?.into();
            RegisterClassW(&WNDCLASSW { hInstance: inst, lpszClassName: w!("OrbitSide"), lpfnWndProc: Some(proc), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
            for (m, mode) in want {
                let h = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("OrbitSide"), w!("Orbit — второй экран"), WS_POPUP, m.x, m.y, m.w, m.h, None, None, Some(inst), None)?;
                let s = match g.surface(h, m.w as u32, m.h as u32) {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = DestroyWindow(h);
                        return Err(e);
                    }
                };
                let _ = SetWindowPos(h, Some(HWND_TOP), m.x, m.y, m.w, m.h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
                self.v.push(One { h, mon: m, mode, s, face: None, past: None, other: false, base: None, mix: None, want: 0 })
            }
        }
        Ok(true)
    }
    pub fn close(&mut self) {
        for o in self.v.drain(..) {
            unsafe {
                let _ = DestroyWindow(o.h);
            }
        }
        self.pics.clear();
        self.load = None;
        self.song = None;
        self.missed.clear();
        (self.shown, self.wait, self.turn, self.tint) = (None, None, None, None);
        self.log = Default::default()
    }
    fn pic(&mut self, key: String, src: Src) -> Option<ID2D1Bitmap1> {
        self.used += 1;
        if let Some(b) = self.pics.get_mut(&key) {
            b.1 = self.used;
            return Some(b.0.clone());
        }
        self.load.get_or_insert_with(Loader::new).ask(&key, src);
        self.missed.insert(key);
        None
    }
    /// Просит картинку заранее. true — она уже готова.
    fn ahead(&mut self, key: String, src: Src) -> bool {
        self.used += 1;
        if let Some(b) = self.pics.get_mut(&key) {
            b.1 = self.used;
            return true;
        }
        self.load.get_or_insert_with(Loader::new).ask(&key, src);
        false
    }
    /// Большая картинка и логотип игры
    fn faces(e: &Entry) -> Vec<(String, Src)> {
        let mut v = vec![];
        if let Some(p) = [&e.hero, &e.art].into_iter().find(|p| !p.as_os_str().is_empty()) {
            v.push((format!("h{}", e.id), Src::File(p.clone(), 1920)))
        }
        if !e.logo.as_os_str().is_empty() {
            v.push((format!("l{}", e.id), Src::File(e.logo.clone(), 900)))
        }
        v
    }
    /// Всё ли готово, чтобы показать игру целиком
    fn ready(&mut self, d: &Data) -> bool {
        let mut v = d.e.as_ref().map_or(vec![], Self::faces);
        let app = d.e.as_ref().map_or(0, |e| e.app);
        let mut a = left(&d.info);
        if a.is_empty() {
            a = got(&d.info)
        }
        let own = a.iter().take(6).map(|a| (app, a));
        for (app, a) in own.chain(d.near.iter().map(|i| (i.app, &i.a))) {
            let name = pale(a);
            if !name.is_empty() {
                v.push((format!("b{app}/{name}"), Src::Badge(app, name)))
            }
        }
        v.into_iter().fold(true, |ok, (k, s)| self.ahead(k, s) && ok)
    }
    /// Новая игра показывается, когда готовы её картинки, а до того остаётся прежняя
    pub fn settle(&mut self, mut d: Data) -> Data {
        let id = |d: &Data| d.e.as_ref().map_or(String::new(), |e| e.id.clone());
        if self.v.is_empty() {
            return d;
        }
        // в разделах без игр остаётся последняя игра, а не пустая карточка
        if !d.e.as_ref().is_some_and(|e| e.game) {
            if let Some(o) = self.shown.clone().filter(|o| o.e.as_ref().is_some_and(|e| e.game)) {
                (d.e, d.info, d.hue) = (o.e, o.info, o.hue)
            }
        }
        if let Some(old) = self.shown.clone().filter(|o| id(o) != id(&d)) {
            let me = id(&d);
            if self.wait.as_ref().is_none_or(|w| w.0 != me) {
                self.wait = Some((me, Instant::now()))
            }
            let late = self.wait.as_ref().is_some_and(|w| w.1.elapsed().as_millis() > 1200);
            if !(self.ready(&d) || late) || self.turning() {
                (d.e, d.info, d.hue, d.live) = (old.e, old.info, old.hue, old.live);
                return d;
            }
            let hero = self.hero(&old, 1920);
            self.turn = Some((Instant::now(), hero))
        }
        self.wait = None;
        self.shown = Some(d.clone());
        for e in &d.next {
            for (k, s) in Self::faces(e) {
                self.ahead(k, s);
            }
        }
        d
    }
    fn turning(&self) -> bool {
        self.turn.as_ref().is_some_and(|t| t.0.elapsed().as_secs_f32() < TURN)
    }
    pub fn waiting(&self) -> bool {
        self.wait.is_some()
    }
    /// Идёт ли плавная смена
    pub fn fading(&self) -> bool {
        self.turning() || self.v.iter().any(|o| o.past.is_some())
    }
    pub fn feed(&mut self, g: &G, d: &Data) -> bool {
        let mut new = false;
        while let Some(p) = self.load.as_ref().and_then(|l| l.take()) {
            if let Ok(b) = g.upload(&p.px, p.w, p.h) {
                if self.missed.remove(&p.key) {
                    new = true;
                    // большая картинка опоздала: проявляется, а не выскакивает
                    if p.key.starts_with('h') {
                        self.turn = Some((Instant::now(), None))
                    }
                }
                self.used += 1;
                self.pics.insert(p.key, (b, self.used));
            }
        }
        if self.song.as_ref().is_none_or(|s| s.0 != d.music.turn) {
            self.song = Some((d.music.turn, d.music.art.as_ref().and_then(|a| g.upload(&a.0, a.1, a.2).ok())));
            new = true
        }
        // больших картинок хранится не больше 12, остальных 120
        for (big, most) in [(true, 12), (false, 120)] {
            let mut v: Vec<(u64, String)> = self.pics.iter().filter(|p| p.0.starts_with('h') == big).map(|(k, b)| (b.1, k.clone())).collect();
            v.sort();
            for (_, k) in v.iter().take(v.len().saturating_sub(most)) {
                self.pics.remove(k);
                if let Some(l) = &mut self.load {
                    l.forget(k)
                }
            }
        }
        new
    }
    /// Запоминает показания раз в секунду, чтобы нарисовать график
    pub fn log(&mut self, d: &Data) {
        if self.logged.is_some_and(|t| t.elapsed().as_millis() < 950) {
            return;
        }
        self.logged = Some(Instant::now());
        self.push(d)
    }
    pub fn push(&mut self, d: &Data) {
        let v = [d.now.cpu.map(|v| v as f32), d.now.gpu.map(|v| v.1 as f32), d.now.vram.map(|v| v.0 as f32 * 100. / v.1.max(1) as f32), (d.ram.1 > 0).then_some(d.ram.1 as f32)];
        for (q, v) in self.log.iter_mut().zip(v) {
            if let Some(v) = v {
                q.push_back(v);
                if q.len() > 60 {
                    q.pop_front();
                }
            }
        }
    }
    /// Нужно ли двигать картинку между сменами данных
    pub fn alive(&self) -> bool {
        self.v.iter().any(|o| !matches!(o.mode, 5 | 6))
    }
    /// Щелчки с прошлого раза
    pub fn taps(&mut self) -> Vec<Tap> {
        let v = std::mem::take(&mut *TAPS.lock().unwrap());
        let mut out = vec![];
        for (h, x, y, wheel) in v {
            let Some(o) = self.v.iter().find(|o| o.h.0 as isize == h) else { continue };
            let p = place(&o.mon, x, y);
            if wheel != 0 {
                out.push(Tap::Louder(wheel))
            } else if let Some(t) = o.face.iter().flat_map(|f| &f.2).find(|t| t.0.has(p.0, p.1)) {
                out.push(t.1)
            }
        }
        out
    }
    /// fresh: 0 движется только картинка, 1 сменились числа, 2 сменилось содержание — переход плавный
    pub fn frame(&mut self, g: &mut G, d: &Data, fresh: u8) -> Result<()> {
        let m = *MOUSE.lock().unwrap();
        for n in 0..self.v.len() {
            let (mode, s) = (self.v[n].mode, self.v[n].s.clone());
            let old = std::mem::replace(&mut self.at, (m.0 == self.v[n].h.0 as isize).then(|| place(&self.v[n].mon, m.1, m.2)));
            // надписи и карточки готовятся заново, только когда сменились данные или сдвинулась мышь
            let st = self.style(d);
            let (w, h) = (self.v[n].mon.w as u32, self.v[n].mon.h as u32);
            let o = &mut self.v[n];
            o.want = o.want.max(fresh).max((self.at != old || o.face.is_none()) as u8);
            let mut spare = None;
            if o.past.as_ref().is_some_and(|p| p.1.elapsed().as_secs_f32() >= MIX) {
                spare = o.past.take().map(|p| p.0)
            }
            // пока карточки перетекают, новые изменения ждут
            let has = !matches!(mode, 2 | 5 | 6);
            if has && self.v[n].base.as_ref().is_none_or(|b| b.1 != d.look) {
                let b = g.offscreen(w, h)?;
                g.begin(&b, w as f32, h as f32, None);
                self.cards(g, &st, mode);
                g.end()?;
                self.v[n].base = Some((b, d.look))
            }
            let turn = self.turning();
            let o = &mut self.v[n];
            if has && o.want > 0 && o.past.is_none() {
                let was = o.face.take().map(|f| f.0);
                let b = if o.want == 2 && was.is_some() {
                    o.past = was.map(|b| (b, Instant::now()));
                    o.other = turn;
                    spare
                } else {
                    was
                };
                o.want = 0;
                let b = match b {
                    Some(b) => b,
                    None => g.offscreen(w, h)?,
                };
                self.hits.clear();
                g.begin(&b, w as f32, h as f32, None);
                self.face(g, &st, mode, d);
                g.end()?;
                self.v[n].face = Some((b, st.live.take(), std::mem::take(&mut self.hits)))
            }
            let mut face = self.v[n].face.as_ref().map(|f| f.0.clone());
            if let (Some((old, at)), Some(new)) = (self.v[n].past.clone(), face.clone()) {
                let b = match self.v[n].mix.take() {
                    Some(b) => b,
                    None => g.offscreen(w, h)?,
                };
                let k = soft(at, MIX);
                g.begin(&b, w as f32, h as f32, None);
                let (game, rest) = zones(mode, g.full());
                let whole = [g.full()];
                for z in if self.v[n].other { rest.as_slice() } else { &whole } {
                    g.clip(*z);
                    g.add_layer(&old, 1. - k, 0.);
                    g.add_layer(&new, k, 0.);
                    g.unclip()
                }
                if self.v[n].other {
                    // надписи прежней игры сначала уходят, затем выезжают новые: тексты не накладываются
                    let t = at.elapsed().as_secs_f32() / MIX;
                    let part = |a: f32, b: f32| {
                        let k = ((t - a) / (b - a)).clamp(0., 1.);
                        k * k * (3. - 2. * k)
                    };
                    let (out, come) = (part(0., 0.42), part(0.4, 1.));
                    let step = w as f32 / W * 26.;
                    for z in game {
                        g.clip(z);
                        g.add_layer(&old, 1. - out, -step * out);
                        g.add_layer(&new, come, step * (1. - come));
                        g.unclip()
                    }
                }
                g.end()?;
                self.v[n].mix = Some(b.clone());
                face = Some(b)
            }
            g.begin_on(&s, Some(BLACK));
            self.under(g, &st, mode, d);
            if let (Some(b), Some(f)) = (&face, &self.v[n].face) {
                if let Some(b) = &self.v[n].base {
                    g.layer(&b.0)
                }
                g.layer(b);
                self.over(g, &st, &f.1, self.v[n].past.is_none())
            }
            g.end()?;
            g.flash(&s)?
        }
        Ok(())
    }
    pub fn paint(&mut self, g: &mut G, mode: usize, d: &Data) {
        if mode == 6 {
            return;
        }
        let st = self.style(d);
        self.under(g, &st, mode, d);
        self.cards(g, &st, mode);
        self.face(g, &st, mode, d);
        let v = st.live.take();
        self.over(g, &st, &v, true)
    }
    fn style(&mut self, d: &Data) -> St {
        let now = Instant::now();
        let gone = self.born.replace(now).map_or(0., |b| (now - b).as_secs_f32());
        if !self.sleep {
            self.clock += gone.min(1.1)
        }
        let t = self.clock;
        let to = C(if d.hue == 0 { 0x3f6fb5 } else { d.hue }, 1.).0;
        let to = [to >> 16 & 255, to >> 8 & 255, to & 255].map(|v| v as f32);
        let c = self.tint.get_or_insert(to);
        for (c, t) in c.iter_mut().zip(to) {
            *c += (t - *c) * 0.09
        }
        let [a, b, c] = c.map(|v| v.round() as u32);
        let hue = C(a << 16 | b << 8 | c, 1.);
        St { look: d.look, t, hue, wave: C(d.wave.0, 1.), live: Default::default() }
    }
    /// Нижний слой: фон, часы и картинка игры
    fn under(&mut self, g: &mut G, st: &St, mode: usize, d: &Data) {
        let (f, t) = (g.full(), st.t);
        if mode == 6 {
            return;
        }
        if mode == 5 {
            st.wall(g, d, vec![], mode);
            let v = self.heroes(d, 1.);
            for (b, a) in &v {
                g.drift(b, f, *a)
            }
            if !v.is_empty() {
                g.grad(f, 0., (0., f.y), (0., f.y + f.h), &[(0., BLACK.a(0.1)), (0.6, BLACK.a(0.05)), (1., BLACK.a(0.6))])
            }
            return big_clock(g, st, 1660., 960., 90.);
        }
        // картинка игры видна за карточками там, где у вида нет своего фона
        let hero = if d.look < 3 { self.heroes(d, 0.5) } else { vec![] };
        st.wall(g, d, hero, mode);
        match mode {
            2 if d.look == 5 => {
                ps2::crystals(g, W / 2., 470., 1.02, t, 1.);
                ps2::orbs(g, W / 2., 470., 110., t, 0.9);
                big_clock(g, st, W / 2., 960., 110.)
            }
            2 => big_clock(g, st, W / 2., 480., 260.),
            ALL => {
                let b = HERO;
                let v = self.heroes(d, 1.);
                // насколько картинки вместе закрывают карточку
                let all = 1. - v.iter().map(|x| 1. - x.1).product::<f32>();
                if all < 0.999 {
                    st.card(g, b)
                }
                // картинка медленно плывёт под текстом
                let z = 26. + 22. * (st.t * 0.12).sin();
                let q = b.grow(-st.edge());
                for (i, a) in &v {
                    g.push(1., 0., 0., 0., 0., *a);
                    g.image_in(i, q, st.rad(30.), z, 14. * (st.t * 0.09).cos());
                    g.pop()
                }
                if !v.is_empty() {
                    g.grad(q, st.rad(30.), (q.x, 0.), (q.x + q.w, 0.), &[(0., BLACK.a(0.78 * all)), (0.55, BLACK.a(0.4 * all)), (1., BLACK.a(0.12 * all))])
                }
            }
            _ => {}
        }
    }
    /// Верхний слой: графики, столбики музыки и блики
    fn over(&self, g: &mut G, st: &St, v: &[Live], still: bool) {
        for i in v {
            match *i {
                Live::Graph(n, b, big, c) => self.graph(g, n, b, big, c),
                Live::Glint(b, k) if still => st.glint(g, b, k),
                Live::Glint(..) => {}
                Live::Bars(b, n, on) => {
                    // столбики пляшут, пока играет музыка
                    for i in 0..n {
                        let f = i as f32;
                        let v = if on { 0.18 + 0.82 * ((st.t * (2.1 + (f * 1.7).sin()) + f * 1.3).sin() * (st.t * 1.3 + f * 0.7).cos()).abs() } else { 0.07 };
                        let w = b.w / n as f32;
                        g.rect(r(b.x + f * w, b.y + b.h * (1. - v), w * 0.6, b.h * v), st.rad(3.).min(w * 0.3), st.accent().mix(WHITE, 0.2).a(0.9))
                    }
                }
            }
        }
    }
    /// Подложки карточек: они не меняются вместе с игрой
    fn cards(&self, g: &mut G, st: &St, mode: usize) {
        let v = match mode {
            3 => (0..4).map(|n| r(80. + (n % 2) as f32 * 892., 190. + (n / 2) as f32 * 404., 868., 380.)).collect(),
            4 => vec![r(80., 190., 1760., 790.)],
            ALL => vec![r(80., 548., 1100., 480.), r(1204., 184., 636., 340.), r(1204., 548., 636., 480.)],
            _ => vec![],
        };
        for b in v {
            st.card(g, b)
        }
    }
    /// Средний слой: надписи и картинки
    fn face(&mut self, g: &mut G, st: &St, mode: usize, d: &Data) {
        match mode {
            1 => self.game(g, st, d),
            3 => {
                st.top(g, "Показатели компьютера");
                for n in 0..4 {
                    let b = r(80. + (n % 2) as f32 * 892., 190. + (n / 2) as f32 * 404., 868., 380.);
                    self.gauge(g, st, d, n, b.grow(-34.), true)
                }
                if d.fps > 0 {
                    st.say(g, &format!("FPS {}", d.fps), 80., 1030., 34., WHITE, Al::L);
                }
            }
            4 => {
                st.top(g, "Музыка");
                let b = r(80., 190., 1760., 790.);
                self.music(g, st, d, b.grow(-60.))
            }
            ALL => self.all(g, st, d),
            _ => {}
        }
    }
    /// Картинка игры, а во время смены ещё и прежняя, с их непрозрачностью
    fn heroes(&mut self, d: &Data, a: f32) -> Vec<(ID2D1Bitmap1, f32)> {
        let new = self.hero(d, 1920);
        let Some((at, old)) = self.turn.clone().filter(|_| self.turning()) else {
            self.turn = None;
            return new.map(|b| (b, a)).into_iter().collect();
        };
        let k = soft(at, TURN);
        let (x, y) = swap(k, a);
        // у новой игры может не быть картинки: тогда прежняя просто тает
        let x = if new.is_some() { x } else { a * (1. - k) };
        old.map(|b| (b, x)).into_iter().chain(new.map(|b| (b, y))).collect()
    }
    fn hero(&mut self, d: &Data, w: u32) -> Option<ID2D1Bitmap1> {
        let e = d.e.as_ref()?;
        let p = [&e.hero, &e.art].into_iter().find(|p| !p.as_os_str().is_empty())?.clone();
        self.pic(format!("h{}", e.id), Src::File(p, w))
    }
    /// Всё на одном экране: игра, что осталось добить, музыка и нагрузка
    fn all(&mut self, g: &mut G, st: &St, d: &Data) {
        let now = ui::clock();
        let w = st.say(g, &now, 80., 96., 84., WHITE, Al::L);
        g.text(&ui::long_day(), 80. + w + 34., 108., 28., 500, WHITE.a(0.8), 700., Al::L);
        // короткие сведения справа сверху
        let mut x = 1840.;
        if let Some(p) = d.power {
            x -= crate::panel::battery(g, x, 100., p) + 46.
        }
        let span = |m: i64| if m < 60 { format!("{m} мин") } else { format!("{} ч {} мин", m / 60, m % 60) };
        for (k, v) in [("за неделю", d.played.1), ("сегодня", d.played.0)] {
            if v > 0 {
                let w = g.width(&span(v), 30., 650).max(g.width(k, 20., 450));
                g.text(&span(v), x, 86., 30., 650, WHITE, 300., Al::R);
                g.text(k, x, 120., 20., 450, WHITE.a(0.65), 300., Al::R);
                x -= w + 46.
            }
        }
        // игра
        let b = HERO;
        match &d.e {
            Some(e) => {
                st.head(g, if d.live.is_some() { "Сейчас в игре" } else { "Выбрана в меню" }, b.x + 40., b.y + 40.);
                let logo = (!e.logo.as_os_str().is_empty()).then(|| self.pic(format!("l{}", e.id), Src::File(e.logo.clone(), 900))).flatten();
                match logo {
                    Some(i) => {
                        g.contain(&i, r(b.x + 40., b.y + 66., 430., 138.), true, 1.);
                    }
                    None => {
                        g.para(&e.name, b.x + 38., b.y + 76., 46., 700, WHITE, 700., 2);
                    }
                }
                let mut say = vec![];
                if let Some(m) = d.live {
                    say.push(format!("Играете {}", span(m as i64)))
                }
                if e.minutes > 0 {
                    say.push(format!("всего {}", if e.minutes < 60 { span(e.minutes) } else { format!("{} ч", e.minutes / 60) }))
                }
                if d.fps > 0 && d.live.is_some() {
                    say.push(format!("{} FPS", d.fps))
                }
                g.text(&say.join("   ·   "), b.x + 40., b.y + 232., 26., 500, WHITE.a(0.92), 900., Al::L);
                let (done, all) = (d.info.done(), d.info.ach.len());
                if all > 0 {
                    let k = done as f32 / all as f32;
                    st.bar(g, r(b.x + 40., b.y + 288., 640., 12.), k);
                    g.text(&format!("{done} из {all}   {:.0}%", k * 100.), b.x + 704., b.y + 294., 25., 650, WHITE, 360., Al::L);
                }
            }
            None => {
                g.text("Игра не выбрана", b.x + 40., b.cy(), 40., 600, WHITE.a(0.8), 900., Al::L);
            }
        }
        // что осталось добить
        let b = r(80., 548., 1100., 480.);
        let mut v: Vec<Item> = left(&d.info).into_iter().take(4).map(|a| Item { app: d.e.as_ref().map_or(0, |e| e.app), game: String::new(), a }).collect();
        let own = v.len();
        for i in &d.near {
            if v.len() < 4 && !v.iter().any(|x| x.app == i.app && x.a.id == i.a.id) {
                v.push(i.clone())
            }
        }
        st.head(g, if own > 0 { "Осталось добить" } else { "Почти получено в других играх" }, b.x + 40., b.y + 42.);
        if v.is_empty() {
            g.text(if d.info.ach.is_empty() { "У этой игры нет достижений в Steam" } else { "Все достижения этой игры получены" }, b.x + 40., b.cy(), 30., 500, WHITE.a(0.75), 1000., Al::L);
        }
        for (n, i) in v.iter().enumerate() {
            let c = r(b.x + 28., b.y + 78. + n as f32 * 97., b.w - 56., 88.);
            self.badge(g, st, i.app, &i.a, &i.game, c)
        }
        // музыка
        let b = r(1204., 184., 636., 340.);
        self.music(g, st, d, b.grow(-34.));
        // нагрузка
        let b = r(1204., 548., 636., 480.);
        st.head(g, "Нагрузка на компьютер", b.x + 34., b.y + 42.);
        for n in 0..4 {
            self.gauge(g, st, d, n, r(b.x + 34., b.y + 80. + n as f32 * 98., b.w - 68., 84.), false)
        }
    }
    /// Один показатель: название, число и график за последнюю минуту
    fn gauge(&mut self, g: &mut G, st: &St, d: &Data, n: usize, b: R, big: bool) {
        let (name, value, more, hot) = match n {
            0 => ("Процессор", d.now.cpu.map(|v| format!("{v}%")), d.now.warm().map_or(String::new(), |t| format!("{t}°")), d.now.warm().is_some_and(|t| t >= meter::HOT)),
            1 => ("Видеокарта", d.now.gpu.map(|v| format!("{}%", v.1)), d.now.gpu.map_or(String::new(), |v| format!("{}°", v.0)), d.now.gpu.is_some_and(|v| v.0 >= 85)),
            2 => ("Видеопамять", d.now.vram.map(|v| format!("{:.1} ГБ", v.0 as f32 / 1024.)), d.now.vram.map_or(String::new(), |v| format!("из {:.0}", v.1 as f32 / 1024.)), d.now.vram.is_some_and(|v| v.0 * 100 > v.1 * 95)),
            _ => ("Память", (d.ram.1 > 0).then(|| format!("{:.1} ГБ", d.ram.0)), format!("{}%", d.ram.1), d.ram.1 > 92),
        };
        let c = if hot { C(0xff6a5c, 1.) } else { st.accent() };
        let value = value.unwrap_or("нет данных".into());
        let line = if big {
            g.text(name, b.x, b.y + 18., 30., 500, WHITE.a(0.75), 500., Al::L);
            let w = st.say(g, &value, b.x, b.y + 90., 76., if hot { c } else { WHITE }, Al::L);
            g.text(&more, b.x + w + 24., b.y + 104., 34., 500, WHITE.a(0.7), 200., Al::L);
            r(b.x, b.y + 156., b.w, b.h - 156.)
        } else {
            g.text(name, b.x, b.y + 22., 21., 500, WHITE.a(0.72), 220., Al::L);
            let w = g.text(&value, b.x, b.y + 56., 31., 700, if hot { c } else { WHITE }, 200., Al::L);
            g.text(&more, b.x + w + 12., b.y + 59., 21., 500, WHITE.a(0.65), 100., Al::L);
            r(b.x + 222., b.y + 8., b.w - 222., b.h - 18.)
        };
        g.line(&[(line.x, line.y + line.h), (line.x + line.w, line.y + line.h)], 1., WHITE.a(0.16));
        st.live.borrow_mut().push(Live::Graph(n, line, big, c))
    }
    fn graph(&self, g: &mut G, n: usize, line: R, big: bool, c: C) {
        let q = &self.log[n];
        if q.len() < 2 {
            return;
        }
        // график едет плавно: последний отрезок дорисовывается в течение секунды
        let part = self.logged.map_or(1., |t| t.elapsed().as_secs_f32().min(1.));
        let dx = line.w / 58.;
        let p: Vec<(f32, f32)> = q.iter().enumerate().map(|(i, v)| (line.x + line.w - (q.len() - 1 - i) as f32 * dx + dx * (1. - part), line.y + line.h * (1. - v.clamp(0., 100.) / 100. * 0.94))).collect();
        g.clip(r(line.x, line.y - 4., line.w, line.h + 5.));
        let mut fill = p.clone();
        fill.push((p[p.len() - 1].0, line.y + line.h));
        fill.push((p[0].0, line.y + line.h));
        g.poly_grad(&fill, (0., line.y), (0., line.y + line.h), &[(0., c.a(0.5)), (1., c.a(0.04))]);
        g.line(&p, if big { 3.5 } else { 2.5 }, c.mix(WHITE, 0.25));
        g.unclip()
    }
    fn badge(&mut self, g: &mut G, st: &St, app: u32, a: &Ach, game: &str, b: R) {
        st.cell(g, b);
        let s = b.h - 20.;
        let q = r(b.x + 10., b.y + 10., s, s);
        g.rect(q, st.rad(14.), WHITE.a(0.08));
        let name = pale(a);
        if let Some(i) = self.pic(format!("b{app}/{name}"), Src::Badge(app, name.clone())) {
            g.image(&i, q, st.rad(14.), 1.)
        }
        let x = q.x + s + 20.;
        let room = b.x + b.w - 90. - x;
        let title = if game.is_empty() { a.name.clone() } else { format!("{}  ·  {game}", a.name) };
        if a.max > 0 && !a.done {
            let tall = b.h > 100.;
            g.text(&title, x, b.y + if tall { 30. } else { 24. }, 24., 600, WHITE, room, Al::L);
            g.text(&a.desc, x, b.y + if tall { 60. } else { 49. }, 18.5, 450, WHITE.a(0.72), room, Al::L);
            let p = r(x, b.y + b.h - if tall { 28. } else { 20. }, room - 150., 7.);
            st.bar(g, p, a.cur as f32 / a.max as f32);
            g.text(&format!("{} / {}", a.cur, a.max), p.x + p.w + 16., p.cy(), 18., 600, WHITE.a(0.85), 140., Al::L);
        } else {
            g.text(&title, x, b.cy() - 16., 24., 600, WHITE, room, Al::L);
            let more = match a.rarity {
                Some(r) if !a.done => format!("{}  ·  есть у {r:.0}% игроков", a.desc),
                _ => a.desc.clone(),
            };
            g.text(more.trim_start_matches("  ·  "), x, b.cy() + 16., 18.5, 450, WHITE.a(0.72), room, Al::L);
        }
        cup(g, b.x + b.w - 44., b.cy(), 44., a.tier())
    }
    fn game(&mut self, g: &mut G, st: &St, d: &Data) {
        let Some(e) = &d.e else {
            return big_clock(g, st, W / 2., 480., 260.);
        };
        st.say(g, &ui::clock(), 1840., 100., 60., WHITE, Al::R);
        st.head(g, if d.live.is_some() { "Сейчас в игре" } else { "Выбрана в меню" }, 100., 92.);
        let logo = (!e.logo.as_os_str().is_empty()).then(|| self.pic(format!("l{}", e.id), Src::File(e.logo.clone(), 900))).flatten();
        match logo {
            Some(b) => {
                g.contain(&b, r(100., 140., 640., 210.), true, 1.);
            }
            None => {
                g.para(&e.name, 98., 150., 68., 700, WHITE, 900., 2);
            }
        }
        let mut say = vec![];
        if let Some(m) = d.live {
            say.push(format!("Играете {}", if m < 60 { format!("{m} мин") } else { format!("{} ч {} мин", m / 60, m % 60) }))
        }
        if e.minutes > 0 {
            say.push(format!("Всего {}", if e.minutes < 60 { format!("{} мин", e.minutes) } else { format!("{} ч", e.minutes / 60) }))
        }
        g.text(&say.join("   ·   "), 100., 400., 28., 500, WHITE.a(0.85), 900., Al::L);
        let (done, all) = (d.info.done(), d.info.ach.len());
        if all == 0 {
            return;
        }
        let k = done as f32 / all as f32;
        g.text(&format!("Достижения: {done} из {all}"), 100., 464., 28., 650, WHITE, 500., Al::L);
        g.text(&format!("{:.0}%", k * 100.), 740., 464., 28., 650, WHITE, 120., Al::R);
        st.bar(g, r(100., 496., 640., 10.), k);
        let mut v = left(&d.info);
        st.head(g, if v.is_empty() { "Все достижения получены" } else { "Осталось добить" }, 100., 572.);
        if v.is_empty() {
            v = got(&d.info)
        }
        for (n, a) in v.iter().take(6).enumerate() {
            self.badge(g, st, e.app, a, "", r(100. + (n % 2) as f32 * 870., 612. + (n / 2) as f32 * 134., 850., 118.))
        }
    }
    /// Обложка, название и кнопки: щелчок переключает песню, колёсико меняет громкость
    fn music(&mut self, g: &mut G, st: &St, d: &Data, b: R) {
        let big = b.h > 400.;
        let s = if big { b.h - 60. } else { 176. };
        let q = r(b.x, b.y + if big { 30. } else { 0. }, s, s);
        let track = d.music.track.clone().unwrap_or_default();
        let none = d.music.track.is_none();
        g.shadow(q.dy(8.), st.rad(24.), 24., BLACK.a(0.45));
        g.rect(q, st.rad(24.), WHITE.a(0.08));
        match self.song.as_ref().and_then(|s| s.1.clone()).filter(|_| !none) {
            Some(i) => g.image(&i, q, st.rad(24.), 1.),
            None => g.glyph('\u{E8D6}', q.cx(), q.cy(), s * 0.36, WHITE.a(0.55)),
        }
        let x = q.x + s + if big { 70. } else { 28. };
        let room = b.x + b.w - x;
        let (y, size) = if big { (q.y + 130., 58.) } else { (q.y + 34., 28.) };
        st.head(g, if none { "Музыка" } else if track.playing { "Играет" } else { "Пауза" }, x, y - if big { 60. } else { 16. });
        if none {
            g.para("Ничего не играет", x, y + 8., size, 650, WHITE.a(0.85), room, 2);
        } else {
            let h = g.para(&track.title, x, y + 8., size, 650, WHITE, room, 2);
            g.text(&track.artist, x, y + 8. + h + size * 0.62, size * 0.72, 500, WHITE.a(0.82), room, Al::L);
            if big {
                g.text(&track.app, x, y + 8. + h + size * 1.6, 26., 450, WHITE.a(0.6), room, Al::L);
            }
        }
        let (n, wide) = if big { (36, 760.) } else { (12, 176.) };
        let (ex, ey, eh) = if big { (x, b.y + b.h - 190., 90.) } else { (q.x, b.y + b.h, 62.) };
        st.live.borrow_mut().push(Live::Bars(r(ex, ey - eh, wide, eh), n, track.playing && !none));
        let k = if big { 1.35 } else { 1. };
        let mid = if big { x + 190. } else { x + room / 2. };
        let y = b.y + b.h - 34. * k;
        for (n, (c, t, dx, s)) in [('\u{E892}', 2, -92., 26.), (if track.playing { '\u{E769}' } else { '\u{E768}' }, 0, 0., 34.), ('\u{E893}', 1, 92., 26.)].into_iter().enumerate() {
            let q = r(mid + dx * k - s * k, y - s * k, s * 2. * k, s * 2. * k);
            let over = self.at.is_some_and(|p| q.has(p.0, p.1));
            let a = if none { 0.35 } else { 1. };
            let rad = st.rad(q.h);
            if n == 1 {
                g.rect(q, rad.min(q.h / 2.), st.button().a(a))
            } else {
                g.rect(q, rad.min(q.h / 2.), WHITE.a(0.12 * a))
            }
            if over && !none {
                g.stroke(q.grow(3.), rad.min(q.h / 2.) + 3., 3., WHITE)
            }
            g.glyph(c, q.cx(), q.cy(), s * 0.82 * k, if n == 1 && st.look != 4 { C(0x10141c, a) } else { WHITE.a(a) });
            if !none {
                self.hits.push((q, Tap::Music(t)))
            }
        }
    }
}
/// Точка окна в координатах рисунка 1920×1080
fn place(m: &Mon, x: f32, y: f32) -> (f32, f32) {
    let k = (m.w as f32 / W).min(m.h as f32 / H);
    ((x - (m.w as f32 - W * k) / 2.) / k, (y - (m.h as f32 - H * k) / 2.) / k)
}
/// Имя значка: у неполученных он серый
fn pale(a: &Ach) -> String {
    if a.done || a.gray.is_empty() { a.icon.clone() } else { a.gray.clone() }
}
/// Полученные, начиная с последних
fn got(i: &Info) -> Vec<Ach> {
    let mut v = i.ach.clone();
    v.sort_by_key(|a| -a.time);
    v
}
/// Что ещё не получено: сначала начатые, затем самые частые у других игроков
fn left(i: &Info) -> Vec<Ach> {
    let part = |a: &Ach| if a.max > 0 { a.cur as f32 / a.max as f32 } else { 0. };
    let mut v: Vec<Ach> = i.ach.iter().filter(|a| !a.done && !a.hidden).cloned().collect();
    v.sort_by(|a, b| part(b).total_cmp(&part(a)).then(b.rarity.unwrap_or(0.).total_cmp(&a.rarity.unwrap_or(0.))));
    v
}
/// Место карточки с игрой в сводке
const HERO: R = R { x: 80., y: 184., w: 1100., h: 340. };
/// То, что движется поверх готовых карточек
#[derive(Clone, Copy)]
enum Live {
    /// Показатель, место, крупно ли, цвет
    Graph(usize, R, bool, C),
    /// Место, сколько столбиков, играет ли музыка
    Bars(R, usize, bool),
    /// Полоса и её заполнение
    Glint(R, f32),
}
/// Оформление второго экрана под вид меню
struct St {
    live: std::cell::RefCell<Vec<Live>>,
    look: usize,
    t: f32,
    hue: C,
    wave: C,
}
impl St {
    fn rad(&self, v: f32) -> f32 {
        match self.look {
            2 => v * 0.5,
            3 => v * 0.2,
            4 => 0.,
            5 => v * 0.14,
            _ => v,
        }
    }
    fn edge(&self) -> f32 {
        if self.look == 4 { 0. } else { 1.5 }
    }
    fn accent(&self) -> C {
        match self.look {
            2 => C(0x4f9dff, 1.),
            3 => self.wave.mix(WHITE, 0.6),
            4 => C(0x35c437, 1.),
            5 => ps2::BLUE,
            _ => self.hue.mix(WHITE, 0.45),
        }
    }
    fn button(&self) -> C {
        match self.look {
            4 => C(0x14961a, 1.),
            5 => ps2::BLUE,
            _ => WHITE,
        }
    }
    fn card(&self, g: &mut G, b: R) {
        let q = self.rad(30.);
        match self.look {
            2 => {
                g.rect(b, q, C(0x121722, 0.82));
                g.stroke(b.grow(-0.75), q, 1.5, WHITE.a(0.1))
            }
            3 => {
                g.grad(b, q, (0., b.y), (0., b.y + b.h), &[(0., WHITE.a(0.13)), (0.5, C(0x0a1420, 0.3)), (1., C(0x0a1420, 0.42))]);
                g.stroke(b.grow(-0.75), q, 1.5, WHITE.a(0.32))
            }
            4 => {
                g.rect(b, 0., C(0x0c0f0c, 0.82));
                g.rect(r(b.x, b.y, 7., b.h), 0., C(0x14961a, 1.))
            }
            5 => {
                g.grad(b, q, (b.x, b.y), (b.x + b.w, b.y + b.h), &[(0., C(0xa79ce0, 0.2)), (0.4, C(0x0c0820, 0.7)), (1., C(0x0c0820, 0.8))]);
                g.stroke(b.grow(-0.75), q, 1.5, C(0xcfc8ff, 0.42))
            }
            _ => {
                g.shadow(b.dy(10.), q, 26., BLACK.a(0.35));
                g.grad(b, q, (0., b.y), (0., b.y + b.h), &[(0., C(0x182030, 0.74)), (1., C(0x0b0f18, 0.78))]);
                g.grad_stroke(b.grow(-0.75), q, 1.5, (b.x, b.y), (b.x + b.w, b.y + b.h), &[(0., WHITE.a(0.36)), (0.5, WHITE.a(0.08)), (1., WHITE.a(0.2))])
            }
        }
    }
    fn cell(&self, g: &mut G, b: R) {
        let c = match self.look {
            4 => C(0x262b26, 0.92),
            5 => C(0xb8b0ff, 0.1),
            3 => C(0x07111d, 0.42),
            _ => WHITE.a(0.07),
        };
        g.rect(b, self.rad(20.), c)
    }
    fn bar(&self, g: &mut G, b: R, k: f32) {
        let q = self.rad(b.h / 2.).min(b.h / 2.);
        g.rect(b, q, WHITE.a(0.2));
        g.rect(r(b.x, b.y, (b.w * k.clamp(0., 1.)).max(b.h), b.h), q, self.accent());
        self.live.borrow_mut().push(Live::Glint(b, k))
    }
    /// Блик пробегает по полосе раз в несколько секунд
    fn glint(&self, g: &mut G, b: R, k: f32) {
        let u = (self.t * 0.22 + b.y * 0.0013).fract() * 2.2 - 0.3;
        let x = b.x + b.w * k * u;
        if u < 1. && k > 0.05 {
            g.clip(r(b.x, b.y, b.w * k.clamp(0., 1.), b.h));
            g.grad(r(x - 40., b.y, 80., b.h), 0., (x - 40., 0.), (x + 40., 0.), &[(0., WHITE.a(0.)), (0.5, WHITE.a(0.7)), (1., WHITE.a(0.))]);
            g.unclip()
        }
    }
    fn head(&self, g: &mut G, s: &str, x: f32, y: f32) {
        match self.look {
            5 => {
                ps2::say(g, s, x, y, 23., ps2::GOLD, Al::L);
            }
            4 => {
                g.text(&s.to_lowercase(), x, y, 27., 350, WHITE.a(0.95), 700., Al::L);
            }
            3 => {
                g.text(s, x + 1., y + 1.5, 24., 550, BLACK.a(0.4), 700., Al::L);
                g.text(s, x, y, 24., 550, WHITE, 700., Al::L);
            }
            _ => {
                g.text(s, x, y, 24., 600, self.accent().mix(WHITE, 0.4), 700., Al::L);
            }
        }
    }
    /// Крупная надпись. Возвращает ширину.
    fn say(&self, g: &mut G, s: &str, x: f32, y: f32, size: f32, c: C, al: Al) -> f32 {
        match self.look {
            5 => ps2::say(g, s, x, y, size * 0.86, if c == WHITE { ps2::PALE } else { c }, al),
            4 => g.text(s, x, y, size, 350, c, 1800., al),
            3 => {
                g.text(s, x + 2., y + 3., size, 500, BLACK.a(0.35), 1800., al);
                g.text(s, x, y, size, 500, c, 1800., al)
            }
            _ => g.text(s, x, y, size, 650, c, 1800., al),
        }
    }
    fn top(&self, g: &mut G, s: &str) {
        match self.look {
            5 => ps2::say(g, s, 80., 100., 40., ps2::GOLD, Al::L),
            4 => g.text(&s.to_lowercase(), 80., 100., 52., 350, WHITE, 1200., Al::L),
            _ => g.text(s, 80., 100., 44., 650, WHITE, 1200., Al::L),
        };
        self.say(g, &ui::clock(), 1840., 100., 60., WHITE, Al::R);
    }
    fn wall(&self, g: &mut G, d: &Data, hero: Vec<(ID2D1Bitmap1, f32)>, mode: usize) {
        let (f, t) = (g.full(), self.t);
        match self.look {
            3 => xmb::wave(g, t, self.wave, d.wave.1),
            4 => {
                let c = C(0x1f5a2a, 1.).mix(C(0x5a5a1c, 1.), 0.5 + 0.5 * (t * 0.06).sin());
                g.grad(f, 0., (f.x, f.y), (f.x, f.y + f.h), &[(0., c.mix(BLACK, 0.6)), (0.5, c.mix(BLACK, 0.4)), (1., C(0x050605, 1.))]);
                g.radial(f, f.cx() + 320. * (t * 0.09).sin(), f.y + f.h * 0.42, f.w * 0.6, &[(0., c.mix(WHITE, 0.25).a(0.45)), (0.6, c.a(0.14)), (1., c.a(0.))]);
                // косые полосы света медленно плывут
                for n in 0..5 {
                    let k = n as f32;
                    let x = f.x + ((k * 0.23 + t * 0.006 * (1. + k * 0.3)).fract() * 1.4 - 0.2) * f.w;
                    let w = 90. + 70. * (k * 2.1).sin().abs();
                    g.poly_grad(&[(x + 260., f.y), (x + 260. + w, f.y), (x + w - 260., f.y + f.h), (x - 260., f.y + f.h)], (0., f.y), (0., f.y + f.h), &[(0., WHITE.a(0.05)), (0.7, WHITE.a(0.))]);
                }
            }
            5 => {
                g.rect(f, 0., BLACK);
                ps2::fog(g, t, 1., if mode == 2 { W / 2. } else { 960. }, if mode == 2 { 470. } else { 540. });
                if mode != 2 {
                    ps2::crystals(g, 960., 540., 1.5, t, 0.36)
                }
            }
            _ => {
                let c = if self.look == 2 { C(0x1c3f86, 1.).mix(self.hue, 0.35) } else { self.hue };
                g.grad(f, 0., (f.x, f.y), (f.x + f.w, f.y + f.h), &[(0., c.mix(BLACK, 0.5)), (1., c.mix(BLACK, 0.86))]);
                if !hero.is_empty() {
                    let z = 1.05 + 0.03 * (t * 0.07).sin();
                    g.push(z, f.cx(), f.cy(), 18. * (t * 0.05).sin(), 0., 1.);
                    for (b, a) in &hero {
                        g.drift(b, f, *a)
                    }
                    g.pop();
                    g.rect(f, 0., C(0x05070c, 0.45))
                }
                // мягкие цветные пятна медленно движутся
                for n in 0..4 {
                    let k = n as f32 * 1.9;
                    let (x, y) = (f.cx() + (k + t * 0.07).sin() * f.w * 0.42, f.cy() + (k * 1.7 - t * 0.055).cos() * f.h * 0.4);
                    let h = c.mix([C(0x8a5cff, 1.), C(0x39c0ff, 1.), WHITE, C(0xff7a9c, 1.)][n], 0.35);
                    g.radial(f, x, y, 560., &[(0., h.a(0.26)), (1., h.a(0.))])
                }
                for i in 0..34u32 {
                    let h = |k: u32| (i.wrapping_mul(2654435761).wrapping_mul(k).rotate_left(k * 5) % 1000) as f32 / 1000.;
                    let y = 1. - (h(3) + t * 0.008 * (0.4 + h(5))).fract();
                    let x = h(7) + 0.012 * (t * 0.3 + i as f32).sin();
                    let a = 0.5 + 0.5 * (t * (0.6 + h(13)) + i as f32 * 1.7).sin();
                    g.dot(f.x + f.w * x, f.y + f.h * y, 1.2 + 2.4 * h(17).powi(2), WHITE.a(0.08 + 0.5 * a * h(19)))
                }
            }
        }
    }
}
fn big_clock(g: &mut G, st: &St, x: f32, y: f32, size: f32) {
    if size > 100. && st.look != 5 {
        let s = size * 1.6;
        g.radial(r(x - s, y - s, s * 2., s * 2.), x, y, s, &[(0., BLACK.a(0.22)), (1., BLACK.a(0.))])
    }
    st.say(g, &ui::clock(), x, y, size, WHITE, Al::M);
    if size > 100. {
        g.text(&ui::long_day(), x, y + size * 0.78, (size * 0.19).max(28.), 500, WHITE.a(0.85), 1600., Al::M);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unfinished_first_then_common() {
        let a = |id: &str, cur, max, rarity, done| Ach { id: id.into(), cur, max, rarity: Some(rarity), done, ..Default::default() };
        let i = Info { ach: vec![a("rare", 0, 0, 2., false), a("got", 5, 5, 90., true), a("common", 0, 0, 60., false), a("near", 9, 10, 1., false)], shots: vec![] };
        assert_eq!(left(&i).iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["near", "common", "rare"]);
        // щелчок в углу окна 2560×1440 попадает в угол рисунка
        let m = Mon { w: 2560, h: 1440, ..Default::default() };
        assert_eq!(place(&m, 2560., 1440.), (1920., 1080.));
    }
}
