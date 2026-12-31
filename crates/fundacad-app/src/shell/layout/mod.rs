//! How the person arranged the workspace: the one model every panel reads its place from. What differs from the
//! default is saved with the settings, never with a document, and read back field by field.

mod edge;
#[cfg(test)]
#[path = "layout_tests.rs"]
mod tests;

use std::cell::{Cell, RefCell};

use gpui::*;
#[cfg(feature = "shot")]
use serde_json::json;
use serde_json::{Map, Value};

pub(super) use edge::{cancel, listen};
pub(crate) use edge::{edge, Edge};

use super::params::place::{LEFT_CLEAR, RIGHT_CLEAR};
use crate::settings;
use crate::theme::FLOAT_GAP;

const KEY: &str = "shell.layout";
/// What stays free between the panels at both sides, the tool rail and the view controls counted in.
const MIDDLE: f32 = 640.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Items,
    History,
    /// The sketch palette, which takes History's place.
    Sketch,
    Render,
    Parameters,
    Stress,
    Plugins,
}

struct Spec {
    key: &'static str,
    label: &'static str,
    width: f32,
    least: f32,
    most: f32,
}

impl Part {
    pub(super) const ALL: [Part; 7] =
        [Part::Items, Part::History, Part::Sketch, Part::Render, Part::Parameters, Part::Stress, Part::Plugins];

    fn spec(self) -> Spec {
        let of = |key, label, width, least, most| Spec { key, label, width, least, most };
        match self {
            Part::Items => of("items", "items.title", super::items::WIDTH, 220., 560.),
            Part::History => of("history", "history.title", super::history::WIDTH, 230., 560.),
            Part::Sketch => of("sketch", "sketchPalette.title", super::sketch::WIDTH, 240., 560.),
            Part::Render => of("render", "layout.part.render", super::render_dock::DOCK_W, 280., 640.),
            Part::Parameters => of("parameters", "tool.parameters", super::params::place::MAX_W, 360., 1200.),
            Part::Stress => of("stress", "stress.frame.title", super::stress::PANEL_W, 300., 640.),
            Part::Plugins => of("plugins", "layout.part.plugin", crate::ui::tokens::PLUGIN_PANEL_W, 300., 800.),
        }
    }

    pub(super) fn key(self) -> &'static str {
        self.spec().key
    }

    pub(super) fn name(self) -> String {
        crate::i18n::t(self.spec().label)
    }

    pub(crate) fn default_width(self) -> f32 {
        self.spec().width
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Spot {
    /// None for the default width.
    width: Option<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Layout {
    spots: [Spot; 7],
}

impl Layout {
    /// A field that does not read is left at its default, the others still count.
    fn read(saved: &Value) -> Self {
        let mut l = Self::default();
        for part in Part::ALL {
            let spec = part.spec();
            let width = saved.get(spec.key).and_then(|s| s.get("width")).and_then(Value::as_f64).map(|w| w as f32);
            l.spots[part as usize].width = width.map(|w| w.clamp(spec.least, spec.most)).filter(|w| *w != spec.width);
        }
        l
    }

    fn write(&self) -> Value {
        let mut out = Map::new();
        for part in Part::ALL {
            let mut spot = Map::new();
            if let Some(w) = self.spots[part as usize].width {
                spot.insert("width".into(), w.into());
            }
            if !spot.is_empty() {
                out.insert(part.key().into(), spot.into());
            }
        }
        out.into()
    }

    fn set_width(&mut self, part: Part, width: f32) {
        let spec = part.spec();
        let width = width.round().clamp(spec.least, spec.most);
        self.spots[part as usize].width = (width != spec.width).then_some(width);
    }
}

thread_local! {
    /// What is being dragged, not saved before it is let go.
    static LIVE: Cell<Option<Layout>> = const { Cell::new(None) };
    static SAVED: RefCell<Option<(u64, Layout)>> = const { RefCell::new(None) };
    static WINDOW_W: Cell<f32> = const { Cell::new(0.) };
    static SKETCHING: Cell<bool> = const { Cell::new(false) };
}

/// Before the panels of a frame draw.
pub(super) fn begin(window: &Window, sketching: bool) {
    let safe = crate::ui::compact::now().safe;
    WINDOW_W.set(window.viewport_size().width.as_f32() - safe.left - safe.right);
    SKETCHING.set(sketching);
}

pub(crate) fn now() -> Layout {
    if let Some(l) = LIVE.get() {
        return l;
    }
    let version = settings::version();
    SAVED.with_borrow_mut(|saved| match saved {
        Some((of, l)) if *of == version => *l,
        _ => {
            let l = settings::read::<Value>(KEY).map(|v| Layout::read(&v)).unwrap_or_default();
            *saved = Some((version, l));
            l
        }
    })
}

fn save(l: Layout) {
    LIVE.set(None);
    if l == Layout::default() {
        settings::remove(&[KEY]);
    } else {
        settings::write(KEY, &l.write());
    }
}

/// `items.width=400,history.width=230` as the settings file would hold it.
#[cfg(feature = "shot")]
pub(crate) fn shot(spec: &str) {
    let mut out = json!({});
    for (field, value) in spec.split(',').filter_map(|f| f.trim().split_once('=')) {
        let (part, field) = field.split_once('.').unwrap_or(("", field));
        let value = value.parse::<f64>().map_or_else(|_| json!(value), |n| json!(n));
        match part {
            "" => out[field] = value,
            _ => out[part][field] = value,
        }
    }
    save(Layout::read(&out));
}

fn change(edit: impl FnOnce(&mut Layout)) {
    let mut l = now();
    edit(&mut l);
    save(l);
}

/// The widest a docked panel may be in this window, its default width even when that crowds the view.
fn room(part: Part) -> f32 {
    let stage = match part {
        Part::Render => WINDOW_W.get(),
        _ => WINDOW_W.get() - super::render_dock::reserved(),
    };
    ((stage - MIDDLE) / 2.).max(part.default_width())
}

/// The widest the edge of a docked panel lets it be in this window.
pub(super) fn most(part: Part) -> f32 {
    part.spec().most.min(room(part))
}

/// A docked card with its edge beside it, as a card clips what leaves it.
pub(crate) fn wrap(card: Div, edge: AnyElement) -> Div {
    div().relative().max_h_full().flex().flex_col().child(card.min_h_0()).child(edge)
}

/// How wide `part` is now. A docked panel gives way in a narrower window and has its width back in a wider one.
pub(crate) fn width(part: Part) -> f32 {
    let spec = part.spec();
    let wanted = now().spots[part as usize].width.unwrap_or(spec.width);
    match part {
        Part::Items | Part::History | Part::Sketch | Part::Render => wanted.min(room(part)),
        Part::Parameters | Part::Stress | Part::Plugins => wanted,
    }
}

/// What the Items card and the rail with its labels take off the left of the stage.
pub(crate) fn left_clear() -> f32 {
    LEFT_CLEAR + width(Part::Items) - Part::Items.default_width()
}

/// What the History card and the view controls take off the right of the stage.
pub(crate) fn right_clear() -> f32 {
    let history = Part::History.default_width();
    RIGHT_CLEAR
        + match SKETCHING.get() {
            true => (width(Part::Sketch) - history).max(0.),
            false => width(Part::History) - history,
        }
}

/// The right inset, the width and the most width of a panel left of the right column in a stage `stage_w` wide, over
/// that column when the stage is too narrow for both.
pub(crate) fn beside(part: Part, stage_w: f32) -> (f32, f32, f32) {
    let (wanted, clear) = (width(part), right_clear());
    let free = stage_w - clear - FLOAT_GAP;
    if free >= wanted.min(part.default_width()) {
        return (clear, wanted.min(free), free);
    }
    let most = (stage_w - 2. * FLOAT_GAP).max(200.);
    (FLOAT_GAP, wanted.min(most), most)
}
