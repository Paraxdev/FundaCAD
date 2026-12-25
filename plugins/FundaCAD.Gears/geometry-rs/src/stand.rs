//! What every part here shares: where it stands, and the hole for its shaft.

use crate::fields::Fields;
use crate::fundacad::plugin::types::{BooleanOp, Surface, Vec3};
use crate::maths::{self, Bore, Read};
use crate::{feature, kernel, Shape};

const Z: Vec3 = (0.0, 0.0, 1.0);
const ORIGIN: Vec3 = (0.0, 0.0, 0.0);

fn along(a: Vec3, b: Vec3) -> f64 {
    a.0 * b.0 + a.1 * b.1 + a.2 * b.2
}

/// Where the part's own Z axis starts and points.
pub struct Stand {
    turn: f64,
    offset: Vec3,
    at: Option<(Vec3, Vec3)>,
}

impl Stand {
    pub fn read(f: &Fields, label: &str) -> Result<Stand, String> {
        let offset = (f.num("offsetX", 0.0)?, f.num("offsetY", 0.0)?, f.num("lift", 0.0)?);
        let at = if f.picks("face") == 0 { None } else { Some(face(f, label)?) };
        Ok(Stand { turn: f.num("angle", 0.0)?, offset, at })
    }

    pub fn put(&self, part: Shape) -> Result<Shape, String> {
        let mut s = part;
        if self.turn != 0.0 {
            s = kernel::rotate(&s, ORIGIN, Z, self.turn)?;
        }
        if self.offset != ORIGIN {
            s = kernel::translate(&s, self.offset)?;
        }
        match self.at {
            Some((origin, axis)) => kernel::place(&s, origin, axis),
            None => Ok(s),
        }
    }
}

fn face(f: &Fields, label: &str) -> Result<(Vec3, Vec3), String> {
    const ONE: &str = "pick only one face to place it on";
    if f.picks("face") > 1 {
        return Err(ONE.into());
    }
    let picked: Vec<Shape> = feature::pick_faces("face", label)?.into_iter().flat_map(|p| p.items).collect();
    let [face] = &picked[..] else { return Err(ONE.into()) };
    match face.surface() {
        Surface::Plane(p) => Ok((face.center().unwrap_or(p.origin), p.normal)),
        Surface::Cylinder(c) => {
            let a = c.axis;
            let first = [a.2, a.0, a.1].into_iter().find(|v| v.abs() > 1e-9).unwrap_or(1.0);
            let up = if first < 0.0 { (-a.0, -a.1, -a.2) } else { a };
            let o = c.origin;
            let low = face
                .sample_edges(16)
                .into_iter()
                .map(|p| along((p.0 - o.0, p.1 - o.1, p.2 - o.2), up))
                .fold(f64::INFINITY, f64::min);
            if !low.is_finite() {
                return Err("the picked round face has no edge to stand on, pick a flat one".into());
            }
            Ok(((o.0 + up.0 * low, o.1 + up.1 * low, o.2 + up.2 * low), up))
        }
        Surface::Other(_) => Err("the picked face is neither flat nor round, pick a flat or round one".into()),
    }
}

/// The hole for the shaft, and the clearance it was given.
pub struct Shaft {
    bore: Option<Bore>,
    clearance: f64,
}

impl Shaft {
    pub fn read(f: &Fields) -> Result<Shaft, String> {
        let clearance = f.num("boreClearance", 0.2)?;
        Ok(Shaft { bore: maths::bore(f.num("bore", 0.0)?, clearance, f.num("flatDepth", 0.0)?)?, clearance })
    }

    /// Whether the hole leaves enough of a part whose solid middle has `radius`.
    pub fn fits(&self, radius: f64, whose: &str) -> Result<(), String> {
        self.bore.map_or(Ok(()), |b| maths::bore_fits(&b, self.clearance, radius, whose))
    }

    /// Whether the hole passes a check of the part's own.
    pub fn fits_in(&self, check: impl Fn(&Bore) -> Result<(), String>) -> Result<(), String> {
        self.bore.as_ref().map_or(Ok(()), check)
    }

    /// Cuts the hole along Z out of a part standing on z 0, `height` tall.
    pub fn cut(&self, part: Shape, height: f64) -> Result<Shape, String> {
        let Some(b) = self.bore else { return Ok(part) };
        let (low, tall) = (-1.0, height + 2.0);
        let tool = match b.flat {
            None => kernel::make_cylinder((0.0, 0.0, low), Z, b.radius, tall)?,
            Some(x) => {
                let y = (b.radius * b.radius - x * x).sqrt();
                let arc = kernel::arc_edge((x, y, low), (-b.radius, 0.0, low), (x, -y, low))?;
                let flat = kernel::line_edge((x, -y, low), (x, y, low))?;
                let wire = kernel::wire_from_edges(&[&arc, &flat])?;
                kernel::prism(&kernel::face_from_wire(&wire)?, (0.0, 0.0, tall))?
            }
        };
        one_solid(kernel::boolean(BooleanOp::Cut, &part, &[&tool])?)
    }
}

/// A boolean hands its solid back in a compound.
pub fn one_solid(s: Shape) -> Result<Shape, String> {
    let mut solids = s.solids();
    match (solids.pop(), solids.is_empty()) {
        (Some(one), true) => Ok(one),
        _ => Err("the part came out in pieces".into()),
    }
}
