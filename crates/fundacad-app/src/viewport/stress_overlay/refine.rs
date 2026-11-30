//! FundaCAD 1's stressSurface.ts: the stress surface as drawn, a crease aware Loop subdivision of the engine's tet
//! boundary, for display only. Readings keep coming from the engine surface through the parent map.

use std::collections::HashMap;

/// 200 000 drawn triangles are about 100 000 vertices.
pub const DRAWN_BUDGET: usize = 200_000;

// An edge stays sharp between two B-rep faces folded more than this, or between any two triangles folded more than
// CREASE_ANY, so a box stays a box and a fixed face is not pulled off its support.
const CREASE_FACES_DEG: f64 = 15.;
const CREASE_ANY_DEG: f64 = 40.;

const CHILD_CORNERS: [usize; 12] = [0, 3, 5, 3, 1, 4, 5, 4, 2, 3, 4, 5];

/// How many times to subdivide `triangles` engine triangles to stay inside `budget` drawn ones.
pub fn refine_level(triangles: usize, budget: usize) -> u8 {
    if triangles == 0 {
        0
    } else if triangles * 16 <= budget {
        2
    } else if triangles * 4 <= budget {
        1
    } else {
        0
    }
}

/// The engine's surface, flat arrays as the reply carries them.
pub struct Engine<'a> {
    pub positions: &'a [f64],
    pub indices: &'a [u32],
    /// One B-rep face per triangle, ignored unless it has one per triangle.
    pub face_ids: &'a [u32],
    pub values: &'a [f64],
    /// Ignored unless it has three numbers per vertex.
    pub displacement: &'a [f64],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Refined {
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    pub values: Vec<f64>,
    pub displacement: Option<Vec<f64>>,
    /// The engine triangle each drawn triangle lies in.
    pub parent: Vec<u32>,
    /// Per drawn triangle, (u, v) of each corner in its parent, the parent's corners weighing (1 - u - v, u, v).
    pub local: Vec<[f64; 6]>,
}

struct Level {
    positions: Vec<f64>,
    indices: Vec<u32>,
    face_ids: Option<Vec<u32>>,
    values: Vec<f64>,
    displacement: Option<Vec<f64>>,
    parent: Vec<u32>,
    local: Vec<[f64; 6]>,
}

pub fn refine_surface(s: &Engine, level: u8) -> Refined {
    let triangles = s.indices.len() / 3;
    let mut m = Level {
        positions: s.positions.to_vec(),
        indices: s.indices[..triangles * 3].to_vec(),
        face_ids: (s.face_ids.len() == triangles).then(|| s.face_ids.to_vec()),
        values: s.values.to_vec(),
        displacement: (s.displacement.len() == s.positions.len()).then(|| s.displacement.to_vec()),
        parent: (0..triangles as u32).collect(),
        local: vec![[0., 0., 1., 0., 0., 1.]; triangles],
    };
    for _ in 0..level {
        m = loop_once(m);
    }
    Refined {
        positions: m.positions,
        indices: m.indices,
        values: m.values,
        displacement: m.displacement,
        parent: m.parent,
        local: m.local,
    }
}

fn loop_once(m: Level) -> Level {
    let p = &m.positions;
    let idx = &m.indices;
    let nv = p.len() / 3;
    let nt = idx.len() / 3;
    let at = |v: u32, c: usize| p[v as usize * 3 + c];

    let normals: Vec<[f64; 3]> = (0..nt)
        .map(|t| {
            let (a, b, c) = (idx[t * 3], idx[t * 3 + 1], idx[t * 3 + 2]);
            let u: [f64; 3] = std::array::from_fn(|k| at(b, k) - at(a, k));
            let v: [f64; 3] = std::array::from_fn(|k| at(c, k) - at(a, k));
            let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            let len = if len > 0. { len } else { 1. };
            n.map(|x| x / len)
        })
        .collect();

    // Edges: endpoints, the triangles on them and the corner opposite in the first two.
    let mut edge_of = vec![0u32; nt * 3];
    let mut keys: HashMap<u64, u32> = HashMap::with_capacity(nt * 2);
    let (mut ea, mut eb) = (Vec::new(), Vec::new());
    let mut tris: Vec<[u32; 2]> = Vec::new();
    let mut opp: Vec<[u32; 2]> = Vec::new();
    let mut count: Vec<u32> = Vec::new();
    for t in 0..nt {
        for k in 0..3 {
            let a = idx[t * 3 + k];
            let b = idx[t * 3 + (k + 1) % 3];
            let c = idx[t * 3 + (k + 2) % 3];
            let key = u64::from(a.min(b)) * nv as u64 + u64::from(a.max(b));
            let e = *keys.entry(key).or_insert_with(|| {
                ea.push(a);
                eb.push(b);
                tris.push([t as u32, u32::MAX]);
                opp.push([c, u32::MAX]);
                count.push(0);
                (ea.len() - 1) as u32
            }) as usize;
            if count[e] == 1 {
                tris[e][1] = t as u32;
                opp[e][1] = c;
            }
            count[e] += 1;
            edge_of[t * 3 + k] = e as u32;
        }
    }
    let ne = ea.len();
    let (cos_faces, cos_any) = (CREASE_FACES_DEG.to_radians().cos(), CREASE_ANY_DEG.to_radians().cos());
    let crease: Vec<bool> = (0..ne)
        .map(|e| {
            if count[e] != 2 {
                return true;
            }
            let [t0, t1] = tris[e].map(|t| t as usize);
            let cos = (0..3).map(|k| normals[t0][k] * normals[t1][k]).sum::<f64>();
            let other_face = m.face_ids.as_ref().is_some_and(|f| f[t0] != f[t1]);
            cos < cos_any || (other_face && cos < cos_faces)
        })
        .collect();

    let mut fields: Vec<&[f64]> = vec![p.as_slice()];
    if let Some(d) = &m.displacement {
        fields.push(d);
    }
    let mut valence = vec![0u32; nv];
    let mut creases = vec![0u32; nv];
    let mut ring_sum = vec![vec![0f64; nv * 3]; fields.len()];
    let mut crease_sum = vec![vec![0f64; nv * 3]; fields.len()];
    for e in 0..ne {
        let (a, b) = (ea[e] as usize, eb[e] as usize);
        valence[a] += 1;
        valence[b] += 1;
        if crease[e] {
            creases[a] += 1;
            creases[b] += 1;
        }
        for (i, f) in fields.iter().enumerate() {
            for c in 0..3 {
                ring_sum[i][a * 3 + c] += f[b * 3 + c];
                ring_sum[i][b * 3 + c] += f[a * 3 + c];
                if crease[e] {
                    crease_sum[i][a * 3 + c] += f[b * 3 + c];
                    crease_sum[i][b * 3 + c] += f[a * 3 + c];
                }
            }
        }
    }

    let nn = nv + ne;
    let next: Vec<Vec<f64>> = fields
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let mut out = vec![0f64; nn * 3];
            for v in 0..nv {
                let n = valence[v];
                for c in 0..3 {
                    let x = f[v * 3 + c];
                    out[v * 3 + c] = if creases[v] == 2 {
                        0.75 * x + 0.125 * crease_sum[i][v * 3 + c]
                    } else if creases[v] < 2 && n > 0 {
                        let beta = if n == 3 { 3. / 16. } else { 3. / (8. * f64::from(n)) };
                        (1. - f64::from(n) * beta) * x + beta * ring_sum[i][v * 3 + c]
                    } else {
                        x
                    };
                }
            }
            for e in 0..ne {
                let (a, b) = (ea[e] as usize, eb[e] as usize);
                for c in 0..3 {
                    let mid = f[a * 3 + c] + f[b * 3 + c];
                    out[(nv + e) * 3 + c] = if crease[e] {
                        mid / 2.
                    } else {
                        let [o0, o1] = opp[e].map(|o| o as usize);
                        0.375 * mid + 0.125 * (f[o0 * 3 + c] + f[o1 * 3 + c])
                    };
                }
            }
            out
        })
        .collect();

    // The colour keeps its engine value at old vertices, so the peak stays the peak; all weights are positive, so no
    // drawn value leaves the engine's range.
    let mut values = Vec::with_capacity(nn);
    values.extend_from_slice(&m.values[..nv.min(m.values.len())]);
    values.resize(nv, 0.);
    for e in 0..ne {
        let mid = m.values[ea[e] as usize] + m.values[eb[e] as usize];
        values.push(if crease[e] {
            mid / 2.
        } else {
            0.375 * mid + 0.125 * (m.values[opp[e][0] as usize] + m.values[opp[e][1] as usize])
        });
    }

    let mut indices = Vec::with_capacity(nt * 12);
    let mut face_ids = m.face_ids.as_ref().map(|_| Vec::with_capacity(nt * 4));
    let mut parent = Vec::with_capacity(nt * 4);
    let mut local = Vec::with_capacity(nt * 4);
    for t in 0..nt {
        let (a, b, c) = (idx[t * 3], idx[t * 3 + 1], idx[t * 3 + 2]);
        let ab = (nv as u32) + edge_of[t * 3];
        let bc = (nv as u32) + edge_of[t * 3 + 1];
        let ca = (nv as u32) + edge_of[t * 3 + 2];
        indices.extend_from_slice(&[a, ab, ca, ab, b, bc, ca, bc, c, ab, bc, ca]);
        // Corner (u, v) of a, b, c in the engine parent, then of the edge midpoints between them.
        let l = m.local[t];
        let corners = [
            [l[0], l[1]],
            [l[2], l[3]],
            [l[4], l[5]],
            [(l[0] + l[2]) / 2., (l[1] + l[3]) / 2.],
            [(l[2] + l[4]) / 2., (l[3] + l[5]) / 2.],
            [(l[4] + l[0]) / 2., (l[5] + l[1]) / 2.],
        ];
        for child in CHILD_CORNERS.chunks_exact(3) {
            let [p0, p1, p2] = [corners[child[0]], corners[child[1]], corners[child[2]]];
            local.push([p0[0], p0[1], p1[0], p1[1], p2[0], p2[1]]);
            parent.push(m.parent[t]);
            if let (Some(out), Some(f)) = (face_ids.as_mut(), m.face_ids.as_ref()) {
                out.push(f[t]);
            }
        }
    }

    let mut next = next.into_iter();
    Level {
        positions: next.next().unwrap_or_default(),
        indices,
        face_ids,
        values,
        displacement: next.next(),
        parent,
        local,
    }
}

#[cfg(test)]
#[path = "refine_tests.rs"]
mod tests;
