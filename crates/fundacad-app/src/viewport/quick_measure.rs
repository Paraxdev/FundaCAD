//! The size of what is selected, without Measure open: one edge, face or body, or what lies between two. The mesh is
//! read in the background, so a big model selects as fast as a small one.

use std::sync::Arc;

use glam::Vec3;
use gpui::{AppContext as _, Context, Task};

use super::edge_ends;
use super::inspecting::Card;
use super::round_face::{self, Round};
use super::scene::Body;
use super::Viewport;
use crate::i18n::t;
use crate::inspect::measure::{self, Probe};
use crate::inspect::{spell, spell_to};
use crate::prefs::{quick_measure, units, units::Unit};
use crate::selection::Pick;

#[cfg(test)]
#[path = "quick_measure_tests.rs"]
mod tests;

/// How far from flat, straight or parallel still counts, as a share of the size or the sine of the angle.
const NEAR: f32 = 1e-4;
/// Enough of a face's vertices to find its sphere.
const SAMPLE: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Size {
    Length(f64),
    Diameter(f64),
    Distance(f64),
    Area(f64),
    Angle(f64),
    Box([f64; 3]),
}

impl Size {
    /// Its name and its value in `u`.
    fn words(self, u: Unit) -> (String, String) {
        match self {
            Size::Length(v) => (t("field.length"), u.spell_length(v)),
            Size::Diameter(v) => (t("field.diameter"), u.spell_length(v)),
            Size::Distance(v) => (t("field.distance"), u.spell_length(v)),
            Size::Area(v) => (t("tool.measure.area"), u.spell_area(v)),
            Size::Angle(v) => (t("field.angle"), format!("{}°", spell_to(v, 2))),
            Size::Box(v) => {
                let [w, d, h] = v.map(|v| spell(u.length(v)));
                (t("field.size"), format!("{w} × {d} × {h} {}", u.id()))
            }
        }
    }
}

enum Subject {
    Edge(Vec<Vec3>),
    /// The faces that look one.
    Face(Arc<Body>, Vec<u32>),
    Body(Arc<Body>),
}

#[derive(Default)]
pub struct Quick {
    /// The selection and the mesh `size` was read from.
    of: Option<(u64, u64)>,
    size: Option<Size>,
    task: Option<Task<()>>,
}

fn at(body: &Body, i: u32) -> Vec3 {
    Vec3::from_slice(&body.positions[i as usize * 3..][..3])
}

fn corners<'a>(body: &'a Body, faces: &'a [u32]) -> impl Iterator<Item = [u32; 3]> + 'a {
    let tris = body.indices.chunks_exact(3).zip(&body.face_ids);
    tris.filter(|(_, f)| faces.contains(f)).map(|(t, _)| [t[0], t[1], t[2]])
}

/// The way a flat face looks or a straight edge runs, None for a curved one.
fn straight(p: &Probe) -> Option<Vec3> {
    let dir = Some(p.dir()).filter(|d| *d != Vec3::ZERO)?;
    let noise = p.point().abs().max_element() * f32::EPSILON * 8.0;
    match p {
        Probe::Face { point, tris, area, .. } => {
            let tol = area.sqrt() * NEAR + noise;
            tris.iter().flatten().all(|v| (*v - *point).dot(dir).abs() <= tol).then_some(dir)
        }
        Probe::Edge { length, line, .. } => {
            let chord = (line[line.len() - 1] - line[0]).try_normalize()?;
            let tol = length * NEAR * 0.1 + noise;
            line.iter().all(|v| (*v - line[0]).cross(chord).length() <= tol).then_some(dir)
        }
    }
}

fn sphere(body: &Body, faces: &[u32]) -> Option<f64> {
    let normals = body.normals.as_ref()?;
    let mut all: Vec<u32> = corners(body, faces).flatten().collect();
    all.sort_unstable();
    all.dedup();
    let step = all.len().div_ceil(SAMPLE).max(1);
    let (points, ways): (Vec<_>, Vec<_>) = all
        .iter()
        .step_by(step)
        .filter_map(|&i| {
            Some((at(body, i).as_dvec3(), Vec3::from_slice(normals.get(i as usize * 3..)?.get(..3)?).as_dvec3()))
        })
        .unzip();
    match round_face::fit(&points, &ways)?.round {
        Round::Sphere { radius, .. } => Some(radius * 2.0),
        Round::Cylinder { .. } => None,
    }
}

fn probe(s: &Subject) -> Option<Probe> {
    match s {
        Subject::Edge(line) => measure::edge_probe(line.clone()),
        Subject::Face(body, faces) => {
            measure::face_probe(corners(body, faces).map(|c| c.map(|i| at(body, i))).collect())
        }
        Subject::Body(_) => None,
    }
}

fn one(s: &Subject) -> Option<Size> {
    if let Subject::Body(b) = s {
        let points = b.positions.chunks_exact(3).map(Vec3::from_slice);
        let (lo, hi) = points.map(|p| (p, p)).reduce(|(lo, hi), (p, _)| (lo.min(p), hi.max(p)))?;
        return Some(Size::Box((hi - lo).as_dvec3().to_array()));
    }
    let p = probe(s)?;
    let flat = straight(&p).is_some();
    Some(match (&p, s) {
        (Probe::Edge { length, line, .. }, _) => {
            let round = (!flat).then(|| edge_ends::circle(line, length * NEAR)).flatten();
            // The circle's tolerance grows with its radius, so an S bend fits a huge one.
            let round = round.filter(|c| c.radius < length * 10.0);
            round.map_or(Size::Length(*length as f64), |c| Size::Diameter(c.radius as f64 * 2.0))
        }
        (Probe::Face { area, .. }, Subject::Face(body, faces)) => {
            let round = (!flat).then(|| measure::diameter(&p).map(f64::from).or_else(|| sphere(body, faces))).flatten();
            round.map_or(Size::Area(*area as f64), Size::Diameter)
        }
        _ => return None,
    })
}

/// The corner two straight edges make, read away from the end they share, or the sharp angle between their ways.
fn edge_angle(a: &[Vec3], b: &[Vec3], (da, db): (Vec3, Vec3)) -> f32 {
    let ends = |l: &[Vec3]| [l[0], l[l.len() - 1]];
    let tol = (ends(a)[0].distance(ends(a)[1])).min(ends(b)[0].distance(ends(b)[1])) * NEAR;
    let shared = |i: usize, j: usize| ends(a)[i].distance(ends(b)[j]) <= tol;
    let turn = (0..2).flat_map(|i| (0..2).map(move |j| (i, j))).find(|&(i, j)| shared(i, j));
    let between = da.cross(db).length().atan2(da.dot(db)).to_degrees();
    match turn {
        Some((i, j)) if i == j => between,
        Some(_) => 180.0 - between,
        None => between.min(180.0 - between),
    }
}

fn two(a: &Subject, b: &Subject) -> Option<Size> {
    let (a, b) = (probe(a)?, probe(b)?);
    let (da, db) = (straight(&a)?, straight(&b)?);
    let across = b.point() - a.point();
    let parallel = da.cross(db).length() <= NEAR;
    Some(match (&a, &b) {
        (Probe::Face { .. }, Probe::Face { .. }) if parallel => Size::Distance(across.dot(da).abs() as f64),
        (Probe::Face { .. }, Probe::Face { .. }) => {
            Size::Angle(da.cross(db).length().atan2(da.dot(db)).to_degrees() as f64)
        }
        (Probe::Edge { .. }, Probe::Edge { .. }) if parallel => Size::Distance(across.cross(da).length() as f64),
        (Probe::Edge { line: la, .. }, Probe::Edge { line: lb, .. }) => {
            Size::Angle(edge_angle(la, lb, (da, db)) as f64)
        }
        _ => return None,
    })
}

fn read(subjects: &[Subject]) -> Option<Size> {
    match subjects {
        [s] => one(s),
        [a, b] => two(a, b),
        _ => None,
    }
}

impl Viewport {
    fn quick_on(&self) -> bool {
        quick_measure::on() && self.tool.is_none() && self.inspect.card != Some(Card::Measure)
    }

    fn quick_subjects(&self) -> Option<Vec<Subject>> {
        let picks = &self.picking.selection.picks;
        if picks.is_empty() || picks.len() > 2 {
            return None;
        }
        let subject = |p: &Pick| {
            let bi = self.scene.body_index(p.body()?)?;
            let source = || self.scene.bodies[bi].source.clone();
            Some(match p {
                Pick::Edge { edge, .. } => Subject::Edge(self.picking.lines().get(bi)?.get(*edge as usize)?.clone()),
                Pick::Face { face, .. } => {
                    Subject::Face(source(), self.scene.run(bi, *face).unwrap_or(std::slice::from_ref(face)).to_vec())
                }
                Pick::Body { .. } if picks.len() == 1 => Subject::Body(source()),
                _ => return None,
            })
        };
        picks.iter().map(subject).collect()
    }

    /// Reads the size again once the selection or the mesh is another one. The last size stays until the new one is
    /// there, unless the selection changed.
    pub(super) fn quick_watch(&mut self, cx: &mut Context<Self>) {
        if !self.quick_on() {
            self.quick = Quick::default();
            return;
        }
        let of = (self.picking.revision, self.win.scene_revision);
        if self.quick.of == Some(of) {
            return;
        }
        if self.quick.of.is_none_or(|(picks, _)| picks != of.0) {
            self.quick.size = None;
        }
        self.quick.of = Some(of);
        let Some(subjects) = self.quick_subjects() else {
            (self.quick.size, self.quick.task) = (None, None);
            return;
        };
        let read = cx.background_spawn(async move { read(&subjects) });
        self.quick.task = Some(cx.spawn(async move |this, cx| {
            let size = read.await;
            let _ = this.update(cx, |v, cx| {
                if v.quick.size != size {
                    v.quick.size = size;
                    cx.notify();
                }
            });
        }));
    }

    /// What the selection measures, its name and its value in the document's units.
    pub fn quick_readout(&self) -> Option<(String, String)> {
        let size = self.quick.size.filter(|_| self.quick_on())?;
        (self.quick.of?.0 == self.picking.revision).then(|| size.words(units::current()))
    }
}
