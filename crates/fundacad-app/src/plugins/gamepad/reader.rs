//! The pad thread: gilrs polls the controllers off the UI thread and leaves the newest state of the chosen pad here.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use gilrs::{Axis, Button, Gilrs};

use super::config::{is_three_d_mouse, BUTTONS};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pad {
    pub name: Option<String>,
    /// Left x, left y, right x, right y, down and right positive as the browser's standard layout has them.
    pub axes: [f32; 4],
    pub triggers: [f32; 2],
    pub down: [bool; BUTTONS],
}

pub type Handle = Arc<Mutex<Pad>>;

pub fn lock(h: &Handle) -> MutexGuard<'_, Pad> {
    h.lock().unwrap_or_else(|e| e.into_inner())
}

static WANTED: AtomicBool = AtomicBool::new(false);
static ALIVE: AtomicBool = AtomicBool::new(false);

const POLL: Duration = Duration::from_millis(8);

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

pub fn start(h: Handle) {
    WANTED.store(true, Ordering::SeqCst);
    if ALIVE.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new().name("gamepad".into()).spawn(move || {
        run(&h);
        *lock(&h) = Pad::default();
        ALIVE.store(false, Ordering::SeqCst);
    });
    if spawned.is_err() {
        ALIVE.store(false, Ordering::SeqCst);
    }
}

pub fn stop() {
    WANTED.store(false, Ordering::SeqCst);
}

fn run(h: &Handle) {
    let mut g = match Gilrs::new() {
        Ok(g) => g,
        Err(gilrs::Error::NotImplemented(g)) => g,
        Err(e) => {
            log::warn!("[gamepad] no controller backend: {e}");
            return;
        }
    };
    while WANTED.load(Ordering::SeqCst) {
        while let Some(ev) = g.next_event() {
            if let gilrs::EventType::Connected = ev.event {
                let p = g.gamepad(ev.id);
                log::info!("[gamepad] connected: {} ({:?}:{:?})", p.name(), p.vendor_id(), p.product_id());
            }
        }
        *lock(h) = pick(&g);
        std::thread::sleep(POLL);
    }
}

fn pick(g: &Gilrs) -> Pad {
    let chosen = g
        .gamepads()
        .filter(|(_, p)| p.is_connected() && !is_three_d_mouse(p.name(), p.vendor_id(), p.product_id()))
        .min_by_key(|(_, p)| {
            !matches!(p.mapping_source(), gilrs::MappingSource::SdlMappings | gilrs::MappingSource::Driver)
        });
    let Some((_, p)) = chosen else { return Pad::default() };
    let value = |b: Button| p.button_data(b).map_or(0.0, |d| d.value());
    Pad {
        name: Some(p.name().to_string()),
        axes: [
            p.value(Axis::LeftStickX),
            -p.value(Axis::LeftStickY),
            p.value(Axis::RightStickX),
            -p.value(Axis::RightStickY),
        ],
        triggers: [value(Button::LeftTrigger2), value(Button::RightTrigger2)],
        down: ORDER.map(|b| p.is_pressed(b)),
    }
}
