//! A still of a shape, drawn on the CPU so a panel can show one without the view's renderer and its scene. The view
//! draws the part a drag carries with it too, over its own frame.

use glam::{Mat3, Vec2, Vec3};

use super::Mesh;

/// Samples per pixel across, averaged at the end.
const SAMPLES: usize = 3;
/// How far above the horizon and round the part the eye stands, in degrees.
const ELEVATION: f32 = 33.0;
const AZIMUTH: f32 = -63.0;
/// The room left round the part, as a share of the picture.
const MARGIN: f32 = 0.07;
/// How far a thread's flanks lean out of the plain surface they are drawn on.
const FLANK: f32 = 0.95;
const STEEL: Vec3 = Vec3::new(0.60, 0.645, 0.71);
const INK: Vec3 = Vec3::new(0.055, 0.065, 0.09);
/// A leaning part has to look this much larger than one that stands straight.
const LEAN_GAIN: f32 = 1.3;
const MAX_LEAN: usize = 62;
/// What still shows of the part of a shape that is sunk into the face it stands on.
const SUNK: f32 = 0.3;

/// A thread drawn onto a plain cylinder round the part's own Z, so it shows without being modeled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thread {
    pub diameter: f32,
    pub pitch: f32,
    pub from: f32,
    pub to: f32,
    pub left: bool,
}

impl Thread {
    /// The normal at `p` with the thread cut in, `None` off the threaded surface.
    fn normal(&self, p: Vec3, n: Vec3) -> Option<Vec3> {
        let r = self.diameter / 2.0;
        let on = (p.truncate().length() / r - 1.0).abs() < 0.03 && n.z.abs() < 0.2;
        if !on || p.z < self.from || p.z > self.to {
            return None;
        }
        let turn = p.y.atan2(p.x) / std::f32::consts::TAU;
        let at = (p.z / self.pitch - if self.left { -turn } else { turn }).rem_euclid(1.0);
        // A flat crest an eighth of the pitch wide and a root a quarter wide, as a metric thread has.
        let lean = match at {
            a if a < 0.3125 => 1.0,
            a if a < 0.4375 => 0.0,
            a if a < 0.75 => -1.0,
            _ => 0.0,
        };
        Some((n + Vec3::Z * lean * FLANK).normalize())
    }
}

/// Right, up and toward the eye, as rows.
fn eye() -> Mat3 {
    let (e, a) = (ELEVATION.to_radians(), AZIMUTH.to_radians());
    let toward = Vec3::new(e.cos() * a.cos(), e.cos() * a.sin(), e.sin());
    let right = Vec3::Z.cross(toward).normalize();
    Mat3::from_cols(right, toward.cross(right), toward).transpose()
}

fn span(points: &[Vec3]) -> (Vec2, Vec2) {
    points.iter().fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(lo, hi), p| (lo.min(p.truncate()), hi.max(p.truncate())))
}

/// Points per unit that fit `span` into `size`.
fn fit((lo, hi): (Vec2, Vec2), size: Vec2) -> f32 {
    let d = (hi - lo).max(Vec2::splat(1e-6));
    (size.x / d.x).min(size.y / d.y) * (1.0 - 2.0 * MARGIN)
}

/// The turn that shows the part largest in `size`, a long screw leaning in a wide picture.
fn lean(points: &[Vec3], size: Vec2) -> Mat3 {
    let turned = |deg: usize| Mat3::from_rotation_z((deg as f32).to_radians());
    let worth = |deg: usize| {
        let m = turned(deg);
        let p: Vec<Vec3> = points.iter().map(|p| m * *p).collect();
        fit(span(&p), size) * if deg == 0 { LEAN_GAIN } else { 1.0 }
    };
    let best = (0..=MAX_LEAN).step_by(4).max_by(|a, b| worth(*a).total_cmp(&worth(*b))).unwrap_or(0);
    turned(best)
}

struct Canvas {
    w: usize,
    h: usize,
    samples: usize,
    color: Vec<Vec3>,
    alpha: Vec<f32>,
    /// Toward the eye, minus infinity where nothing is drawn.
    depth: Vec<f32>,
}

fn shade(n: Vec3) -> Vec3 {
    let n = if n.z < 0.0 { -n } else { n };
    let key = n.dot(Vec3::new(-0.48, 0.70, 0.53)).max(0.0);
    let fill = n.dot(Vec3::new(0.80, 0.05, 0.60)).max(0.0);
    let sky = 0.5 + 0.5 * n.y;
    let half = Vec3::new(-0.27, 0.40, 0.875);
    let shine = n.dot(half).max(0.0).powi(48);
    STEEL * (0.36 + 0.16 * sky + 0.62 * key + 0.30 * fill) + Vec3::splat(0.30 * shine)
}

/// The stretch of `a` to `b` between the corners `lo` and `hi`, None when all of it is outside. Counted in f64, as an
/// end near the eye lies so far off that the picture is less than one step of an f32 along the line.
fn clipped(a: Vec3, b: Vec3, lo: Vec2, hi: Vec2) -> Option<(Vec3, Vec3)> {
    let (start, d) = (a.as_dvec3(), b.as_dvec3() - a.as_dvec3());
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (at, d, lo, hi) in [(start.x, d.x, lo.x, hi.x), (start.y, d.y, lo.y, hi.y)] {
        let (lo, hi) = (f64::from(lo), f64::from(hi));
        if d == 0.0 {
            if at < lo || at > hi {
                return None;
            }
            continue;
        }
        let (t, u) = ((lo - at) / d, (hi - at) / d);
        (from, to) = (from.max(t.min(u)), to.min(t.max(u)));
    }
    let end = |t: f64| (start + d * t).as_vec3().clamp(lo.extend(f32::NEG_INFINITY), hi.extend(f32::INFINITY));
    (from <= to).then(|| (if from > 0.0 { end(from) } else { a }, if to < 1.0 { end(to) } else { b }))
}

impl Canvas {
    fn triangle(&mut self, p: [Vec3; 3], look: impl Fn(Vec3) -> (Vec3, f32)) {
        let area = (p[1] - p[0]).truncate().perp_dot((p[2] - p[0]).truncate());
        if area.abs() < 1e-9 {
            return;
        }
        let (lo, hi) = span(&p);
        let (x0, y0) = (lo.x.floor().max(0.0) as usize, lo.y.floor().max(0.0) as usize);
        let (x1, y1) = ((hi.x.ceil() as usize).min(self.w), (hi.y.ceil() as usize).min(self.h));
        for y in y0..y1 {
            for x in x0..x1 {
                let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let side = |a: Vec3, b: Vec3| (b.truncate() - a.truncate()).perp_dot(q - a.truncate()) / area;
                let (a, b, c) = (side(p[1], p[2]), side(p[2], p[0]), side(p[0], p[1]));
                if a < 0.0 || b < 0.0 || c < 0.0 {
                    continue;
                }
                let z = a * p[0].z + b * p[1].z + c * p[2].z;
                let i = y * self.w + x;
                if z > self.depth[i] {
                    self.depth[i] = z;
                    let (n, alpha) = look(Vec3::new(a, b, c));
                    self.color[i] = shade(n);
                    self.alpha[i] = alpha;
                }
            }
        }
    }

    /// Inks a crease `width` samples wide where nothing stands before it.
    fn line(&mut self, a: Vec3, b: Vec3, width: f32, bias: f32) {
        let r = width / 2.0;
        let Some((a, b)) = clipped(a, b, Vec2::splat(-r), Vec2::new(self.w as f32, self.h as f32) + r) else { return };
        let steps = (b - a).truncate().length().ceil().max(1.0);
        for s in 0..=steps as usize {
            let p = a.lerp(b, s as f32 / steps);
            let (x0, y0) = ((p.x - r).max(0.0) as usize, (p.y - r).max(0.0) as usize);
            for y in y0..((p.y + r) as usize + 1).min(self.h) {
                for x in x0..((p.x + r) as usize + 1).min(self.w) {
                    let i = y * self.w + x;
                    let near = Vec2::new(x as f32 + 0.5, y as f32 + 0.5).distance(p.truncate()) <= r;
                    if near && self.depth[i].is_finite() && p.z + bias >= self.depth[i] {
                        self.color[i] = INK;
                    }
                }
            }
        }
    }

    /// Inks the part's own outline, where its depth falls away by more than `step` within `width` samples.
    fn outline(&mut self, width: usize, step: f32) {
        let edge: Vec<usize> = (0..self.depth.len())
            .filter(|&i| {
                let (x, y) = (i % self.w, i / self.w);
                let d = self.depth[i];
                let falls = |x: Option<usize>, y: Option<usize>| match (x, y) {
                    (Some(x), Some(y)) if x < self.w && y < self.h => d - self.depth[y * self.w + x] > step,
                    _ => true,
                };
                d.is_finite()
                    && (falls(x.checked_sub(width), Some(y))
                        || falls(Some(x + width), Some(y))
                        || falls(Some(x), y.checked_sub(width))
                        || falls(Some(x), Some(y + width)))
            })
            .collect();
        for i in edge {
            self.color[i] = INK;
        }
    }

    fn shrunk(&self, w: usize, h: usize) -> Vec<u8> {
        let samples = self.samples;
        let mut out = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let (mut sum, mut on) = (Vec3::ZERO, 0.0);
                for i in (0..samples * samples)
                    .map(|k| (y * samples + k / samples) * self.w + x * samples + k % samples)
                    .filter(|&i| self.depth[i].is_finite())
                {
                    sum += self.color[i].min(Vec3::ONE) * self.alpha[i];
                    on += self.alpha[i];
                }
                let c = if on > 0.0 { sum / on } else { Vec3::ZERO };
                let b = |v: f32| (v * 255.0).round() as u8;
                out.extend([b(c.x), b(c.y), b(c.z), b(on / (samples * samples) as f32)]);
            }
        }
        out
    }
}

/// `mesh` as `w` by `h` pixels of straight RGBA on nothing, seen from above the way a catalog draws it.
pub fn draw(mesh: &Mesh, threads: &[Thread], w: usize, h: usize) -> Vec<u8> {
    let size = Vec2::new((w * SAMPLES) as f32, (h * SAMPLES) as f32);
    let mut look = eye();
    let seen: Vec<Vec3> = mesh.positions.iter().map(|p| look * *p).collect();
    look = lean(&seen, size) * look;
    let seen: Vec<Vec3> = mesh.positions.iter().map(|p| look * *p).collect();
    let (lo, hi) = span(&seen);
    let k = fit((lo, hi), size);
    let middle = (lo + hi) / 2.0;
    let place = |p: Vec3| {
        let p = look * p;
        let at = (p.truncate() - middle) * k;
        Vec3::new(size.x / 2.0 + at.x, size.y / 2.0 - at.y, p.z * k)
    };
    render(mesh, threads, (w, h), SAMPLES, look, place, false)
}

/// `mesh` where `place` puts its points: sample columns and rows from the top left, and the depth toward the eye in
/// samples. `look` turns its normals into the eye's right, up and toward. `sunk` fades what lies below the shape's own
/// zero.
pub fn render(
    mesh: &Mesh,
    threads: &[Thread],
    (w, h): (usize, usize),
    samples: usize,
    look: Mat3,
    place: impl Fn(Vec3) -> Vec3,
    sunk: bool,
) -> Vec<u8> {
    let count = w * h * samples * samples;
    let mut c = Canvas {
        w: w * samples,
        h: h * samples,
        samples,
        color: vec![Vec3::ZERO; count],
        alpha: vec![1.0; count],
        depth: vec![f32::NEG_INFINITY; count],
    };
    let placed: Vec<Vec3> = mesh.positions.iter().map(|p| place(*p)).collect();
    for t in mesh.indices.chunks_exact(3) {
        let at = [0, 1, 2].map(|i| t[i] as usize);
        let across = |v: &[Vec3], k: Vec3| k.x * v[at[0]] + k.y * v[at[1]] + k.z * v[at[2]];
        c.triangle(at.map(|i| placed[i]), |k| {
            let n = across(&mesh.normals, k).normalize_or(Vec3::Z);
            let p = across(&mesh.positions, k);
            let n = look * threads.iter().find_map(|t| t.normal(p, n)).unwrap_or(n);
            (n, if sunk && p.z < 0.0 { SUNK } else { 1.0 })
        });
    }
    let px = samples as f32;
    for [a, b] in &mesh.creases {
        c.line(place(*a), place(*b), 1.1 * px, 1.5 * px);
    }
    c.outline((samples * 3 / 4).max(1), 8.0 * px);
    c.shrunk(w, h)
}
