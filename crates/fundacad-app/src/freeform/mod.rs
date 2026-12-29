//! A freeform body while it is shaped: its cage, what is picked on it and what a pull makes of it, without the view.

pub mod command;
pub mod drawn;
pub mod live;
pub mod start;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use fundacad_freeform::{vec3, Cage, Mirror, Problem, Refusal, Shape, Skin, Smooth, P3};
use glam::{DQuat, DVec3};

/// What can be picked. An edge names its points lowest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Part {
    Point(u32),
    Edge([u32; 2]),
    Face(u32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Points,
    Edges,
    Faces,
}

impl Filter {
    pub const ALL: [Filter; 4] = [Filter::All, Filter::Points, Filter::Edges, Filter::Faces];

    pub fn id(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Points => "points",
            Filter::Edges => "edges",
            Filter::Faces => "faces",
        }
    }

    pub fn from_id(id: &str) -> Filter {
        Filter::ALL.into_iter().find(|f| f.id() == id).unwrap_or_default()
    }

    pub fn takes(self, of: Filter) -> bool {
        self == Filter::All || self == of
    }
}

/// How a pull changes places: sized and turned about a place, then slid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub about: DVec3,
    pub shift: DVec3,
    pub turn: DQuat,
    pub factor: DVec3,
}

impl Pose {
    pub fn still(about: DVec3) -> Pose {
        Pose { about, shift: DVec3::ZERO, turn: DQuat::IDENTITY, factor: DVec3::ONE }
    }

    pub fn place(&self, p: P3) -> P3 {
        (self.about + self.turn * ((DVec3::from(p) - self.about) * self.factor) + self.shift).to_array()
    }

    pub fn is_still(&self) -> bool {
        self.shift == DVec3::ZERO && self.factor == DVec3::ONE && self.turn == DQuat::IDENTITY
    }
}

/// Finer than this many quads a drag no longer keeps up with the pointer.
const QUADS: usize = 16_384;

/// How often the cage is made finer for the view. A face that has not four sides falls apart into one quad a side.
fn rounds(cage: &Cage) -> usize {
    let quads = match cage.faces.iter().all(|f| f.len() == 4) {
        true => cage.faces.len(),
        false => cage.faces.iter().map(Vec::len).sum(),
    };
    (0..=4).rev().find(|r| quads << (2 * r) <= QUADS).unwrap_or(0)
}

pub fn edge(a: u32, b: u32) -> [u32; 2] {
    [a.min(b), a.max(b)]
}

pub struct Sculpt {
    cage: Cage,
    axes: Vec<usize>,
    mirror: Mirror,
    smooth: Smooth,
    shape: Shape,
    /// The surface as shown, a running pull included.
    pub skin: Skin,
    /// The edges of the cage and where each lies on the surface as shown.
    pub edges: Vec<[u32; 2]>,
    pub curves: Vec<Vec<P3>>,
    at: HashMap<[u32; 2], usize>,
    /// A triangle of the skin about the middle of each face.
    middles: Vec<usize>,
    /// The cage's own points as shown.
    points: Vec<P3>,
    pub picks: Vec<Part>,
    pub filter: Filter,
    /// The points of the cage are pulled instead of places on the surface.
    pub on_cage: bool,
}

impl Sculpt {
    pub fn new(cage: Cage, axes: &[usize]) -> Result<Sculpt, Problem> {
        let smooth = Smooth::new(&cage, rounds(&cage))?;
        let edges: Vec<[u32; 2]> = cage.edges().into_iter().map(|[a, b]| edge(a, b)).collect();
        // One that no longer fits is off, the others go on.
        let axes: Vec<usize> = axes.iter().copied().filter(|a| Mirror::new(&cage, &[*a]).is_some()).collect();
        let mut out = Sculpt {
            mirror: Mirror::new(&cage, &axes).unwrap_or_default(),
            axes,
            at: edges.iter().enumerate().map(|(i, e)| (*e, i)).collect(),
            middles: Vec::new(),
            edges,
            points: cage.points.clone(),
            shape: Shape::default(),
            skin: Skin::default(),
            curves: Vec::new(),
            smooth,
            cage,
            picks: Vec::new(),
            filter: Filter::All,
            on_cage: false,
        };
        out.draw(None);
        let mut of = vec![Vec::new(); out.cage.faces.len()];
        out.skin.faces.iter().enumerate().for_each(|(t, f)| of[*f as usize].push(t));
        let at = |t: &usize| vec3::centroid(out.skin.triangles[*t].map(|k| out.skin.positions[k as usize]));
        let nearest = |of: &Vec<usize>| {
            let middle = vec3::centroid(of.iter().map(at));
            let far = |t: &&usize| vec3::distance(at(t), middle);
            of.iter().min_by(|a, b| far(a).total_cmp(&far(b))).copied().unwrap_or(0)
        };
        out.middles = of.iter().map(nearest).collect();
        Ok(out)
    }

    pub fn cage(&self) -> &Cage {
        &self.cage
    }

    #[cfg(test)]
    pub fn mirror(&self) -> &Mirror {
        &self.mirror
    }

    pub fn axes(&self) -> &[usize] {
        &self.axes
    }

    /// Takes the cage the document holds now, with the picks unless its faces are others: their numbers would mean something else.
    pub fn reread(&mut self, cage: Cage, axes: &[usize]) -> Result<(), Problem> {
        if cage == self.cage && axes == self.axes {
            self.draw(None);
            return Ok(());
        }
        let mut new = Sculpt::new(cage, axes)?;
        (new.filter, new.on_cage) = (self.filter, self.on_cage);
        if new.cage.faces == self.cage.faces {
            new.picks = std::mem::take(&mut self.picks);
        }
        *self = new;
        Ok(())
    }

    /// Shows the surface with the cage's points at `points`, or as they are.
    pub fn draw(&mut self, points: Option<&[P3]>) {
        self.points = points.unwrap_or(&self.cage.points).to_vec();
        self.shape = self.smooth.shape(&self.points);
        self.skin = self.smooth.skin(&self.shape);
        self.curves = self.smooth.curves(&self.shape);
    }

    /// The handles of the points: their places on the surface, or in the cage.
    pub fn handles(&self) -> &[P3] {
        if self.on_cage {
            &self.points
        } else {
            &self.shape.spots[..self.cage.points.len()]
        }
    }

    /// The edge as it is shown and picked.
    pub fn line(&self, i: usize) -> Vec<P3> {
        if self.on_cage {
            self.edges[i].iter().map(|&k| self.points[k as usize]).collect()
        } else {
            self.curves[i].clone()
        }
    }

    pub fn edge_at(&self, e: [u32; 2]) -> Option<usize> {
        self.at.get(&e).copied()
    }

    /// The corners of a triangle about the middle of a face as shown.
    pub fn middle(&self, face: u32) -> Option<[P3; 3]> {
        let t = self.skin.triangles.get(*self.middles.get(face as usize)?)?;
        Some(t.map(|k| self.skin.positions[k as usize]))
    }

    /// The outline of a face as shown.
    pub fn outline(&self, face: u32) -> Vec<P3> {
        let Some(f) = self.cage.faces.get(face as usize) else { return Vec::new() };
        let mut out = Vec::new();
        for (i, &a) in f.iter().enumerate() {
            let b = f[(i + 1) % f.len()];
            let Some(at) = self.edge_at(edge(a, b)) else { continue };
            let mut line = self.curves[at].clone();
            let start = self.shape.spots[a as usize];
            if vec3::distance(line[0], start) > vec3::distance(line[line.len() - 1], start) {
                line.reverse();
            }
            line.pop();
            out.extend(line);
        }
        out
    }

    pub fn pick(&mut self, part: Option<Part>, add: bool) {
        match part {
            Some(p) if add => match self.picks.iter().position(|x| *x == p) {
                Some(i) => {
                    self.picks.remove(i);
                }
                None => self.picks.push(p),
            },
            Some(p) => self.picks = vec![p],
            None if !add => self.picks.clear(),
            None => {}
        }
    }

    pub fn pick_all(&mut self) {
        self.picks = match self.filter {
            Filter::All | Filter::Points => (0..self.cage.points.len() as u32).map(Part::Point).collect(),
            Filter::Edges => self.edges.iter().map(|e| Part::Edge(*e)).collect(),
            Filter::Faces => (0..self.cage.faces.len() as u32).map(Part::Face).collect(),
        };
    }

    pub fn picked_points(&self) -> Vec<u32> {
        self.picks.iter().filter_map(|p| if let Part::Point(k) = p { Some(*k) } else { None }).collect()
    }

    pub fn picked_edges(&self) -> Vec<[u32; 2]> {
        self.picks.iter().filter_map(|p| if let Part::Edge(e) = p { Some(*e) } else { None }).collect()
    }

    pub fn picked_faces(&self) -> Vec<usize> {
        self.picks.iter().filter_map(|p| if let Part::Face(f) = p { Some(*f as usize) } else { None }).collect()
    }

    /// Every point the picks move, in the order they were picked.
    pub fn moved(&self) -> Vec<u32> {
        let mut seen = HashSet::new();
        let of = self.picks.iter().flat_map(|p| match p {
            Part::Point(k) => vec![*k],
            Part::Edge(e) => e.to_vec(),
            Part::Face(f) => self.cage.faces[*f as usize].clone(),
        });
        of.filter(|k| seen.insert(*k)).collect()
    }

    /// The box around the handles the picks move.
    pub fn extent(&self) -> Option<(DVec3, DVec3)> {
        let at = self.handles();
        let mut places = self.moved().into_iter().map(|k| DVec3::from(at[k as usize]));
        let first = places.next()?;
        Some(places.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
    }

    pub fn center(&self) -> Option<DVec3> {
        self.extent().map(|(lo, hi)| (lo + hi) / 2.0)
    }

    /// How far `pose` slides the whole body, None when it does anything else. Its planes of symmetry go along then.
    pub fn carried(&self, pose: &Pose) -> Option<DVec3> {
        let slid = pose.factor == DVec3::ONE && pose.turn == DQuat::IDENTITY;
        (slid && self.moved().len() == self.cage.points.len()).then_some(pose.shift)
    }

    /// The cage once the picks take `pose`.
    pub fn posed(&self, pose: &Pose) -> Result<Cage, Refusal> {
        let mut cage = self.cage.clone();
        let moved = self.moved();
        // The surface moves, turns and sizes with its whole cage, so nothing has to be solved for.
        let whole = moved.len() == cage.points.len();
        let from = if whole || self.on_cage { cage.points.clone() } else { self.rest() };
        let mut covered = HashSet::new();
        let mut to = Vec::with_capacity(moved.len());
        for k in moved {
            // Of two that mirror each other the first picked leads.
            if covered.contains(&k) {
                continue;
            }
            covered.extend(self.mirror.points(&[k]));
            to.push((k, pose.place(from[k as usize])));
        }
        if whole || self.on_cage {
            cage.move_points(&to, &self.mirror);
        } else {
            cage.move_spots(&to, &self.mirror)?;
        }
        Ok(cage)
    }

    fn rest(&self) -> Vec<P3> {
        let mut spots = self.smooth.shape(&self.cage.points).spots;
        spots.truncate(self.cage.points.len());
        spots
    }

    /// Mirrors every change across the plane square to `axis`, making the cage its own mirror image first if it is
    /// not yet.
    pub fn mirrored(&self, axis: usize, on: bool) -> Result<(Cage, Vec<usize>), Refusal> {
        let mut axes: Vec<usize> = self.axes.iter().copied().filter(|a| *a != axis).collect();
        let mut cage = self.cage.clone();
        if on {
            axes.push(axis);
            axes.sort_unstable();
            if Mirror::new(&cage, &axes).is_none() {
                for a in &axes {
                    cage.make_symmetric(*a)?;
                }
                Mirror::new(&cage, &axes).ok_or(Refusal::Unfit)?;
            }
        }
        Ok((cage, axes))
    }
}
