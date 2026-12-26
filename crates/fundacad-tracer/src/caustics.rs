//! The progressive caustic photon pass photon.wgsl runs once per sample: its targets, the light and target pairs it
//! picks photons by, and the gather radius, which shrinks with the samples so the average of the passes converges
//! (Knaus and Zwicker 2011, alpha 2/3).

use std::f32::consts::PI;

use crate::lamps::LAMP_VEC4S;

/// Bounding spheres the photons aim at, more solid glass bodies are merged into the last.
pub const MAX_TARGETS: usize = 8;
pub const MAX_PAIRS: usize = 32;
/// Hash grid buckets, a power of two, and the photons each keeps.
pub const BUCKETS: u32 = 1 << 17;
pub const SLOTS: u32 = 8;
/// Bits marking the regions of the grid photons landed near, a power of two.
pub const REGIONS: u32 = 1 << 16;
/// Byte offset of those bits, after the counts and four words per slot.
pub const MAP_AT: u64 = (BUCKETS as u64 + BUCKETS as u64 * SLOTS as u64 * 4) * 4;
pub const MAP_BYTES: u64 = REGIONS as u64 / 8;
pub const GRID_BYTES: u64 = MAP_AT + MAP_BYTES;
/// Photons in reach of a first gather where the light passes the glass unfocused. A cell two radii wide then holds
/// 4 / pi as many, within SLOTS.
const FIRST_GATHER: f32 = 6.0;
/// Vec4s the pass adds to the trace uniform: its parameters, the targets and the pairs.
pub const UNIFORM_VEC4S: usize = 2 + MAX_TARGETS + MAX_PAIRS;

fn lum(c: [f32; 3]) -> f32 {
    crate::lamps::lum(c).max(0.0)
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn len(a: [f32; 3]) -> f32 {
    dot(a, a).sqrt()
}

/// The sphere around a world box.
pub fn sphere_of(lo: [f32; 3], hi: [f32; 3]) -> [f32; 4] {
    let c = [0, 1, 2].map(|k| (lo[k] + hi[k]) * 0.5);
    [c[0], c[1], c[2], len(sub(hi, lo)) * 0.5]
}

/// At most `keep` spheres: the largest stay, the rest share one around them all.
pub fn merge_targets(spheres: &[[f32; 4]], keep: usize) -> Vec<[f32; 4]> {
    let keep = keep.max(1);
    let mut v: Vec<[f32; 4]> =
        spheres.iter().copied().filter(|s| s[3] > 0.0 && s.iter().all(|x| x.is_finite())).collect();
    if v.len() <= keep {
        return v;
    }
    v.sort_by(|a, b| b[3].total_cmp(&a[3]));
    let rest = v.split_off(keep - 1);
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for s in &rest {
        for k in 0..3 {
            lo[k] = lo[k].min(s[k] - s[3]);
            hi[k] = hi[k].max(s[k] + s[3]);
        }
    }
    v.push(sphere_of(lo, hi));
    v
}

/// 1 - cos of the cone a sphere of radius `r` fills `dist` away, as the shader's sphere_omc.
fn sphere_omc(dist: f32, r: f32) -> f32 {
    let x = (r * r / (dist * dist)).clamp(0.0, 1.0);
    x / (1.0 + (1.0 - x).sqrt())
}

/// The luminance flux a light sends into a target sphere, what a pair is picked by, 0 when none of it can arrive.
/// `lamp` is the lamp's packed vec4s, lamps::pack.
pub fn lamp_flux(lamp: &[[f32; 4]], t: [f32; 4]) -> f32 {
    let (a, b, c, d) = (lamp[0], lamp[1], lamp[2], lamp[3]);
    let kind = (a[3] + 0.5) as u32;
    let centre = [t[0], t[1], t[2]];
    let r = t[3];
    let rgb = [c[0], c[1], c[2]];
    if kind == 3 {
        let e = if d[3] > 0.0 { rgb.map(|x| x * 2.0 * PI * d[3]) } else { rgb };
        return lum(e) * PI * r * r;
    }
    let pos = [a[0], a[1], a[2]];
    let axis = [b[0], b[1], b[2]];
    let to = sub(centre, pos);
    let dist = len(to);
    let omega = if dist > r { 2.0 * PI * sphere_omc(dist, r) } else { 4.0 * PI };
    if kind == 2 {
        // Wholly behind the lamp's face, out of its reach. The cosine is a guess, the shader weighs each photon by its
        // own.
        let ahead = dot(to, axis);
        if ahead <= -r {
            return 0.0;
        }
        let area = 4.0 * len([d[0], d[1], d[2]]) * len([lamp[4][0], lamp[4][1], lamp[4][2]]);
        let cos = if dist > 0.0 { (ahead / dist).clamp(0.05, 1.0) } else { 1.0 };
        return lum(rgb) * area * omega * cos;
    }
    if kind == 1 && dist > r {
        // A spot whose cone misses the sphere sends it nothing.
        let off = (dot(to, axis) / dist).clamp(-1.0, 1.0).acos();
        let half = d[3].clamp(-1.0, 1.0).acos();
        if off - (r / dist).clamp(0.0, 1.0).asin() > half {
            return 0.0;
        }
    }
    let br = b[3];
    let i = if br > 0.0 { rgb.map(|x| x * PI * br * br) } else { rgb };
    lum(i) * omega
}

/// Every light with every target and its flux, as running chances: (chance so far, light as bits, target as bits,
/// flux) with lights 0 to 3 the discs, by their irradiance, and 4 on the lamps. The sum of the fluxes goes beside them.
pub fn pairs(discs: &[[f32; 3]], lamps: &[[f32; 4]], targets: &[[f32; 4]]) -> (Vec<[f32; 4]>, f32) {
    let mut v = vec![];
    for t in targets.iter().enumerate() {
        for (k, e) in discs.iter().enumerate() {
            v.push((k as u32, t.0 as u32, lum(*e) * PI * t.1[3] * t.1[3]));
        }
        for (k, l) in lamps.chunks_exact(LAMP_VEC4S).enumerate() {
            v.push((4 + k as u32, t.0 as u32, lamp_flux(l, *t.1)));
        }
    }
    v.retain(|p| p.2 > 0.0 && p.2.is_finite());
    v.truncate(MAX_PAIRS);
    let total: f32 = v.iter().map(|p| p.2).sum();
    let mut run = 0.0;
    let out = v
        .iter()
        .map(|p| {
            run += p.2 / total;
            [run, f32::from_bits(p.0), f32::from_bits(p.1), p.2]
        })
        .collect();
    (out, total)
}

/// The targets, merged so every light pairs with each within MAX_PAIRS.
pub fn fit_targets(spheres: &[[f32; 4]], lights: usize) -> Vec<[f32; 4]> {
    merge_targets(spheres, (MAX_PAIRS / lights.max(1)).clamp(1, MAX_TARGETS))
}

/// The first pass's gather radius: FIRST_GATHER photons in reach where the light passes the targets unfocused.
pub fn first_radius(targets: &[[f32; 4]], photons: u32) -> f32 {
    let area: f32 = targets.iter().map(|t| PI * t[3] * t[3]).sum();
    let largest = targets.iter().map(|t| t[3]).fold(0.0f32, f32::max);
    (area * FIRST_GATHER / (PI * photons.max(1) as f32)).sqrt().min(0.25 * largest)
}

/// The radius of pass `sample`: r² shrinks by (i + alpha) / (i + 1) per pass, about (i + 1)^(alpha - 1).
pub fn radius(first: f32, sample: u32) -> f32 {
    first * (sample as f32 + 1.0).powf(-1.0 / 6.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_merged_targets_keep_the_largest_and_hold_the_rest() {
        let s = [[0.0, 0.0, 0.0, 5.0], [10.0, 0.0, 0.0, 1.0], [-10.0, 0.0, 0.0, 2.0], [0.0, 20.0, 0.0, 3.0]];
        let m = merge_targets(&s, 2);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0], s[0]);
        for t in &s[1..] {
            let d = len(sub([t[0], t[1], t[2]], [m[1][0], m[1][1], m[1][2]]));
            assert!(d + t[3] <= m[1][3] + 1e-3, "{t:?} sticks out of {:?}", m[1]);
        }
        assert_eq!(merge_targets(&s[..1], 8), vec![s[0]]);
    }

    #[test]
    fn pairs_run_to_one_and_skip_lights_that_cannot_reach() {
        let t = [[0.0, 0.0, 0.0, 10.0]];
        let sun = [2.0; 3];
        // A spot at 100 up aimed away, and one aimed down at the target.
        let lamps = crate::lamps::pack(
            &[
                crate::lamps::Lamp {
                    kind: crate::lamps::LampKind::Spot,
                    position: [0.0, 0.0, 100.0],
                    direction: [0.0, 0.0, 1.0],
                    spot_angle: 30.0,
                    ..Default::default()
                },
                crate::lamps::Lamp {
                    kind: crate::lamps::LampKind::Spot,
                    position: [0.0, 0.0, 100.0],
                    direction: [0.0, 0.0, -1.0],
                    spot_angle: 30.0,
                    ..Default::default()
                },
            ],
            [0.0; 3],
        );
        let (p, total) = pairs(&[sun], &lamps[..2 * LAMP_VEC4S], &t);
        assert_eq!(p.len(), 2);
        assert_eq!((p[0][1].to_bits(), p[1][1].to_bits()), (0, 5));
        assert!((p[1][0] - 1.0).abs() < 1e-6);
        assert!((p[0][3] - 2.0 * PI * 100.0).abs() < 1e-2);
        assert!((total - p[0][3] - p[1][3]).abs() < 1e-2);
    }

    #[test]
    fn the_radius_shrinks_slowly_enough_to_converge() {
        let r0 = first_radius(&[[0.0, 0.0, 0.0, 40.0]], 1 << 18);
        assert!(r0 > 0.0 && r0 < 10.0, "{r0}");
        // r² (i + 1) grows without bound, so the photons in reach keep growing while the radius goes to 0.
        let (a, b) = (radius(r0, 99), radius(r0, 9999));
        assert!(b < a && b * b * 10000.0 > a * a * 100.0);
    }

    #[test]
    fn the_grid_constants_fit_the_shader() {
        assert!(BUCKETS.is_power_of_two());
        assert_eq!(GRID_BYTES % 16, 0);
    }
}
