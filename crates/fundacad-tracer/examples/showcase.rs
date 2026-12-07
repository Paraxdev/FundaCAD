//! Path tracer showcase scenes rendered headless with a benchmark line each, settings in docs/fc2/tracer-showcase.md.

#[path = "../../fundacad-app/src/viewport/trace/rooms.rs"]
#[allow(dead_code)]
mod rooms;

use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};

#[path = "showcase_parts/more.rs"]
mod more;

#[path = "showcase_parts/lab.rs"]
mod lab;

use fundacad_tracer::lamps::MAX_LAMPS;
use fundacad_tracer::{
    encode_png, BodyDesc, Camera, Denoiser, Engine, Environment, Ground, GroundMode, Lamp, LampKind, Lamps, Lens,
    Lights, Look, Mesh, PageMaterial, Quality, Tracer, TracerOptions, Tuning,
};

type V3 = [f32; 3];

fn env(k: &str, d: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| d.to_string())
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(v: V3) -> V3 {
    let l = dot(v, v).sqrt().max(1e-12);
    v.map(|x| x / l)
}
fn srgb(hex: u32) -> V3 {
    let c = |s: u32| {
        let v = ((hex >> s) & 255) as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    [c(16), c(8), c(0)]
}

// ---- meshes ----

fn push_tri(m: &mut Mesh, a: u32, b: u32, c: u32) {
    m.indices.extend([a, b, c]);
}

fn append(m: &mut Mesh, o: Mesh) {
    let base = m.positions.len() as u32;
    m.positions.extend(o.positions);
    m.normals.extend(o.normals);
    m.indices.extend(o.indices.into_iter().map(|i| i + base));
}

/// A solid of revolution about +Z from an (r, z) profile. The profile runs with the solid on its left, bottom axis
/// to top axis for a plain solid, so (dz, -dr) points out. Corners sharper than `crease` degrees stay sharp.
fn lathe(profile: &[[f32; 2]], seg: u32, crease: f32) -> Mesh {
    let n = profile.len();
    let sn: Vec<[f32; 2]> = (0..n - 1)
        .map(|i| {
            let t = [profile[i + 1][0] - profile[i][0], profile[i + 1][1] - profile[i][1]];
            let l = (t[0] * t[0] + t[1] * t[1]).sqrt().max(1e-9);
            [t[1] / l, -t[0] / l]
        })
        .collect();
    let cc = crease.to_radians().cos();
    // Each entry: the point, its normal, and whether it joins the entry before it.
    let mut rows: Vec<([f32; 2], [f32; 2], bool)> = vec![];
    for i in 0..n {
        let p = profile[i];
        if i == 0 {
            rows.push((p, sn[0], false));
        } else if i == n - 1 {
            rows.push((p, sn[n - 2], true));
        } else {
            let (a, b) = (sn[i - 1], sn[i]);
            if a[0] * b[0] + a[1] * b[1] < cc {
                rows.push((p, a, true));
                rows.push((p, b, false));
            } else {
                let s = [a[0] + b[0], a[1] + b[1]];
                let l = (s[0] * s[0] + s[1] * s[1]).sqrt().max(1e-9);
                rows.push((p, [s[0] / l, s[1] / l], true));
            }
        }
    }
    let mut m = Mesh::default();
    let ring = seg + 1;
    for (p, nn, _) in &rows {
        for j in 0..=seg {
            let a = TAU * j as f32 / seg as f32;
            let (s, c) = a.sin_cos();
            m.positions.push([p[0] * c, p[0] * s, p[1]]);
            m.normals.push([nn[0] * c, nn[0] * s, nn[1]]);
        }
    }
    for k in 1..rows.len() {
        if !rows[k].2 {
            continue;
        }
        let (a, b) = ((k as u32 - 1) * ring, k as u32 * ring);
        for j in 0..seg {
            push_tri(&mut m, a + j, a + j + 1, b + j + 1);
            push_tri(&mut m, a + j, b + j + 1, b + j);
        }
    }
    m
}

/// Area weighted vertex normals over shared vertices.
fn smooth(m: &mut Mesh) {
    let mut ns = vec![[0.0f32; 3]; m.positions.len()];
    for t in m.indices.chunks_exact(3) {
        let (a, b, c) = (m.positions[t[0] as usize], m.positions[t[1] as usize], m.positions[t[2] as usize]);
        let f = cross(sub(b, a), sub(c, a));
        for &i in t {
            ns[i as usize] = add(ns[i as usize], f);
        }
    }
    m.normals = ns.into_iter().map(norm).collect();
}

/// Flips any triangle whose face normal points towards `inside(centroid)`.
fn orient(m: &mut Mesh, inside: impl Fn(V3) -> V3) {
    for t in m.indices.chunks_exact_mut(3) {
        let (a, b, c) = (m.positions[t[0] as usize], m.positions[t[1] as usize], m.positions[t[2] as usize]);
        let f = cross(sub(b, a), sub(c, a));
        let g = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0, (a[2] + b[2] + c[2]) / 3.0];
        if dot(f, sub(g, inside(g))) < 0.0 {
            t.swap(1, 2);
        }
    }
}

fn spow(x: f32, e: f32) -> f32 {
    x.signum() * x.abs().powf(e)
}

/// A superellipsoid of half sizes `h`: exponent 1 is an ellipsoid, towards 0 a box with rounded edges.
fn superq(h: V3, e_v: f32, e_u: f32, su: u32, sv: u32) -> Mesh {
    let mut m = Mesh::default();
    m.positions.push([0.0, 0.0, h[2]]);
    for j in 1..sv {
        let v = PI * j as f32 / sv as f32;
        for i in 0..su {
            let u = TAU * i as f32 / su as f32;
            let (sv_, cv) = v.sin_cos();
            let (su_, cu) = u.sin_cos();
            m.positions.push([
                h[0] * spow(sv_, e_v) * spow(cu, e_u),
                h[1] * spow(sv_, e_v) * spow(su_, e_u),
                h[2] * spow(cv, e_v),
            ]);
        }
    }
    let bottom = m.positions.len() as u32;
    m.positions.push([0.0, 0.0, -h[2]]);
    let at = |j: u32, i: u32| 1 + (j - 1) * su + i % su;
    for i in 0..su {
        push_tri(&mut m, 0, at(1, i), at(1, i + 1));
        push_tri(&mut m, bottom, at(sv - 1, i + 1), at(sv - 1, i));
    }
    for j in 1..sv - 1 {
        for i in 0..su {
            push_tri(&mut m, at(j, i), at(j + 1, i), at(j + 1, i + 1));
            push_tri(&mut m, at(j, i), at(j + 1, i + 1), at(j, i + 1));
        }
    }
    orient(&mut m, |_| [0.0; 3]);
    smooth(&mut m);
    m
}

fn sphere(r: f32, su: u32, sv: u32) -> Mesh {
    superq([r; 3], 1.0, 1.0, su, sv)
}

fn torus(big: f32, small: f32, su: u32, sv: u32) -> Mesh {
    let mut m = Mesh::default();
    for i in 0..su {
        let u = TAU * i as f32 / su as f32;
        for j in 0..sv {
            let v = TAU * j as f32 / sv as f32;
            let r = big + small * v.cos();
            m.positions.push([r * u.cos(), r * u.sin(), small * v.sin()]);
        }
    }
    let at = |i: u32, j: u32| (i % su) * sv + j % sv;
    for i in 0..su {
        for j in 0..sv {
            push_tri(&mut m, at(i, j), at(i + 1, j), at(i + 1, j + 1));
            push_tri(&mut m, at(i, j), at(i + 1, j + 1), at(i, j + 1));
        }
    }
    orient(&mut m, |g| {
        let l = (g[0] * g[0] + g[1] * g[1]).sqrt().max(1e-9);
        [g[0] / l * big, g[1] / l * big, 0.0]
    });
    smooth(&mut m);
    m
}

/// A wall over a closed CCW polygon from z0 to z1, its normals out (or in, for a bore), creased past 35 degrees.
fn wall(poly: &[[f32; 2]], z0: f32, z1: f32, out: bool) -> Mesh {
    let n = poly.len();
    let en: Vec<[f32; 2]> = (0..n)
        .map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = (dx * dx + dy * dy).sqrt().max(1e-9);
            let k = if out { 1.0 } else { -1.0 };
            [k * dy / l, -k * dx / l]
        })
        .collect();
    let cc = 35f32.to_radians().cos();
    // The normal each edge uses at its start and its end point.
    let at = |i: usize, edge: usize| {
        let (a, b) = (en[(i + n - 1) % n], en[i]);
        if a[0] * b[0] + a[1] * b[1] < cc {
            en[edge]
        } else {
            let s = [a[0] + b[0], a[1] + b[1]];
            let l = (s[0] * s[0] + s[1] * s[1]).sqrt().max(1e-9);
            [s[0] / l, s[1] / l]
        }
    };
    let mut m = Mesh::default();
    for i in 0..n {
        let j = (i + 1) % n;
        let (na, nb) = (at(i, i), at(j, i));
        let b = m.positions.len() as u32;
        for (p, nn) in [(poly[i], na), (poly[j], nb)] {
            m.positions.push([p[0], p[1], z0]);
            m.normals.push([nn[0], nn[1], 0.0]);
            m.positions.push([p[0], p[1], z1]);
            m.normals.push([nn[0], nn[1], 0.0]);
        }
        if out {
            push_tri(&mut m, b, b + 2, b + 3);
            push_tri(&mut m, b, b + 3, b + 1);
        } else {
            push_tri(&mut m, b, b + 3, b + 2);
            push_tri(&mut m, b, b + 1, b + 3);
        }
    }
    m
}

/// A prism between an outer polygon and an inner one sampled at the same angles (empty for a solid), z0 to z1.
fn ring_prism(outer: &[[f32; 2]], inner: &[[f32; 2]], z0: f32, z1: f32) -> Mesh {
    let mut m = wall(outer, z0, z1, true);
    let n = outer.len();
    if !inner.is_empty() {
        append(&mut m, wall(inner, z0, z1, false));
    }
    for (z, up) in [(z1, true), (z0, false)] {
        let b = m.positions.len() as u32;
        for i in 0..n {
            let ip = if inner.is_empty() { [0.0, 0.0] } else { inner[i] };
            m.positions.push([ip[0], ip[1], z]);
            m.positions.push([outer[i][0], outer[i][1], z]);
            m.normals.push([0.0, 0.0, if up { 1.0 } else { -1.0 }]);
            m.normals.push([0.0, 0.0, if up { 1.0 } else { -1.0 }]);
        }
        let nn = n as u32;
        for i in 0..nn {
            let (i0, o0, i1, o1) = (b + 2 * i, b + 2 * i + 1, b + 2 * ((i + 1) % nn), b + 2 * ((i + 1) % nn) + 1);
            if up {
                push_tri(&mut m, i0, o0, o1);
                push_tri(&mut m, i0, o1, i1);
            } else {
                push_tri(&mut m, i0, o1, o0);
                push_tri(&mut m, i0, i1, o1);
            }
        }
    }
    m
}

fn circle(r: f32, n: usize) -> Vec<[f32; 2]> {
    (0..n)
        .map(|i| {
            let a = TAU * i as f32 / n as f32;
            [r * a.cos(), r * a.sin()]
        })
        .collect()
}

/// A spur gear outline: `teeth` trapezoid teeth between root and tip radius, `per` samples a tooth.
fn gear_outline(teeth: usize, root: f32, tip: f32, per: usize, phase: f32) -> Vec<[f32; 2]> {
    let n = teeth * per;
    (0..n)
        .map(|i| {
            let a = TAU * i as f32 / n as f32 + phase;
            let f = (i % per) as f32 / per as f32;
            // Rise, top, fall, root, as shares of a tooth pitch.
            let h = if f < 0.18 {
                f / 0.18
            } else if f < 0.42 {
                1.0
            } else if f < 0.6 {
                1.0 - (f - 0.42) / 0.18
            } else {
                0.0
            };
            let h = h * h * (3.0 - 2.0 * h);
            let r = root + (tip - root) * h;
            [r * a.cos(), r * a.sin()]
        })
        .collect()
}

/// The outline of a w by h rectangle with corner radius r, sampled at `n` angles from its centre.
fn rounded_rect(w: f32, h: f32, r: f32, n: usize) -> Vec<[f32; 2]> {
    let (hx, hy) = (w / 2.0 - r, h / 2.0 - r);
    (0..n)
        .map(|i| {
            let a = TAU * i as f32 / n as f32;
            let d = [a.cos(), a.sin()];
            // March out along d to the rounded box's boundary.
            let sd = |t: f32| {
                let q = [(d[0] * t).abs() - hx, (d[1] * t).abs() - hy];
                let o = [q[0].max(0.0), q[1].max(0.0)];
                (o[0] * o[0] + o[1] * o[1]).sqrt() + q[0].max(q[1]).min(0.0) - r
            };
            let (mut lo, mut hi) = (0.0, w + h);
            for _ in 0..40 {
                let mid = (lo + hi) / 2.0;
                if sd(mid) < 0.0 {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            [d[0] * lo, d[1] * lo]
        })
        .collect()
}

fn cuboid(h: V3) -> Mesh {
    let mut m = Mesh::default();
    let faces: [(V3, V3, V3); 6] = [
        ([1., 0., 0.], [0., 1., 0.], [0., 0., 1.]),
        ([-1., 0., 0.], [0., 0., 1.], [0., 1., 0.]),
        ([0., 1., 0.], [0., 0., 1.], [1., 0., 0.]),
        ([0., -1., 0.], [1., 0., 0.], [0., 0., 1.]),
        ([0., 0., 1.], [1., 0., 0.], [0., 1., 0.]),
        ([0., 0., -1.], [0., 1., 0.], [1., 0., 0.]),
    ];
    for (n, u, v) in faces {
        let b = m.positions.len() as u32;
        for (su, sv) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
            let p = [0, 1, 2].map(|k| (n[k] + u[k] * su + v[k] * sv) * h[k]);
            m.positions.push(p);
            m.normals.push(n);
        }
        push_tri(&mut m, b, b + 1, b + 2);
        push_tri(&mut m, b, b + 2, b + 3);
    }
    m
}

/// A floor that sweeps up into a back wall along +Y: flat to y0, a bend of radius r, up to height top, x from -hw to hw.
fn cyc(front: f32, y0: f32, r: f32, top: f32, hw: f32) -> Mesh {
    let mut prof = vec![[front, 0.0], [y0, 0.0]];
    for i in 1..=24 {
        let a = PI / 2.0 * i as f32 / 24.0;
        prof.push([y0 + r * a.sin(), r - r * a.cos()]);
    }
    prof.push([y0 + r, top]);
    let mut m = Mesh::default();
    for p in &prof {
        m.positions.push([-hw, p[0], p[1]]);
        m.positions.push([hw, p[0], p[1]]);
    }
    for k in 0..prof.len() as u32 - 1 {
        let (a, b) = (2 * k, 2 * k + 2);
        push_tri(&mut m, a, a + 1, b + 1);
        push_tri(&mut m, a, b + 1, b);
    }
    // Facing up and towards -Y, where the camera stands.
    orient(&mut m, |g| add(g, [0.0, 1.0, -1.0]));
    smooth(&mut m);
    m
}

fn quad(hw: f32, hh: f32) -> Mesh {
    Mesh {
        positions: vec![[-hw, -hh, 0.0], [hw, -hh, 0.0], [hw, hh, 0.0], [-hw, hh, 0.0]],
        normals: vec![[0.0, 0.0, 1.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Default::default()
    }
}

// ---- transforms and materials ----

#[derive(Clone, Copy)]
struct Xf {
    t: V3,
    /// Degrees about X, then Y, then Z.
    r: V3,
    s: f32,
}

fn at(t: V3) -> Xf {
    Xf { t, r: [0.0; 3], s: 1.0 }
}
fn at_r(t: V3, r: V3) -> Xf {
    Xf { t, r, s: 1.0 }
}

fn matrix(x: Xf) -> [f32; 16] {
    let (sx, cx) = x.r[0].to_radians().sin_cos();
    let (sy, cy) = x.r[1].to_radians().sin_cos();
    let (sz, cz) = x.r[2].to_radians().sin_cos();
    let rx = [[1., 0., 0.], [0., cx, sx], [0., -sx, cx]];
    let ry = [[cy, 0., -sy], [0., 1., 0.], [sy, 0., cy]];
    let rz = [[cz, sz, 0.], [-sz, cz, 0.], [0., 0., 1.]];
    // Columns: R = Rz Ry Rx applied to each basis vector.
    let app = |m: &[[f32; 3]; 3], v: V3| -> V3 { [0, 1, 2].map(|k| m[0][k] * v[0] + m[1][k] * v[1] + m[2][k] * v[2]) };
    let mut out = [0.0; 16];
    for (c, e) in [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].into_iter().enumerate() {
        let v = app(&rz, app(&ry, app(&rx, e)));
        for k in 0..3 {
            out[c * 4 + k] = v[k] * x.s;
        }
    }
    out[12..15].copy_from_slice(&x.t);
    out[15] = 1.0;
    out
}

fn mat(hex: u32, metal: f32, rough: f32) -> PageMaterial {
    PageMaterial { color: Some(srgb(hex)), metalness: Some(metal), roughness: Some(rough), ..Default::default() }
}
fn glass(rough: f32, tint: Option<(u32, f32)>) -> PageMaterial {
    PageMaterial {
        color: Some([1.0; 3]),
        metalness: Some(0.0),
        roughness: Some(rough),
        transmission: Some(1.0),
        ior: Some(1.5),
        attenuation_color: tint.map(|t| srgb(t.0)),
        attenuation_distance: tint.map(|t| t.1),
        ..Default::default()
    }
}
fn sss(hex: u32, rough: f32, radius: V3, scale: f32) -> PageMaterial {
    PageMaterial {
        color: Some(srgb(hex)),
        metalness: Some(0.0),
        roughness: Some(rough),
        ior: Some(1.45),
        subsurface: Some(1.0),
        subsurface_radius: Some(radius),
        subsurface_scale: Some(scale),
        ..Default::default()
    }
}
fn coat(mut m: PageMaterial, rough: f32) -> PageMaterial {
    m.clearcoat = Some(1.0);
    m.clearcoat_roughness = Some(rough);
    m
}
fn glow(hex: u32, k: f32) -> PageMaterial {
    PageMaterial { emissive: Some(srgb(hex)), emissive_intensity: Some(k), ..mat(hex, 0.0, 0.5) }
}

struct Scene {
    title: &'static str,
    bodies: Vec<BodyDesc>,
    /// By key, so instances share one mesh and one BLAS.
    meshes: std::collections::HashMap<String, Mesh>,
    camera: Camera,
    look: Look,
    env: Option<Environment>,
    /// The convergence crop's centre, as shares of the frame.
    crop: [f32; 2],
    /// A sample cap below SHOW_SPP for this scene.
    spp: Option<u32>,
    /// Text drawn over the render: where as shares of the frame, the text, its pixel scale.
    labels: Vec<([f32; 2], String, u32)>,
    /// Lamps the scene asked for, more than the tracer keeps when over MAX_LAMPS.
    lamps_asked: usize,
}

impl Scene {
    fn new(title: &'static str) -> Scene {
        Scene {
            title,
            bodies: vec![],
            meshes: Default::default(),
            camera: Camera::default(),
            look: Look::default(),
            env: None,
            crop: [0.5; 2],
            spp: None,
            labels: vec![],
            lamps_asked: 0,
        }
    }
    fn add(&mut self, id: &str, mesh: Mesh, x: Xf, m: PageMaterial) -> &mut BodyDesc {
        self.meshes.insert(id.into(), mesh);
        self.inst(id, id, x, m)
    }
    /// Another body on the mesh already added under `key`.
    fn inst(&mut self, id: &str, key: &str, x: Xf, m: PageMaterial) -> &mut BodyDesc {
        assert!(self.meshes.contains_key(key), "no mesh {key}");
        let body = BodyDesc {
            id: id.into(),
            key: key.into(),
            matrix: matrix(x),
            visible: true,
            materials: vec![m],
            ..Default::default()
        };
        self.bodies.push(body);
        self.bodies.last_mut().unwrap()
    }
    fn label(&mut self, at: [f32; 2], text: &str, scale: u32) {
        self.labels.push((at, text.to_string(), scale));
    }
    /// Where a world point lands, as shares of a `w` by `h` frame.
    fn project(&self, p: V3, w: u32, h: u32) -> [f32; 2] {
        let c = &self.camera;
        let fwd = norm(sub(c.target, c.eye));
        let right = norm(cross(fwd, c.up));
        let up = cross(right, fwd);
        let v = sub(p, c.eye);
        let aspect = w as f32 / h as f32;
        let (px, py) = match c.ortho {
            Some(o) => (dot(v, right) / (o.half_height * aspect), dot(v, up) / o.half_height),
            None => {
                let th = (c.fov.to_radians() * 0.5).tan();
                let z = dot(v, fwd).max(1e-6);
                (dot(v, right) / (z * th * aspect), dot(v, up) / (z * th))
            }
        };
        [(px + 1.0) / 2.0, (1.0 - py) / 2.0]
    }
    fn tris(&self) -> usize {
        self.bodies.iter().map(|b| self.meshes[&b.key].tri_count()).sum()
    }
}

fn cam(eye: V3, target: V3, fov: f32, lens: Option<(f32, f32)>) -> Camera {
    let lens = lens.map(|(f, a)| Lens { focus_distance: f, aperture_radius: a });
    Camera { eye, target, up: [0.0, 0.0, 1.0], fov, ortho: None, lens }
}

/// An area lamp at `pos` aimed at `target`, `w` by `h` mm.
fn area(pos: V3, target: V3, w: f32, h: f32, power: f32, color: V3) -> Lamp {
    let d = norm(sub(target, pos));
    let c = cross(d, [0.0, 0.0, 1.0]);
    // Straight up or down the width axis would be zero, which the tracer takes as is.
    let side = if dot(c, c) < 1e-6 { [1.0, 0.0, 0.0] } else { norm(c) };
    Lamp {
        kind: LampKind::Area,
        position: pos,
        direction: d,
        tangent: side,
        size: [w, h],
        power,
        color,
        ..Default::default()
    }
}
fn spot(pos: V3, target: V3, angle: f32, blend: f32, radius: f32, power: f32, color: V3) -> Lamp {
    Lamp {
        kind: LampKind::Spot,
        position: pos,
        direction: norm(sub(target, pos)),
        spot_angle: angle,
        spot_blend: blend,
        radius,
        power,
        color,
        ..Default::default()
    }
}

/// `power` scales every lamp's watts, so a scene's balance is tuned apart from its brightness.
fn base_look(power: f32, env_k: f32, background: V3, lamps: &[Lamp]) -> Look {
    let lamps: Vec<Lamp> = lamps.iter().map(|l| Lamp { power: l.power * power, ..*l }).collect();
    Look {
        sky_top: background,
        sky_bottom: background,
        env_intensity: env_k,
        exposure: 1.0,
        bounces: 12,
        lights: Some(Lights::new(&[])),
        background: Some(background),
        lamps: Lamps::new(&lamps),
        ..Look::default()
    }
}

// ---- scenes ----

/// A thick walled glass bottle: outer up from the base, over the lip, the inner wall down to the cavity floor.
fn bottle_profile() -> Vec<[f32; 2]> {
    let mut p = vec![[0.0, 0.0], [24.0, 0.0], [27.0, 1.2], [28.0, 4.0], [28.0, 58.0]];
    // Shoulder to the neck.
    for i in 1..=10 {
        let a = PI / 2.0 * i as f32 / 10.0;
        p.push([9.0 + 19.0 * a.cos(), 58.0 + 14.0 * a.sin()]);
    }
    p.extend([[9.0, 82.0], [7.0, 82.0], [7.0, 74.0]]);
    for i in 1..=10 {
        let a = PI / 2.0 * (10 - i) as f32 / 10.0;
        p.push([7.0 + 18.0 * a.cos(), 57.0 + 14.0 * a.sin()]);
    }
    p.extend([[25.0, 9.0], [22.0, 6.5], [0.0, 6.0]]);
    p
}

fn product() -> Scene {
    let mut s = Scene::new("Product shot");
    s.add("bottle", lathe(&bottle_profile(), 160, 30.0), at([0.0, 0.0, 0.0]), glass(0.0, None));
    let liquid = [[0.0, 6.4], [21.8, 6.9], [24.6, 9.2], [24.6, 50.0], [0.0, 50.0]];
    s.add("liquid", lathe(&liquid, 160, 30.0), at([0.0, 0.0, 0.0]), {
        let mut m = glass(0.0, Some((0xe8902a, 70.0)));
        m.ior = Some(1.36);
        m
    });
    let cap = [[0.0, 76.0], [12.5, 76.0], [13.0, 76.5], [13.0, 104.0], [12.0, 105.5], [0.0, 105.8]];
    let mut brushed = mat(0xd9d4cc, 1.0, 0.28);
    brushed.clearcoat = None;
    s.add("cap", lathe(&cap, 128, 30.0), at([0.0, 0.0, 0.0]), brushed);
    let collar = [[0.0, 72.5], [16.0, 72.5], [16.5, 73.2], [16.5, 76.0], [0.0, 76.0]];
    s.add("collar", lathe(&collar, 128, 30.0), at([0.0, 0.0, 0.0]), mat(0xc79a52, 1.0, 0.12));

    let wax = sss(0xf1e4c6, 0.45, [1.0, 0.7, 0.4], 4.0);
    let candle =
        [[0.0, 0.0], [21.0, 0.0], [22.0, 1.0], [22.0, 52.0], [21.0, 54.0], [12.0, 54.5], [3.0, 51.5], [0.0, 51.2]];
    s.add("candle", lathe(&candle, 128, 30.0), at([-62.0, 28.0, 0.0]), wax);
    let wick = [[0.0, 50.0], [0.9, 50.0], [0.9, 57.0], [0.5, 58.5], [0.0, 58.6]];
    s.add("wick", lathe(&wick, 24, 50.0), at([-62.0, 28.0, 0.0]), mat(0x1a1410, 0.0, 0.9));
    let flame: Vec<[f32; 2]> = (0..=24)
        .map(|i| {
            let t = i as f32 / 24.0;
            let z = 56.5 + 17.0 * t;
            let r = 3.6 * (PI * t.powf(0.6)).sin() * (1.0 - t).powf(0.35);
            [r.max(0.0), z]
        })
        .collect();
    s.add("flame", lathe(&flame, 32, 80.0), at([-62.0, 28.0, 0.0]), glow(0xffa64d, 30.0));

    let soap = sss(0xd8e9d2, 0.35, [0.7, 1.0, 0.8], 3.0);
    s.add("soap", superq([34.0, 22.0, 11.0], 0.35, 0.3, 160, 80), at_r([58.0, -18.0, 11.0], [0.0, 0.0, -18.0]), soap);

    s.camera = cam([0.0, -300.0, 92.0], [0.0, 0.0, 42.0], 30.0, None);
    let bg = srgb(0xd8d4ce);
    let lamps = [
        area([-220.0, -180.0, 260.0], [0.0, 0.0, 40.0], 260.0, 180.0, 900.0, [1.0, 0.97, 0.92]),
        area([160.0, 260.0, 120.0], [0.0, 0.0, 50.0], 60.0, 220.0, 380.0, [0.9, 0.95, 1.0]),
        area([260.0, -120.0, 80.0], [0.0, 0.0, 40.0], 120.0, 120.0, 90.0, [1.0, 1.0, 1.0]),
    ];
    s.look = base_look(0.04, 0.2, bg, &lamps);
    s.look.ground = Some(Ground { mode: GroundMode::Shadow, z: 0.0, centre: [0.0, 0.0], extent: 2000.0, albedo: 0.0 });
    s.env = Some(rooms::environment(rooms::Room::Softbox));
    s.crop = [0.5, 0.42];
    s
}

fn still() -> Scene {
    let mut s = Scene::new("Studio still life");
    s.add("cyc", cyc(-600.0, 120.0, 120.0, 600.0, 900.0), at([0.0, 0.0, 0.0]), mat(0x8a8f96, 0.0, 0.75));
    s.add("paint", sphere(30.0, 128, 64), at([-70.0, 10.0, 30.0]), coat(mat(0xa51321, 0.55, 0.38), 0.03));
    s.add(
        "toy",
        torus(26.0, 10.0, 128, 48),
        at_r([10.0, -60.0, 10.0], [0.0, 0.0, 20.0]),
        coat(mat(0x1d5fbf, 0.0, 0.4), 0.02),
    );
    s.add(
        "block",
        superq([22.0, 22.0, 22.0], 0.2, 0.2, 96, 48),
        at_r([75.0, 30.0, 22.0], [0.0, 0.0, 30.0]),
        mat(0xb87333, 1.0, 0.45),
    );
    let vase = [
        [0.0, 0.0],
        [20.0, 0.0],
        [21.0, 1.5],
        [30.0, 25.0],
        [33.0, 45.0],
        [28.0, 70.0],
        [16.0, 92.0],
        [15.0, 108.0],
        [18.0, 115.0],
        [16.5, 116.0],
        [13.0, 110.0],
        [13.0, 92.0],
        [25.5, 70.0],
        [30.5, 45.0],
        [27.5, 25.0],
        [18.0, 4.0],
        [0.0, 4.0],
    ];
    s.add("vase", lathe(&vase, 160, 60.0), at([5.0, 80.0, 0.0]), coat(mat(0xeceae4, 0.0, 0.32), 0.05));
    s.add("lens", sphere(24.0, 128, 64), at([-20.0, -95.0, 24.0]), glass(0.0, None));
    s.add(
        "cube",
        superq([14.0, 14.0, 14.0], 0.25, 0.25, 64, 32),
        at_r([-95.0, -70.0, 14.0], [0.0, 0.0, -25.0]),
        mat(0xf2c230, 0.0, 0.55),
    );
    s.camera = cam([-60.0, -330.0, 120.0], [0.0, 0.0, 28.0], 32.0, Some((345.0, 1.2)));
    let lamps = [
        area([-150.0, -150.0, 300.0], [0.0, 0.0, 0.0], 200.0, 200.0, 1100.0, [1.0, 0.96, 0.9]),
        area([260.0, 60.0, 140.0], [0.0, 0.0, 30.0], 80.0, 260.0, 260.0, [0.85, 0.92, 1.0]),
    ];
    s.look = base_look(0.0025, 0.3, srgb(0x202326), &lamps);
    s.env = Some(rooms::environment(rooms::Room::Studio));
    s.crop = [0.45, 0.62];
    s
}

fn mech() -> Scene {
    let mut s = Scene::new("Mechanical part");
    s.add("floor", quad(20000.0, 20000.0), at([0.0, 0.0, 0.0]), mat(0x5b5853, 0.0, 0.85));
    let alu_blue = mat(0x2f6fd0, 1.0, 0.32);
    let alu_red = mat(0xc23b2a, 1.0, 0.3);
    let steel = mat(0xc9ccd0, 1.0, 0.18);
    let dark = mat(0x3a3c40, 1.0, 0.4);
    let plate = rounded_rect(220.0, 120.0, 14.0, 720);
    s.add("plate", ring_prism(&plate, &[], 0.0, 10.0), at([0.0, 0.0, 0.0]), mat(0xb9bcc0, 1.0, 0.38));
    // An L bracket: the upright stands on the plate.
    let upright = rounded_rect(200.0, 110.0, 12.0, 720);
    s.add("upright", ring_prism(&upright, &[], 0.0, 9.0), at_r([0.0, 50.0, 65.0], [90.0, 0.0, 0.0]), alu_blue.clone());
    for (i, x) in [-80.0f32, 80.0].into_iter().enumerate() {
        let mut m = ring_prism(&[[0.0, 0.0], [40.0, 0.0], [0.0, 40.0]], &[], -4.0, 4.0);
        // Local x runs out along -Y from the upright, local y up, local z along -X.
        for p in m.positions.iter_mut().chain(m.normals.iter_mut()) {
            *p = [-p[2], -p[0], p[1]];
        }
        s.add(&format!("gusset{i}"), m, at([x, 41.0, 10.0]), alu_blue.clone());
    }
    // Gear 1's gap and gear 2's tooth face each other on the line between the centres.
    let g1 = gear_outline(28, 44.0, 52.0, 24, -0.8 * TAU / 28.0);
    let g2 = gear_outline(16, 23.0, 31.0, 24, PI - 0.3 * TAU / 16.0);
    let bore = |o: &[[f32; 2]], r: f32| -> Vec<[f32; 2]> {
        o.iter()
            .map(|p| {
                let l = (p[0] * p[0] + p[1] * p[1]).sqrt();
                [p[0] / l * r, p[1] / l * r]
            })
            .collect()
    };
    s.add(
        "gear1",
        ring_prism(&g1, &bore(&g1, 8.0), 0.0, 12.0),
        at_r([-38.0, 34.0, 70.0], [90.0, 0.0, 0.0]),
        steel.clone(),
    );
    s.add(
        "gear2",
        ring_prism(&g2, &bore(&g2, 6.0), 0.0, 12.0),
        at_r([37.0, 34.0, 70.0], [90.0, 0.0, 0.0]),
        alu_red.clone(),
    );
    let hub = [[0.0, 0.0], [16.0, 0.0], [16.0, 10.0], [8.0, 10.0], [8.0, 14.0], [0.0, 14.0]];
    s.add("hub1", lathe(&hub, 96, 30.0), at_r([-38.0, 22.0, 70.0], [90.0, 0.0, 0.0]), steel.clone());
    s.add("hub2", lathe(&hub, 96, 30.0), at_r([37.0, 22.0, 70.0], [90.0, 0.0, 0.0]), alu_red.clone());
    let shaft = [[0.0, 0.0], [7.5, 0.0], [8.0, 0.5], [8.0, 70.0], [7.5, 70.5], [0.0, 70.5]];
    s.add("shaft1", lathe(&shaft, 64, 30.0), at_r([-38.0, 60.0, 70.0], [90.0, 0.0, 0.0]), steel.clone());
    s.add("shaft2", lathe(&shaft, 64, 30.0), at_r([37.0, 60.0, 70.0], [90.0, 0.0, 0.0]), steel.clone());
    // Bolts on the plate.
    let hex: Vec<[f32; 2]> = (0..6)
        .map(|i| {
            let a = TAU * i as f32 / 6.0 + PI / 6.0;
            [9.0 * a.cos(), 9.0 * a.sin()]
        })
        .collect();
    for (i, (x, y)) in [(-95.0f32, -40.0f32), (95.0, -40.0), (-95.0, 20.0), (95.0, 20.0)].into_iter().enumerate() {
        s.add(
            &format!("bolt{i}"),
            ring_prism(&hex, &[], 10.0, 16.0),
            at_r([x, y, 0.0], [0.0, 0.0, 17.0 * i as f32]),
            dark.clone(),
        );
        s.add(
            &format!("washer{i}"),
            ring_prism(&circle(11.0, 96), &circle(6.0, 96), 10.0, 11.5),
            at([x, y, 0.0]),
            steel.clone(),
        );
    }
    s.add(
        "spacer",
        ring_prism(&circle(18.0, 128), &circle(9.0, 128), 0.0, 22.0),
        at_r([-130.0, -95.0, 0.0], [0.0, 0.0, 0.0]),
        alu_red.clone(),
    );
    s.add(
        "nut",
        ring_prism(&hex.iter().map(|p| [p[0] * 1.6, p[1] * 1.6]).collect::<Vec<_>>(), &circle(8.0, 6), 0.0, 13.0),
        at_r([-70.0, -105.0, 0.0], [0.0, 0.0, 12.0]),
        steel.clone(),
    );
    s.camera = cam([210.0, -330.0, 210.0], [-5.0, 10.0, 48.0], 30.0, None);
    let sun_dir = norm([-0.45, -0.6, 0.62]);
    let lamps = [Lamp {
        kind: LampKind::Sun,
        direction: sun_dir.map(|x| -x),
        power: 4.0,
        angle: 1.2,
        color: [1.0, 0.93, 0.82],
        ..Default::default()
    }];
    s.look = base_look(1.0, 1.0, srgb(0x9fb4c8), &lamps);
    s.look.environment_behind = true;
    s.env = Some(rooms::environment(rooms::Room::Bright));
    s.crop = [0.45, 0.4];
    s
}

fn night() -> Scene {
    let mut s = Scene::new("Night, spots and neon");
    let mut wet = mat(0x15171a, 0.0, 0.12);
    wet.clearcoat = Some(0.6);
    wet.clearcoat_roughness = Some(0.02);
    s.add("floor", cyc(-900.0, 260.0, 80.0, 900.0, 1200.0), at([0.0, 0.0, 0.0]), wet);
    // A colonnade the spots throw shadows through.
    for i in 0..7 {
        let x = -240.0 + 80.0 * i as f32;
        let col = [
            [0.0, 0.0],
            [13.0, 0.0],
            [13.0, 6.0],
            [9.0, 10.0],
            [9.0, 200.0],
            [13.0, 206.0],
            [13.0, 212.0],
            [0.0, 212.0],
        ];
        s.add(&format!("col{i}"), lathe(&col, 64, 30.0), at([x, 120.0, 0.0]), mat(0xb8b2a8, 0.0, 0.6));
    }
    s.add("beam", cuboid([300.0, 16.0, 8.0]), at([0.0, 120.0, 220.0]), mat(0xb8b2a8, 0.0, 0.6));
    s.add("neon_ring", torus(55.0, 3.0, 160, 16), at_r([0.0, 250.0, 120.0], [90.0, 0.0, 0.0]), glow(0xff2a8a, 4.0));
    s.add(
        "neon_bar",
        lathe(&[[0.0, 0.0], [3.0, 0.0], [3.0, 260.0], [0.0, 260.0]], 16, 30.0),
        at_r([-130.0, 250.0, 185.0], [0.0, 90.0, 0.0]),
        glow(0x28d8ff, 4.0),
    );
    s.add("sphere", sphere(34.0, 128, 64), at([-60.0, -30.0, 34.0]), mat(0xd8dce0, 1.0, 0.05));
    s.add(
        "box",
        superq([30.0, 30.0, 30.0], 0.15, 0.15, 64, 32),
        at_r([70.0, -10.0, 30.0], [0.0, 0.0, 35.0]),
        mat(0x30302e, 0.0, 0.3),
    );
    s.add("glassball", sphere(22.0, 96, 48), at([10.0, -90.0, 22.0]), glass(0.0, Some((0x7fd0ff, 60.0))));
    s.camera = cam([60.0, -430.0, 110.0], [0.0, 40.0, 60.0], 34.0, None);
    let lamps = [
        spot([-120.0, -260.0, 420.0], [-40.0, 40.0, 0.0], 30.0, 0.15, 2.0, 2200.0, [1.0, 0.82, 0.55]),
        spot([200.0, 40.0, 340.0], [40.0, -40.0, 0.0], 24.0, 0.25, 1.0, 1400.0, [0.55, 0.7, 1.0]),
        spot([0.0, 600.0, 200.0], [0.0, 0.0, 30.0], 40.0, 0.2, 3.0, 1600.0, [1.0, 0.95, 0.9]),
    ];
    s.look = base_look(1.5, 0.0, [0.0; 3], &lamps);
    s.crop = [0.5, 0.55];
    s
}

fn sss_scene() -> Scene {
    let mut s = Scene::new("Subsurface close up");
    s.add("cyc", cyc(-600.0, 180.0, 100.0, 600.0, 900.0), at([0.0, 0.0, 0.0]), mat(0x141518, 0.0, 0.6));
    let jade = sss(0x6fb58a, 0.12, [0.45, 1.0, 0.6], 6.0);
    let jade_fig = [
        [0.0, 0.0],
        [16.0, 0.0],
        [17.0, 2.0],
        [12.0, 10.0],
        [10.0, 22.0],
        [15.0, 34.0],
        [18.0, 46.0],
        [14.0, 56.0],
        [7.0, 62.0],
        [9.0, 66.0],
        [6.0, 70.0],
        [0.0, 71.0],
    ];
    s.add("jade", lathe(&jade_fig, 128, 70.0), at([-55.0, 20.0, 0.0]), jade);
    let marble = sss(0xf2efe8, 0.2, [1.0, 0.92, 0.82], 3.0);
    s.add("marble", sphere(24.0, 128, 64), at([-5.0, -25.0, 24.0]), marble);
    let wax = sss(0xf1e4c6, 0.45, [1.0, 0.7, 0.4], 5.0);
    let candle =
        [[0.0, 0.0], [15.0, 0.0], [16.0, 1.0], [16.0, 72.0], [15.0, 74.0], [8.0, 74.5], [2.0, 71.5], [0.0, 71.2]];
    s.add("candle", lathe(&candle, 128, 30.0), at([45.0, 35.0, 0.0]), wax);
    let skin = sss(0xe9b8a0, 0.5, [1.0, 0.35, 0.2], 4.0);
    s.add("skin", superq([18.0, 15.0, 22.0], 0.8, 0.9, 128, 64), at_r([55.0, -40.0, 22.0], [0.0, 0.0, 20.0]), skin);
    s.add(
        "jade2",
        superq([14.0, 14.0, 14.0], 0.5, 0.5, 96, 48),
        at([-10.0, 45.0, 14.0]),
        sss(0x3f8f63, 0.1, [0.4, 1.0, 0.55], 5.0),
    );
    s.camera = cam([10.0, -250.0, 70.0], [5.0, 5.0, 28.0], 30.0, Some((250.0, 1.5)));
    let lamps = [
        area([0.0, 260.0, 90.0], [0.0, 0.0, 30.0], 260.0, 120.0, 900.0, [1.0, 0.9, 0.78]),
        area([-200.0, -120.0, 160.0], [0.0, 0.0, 30.0], 120.0, 120.0, 70.0, [0.75, 0.85, 1.0]),
    ];
    s.look = base_look(0.03, 0.15, srgb(0x0c0d0f), &lamps);
    s.env = Some(rooms::environment(rooms::Room::Dusk));
    s.crop = [0.42, 0.5];
    s
}

fn chess() -> Scene {
    let mut s = Scene::new("Glass chess");
    let tile = 30.0;
    let mut light = Mesh::default();
    let mut dark = Mesh::default();
    for i in 0..8 {
        for j in 0..8 {
            let mut c = cuboid([tile / 2.0, tile / 2.0, 1.5]);
            for p in &mut c.positions {
                p[0] += (i as f32 - 3.5) * tile;
                p[1] += (j as f32 - 3.5) * tile;
                p[2] -= 1.5;
            }
            append(if (i + j) % 2 == 0 { &mut dark } else { &mut light }, c);
        }
    }
    s.add("tiles_light", light, at([0.0; 3]), mat(0xe6e1d8, 0.0, 0.25));
    s.add("tiles_dark", dark, at([0.0; 3]), mat(0x2b2724, 0.0, 0.2));
    s.add("board", cuboid([130.0, 130.0, 8.0]), at([0.0, 0.0, -11.0]), mat(0x4a2f1e, 0.0, 0.4));
    s.add("table", quad(2000.0, 2000.0), at([0.0, 0.0, -19.0]), mat(0x6e6a64, 0.0, 0.7));
    let pawn = vec![
        [0.0, 0.0],
        [10.0, 0.0],
        [10.5, 1.0],
        [10.0, 3.0],
        [7.0, 4.5],
        [6.5, 6.0],
        [7.5, 8.0],
        [4.0, 9.5],
        [3.2, 18.0],
        [6.0, 19.0],
        [5.5, 20.5],
        [3.0, 21.5],
        [5.5, 23.5],
        [6.8, 27.0],
        [5.8, 30.5],
        [3.0, 32.4],
        [0.0, 32.8],
    ];
    let rook = vec![
        [0.0, 0.0],
        [11.0, 0.0],
        [11.5, 1.0],
        [11.0, 3.5],
        [8.0, 5.0],
        [8.5, 7.0],
        [6.0, 9.0],
        [5.5, 26.0],
        [8.0, 28.0],
        [8.5, 36.0],
        [6.5, 36.0],
        [6.5, 33.5],
        [0.0, 33.5],
    ];
    let queen = vec![
        [0.0, 0.0],
        [12.0, 0.0],
        [12.5, 1.0],
        [12.0, 3.5],
        [8.5, 5.5],
        [9.0, 7.5],
        [5.5, 10.0],
        [3.8, 34.0],
        [7.5, 36.0],
        [5.0, 37.5],
        [7.0, 46.0],
        [4.0, 47.5],
        [2.5, 49.0],
        [3.0, 51.0],
        [0.0, 52.0],
    ];
    let bishop = vec![
        [0.0, 0.0],
        [11.0, 0.0],
        [11.5, 1.0],
        [11.0, 3.0],
        [7.5, 5.0],
        [8.0, 7.0],
        [5.0, 9.0],
        [3.5, 26.0],
        [7.0, 27.5],
        [4.5, 29.0],
        [6.0, 33.0],
        [6.0, 37.0],
        [3.5, 41.0],
        [1.5, 43.0],
        [2.0, 45.0],
        [0.0, 45.5],
    ];
    let clear = glass(0.0, Some((0xeef6ff, 400.0)));
    let smoky = glass(0.0, Some((0x7a5a3c, 25.0)));
    let add_piece = |s: &mut Scene, id: String, prof: &Vec<[f32; 2]>, x: f32, y: f32, m: PageMaterial| {
        s.add(&id, lathe(prof, 96, 40.0), at([(x - 3.5) * tile, (y - 3.5) * tile, 0.0]), m);
    };
    for i in 0..8 {
        add_piece(&mut s, format!("wp{i}"), &pawn, i as f32, 1.0, clear.clone());
    }
    for (k, (x, y)) in [(1.0, 5.0), (3.0, 6.0), (6.0, 6.0), (5.0, 5.0)].into_iter().enumerate() {
        add_piece(&mut s, format!("bp{k}"), &pawn, x, y, smoky.clone());
    }
    add_piece(&mut s, "wr0".into(), &rook, 0.0, 0.0, clear.clone());
    add_piece(&mut s, "wr1".into(), &rook, 7.0, 0.0, clear.clone());
    add_piece(&mut s, "wq".into(), &queen, 3.0, 0.0, clear.clone());
    add_piece(&mut s, "wb".into(), &bishop, 2.0, 3.0, clear.clone());
    add_piece(&mut s, "bq".into(), &queen, 4.0, 4.0, smoky.clone());
    add_piece(&mut s, "bb".into(), &bishop, 5.0, 7.0, smoky.clone());
    add_piece(&mut s, "br".into(), &rook, 0.0, 7.0, smoky.clone());
    s.camera = cam([150.0, -210.0, 120.0], [10.0, -10.0, 8.0], 34.0, Some((240.0, 2.0)));
    let lamps = [
        area([-220.0, 120.0, 260.0], [0.0, 0.0, 0.0], 160.0, 160.0, 800.0, [1.0, 0.95, 0.88]),
        area([260.0, 200.0, 120.0], [0.0, 0.0, 20.0], 60.0, 200.0, 300.0, [0.8, 0.9, 1.0]),
    ];
    s.look = base_look(0.008, 0.5, srgb(0x1a1b1d), &lamps);
    s.env = Some(rooms::environment(rooms::Room::Warm));
    s.crop = [0.5, 0.48];
    s
}

// ---- rendering ----

fn crop(rgba: &[u8], w: u32, h: u32, c: [f32; 2], side: u32) -> Vec<u8> {
    let x0 = ((c[0] * w as f32) as i64 - side as i64 / 2).clamp(0, (w - side) as i64) as u32;
    let y0 = ((c[1] * h as f32) as i64 - side as i64 / 2).clamp(0, (h - side) as i64) as u32;
    let mut out = Vec::with_capacity((side * side * 4) as usize);
    for y in y0..y0 + side {
        let row = ((y * w + x0) * 4) as usize;
        out.extend_from_slice(&rgba[row..row + side as usize * 4]);
    }
    out
}

/// Tiles same sized images left to right, top to bottom, `cols` a row, with a gap of `gap` dark pixels.
fn tile(images: &[Vec<u8>], w: u32, h: u32, cols: u32, gap: u32) -> (Vec<u8>, u32, u32) {
    let rows = (images.len() as u32).div_ceil(cols);
    let (tw, th) = (cols * w + (cols + 1) * gap, rows * h + (rows + 1) * gap);
    let mut out = vec![0u8; (tw * th * 4) as usize];
    for px in out.chunks_exact_mut(4) {
        px.copy_from_slice(&[18, 18, 20, 255]);
    }
    for (k, img) in images.iter().enumerate() {
        let (cx, cy) = (k as u32 % cols, k as u32 / cols);
        let (ox, oy) = (gap + cx * (w + gap), gap + cy * (h + gap));
        for y in 0..h {
            let src = (y * w * 4) as usize;
            let dst = (((oy + y) * tw + ox) * 4) as usize;
            out[dst..dst + (w * 4) as usize].copy_from_slice(&img[src..src + (w * 4) as usize]);
        }
    }
    (out, tw, th)
}

fn shrink(rgba: &[u8], w: u32, h: u32, k: u32) -> Vec<u8> {
    let (ow, oh) = (w / k, h / k);
    let mut out = vec![0u8; (ow * oh * 4) as usize];
    for y in 0..oh {
        for x in 0..ow {
            let mut acc = [0u32; 4];
            for dy in 0..k {
                for dx in 0..k {
                    let i = (((y * k + dy) * w + x * k + dx) * 4) as usize;
                    for c in 0..4 {
                        acc[c] += rgba[i + c] as u32;
                    }
                }
            }
            let o = ((y * ow + x) * 4) as usize;
            for c in 0..4 {
                out[o + c] = (acc[c] / (k * k)) as u8;
            }
        }
    }
    out
}

fn save(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) {
    std::fs::write(path, encode_png(w, h, rgba).expect("png")).expect("write png");
}

struct Row {
    name: &'static str,
    title: &'static str,
    w: u32,
    h: u32,
    spp: u32,
    secs: f64,
    bodies: usize,
    tris: usize,
    unique_tris: usize,
    accel_ms: f64,
    new: bool,
}

/// 5x7 glyphs, a row a byte, the top row first and bit 4 the left column.
fn glyph(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x1E],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x02, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x11, 0x19, 0x15, 0x13, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x15, 0x0A],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x11, 0x0A, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1F, 0x02, 0x04, 0x02, 0x01, 0x11, 0x0E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        '.' => [0, 0, 0, 0, 0, 0x0C, 0x0C],
        ',' => [0, 0, 0, 0, 0x0C, 0x04, 0x08],
        '-' => [0, 0, 0, 0x1F, 0, 0, 0],
        '+' => [0, 0x04, 0x04, 0x1F, 0x04, 0x04, 0],
        ':' => [0, 0x0C, 0x0C, 0, 0x0C, 0x0C, 0],
        '/' => [0, 0x01, 0x02, 0x04, 0x08, 0x10, 0],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '>' => [0x08, 0x04, 0x02, 0x01, 0x02, 0x04, 0x08],
        '=' => [0, 0, 0x1F, 0, 0x1F, 0, 0],
        _ => [0; 7],
    }
}

/// White text on a dark plate, its left edge at `at` (shares of the frame) and centred on it vertically.
fn draw_text(rgba: &mut [u8], w: u32, h: u32, at: [f32; 2], text: &str, k: u32) {
    let (cw, ch) = (6 * k, 7 * k);
    let tw = text.chars().count() as u32 * cw;
    let x0 = (at[0] * w as f32) as i64;
    let y0 = (at[1] * h as f32) as i64 - ch as i64 / 2;
    let mut put = |x: i64, y: i64, f: &dyn Fn(&mut [u8])| {
        if x >= 0 && y >= 0 && x < w as i64 && y < h as i64 {
            let i = ((y as u32 * w + x as u32) * 4) as usize;
            f(&mut rgba[i..i + 4]);
        }
    };
    let pad = 2 * k as i64;
    for y in y0 - pad..y0 + ch as i64 + pad {
        for x in x0 - pad..x0 + tw as i64 + pad - k as i64 {
            put(x, y, &|p| {
                for c in &mut p[..3] {
                    *c = (*c as u32 * 35 / 100) as u8;
                }
            });
        }
    }
    for (n, c) in text.chars().enumerate() {
        let g = glyph(c);
        for (row, bits) in g.iter().enumerate() {
            for col in 0..5 {
                if bits & (0x10 >> col) == 0 {
                    continue;
                }
                for dy in 0..k {
                    for dx in 0..k {
                        let x = x0 + (n as u32 * cw + col * k + dx) as i64;
                        let y = y0 + (row as u32 * k + dy) as i64;
                        put(x, y, &|p| p[..3].copy_from_slice(&[240, 240, 236]));
                    }
                }
            }
        }
    }
}

fn read_png(path: &std::path::Path) -> Vec<u8> {
    let bytes = std::fs::read(path).unwrap();
    let dec = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = dec.read_info().unwrap();
    let mut buf = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut buf).unwrap();
    buf
}

/// Open Image Denoise from SHOW_OIDN, else from where the app installs it, so the denoise scene can compare it.
fn load_oidn() {
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("SHOW_OIDN").map(Into::into).into_iter().collect();
    if let Some(app) = std::env::var_os("APPDATA").or_else(|| std::env::var_os("XDG_CONFIG_HOME")) {
        for id in ["dev.fundacad.app", "dev.fundacad.app.dev"] {
            dirs.push(fundacad_tracer::oidn::dir_in(&std::path::Path::new(&app).join(id)));
        }
    }
    for d in dirs.iter().filter(|d| d.is_dir()) {
        match fundacad_tracer::oidn::load(d) {
            Ok(()) => {
                eprintln!("oidn loaded from {}", d.display());
                return;
            }
            Err(e) => eprintln!("oidn not loaded from {}: {e}", d.display()),
        }
    }
}

/// The denoise scene: one low sample picture raw, through the edge aware filter and through Open Image Denoise,
/// each saved whole, and a frame split in thirds between them.
fn denoise_pictures(t: &mut Tracer, out: &std::path::Path, w: u32, h: u32, spp: u32) -> f64 {
    let start = Instant::now();
    let mut pics = vec![];
    for (tag, engine, q) in [
        ("raw", Engine::Filter, Quality::Off),
        ("filter", Engine::Filter, Quality::High),
        ("oidn", Engine::Oidn, Quality::High),
    ] {
        t.set_denoise_tuning(Tuning { engine, ..Tuning::default() });
        let mut p = t.begin_picture(w, h, spp, q).expect("picture");
        while !t.trace_picture(&mut p, Duration::from_millis(100)) {
            if let Some(f) = t.fault() {
                panic!("denoise: {f}");
            }
        }
        p.denoise();
        let by = p.denoised_by();
        let mut img = t.finish_picture(p);
        let what = match (tag, by) {
            ("raw", _) => format!("RAW {spp} SPP"),
            (_, Some(Denoiser::Oidn)) => "OIDN".to_string(),
            ("oidn", _) => "OIDN MISSING, FILTER".to_string(),
            _ => "EDGE AWARE FILTER".to_string(),
        };
        eprintln!("denoise {tag}: {what}");
        pics.push((img.clone(), what.clone()));
        draw_text(&mut img, w, h, [0.02, 0.05], &what, 2 * (h / 360).max(1));
        save(&out.join(format!("denoise-{tag}.png")), w, h, &img);
    }
    let mut split = pics[0].0.clone();
    for (k, (img, what)) in pics.iter().enumerate() {
        let (x0, x1) = (k as u32 * w / 3, (k as u32 + 1) * w / 3);
        for y in 0..h {
            let a = ((y * w + x0) * 4) as usize;
            let b = ((y * w + x1) * 4) as usize;
            split[a..b].copy_from_slice(&img[a..b]);
        }
        if k > 0 {
            for y in 0..h {
                let i = ((y * w + x0) * 4) as usize;
                split[i..i + 8].copy_from_slice(&[255, 255, 255, 255, 30, 30, 30, 255]);
            }
        }
        draw_text(&mut split, w, h, [x0 as f32 / w as f32 + 0.01, 0.05], what, (h / 360).max(1));
    }
    t.set_denoise_tuning(Tuning::default());
    let secs = start.elapsed().as_secs_f64();
    save(&out.join("denoise.png"), w, h, &split);
    secs
}

fn main() {
    let out = std::path::PathBuf::from(env("SHOW_OUT", "target/showcase"));
    std::fs::create_dir_all(&out).unwrap();
    let preview = std::env::var_os("SHOW_PREVIEW").is_some();
    let (mut w, mut h): (u32, u32) = (env("SHOW_W", "1920").parse().unwrap(), env("SHOW_H", "1080").parse().unwrap());
    let mut spp: u32 = env("SHOW_SPP", "2048").parse().unwrap();
    if preview {
        (w, h, spp) = (w / 4, h / 4, env("SHOW_SPP", "32").parse().unwrap());
    }
    let max_s: f64 = env("SHOW_MAX_S", "150").parse().unwrap();
    let rest: u64 = env("SHOW_REST_S", "15").parse().unwrap();
    // The bool marks the scenes of the second sheet.
    let builders: [(&str, fn() -> Scene, bool); 13] = [
        ("product", product, false),
        ("still", still, false),
        ("mech", mech, false),
        ("night", night, false),
        ("sss", sss_scene, false),
        ("chess", chess, false),
        ("glass-top", more::glass_top, true),
        ("flags", more::flags, true),
        ("lights", more::lights, true),
        ("materials", more::materials, true),
        ("archviz", more::archviz, true),
        ("big", more::big, true),
        ("denoise", more::denoise, true),
    ];
    let all: Vec<&str> = builders.iter().map(|b| b.0).collect();
    let wanted = env("SHOW_SCENES", &all.join(","));
    load_oidn();

    let mut t = Tracer::new(TracerOptions::default()).expect("adapter");
    eprintln!("adapter {} path {:?}", t.adapter(), t.path());
    t.resize(w, h);
    let mut rows = vec![];
    let mut strips = vec![];
    let side = (h / 3).min(360);
    for (name, build, new) in builders.iter().filter(|(n, _, _)| wanted.split(',').any(|x| x == *n)) {
        if !rows.is_empty() && rest > 0 {
            std::thread::sleep(Duration::from_secs(rest));
        }
        let mut s = build();
        let hide = env("SHOW_HIDE", "");
        s.bodies.retain(|b| !hide.split(',').any(|p| !p.is_empty() && b.id.starts_with(p)));
        let used: std::collections::HashSet<String> = s.bodies.iter().map(|b| b.key.clone()).collect();
        s.meshes.retain(|k, _| used.contains(k));
        // The tracer keeps meshes by key across scenes, so a key reused by another scene would draw the old mesh.
        s.meshes = s.meshes.drain().map(|(k, m)| (format!("{name}/{k}"), m)).collect();
        for b in &mut s.bodies {
            b.key = format!("{name}/{}", b.key);
        }
        let bodies = s.bodies.len();
        let tris = s.tris();
        let unique_tris: usize = s.meshes.values().map(|m| m.tri_count()).sum();
        if s.lamps_asked > MAX_LAMPS {
            eprintln!(
                "{name}: {} lamps asked, the tracer keeps {}, {} left out",
                s.lamps_asked,
                s.look.lamps.as_slice().len(),
                s.lamps_asked - s.look.lamps.as_slice().len()
            );
        }
        let spp = s.spp.map_or(spp, |n| n.min(spp));
        let ta = Instant::now();
        t.set_cap(spp);
        t.set_environment(s.env.clone());
        t.set_look(s.look);
        t.set_camera(s.camera);
        let mut meshes = s.meshes.clone();
        for key in t.set_bodies(s.bodies.clone()) {
            t.add_mesh(&key, meshes.remove(&key).expect("mesh"));
        }
        t.apply();
        t.wait().expect("gpu");
        let accel_ms = ta.elapsed().as_secs_f64() * 1e3;
        if std::env::var_os("SHOW_LAB").is_some() {
            lab::run(&mut t, &out, name, w, h);
            continue;
        }
        let file = if preview { format!("preview-{name}.png") } else { format!("{name}.png") };
        let (secs, samples) = if *name == "denoise" {
            let secs = denoise_pictures(&mut t, &out, w, h, spp);
            if file != "denoise.png" {
                std::fs::copy(out.join("denoise.png"), out.join(&file)).unwrap();
            }
            (secs, spp)
        } else {
            let milestones = [16u32, 64, 256, 1024];
            let mut crops = vec![];
            let start = Instant::now();
            let mut excluded = 0.0;
            loop {
                let traced = start.elapsed().as_secs_f64() - excluded;
                if t.done() || traced > max_s {
                    break;
                }
                let next = milestones.iter().copied().find(|m| *m > t.samples()).unwrap_or(spp).min(spp);
                t.set_cap(next);
                t.trace_for(Duration::from_millis(250));
                if let Some(f) = t.fault() {
                    panic!("{name}: {f}");
                }
                if t.samples() == next && milestones.contains(&next) && !preview {
                    let tc = Instant::now();
                    crops.push(crop(&t.resolve(), w, h, s.crop, side));
                    excluded += tc.elapsed().as_secs_f64();
                }
                if t.samples() >= next && next < spp {
                    t.set_cap(spp);
                }
                if t.samples() >= spp {
                    break;
                }
            }
            let secs = start.elapsed().as_secs_f64() - excluded;
            let mut img = t.resolve();
            if !crops.is_empty() {
                while crops.len() < milestones.len() {
                    crops.push(crop(&img, w, h, s.crop, side));
                }
                crops.push(crop(&img, w, h, s.crop, side));
                let (strip, sw, sh) = tile(&crops, side, side, crops.len() as u32, 6);
                save(&out.join(format!("{name}-convergence.png")), sw, sh, &strip);
                strips.push(strip);
            }
            let k = (h / 360).max(1);
            for (at, text, scale) in &s.labels {
                draw_text(&mut img, w, h, *at, text, scale * k);
            }
            save(&out.join(&file), w, h, &img);
            if preview {
                let hdr = t.read_hdr();
                let e = t_exposure(&hdr);
                let logavg = (hdr.iter().map(|c| (lumi(*c) + 1e-4).ln()).sum::<f32>() / hdr.len() as f32).exp();
                eprintln!("{name}: exposure {} log-average {logavg:.3}, mid grey wants x{:.2}", s.look.exposure, e);
            }
            (secs, t.samples())
        };
        let row =
            Row { name, title: s.title, w, h, spp: samples, secs, bodies, tris, unique_tris, accel_ms, new: *new };
        println!(
            "{{\"scene\":\"{}\",\"w\":{},\"h\":{},\"spp\":{},\"secs\":{:.2},\"spp_per_s\":{:.2},\"mpaths_per_s\":{:.1},\"bodies\":{},\"tris\":{},\"unique_tris\":{},\"accel_ms\":{:.0}}}",
            row.name, w, h, row.spp, secs, row.spp as f64 / secs, row.spp as f64 * (w * h) as f64 / secs / 1e6, bodies, tris, unique_tris, accel_ms
        );
        rows.push(row);
    }
    if rows.is_empty() {
        return;
    }
    if !strips.is_empty() {
        let cw = 5 * side + 6 * 6;
        let ch = side + 12;
        let (all, aw, ah) = tile(&strips, cw, ch, 1, 0);
        save(&out.join("convergence.png"), aw, ah, &all);
    }
    let k = if preview { 1 } else { 3 };
    let sheet = |rows: &[&Row], file: &str| {
        if rows.is_empty() {
            return;
        }
        let thumbs: Vec<Vec<u8>> = rows
            .iter()
            .map(|r| {
                let f = if preview { format!("preview-{}.png", r.name) } else { format!("{}.png", r.name) };
                let mut th = shrink(&read_png(&out.join(f)), r.w, r.h, k);
                draw_text(&mut th, r.w / k, r.h / k, [0.03, 0.93], r.name, 1);
                th
            })
            .collect();
        let (sheet, sw, sh) = tile(&thumbs, w / k, h / k, 3, 8);
        save(&out.join(file), sw, sh, &sheet);
    };
    let pre = if preview { "preview-" } else { "" };
    sheet(&rows.iter().collect::<Vec<_>>(), &format!("{pre}contact-sheet.png"));
    sheet(&rows.iter().filter(|r| r.new).collect::<Vec<_>>(), &format!("{pre}contact-sheet-new.png"));
    if preview {
        return;
    }
    let mut md = String::new();
    md.push_str(&format!(
        "# Showcase benchmark\n\nGPU: {} ({:?} path). Headless, `cargo run --release --example showcase` in crates/fundacad-tracer.\n\
         Time is tracing only, from the first dispatch to the last sample, without the resolves for the convergence crops;\n\
         for the denoise scene it is the three pictures with their denoises.\n\
         Mpaths/s counts camera paths (one per pixel per sample). Triangles count every instance, unique counts each mesh once.\n\n",
        t.adapter(),
        t.path(),
    ));
    md.push_str("| Scene | Image | Resolution | spp | Wall time (s) | spp/s | Mpaths/s | Bodies | Triangles | Unique triangles | Scene upload and BVH (ms) |\n");
    md.push_str("|---|---|---|---|---|---|---|---|---|---|---|\n");
    for r in &rows {
        md.push_str(&format!(
            "| {} | {}.png | {}x{} | {} | {:.1} | {:.1} | {:.1} | {} | {} | {} | {:.0} |\n",
            r.title,
            r.name,
            r.w,
            r.h,
            r.spp,
            r.secs,
            r.spp as f64 / r.secs,
            r.spp as f64 * (r.w * r.h) as f64 / r.secs / 1e6,
            r.bodies,
            r.tris,
            r.unique_tris,
            r.accel_ms
        ));
    }
    md.push_str("\nConvergence strips (`<scene>-convergence.png`, all in `convergence.png`): the same crop at 16, 64, 256, 1024 spp and the final count, left to right.\n");
    std::fs::write(out.join("bench.md"), md).unwrap();
}

fn lumi(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn t_exposure(hdr: &[[f32; 3]]) -> f32 {
    let logavg = (hdr.iter().map(|c| (lumi(*c) + 1e-4).ln()).sum::<f32>() / hdr.len() as f32).exp();
    0.18 / logavg.max(1e-6)
}
