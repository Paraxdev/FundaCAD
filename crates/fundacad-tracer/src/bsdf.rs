//! The Principled lobes trace.wgsl samples, on the CPU so their math can be tested: the dielectric Fresnel, the
//! rough interface's sampled weight and the subsurface random walk's coefficients.

use std::f32::consts::PI;

/// Unpolarised dielectric reflectance for the cosine `ci` on the incident side and `eta` = n incident / n transmitted.
/// 1 past the critical angle.
pub fn fresnel(ci: f32, eta: f32) -> f32 {
    let ci = ci.abs().min(1.0);
    let s2 = eta * eta * (1.0 - ci * ci);
    if s2 >= 1.0 {
        return 1.0;
    }
    let ct = (1.0 - s2).sqrt();
    let rs = (eta * ci - ct) / (eta * ci + ct);
    let rp = (ci - eta * ct) / (ci + eta * ct);
    0.5 * (rs * rs + rp * rp)
}

/// The cosine on the far side of the interface, None under total internal reflection.
pub fn refracted_cos(ci: f32, eta: f32) -> Option<f32> {
    let s2 = eta * eta * (1.0 - ci * ci);
    (s2 < 1.0).then(|| (1.0 - s2).sqrt())
}

/// Smith's masking for GGX at `a` = roughness squared, the weight a visible normal sample carries for the outgoing
/// direction at cosine `c`.
pub fn g1(c: f32, a: f32) -> f32 {
    let c = c.abs();
    let a2 = a * a;
    2.0 * c / (c + (a2 + (1.0 - a2) * c * c).sqrt())
}

/// The colour a path at `hue`, 0 the red end and 1 the blue, carries for white light, mean 1 per channel.
pub fn hue_rgb(hue: f32) -> [f32; 3] {
    let c2 = (PI * hue).cos().powi(2);
    let (r, b) = if hue < 0.5 { (4.0 * c2, 0.0) } else { (0.0, 4.0 * c2) };
    [r, 2.0 - 2.0 * c2, b]
}

/// That path's index of refraction, `ior` in the middle of the range.
pub fn hue_ior(ior: f32, dispersion: f32, hue: f32) -> f32 {
    ior + (2.0 * hue - 1.0) * (ior - 1.0) * 0.025 * dispersion
}

/// Chiang et al. 2016 as Cycles uses it: the single scattering albedo and the extinction per channel that make a
/// random walk come out with surface colour `albedo` and mean free path near `radius`, the path held to `min_path`.
pub fn walk_coefficients(albedo: [f32; 3], radius: [f32; 3], min_path: f32) -> ([f32; 3], [f32; 3]) {
    let mut alpha = [0.0; 3];
    let mut sigma_t = [0.0; 3];
    for i in 0..3 {
        let a = albedo[i].clamp(0.0, 0.999);
        alpha[i] = 1.0 - (a * (-5.09406 + a * (2.61188 - a * 4.31805))).exp();
        let s = 1.9 - a + 3.5 * (a - 0.8) * (a - 0.8);
        sigma_t[i] = 1.0 / (radius[i] * s).max(min_path.max(1e-6));
    }
    (alpha, sigma_t)
}

/// The most steps a subsurface walk takes before its path is shaded as diffuse at the entry.
pub const WALK_STEPS: u32 = 64;
/// The walk's step cap and bounces while the view moves, so a frame of subsurface stays within a frame's time.
pub const MOVING_WALK_STEPS: u32 = 12;
pub const MOVING_BOUNCES: u32 = 3;
/// The shortest mean free path as a share of the scene's diagonal. A path under it is finer than the rays' offsets
/// from a surface and looks diffuse at any zoom that shows the scene.
pub const WALK_MIN_SHARE: f32 = 1e-4;
/// The shortest mean free path in ray offsets at the walk's entry, which starts that far under the surface.
pub const WALK_EPS_PATHS: f32 = 4.0;

/// The walk's step cap and the diagonal of the scene box `bounds`, 0 for none.
pub fn walk_limits(moving: bool, bounds: Option<[[f32; 3]; 2]>) -> (u32, f32) {
    let diag = bounds.map_or(0.0, |[lo, hi]| (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f32>().sqrt());
    (if moving { MOVING_WALK_STEPS } else { WALK_STEPS }, diag)
}

/// The ray offset from a surface at `p`, as trace.wgsl takes it.
pub fn ray_eps(p: [f32; 3]) -> f32 {
    1e-4 * p.iter().fold(1.0f32, |m, x| m.max(x.abs()))
}

/// The shortest mean free path of a walk entering at `p` in a scene of diagonal `diag`.
pub fn walk_min_path(diag: f32, p: [f32; 3]) -> f32 {
    (diag * WALK_MIN_SHARE).max(WALK_EPS_PATHS * ray_eps(p))
}
