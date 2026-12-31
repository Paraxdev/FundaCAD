//! What trace.wgsl reads of the scene's lights besides their own rows: a chance for each sun and a tree over the rest,
//! which a light sample walks towards the lights that matter at its point (after Conty Estevez and Kulla 2018), so its
//! cost grows with the tree's depth and not with the number of lights.

use std::f32::consts::{FRAC_PI_2, PI};

use crate::lamps::{lum, norm, pack, point_intensity, Lamp, LampKind, LAMP_VEC4S, UNIT_M};

/// Vec4s of a node: its sphere, the cone its lights face in, then their power, how far past the cone they shine, their
/// count and the first one's place after the suns.
pub const NODE_VEC4S: usize = 3;
/// Beside the first light's place, when no ray can hit a light of the node.
const POINTS_ONLY: u32 = 1 << 31;

/// The lights' rows, the suns first, and the nodes, a node's near half right after it and its far half after that.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    pub lamps: Vec<[f32; 4]>,
    pub suns: usize,
    pub nodes: Vec<[f32; 4]>,
}

#[derive(Debug, Clone, Copy)]
struct Node {
    centre: [f32; 3],
    radius: f32,
    axis: [f32; 3],
    /// Half angle of the directions its lights face, and of the light around each.
    faces: f32,
    shines: f32,
    /// Luminance of the intensity along a light's own axis.
    power: f32,
    points: bool,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn leaf(l: &Lamp) -> Node {
    let power = lum(l.color) * l.power;
    let base = Node {
        centre: l.position,
        radius: l.radius.max(0.0),
        axis: norm(l.direction),
        faces: 0.0,
        shines: FRAC_PI_2,
        power: lum(l.color) * point_intensity(l.power),
        points: l.radius <= 0.0,
    };
    match l.kind {
        LampKind::Spot => Node { shines: (l.spot_angle.clamp(1.0, 180.0) * 0.5).to_radians(), ..base },
        LampKind::Area => {
            let half = l.size.map(|s| s.max(1e-3) * 0.5);
            Node { radius: half[0].hypot(half[1]), power: power / (PI * UNIT_M * UNIT_M), points: false, ..base }
        }
        LampKind::Point | LampKind::Sun => Node { faces: PI, ..base },
    }
}

/// The cone around two, turned from the wider towards the other.
fn cone(a: ([f32; 3], f32), b: ([f32; 3], f32)) -> ([f32; 3], f32) {
    let (a, b) = if a.1 >= b.1 { (a, b) } else { (b, a) };
    let between = dot(a.0, b.0).clamp(-1.0, 1.0).acos();
    if (between + b.1).min(PI) <= a.1 {
        return a;
    }
    let half = (a.1 + between + b.1) * 0.5;
    let along = dot(a.0, b.0);
    let side = [0, 1, 2].map(|k| b.0[k] - a.0[k] * along);
    let len = dot(side, side).sqrt();
    if half >= PI || len < 1e-6 {
        return (a.0, PI);
    }
    let (s, c) = (half - a.1).sin_cos();
    (norm([0, 1, 2].map(|k| a.0[k] * c + side[k] / len * s)), half)
}

fn around(a: &Node, b: &Node) -> Node {
    let to = sub(b.centre, a.centre);
    let gap = dot(to, to).sqrt();
    let (centre, radius) = if gap + b.radius <= a.radius {
        (a.centre, a.radius)
    } else if gap + a.radius <= b.radius {
        (b.centre, b.radius)
    } else {
        let r = (gap + a.radius + b.radius) * 0.5;
        ([0, 1, 2].map(|k| a.centre[k] + to[k] * ((r - a.radius) / gap)), r)
    };
    let (axis, faces) = cone((a.axis, a.faces), (b.axis, b.faces));
    Node {
        centre,
        radius,
        axis,
        faces,
        shines: a.shines.max(b.shines),
        power: a.power + b.power,
        points: a.points && b.points,
    }
}

/// The nodes over `list`, which it sorts so each covers a run of it. `first` is the run's place.
fn build(list: &mut [Lamp], first: usize, out: &mut Vec<[f32; 4]>) -> Node {
    let at = out.len();
    out.resize(at + NODE_VEC4S, [0.0; 4]);
    let n = list.len();
    let node = if n == 1 {
        leaf(&list[0])
    } else {
        let span = |k: usize| {
            let v = list.iter().map(|l| l.position[k]);
            v.clone().fold(f32::MIN, f32::max) - v.fold(f32::MAX, f32::min)
        };
        let axis = (0..3).max_by(|a, b| span(*a).total_cmp(&span(*b))).expect("three axes");
        list.sort_by(|a, b| a.position[axis].total_cmp(&b.position[axis]));
        let (near, far) = list.split_at_mut(n / 2);
        let near = build(near, first, out);
        let far = build(far, first + n / 2, out);
        around(&near, &far)
    };
    let place = first as u32 | if node.points { POINTS_ONLY } else { 0 };
    let [x, y, z] = node.centre;
    // A little over, so a light at the edge is not lost to rounding.
    out[at] = [x, y, z, node.radius * 1.0001];
    out[at + 1] = [node.axis[0], node.axis[1], node.axis[2], node.faces + 1e-3];
    out[at + 2] = [node.power, node.shines, f32::from_bits(n as u32), f32::from_bits(place)];
    node
}

pub fn table(lamps: &[Lamp]) -> Table {
    let (suns, mut rest): (Vec<Lamp>, Vec<Lamp>) = lamps.iter().partition(|l| l.kind == LampKind::Sun);
    let mut nodes = vec![];
    if !rest.is_empty() {
        build(&mut rest, 0, &mut nodes);
    }
    let strength = |l: &Lamp| lum(l.color) * l.power;
    let total: f32 = suns.iter().map(strength).sum();
    let mut rows = Vec::with_capacity(lamps.len() * LAMP_VEC4S);
    for l in &suns {
        let mut r = pack(l);
        r[2][3] = strength(l) / total;
        r[4][3] = total;
        rows.extend(r);
    }
    rows.extend(rest.iter().flat_map(pack));
    Table { lamps: rows, suns: suns.len(), nodes }
}

#[cfg(test)]
#[path = "lamp_tree_tests.rs"]
mod tests;
