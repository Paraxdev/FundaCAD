use gpui::{
    fingers::Answer, last_pointer, Modifiers, MouseButton, PlatformInput, PointerKind, ScrollDelta, TouchPhase,
};
use windows::Win32::{
    Foundation::{HWND, POINT, RECT, WPARAM},
    UI::{Input::Pointer::*, WindowsAndMessaging::*},
};

use super::{with_keys, Pointers, Screen};

pub(crate) type Send<'a> = &'a mut dyn FnMut(PlatformInput) -> bool;

/// A touch screen that plays recorded pointer messages into one window, at places in the window's logical pixels.
pub(crate) struct Glass {
    pub pointers: Pointers,
    /// The window's corner on the screen, which is negative on a monitor to the left.
    corner: POINT,
    scale: f32,
    time: u32,
    frame: u32,
    fingers: Vec<POINTER_TOUCH_INFO>,
    pen: Option<POINTER_PEN_INFO>,
}

impl Screen for Glass {
    fn kind(&self, id: u32) -> Option<POINTER_INPUT_TYPE> {
        match id {
            1 => Some(PT_MOUSE),
            2 => Some(PT_TOUCHPAD),
            _ if self.pen.is_some_and(|p| p.pointerInfo.pointerId == id) => Some(PT_PEN),
            _ => self.touch(id).map(|_| PT_TOUCH),
        }
    }

    fn touch(&self, id: u32) -> Option<POINTER_TOUCH_INFO> {
        self.fingers.iter().find(|f| f.pointerInfo.pointerId == id).copied()
    }

    fn frame(&self, _: u32) -> Option<Vec<POINTER_TOUCH_INFO>> {
        Some(self.fingers.clone())
    }

    fn pen(&self, _: u32) -> Option<POINTER_PEN_INFO> {
        self.pen
    }

    fn to_client(&self, at: POINT) -> POINT {
        POINT { x: at.x - self.corner.x, y: at.y - self.corner.y }
    }

    fn scale(&self) -> f32 {
        self.scale
    }

    fn time(&self) -> u32 {
        self.time
    }
}

impl Glass {
    /// Near the point where the system's milliseconds wrap.
    pub fn new(corner: (i32, i32), scale: f32) -> Self {
        Self {
            pointers: Pointers::default(),
            corner: POINT { x: corner.0, y: corner.1 },
            scale,
            time: u32::MAX - 100,
            frame: 7,
            fingers: Vec::new(),
            pen: None,
        }
    }

    pub fn wait(&mut self, ms: u32) {
        self.time = self.time.wrapping_add(ms);
    }

    fn at(&self, (x, y): (f32, f32)) -> POINT {
        POINT { x: self.corner.x + (x * self.scale).round() as i32, y: self.corner.y + (y * self.scale).round() as i32 }
    }

    fn put(&mut self, id: u32, at: (f32, f32), flags: u32, wide: f32) {
        let p = self.at(at);
        let r = (wide * self.scale / 2.) as i32;
        self.fingers.retain(|f| f.pointerInfo.pointerId != id);
        self.fingers.push(POINTER_TOUCH_INFO {
            pointerInfo: POINTER_INFO {
                pointerType: PT_TOUCH,
                pointerId: id,
                frameId: self.frame,
                pointerFlags: POINTER_FLAGS(flags),
                hwndTarget: HWND::default(),
                ptPixelLocation: p,
                ..Default::default()
            },
            rcContact: RECT { left: p.x - r, top: p.y - r, right: p.x + r, bottom: p.y + r },
            ..Default::default()
        });
    }

    /// One message, handled as the window procedure handles it.
    fn play(&mut self, msg: u32, id: u32, send: Send) -> Option<isize> {
        let taken = self.pointers.message(msg, WPARAM(id as usize), self);
        self.pointers.run(&mut |e| Answer { claimed: send(e) });
        taken
    }

    pub fn down(&mut self, id: u32, at: (f32, f32), send: Send) -> Option<isize> {
        self.lands(id, at, 40., send)
    }

    fn lands(&mut self, id: u32, at: (f32, f32), wide: f32, send: Send) -> Option<isize> {
        self.frame += 1;
        self.wait(16);
        let first = if self.fingers.is_empty() { POINTER_FLAG_PRIMARY.0 } else { 0 };
        self.fingers.iter_mut().for_each(|f| f.pointerInfo.pointerFlags = POINTER_FLAG_INCONTACT);
        self.put(id, at, POINTER_FLAG_DOWN.0 | POINTER_FLAG_INCONTACT.0 | first, wide);
        self.play(WM_POINTERDOWN, id, send)
    }

    /// One report of the screen, which comes as a message for each finger in it.
    pub fn moved(&mut self, moves: &[(u32, (f32, f32))], send: Send) {
        self.frame += 1;
        self.wait(16);
        for (id, at) in moves {
            self.put(*id, *at, POINTER_FLAG_UPDATE.0 | POINTER_FLAG_INCONTACT.0, 40.);
        }
        for (id, _) in moves {
            assert_eq!(self.play(WM_POINTERUPDATE, *id, send), Some(0));
        }
    }

    pub fn up(&mut self, id: u32, at: (f32, f32), send: Send) -> Option<isize> {
        self.frame += 1;
        self.wait(16);
        self.put(id, at, POINTER_FLAG_UP.0, 40.);
        let taken = self.play(WM_POINTERUP, id, send);
        self.fingers.retain(|f| f.pointerInfo.pointerId != id);
        self.play(WM_POINTERCAPTURECHANGED, id, send);
        taken
    }

    pub fn rest(&mut self, ms: u32, send: Send) {
        self.wait(ms);
        self.pointers.tick(self.time);
        self.pointers.run(&mut |e| Answer { claimed: send(e) });
    }

    /// A hand that lies on the screen, wider than any finger.
    pub fn palm(&mut self, id: u32, at: (f32, f32), send: Send) -> Option<isize> {
        self.lands(id, at, 150., send)
    }

    pub fn pen_hovers(&mut self, at: (f32, f32), send: Send) -> Option<isize> {
        self.nib(WM_POINTERUPDATE, HOVER, at, 0, send)
    }

    pub fn pen_down(&mut self, at: (f32, f32), send: Send) -> Option<isize> {
        self.nib(WM_POINTERDOWN, TIP, at, 0, send)
    }

    fn nib(&mut self, msg: u32, flags: u32, at: (f32, f32), pen: u32, send: Send) -> Option<isize> {
        self.wait(16);
        self.pen = Some(POINTER_PEN_INFO {
            pointerInfo: POINTER_INFO {
                pointerType: PT_PEN,
                pointerId: 90,
                pointerFlags: POINTER_FLAGS(flags),
                ptPixelLocation: self.at(at),
                ..Default::default()
            },
            penFlags: pen,
            ..Default::default()
        });
        self.play(msg, 90, send)
    }
}

const HOVER: u32 = POINTER_FLAG_INRANGE.0 | POINTER_FLAG_UPDATE.0;
const TIP: u32 = POINTER_FLAG_INRANGE.0 | POINTER_FLAG_INCONTACT.0;

fn told(e: &PlatformInput) -> Option<String> {
    let xy = |p: gpui::Point<gpui::Pixels>| format!("{:.0},{:.0}", p.x.as_f32(), p.y.as_f32());
    let held = |b: MouseButton| if b == MouseButton::Left { "left" } else { "right" };
    Some(match e {
        PlatformInput::MouseDown(e) => format!("{} down {} x{}", held(e.button), xy(e.position), e.click_count),
        PlatformInput::MouseUp(e) => format!("{} up {}", held(e.button), xy(e.position)),
        PlatformInput::MouseMove(e) if e.pressed_button.is_some() => format!("drag {}", xy(e.position)),
        PlatformInput::Pinch(e) if e.phase == TouchPhase::Moved => format!("pinch {:.2}", e.delta),
        PlatformInput::Scroll(e) if e.touch_phase == TouchPhase::Moved => match e.delta {
            ScrollDelta::Pixels(d) => format!("{} {}", if e.modifiers.shift { "turn" } else { "pan" }, xy(d)),
            ScrollDelta::Lines(_) => return None,
        },
        _ => return None,
    })
}

/// What `play` made GPUI see, over a view that takes drags itself when `claims`.
fn seen(claims: bool, play: impl FnOnce(Send)) -> Vec<String> {
    let mut log = Vec::new();
    play(&mut |e| {
        log.extend(told(&e));
        claims && matches!(e, PlatformInput::TouchDrag(_))
    });
    log
}

#[test]
fn taps_on_a_scaled_monitor_left_of_the_main_one_click_where_they_are() {
    let mut glass = Glass::new((-2560, 120), 1.5);
    let log = seen(false, |send| {
        for _ in 0..2 {
            assert_eq!(glass.down(10, (200., 100.), send), Some(0));
            assert_eq!(glass.up(10, (203., 101.), send), Some(0));
        }
    });
    assert_eq!(log, ["left down 200,100 x1", "left up 200,100", "left down 200,100 x2", "left up 200,100"]);
    assert_eq!(last_pointer(), PointerKind::Touch);
}

#[test]
fn a_finger_drags_past_the_edge_of_the_window() {
    let mut glass = Glass::new((300, 300), 2.);
    let log = seen(true, |send| {
        glass.down(10, (20., 20.), send);
        glass.moved(&[(10, (5., 20.))], send);
        glass.moved(&[(10, (-60., 20.))], send);
        glass.up(10, (-60., 20.), send);
    });
    assert_eq!(log, ["left down 20,20 x1", "drag 5,20", "drag -60,20", "drag -60,20", "left up -60,20"]);
}

#[test]
fn two_fingers_in_one_report_move_the_view_once() {
    let mut glass = Glass::new((0, 0), 1.);
    let log = seen(true, |send| {
        glass.down(10, (100., 100.), send);
        glass.down(11, (200., 100.), send);
        glass.moved(&[(10, (100., 120.)), (11, (200., 120.))], send);
        glass.moved(&[(10, (90., 120.)), (11, (210., 120.))], send);
        glass.up(10, (90., 120.), send);
        glass.up(11, (210., 120.), send);
    });
    assert_eq!(log, ["pan 0,20", "pinch 0.20"]);
    let log = seen(true, |send| {
        for (id, x) in [(12, 100.), (13, 150.), (14, 200.)] {
            glass.down(id, (x, 100.), send);
        }
        glass.moved(&[(12, (100., 130.)), (13, (150., 130.)), (14, (200., 130.))], send);
    });
    assert_eq!(log, ["turn 0,30"]);
}

#[test]
fn a_finger_windows_takes_away_lets_go_and_the_next_one_works() {
    let mut glass = Glass::new((0, 0), 1.);
    let log = seen(true, |send| {
        glass.down(10, (50., 50.), send);
        glass.moved(&[(10, (80., 50.))], send);
        assert_eq!(glass.play(WM_POINTERCAPTURECHANGED, 10, send), Some(0));
        glass.fingers.clear();
        glass.wait(1000);
        // Its end never came, the screen says the next one is the first.
        glass.down(11, (50., 50.), send);
        glass.moved(&[(11, (80., 50.))], send);
        glass.fingers.clear();
        glass.wait(1000);
        glass.down(12, (300., 50.), send);
        glass.up(12, (300., 50.), send);
    });
    let drag = ["left down 50,50 x1", "drag 80,50", "left up 80,50"];
    assert_eq!(log, [&drag[..], &drag, &["left down 300,50 x1", "left up 300,50"]].concat());
}

#[test]
fn a_blocked_window_drops_the_finger_that_still_touches_it() {
    let mut glass = Glass::new((0, 0), 1.);
    let log = seen(true, |send| {
        glass.down(10, (50., 50.), send);
        glass.pointers.cancel(glass.time);
        glass.moved(&[(10, (90., 50.))], send);
        assert_eq!(glass.up(10, (90., 50.), send), Some(0));
    });
    assert!(log.is_empty(), "{log:?}");
}

#[test]
fn a_resting_finger_is_the_right_button_and_a_late_message_is_no_rest() {
    let mut glass = Glass::new((0, 0), 1.);
    let log = seen(false, |send| {
        glass.down(10, (50., 50.), send);
        glass.rest(500, send);
        glass.moved(&[(10, (90., 50.))], send);
        glass.up(10, (90., 50.), send);
    });
    assert_eq!(log, ["right down 50,50 x1", "right up 50,50"]);

    // The app was busy for a second, the messages still say when the finger touched.
    let log = seen(false, |send| {
        glass.frame += 1;
        glass.put(11, (50., 50.), POINTER_FLAG_DOWN.0 | POINTER_FLAG_PRIMARY.0, 40.);
        glass.pointers.message(WM_POINTERDOWN, WPARAM(11), &glass);
        glass.up(11, (50., 50.), send);
    });
    assert_eq!(log, ["left down 50,50 x1", "left up 50,50"]);
}

#[test]
fn a_resting_finger_that_keeps_reporting_opens_the_menu_before_it_lifts() {
    let mut glass = Glass::new((0, 0), 1.);
    let log = seen(false, |send| {
        glass.down(10, (50., 50.), send);
        for k in 0..40 {
            glass.moved(&[(10, (50. + (k % 2) as f32, 50.))], send);
        }
    });
    assert_eq!(log, ["right down 50,50 x1", "right up 50,50"]);
}

#[test]
fn messages_within_an_event_wait_for_it() {
    let mut glass = Glass::new((0, 0), 1.);
    glass.down(10, (50., 50.), &mut |_| false);
    let mut log = Vec::new();
    let mut inner = Glass::new((0, 0), 1.);
    inner.put(11, (90., 90.), POINTER_FLAG_DOWN.0 | POINTER_FLAG_INCONTACT.0, 40.);
    inner.time = glass.time;
    glass.put(10, (50., 50.), POINTER_FLAG_UP.0, 40.);
    assert_eq!(glass.pointers.message(WM_POINTERUP, WPARAM(10), &glass), Some(0));
    glass.pointers.run(&mut |e| {
        log.extend(told(&e));
        if matches!(e, PlatformInput::MouseDown(_)) && log.len() == 1 {
            // A press that opens a file dialog runs a message loop of its own.
            assert_eq!(glass.pointers.message(WM_POINTERDOWN, WPARAM(11), &inner), Some(0));
            assert!(glass.pointers.run(&mut |_| panic!("nested")).is_none());
            inner.put(11, (90., 90.), POINTER_FLAG_UP.0, 40.);
            glass.pointers.message(WM_POINTERUP, WPARAM(11), &inner);
            log.push("dialog".into());
        }
        Answer::default()
    });
    assert_eq!(log, ["left down 50,50 x1", "dialog", "left up 50,50", "left down 90,90 x1", "left up 90,90"]);
}

#[test]
fn a_tap_with_ctrl_held_is_a_ctrl_click_and_two_fingers_still_pan() {
    let mut glass = Glass::new((0, 0), 1.);
    let (mut clicks, mut scrolls) = (Vec::new(), 0);
    let mut send = |e| {
        match with_keys(e, Modifiers::control()) {
            PlatformInput::MouseDown(e) => clicks.push(e.modifiers),
            PlatformInput::MouseUp(e) => clicks.push(e.modifiers),
            PlatformInput::MouseExited(e) => assert!(e.modifiers.control, "the key is still held"),
            PlatformInput::Scroll(e) => {
                assert_eq!(e.modifiers, Modifiers::default());
                scrolls += 1;
            }
            _ => {}
        }
        true
    };
    glass.down(10, (50., 50.), &mut send);
    glass.up(10, (50., 50.), &mut send);
    glass.down(11, (100., 100.), &mut send);
    glass.down(12, (200., 100.), &mut send);
    glass.moved(&[(11, (100., 130.)), (12, (200., 130.))], &mut send);
    assert_eq!((clicks, scrolls), (vec![Modifiers::control(); 2], 2));
}

#[test]
fn a_second_window_has_fingers_of_its_own() {
    let (mut main, mut panel) = (Glass::new((0, 0), 1.), Glass::new((1000, 0), 2.));
    let log = seen(true, |send| {
        main.down(10, (50., 50.), send);
        main.moved(&[(10, (80., 50.))], send);
        // The panel hears of the finger as it passes over it, and leaves it to Windows.
        panel.put(10, (5., 5.), POINTER_FLAG_UPDATE.0 | POINTER_FLAG_INCONTACT.0, 40.);
        assert_eq!(panel.play(WM_POINTERUPDATE, 10, send), None);
        panel.fingers.clear();
        panel.down(11, (30., 30.), send);
        panel.up(11, (30., 30.), send);
        main.up(10, (80., 50.), send);
    });
    assert_eq!(
        log,
        ["left down 50,50 x1", "drag 80,50", "left down 30,30 x1", "left up 30,30", "drag 80,50", "left up 80,50"]
    );
}

#[test]
fn a_mouse_and_a_touchpad_stay_with_windows() {
    let mut glass = Glass::new((0, 0), 1.);
    for id in [1, 2] {
        for msg in [WM_POINTERDOWN, WM_POINTERUPDATE, WM_POINTERUP, WM_POINTERCAPTURECHANGED] {
            assert_eq!(glass.play(msg, id, &mut |_| panic!("sent")), None);
        }
    }
    assert!(!glass.pointers.echoes(PointerKind::Mouse, glass.time));
}

#[test]
fn a_mouse_message_made_of_a_handled_finger_is_an_echo() {
    let mut glass = Glass::new((0, 0), 1.);
    assert!(!glass.pointers.echoes(PointerKind::Touch, glass.time), "no pointer message came, the mouse path stands");
    glass.down(10, (50., 50.), &mut |_| false);
    glass.up(10, (50., 50.), &mut |_| false);
    assert!(glass.pointers.echoes(PointerKind::Touch, glass.time.wrapping_add(300)));
    assert!(!glass.pointers.echoes(PointerKind::Pen, glass.time));
    assert!(!glass.pointers.echoes(PointerKind::Touch, glass.time.wrapping_add(3000)));
}

#[test]
fn a_palm_beside_the_pen_is_held_back() {
    let mut glass = Glass::new((0, 0), 1.5);
    let log = seen(true, |send| {
        assert_eq!(glass.pen_hovers((200., 200.), send), None, "the pen stays with Windows");
        assert_eq!(glass.palm(10, (300., 300.), send), Some(0));
        glass.moved(&[(10, (330., 330.))], send);
        glass.up(10, (330., 330.), send);

        // The hand comes first and the pen lands beside it.
        glass.down(11, (300., 300.), send);
        glass.moved(&[(11, (300., 340.))], send);
        glass.pen_down((200., 200.), send);
        glass.moved(&[(11, (300., 380.))], send);
        glass.down(12, (350., 300.), send);
        glass.up(12, (350., 300.), send);
        glass.up(11, (300., 380.), send);

        glass.nib(WM_POINTERUP, POINTER_FLAG_INRANGE.0, (200., 200.), 0, send);
        glass.down(13, (60., 60.), send);
        glass.up(13, (60., 60.), send);
    });
    assert_eq!(log, ["left down 300,300 x1", "drag 300,340", "left up 300,340", "left down 60,60 x1", "left up 60,60"]);
}

#[test]
fn a_screen_that_tells_palms_is_believed() {
    let mut glass = Glass::new((0, 0), 1.);
    let sure = POINTER_FLAG_CONFIDENCE.0;
    let log = seen(true, |send| {
        glass.put(10, (50., 50.), POINTER_FLAG_DOWN.0 | POINTER_FLAG_INCONTACT.0 | sure, 40.);
        glass.play(WM_POINTERDOWN, 10, send);
        glass.moved(&[(10, (90., 50.))], send);
        glass.up(10, (90., 50.), send);
    });
    assert!(log.is_empty(), "it was no finger after all, {log:?}");
}

#[test]
fn the_pen_says_which_end_it_shows() {
    let mut glass = Glass::new((0, 0), 1.);
    let ends = [(0, PointerKind::Pen), (PEN_FLAG_INVERTED, PointerKind::Eraser), (PEN_FLAG_BARREL, PointerKind::Pen)];
    for (flags, end) in ends {
        for (msg, state) in [(WM_POINTERUPDATE, HOVER), (WM_POINTERDOWN, TIP), (WM_POINTERUPDATE, TIP)] {
            assert_eq!(glass.nib(msg, state, (10., 10.), flags, &mut |_| panic!("sent")), None);
            assert_eq!((last_pointer(), glass.pointers.end_of(PointerKind::Pen)), (end, end));
        }
        // Windows makes the press of a quick tap after the pen is up.
        glass.nib(WM_POINTERUP, 0, (10., 10.), 0, &mut |_| false);
        assert_eq!(glass.pointers.end_of(PointerKind::Pen), end);
    }
    assert_eq!(glass.pointers.end_of(PointerKind::Mouse), PointerKind::Mouse);
}
