//! Lamps with a size and glowing bodies as area lights in the Realtime view, shaded in area_lights.wgsl with
//! linearly transformed cosines. Lamps read their sizes and radiance from the tracer's lamps.rs, a glowing body
//! lights through the faces of a box around its glowing triangles.

#[cfg(test)]
#[path = "area_lights_tests.rs"]
mod tests;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use glam::{Mat3, Mat4, Vec3};

use super::lights::{Kind, Light};
use super::studio_lamps;

pub const MAX_EMITTERS: usize = 12;
pub const LTC_SIZE: u32 = 64;
/// The fitted GGX tables of Heitz, Dupuy, Hill and Neubelt 2016 (selfshadow/ltc_code), as two 64 by 64 layers of
/// half float RGBA: the inverse matrix's four free entries, then the BRDF's norm and Fresnel term.
pub static LTC: &[u8] = include_bytes!("ltc_ggx.bin");

pub const RECT: f32 = 1.0;
pub const SPHERE: f32 = 2.0;
pub const SUN: f32 = 3.0;
/// Past this a sphere seen from close by or a very wide sun stops growing, its square would wrap the horizon.
const MAX_HALF_ANGLE: f32 = 80.0 * std::f32::consts::PI / 180.0;

static FAILED: AtomicBool = AtomicBool::new(false);

pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("FUNDACAD_REALTIME_AREA_LIGHTS").map_or(true, |v| v != "0"))
}

/// Whether the studio shader is built with the area lights: off by the switch, or after a pipeline failed with them.
pub fn shader_on() -> bool {
    enabled() && !FAILED.load(Ordering::Relaxed)
}

pub fn fail() {
    FAILED.store(true, Ordering::Relaxed);
}

/// The GPU tests build on several devices in one process, so one device's failure must not carry to the next.
#[cfg(test)]
pub fn retry() {
    FAILED.store(false, Ordering::Relaxed);
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct AreaUniforms {
    /// x 1 with the area lights on, y the emitters, z 1 when any lamp has a size or any emitter is there.
    pub info: [f32; 4],
    /// Per packed lamp: xyz a rect's half width, w the shape (0 a point, [`RECT`], [`SPHERE`] or [`SUN`]); xyz a
    /// rect's half height, w a sphere's radius in mm or the tangent of a sun's angular radius; rgb the radiance.
    pub lamps: [[f32; 4]; studio_lamps::MAX * 3],
    /// Per emitter: the centre, the half width, the half height, the radiance. It shines along width cross height.
    pub emitters: [[f32; 4]; MAX_EMITTERS * 4],
}

impl Default for AreaUniforms {
    fn default() -> Self {
        Self { info: [0.0; 4], lamps: [[0.0; 4]; studio_lamps::MAX * 3], emitters: [[0.0; 4]; MAX_EMITTERS * 4] }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Emitter {
    pub centre: Vec3,
    pub u: Vec3,
    pub v: Vec3,
    pub radiance: Vec3,
}

impl Emitter {
    fn power(&self) -> f32 {
        lum(self.radiance) * 4.0 * self.u.length() * self.v.length()
    }

    pub fn placed(&self, m: Mat4) -> Emitter {
        let (u, v) = (m.transform_vector3(self.u), m.transform_vector3(self.v));
        // A mirroring matrix turns u cross v inward, swapping them keeps the face shining out.
        let (u, v) = if m.determinant() < 0.0 { (v, u) } else { (u, v) };
        Emitter { centre: m.transform_point3(self.centre), u, v, radiance: self.radiance }
    }
}

/// The bodies' boxes where a Move drag carries them, strongest first. The body a face drag stretches is left out,
/// its box no longer fits it.
pub fn placed(
    boxes: &[(usize, Vec<Emitter>)],
    stretch: Option<usize>,
    moved: Option<&(Vec<bool>, Mat4)>,
) -> Vec<Emitter> {
    let bodies = boxes
        .iter()
        .filter(|(i, _)| stretch != Some(*i))
        .map(|(i, b)| match moved.filter(|(m, _)| m.get(*i) == Some(&true)) {
            Some((_, m)) => b.iter().map(|e| e.placed(*m)).collect(),
            None => b.clone(),
        })
        .collect();
    strongest(bodies)
}

fn lum(c: Vec3) -> f32 {
    0.2126 * c.x + 0.7152 * c.y + 0.0722 * c.z
}

pub type LampRows = [[f32; 4]; studio_lamps::MAX * 3];

/// The shape rows of each packed lamp, from the tracer's own packing so both read the same sizes and radiance.
pub fn lamp_rows(lights: &[Light]) -> LampRows {
    let mut out = [[0.0; 4]; studio_lamps::MAX * 3];
    for (i, l) in studio_lamps::packed(lights).iter().enumerate() {
        let p = fundacad_tracer::lamps::pack(&[l.lamp()], [0.0; 3]);
        let e = [p[2][0], p[2][1], p[2][2], 0.0];
        let rows = match l.kind {
            Kind::Area => [[p[3][0], p[3][1], p[3][2], RECT], [p[4][0], p[4][1], p[4][2], 0.0], e],
            Kind::Point | Kind::Spot if p[1][3] > 0.0 => [[0.0, 0.0, 0.0, SPHERE], [0.0, 0.0, 0.0, p[1][3]], e],
            Kind::Sun if p[3][3] > 0.0 => {
                let half = (l.angle.clamp(0.0, 180.0) * 0.5).to_radians().min(f64::from(MAX_HALF_ANGLE)) as f32;
                [[0.0, 0.0, 0.0, SUN], [0.0, 0.0, 0.0, half.tan()], e]
            }
            _ => continue,
        };
        if rows.iter().flatten().all(|x| x.is_finite()) {
            out[i * 3..i * 3 + 3].copy_from_slice(&rows);
        }
    }
    out
}

pub fn uniforms(on: bool, lamps: &LampRows, emitters: &[Emitter]) -> AreaUniforms {
    let mut u = AreaUniforms::default();
    if !on {
        return u;
    }
    u.lamps = *lamps;
    let mut n = 0;
    for e in emitters.iter().take(MAX_EMITTERS) {
        let rows = [e.centre, e.u, e.v, e.radiance].map(|v| [v.x, v.y, v.z, 0.0]);
        if rows.iter().flatten().all(|x| x.is_finite()) {
            u.emitters[n * 4..n * 4 + 4].copy_from_slice(&rows);
            n += 1;
        }
    }
    let sized = lamps.iter().step_by(3).any(|r| r[3] > 0.5);
    u.info = [1.0, n as f32, if sized || n > 0 { 1.0 } else { 0.0 }, 0.0];
    u
}

/// A glowing triangle in world mm and its radiance.
pub type Glow = ([Vec3; 3], Vec3);

/// A body's glowing triangles, `glow` giving a face's radiance or None.
pub fn glowing(positions: &[f32], indices: &[u32], face_ids: &[u32], glow: impl Fn(u32) -> Option<Vec3>) -> Vec<Glow> {
    let at = |v: u32| {
        let i = v as usize * 3;
        positions.get(i..i + 3).map(|p| Vec3::new(p[0], p[1], p[2]))
    };
    let mut out = Vec::new();
    for (t, tri) in indices.chunks_exact(3).enumerate() {
        let Some(l) = face_ids.get(t).and_then(|f| glow(*f)) else { continue };
        if let (Some(a), Some(b), Some(c)) = (at(tri[0]), at(tri[1]), at(tri[2])) {
            out.push(([a, b, c], l));
        }
    }
    out
}

/// The faces of the tightest box found round the glowing triangles. Each face carries the power the
/// triangles send its way, so the box shines about as the body does from every side.
pub fn proxy(tris: &[Glow]) -> Vec<Emitter> {
    let mut area = 0.0;
    let mut mean = Vec3::ZERO;
    for ([a, b, c], _) in tris {
        let w = (*b - *a).cross(*c - *a).length() * 0.5;
        area += w;
        mean += (*a + *b + *c) / 3.0 * w;
    }
    if !(area > 0.0) || !mean.is_finite() {
        return Vec::new();
    }
    mean /= area;
    let mut cov = [[0.0f32; 3]; 3];
    for ([a, b, c], _) in tris {
        let w = (*b - *a).cross(*c - *a).length() * 0.5;
        let (a, b, c) = (*a - mean, *b - mean, *c - mean);
        let s = a + b + c;
        for (i, row) in cov.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x += w / 12.0 * (a[i] * a[j] + b[i] * b[j] + c[i] * c[j] + s[i] * s[j]);
            }
        }
    }
    let axes = frames(tris, principal_axes(cov))
        .into_iter()
        .map(|axes| (extent(tris, axes), axes))
        .min_by(|a, b| box_area(a.0).total_cmp(&box_area(b.0)))
        .map_or([Vec3::X, Vec3::Y, Vec3::Z], |(_, axes)| axes);
    let (lo, hi) = extent(tris, axes);
    let mut power = [[Vec3::ZERO; 2]; 3];
    for ([a, b, c], l) in tris {
        let n2 = (*b - *a).cross(*c - *a);
        for (k, e) in axes.iter().enumerate() {
            let w = n2.dot(*e) * 0.5;
            power[k][usize::from(w < 0.0)] += *l * w.abs();
        }
    }
    let half = (hi - lo) * 0.5;
    let mid = (hi + lo) * 0.5;
    let centre = axes[0] * mid.x + axes[1] * mid.y + axes[2] * mid.z;
    let floor = (half.max_element() * 1e-4).max(1e-6);
    let size = half.max(Vec3::splat(floor));
    let mut out = Vec::new();
    for k in 0..3 {
        let (k1, k2) = ((k + 1) % 3, (k + 2) % 3);
        let u = axes[k1] * size[k1];
        let v = axes[k2] * size[k2];
        let face = 4.0 * size[k1] * size[k2];
        for (side, sign) in [(0, 1.0), (1, -1.0)] {
            let p = power[k][side];
            if lum(p) <= 0.0 {
                continue;
            }
            let (u, v) = if sign > 0.0 { (u, v) } else { (v, u) };
            out.push(Emitter { centre: centre + axes[k] * half[k] * sign, u, v, radiance: p / face });
        }
    }
    out
}

fn extent(tris: &[Glow], axes: [Vec3; 3]) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for p in tris.iter().flat_map(|(t, _)| t) {
        let q = Vec3::new(axes[0].dot(*p), axes[1].dot(*p), axes[2].dot(*p));
        lo = lo.min(q);
        hi = hi.max(q);
    }
    (lo, hi)
}

fn box_area((lo, hi): (Vec3, Vec3)) -> f32 {
    let d = hi - lo;
    d.x * d.y + d.y * d.z + d.z * d.x
}

/// The principal axes, which miss a box's turn when the spread is the same every way, as for a cube, and the frames
/// of the largest triangles' normals and edges, which find it.
fn frames(tris: &[Glow], pca: [Vec3; 3]) -> Vec<[Vec3; 3]> {
    let mut big: Vec<&[Vec3; 3]> = tris.iter().map(|(t, _)| t).collect();
    let area = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).length_squared();
    big.sort_by(|a, b| area(b).total_cmp(&area(a)));
    big.truncate(4);
    let from = big.into_iter().flat_map(|t| {
        let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
        [0, 1, 2].map(|i| {
            let e = (t[(i + 1) % 3] - t[i]).reject_from(n).normalize_or_zero();
            [n, e, n.cross(e)]
        })
    });
    std::iter::once(pca)
        .chain(from)
        .filter(|f| f.iter().all(|a| a.is_finite() && (a.length() - 1.0).abs() < 1e-3))
        .collect()
}

/// The strongest bodies' boxes that fit in [`MAX_EMITTERS`] faces, a body kept whole or left out.
pub fn strongest(bodies: Vec<Vec<Emitter>>) -> Vec<Emitter> {
    let mut ranked: Vec<(f32, Vec<Emitter>)> =
        bodies.into_iter().map(|b| (b.iter().map(Emitter::power).sum::<f32>(), b)).collect();
    ranked.retain(|(p, b)| *p > 0.0 && p.is_finite() && !b.is_empty());
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out = Vec::new();
    for (_, b) in ranked {
        if out.len() + b.len() <= MAX_EMITTERS {
            out.extend(b);
        }
    }
    out
}

/// Unit, right handed eigenvectors of a symmetric matrix by cyclic Jacobi, the identity when it does not settle.
fn principal_axes(m: [[f32; 3]; 3]) -> [Vec3; 3] {
    let mut a = m.map(|r| r.map(f64::from));
    let mut v = [[1.0f64, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..24 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        let scale = a[0][0].abs() + a[1][1].abs() + a[2][2].abs();
        if off <= 1e-12 * scale.max(1e-30) {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-30 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for k in 0..3 {
                let (akp, akq) = (a[k][p], a[k][q]);
                a[k][p] = c * akp - s * akq;
                a[k][q] = s * akp + c * akq;
            }
            for k in 0..3 {
                let (apk, aqk) = (a[p][k], a[q][k]);
                a[p][k] = c * apk - s * aqk;
                a[q][k] = s * apk + c * aqk;
            }
            for row in v.iter_mut() {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    let mut order = [0, 1, 2];
    order.sort_by(|x, y| a[*y][*y].total_cmp(&a[*x][*x]));
    let col = |k: usize| Vec3::new(v[0][k] as f32, v[1][k] as f32, v[2][k] as f32);
    let e0 = col(order[0]).normalize_or_zero();
    let e1 = col(order[1]).normalize_or_zero();
    let e2 = e0.cross(e1);
    if !(e2.length() > 0.5) || !e0.is_finite() || !e1.is_finite() {
        return [Vec3::X, Vec3::Y, Vec3::Z];
    }
    let e2 = e2.normalize();
    [e0, e2.cross(e0), e2]
}

fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((bits >> 10) & 0x1f);
    let man = f32::from(bits & 0x3ff);
    sign * match exp {
        0 => man * 2f32.powi(-24),
        31 => f32::NAN,
        e => (1.0 + man / 1024.0) * 2f32.powi(e - 15),
    }
}

type Table = Vec<[f32; 4]>;

fn tables() -> &'static (Table, Table) {
    static T: OnceLock<(Table, Table)> = OnceLock::new();
    T.get_or_init(|| {
        let texels: Vec<[f32; 4]> =
            LTC.chunks_exact(8).map(|c| [0, 2, 4, 6].map(|k| half(u16::from_le_bytes([c[k], c[k + 1]])))).collect();
        let n = (LTC_SIZE * LTC_SIZE) as usize;
        (texels[..n].to_vec(), texels[n..2 * n].to_vec())
    })
}

/// The tables bilinearly sampled as the shader's linear sampler reads them.
pub fn ltc_sample(rough: f32, nv: f32) -> ([f32; 4], [f32; 4]) {
    let size = LTC_SIZE as f32;
    let uv = [rough.clamp(0.0, 1.0), (1.0 - nv.clamp(0.0, 1.0)).sqrt()].map(|t| t * (size - 1.0) / size + 0.5 / size);
    let (m, a) = tables();
    let x = uv[0] * size - 0.5;
    let y = uv[1] * size - 0.5;
    let (x0, y0) = (x.floor().clamp(0.0, size - 1.0), y.floor().clamp(0.0, size - 1.0));
    let (fx, fy) = ((x - x0).clamp(0.0, 1.0), (y - y0).clamp(0.0, 1.0));
    let (x0, y0) = (x0 as usize, y0 as usize);
    let (x1, y1) = ((x0 + 1).min(LTC_SIZE as usize - 1), (y0 + 1).min(LTC_SIZE as usize - 1));
    let at = |t: &Table| {
        let s = LTC_SIZE as usize;
        let p = |x: usize, y: usize| t[y * s + x];
        let mut out = [0.0; 4];
        for (k, o) in out.iter_mut().enumerate() {
            let top = p(x0, y0)[k] * (1.0 - fx) + p(x1, y0)[k] * fx;
            let bottom = p(x0, y1)[k] * (1.0 - fx) + p(x1, y1)[k] * fx;
            *o = top * (1.0 - fy) + bottom * fy;
        }
        out
    };
    (at(m), at(a))
}

/// What a point needs for every light: the matrices into the GGX lobe's and the cosine's frame, and the norm and
/// Fresnel scale of f0 and of 1 - f0.
pub struct Ltc {
    pub spec: Mat3,
    pub diffuse: Mat3,
    pub fresnel: [f32; 2],
}

pub fn ltc(n: Vec3, v: Vec3, rough: f32) -> Ltc {
    let (t1, t2) = ltc_sample(rough, n.dot(v));
    let inv = Mat3::from_cols(Vec3::new(t1[0], 0.0, t1[1]), Vec3::Y, Vec3::new(t1[2], 0.0, t1[3]));
    let frame = frame(n, v);
    Ltc { spec: inv * frame, diffuse: frame, fresnel: [t2[0], t2[1]] }
}

fn frame(n: Vec3, v: Vec3) -> Mat3 {
    let t = v - n * n.dot(v);
    let t = if t.length_squared() > 1e-8 { t.normalize() } else { n.any_orthonormal_vector() };
    Mat3::from_cols(t, n.cross(t), n).transpose()
}

fn edge(a: Vec3, b: Vec3) -> Vec3 {
    let x = a.dot(b);
    let y = x.abs();
    let p = 0.8543985 + (0.4965155 + 0.0145206 * y) * y;
    let q = 3.417594 + (4.1616724 + y) * y;
    let r = p / q;
    let ts = if x > 0.0 { r } else { 0.5 / (1.0 - x * x).max(1e-7).sqrt() - r };
    a.cross(b) * ts
}

/// The share of the transformed cosine a quad covers, its corners relative to the point, horizon clipped by Hill's
/// sphere fit.
pub fn quad(m: Mat3, p: [Vec3; 4]) -> f32 {
    let q = p.map(|x| (m * x).normalize_or_zero());
    let f = edge(q[0], q[1]) + edge(q[1], q[2]) + edge(q[2], q[3]) + edge(q[3], q[0]);
    let l = f.length();
    ((l * l + f.z) / (l + 1.0)).max(0.0)
}

/// A rect's corners relative to the point, in the order [`quad`] takes them, shining along `u` cross `v`.
pub fn rect(c: Vec3, u: Vec3, v: Vec3) -> [Vec3; 4] {
    [c - u - v, c - u + v, c + u + v, c + u - v]
}

/// A square of a disc's area at unit distance along `w`, turned by `turn`, facing the point.
pub fn disc(w: Vec3, tan_r: f32, turn: f32) -> [Vec3; 4] {
    let side = if w.z.abs() > 0.99 { w.cross(Vec3::Y) } else { w.cross(Vec3::Z) }.normalize();
    let up = w.cross(side);
    let h = tan_r * std::f32::consts::PI.sqrt() * 0.5;
    let x = (side * turn.cos() + up * turn.sin()) * h;
    rect(w, x, x.cross(w))
}

/// A sphere's angular radius as its tangent, capped at [`MAX_HALF_ANGLE`].
pub fn sphere_tan(dist: f32, radius: f32) -> f32 {
    let cap = MAX_HALF_ANGLE.tan();
    if dist <= radius {
        return cap;
    }
    (radius / (dist * dist - radius * radius).sqrt()).min(cap)
}
