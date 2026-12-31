//! A tracer that checks itself: golden_small (a ball on a floor, 96x64, 64 spp)
//! traced on a tracer of its own, on the same path as the viewport's, against
//! the committed converged reference.

#[cfg(test)]
#[path = "selfcheck_tests.rs"]
mod tests;

use std::time::Instant;

use crate::{BodyDesc, Camera, Look, Mesh, PageMaterial, Path, Tracer, TracerOptions};

pub const W: u32 = 96;
pub const H: u32 = 64;
pub const SPP: u32 = 64;
/// A software adapter's check, its threshold grows with the noise of the fewer samples.
pub const CPU_SPP: u32 = 16;
const REFERENCE: &[u8] = include_bytes!("../tests/refs/golden.png");

/// Noise is read off the two halves of the samples, and the difference of a
/// picture from its reference may be this many noises, plus a floor of 2/255.
const NOISE_FACTOR: f64 = 4.0;
const FLOOR: f64 = 2.0;
const BLOCK: usize = 4;

pub fn sphere(r: f32, su: u32, sv: u32) -> Mesh {
    let mut m = Mesh::default();
    for j in 0..=sv {
        let th = std::f32::consts::PI * j as f32 / sv as f32;
        for i in 0..=su {
            let ph = std::f32::consts::TAU * i as f32 / su as f32;
            let n = [th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos()];
            m.positions.push(n.map(|c| c * r));
            m.normals.push(n);
        }
    }
    for j in 0..sv {
        for i in 0..su {
            let a = j * (su + 1) + i;
            let b = a + su + 1;
            m.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
        }
    }
    m
}

pub fn floor(s: f32) -> Mesh {
    Mesh {
        positions: vec![[-s, -s, 0.0], [s, -s, 0.0], [s, s, 0.0], [-s, s, 0.0]],
        normals: vec![[0.0, 0.0, 1.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Default::default()
    }
}

/// Khronos PBR Neutral then sRGB, the same as resolve.wgsl, as 16 bit.
pub fn display16(c: [f32; 3]) -> [u16; 3] {
    let start = 0.8 - 0.04;
    let x = c[0].min(c[1]).min(c[2]);
    let off = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
    let mut c = c.map(|v| v - off);
    let peak = c[0].max(c[1]).max(c[2]);
    if peak >= start {
        let d = 1.0 - start;
        let np = 1.0 - d * d / (peak + d - start);
        c = c.map(|v| v * np / peak);
        let g = 1.0 - 1.0 / (0.15 * (peak - np) + 1.0);
        c = c.map(|v| v + (np - v) * g);
    }
    c.map(|v| {
        let v = v.clamp(0.0, 1.0);
        let s = if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (s * 65535.0).round() as u16
    })
}

fn matte(color: [f32; 3]) -> PageMaterial {
    PageMaterial { color: Some(color), roughness: Some(1.0), ..Default::default() }
}

fn place(id: &str, at: [f32; 3], mat: PageMaterial) -> BodyDesc {
    let mut matrix = [0.0; 16];
    matrix[0] = 1.0;
    matrix[5] = 1.0;
    matrix[10] = 1.0;
    matrix[15] = 1.0;
    matrix[12..15].copy_from_slice(&at);
    BodyDesc {
        id: id.into(),
        key: format!("{id}.1"),
        matrix,
        visible: true,
        materials: vec![mat],
        ..Default::default()
    }
}

const FLOOR_SIZE: f32 = 20.0;

fn golden_camera() -> Camera {
    Camera { eye: [4.0, -6.0, 3.0], target: [0.0, 0.0, 0.8], up: [0.0, 0.0, 1.0], fov: 40.0, ..Default::default() }
}

/// The golden scene at 96x64, committed. The sample cap is the caller's.
pub fn build_golden(t: &mut Tracer) {
    t.resize(W, H);
    t.set_camera(golden_camera());
    t.set_look(Look { sun_dir: [0.4, -0.3, 1.0], sun_color: [2.0; 3], ..Look::default() });
    let bodies =
        vec![place("ball", [0.0, 0.0, 1.0], matte([0.8, 0.3, 0.2])), place("floor", [0.0; 3], matte([0.7; 3]))];
    for key in t.set_bodies(bodies) {
        t.add_mesh(&key, if key.starts_with("floor") { floor(FLOOR_SIZE) } else { sphere(1.0, 48, 24) });
    }
    t.apply();
}

/// The converged picture as rgb in 0..255 floats.
pub struct Reference {
    pub rgb: Vec<f32>,
}

impl Reference {
    pub fn golden() -> Reference {
        let mut r = png::Decoder::new(REFERENCE).read_info().expect("the committed reference decodes");
        let mut buf = vec![0; r.output_buffer_size()];
        let info = r.next_frame(&mut buf).expect("the committed reference decodes");
        assert_eq!((info.width, info.height, info.bit_depth), (W, H, png::BitDepth::Sixteen));
        let rgb = buf[..info.buffer_size()]
            .chunks_exact(2)
            .map(|b| u16::from_be_bytes([b[0], b[1]]) as f32 / 257.0)
            .collect();
        Reference { rgb }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelfCheck {
    /// Mean absolute difference of the 4x4 downsampled pictures, of 255.
    pub diff: f64,
    pub threshold: f64,
    /// What the two halves of the samples say the 64 spp picture is off by.
    pub noise: f64,
    pub ms: f64,
    pub path: Path,
    pub passed: bool,
    /// The share of the 4x4 blocks further off than the threshold.
    pub wrong: f64,
    pub black: bool,
    /// Pixels whose light is not a finite number.
    pub nan: usize,
    /// The mean of the picture and of the reference, of 255.
    pub drawn: f64,
    pub expected: f64,
    /// The first step that went wrong, None when the check passed.
    pub step: Option<&'static str>,
}

impl SelfCheck {
    /// One line on a failed check, for the log.
    pub fn report(&self) -> String {
        format!(
            "{:.1} off where {:.1} is allowed, {:.0} % of the picture is wrong, {}, {} pixels are not a number, mean \
             {:.1} where {:.1} is expected, noise {:.2}, the first wrong step is {}",
            self.diff,
            self.threshold,
            self.wrong * 100.0,
            if self.black { "all black" } else { "not all black" },
            self.nan,
            self.drawn,
            self.expected,
            self.noise,
            self.step.unwrap_or("none"),
        )
    }
}

/// The share of first hits that may differ from the scene's own shapes, at their edges.
const HITS_OFF: f64 = 0.08;

type V = [f32; 3];

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn unit(a: V) -> V {
    let l = dot(a, a).sqrt();
    a.map(|v| v / l)
}

/// The normal and view depth of the golden scene at each pixel center, both zero for the sky.
fn golden_hits() -> Vec<(V, f32)> {
    let c = golden_camera();
    let fwd = unit([0, 1, 2].map(|k| c.target[k] - c.eye[k]));
    let right = unit(cross(fwd, c.up));
    let up = cross(right, fwd);
    let half = (c.fov.to_radians() / 2.0).tan();
    let seen = |x: u32, y: u32| {
        let sy = (1.0 - 2.0 * (y as f32 + 0.5) / H as f32) * half;
        let sx = (2.0 * (x as f32 + 0.5) / W as f32 - 1.0) * half * W as f32 / H as f32;
        let d = unit([0, 1, 2].map(|k| fwd[k] + right[k] * sx + up[k] * sy));
        let from = [c.eye[0], c.eye[1], c.eye[2] - 1.0];
        let b = dot(from, d);
        let disc = b * b - dot(from, from) + 1.0;
        if disc > 0.0 {
            let t = -b - disc.sqrt();
            return ([0, 1, 2].map(|k| from[k] + d[k] * t), t * dot(d, fwd));
        }
        let t = -c.eye[2] / d[2];
        let on_floor = t > 0.0 && (0..2).all(|k| (c.eye[k] + d[k] * t).abs() < FLOOR_SIZE);
        if on_floor {
            ([0.0, 0.0, 1.0], t * dot(d, fwd))
        } else {
            ([0.0; 3], 0.0)
        }
    };
    (0..H).flat_map(|y| (0..W).map(move |x| (x, y))).map(|(x, y)| seen(x, y)).collect()
}

/// The share of the pixels whose first hit, as the guides kept it, is not the scene's.
fn hits_off(guides: &[[f32; 4]]) -> f64 {
    let want = golden_hits();
    if guides.len() != 3 * want.len() {
        return 1.0;
    }
    let off = want.iter().copied().zip(guides.chunks_exact(3)).filter(|((n, depth), g)| {
        let far = [0, 1, 2].map(|k| g[1][k] - n[k]);
        let d = dot(far, far);
        // The guides average jittered samples. Allow for the floor's slope and the faceted sphere.
        let z = g[0][3];
        d.is_nan() || d >= 0.25 * 0.25 || !z.is_finite() || (z - depth).abs() > 0.1 * depth.max(1.0)
    });
    off.count() as f64 / want.len() as f64
}

fn down(rgb: &[f32]) -> Vec<f32> {
    let (bw, bh) = (W as usize / BLOCK, H as usize / BLOCK);
    let mut out = vec![0.0; bw * bh * 3];
    for y in 0..H as usize {
        for x in 0..W as usize {
            for k in 0..3 {
                out[((y / BLOCK) * bw + x / BLOCK) * 3 + k] += rgb[(y * W as usize + x) * 3 + k];
            }
        }
    }
    out.iter().map(|v| v / (BLOCK * BLOCK) as f32).collect()
}

fn mean_abs(a: &[f32], b: &[f32]) -> f64 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs() as f64).sum::<f64>() / a.len() as f64
}

fn tone(hdr: &[[f32; 3]]) -> Vec<f32> {
    hdr.iter().flat_map(|c| display16(*c)).map(|v| v as f32 / 257.0).collect()
}

/// `picture` is the resolved RGBA8 of all samples, `first` and `all` linear means of the first half and of every
/// sample. The second half is what is left of `all`, and the two halves differ by twice the noise of `all`.
fn judge(picture: &[u8], first: &[[f32; 3]], all: &[[f32; 3]], reference: &Reference) -> SelfCheck {
    let second: Vec<[f32; 3]> =
        first.iter().zip(all).map(|(a, m)| [0, 1, 2].map(|k| (2.0 * m[k] - a[k]).max(0.0))).collect();
    let noise = mean_abs(&down(&tone(first)), &down(&tone(&second))) / 2.0;
    let rgb: Vec<f32> = picture.chunks_exact(4).flat_map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    let (drawn, want) = (down(&rgb), down(&reference.rgb));
    let diff = mean_abs(&drawn, &want);
    let threshold = NOISE_FACTOR * noise + FLOOR;
    let passed = diff <= threshold;
    let blocks = drawn.chunks_exact(3).zip(want.chunks_exact(3));
    let wrong = blocks.filter(|(a, b)| mean_abs(a, b) > threshold).count();
    let mean = |v: &[f32]| v.iter().map(|v| *v as f64).sum::<f64>() / v.len() as f64;
    let traced_right = mean_abs(&down(&tone(all)), &want) <= threshold;
    SelfCheck {
        diff,
        threshold,
        noise,
        ms: 0.0,
        path: Path::Software,
        passed,
        wrong: wrong as f64 / (drawn.len() / 3) as f64,
        black: rgb.iter().all(|v| *v == 0.0),
        nan: all.iter().filter(|c| c.iter().any(|v| !v.is_finite())).count(),
        drawn: mean(&drawn),
        expected: mean(&want),
        step: (!passed).then_some(if traced_right { "the tone mapping" } else { "the light" }),
    }
}

impl Tracer {
    pub fn self_check(&self) -> Result<SelfCheck, String> {
        self.self_check_against(&Reference::golden())
    }

    pub fn self_check_against(&self, reference: &Reference) -> Result<SelfCheck, String> {
        let start = Instant::now();
        let opts = TracerOptions { software: self.path() == Path::Software, cpu: self.on_cpu(), ..Default::default() };
        let mut t = Tracer::new(opts).map_err(|e| e.to_string())?;
        t.check_against(reference, start)
    }

    /// The self check traced on this tracer, so a software adapter compiles its kernels once. Its scene is left
    /// empty after, the caller sets everything again.
    pub fn self_check_here(&mut self) -> Result<SelfCheck, String> {
        let r = self.check_against(&Reference::golden(), Instant::now());
        self.set_bodies(Vec::new());
        self.apply();
        r
    }

    fn check_against(&mut self, reference: &Reference, start: Instant) -> Result<SelfCheck, String> {
        let t = self;
        build_golden(t);
        let spp = if t.on_cpu() { CPU_SPP } else { SPP };
        t.set_cap(spp);
        t.render_samples(spp / 2);
        let first = t.read_hdr();
        t.render_samples(spp);
        let all = t.read_hdr();
        let picture = t.resolve();
        let wrong_hits = t.guided() && hits_off(&t.read_aovs()) > HITS_OFF;
        if let Some(f) = t.fault() {
            return Err(format!("the self check tracer failed: {f}"));
        }
        let mut c = judge(&picture, &first, &all, reference);
        c.path = t.path();
        if wrong_hits {
            c.passed = false;
            c.step = Some("the camera rays");
        }
        c.ms = start.elapsed().as_secs_f64() * 1e3;
        Ok(c)
    }
}
