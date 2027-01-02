//! Comfortable text, FundaCAD 1's comfortableText.ts: the line, letter and word spacing of WCAG 1.4.12 on all text.

#[cfg(test)]
#[path = "comfort_tests.rs"]
mod tests;

use gpui::{App, TextSpacing};

pub const KEY: &str = "a11y.comfortableText";

pub fn on() -> bool {
    crate::settings::read(KEY).unwrap_or(false)
}

/// Spaces the text as stored.
pub fn apply(cx: &mut App) {
    let on = on();
    crate::theme::set_open_lines(on);
    cx.text_system().set_spacing(if on { TextSpacing { letter: 0.12, word: 0.16 } } else { TextSpacing::default() });
    cx.refresh_windows();
}
