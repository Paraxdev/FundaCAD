//! Whether the size of what is selected shows beside the selection count.

use std::cell::Cell;

use gpui::App;

use crate::settings;

#[cfg(test)]
#[path = "quick_measure_tests.rs"]
mod tests;

const KEY: &str = "quickMeasure";

// Note: per thread, as direct_edit.rs's, so tests running side by side keep their own.
thread_local! {
    static ON: Cell<bool> = const { Cell::new(true) };
}

pub fn on() -> bool {
    ON.get()
}

pub fn put(on: bool) {
    ON.set(on);
}

pub fn apply() {
    put(settings::read::<bool>(KEY).unwrap_or(true));
}

pub fn set(on: bool, cx: &mut App) {
    settings::write(KEY, &on);
    put(on);
    cx.refresh_windows();
}
