//! The face drag's snapping, its Esc, and the question it asks when the size it drags follows an expression that rests
//! on more than one parameter.

use gpui::*;

use super::{Push, Viewport};
use crate::i18n::{self, tr};
use crate::plastic::snap::{self, Snapped, Snaps};
use crate::plastic::{Driver, Grip, Motion};

const SNAP_REACH_PX: f32 = 6.0;
/// The menu opens down and right of the press, so it does not cover the face.
const MENU_OFFSET: f32 = 16.0;

/// The parameters a face drag could change, asked before it starts.
#[derive(Clone, Debug, PartialEq)]
pub struct FreeChoice {
    pub at: Point<Pixels>,
    /// The parameter the face's size reads.
    pub target: String,
    pub names: Vec<String>,
}

impl EventEmitter<FreeChoice> for Viewport {}

fn number(v: f64) -> String {
    format!("{}", (v * 1000.0).round() / 1000.0 + 0.0)
}

/// What the held face is changing and to what, with what it snapped to.
pub(super) fn readout(p: &Push, doc: Option<&fundacad_client::Doc>) -> String {
    let unit = if p.grip.motion == Motion::Turn { "°" } else { " mm" };
    let mut line = format!("{} {}{unit}", p.grip.label(), number(p.value));
    if let Driver::Free { name, target, .. } = &p.grip.driver {
        let now = doc.and_then(|d| d.get("paramDefs")?.get(name)?.get("value")?.as_f64());
        line = format!("{target} {}{unit}", number(p.value));
        if let Some(v) = now {
            line.push_str(&format!(" ({name} {})", number(v)));
        }
    }
    match p.snapped {
        Some(Snapped::Face) => format!("{line} · {}", i18n::t("viewport.push.snapFace")),
        Some(Snapped::Grid) => format!("{line} · {}", i18n::t("viewport.push.snapGrid")),
        _ => line,
    }
}

/// The hover line for a face whose drag has to ask first.
pub(super) fn asking(g: &Grip) -> String {
    let (target, names) = g.ask().unwrap_or_default();
    tr!("viewport.push.ask", name = target, vars = names.join(", "))
}

impl Viewport {
    /// What the drag of `grip`'s face grabbed at `at` and pushed along `axis` snaps to.
    pub(super) fn push_snaps(&self, grip: &Grip, at: glam::Vec3, axis: glam::Vec3) -> Snaps {
        let per_px = self.world_per_px(at).unwrap_or(0.0);
        let step = snap::step(per_px as f64 * grip.rate);
        if grip.motion != Motion::Slide {
            return Snaps { step, ..Default::default() };
        }
        let square = |n: glam::Vec3| n.dot(axis).abs() >= 0.999;
        let offsets = self
            .scene
            .bodies
            .iter()
            .flat_map(|b| b.vertices.iter().filter(|v| square(v.normal())).map(|v| v.position().dot(axis)));
        Snaps {
            step,
            planes: snap::planes(offsets),
            grid: snap::grid_along(axis, self.grid_step_mm() as f32),
            reach: per_px * SNAP_REACH_PX,
        }
    }

    /// Asks which parameter `grip`'s drag should change, when that is open. True when it asked and the drag waits.
    pub(super) fn ask_free(&mut self, grip: &Grip, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some((target, names)) = grip.ask() else { return false };
        let at = position + point(px(MENU_OFFSET), px(MENU_OFFSET));
        cx.emit(FreeChoice { at, target: target.to_string(), names: names.to_vec() });
        self.picking.pressed = None;
        true
    }

    /// Drags of faces whose size reads `target` change `name` from now on.
    pub fn choose_free(&mut self, target: &str, name: &str, cx: &mut Context<Self>) {
        self.free_picks.insert(target.to_string(), name.to_string());
        self.hover = None;
        self.say(tr!("viewport.push.chosen", name = target, var = name), cx);
    }

    pub(super) fn push_key(&mut self, e: &KeyDownEvent, cx: &mut Context<Self>) -> bool {
        if e.keystroke.key != "escape" || !self.push_escape(cx) {
            return false;
        }
        cx.stop_propagation();
        true
    }

    /// Esc while a face is held puts the document back as it was before the drag, with no undo step.
    pub(super) fn push_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(p) = self.push.take_if(|p| !p.released) else { return false };
        if let Some(session) = self.session.as_mut().filter(|s| s.doc != p.before) {
            let before = p.before;
            if let Err(why) = session.edit(move |d| {
                d.clone_from(&before);
                Ok(())
            }) {
                log::info!("the cancelled face drag did not go back: {why}");
            }
            self.changes += 1;
        }
        self.mask_revision += 1;
        self.hover = None;
        self.show_built();
        self.say(i18n::t("viewport.push.cancelled"), cx);
        true
    }
}
