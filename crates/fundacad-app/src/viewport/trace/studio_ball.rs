//! The fixed studio scene a material preview is traced in: the turned ball of `studio_object` on a
//! checker floor that sweeps up into a back wall, under three area lamps and the Studio room, so every finish is seen the same way.

use super::rooms::{self, Room};
use super::studio_object;
use fundacad_tracer::{BodyDesc, Camera, Environment, Lamp, LampKind, Lamps, Lights, Look, Mesh, PageMaterial, Tracer};
use std::f32::consts::FRAC_PI_2;

/// Bump on any change here or in the tracer that alters the pixels, so cached previews are rendered again.
pub const RENDER_VERSION: u32 = 10;
pub const SIDE: u32 = 160;
/// The wide picture at the head of the material's fields, the same object with more floor beside it.
pub const WIDE: (u32, u32) = (384, 168);
pub const SAMPLES: u32 = 256;

pub const RADIUS: f32 = 10.0;
pub const CENTRE: [f32; 3] = [0.0, 0.0, RADIUS];
pub const CELL: f32 = 6.0;
pub const LIGHT_CELL: u32 = 0x5a5e64;
pub const DARK_CELL: u32 = 0x464a50;
pub const BACKGROUND: u32 = 0x2e3237;
/// Cells either side of x = 0 and the floor's near edge in cells.
pub const HALF_CELLS: i32 = 12;
/// Where the floor starts bending up into the wall.
pub const BEND_Y: f32 = 30.0;
pub const BEND_RADIUS: f32 = 25.0;
pub const WALL_TOP: f32 = 120.0;
const BEND_STEPS: u32 = 16;

pub const FOV: f32 = 28.0;
pub const DISTANCE: f32 = 56.0;
pub const ELEVATION_DEG: f32 = 14.0;

pub const ENV_INTENSITY: f32 = 0.03;
/// Low enough that a white ball still shows its shading.
pub const EXPOSURE: f32 = 0.65;
pub const BOUNCES: u32 = 12;

const OBJECT_KEY: &str = "studio-object";
const SWEEP_KEY: &str = "studio-sweep";

/// A box about the origin with every edge and corner rounded by `r`, each flat, round and corner a face.
#[cfg(test)]
pub fn soft_box(half: [f32; 3], r: f32) -> Mesh {
    const N: usize = 6;
    let quarter = |i: usize| i as f32 / N as f32 * FRAC_PI_2;
    let columns: Vec<_> = (0..4).flat_map(|q| (0..=N).map(move |i| (q, i))).collect();
    let rows: Vec<(f32, [f32; 2])> = (0..=N)
        .map(|i| (-1.0, [quarter(i).sin(), -quarter(i).cos()]))
        .chain((0..=N).map(|i| (1.0, [quarter(i).cos(), quarter(i).sin()])))
        .collect();
    let turn = |[x, y]: [f32; 2], q: usize| (0..q).fold([x, y], |[x, y], _| [-y, x]);
    let corner = |(q, i): (usize, usize), (up, [out, z]): (f32, [f32; 2])| {
        let ([sx, sy], [nx, ny]) = (turn([1.0, 1.0], q), turn([quarter(i).cos() * out, quarter(i).sin() * out], q));
        let (s, n) = ([sx, sy, up], [nx, ny, z]);
        ([0, 1, 2].map(|k| s[k] * (half[k] - r) + n[k] * r), n)
    };
    let mut m = Mesh::default();
    let mut quad = |c: [([f32; 3], [f32; 3]); 4], face: u32| {
        for t in [[0, 1, 2], [0, 2, 3]] {
            let [a, b, d] = t.map(|k| c[k].0);
            if cross(sub(b, a), sub(d, a)).iter().any(|v| v.abs() > 1e-6) {
                for k in t {
                    m.indices.push(m.positions.len() as u32);
                    m.positions.push(c[k].0);
                    m.normals.push(c[k].1);
                }
                m.faces.push(face);
            }
        }
    };
    for (c, (q, i)) in columns.iter().enumerate() {
        let next = columns[(c + 1) % columns.len()];
        for (v, w) in rows.windows(2).enumerate() {
            let band = v.cmp(&N) as i32 + 1;
            let face = (q * 2 + usize::from(*i == N)) as u32 * 3 + band as u32;
            quad([corner((*q, *i), w[0]), corner(next, w[0]), corner(next, w[1]), corner((*q, *i), w[1])], face);
        }
    }
    for (end, face) in [(rows[2 * N + 1], 24), (rows[0], 25)] {
        let mut c = [0, 1, 2, 3].map(|q| corner((q, 0), end));
        if end.0 < 0.0 {
            c.reverse();
        }
        quad(c, face);
    }
    m
}

/// Every floor cell is its own quad, so neighbouring vertex colours never blend across a cell edge.
pub fn sweep() -> Mesh {
    let mut m = Mesh::default();
    let mut colors = Vec::new();
    let (light, dark) = (rooms::linear(LIGHT_CELL), rooms::linear(DARK_CELL));
    let mut quad = |m: &mut Mesh, p: [[f32; 3]; 4], n: [[f32; 3]; 4], c: [f32; 3]| {
        let base = m.positions.len() as u32;
        m.positions.extend(p);
        m.normals.extend(n);
        colors.extend([c; 4]);
        m.indices.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    };
    let rows = (BEND_Y / CELL).round() as i32;
    for i in -HALF_CELLS..HALF_CELLS {
        for j in -HALF_CELLS..rows {
            let (x, y) = (i as f32 * CELL, j as f32 * CELL);
            let c = if (i + j).rem_euclid(2) == 0 { light } else { dark };
            let p = [[x, y, 0.0], [x + CELL, y, 0.0], [x + CELL, y + CELL, 0.0], [x, y + CELL, 0.0]];
            quad(&mut m, p, [[0.0, 0.0, 1.0]; 4], c);
        }
    }
    let half = HALF_CELLS as f32 * CELL;
    let mut profile: Vec<(f32, f32, [f32; 3])> = (0..=BEND_STEPS)
        .map(|k| {
            let t = FRAC_PI_2 * k as f32 / BEND_STEPS as f32;
            (BEND_Y + BEND_RADIUS * t.sin(), BEND_RADIUS * (1.0 - t.cos()), [0.0, -t.sin(), t.cos()])
        })
        .collect();
    profile.push((BEND_Y + BEND_RADIUS, WALL_TOP, [0.0, -1.0, 0.0]));
    for w in profile.windows(2) {
        let ((y0, z0, n0), (y1, z1, n1)) = (w[0], w[1]);
        let p = [[-half, y0, z0], [half, y0, z0], [half, y1, z1], [-half, y1, z1]];
        quad(&mut m, p, [n0, n0, n1, n1], dark);
    }
    m.colors = Some(colors);
    m
}

pub fn camera() -> Camera {
    let e = ELEVATION_DEG.to_radians();
    let eye = [CENTRE[0], CENTRE[1] - DISTANCE * e.cos(), CENTRE[2] + DISTANCE * e.sin()];
    Camera { eye, target: CENTRE, up: [0.0, 0.0, 1.0], fov: FOV, ortho: None, lens: None }
}

fn area(position: [f32; 3], size: [f32; 2], power: f32, color: [f32; 3]) -> Lamp {
    let direction = unit(sub(CENTRE, position));
    let tangent = unit(cross(direction, [0.0, 0.0, 1.0]));
    Lamp { kind: LampKind::Area, position, direction, tangent, size, power, color, ..Lamp::default() }
}

/// Key, fill and rim, all aimed at the ball's centre.
pub fn lamps() -> [Lamp; 3] {
    [
        area([-40.0, -30.0, 55.0], [30.0, 30.0], 0.2, [1.0, 0.98, 0.95]),
        area([45.0, -20.0, 20.0], [20.0, 40.0], 0.05, [0.85, 0.9, 1.0]),
        area([10.0, 60.0, 50.0], [40.0, 15.0], 0.1, [1.0, 1.0, 1.0]),
    ]
}

pub fn look() -> Look {
    let bg = rooms::linear(BACKGROUND);
    Look {
        sky_top: bg,
        sky_bottom: bg,
        env_intensity: ENV_INTENSITY,
        exposure: EXPOSURE,
        bounces: BOUNCES,
        // An empty list, not None, or the look's default sun would light the ball too.
        lights: Some(Lights::new(&[])),
        background: Some(bg),
        lamps: Lamps::new(&lamps()),
        ..Look::default()
    }
}

pub fn environment() -> Environment {
    rooms::environment(Room::Studio)
}

/// How many times its size the object stands for under the graph `program`. Cloth and chips have a size of their own,
/// and on 20 mm a few threads would look like armor.
pub fn stands_for(program: &[[f32; 4]]) -> f32 {
    (fundacad_tracer::graph_preview::cloth(program) / (2.0 * RADIUS)).max(1.0)
}

/// What a material is shown on: the mesh [`mesh`] gives for `key`, its turn in radians and how high its middle stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Subject {
    pub key: &'static str,
    pub turn: f32,
    pub height: f32,
}

pub const SUBJECT: Subject = Subject { key: OBJECT_KEY, turn: 0.0, height: CENTRE[2] };

pub fn mesh(key: &str) -> Mesh {
    if key == OBJECT_KEY {
        studio_object::mesh()
    } else {
        sweep()
    }
}

/// `m` with its own points `s` times as far out, as a pattern goes by them and not by a body's matrix.
pub fn grown(mut m: Mesh, s: f32) -> Mesh {
    m.positions.iter_mut().for_each(|p| *p = p.map(|x| x * s));
    m
}

/// `l` as it stands in a studio `s` times the size, as bright there.
pub fn grown_lamp(l: Lamp, s: f32) -> Lamp {
    Lamp { position: l.position.map(|x| x * s), size: l.size.map(|x| x * s), power: l.power * s * s, ..l }
}

/// The id the material's body goes by, which its graph's random numbers come from.
pub const SUBJECT_ID: &str = OBJECT_KEY;

fn at(t: [f32; 3], s: f32) -> [f32; 16] {
    [s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, t[0], t[1], t[2], 1.0]
}

pub fn floor_material() -> PageMaterial {
    PageMaterial {
        color: Some([1.0; 3]),
        metalness: Some(0.0),
        roughness: Some(0.8),
        vertex_colors: true,
        ..PageMaterial::default()
    }
}

pub fn bodies(m: PageMaterial) -> Vec<BodyDesc> {
    let grow = stands_for(&m.graph);
    let (s, c) = SUBJECT.turn.sin_cos();
    let mut matrix = at([CENTRE[0], CENTRE[1], SUBJECT.height].map(|x| x * grow), 1.0);
    (matrix[0], matrix[1], matrix[4], matrix[5]) = (c, s, -s, c);
    let key = if grow > 1.0 { format!("{}-{grow}", SUBJECT.key) } else { SUBJECT.key.into() };
    vec![
        BodyDesc { id: SUBJECT_ID.into(), key, matrix, materials: vec![m], ..Default::default() },
        BodyDesc {
            id: SWEEP_KEY.into(),
            key: SWEEP_KEY.into(),
            matrix: at([0.0; 3], grow),
            materials: vec![floor_material()],
            ..Default::default()
        },
    ]
}

/// Sets up `t` to trace `m` on the object; the meshes are only sent the first time.
pub fn stage(t: &mut Tracer, m: PageMaterial, (w, h): (u32, u32)) {
    t.set_environment(Some(environment()));
    let (s, view) = (stands_for(&m.graph), camera());
    let mut look = look();
    look.lamps = Lamps::new(&lamps().map(|l| grown_lamp(l, s)));
    t.set_look(look);
    t.set_camera(Camera { eye: view.eye.map(|x| x * s), target: view.target.map(|x| x * s), ..view });
    t.resize(w, h);
    t.set_pictures(&crate::viewport::pictures::atlas(std::iter::once(m.graph.as_slice())));
    for key in t.set_bodies(bodies(m)) {
        t.add_mesh(&key, if key == SWEEP_KEY { sweep() } else { grown(mesh(SUBJECT.key), s) });
    }
    t.apply();
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|c| c / l)
}
