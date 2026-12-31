//! The on-canvas gizmo of a replicating sketch pattern: a circular one's sweep handle on its last copy and count, a
//! rectangular one's spacing arrows and counts. Every edit writes the pending pattern's own fields.

use glam::DVec2;
use serde_json::{json, Value};

use super::{fields, r1, same, snap_angle, turn, Editor, Pending, Unit};

#[cfg(test)]
#[path = "pattern_gizmo_tests.rs"]
mod tests;

/// A ring of copies has at least the source and one copy.
pub const MIN_RING: f64 = 2.;
/// The sweeps a dragged handle settles on, within SNAP_BAND degrees.
pub const SWEEP_SNAPS: [f64; 3] = [90., 180., 360.];
pub const SNAP_BAND: f64 = 6.;
/// The least spacing a spread row keeps, and the least sweep.
pub const MIN_SPACING: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    /// The circular pattern's handle at the end of its sweep.
    Sweep,
    /// A rectangular pattern's arrow along X (0) or Y (1).
    Spacing(usize),
}

/// A dragged sweep in whole degrees, settled on ±90, ±180 or ±360 within the band and never zero.
pub fn snap_sweep(v: f64) -> f64 {
    let v = v.clamp(-360., 360.);
    if let Some(s) = SWEEP_SNAPS.iter().find(|s| (v.abs() - **s).abs() <= SNAP_BAND) {
        return s.copysign(v);
    }
    let r = v.round();
    if r == 0. {
        1f64.copysign(v)
    } else {
        r
    }
}

/// The turn between neighbouring copies, as the engine lays them out: a full turn shares out over every copy.
pub fn ring_step(angle: f64, count: f64) -> f64 {
    let count = count.round().max(1.);
    if angle != 0. && (angle.abs() - 360.).abs() < 1e-6 {
        angle / count
    } else {
        angle / (count - 1.).max(1.)
    }
}

/// The axis a rectangular pattern lays copies along, X turned by its angle or Y square to it.
pub fn rect_axis(angle: f64, k: usize) -> DVec2 {
    let u = DVec2::from_angle(angle.to_radians());
    if k == 0 {
        u
    } else {
        u.perp()
    }
}

fn spacing_name(count: &str) -> &'static str {
    if count == "countY" {
        "spacingY"
    } else {
        "spacingX"
    }
}

impl Pending {
    fn floor(&self, name: &str) -> Option<f64> {
        fields(self.kind()).iter().find(|f| f.name == name).and_then(|f| match f.unit {
            Unit::Count(min) => Some(min),
            _ => None,
        })
    }

    /// A count from the gizmo's chip, held at its floor and its most. A ring keeps its sweep or its step, a row its
    /// length or its spacing, as `keep_step` says. False when nothing changed.
    pub fn set_count(&mut self, name: &str, n: f64) -> bool {
        let (Some(min), Some(old)) = (self.floor(name), self.value(name)) else { return false };
        if !n.is_finite() {
            return false;
        }
        let n = n.round().clamp(min, self.most(name));
        if n == old {
            return false;
        }
        match self.kind() {
            "patternCircular" if self.keep_step => {
                let a = ring_step(self.value("angle").unwrap_or(360.), old) * (n - 1.);
                let a = if a.abs() >= 360. - 1e-6 { 360f64.copysign(a) } else { r1(a) };
                self.pat["angle"] = json!(if a.abs() < MIN_SPACING { MIN_SPACING.copysign(a) } else { a });
            }
            "patternRect" if !self.keep_step && old > 1. && n > 1. => {
                let s = spacing_name(name);
                let span = self.value(s).unwrap_or(0.) * (old - 1.);
                let v = r1(span / (n - 1.));
                self.pat[s] = json!(if v.abs() < MIN_SPACING { MIN_SPACING.copysign(span) } else { v });
            }
            _ => {}
        }
        self.pat[name] = json!(n);
        true
    }

    /// A count scrubbed to `n`, worked out afresh from the pattern as the scrub found it, so the span it spreads over
    /// does not drift with each step's rounding. False when nothing changed.
    pub fn scrub_count(&mut self, start: &Value, name: &str, n: f64) -> bool {
        let before = std::mem::replace(&mut self.pat, start.clone());
        self.set_count(name, n);
        !same(&before, &self.pat)
    }

    /// One more or one fewer, as a wheel notch.
    pub fn step_count(&mut self, name: &str, by: f64) -> bool {
        let Some(now) = self.value(name) else { return false };
        self.set_count(name, now + by)
    }

    /// A sweep from the chip's menu or the handle, kept within a turn and off zero.
    pub fn set_sweep(&mut self, deg: f64) -> bool {
        if self.kind() != "patternCircular" || !deg.is_finite() || deg.abs() < MIN_SPACING {
            return false;
        }
        let deg = deg.clamp(-360., 360.);
        if self.value("angle") == Some(deg) {
            return false;
        }
        self.pat["angle"] = json!(deg);
        if self.full_turn() {
            // The toggle is hidden at a full turn, so a kept flag would come back unasked on the next part sweep.
            if let Some(o) = self.pat.as_object_mut() {
                o.remove("symmetric");
            }
        }
        true
    }

    /// The pattern turned the other way about its centre, or its row or column run the other way.
    pub fn flip(&mut self, name: &str) -> bool {
        let field = match (self.kind(), name) {
            ("patternCircular", _) => "angle",
            ("patternRect", n) => spacing_name(n),
            _ => return false,
        };
        let Some(v) = self.value(field) else { return false };
        self.pat[field] = json!(-v);
        true
    }

    /// A circular pattern that sweeps a whole turn.
    pub fn full_turn(&self) -> bool {
        self.kind() == "patternCircular" && self.value("angle").is_some_and(|a| (a.abs() - 360.).abs() < 1e-6)
    }

    /// Copies on both sides of the sources, or back to one side.
    pub fn toggle_symmetric(&mut self) -> bool {
        if !matches!(self.kind(), "patternRect" | "patternCircular") || self.full_turn() {
            return false;
        }
        match super::symmetric(&self.pat) {
            true => self.pat.as_object_mut().is_some_and(|o| o.remove("symmetric").is_some()),
            false => {
                self.pat["symmetric"] = json!(true);
                true
            }
        }
    }

    /// Starts a handle drag, the sweep read on from where it stands.
    pub fn grab(&mut self, g: Grip) {
        self.grip = Some(g);
        self.sweep = self.value("angle");
    }

    /// The dragged handle at `p`. `source` is where the first picked shape sits.
    pub fn drag(&mut self, g: Grip, p: DVec2, source: Option<DVec2>) {
        let Some(src) = source else { return };
        match g {
            Grip::Sweep => {
                if let Some(v) = turn(self.centre, src, p, self.sweep) {
                    self.sweep = Some(v);
                    self.set_sweep(snap_sweep(v));
                }
            }
            Grip::Spacing(k) => {
                let d = p - src;
                let (count, spacing) = if k == 0 { ("countX", "spacingX") } else { ("countY", "spacingY") };
                // A single row turns with its arrow, as FundaCAD 1's cursor did.
                if k == 0 && self.value("countY") == Some(1.) {
                    if d.length() > 1. {
                        self.pat[spacing] = json!(r1(d.length()));
                        self.pat["angle"] = json!(snap_angle(d.y.atan2(d.x).to_degrees()));
                        if self.value(count) == Some(1.) {
                            self.pat[count] = json!(2.);
                        }
                    }
                    return;
                }
                let s = r1(d.dot(rect_axis(self.value("angle").unwrap_or(0.), k)));
                if s.abs() < 0.1 {
                    return;
                }
                self.pat[spacing] = json!(s);
                if self.value(count) == Some(1.) {
                    self.pat[count] = json!(2.);
                }
            }
        }
    }

    /// Each handle with the point it pulls from and its own spot, in sketch millimetres.
    pub fn grips(&self, source: DVec2) -> Vec<(Grip, DVec2, DVec2)> {
        let n = |k: &str| self.value(k).unwrap_or(0.);
        match self.kind() {
            "patternCircular" => {
                let arm = source - self.centre;
                if arm.length() <= 1e-6 {
                    return Vec::new();
                }
                let end = self.centre + DVec2::from_angle(n("angle").to_radians()).rotate(arm);
                vec![(Grip::Sweep, self.centre, end)]
            }
            "patternRect" => (0..2)
                .map(|k| {
                    let s = n(if k == 0 { "spacingX" } else { "spacingY" });
                    (Grip::Spacing(k), source, source + rect_axis(n("angle"), k) * s)
                })
                .collect(),
            _ => Vec::new(),
        }
    }
}

impl Editor {
    /// Where the pending pattern's first source sits.
    pub fn pattern_anchor(&self) -> Option<DVec2> {
        let q = self.pattern.as_ref()?;
        self.pattern_source_point(&Self::pattern_sources(&q.pat))
    }

    pub fn pattern_grips(&self) -> Vec<(Grip, DVec2, DVec2)> {
        match (self.pattern.as_ref(), self.pattern_anchor()) {
            (Some(q), Some(a)) => q.grips(a),
            _ => Vec::new(),
        }
    }

    pub fn pattern_grab_grip(&mut self, g: Grip) {
        if let Some(q) = self.pattern.as_mut() {
            q.grab(g);
        }
    }
}
