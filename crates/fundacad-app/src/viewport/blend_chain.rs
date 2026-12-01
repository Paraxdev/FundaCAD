//! FundaCAD 1's tangent chains for Fillet / Chamfer: a picked edge takes along every edge it runs on into without a
//! corner, since a blend cannot end mid tangency, and the chain toggles as one unit.

use glam::Vec3;
use serde_json::Value;

/// edgeFeatureTool.ts tangentChain: end tangents within 10 degrees join.
const G1_DEGREES: f32 = 10.0;

/// The endpoint coincidence tolerance for a model of this box, as FC1 sizes it from the build's diagonal.
pub(super) fn join_tol(aabb: Option<(Vec3, Vec3)>) -> f32 {
    let diag = aabb.map_or(100.0, |(min, max)| min.distance(max));
    (1e-5 * diag).max(1e-4)
}

/// A tangent off the first chord this far is no arc's, the chord stands.
const FIT_COS: f32 = 0.5;

/// The unit tangent at the first of `pts` into the line, the tangent of the circle through its first three distinct
/// points, so a coarsely drawn arc's end is not off by half a segment's turn as its first chord is.
fn end_tangent(mut pts: impl Iterator<Item = Vec3>) -> Option<Vec3> {
    let a = pts.next()?;
    let mut kept: Vec<Vec3> = Vec::with_capacity(2);
    for p in pts {
        if p != kept.last().copied().unwrap_or(a) {
            kept.push(p);
            if kept.len() == 2 {
                break;
            }
        }
    }
    let b = *kept.first()?;
    let chord = (b - a).normalize_or_zero();
    let Some(&c) = kept.get(1) else { return Some(chord).filter(|t| *t != Vec3::ZERO) };
    // The inversion about `a` takes the circle through a, b and c to the line through b' and c', which runs along
    // the circle's tangent at `a`.
    let (ab, ac) = (b - a, c - a);
    let fit = (ab / ab.length_squared() - ac / ac.length_squared()).normalize_or_zero();
    let t = if fit.is_finite() && fit.dot(chord) >= FIT_COS { fit } else { chord };
    Some(t).filter(|t| *t != Vec3::ZERO)
}

/// Each end's point and the unit tangent leaving it into the line, see `end_tangent`.
fn ends(line: &[Vec3]) -> Option<[(Vec3, Vec3); 2]> {
    let (first, last) = (*line.first()?, *line.last()?);
    let head = end_tangent(line.iter().copied())?;
    let tail = -end_tangent(line.iter().rev().copied())?;
    Some([(first, head), (last, tail)])
}

/// The edges of one body's `lines` reached from `start` across shared endpoints whose end tangents line up, breadth
/// first, `start` first. The `smooth` edges, where tangent faces meet, are not walked into from a sharp start, the
/// engine refuses a blend that holds one.
pub(super) fn tangent_chain(lines: &[Vec<Vec3>], start: usize, tol: f32, smooth: &[u32]) -> Vec<usize> {
    let g1 = G1_DEGREES.to_radians().cos();
    let mut blocked = vec![false; lines.len()];
    for &e in smooth {
        if let Some(b) = blocked.get_mut(e as usize) {
            *b = true;
        }
    }
    let walk_smooth = blocked.get(start) == Some(&true);
    let all_ends: Vec<_> = lines.iter().map(|l| ends(l)).collect();
    let mut taken = vec![false; lines.len()];
    let Some(seen) = taken.get_mut(start) else { return vec![start] };
    *seen = true;
    let mut chain = vec![start];
    let mut queue = vec![start];
    while let Some(cur) = queue.pop() {
        let Some(cur_ends) = all_ends[cur] else { continue };
        for (p, t) in cur_ends {
            for (cand, oe) in all_ends.iter().enumerate() {
                if taken[cand] || (!walk_smooth && blocked[cand]) {
                    continue;
                }
                let joins = oe.is_some_and(|oe| oe.iter().any(|(q, u)| p.distance(*q) <= tol && t.dot(*u).abs() >= g1));
                if joins {
                    taken[cand] = true;
                    chain.push(cand);
                    queue.push(cand);
                }
            }
        }
    }
    chain
}

/// Each member's chain id, recorded when its gesture added it, since the preview rounds the chain away and it could
/// not be found again on the model shown. Members with none, as a saved blend opened for edit or entries a rebuild
/// wrote anew, are chained again from their kept lines by `regroup`, one with no line is its own chain.
#[derive(Default)]
pub struct Chains {
    ids: Vec<(Value, u32)>,
    next: u32,
}

impl Chains {
    fn of(&self, entry: &Value) -> Option<u32> {
        self.ids.iter().find(|(e, _)| e == entry).map(|(_, c)| *c)
    }

    /// One new chain for the members a single gesture added.
    pub fn join(&mut self, added: &[Value]) {
        self.next += 1;
        self.ids.retain(|(e, _)| !added.contains(e));
        self.ids.extend(added.iter().map(|e| (e.clone(), self.next)));
    }

    /// The `members` with no chain id whose lines run on into each other tangentially become one chain each. Members
    /// with an id keep it, a Shift pick of one edge of a chain stays alone.
    pub fn regroup(&mut self, members: &[(Value, Vec<Vec3>)], tol: f32) {
        let orphans: Vec<&(Value, Vec<Vec3>)> = members.iter().filter(|(e, _)| self.of(e).is_none()).collect();
        let lines: Vec<Vec<Vec3>> = orphans.iter().map(|(_, l)| l.clone()).collect();
        let mut grouped = vec![false; orphans.len()];
        for i in 0..orphans.len() {
            if grouped[i] {
                continue;
            }
            let chain = tangent_chain(&lines, i, tol, &[]);
            for &k in &chain {
                grouped[k] = true;
            }
            if chain.len() > 1 {
                let added: Vec<Value> = chain.iter().map(|&k| orphans[k].0.clone()).collect();
                self.join(&added);
            }
        }
    }

    /// Entry `i` and the other entries of its chain.
    pub fn mates(&self, entries: &[Value], i: usize) -> Vec<Value> {
        let Some(entry) = entries.get(i) else { return Vec::new() };
        match self.of(entry) {
            Some(c) => entries.iter().filter(|e| self.of(e) == Some(c)).cloned().collect(),
            None => vec![entry.clone()],
        }
    }
}

#[cfg(test)]
#[path = "blend_chain_tests.rs"]
mod tests;
