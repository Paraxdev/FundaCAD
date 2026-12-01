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
static ALIVE: Mutex<bool> = Mutex::new(false);

const POLL: Duration = Duration::from_millis(8);
/// With no pad there is nothing to be quick for.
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

pub fn start(h: Handle) {
    WANTED.store(true, Ordering::SeqCst);
    let mut is_alive = alive();
    if *is_alive {
        return;
    }
    *is_alive = true;
    drop(is_alive);
    let spawned = std::thread::Builder::new().name("gamepad".into()).spawn(move || loop {
        run(&h);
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

fn run(h: &Handle) {
    let mut g = match Gilrs::new() {
        Ok(g) => g,
        Err(gilrs::Error::NotImplemented(g)) => g,
        Err(e) => {
            log::warn!("[gamepad] no controller backend: {e}");
            while WANTED.load(Ordering::SeqCst) {
                std::thread::sleep(IDLE);
            }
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
        let pad = pick(&g);
        let wait = if pad.name.is_some() { POLL } else { IDLE };
        *lock(h) = pad;
        std::thread::sleep(wait);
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
