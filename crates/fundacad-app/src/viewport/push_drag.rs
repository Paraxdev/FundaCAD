#[cfg(test)]
#[path = "push_drag_tests.rs"]
mod tests;

use fundacad_core::body_ids::same_but_map;
use gpui::*;

use super::gizmo::follow::{axis_drag_distance, DOWN_AXIS};
use super::{drag, OverlayKind, Push, Viewport};
use crate::i18n::{self, tr};
use crate::plastic::snap::{self, Snapped, Snaps};
use crate::plastic::{Driver, Grip, Motion};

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
    format!("{}", (v * 1e4).round() / 1e4 + 0.0)
}

pub(super) fn readout(p: &Push, doc: Option<&fundacad_client::Doc>) -> String {
    let shown = crate::prefs::units::current();
    let turn = p.grip.motion == Motion::Turn;
    let unit = if turn { "°".to_string() } else { format!(" {}", shown.id()) };
    let number = |v: f64| number(if turn { v } else { shown.length(v) });
    let mut line = format!("{} {}{unit}", p.grip.label(), number(p.value));
    if let Driver::Free { name, target, .. } = &p.grip.driver {
        let now = doc.and_then(|d| d.get("paramDefs")?.get(name)?.get("value")?.as_f64());
        line = format!("{target} {}{unit}", number(p.value));
        if let Some(v) = now {
            line.push_str(&format!(" ({name} {})", number(v)));
        }
    }
    let line = match p.snapped {
        Some(Snapped::Face) => format!("{line} · {}", i18n::t("viewport.push.snapFace")),
        Some(Snapped::Grid) => format!("{line} · {}", i18n::t("viewport.push.snapGrid")),
        _ => line,
    };
    match &p.why {
        Some(why) => format!("{line} · {}", tr!("carry.refused", reason = why)),
        None => line,
    }
}

pub(super) fn asking(g: &Grip) -> String {
    let (target, names) = g.ask().unwrap_or_default();
    tr!("viewport.push.ask", name = target, vars = names.join(", "))
}

impl Viewport {
    /// How far along `axis` from `anchor` the cursor points, also on a face seen straight on. The way to read it is
    /// chosen at the anchor, so it does not change under a moving cursor.
    pub(super) fn push_travel(&self, anchor: glam::Vec3, axis: glam::Vec3, position: Point<Pixels>) -> Option<f32> {
        let sight = self.ray_at(self.to_screen(anchor)?);
        if sight.1.dot(axis).abs() < DOWN_AXIS {
            let (origin, dir) = self.ray_at(position);
            return drag::axis_travel(anchor, axis, origin, dir);
        }
        let per_px = self.world_per_px(anchor)?;
        axis_drag_distance(anchor, axis, sight, self.local(position), |p| self.project(p), per_px)
    }

    /// Notes what the build of `revision` said about the press-pull being dragged.
    pub(super) fn push_built(&mut self, revision: u64) {
        let Some(p) = &mut self.push else { return };
        if p.grip.press_pull.is_none() || p.sent.first().is_none_or(|(first, _)| revision < *first) {
            return;
        }
        let refused = self.issues.iter().find(|i| i.feature_id == p.grip.feature && !i.warning);
        p.why = refused.map(|i| i.message.clone());
        if p.why.is_none() {
            p.good = p.value_at(revision);
        }
    }

    /// A build that failed whole ends the drag it was the last of.
    pub(super) fn push_refused(&mut self, revision: u64, message: String, cx: &mut Context<Self>) {
        let Some(p) = &mut self.push else { return };
        let own = |(first, last): (&(u64, f64), &(u64, f64))| (first.0..=last.0).contains(&revision);
        if p.grip.press_pull.is_some() && p.sent.first().zip(p.sent.last()).is_some_and(own) {
            p.why = Some(message);
        }
        if p.released && p.sent.last().is_none_or(|(last, _)| revision >= *last) {
            self.push_settle(cx);
        }
    }

    /// No mesh comes for a build that was stopped, so a pull or a blend let go ends with the last one it sent.
    pub(super) fn pull_stopped(&mut self, revision: u64, cx: &mut Context<Self>) {
        if self.session.as_ref().is_some_and(|s| s.sent > revision) {
            return;
        }
        if self.push.as_ref().is_some_and(|p| p.released) {
            self.push_settle(cx);
            self.hover = None;
            self.win.mask_revision += 1;
        }
        self.blend_settle();
    }

    /// Ends a released drag once its last build is in. A distance the engine refused goes back to the last one that
    /// built, so no broken step stays in History, also when something else was edited since.
    pub(super) fn push_settle(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.push.take() else { return };
        let Some(why) = p.why else { return };
        let last = self.undo.open_key() == Some(p.key.as_str());
        let still = p.good == p.grip.start;
        let mut doc = p.before;
        if !last {
            let Some(now) = self.doc() else { return };
            doc = now.clone();
            // The edit since then may have given the press-pull another distance, or taken it out.
            if p.grip.apply(&mut doc, p.value).is_err() || doc != *now {
                return;
            }
        }
        if !(last && still) && p.grip.apply(&mut doc, p.good).is_err() {
            return;
        }
        let Some(session) = self.session.as_mut() else { return };
        if let Err(e) = session.edit(move |d| {
            d.clone_from(&doc);
            Ok(())
        }) {
            return self.refuse(e, cx);
        }
        self.win.changes += 1;
        if !last {
            self.undo.amend(&p.key, still, |d| {
                if let Err(e) = p.grip.apply(d, p.good) {
                    log::info!("an older step keeps the refused distance: {e}");
                }
            });
            self.chip = None;
        } else if still {
            self.undo.take_open(&p.key);
            self.chip = None;
        } else if let Some(c) = self.chip.as_mut() {
            c.value = p.good;
            c.at = p.anchor + p.axis * p.grip.travel(p.good);
        }
        self.hover = None;
        self.say(tr!(if still { "viewport.push.stayed" } else { "viewport.push.wentBack" }, why = why), cx);
    }

    pub(super) fn push_snaps(&self, grip: &Grip, at: glam::Vec3, axis: glam::Vec3) -> Snaps {
        let per_px = self.world_per_px(at).unwrap_or(0.0);
        let per_px = per_px as f64 * grip.rate;
        if grip.motion != Motion::Slide {
            return Snaps { per_px, ..Default::default() };
        }
        // Tight, so a curved face near its pole adds no plane.
        let square = |n: glam::Vec3| n.dot(axis).abs() >= 1.0 - 1e-5;
        let offsets = self
            .scene
            .bodies
            .iter()
            .flat_map(|b| b.vertices.iter().filter(|v| square(v.normal())).map(|v| v.position().dot(axis)));
        Snaps {
            per_px,
            fine: false,
            planes: snap::planes(offsets),
            grid: (self.win.display.shows(OverlayKind::Grid) && self.sketch.is_none())
                .then(|| snap::grid_along(axis, self.grid_step_mm() as f32))
                .flatten(),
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
        if self.len_chosen(cx) {
            return;
        }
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
        if self.next_pull_escape() {
            return true;
        }
        let Some(p) = self.push.take_if(|p| !p.released) else { return false };
        let mut failed = None;
        if let Some(session) = self.session.as_mut().filter(|s| !same_but_map(&s.doc, &p.before)) {
            let before = p.before;
            if let Err(why) = session.edit(move |d| {
                d.clone_from(&before);
                Ok(())
            }) {
                log::info!("the canceled face drag did not go back: {why}");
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
