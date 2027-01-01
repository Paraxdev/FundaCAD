//! FC1 keyCursor.ts and the cursor half of keyDrawFlow.ts: arrows step the draw cursor along the grid, Tab walks the
//! snaps near it, and Enter places where the keys left it.

use glam::DVec2;

use super::point_entry::{self, Field, Problem};
use super::snap::{self, Cand, Snap};
use super::{grid, Editor};

// The solver's coincidence bucket, so a typed point that lands this close counts as that anchor.
pub const COINCIDENT_MM: f64 = 1e-3;

// A sketch with large projected polylines has tens of thousands of candidates.
const RING_LIMIT: usize = 16;

/// The highest priority candidate within COINCIDENT_MM of `p`.
pub fn hit_at(p: DVec2, cands: &[Cand]) -> Option<&Cand> {
    cands.iter().filter(|c| c.p.distance(p) <= COINCIDENT_MM).fold(None, |best: Option<&Cand>, c| match best {
        Some(b) if b.priority >= c.priority => Some(b),
        _ => Some(c),
    })
}

fn walkable(c: &Cand, from: DVec2, skip: &[DVec2]) -> bool {
    c.p.distance(from) > COINCIDENT_MM && !skip.iter().any(|s| c.p.distance(*s) <= COINCIDENT_MM)
}

/// The snaps Tab walks: nearest first from `from`, one per spot (highest priority), none on `from` or `skip`.
pub fn snap_ring(from: DVec2, cands: &[Cand], skip: &[DVec2], limit: usize) -> Vec<Cand> {
    let order = |a: &(&Cand, f64), b: &(&Cand, f64)| {
        let d = a.1 - b.1;
        if d.abs() > 1e-9 {
            return d.total_cmp(&0.);
        }
        b.0.priority.cmp(&a.0.priority).then(a.0.p.x.total_cmp(&b.0.p.x)).then(a.0.p.y.total_cmp(&b.0.p.y))
    };
    let mut near: Vec<(&Cand, f64)> =
        cands.iter().filter(|c| walkable(c, from, skip)).map(|c| (c, c.p.distance(from))).collect();
    near.sort_by(order);
    let mut kept: Vec<(&Cand, f64)> = Vec::new();
    for n in near {
        if let Some(twin) = kept.iter().position(|k| k.0.p.distance(n.0.p) <= COINCIDENT_MM) {
            if n.0.priority > kept[twin].0.priority {
                kept[twin] = n;
            }
        } else if kept.len() < limit {
            kept.push(n);
        } else if n.1 - kept[kept.len() - 1].1 > COINCIDENT_MM {
            break;
        }
    }
    kept.sort_by(order);
    kept.into_iter().map(|k| k.0.clone()).collect()
}

// Strips the float fuzz of a multiple (0.30000000000000004).
fn clean(v: f64) -> f64 {
    (v * 1e9).round() / 1e9
}

/// The next lattice line past `v`, so a value off the lattice lands on it and one on it moves a whole step.
pub fn step_coord(v: f64, step: f64, dir: f64) -> f64 {
    let k = v / step;
    clean(if dir > 0. { ((k + 1e-6).floor() + 1.) * step } else { ((k - 1e-6).ceil() - 1.) * step })
}

pub fn fine_step(step: f64) -> f64 {
    grid::nice_step(step / 5.).max(grid::MIN_SNAP_STEP)
}

pub fn coarse_step(step: f64) -> f64 {
    grid::nice_step(step * 5.)
}

/// Up is +Y and Right is +X of the sketch plane, whichever way the camera looks at it.
pub fn arrow(key: &str) -> Option<(Field, f64)> {
    match key {
        "right" => Some((Field::X, 1.)),
        "left" => Some((Field::X, -1.)),
        "up" => Some((Field::Y, 1.)),
        "down" => Some((Field::Y, -1.)),
        _ => None,
    }
}

fn snap_of(p: DVec2, c: Option<&Cand>) -> Snap {
    match c {
        Some(c) => Snap { p, ..Snap::at(c) },
        None => Snap::free(p),
    }
}

/// Tab's walk, frozen at its first Tab: `at` is None on the spot it started from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ring {
    pub from: DVec2,
    pub list: Vec<Cand>,
    pub at: Option<usize>,
}

/// An arrow moved the cursor since the last point, so Enter places there instead of opening X and Y.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyWalk {
    pub engaged: bool,
    pub ring: Option<Ring>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Mods {
    pub shift: bool,
    pub control: bool,
    pub alt: bool,
    pub meta: bool,
}

impl Editor {
    /// Arrows, Tab, Enter on a walked cursor and a held Enter in a draw tool, None when the key is not theirs, else
    /// the undo label of a shape it finished.
    pub fn cursor_key(&mut self, key: &str, held: bool, m: Mods, edge_on: bool) -> Option<Option<String>> {
        if !point_entry::opens(self.tool) || self.entry.is_some() || self.pattern.is_some() {
            return None;
        }
        // A repeat would place the seed the first press only opened.
        if key == "enter" && held && !m.meta {
            return Some(None);
        }
        if let Some((axis, dir)) = arrow(key) {
            return (!m.control && !edge_on && self.arrow_key(axis, dir, m.shift, m.alt)).then_some(None);
        }
        if key == "tab" {
            return (!m.control && !m.alt && !edge_on && self.tab_key(m.shift)).then_some(None);
        }
        let untouched = !self.dims_in.as_ref().is_some_and(|d| d.touched());
        let walked = self.key_walk.engaged && self.point_box.is_none() && untouched;
        if key != "enter" || m.shift || m.control || m.alt || !walked {
            return None;
        }
        if edge_on {
            self.notice = Some(crate::i18n::t("sketch.mode.edgeOn"));
            return Some(None);
        }
        Some(self.place_by_enter())
    }

    /// Undo or redo swapped the geometry, so Tab's stops and the snap under the cursor may be gone.
    pub(super) fn history_moved(&mut self) {
        self.key_walk.ring = None;
        self.along = None;
        if let Some(p) = self.cursor.as_ref().map(|c| c.p).filter(|_| self.key_walk.engaged) {
            let cands = self.key_cands();
            self.cursor = Some(snap_of(p, hit_at(p, &cands)));
        }
    }

    /// The cursor the arrows and Tab moved, the snap it stands on, and whether Tab is past its last stop.
    pub fn walked(&self) -> Option<(DVec2, Option<String>, bool)> {
        let c = self.cursor.as_ref().filter(|_| self.key_walk.engaged)?;
        let past = self.key_walk.ring.as_ref().is_some_and(|r| r.at.is_none());
        Some((c.p, snap::tag(c), past))
    }

    pub fn pointer_pressed(&mut self) {
        self.key_walk = KeyWalk::default();
    }

    fn key_cands(&self) -> Vec<Cand> {
        let mut cands = snap::candidates(&self.solved.entities, &self.plane);
        cands.extend_from_slice(&self.face_anchors);
        cands
    }

    /// The grid spacing on screen at the last hover, which the drawn grid and the snap lattice share.
    fn key_step(&self) -> f64 {
        snap::grid_step(snap::PIXEL_TOL / self.pick_tol)
    }

    fn key_move(&mut self, p: DVec2, c: Option<Cand>) {
        self.cursor = Some(snap_of(p, c.as_ref()));
        self.along = None;
        self.track_dims();
    }

    /// An arrow in a draw tool, false when it is not the cursor's: another tool, or text typed in a box.
    pub fn arrow_key(&mut self, axis: Field, dir: f64, shift: bool, alt: bool) -> bool {
        let typed = self.point_box.as_ref().is_some_and(|b| b.x_typed || b.y_typed);
        if !point_entry::opens(self.tool) || typed || self.dims_in.as_ref().is_some_and(|d| d.touched()) {
            return false;
        }
        let cell = self.key_step();
        let step = if shift {
            fine_step(cell)
        } else if alt {
            coarse_step(cell)
        } else {
            cell
        };
        let at = self.cursor.as_ref().map_or(DVec2::ZERO, |c| c.p);
        let mut p = at;
        let v = if axis == Field::X { &mut p.x } else { &mut p.y };
        *v = step_coord(*v, step, dir);
        // Back in from past the limit is let through, so a cursor a pointer left out there can return.
        let (now, was) = if axis == Field::X { (p.x, at.x) } else { (p.y, at.y) };
        if !point_entry::within(now) && now.abs() > was.abs() {
            self.notice = Some(Problem::TooFar(axis).text());
            return true;
        }
        self.key_walk = KeyWalk { engaged: true, ring: None };
        let cands = self.key_cands();
        let c = hit_at(p, &cands).cloned();
        self.key_move(p, c);
        true
    }

    /// Tab once an arrow moved the cursor and a snap is there to reach, Shift walking back.
    pub fn tab_key(&mut self, back: bool) -> bool {
        let untouched = !self.dims_in.as_ref().is_some_and(|d| d.touched());
        if !point_entry::opens(self.tool) || !self.key_walk.engaged || self.point_box.is_some() || !untouched {
            return false;
        }
        let cands = self.key_cands();
        if self.key_walk.ring.is_none() {
            let from = self.cursor.as_ref().map_or(DVec2::ZERO, |c| c.p);
            let skip: Vec<DVec2> = self.clicks.first().map(|c| c.p).into_iter().collect();
            let list = snap_ring(from, &cands, &skip, RING_LIMIT);
            if list.is_empty() {
                return false;
            }
            self.key_walk.ring = Some(Ring { from, list, at: None });
        }
        let Some(ring) = self.key_walk.ring.as_mut() else { return false };
        let last = ring.list.len() - 1;
        ring.at = match (back, ring.at) {
            (true, None) => Some(last),
            (true, Some(0)) => None,
            (true, Some(i)) => Some(i - 1),
            (false, Some(i)) if i >= last => None,
            (false, Some(i)) => Some(i + 1),
            (false, None) => Some(0),
        };
        let (p, c) = match ring.at {
            Some(i) => (ring.list[i].p, Some(ring.list[i].clone())),
            None => (ring.from, hit_at(ring.from, &cands).cloned()),
        };
        self.key_move(p, c);
        true
    }

    /// Enter after an arrow places the cursor with the snap it stands on, the undo label when a shape came of it.
    pub fn place_by_enter(&mut self) -> Option<String> {
        let p = self.cursor.as_ref().map_or(DVec2::ZERO, |c| c.p);
        if let Some(axis) = [(Field::X, p.x), (Field::Y, p.y)].into_iter().find(|a| !point_entry::within(a.1)) {
            self.notice = Some(Problem::TooFar(axis.0).text());
            return None;
        }
        let cands = self.key_cands();
        let at = snap_of(p, hit_at(p, &cands));
        self.key_walk = KeyWalk::default();
        self.cursor = Some(at.clone());
        self.exact = true;
        let r = self.click_at(at, p, 1.0, false);
        self.exact = false;
        self.track_dims();
        r
    }
}
