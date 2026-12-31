//! lobes.wgsl on the CPU, so its math can be tested and the app can show what a setting does.

use std::f32::consts::PI;

pub const COAT_IOR: f32 = 1.5;
pub const SHEEN_ROUGHNESS: f32 = 0.8;

pub fn sheen_exp(rough: f32) -> f32 {
    let r = rough.clamp(0.3, 1.0);
    1.0 / (r * r)
}

pub fn sheen_albedo(c: f32, rough: f32) -> f32 {
    let x = c.clamp(0.0, 1.0).sqrt();
    let y = 1.0 / rough.clamp(0.3, 1.0);
    let a =
        [[-0.9133, 0.5214, -0.0408], [-0.4762, -0.4803, 0.0916], [-0.4871, 1.246, -0.4926], [1.4429, -2.8035, 0.5145]]
            .map(|k: [f32; 3]| k[0] + y * (k[1] + y * k[2]));
    (a[0] + x * (a[1] + x * (a[2] + x * a[3]))).exp()
}

pub fn sheen_lobe(s2: f32, nl: f32, nv: f32, e: f32) -> f32 {
    (2.0 + e) * s2.max(1e-12).powf(0.5 * e) / (8.0 * PI * (nl + nv - nl * nv).max(1e-4))
}

/// The highlight's roughness along and across the stretch.
pub fn stretch_ab(a: f32, amount: f32) -> [f32; 2] {
    let k = (1.0 - 0.9 * amount.clamp(0.0, 1.0)).sqrt();
    [(a / k).min(1.0), (a * k).max(1e-4)]
}

pub fn coat_f0(ior: f32) -> f32 {
    ((ior - 1.0) / (ior + 1.0)).powi(2)
}

pub fn chalk_out(c: f32, r: f32) -> f32 {
    let m = 1.0 - c;
    let g = m * (0.057_108_53 + m * (0.491_881_87 + m * (-0.332_181_45 + m * 0.071_443)));
    (1.0 + r * g) / (1.0 + 0.287_793_4 * r)
}

pub fn chalk(color: f32, r: f32, nl: f32, nv: f32, lv: f32) -> f32 {
    let s = lv - nl * nv;
    let t = if s > 0.0 { nl.max(nv) } else { 1.0 };
    let once = (1.0 + r * s / t.max(1e-4)) / (1.0 + 0.287_793_4 * r);
    let mean = (1.0 + 0.072_488_21 * r) / (1.0 + 0.287_793_4 * r);
    let lost = (1.0 - chalk_out(nv, r)).max(0.0) * (1.0 - chalk_out(nl, r)).max(0.0) / (1.0 - mean).max(1e-6);
    once + lost * color * mean / (1.0 - color * (1.0 - mean))
}
