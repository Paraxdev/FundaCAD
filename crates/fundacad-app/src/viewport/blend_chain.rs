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

fn ends(line: &[Vec3]) -> Option<[(Vec3, Vec3); 2]> {
    let [first, second, ..] = line else { return None };
    let [.., prev, last] = line else { return None };
    Some([(*first, (*second - *first).normalize_or_zero()), (*last, (*last - *prev).normalize_or_zero())])
}

/// The edges of one body's `lines` reached from `start` across shared endpoints whose end tangents line up, breadth
/// first, `start` first.
pub(super) fn tangent_chain(lines: &[Vec<Vec3>], start: usize, tol: f32) -> Vec<usize> {
    let g1 = G1_DEGREES.to_radians().cos();
    let mut chain = vec![start];
    let mut queue = vec![start];
    while let Some(cur) = queue.pop() {
        let Some(cur_ends) = lines.get(cur).and_then(|l| ends(l)) else { continue };
        for (p, t) in cur_ends {
            for (cand, line) in lines.iter().enumerate() {
                if chain.contains(&cand) {
                    continue;
                }
                let joins =
                    ends(line).is_some_and(|oe| oe.iter().any(|(q, u)| p.distance(*q) <= tol && t.dot(*u).abs() >= g1));
                if joins {
                    chain.push(cand);
                    queue.push(cand);
                }
            }
        }
    }
    chain
}

/// Each member's chain id, recorded when its gesture added it, since the preview rounds the chain away and it could
/// not be found again on the model shown. A member with none, as a saved blend opened for edit, is its own chain.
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
