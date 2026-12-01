use gpui::SharedString;

use super::ToolChrome;
use crate::shell::rail::Button;

/// The head of the rail while a tool runs, FundaCAD 1's running-tool RailButton, lit, a click cancels the tool. Its
/// only key is Esc, the start key is the pill's.
pub(in crate::shell) fn head(c: &ToolChrome, glyph: impl Into<SharedString>) -> Button {
    Button {
        id: "running-tool".into(),
        glyph: glyph.into(),
        label: c.name.clone(),
        sub: None,
        keys: Some("Esc".into()),
        lit: true,
        menu: false,
        muted: false,
        keep_sub: true,
    }
}

#[cfg(test)]
#[path = "chip_tests.rs"]
mod tests;
