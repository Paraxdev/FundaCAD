use gpui::*;

use super::{OverlayKind, Push, Viewport};
use crate::i18n::{self, tr};
use crate::plastic::snap::{self, Snapped, Snaps};
use crate::plastic::{Driver, Grip, Motion};

const SNAP_REACH_PX: f32 = 6.0;
/// The menu opens down and right of the press, so it does not cover the face.
const MENU_OFFSET: f32 = 16.0;

#[derive(Clone, Debug, PartialEq)]
pub struct FreeChoice {
    pub at: Point<Pixels>,
    pub target: String,
    pub names: Vec<String>,
}

impl EventEmitter<FreeChoice> for Viewport {}

fn number(v: f64) -> String {
    format!("{}", (v * 1000.0).round() / 1000.0 + 0.0)
}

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

pub(super) fn asking(g: &Grip) -> String {
    let (target, names) = g.ask().unwrap_or_default();
    tr!("viewport.push.ask", name = target, vars = names.join(", "))
}

impl Viewport {
    pub(super) fn push_snaps(&self, grip: &Grip, at: glam::Vec3, axis: glam::Vec3) -> Snaps {
        let per_px = self.world_per_px(at).unwrap_or(0.0);
        let step = snap::step(per_px as f64 * grip.rate);
        if grip.motion != Motion::Slide {
            return Snaps { step, ..Default::default() };
        }
        // Tight, so a curved face near its pole adds no plane.
        let square = |n: glam::Vec3| n.dot(axis).abs() >= 1.0 - 1e-5;
        let offsets = self
            .scene
            .bodies
            .iter()
            .flat_map(|b| b.vertices.iter().filter(|v| square(v.normal())).map(|v| v.position().dot(axis)));
        Snaps {
            step,
            planes: snap::planes(offsets),
            grid: (self.win.display.shows(OverlayKind::Grid) && self.sketch.is_none())
                .then(|| snap::grid_along(axis, self.grid_step_mm() as f32))
                .flatten(),
            reach: per_px * SNAP_REACH_PX,
        }
    }

    /// True when it asked, and the drag waits.
    pub(super) fn ask_free(&mut self, grip: &Grip, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some((target, names)) = grip.ask() else { return false };
        let at = position + point(px(MENU_OFFSET), px(MENU_OFFSET));
        cx.emit(FreeChoice { at, target: target.to_string(), names: names.to_vec() });
        self.picking.pressed = None;
        true
    }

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

    pub(super) fn push_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(p) = self.push.take_if(|p| !p.released) else { return false };
        let mut failed = None;
        if let Some(session) = self.session.as_mut().filter(|s| s.doc != p.before) {
            let before = p.before;
            if let Err(why) = session.edit(move |d| {
                d.clone_from(&before);
                Ok(())
            }) {
                log::info!("the cancelled face drag did not go back: {why}");
                failed = Some(why);
            }
            self.win.changes += 1;
        }
        self.win.mask_revision += 1;
        self.hover = None;
        self.show_built();
        let line = match failed {
            Some(why) => tr!("viewport.push.cancelFailed", why = why.to_string()),
            None => i18n::t("viewport.push.cancelled"),
        };
        self.say(line, cx);
        true
    }
}
