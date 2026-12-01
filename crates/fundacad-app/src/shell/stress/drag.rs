//! A drag of a force's arrow in the view, from FundaCAD 1's panels.ts `forceDrag` and `forceDragEnd`: the load takes
//! each direction and force the drag sets, Esc puts back what it had. The study saves once, when the drag ends.

use gpui::Context;

use super::model::{Direction, Load, Setup};
use super::{Key, StressPanel};
use crate::viewport::stress_overlay::arrow_drag::{ArrowEvent, Patch};

pub fn apply_patch(s: &mut Setup, p: &Patch) {
    if let Some(l) = s.loads.iter_mut().find(|l| l.id == p.load) {
        l.direction = Direction::of(p.word);
        if let Some(c) = p.custom {
            l.custom = c;
        }
        l.force = p.force;
    }
}

pub fn put_back(s: &mut Setup, was: &Load) {
    if let Some(l) = s.loads.iter_mut().find(|l| l.id == was.id) {
        (l.direction, l.custom, l.force) = (was.direction, was.custom, was.force);
    }
}

impl StressPanel {
    pub(super) fn take_arrow_events(&mut self, cx: &mut Context<Self>) {
        for e in self.viewport.update(cx, |v, _| v.take_stress_arrow_events()) {
            match e {
                ArrowEvent::Force(p) => self.arrow_force(p, cx),
                ArrowEvent::End { cancelled, .. } => self.arrow_end(cancelled, cx),
            }
        }
    }

    fn arrow_force(&mut self, p: Patch, cx: &mut Context<Self>) {
        let Some(s) = self.setup.as_ref() else { return };
        if self.arrow.as_ref().is_none_or(|was| was.id != p.load) {
            let Some(was) = s.loads.iter().find(|l| l.id == p.load) else { return };
            self.arrow = Some(was.clone());
        }
        self.fields.remove(&Key::Force(p.load));
        for k in 0..3 {
            self.fields.remove(&Key::Custom(p.load, k));
        }
        self.edit(move |s| apply_patch(s, &p), cx);
    }

    fn arrow_end(&mut self, cancelled: bool, cx: &mut Context<Self>) {
        let Some(was) = self.arrow.take() else { return };
        if cancelled {
            self.fields.remove(&Key::Force(was.id));
            for k in 0..3 {
                self.fields.remove(&Key::Custom(was.id, k));
            }
            self.edit(move |s| put_back(s, &was), cx);
        }
        self.save_now(false, cx);
    }
}

#[cfg(test)]
#[path = "drag_tests.rs"]
mod tests;
