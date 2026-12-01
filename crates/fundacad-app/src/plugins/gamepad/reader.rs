//! The pad thread: gilrs polls the controllers off the UI thread and leaves the newest state of the chosen pad here.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gilrs::{Axis, Button, GamepadId, Gilrs};

use super::super::device_tick::Wake;
use super::config::{is_three_d_mouse, BUTTONS};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pad {
    pub name: Option<String>,
    /// Left x, left y, right x, right y, down and right positive as the browser's standard layout has them.
    pub axes: [f32; 4],
    pub triggers: [f32; 2],
    pub down: [bool; BUTTONS],
    /// Buttons pressed since the UI last took them, so a tap between two of its frames still counts.
    pub tapped: [bool; BUTTONS],
}

pub type Handle = Arc<Mutex<Pad>>;

pub fn lock(h: &Handle) -> MutexGuard<'_, Pad> {
    h.lock().unwrap_or_else(|e| e.into_inner())
}

static WANTED: AtomicBool = AtomicBool::new(false);
static ALIVE: Mutex<bool> = Mutex::new(false);

/// The longest wait for an event, so a stop is felt.
const IDLE: Duration = Duration::from_millis(250);

fn alive() -> MutexGuard<'static, bool> {
    ALIVE.lock().unwrap_or_else(|e| e.into_inner())
}

/// The standard layout's button order.
const ORDER: [Button; BUTTONS] = [
    Button::South,
    Button::East,
    Button::West,
    Button::North,
    Button::LeftTrigger,
    Button::RightTrigger,
    Button::LeftTrigger2,
    Button::RightTrigger2,
    Button::Select,
    Button::Start,
    Button::LeftThumb,
    Button::RightThumb,
    Button::DPadUp,
    Button::DPadDown,
    Button::DPadLeft,
    Button::DPadRight,
    Button::Mode,
];

pub fn start(h: Handle, wake: Wake) {
    WANTED.store(true, Ordering::SeqCst);
    let mut is_alive = alive();
    if *is_alive {
        return;
    }
    *is_alive = true;
    drop(is_alive);
    let spawned = std::thread::Builder::new().name("gamepad".into()).spawn(move || loop {
        run(&h, &wake);
        *lock(&h) = Pad::default();
        // Checked again under the lock, or a start arriving while this thread winds down would leave nothing reading.
        let mut is_alive = alive();
        if !WANTED.load(Ordering::SeqCst) {
            *is_alive = false;
            return;
        }
    });
    if let Err(e) = spawned {
        log::warn!("[gamepad] the pad thread did not start: {e}");
        *alive() = false;
    }
}

pub fn stop() {
    WANTED.store(false, Ordering::SeqCst);
}

fn run(h: &Handle, wake: &Wake) {
    let (mut g, blocks) = match Gilrs::new() {
        Ok(g) => (g, true),
        // The stand in answers a blocking wait at once.
        Err(gilrs::Error::NotImplemented(g)) => (g, false),
        Err(e) => {
            log::warn!("[gamepad] no controller backend: {e}");
            while WANTED.load(Ordering::SeqCst) {
                std::thread::sleep(IDLE);
            }
            return;
        }
    };
    while WANTED.load(Ordering::SeqCst) {
        let mut next = if blocks {
            g.next_event_blocking(Some(IDLE))
        } else {
            std::thread::sleep(IDLE);
            g.next_event()
        };
        let came = next.is_some();
        let mut taps = Vec::new();
        while let Some(ev) = next {
            match ev.event {
                gilrs::EventType::Connected => {
                    let p = g.gamepad(ev.id);
                    log::info!("[gamepad] connected: {} ({:?}:{:?})", p.name(), p.vendor_id(), p.product_id());
                }
                gilrs::EventType::ButtonPressed(b, _) => {
                    if let Some(i) = ORDER.iter().position(|o| *o == b) {
                        taps.push((ev.id, i));
                    }
                }
                _ => {}
            }
            next = g.next_event();
        }
        let (id, mut pad) = pick(&g);
        {
            let mut shared = lock(h);
            pad.tapped = shared.tapped;
            for (_, i) in taps.into_iter().filter(|t| Some(t.0) == id) {
                pad.tapped[i] = true;
            }
            *shared = pad;
        }
        if came {
            super::super::device_tick::wake(wake);
        }
    }
}

fn pick(g: &Gilrs) -> (Option<GamepadId>, Pad) {
    let chosen = g
        .gamepads()
        .filter(|(_, p)| p.is_connected() && !is_three_d_mouse(p.name(), p.vendor_id(), p.product_id()))
        .min_by_key(|(_, p)| {
            !matches!(p.mapping_source(), gilrs::MappingSource::SdlMappings | gilrs::MappingSource::Driver)
        });
    let Some((id, p)) = chosen else { return (None, Pad::default()) };
    let value = |b: Button| p.button_data(b).map_or(0.0, |d| d.value());
    let pad = Pad {
        name: Some(p.name().to_string()),
        axes: [
            p.value(Axis::LeftStickX),
            -p.value(Axis::LeftStickY),
            p.value(Axis::RightStickX),
            -p.value(Axis::RightStickY),
        ],
        triggers: [value(Button::LeftTrigger2), value(Button::RightTrigger2)],
        down: ORDER.map(|b| p.is_pressed(b)),
        tapped: [false; BUTTONS],
    };
    (Some(id), pad)
}
