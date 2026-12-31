//! Where a sketch shapes a body it did not make, a pocket or a boss, the walls travel with the sketch and the rest with
//! the body, so a pick carried by a sketch move first has to tell which of the two it is on.

use glam::{DMat4, DVec2, DVec3};
use serde_json::Value;

use super::Doc;
use crate::sketch::{regions, snap, solve, Editor, Plane};

const ON: f64 = 0.01;
/// A spline is drawn as chords, so a point on it can lie this far off them.
const ON_CHORDS: f64 = 0.05;

#[derive(Clone)]
pub struct Walls {
    bodies: Vec<String>,
    plane: Plane,
    exact: Vec<snap::Curve>,
    drawn: Vec<Vec<DVec2>>,
    /// The outlines of the extruded areas.
    areas: Vec<Vec<DVec2>>,
    /// The flat ends the step makes, as heights over the sketch.
    ends: Vec<f64>,
    start: f64,
    slope: f64,
}

impl Walls {
    /// The walls the extrude `f` leaves in bodies that stood before it.
    pub fn of(doc: &Doc, f: &Value) -> Option<Self> {
        if f["type"] != "extrude" || !matches!(f["operation"].as_str(), Some("cut" | "join" | "intersect")) {
            return None;
        }
        let e = Editor::open(doc, f["sketch"].as_str()?)?;
        let params = solve::params(doc);
        let num = |k: &str| match &f[k] {
            Value::String(name) => params.get(name).copied(),
            v => v.as_f64(),
        };
        let to_3 =
            |v: &Value| Plane::from_spec(&serde_json::json!({"origin": v, "normal": [0, 0, 1], "xdir": [1, 0, 0]}));
        let mut picks: Vec<&Value> = f["regions"].as_array().into_iter().flatten().collect();
        if picks.is_empty() {
            picks.extend(f.get("region"));
        }
        let picks: Vec<DVec2> = picks.into_iter().filter_map(|v| Some(e.plane.to_2d(to_3(v)?.origin))).collect();
        let mut areas = e.regions();
        if !picks.is_empty() {
            areas.retain(|a| picks.iter().any(|p| regions::contains(a, *p)));
        }
        let start = num("startOffset").unwrap_or(0.0);
        let plain = |k: &str| f[k].as_str().is_none_or(|t| matches!(t, "" | "distance" | "sketch" | "offset"));
        let mut ends = Vec::new();
        if plain("startType") {
            let first = num("distance").filter(|_| plain("endType"));
            ends.extend(first.map(|d| start + d));
            if f["symmetric"] == true {
                ends.extend(first.map(|d| start - d));
            } else if f["twoSided"] == true {
                ends.extend(num("distance2").filter(|_| plain("endType2")).map(|d| start - d));
            }
        }
        let exact = snap::curves(&e.solved.entities);
        let named = |id: &str| {
            exact.iter().any(|c| match c {
                snap::Curve::Line { entity, .. }
                | snap::Curve::Circle { entity, .. }
                | snap::Curve::Arc { entity, .. } => entity == id,
            })
        };
        let drawn =
            e.outlines().into_iter().filter(|(id, line)| line.len() > 1 && !named(id)).map(|(_, l)| l).collect();
        let bodies = f["targets"].as_array().into_iter().flatten().filter_map(|b| Some(b.as_str()?.to_string()));
        let slope = num("taper").unwrap_or(0.0).to_radians().tan().abs();
        Some(Self { bodies: bodies.collect(), plane: e.plane, exact, drawn, areas, ends, start, slope })
    }

    /// How a point picked at `p` travels when the sketch goes by `sketch` and the body by `body`, None off the walls.
    fn carry(&self, p: DVec3, sketch: DMat4, body: DMat4) -> Option<DMat4> {
        let (q, h) = (self.plane.to_2d(p), (p - self.plane.origin).dot(self.plane.n));
        let end = self.ends.iter().any(|e| (e - h).abs() < ON);
        let gap = self.areas.iter().map(|a| regions::edge_gap(a, q)).fold(f64::MAX, f64::min);
        if end && self.areas.iter().any(|a| regions::contains(a, q)) {
            return Some(sketch);
        }
        let lean = (h - self.start).abs() * self.slope;
        let near = |d: f64, tol: f64| (d - lean).abs() < tol;
        let on_exact = self.exact.iter().any(|c| snap::nearest_on_curve(c, q).is_some_and(|w| near(w.distance(q), ON)));
        let on_drawn = || {
            let step = |w: &[DVec2]| w[0] + (w[1] - w[0]) * share(q, w[0], w[1]);
            self.drawn.iter().any(|l| l.windows(2).any(|w| near(step(w).distance(q), ON_CHORDS)))
        };
        // The areas are cut from chords, coarser the larger the curve.
        let size = self.areas.iter().flatten().map(|a| a.distance(q)).fold(0.0, f64::max);
        if !near(gap, ON_CHORDS + size * 0.01) || !(on_exact || on_drawn()) {
            return None;
        }
        if end {
            return Some(sketch);
        }
        // A wall slides along itself, so what it meets on the body keeps its height there.
        let (to, along) = (sketch.transform_point3(p), sketch.transform_vector3(self.plane.n));
        let slide = along * (body.transform_point3(p) - to).dot(along);
        Some(DMat4::from_translation(slide) * sketch)
    }
}

fn share(q: DVec2, a: DVec2, b: DVec2) -> f64 {
    ((q - a).dot(b - a) / (b - a).length_squared().max(1e-12)).clamp(0.0, 1.0)
}

pub enum Step<'a> {
    /// The bodies a Move step placed.
    Placed(Vec<String>, DMat4),
    /// The walls a step left, and how far its sketch travels.
    Shaped(&'a Walls, DMat4),
}

/// What happened to the bodies up to the step at hand.
#[derive(Default)]
pub struct Trace<'a>(Vec<Step<'a>>);

impl<'a> Trace<'a> {
    pub fn push(&mut self, s: Step<'a>) {
        self.0.push(s);
    }

    /// How a pick at `spot` on `body` travels, `made` what carries the step that made the body.
    pub fn carry(&self, body: &str, spot: Option<DVec3>, made: Option<DMat4>) -> Option<DMat4> {
        let mut back = DMat4::IDENTITY;
        let mut found = made;
        for s in self.0.iter().rev() {
            match s {
                Step::Placed(bodies, m) if bodies.iter().any(|b| b == body) => back = m.inverse() * back,
                Step::Shaped(w, t) if w.bodies.is_empty() || w.bodies.iter().any(|b| b == body) => {
                    let Some(p) = spot.map(|p| back.transform_point3(p)) else { continue };
                    if let Some(t) = w.carry(p, *t, made.unwrap_or(DMat4::IDENTITY)) {
                        found = Some(t);
                        break;
                    }
                }
                _ => {}
            }
        }
        found.map(|t| back.inverse() * t * back).filter(|t| made.is_some() || !t.abs_diff_eq(DMat4::IDENTITY, 1e-9))
    }
}
