//! Экранная клавиатура поверх любых программ, как на консоли. Набранное нигде не сохраняется.
use crate::{caps, gfx::*, pad};
use std::cell::RefCell;
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        Graphics::Direct2D::ID2D1Bitmap1,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};
const COLS: usize = 12;
const EN: [&str; 4] = ["1234567890-=", "qwertyuiop[]", "asdfghjkl;'@", "zxcvbnm,./_?"];
const RU: [&str; 4] = ["1234567890-=", "йцукенгшщзхъ", "фывапролджэё", "ячсмитьбю.,?"];
const SYM: [&str; 4] = ["!@#$%^&*()_+", "{}[]<>|\\/~`=", "«»\"':;№€₽$§°", ".,…?!-–—•*+="];
/// Высота окна в координатах 1080
const BH: f32 = 500.;
const KEYS: usize = 7;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Out {
    Char(char),
    Erase,
    Left,
    Right,
    Enter,
    Close,
    /// Сменить край экрана
    Jump,
    /// Только звук: 0 перемещение, 1 нажатие
    Sound(usize),
}
thread_local! { static MOUSE: std::cell::Cell<Option<(f32, f32)>> = const { std::cell::Cell::new(None) }; }
thread_local! { static CLICKS: RefCell<Vec<(f32, f32)>> = const { RefCell::new(vec![]) }; }
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        // щелчок по клавише не должен забирать ввод у программы
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            CLICKS.with(|c| c.borrow_mut().push(((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32)));
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            MOUSE.with(|c| c.set(Some(((l.0 & 0xffff) as i16 as f32, (l.0 >> 16 & 0xffff) as i16 as f32))));
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
#[derive(Default)]
pub struct Board {
    h: HWND,
    pic: Option<ID2D1Bitmap1>,
    k: f32,
    pub open: bool,
    /// Монитор, где печатают; None — главный
    pub on: Option<crate::multi::Mon>,
    top: bool,
    en: bool,
    sym: bool,
    /// 0 нет, 1 одна заглавная, 2 все заглавные
    shift: u8,
    x: usize,
    y: usize,
    ring: [Spring; 4],
    slide: Spring,
    held: u64,
    mouse: Option<(f32, f32)>,
    dirty: bool,
}
impl Board {
    fn row(&self, y: usize) -> Vec<char> {
        let t = if self.sym { SYM } else if self.en { EN } else { RU };
        t[y].chars().map(|c| if self.shift > 0 { c.to_uppercase().next().unwrap_or(c) } else { c }).collect()
    }
    pub fn start(&mut self) {
        (self.open, self.dirty, self.shift, self.sym) = (true, true, 0, false);
        (self.x, self.y) = (5, 1);
        CLICKS.with(|c| c.borrow_mut().clear())
    }
    fn press(&mut self) -> Vec<Out> {
        let mut v = vec![Out::Sound(1)];
        if self.y < 4 {
            v.push(Out::Char(self.row(self.y)[self.x]));
            if self.shift == 1 {
                self.shift = 0
            }
            return v;
        }
        match self.x {
            0 => self.shift = (self.shift + 1) % 3,
            1 => self.sym ^= true,
            2 => (self.en, self.sym) = (!self.en, false),
            3 => v.push(Out::Char(' ')),
            4 => v.push(Out::Left),
            5 => v.push(Out::Right),
            _ => v.push(Out::Enter),
        }
        v
    }
    /// Кнопки геймпада: крестик ввод, квадрат стереть, треугольник пробел
    pub fn button(&mut self, hit: u16) -> Vec<Out> {
        if hit == 0 || !self.open {
            return vec![];
        }
        self.dirty = true;
        let (dx, dy) = ((hit >> 3 & 1) as i32 - (hit >> 2 & 1) as i32, (hit >> 1 & 1) as i32 - (hit & 1) as i32);
        if dx != 0 || dy != 0 {
            let was = self.y;
            self.y = (self.y as i32 + dy).rem_euclid(5) as usize;
            // служебных клавиш меньше, чем букв: место переносится по середине
            let n = |y: usize| if y == 4 { KEYS } else { COLS } as i32;
            if (was == 4) != (self.y == 4) {
                let c = self.rect(self.x, was).cx();
                self.x = (0..n(self.y) as usize).min_by_key(|x| (self.rect(*x, self.y).cx() - c).abs() as i32).unwrap_or(0)
            }
            self.x = (self.x as i32 + dx).rem_euclid(n(self.y)) as usize;
            return vec![Out::Sound(0)];
        }
        match hit {
            h if h & pad::A != 0 => self.press(),
            h if h & pad::B != 0 => vec![Out::Close],
            h if h & pad::X != 0 => vec![Out::Sound(1), Out::Erase],
            h if h & pad::Y != 0 => vec![Out::Sound(1), Out::Char(' ')],
            h if h & 256 != 0 => vec![Out::Left],
            h if h & 512 != 0 => vec![Out::Right],
            h if h & 1024 != 0 => {
                self.shift = (self.shift + 1) % 3;
                vec![Out::Sound(1)]
            }
            h if h & 2048 != 0 => {
                self.sym ^= true;
                vec![Out::Sound(1)]
            }
            h if h & 64 != 0 => {
                (self.en, self.sym) = (!self.en, false);
                vec![Out::Sound(1)]
            }
            h if h & 128 != 0 => vec![Out::Jump],
            h if h & 16 != 0 => vec![Out::Enter],
            _ => vec![],
        }
    }
    /// Удержание квадрата стирает подряд
    pub fn hold(&mut self, k: u16, ms: u64) -> Vec<Out> {
        if !self.open || k & pad::X == 0 {
            self.held = 0;
            return vec![];
        }
        if self.held == 0 {
            self.held = ms + 420
        } else if ms > self.held {
            self.held = ms + 55;
            return vec![Out::Erase];
        }
        vec![]
    }
    pub fn clicks(&mut self) -> Vec<Out> {
        let mut out = vec![];
        for (x, y) in CLICKS.with(|c| std::mem::take(&mut *c.borrow_mut())) {
            let dx = (self.screen().2 as f32 / self.k.max(0.1) - W) / 2.;
            let (x, y) = (x / self.k.max(0.1) - dx, y / self.k.max(0.1));
            let at = (0..5).flat_map(|r| (0..if r == 4 { KEYS } else { COLS }).map(move |c| (c, r))).find(|(c, r)| self.rect(*c, *r).has(x, y));
            if let Some(p) = at.filter(|_| self.open) {
                (self.x, self.y) = p;
                self.dirty = true;
                out.extend(self.press())
            }
        }
        out
    }
    /// Отправляет набранное программе, которая сейчас впереди
    pub fn apply(&mut self, o: Out) {
        unsafe {
            match o {
                Out::Char(c) => {
                    let mut b = [0u16; 2];
                    for u in c.encode_utf16(&mut b) {
                        send(VIRTUAL_KEY(0), *u, KEYEVENTF_UNICODE)
                    }
                }
                Out::Erase => send(VK_BACK, 0, KEYBD_EVENT_FLAGS(0)),
                Out::Left => send(VK_LEFT, 0, KEYEVENTF_EXTENDEDKEY),
                Out::Right => send(VK_RIGHT, 0, KEYEVENTF_EXTENDEDKEY),
                Out::Enter => {
                    send(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0));
                    self.open = false
                }
                Out::Close => self.open = false,
                Out::Jump => {
                    self.top ^= true;
                    self.pic = None
                }
                Out::Sound(_) => {}
            }
        }
        self.dirty = true
    }
    fn screen(&self) -> (i32, i32, i32, i32) {
        match &self.on {
            Some(m) => (m.x, m.y, m.w, m.h),
            None => unsafe { (0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) },
        }
    }
    fn rect(&self, x: usize, y: usize) -> R {
        let (w, h, gap) = (124., 70., 10.);
        let x0 = (W - (COLS as f32 * (w + gap) - gap)) / 2.;
        let ry = 28. + y as f32 * (h + gap);
        if y < 4 {
            return r(x0 + x as f32 * (w + gap), ry, w, h);
        }
        let cells = [1.5, 1.5, 1.5, 4., 1., 1., 1.5f32];
        let from: f32 = cells[..x].iter().sum();
        r(x0 + from * (w + gap), ry, cells[x] * (w + gap) - gap, h)
    }
    /// Рисует кадр, если что-то изменилось. false — рисовать нечего.
    pub fn frame(&mut self, g: &mut G, dt: f32) -> Result<bool> {
        if !self.open && self.pic.is_none() {
            return Ok(false);
        }
        if let Some(at) = MOUSE.with(|c| c.take()) {
            // клавиша под курсором подсвечивается так же, как выбранная с геймпада
            if self.mouse.replace(at).is_some_and(|m| m != at) {
                let dx = (self.screen().2 as f32 / self.k - W) / 2.;
                let (x, y) = (at.0 / self.k - dx, at.1 / self.k);
                let all = (0..5).flat_map(|y| (0..if y < 4 { COLS } else { KEYS }).map(move |x| (x, y)));
                if let Some(p) = all.into_iter().find(|p| self.rect(p.0, p.1).has(x, y)) {
                    (self.x, self.y) = p
                }
            }
        }
        self.slide.to = self.open as u32 as f32;
        let to = self.rect(self.x, self.y);
        let mut m = std::mem::take(&mut self.dirty) | self.slide.step(dt, 330., 1.);
        for (s, v) in self.ring.iter_mut().zip([to.x, to.y, to.w, to.h]) {
            if s.v < 1. {
                s.set(v)
            }
            s.to = v;
            m |= s.step(dt, 620., 0.88)
        }
        if !self.open && self.slide.v < 0.02 {
            self.pic = None;
            unsafe {
                let _ = ShowWindow(self.h, SW_HIDE);
            }
            return Ok(false);
        }
        if !m && self.pic.is_some() {
            return Ok(false);
        }
        unsafe {
            let (sx, sy, sw, sh) = self.screen();
            self.k = (sw as f32 / W).min(sh as f32 / H);
            let h = (BH * self.k) as i32;
            if self.h.is_invalid() {
                let inst: HINSTANCE = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?.into();
                RegisterClassW(&WNDCLASSW { hInstance: inst, lpszClassName: w!("OrbitBoard"), lpfnWndProc: Some(proc), hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
                self.h = CreateWindowExW(WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("OrbitBoard"), w!("Orbit — клавиатура"), WS_POPUP, 0, 0, 10, 10, None, None, Some(inst), None)?;
            }
            let first = self.pic.is_none();
            if first {
                self.pic = Some(g.offscreen(sw as u32, h as u32)?);
                let _ = SetWindowPos(self.h, Some(HWND_TOPMOST), sx, sy + if self.top { 0 } else { sh - h }, sw, h, SWP_NOACTIVATE);
            }
            let s = self.pic.clone().unwrap();
            g.begin(&s, sw as f32, h as f32, None);
            g.raw_scale(self.k);
            let dx = (sw as f32 / self.k - W) / 2.;
            g.push(1., 0., 0., dx, 0., 1.);
            self.paint(g, dx);
            g.pop();
            g.end()?;
            let (px, w, h) = g.read(&s)?;
            crate::toast::show(self.h, &px, w as i32, h as i32)?;
            if first {
                let _ = ShowWindow(self.h, SW_SHOWNOACTIVATE);
            }
        }
        Ok(true)
    }
    /// Перерисовать при следующем кадре
    pub fn touch(&mut self) {
        self.dirty = true
    }
    /// Конечное положение без движения, для снимков экрана
    pub fn still(&mut self) {
        let b = self.rect(self.x, self.y);
        self.slide.set(1.);
        for (s, v) in self.ring.iter_mut().zip([b.x, b.y, b.w, b.h]) {
            s.set(v)
        }
    }
    pub fn paint(&mut self, g: &mut G, dx: f32) {
        let a = self.slide.v.clamp(0., 1.);
        let off = 90. * (1. - a) * if self.top { -1. } else { 1. };
        g.push(1., 0., 0., 0., off, a);
        g.rect(r(-dx, 0., W + dx * 2., BH), 0., C(0x0a0e17, 0.965));
        for y in 0..4 {
            for (x, c) in self.row(y).into_iter().enumerate() {
                let b = self.rect(x, y);
                let on = (self.x, self.y) == (x, y);
                g.rect(b, 14., if on { WHITE } else { WHITE.a(if y == 0 && !self.sym { 0.07 } else { 0.12 }) });
                g.text(&c.to_string(), b.cx(), b.cy(), 30., 550, if on { C(0x0d1119, 1.) } else { WHITE }, b.w, Al::M);
            }
        }
        let names = [
            ["Abc", "ABC", "АБВ ВСЕ"][self.shift as usize],
            if self.sym { "Буквы" } else { "!?#" },
            if self.en { "Русский" } else { "English" },
            "Пробел",
            "\u{E76B}",
            "\u{E76C}",
            "Готово",
        ];
        for (x, s) in names.into_iter().enumerate() {
            let b = self.rect(x, 4);
            let on = (self.x, self.y) == (x, 4);
            let set = x == 0 && self.shift > 0 || x == 1 && self.sym;
            g.rect(b, 14., if on { WHITE } else if x == 6 { C(0x2f7bff, 1.) } else { WHITE.a(if set { 0.34 } else { 0.18 }) });
            let c = if on { C(0x0d1119, 1.) } else { WHITE };
            if x == 4 || x == 5 {
                g.glyph(s.chars().next().unwrap(), b.cx(), b.cy(), 24., c)
            } else {
                g.text(s, b.cx(), b.cy(), 23., 600, c, b.w, Al::M);
            }
        }
        let v = &self.ring;
        g.stroke(r(v[0].v, v[1].v, v[2].v, v[3].v).grow(6.), 19., 3.5, WHITE.a(0.96));
        let hints = [
            (vec!["X"], "Стереть"),
            (vec!["Y"], "Пробел"),
            (vec!["LB", "RB"], "Курсор"),
            (vec!["LT"], "Заглавные"),
            (vec!["RT"], "Знаки"),
            (vec!["LS"], "Язык"),
            (vec!["RS"], if self.top { "Вниз" } else { "Вверх" }),
            (vec!["B"], "Закрыть"),
        ];
        caps::line(g, caps::now(), &hints, (W / 2., 460.), Al::M, 0.86, WHITE.a(0.75), false);
        g.pop()
    }
}
unsafe fn send(key: VIRTUAL_KEY, scan: u16, f: KEYBD_EVENT_FLAGS) {
    let one = |up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: scan, dwFlags: f | up, ..Default::default() } } };
    SendInput(&[one(KEYBD_EVENT_FLAGS(0)), one(KEYEVENTF_KEYUP)], size_of::<INPUT>() as i32);
}
#[cfg(test)]
mod tests {
    use super::*;
    fn last(v: Vec<Out>) -> Out {
        *v.last().unwrap()
    }
    #[test]
    fn typing() {
        let mut b = Board::default();
        assert!(b.button(pad::A).is_empty());
        for t in [EN, RU, SYM] {
            assert!(t.iter().all(|s| s.chars().count() == COLS))
        }
        b.start();
        assert_eq!(last(b.button(pad::A)), Out::Char('н'));
        // заглавная действует на одну букву, второе нажатие закрепляет
        b.button(1024);
        assert_eq!((last(b.button(pad::A)), last(b.button(pad::A))), (Out::Char('Н'), Out::Char('н')));
        b.button(1024);
        b.button(1024);
        assert_eq!((last(b.button(pad::A)), last(b.button(pad::A))), (Out::Char('Н'), Out::Char('Н')));
        assert_eq!((last(b.button(pad::X)), last(b.button(pad::Y))), (Out::Erase, Out::Char(' ')));
        // язык
        b.start();
        b.button(64);
        assert_eq!(last(b.button(pad::A)), Out::Char('y'));
        // вниз до служебного ряда: под серединой лежит пробел
        for _ in 0..3 {
            b.button(2);
        }
        assert_eq!(last(b.button(pad::A)), Out::Char(' '));
        b.button(1);
        assert!(b.y == 3 && b.x < COLS);
        assert_eq!(last(b.button(pad::B)), Out::Close);
        // удержание
        assert!(b.hold(pad::X, 1000).is_empty() && b.hold(pad::X, 1300).is_empty());
        assert_eq!(b.hold(pad::X, 1500), [Out::Erase]);
        assert!(b.hold(0, 1600).is_empty() && b.held == 0)
    }
}
