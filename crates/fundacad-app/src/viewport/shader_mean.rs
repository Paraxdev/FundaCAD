//! What a graph program gives on average, for the places that need one number for a whole face: the light an emitter
//! casts, and whether a body has glass in it at all.

use fundacad_tracer::GRAPH_PARAM_OP;

#[cfg(test)]
#[path = "shader_mean_tests.rs"]
mod tests;

use super::shader_program::{tools, REGS};

/// The slots of graph.wgsl's g_drive the host reads too.
pub const TRANSMISSION: u32 = 0;
pub const TINT: u32 = 3;
pub const TINT_DEPTH: u32 = 4;
pub const SUBSURFACE: u32 = 5;
pub const EMISSION: u32 = 7;
pub const COAT: u32 = 8;
/// The emission as a color, in the slot past the inputs' own.
pub const GLOW: u32 = 9;
pub const SHEEN: u32 = fundacad_tracer::material::LOBE_SLOT;
pub const ANISOTROPY: u32 = SHEEN + 1;
pub const CHALK: u32 = SHEEN + 3;
/// The coat's roughness, then its color, normal and height.
pub const COAT_ROUGH: u32 = CHALK + 1;
const SLOTS: usize = COAT_ROUGH as usize + 4;

/// The inputs a program drives, a bit for each slot, and the mean of each one's three channels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Driven {
    slots: u32,
    means: [[f32; 3]; SLOTS],
}

impl Driven {
    pub fn is_empty(&self) -> bool {
        self.slots == 0
    }

    pub fn mean(&self, slot: u32) -> Option<[f32; 3]> {
        (self.slots & (1 << slot) != 0).then(|| self.means[slot as usize])
    }
}

/// The value of a step whose operands are known, None for one that depends on the place.
pub fn fold(code: f32, a: [f32; 4], b: [f32; 4], k: [f32; 4]) -> Option<[f32; 4]> {
    let each = |f: fn(f32, f32) -> f32| std::array::from_fn(|i| f(a[i], b[i]));
    Some(match code as u32 {
        10 => match k[0] as u32 {
            1 => each(|a, b| a - b),
            2 => each(|a, b| a * b),
            3 => each(f32::min),
            4 => each(f32::max),
            5 => each(|a, b| {
                let x = a.max(0.0);
                if x <= 0.0 && b > 0.0 {
                    0.0
                } else {
                    x.max(1e-12).powf(b)
                }
            }),
            _ => each(|a, b| a + b),
        }
        .map(|x| x.clamp(-1e18, 1e18)),
        11 => [0.2126 * a[0] + 0.7152 * a[1] + 0.0722 * a[2]; 4],
        33 => return super::shader_program::vectors::fold_vector(k[1], a, b),
        15 => [(0..4).map(|i| a[i] * k[i]).sum(); 4],
        _ => return None,
    })
}

/// A color ramp of `stops` at `t`, held past either end.
pub fn ramp_at(stops: &[(f32, [f32; 4])], t: f32) -> [f32; 4] {
    let mut c = stops.first().map_or([0.0, 0.0, 0.0, 1.0], |s| s.1);
    for w in stops.windows(2) {
        c = segment(c, w[0].0, w[1].1, w[1].0, t);
    }
    c
}

fn segment(from: [f32; 4], at: f32, to: [f32; 4], end: f32, t: f32) -> [f32; 4] {
    let f = ((t - at) / (end - at).max(1e-5)).clamp(0.0, 1.0);
    std::array::from_fn(|i| from[i] + (to[i] - from[i]) * f)
}

const SAMPLES: usize = 64;
/// The least a mean counts for beside the brightest sample, so no light table entry is far too dim for what it finds.
const LEAST: f32 = 0.1;

/// Runs `program` with every pattern an even spread from 0 to 1. Noise crowds the middle and a picture is what it is,
/// so this is an estimate, which the tracer's light samples weigh out.
pub fn driven(program: &[[f32; 4]]) -> Driven {
    let mut out = Driven::default();
    let ops = program.first().map_or(0, |h| h[0] as usize);
    let rows = program.get(1..1 + 2 * ops).unwrap_or(&[]);
    if !rows.chunks_exact(2).any(|r| r[0][0] == GRAPH_PARAM_OP) {
        return out;
    }
    let mut most = [[0.0f32; 3]; SLOTS];
    for s in 0..SAMPLES {
        let mut regs = [[0.0f32; 4]; REGS];
        for (i, r) in rows.chunks_exact(2).enumerate() {
            let ([code, dst, a, b], k) = (r[0], r[1]);
            let reg = |f: f32| regs[(f.max(0.0) as usize).min(REGS - 1)];
            let x = match code as u32 {
                1 => k,
                8 => segment(reg(a), 0.0, reg(b), 1.0, reg(k[0])[0]),
                9 => segment(reg(dst), b, [k[0], k[1], k[2], 1.0], k[3], reg(a)[0]),
                35 if (reg(k[0])[0] + 0.5).floor() >= k[1] => reg(b),
                35 => reg(a),
                // How wide a sample is, which a mean has no use for.
                83 => [0.0; 4],
                36 => [reg(a)[0], reg(b)[0], reg(k[0])[0], 1.0],
                50..=52 | 54 | 55 => tools::eval(code, reg(a), reg(b), reg(k[0])[0], k),
                53 => tools::curve_step(reg(dst), reg(a), b, k),
                25 => {
                    let i = (k[0] as usize).min(SLOTS - 1);
                    out.slots |= 1 << i;
                    for (c, most) in most[i].iter_mut().enumerate() {
                        let v = reg(a)[c].clamp(k[1], k[2]) * k[3];
                        out.means[i][c] += v / SAMPLES as f32;
                        *most = most.max(v);
                    }
                    continue;
                }
                op => fold(op as f32, reg(a), reg(b), k).unwrap_or_else(|| {
                    let u = ((s as f32 + 0.5) / SAMPLES as f32 + (i as f32 * 0.754_877_7)).fract();
                    // The second factor keeps two patterns of one program from rising together.
                    [((s * (2 * i + 1)) as f32 * 0.618_034 + u).fract(); 4]
                }),
            };
            regs[(dst.max(0.0) as usize).min(REGS - 1)] = x;
        }
    }
    for (mean, most) in out.means.iter_mut().zip(most) {
        for c in 0..3 {
            mean[c] = mean[c].max(LEAST * most[c]);
        }
    }
    out
}
