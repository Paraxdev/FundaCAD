//! The radial menu's settings, FundaCAD 1's FundaCAD.Navigation plugin: off by default, on its key (W) and a mouse
//! trigger, and the commands each context shows. The trigger's place in the mouse table is the plugin's.

#[cfg(test)]
#[path = "radial_tests.rs"]
mod tests;

use gpui::App;
use serde::Deserialize;

use crate::settings;

const ON_KEY: &str = "radialMenu";
const DRAG_KEY: &str = "radialDrag";
const ITEMS_KEY: &str = "radialItems";

pub use crate::plugins::navigation::table::RadialDrag as Drag;

/// Off with the Mouse and keys plugin, as the ring is its own.
pub fn on() -> bool {
    crate::plugins::on_now(crate::plugins::navigation::ID) && settings::read(ON_KEY).unwrap_or(false)
}

pub fn drag() -> Drag {
    Drag::parse(settings::read::<String>(DRAG_KEY).as_deref())
}

pub fn set_on(on: bool, cx: &mut App) {
    settings::write(ON_KEY, &on);
    cx.refresh_windows();
}

pub fn set_drag(d: Drag, cx: &mut App) {
    settings::write(DRAG_KEY, &d.id());
    cx.refresh_windows();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Situation {
    Model,
    Selection,
    Sketch,
}

pub fn context_of(sketching: bool, selected: usize) -> Situation {
    match (sketching, selected) {
        (true, _) => Situation::Sketch,
        (false, 0) => Situation::Model,
        _ => Situation::Selection,
    }
}

/// FundaCAD 1's DEFAULT_CONFIG.items, its sketch "extrude" (Finish & Extrude) as FundaCAD 2's sketch-extrude.
pub fn defaults(c: Situation) -> Vec<String> {
    let ids: &[&str] = match c {
        Situation::Model => {
            &["sketch", "extrude", "presspull", "measure", "fit", "reset-camera", "toggle-wireframe", "show-all-bodies"]
        }
        Situation::Selection => &["fillet", "chamfer", "move", "presspull", "split", "hide-selected", "measure", "fit"],
        Situation::Sketch => &["line", "rectangle", "circle", "arc", "dimension", "trim", "offset", "sketch-extrude"],
    };
    ids.iter().map(|s| s.to_string()).collect()
}

#[derive(Default, Deserialize)]
struct Stored {
    model: Option<Vec<String>>,
    selection: Option<Vec<String>>,
    sketch: Option<Vec<String>>,
}

/// The stored list for `c`, the default where it is missing or not a list of strings.
pub fn items_from(stored: Option<serde_json::Value>, c: Situation) -> Vec<String> {
    let s: Stored = stored.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default();
    let list = match c {
        Situation::Model => s.model,
        Situation::Selection => s.selection,
        Situation::Sketch => s.sketch,
    };
    list.unwrap_or_else(|| defaults(c))
}

pub fn items(c: Situation) -> Vec<String> {
    items_from(settings::read(ITEMS_KEY), c)
}
