//! A drag of a spot's rim in the view, from FundaCAD 1's panels.ts `spotRadius` and `spotRadiusEnd`: the spot takes
//! each radius the drag sets, Esc puts back the one it had. The study saves once, when the drag ends.

use gpui::Context;
use serde_json::{json, Value};

use super::model::Setup;
use super::probe::row_spots;
use super::{Key, StressPanel, Target};
use crate::viewport::stress_overlay::rim::RimEvent;

/// The spot a rim drag is on and its radius from before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    pub target: Target,
    pub index: usize,
    pub was: f64,
}

pub fn spot_radius(s: &mut Setup, target: Target, index: usize) -> Option<f64> {
    row_spots(s, target)?.get(index)?.get("radius").and_then(Value::as_f64)
}

pub fn set_spot_radius(s: &mut Setup, target: Target, index: usize, radius: f64) {
    let spot = row_spots(s, target).and_then(|v| v.get_mut(index)).and_then(Value::as_object_mut);
    if let Some(m) = spot {
        m.insert("radius".into(), json!(radius));
    }
}

impl StressPanel {
    pub(super) fn take_rim_events(&mut self, cx: &mut Context<Self>) {
        for e in self.viewport.update(cx, |v, _| v.take_stress_rim_events()) {
            match e {
                RimEvent::Radius { spot, radius } => self.rim_radius(spot, radius, cx),
                RimEvent::End { cancelled, .. } => self.rim_end(cancelled, cx),
            }
        }
    }

    fn rim_radius(&mut self, spot: usize, radius: f64, cx: &mut Context<Self>) {
        let Some(s) = self.setup.as_mut() else { return };
        let Some((target, index)) = super::probe::spot_owners(s).get(spot).copied() else { return };
        if self.rim.is_none_or(|h| h.target != target || h.index != index) {
            let Some(was) = spot_radius(s, target, index) else { return };
            self.rim = Some(Held { target, index, was });
        }
        self.fields.remove(&Key::Radius(target, index));
        self.edit(move |s| set_spot_radius(s, target, index, radius), cx);
    }

    fn rim_end(&mut self, cancelled: bool, cx: &mut Context<Self>) {
        let Some(h) = self.rim.take() else { return };
        if cancelled {
            self.fields.remove(&Key::Radius(h.target, h.index));
            self.edit(move |s| set_spot_radius(s, h.target, h.index, h.was), cx);
        }
        self.save_now(false, cx);
    }

    /// A save the view refused while a push or an edge was dragged goes through once the drag is over.
    pub(super) fn retry_save(&mut self, cx: &mut Context<Self>) {
        if self.save_refused && !self.viewport.read(cx).edits_held() {
            self.save_refused = false;
            self.save_now(false, cx);
        }
    }
}

#[cfg(test)]
#[path = "rim_tests.rs"]
mod tests;
