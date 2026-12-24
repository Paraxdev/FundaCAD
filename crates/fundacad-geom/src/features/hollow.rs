//! The holes and pockets of a part a grown wall runs into, told by their walls whatever their outline, and whether a
//! line belongs in one or only passes over it.

use glam::DVec3;
use opencascade::boolean_op::BooleanKind;
use opencascade::primitives::Shape;

use super::resize;
use super::resize::surface::inner_point;
use super::split::raw_boolean;
use crate::builder::FResult;
use crate::kernel::{self, Frame, Kind};
use crate::select::entity::edges_of;
use crate::topo::FaceAdjacency;

const TOUCH: f64 = 1e-4;

/// Where through a hollow's depth its outline is read, off the even places where parts tend to have a face.
const DEPTHS: [f64; 6] = [0.03, 0.17, 0.37, 0.57, 0.77, 0.97];

/// A place on a line, how much of the line it stands for and which line it is.
pub(super) struct Place {
    pub line: usize,
    pub at: DVec3,
    pub run: f64,
}

/// A hole or pocket the room runs into.
pub(super) struct Hollow {
    faces: Vec<Shape>,
    down: DVec3,
    /// The open space its walls close in all round, at each depth that has some.
    outline: Vec<(DVec3, Shape)>,
}

impl Hollow {
    pub fn has(&self, face: &Shape) -> bool {
        self.faces.iter().any(|f| f.is_same(face))
    }

    /// Whether the line along the hollow's depth through `p` runs in it.
    fn over(&self, p: DVec3) -> bool {
        self.outline.iter().any(|(o, f)| {
            let q = p + self.down * (*o - p).dot(self.down);
            kernel::face_contains(f, q.to_array(), 1e-6)
        })
    }

    /// Whether `p` lies on the hollow's own walls.
    fn holds(&self, p: DVec3) -> bool {
        self.faces.iter().any(|f| kernel::distance_to_point(f, p.to_array()).is_some_and(|d| d <= TOUCH))
    }

    fn inside(&self, other: &Hollow) -> bool {
        self.outline.iter().filter_map(|(_, f)| inner_point(f)).any(|(p, _)| other.over(p))
    }
}

/// Whether a face of `room` lies on `wall`.
pub(super) fn lined_by(room: &[(DVec3, DVec3)], wall: &Shape) -> bool {
    room.iter().any(|(p, n)| {
        kernel::distance_to_point(wall, p.to_array()).is_some_and(|d| d <= TOUCH) && {
            let own = wall.as_face().and_then(|w| {
                let at = w.project_point(*p).ok()??;
                Some(w.point_and_normal(at.u, at.v).ok()?.1)
            });
            own.is_some_and(|o| o.dot(*n).abs() > 1.0 - 1e-6)
        }
    })
}

/// A point on each face of `room` with the normal there.
pub(super) fn skin(room: &Shape) -> Vec<(DVec3, DVec3)> {
    kernel::subshapes(room, Kind::Face).iter().filter_map(inner_point).collect()
}

/// The hollows of `body` whose walls the room with `skin` lies on, seen along `down`. `wide` spans the whole body.
pub(super) fn entered(body: &Shape, skin: &[(DVec3, DVec3)], down: DVec3, wide: f64) -> FResult<Vec<Hollow>> {
    let adj = FaceAdjacency::new(body);
    let mut seen: Vec<Shape> = Vec::new();
    let mut out = Vec::new();
    for i in adj.indices() {
        let face = adj.face(i);
        if seen.iter().any(|s| s.is_same(&face)) || !lined_by(skin, &face) {
            continue;
        }
        let faces = resize::hollow(&adj, &face, down);
        seen.extend(faces.iter().cloned());
        let outline = outline(body, &faces, down, wide)?;
        if !outline.is_empty() {
            out.push(Hollow { faces, down, outline });
        }
    }
    Ok(out)
}

fn outline(body: &Shape, faces: &[Shape], down: DVec3, wide: f64) -> FResult<Vec<(DVec3, Shape)>> {
    let walls = kernel::compound(faces);
    let Some(mid) = kernel::bbox(body).map(|b| (DVec3::from_slice(&b[..3]) + DVec3::from_slice(&b[3..])) * 0.5) else {
        return Ok(Vec::new());
    };
    let Some((top, low)) = kernel::axial_extent(&walls, mid.to_array(), down.to_array()) else {
        return Ok(Vec::new());
    };
    if low - top < TOUCH {
        return Ok(Vec::new());
    }
    let sheet = kernel::face_rect(0.0, 0.0, wide, wide, 0.0)?;
    let on = |wire: &Shape| -> FResult<Vec<bool>> {
        let near = |p: DVec3| kernel::distance_to_point(&walls, p.to_array()).is_some_and(|d| d <= TOUCH);
        Ok(edges_of(wire)?.iter().map(|e| near(e.mid)).collect())
    };
    let mut out = Vec::new();
    for s in DEPTHS {
        let o = mid + down * (top + (low - top) * s);
        let at = Frame::new(o.to_array(), down.any_orthonormal_vector().to_array(), down.to_array());
        let (mut closed, mut opens) = (Vec::new(), false);
        for part in raw_boolean(BooleanKind::Cut, &at.locate(&sheet)?, body)? {
            for f in kernel::subshapes(&part, Kind::Face) {
                let Some(rim) = kernel::outer_wire(&f) else { continue };
                if on(&rim)?.iter().all(|e| *e) {
                    closed.push((o, f));
                } else {
                    // The slope inside a torus runs on over its crest, a hole's walls stop at a rim.
                    opens |= on(&f)?.contains(&true);
                }
            }
        }
        if !opens {
            out.extend(closed);
        }
    }
    Ok(out)
}

/// Whether the lines have no business in one of `hollows`: those over it run for longer over the part beside it, or none
/// is over it at all. Another hollow next to it is not beside it, so a line across two pockets belongs in both.
/// `lands` is where the wall from a place meets the part.
pub(super) fn passed_over(hollows: &[Hollow], places: &[Place], lands: &dyn Fn(DVec3) -> Option<DVec3>) -> bool {
    hollows.iter().enumerate().any(|(i, h)| {
        let apart: Vec<&Hollow> =
            hollows.iter().enumerate().filter(|(j, o)| *j != i && !h.inside(o)).map(|(_, o)| o).collect();
        let over: Vec<bool> = places.iter().map(|p| h.over(p.at) || lands(p.at).is_some_and(|q| h.holds(q))).collect();
        let lines: Vec<usize> = places.iter().zip(&over).filter(|(_, o)| **o).map(|(p, _)| p.line).collect();
        let (mut within, mut beside) = (0.0, 0.0);
        for (p, over) in places.iter().zip(over).filter(|(p, _)| lines.contains(&p.line)) {
            if over {
                within += p.run;
            } else if !apart.iter().any(|o| o.over(p.at)) {
                beside += p.run;
            }
        }
        lines.is_empty() || within < beside
    })
}
