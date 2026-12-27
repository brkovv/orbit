//! Второй экран с геймпада: курсор ходит по соседнему монитору, что бы там ни было открыто.
use crate::{
    multi::{self, Mon},
    pad, system,
    web::{glide, Ask},
};
use std::time::Instant;
use windows::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Default)]
pub struct Reach {
    pub on: bool,
    /// Окно, куда вернуться
    pub back: isize,
    pub mon: Mon,
    /// Окно, которому отдаём клавиатуру, и когда начали
    to: isize,
    since: Option<Instant>,
    was: POINT,
    at: (f32, f32),
    held: bool,
    last: u64,
    roll: f32,
}
/// Верхнее окно программы на этом мониторе
pub fn top(m: &Mon) -> Option<isize> {
    system::wins(&[]).into_iter().find(|w| !w.small && w.share > 0.12 && multi::of(HWND(w.h as _)).is_some_and(|x| x.gdi == m.gdi)).map(|w| w.h)
}
impl Reach {
    /// to — окно на том мониторе: программа или сам второй экран Orbit
    pub fn start(&mut self, back: isize, mon: Mon, to: isize) {
        let mut was = POINT::default();
        let at = ((mon.x + mon.w / 2) as f32, (mon.y + mon.h / 2) as f32);
        unsafe {
            let _ = GetCursorPos(&mut was);
            pad::home(HWND(to as _));
            // игра могла запереть курсор в своём окне
            let _ = ClipCursor(None);
            let _ = SetCursorPos(at.0 as i32, at.1 as i32);
        }
        *self = Self { on: true, back, mon, to, since: Some(Instant::now()), was, at, ..Default::default() }
    }
    pub fn stop(&mut self) {
        if !self.on {
            return;
        }
        unsafe {
            pad::release(&mut self.held);
            let _ = SetCursorPos(self.was.x, self.was.y);
        }
        self.on = false
    }
    pub fn tick(&mut self, s: pad::State, hit: u16, ms: u64, typing: bool) -> Vec<Ask> {
        let mut out = vec![];
        unsafe {
            if GetForegroundWindow().0 as isize == self.back {
                // игра сама забрала фокус: сначала пробуем ещё раз, потом не спорим
                if self.since.is_some_and(|t| t.elapsed().as_millis() > 700) {
                    self.stop();
                    return vec![Ask::Left];
                }
                pad::home(HWND(self.to as _));
                let _ = ClipCursor(None);
                return out;
            }
            let dt = (ms.saturating_sub(self.last) as f32 / 1000.).min(0.05);
            self.last = ms;
            if typing {
                return out;
            }
            // тачпад и мышь тоже могли сдвинуть курсор
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            if (p.x - self.at.0 as i32).abs() + (p.y - self.at.1 as i32).abs() > 2 {
                self.at = (p.x as f32, p.y as f32)
            }
            let new = glide(self.at, (s.x, s.y), dt, &self.mon);
            if new != self.at {
                self.at = new;
                let _ = SetCursorPos(new.0 as i32, new.1 as i32);
            }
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
            if s.k & pad::A == 0 {
                pad::release(&mut self.held)
            }
            match hit {
                _ if hit & pad::X != 0 => mouse_event(MOUSEEVENTF_RIGHTDOWN | MOUSEEVENTF_RIGHTUP, 0, 0, 0, 0),
                _ if hit & pad::Y != 0 => out.push(Ask::Type),
                _ if hit & 256 != 0 => pad::tap(37, 18),
                _ if hit & 512 != 0 => pad::tap(39, 18),
                _ if hit & 1024 != 0 => pad::tap(33, 0),
                _ if hit & 2048 != 0 => pad::tap(34, 0),
                _ if hit & 1 != 0 && s.k & 1 != 0 => pad::tap(38, 0),
                _ if hit & 2 != 0 && s.k & 2 != 0 => pad::tap(40, 0),
                _ if hit & 4 != 0 && s.k & 4 != 0 => pad::tap(37, 0),
                _ if hit & 8 != 0 && s.k & 8 != 0 => pad::tap(39, 0),
                _ if hit & (pad::B | 16) != 0 => {
                    self.stop();
                    out.push(Ask::Done(self.back))
                }
                _ => {}
            }
        }
        out
    }
}
