//! Android lets no app read a HID device by its node, so a 3D mouse is never found.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use super::config::Motion;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code, reason = "the reader elsewhere gives these")]
pub enum Hint {
    Absent,
    Refused,
    Flatpak,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DeviceBlocked {
    pub name: String,
    pub detail: String,
    pub hint: Option<Hint>,
}

#[derive(Default)]
pub struct Shared {
    pub motion: Motion,
    pub at: Option<Instant>,
    pub mask: u32,
    pub pressed: u32,
    pub wake: Option<super::super::device_tick::Wake>,
    pub device: Option<String>,
    pub blocked: Option<DeviceBlocked>,
}

pub type Handle = Arc<Mutex<Shared>>;

pub fn lock(h: &Handle) -> MutexGuard<'_, Shared> {
    h.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn start(_shared: Handle) {}

pub fn stop() {}

pub fn blocked_hint(_flatpak: bool, _daemon: Option<Hint>) -> Option<Hint> {
    None
}

pub fn in_flatpak() -> bool {
    false
}
