//! A generated shape as the engine's `generateShape` answers it, with the creases its look needs.

use std::collections::HashMap;

use glam::Vec3;
use serde_json::{Map, Value};

/// Two faces that meet at less than this many degrees are one smooth surface, with no crease drawn between them.
const SMOOTH: f32 = 24.0;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub indices: Vec<u32>,
    pub creases: Vec<[Vec3; 2]>,
}

fn triples(v: &Value) -> Option<Vec<Vec3>> {
    let n: Vec<f32> = v.as_array()?.iter().map(|n| n.as_f64().map(|n| n as f32)).collect::<Option<_>>()?;
    (n.len() % 3 == 0).then(|| n.chunks_exact(3).map(Vec3::from_slice).collect())
}

impl Mesh {
    pub fn read(reply: &Map<String, Value>) -> Option<Mesh> {
        let m = reply.get("mesh")?;
        let positions = triples(m.get("positions")?)?;
        let normals = triples(m.get("normals")?)?;
        let indices: Vec<u32> =
            m.get("indices")?.as_array()?.iter().map(|n| n.as_u64().map(|n| n as u32)).collect::<Option<_>>()?;
        let sound = !indices.is_empty()
            && indices.len() % 3 == 0
            && normals.len() == positions.len()
            && indices.iter().all(|i| (*i as usize) < positions.len())
            && positions.iter().chain(&normals).all(|p| p.is_finite());
        if !sound {
            return None;
        }
        let creases = creases(&positions, &normals, &indices);
        Some(Mesh { positions, normals, indices, creases })
    }

    /// The lowest point along the shape's own Z, how far it reaches below where it is placed.
    pub fn low(&self) -> f32 {
        self.positions.iter().map(|p| p.z).fold(f32::INFINITY, f32::min).min(1e9)
    }
}

/// Every triangle side where the surface turns sharply. The engine shares no vertex between two faces, so the sides
/// are matched by where they are.
fn creases(positions: &[Vec3], normals: &[Vec3], indices: &[u32]) -> Vec<[Vec3; 2]> {
    let extent = positions.iter().map(|p| p.abs().max_element()).fold(0.0, f32::max).max(1e-6);
    let key = |p: Vec3| (p / extent * 1e5).round().as_ivec3().to_array();
    let mut sides: HashMap<[[i32; 3]; 2], (usize, usize, Vec<[Vec3; 2]>)> = HashMap::new();
    for t in indices.chunks_exact(3) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (a, b) = (a as usize, b as usize);
            let (ka, kb) = (key(positions[a]), key(positions[b]));
            if ka == kb {
                continue;
            }
            let (k, a, b) = if ka < kb { ([ka, kb], a, b) } else { ([kb, ka], b, a) };
            sides.entry(k).or_insert_with(|| (a, b, Vec::new())).2.push([normals[a], normals[b]]);
        }
    }
    let cos = SMOOTH.to_radians().cos();
    let sharp =
        |n: &[[Vec3; 2]]| n.len() == 1 || n.iter().skip(1).any(|m| m[0].dot(n[0][0]) < cos || m[1].dot(n[0][1]) < cos);
    let mut out: Vec<[Vec3; 2]> =
        sides.values().filter(|s| sharp(&s.2)).map(|s| [positions[s.0], positions[s.1]]).collect();
    out.sort_by(|a, b| a[0].to_array().partial_cmp(&b[0].to_array()).unwrap_or(std::cmp::Ordering::Equal));
    out
}
