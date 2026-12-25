//! The `gear` feature: an outer or ring gear, and its mate beside it.

use crate::fields::Fields;
use crate::fundacad::plugin::types::{BooleanOp, Vec3};
use crate::kernel::LoftOptions;
use crate::maths::{self, Edge, Options, Tooth, Wheel, P2, STEP_DEGREES};
use crate::stand::{one_solid, Shaft, Stand};
use crate::{feature, host, kernel, Shape};

const Z: Vec3 = (0.0, 0.0, 1.0);

struct Cut {
    tooth: Tooth,
    width: f64,
    rim: f64,
}

pub fn build(f: &Fields) -> Result<(), String> {
    let o = Options::read(f)?;
    let pair = maths::pair(&o)?;
    let shaft = Shaft::read(f)?;
    if !o.ring {
        shaft.fits(pair.gear.root, "the gear")?;
    }
    if let Some(m) = &pair.mate {
        shaft.fits(m.wheel.root, "the mate")?;
    }
    let stand = Stand::read(f, "Gear")?;
    let cut = Cut { tooth: o.tooth, width: o.width, rim: o.rim };

    let (gear, name) = if o.ring {
        (cut.ring(&pair.gear)?, "Ring gear")
    } else {
        (shaft.cut(cut.solid(&pair.gear, 0.0, 0.0)?, o.width)?, "Gear")
    };
    let gear = stand.put(gear)?;
    let mate = match &pair.mate {
        None => None,
        Some(m) => {
            let s = shaft.cut(cut.solid(&m.wheel, m.phase, 0.0)?, o.width)?;
            let (sin, cos) = m.direction.sin_cos();
            Some(stand.put(kernel::translate(&s, (m.distance * cos, m.distance * sin, 0.0))?)?)
        }
    };
    // The gear goes first with or without a mate, so its body id never changes.
    feature::add_body(&gear, Some(name));
    if let Some(s) = mate {
        feature::add_body(&s, Some("Mate gear"));
    }
    Ok(())
}

impl Cut {
    fn ring(&self, w: &Wheel) -> Result<Shape, String> {
        let disc = kernel::make_cylinder((0.0, 0.0, 0.0), Z, w.tip + self.rim, self.width)?;
        let teeth = self.solid(w, 0.0, (0.1 * self.width).min(1.0))?;
        one_solid(kernel::boolean(BooleanOp::Cut, &disc, &[&teeth])?)
    }

    /// The wheel's outline as a solid from z 0 to the width, `past` further at both ends.
    fn solid(&self, w: &Wheel, phase: f64, past: f64) -> Result<Shape, String> {
        let (low, high) = (-past, self.width + past);
        let k = w.turn_per_mm;
        match self.tooth {
            Tooth::Straight => {
                let face = kernel::face_from_wire(&section(w.outline(phase), low)?)?;
                kernel::prism(&face, (0.0, 0.0, high - low))
            }
            Tooth::Helical => twisted(w, low, high, |z| phase + k * z),
            Tooth::Herringbone => {
                let mid = self.width / 2.0;
                let lower = twisted(w, low, mid, |z| phase + k * z)?;
                let upper = twisted(w, mid, high, |z| phase + k * (self.width - z))?;
                one_solid(kernel::boolean(BooleanOp::Fuse, &lower, &[&upper])?)
            }
        }
    }
}

/// The wheel's outline turned at each height into a solid, from `low` to `high`.
fn twisted(w: &Wheel, low: f64, high: f64, turn: impl Fn(f64) -> f64) -> Result<Shape, String> {
    let steps = ((turn(high) - turn(low)).abs().to_degrees() / STEP_DEGREES).ceil().max(3.0) as u32;
    let mut sections = Vec::new();
    for i in 0..=steps {
        if host::cancelled() {
            return Err("cancelled".into());
        }
        let z = low + (high - low) * f64::from(i) / f64::from(steps);
        sections.push(section(w.outline(turn(z)), z)?);
    }
    let refs: Vec<&Shape> = sections.iter().collect();
    // A ruled loft loses over a thousandth of the volume.
    kernel::loft(&refs, None, None, LoftOptions { ruled: false, smooth: false, match_seams: false, max_degree: 0 })
}

/// A closed outline as a wire at height `z`.
pub fn section(edges: Vec<Edge>, z: f64) -> Result<Shape, String> {
    let up = |p: P2| -> Vec3 { (p.0, p.1, z) };
    let edges = edges
        .into_iter()
        .map(|e| match e {
            Edge::Line(a, b) => kernel::line_edge(up(a), up(b)),
            Edge::Arc(a, m, b) => kernel::arc_edge(up(a), up(m), up(b)),
            Edge::Curve(points) => kernel::interpolate_edge(&points.into_iter().map(up).collect::<Vec<_>>(), false),
        })
        .collect::<Result<Vec<_>, _>>()?;
    kernel::wire_from_edges(&edges.iter().collect::<Vec<_>>())
}
