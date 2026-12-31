//! Finds an edge again after a rebuild that a typed size caused. Its number says nothing, a rebuild numbers the edges
//! anew, so it is looked for where that size can have put it.

#[cfg(test)]
#[path = "edge_follow_tests.rs"]
mod tests;

use glam::Vec3;

use super::{edge_ends, edges};

/// Past this many ways a point can have gone, an edge that moved is given up on.
const MOST: usize = 64;

/// Where the sizes typed since an edge was read can have put its points.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Drift {
    by: Vec<Vec3>,
    /// What the radii can have grown by.
    grown: Vec<f32>,
}

impl Default for Drift {
    fn default() -> Self {
        Self { by: vec![Vec3::ZERO], grown: vec![0.0] }
    }
}

impl Drift {
    /// A size was typed that moves an end of its edge by one of `ways`.
    pub fn moved(&mut self, ways: impl IntoIterator<Item = Vec3>) {
        let was = self.by.clone();
        for way in ways.into_iter().filter(|w| *w != Vec3::ZERO) {
            self.by.extend(was.iter().map(|b| *b + way));
        }
        self.by.truncate(MOST);
    }

    pub fn grew(&mut self, radius: f32) {
        let was = self.grown.clone();
        self.grown.extend(was.iter().map(|g| g + radius));
        self.grown.truncate(MOST);
    }

    /// Whether `was` can have become `now`.
    fn joins(&self, was: &[Vec3], now: &[Vec3], tol: f32) -> bool {
        let ends = |l: &[Vec3]| Some((*l.first()?, *l.last()?));
        let (Some((a, b)), Some((c, d))) = (ends(was), ends(now)) else { return false };
        match (edges::straight(was), edges::straight(now)) {
            (Some(way), Some(new)) => {
                // Beside a round an end also slides along its own edge.
                let slid = |p: Vec3, q: Vec3| {
                    let off = |by: &Vec3, g: f32| q.distance(p + *by + way * g) <= tol;
                    self.by.iter().any(|by| self.grown.iter().any(|g| off(by, *g) || off(by, -g)))
                };
                way.dot(new).abs() > 0.9999 && ((slid(a, c) && slid(b, d)) || (slid(a, d) && slid(b, c)))
            }
            (None, None) => {
                let (Some(old), Some(new)) = (edge_ends::circle(was, tol), edge_ends::circle(now, tol)) else {
                    return false;
                };
                if old.closed != new.closed || old.axis.dot(new.axis).abs() < 0.9999 {
                    return false;
                }
                let out = |p: Vec3, c: &edge_ends::Circle| (p - c.center) / c.radius;
                let (u, v, s, t) = (out(a, &old), out(b, &old), out(c, &new), out(d, &new));
                let near = |a: Vec3, b: Vec3| a.distance(b) * new.radius <= tol;
                if !old.closed && !((near(u, s) && near(v, t)) || (near(u, t) && near(v, s))) {
                    return false;
                }
                // The center of a rounded corner goes away from the corner as the radius grows.
                let inward = if old.closed { Vec3::ZERO } else { (u + v) / (1.0 + u.dot(v)).max(1e-3) };
                self.grown.iter().filter(|g| (old.radius + **g - new.radius).abs() <= tol).any(|g| {
                    let at = |by: &Vec3, back: f32| new.center.distance(old.center + *by - inward * back) <= tol;
                    self.by.iter().any(|by| at(by, 0.0) || at(by, *g))
                })
            }
            _ => false,
        }
    }

    /// The edge of `now` that edge `ei` of `was` became. None unless it is the only one that can be, and no other edge
    /// can have become it.
    pub fn find(&self, was: &[Vec<Vec3>], ei: usize, now: &[Vec<Vec3>], tol: f32) -> Option<usize> {
        let old = was.get(ei)?;
        let mut into = (0..now.len()).filter(|i| self.joins(old, &now[*i], tol));
        let found = into.next().filter(|_| into.next().is_none())?;
        (was.iter().filter(|l| self.joins(l, &now[found], tol)).count() == 1).then_some(found)
    }
}
