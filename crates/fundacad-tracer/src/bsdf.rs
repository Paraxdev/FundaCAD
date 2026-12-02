//! The Principled lobes trace.wgsl samples, on the CPU so their math can be tested: the dielectric Fresnel, the
//! rough interface's sampled weight and the subsurface random walk's coefficients.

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

/// Chiang et al. 2016 as Cycles uses it: the single scattering albedo and the extinction per channel that make a
/// random walk come out with surface colour `albedo` and mean free path near `radius`.
pub fn walk_coefficients(albedo: [f32; 3], radius: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let mut alpha = [0.0; 3];
    let mut sigma_t = [0.0; 3];
    for i in 0..3 {
        let a = albedo[i].clamp(0.0, 0.999);
        alpha[i] = 1.0 - (a * (-5.09406 + a * (2.61188 - a * 4.31805))).exp();
        let s = 1.9 - a + 3.5 * (a - 0.8) * (a - 0.8);
        sigma_t[i] = 1.0 / (radius[i] * s).max(1e-6);
    }
    (alpha, sigma_t)
}
