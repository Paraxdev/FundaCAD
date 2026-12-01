use gpui::SharedString;

use super::ToolChrome;
use crate::shell::rail::Button;

/// The chip's key caps, the start key then Esc, "E Esc", as the rail's key chips split them.
pub fn keys(c: &ToolChrome) -> SharedString {
    match &c.key {
        Some(k) => format!("{k} Esc").into(),
        None => "Esc".into(),
    }
}

/// The head of the rail while a tool runs, FundaCAD 1's running-tool RailButton, lit, a click cancels the tool.
pub(in crate::shell) fn head(c: &ToolChrome, glyph: impl Into<SharedString>) -> Button {
    Button {
        id: "running-tool".into(),
        glyph: glyph.into(),
        label: c.name.clone(),
        sub: None,
        keys: Some(keys(c)),
        lit: true,
        menu: false,
        muted: false,
        keep_sub: true,
    }
}

#[cfg(test)]
#[path = "chip_tests.rs"]
mod tests;
