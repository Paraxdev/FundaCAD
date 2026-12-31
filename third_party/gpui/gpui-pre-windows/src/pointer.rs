// Modified by FundaCAD: new, fingers from the WM_POINTER messages of a window.
//! Windows makes mouse messages of a finger for a window that lets its pointer messages pass, so they are kept from it
//! and go through GPUI's recognizer.

#[cfg(test)]
#[path = "pointer_tests.rs"]
mod tests;

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    time::Duration,
};

use gpui::{
    Pixels, PlatformInput, Point, PointerKind,
    fingers::{Answer, Fingers},
    note_pointer,
};
use windows::Win32::{
    Foundation::{HWND, POINT, WPARAM},
    Graphics::Gdi::ScreenToClient,
    UI::{Input::Pointer::*, WindowsAndMessaging::*},
};

use crate::logical_point;

/// How long after a finger Windows may still send a mouse message it made of it.
const ECHO: Duration = Duration::from_secs(1);

/// What Windows tells about the pointer of a message.
pub trait Screen {
    /// What the pointer is.
    fn kind(&self, id: u32) -> Option<POINTER_INPUT_TYPE>;
    /// The contact of one finger.
    fn touch(&self, id: u32) -> Option<POINTER_TOUCH_INFO>;
    /// Every contact of the report the message belongs to.
    fn frame(&self, id: u32) -> Option<Vec<POINTER_TOUCH_INFO>>;
    /// A place on the screen in the window's own pixels.
    fn to_client(&self, at: POINT) -> POINT;
    /// Device pixels in a logical one.
    fn scale(&self) -> f32;
    /// When the message was made, in milliseconds since the system started.
    fn time(&self) -> u32;
}

pub(crate) struct WindowScreen {
    pub hwnd: HWND,
    pub scale: f32,
}

impl Screen for WindowScreen {
    fn kind(&self, id: u32) -> Option<POINTER_INPUT_TYPE> {
        let mut kind = POINTER_INPUT_TYPE::default();
        unsafe { GetPointerType(id, &mut kind) }.ok().map(|_| kind)
    }

    fn touch(&self, id: u32) -> Option<POINTER_TOUCH_INFO> {
        let mut info = POINTER_TOUCH_INFO::default();
        unsafe { GetPointerTouchInfo(id, &mut info) }.ok().map(|_| info)
    }

    fn frame(&self, id: u32) -> Option<Vec<POINTER_TOUCH_INFO>> {
        let mut infos = vec![POINTER_TOUCH_INFO::default(); 32];
        let mut count = infos.len() as u32;
        unsafe { GetPointerFrameTouchInfo(id, &mut count, Some(infos.as_mut_ptr())) }.ok()?;
        infos.truncate(count as usize);
        Some(infos)
    }

    fn to_client(&self, mut at: POINT) -> POINT {
        let _ = unsafe { ScreenToClient(self.hwnd, &mut at) };
        at
    }

    fn scale(&self) -> f32 {
        self.scale
    }

    fn time(&self) -> u32 {
        unsafe { GetMessageTime() as u32 }
    }
}

enum Act {
    Down(u64, Point<Pixels>),
    Moved(Vec<(u64, Point<Pixels>)>),
    Up(u64, Point<Pixels>),
    Cancel,
    Tick,
}

/// The fingers on one window. Its messages may come nested in what an event of theirs does, so
/// `message` only notes them and `run` hands them on in order.
#[derive(Default)]
pub struct Pointers {
    off: bool,
    fingers: RefCell<Fingers>,
    waiting: RefCell<VecDeque<(Act, Duration)>>,
    /// The contacts kept from Windows, and whether they still count as a finger.
    contacts: RefCell<Vec<(u32, bool)>>,
    clock: Cell<Option<(u32, Duration)>>,
    last_touch: Cell<Option<Duration>>,
    last_frame: Cell<u32>,
    /// The screen tells fingers from palms, many never do.
    tells_palms: Cell<bool>,
}

impl Pointers {
    pub(crate) fn new() -> Self {
        Self { off: std::env::var_os("FUNDA_TOUCH").is_some_and(|v| v == "0"), ..Default::default() }
    }

    pub(crate) fn on(&self) -> bool {
        !self.off
    }

    /// Takes a pointer message, or leaves it to Windows with `None`.
    pub fn message(&self, msg: u32, wparam: WPARAM, screen: &dyn Screen) -> Option<isize> {
        let id = wparam.0 as u32 & 0xFFFF;
        let now = self.now(screen.time());
        let known = self.contacts.borrow().iter().any(|(i, _)| *i == id);
        if msg == WM_POINTERDOWN || !known {
            return match screen.kind(id)? {
                PT_TOUCH if msg == WM_POINTERDOWN && !self.off => self.land(screen.touch(id)?, now, screen),
                _ => None,
            };
        }
        self.last_touch.set(Some(now));
        match msg {
            WM_POINTERUPDATE => self.moved(id, now, screen),
            WM_POINTERUP => {
                let info = screen.touch(id).filter(|i| !has(i, POINTER_FLAG_CANCELED));
                self.lift(id, info.map(|i| place(&i, screen)), now);
            }
            WM_POINTERCAPTURECHANGED => self.lift(id, None, now),
            _ => {}
        }
        Some(0)
    }

    /// The window went or was blocked. What still touches it does nothing more until it lifts.
    pub fn cancel(&self, time: u32) {
        let now = self.now(time);
        self.spend(now);
    }

    /// Notes that time went by, for a finger that rests.
    pub fn tick(&self, time: u32) {
        let now = self.now(time);
        self.push(Act::Tick, now);
    }

    /// Whether `run` has something to hand on.
    pub fn waits(&self) -> bool {
        !self.waiting.borrow().is_empty()
    }

    /// Hands on what the messages told, and says when `tick` is due.
    pub fn run(&self, send: &mut dyn FnMut(PlatformInput) -> Answer) -> Option<Duration> {
        let mut fingers = self.fingers.try_borrow_mut().ok()?;
        loop {
            let Some((act, now)) = self.waiting.borrow_mut().pop_front() else { break };
            note_pointer(PointerKind::Touch);
            match act {
                Act::Down(id, at) => fingers.down(id, at, now, send),
                Act::Moved(moves) => fingers.moved(&moves, now, send),
                Act::Up(id, at) => fingers.up(id, at, now, send),
                Act::Cancel => fingers.cancel(now, send),
                Act::Tick => fingers.tick(now, send),
            }
        }
        fingers.due(self.clock.get()?.1)
    }

    /// Whether a mouse message signed as `kind` repeats a finger that was already handled.
    pub fn echoes(&self, kind: PointerKind, time: u32) -> bool {
        let now = self.now(time);
        kind == PointerKind::Touch && self.last_touch.get().is_some_and(|t| now.saturating_sub(t) < ECHO)
    }

    /// The system's milliseconds wrap every 49 days and a message may be older than the one before.
    fn now(&self, time: u32) -> Duration {
        let (last, sum) = self.clock.get().unwrap_or((time, Duration::ZERO));
        let step = time.wrapping_sub(last);
        let sum = if step < u32::MAX / 2 { sum + Duration::from_millis(step as u64) } else { sum };
        self.clock.set(Some((time, sum)));
        sum
    }

    fn push(&self, act: Act, now: Duration) {
        self.waiting.borrow_mut().push_back((act, now));
    }

    fn spend(&self, now: Duration) {
        let mut contacts = self.contacts.borrow_mut();
        if contacts.iter().any(|(_, finger)| *finger) {
            self.push(Act::Cancel, now);
        }
        contacts.iter_mut().for_each(|(_, finger)| *finger = false);
    }

    fn land(&self, info: POINTER_TOUCH_INFO, now: Duration, screen: &dyn Screen) -> Option<isize> {
        let id = info.pointerInfo.pointerId;
        self.last_touch.set(Some(now));
        // The first finger on the screen, so what else is still noted lifted somewhere out of sight.
        if has(&info, POINTER_FLAG_PRIMARY) {
            self.spend(now);
            self.contacts.borrow_mut().clear();
        }
        let finger = !self.palm(&info);
        self.contacts.borrow_mut().push((id, finger));
        if finger {
            self.push(Act::Down(id as u64, place(&info, screen)), now);
        }
        Some(0)
    }

    /// Every finger that moved in one report counts as one step, though each has a message.
    fn moved(&self, id: u32, now: Duration, screen: &dyn Screen) {
        let Some(own) = screen.touch(id) else { return };
        let frame = own.pointerInfo.frameId;
        if frame != 0 && self.last_frame.replace(frame) == frame {
            return;
        }
        let infos = screen.frame(id).unwrap_or_else(|| vec![own]);
        let mut moves = Vec::new();
        for info in infos.iter().filter(|i| has(i, POINTER_FLAG_UPDATE) && has(i, POINTER_FLAG_INCONTACT)) {
            let id = info.pointerInfo.pointerId;
            if !self.contacts.borrow().contains(&(id, true)) {
                continue;
            }
            if self.palm(info) {
                self.spend(now);
                return;
            }
            moves.push((id as u64, place(info, screen)));
        }
        if !moves.is_empty() {
            self.push(Act::Moved(moves), now);
        }
    }

    fn lift(&self, id: u32, at: Option<Point<Pixels>>, now: Duration) {
        if self.contacts.borrow().contains(&(id, true)) {
            match at {
                Some(at) => self.push(Act::Up(id as u64, at), now),
                None => self.spend(now),
            }
        }
        self.contacts.borrow_mut().retain(|(i, _)| *i != id);
    }

    fn palm(&self, info: &POINTER_TOUCH_INFO) -> bool {
        let sure = has(info, POINTER_FLAG_CONFIDENCE);
        if sure {
            self.tells_palms.set(true);
        }
        !sure && self.tells_palms.get()
    }
}

fn has(info: &POINTER_TOUCH_INFO, flag: POINTER_FLAGS) -> bool {
    info.pointerInfo.pointerFlags.0 & flag.0 != 0
}

fn place(info: &POINTER_TOUCH_INFO, screen: &dyn Screen) -> Point<Pixels> {
    let at = screen.to_client(info.pointerInfo.ptPixelLocation);
    logical_point(at.x as f32, at.y as f32, screen.scale())
}
