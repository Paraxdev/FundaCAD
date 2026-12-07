//! Scene lights as Blender has them: point, spot, area and sun, packed into the trace uniform. Power is in watts
//! (W/m² for a sun) and scene units are millimetres, so a lamp's intensity is scaled to give irradiance per mm².
//! The sampling math the shader runs is mirrored here for the tests.

use std::f32::consts::PI;

pub const MAX_LAMPS: usize = 16;
/// Metres in a scene unit.
pub const UNIT_M: f32 = 0.001;
/// Vec4s a packed lamp takes in the uniform.
pub const LAMP_VEC4S: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LampKind {
    #[default]
    Point,
    Spot,
    Area,
    Sun,
}

impl LampKind {
    fn code(self) -> f32 {
        match self {
            LampKind::Point => 0.0,
            LampKind::Spot => 1.0,
            LampKind::Area => 2.0,
            LampKind::Sun => 3.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Lamp {
    pub kind: LampKind,
    pub position: [f32; 3],
    /// The way it shines, for a spot, an area and a sun.
    pub direction: [f32; 3],
    /// An area light's width axis.
    pub tangent: [f32; 3],
    /// Linear.
    pub color: [f32; 3],
    /// Watts, a sun's strength in W/m².
    pub power: f32,
    /// A point or spot light's radius in scene units.
    pub radius: f32,
    /// A spot's full cone in degrees.
    pub spot_angle: f32,
    pub spot_blend: f32,
    /// An area light's width and height in scene units.
    pub size: [f32; 2],
    /// A sun's angular diameter in degrees.
    pub angle: f32,
}

impl Default for Lamp {
    fn default() -> Self {
        Self {
            kind: LampKind::Point,
            position: [0.0; 3],
            direction: [0.0, 0.0, -1.0],
            tangent: [1.0, 0.0, 0.0],
            color: [1.0; 3],
            power: 1000.0,
            radius: 0.0,
            spot_angle: 45.0,
            spot_blend: 0.15,
            size: [100.0, 100.0],
            angle: 0.5,
        }
    }
}

static WARNED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Up to MAX_LAMPS lamps, held inline so a Look stays Copy.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lamps {
    len: usize,
    list: [Lamp; MAX_LAMPS],
}

impl Lamps {
    pub fn new(lamps: &[Lamp]) -> Lamps {
        let mut out = Lamps::default();
        let lit = lamps.iter().filter(|l| l.power > 0.0 && lum(l.color) > 0.0);
        let mut dropped = 0;
        for l in lit {
            if out.len == MAX_LAMPS {
                dropped += 1;
                continue;
            }
            out.list[out.len] = *l;
            out.len += 1;
        }
        if dropped > 0 && !WARNED.swap(true, std::sync::atomic::Ordering::Relaxed) {
            log::warn!("the tracer takes {MAX_LAMPS} lights, {dropped} more are left out of the render");
        }
        out
    }

    pub fn as_slice(&self) -> &[Lamp] {
        &self.list[..self.len]
    }
}

impl<'de> serde::Deserialize<'de> for Lamps {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Lamps::new(&Vec::<Lamp>::deserialize(d)?))
    }
}

pub fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn norm(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 0.0 {
        v.map(|x| x / l)
    } else {
        [0.0, 0.0, -1.0]
    }
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A point or spot light's intensity in W/sr, scaled so intensity over distance² in scene units is irradiance.
pub fn point_intensity(power: f32) -> f32 {
    power / (4.0 * PI) / (UNIT_M * UNIT_M)
}

/// A one sided area light's radiance for its power over `w` by `h` scene units.
pub fn area_radiance(power: f32, w: f32, h: f32) -> f32 {
    power / (PI * (w * h).max(1e-12) * UNIT_M * UNIT_M)
}

/// 1 - cos of a sun's angular radius, from its angular diameter in degrees.
pub fn sun_cone(angle: f32) -> f32 {
    let r = (angle.clamp(0.0, 180.0) as f64 * 0.5).to_radians();
    (2.0 * (r / 2.0).sin().powi(2)) as f32
}

/// The radiance of a sun of irradiance `strength` spread over its disc, the irradiance itself for a delta sun.
pub fn sun_radiance(strength: f32, one_minus_cos: f32) -> f32 {
    if one_minus_cos > 0.0 {
        strength / (2.0 * PI * one_minus_cos)
    } else {
        strength
    }
}

/// Blender's spotmask: 1 inside the cone, fading over `smooth` in cosine at its edge.
pub fn spot_mask(cos_a: f32, cos_half: f32, smooth: f32) -> f32 {
    if smooth <= 0.0 {
        return if cos_a >= cos_half { 1.0 } else { 0.0 };
    }
    let t = ((cos_a - cos_half) / smooth).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The cosine of the cone a sphere of radius `r` fills `dist` away, None from inside it.
pub fn sphere_cos_max(dist: f32, r: f32) -> Option<f32> {
    (dist > r).then(|| (1.0 - (r * r) / (dist * dist)).max(0.0).sqrt())
}

/// The solid angle pdf of a point picked uniformly on an area `area` that is `dist` away at cosine `cos_l` to it.
pub fn area_pdf(dist: f32, cos_l: f32, area: f32) -> f32 {
    dist * dist / (area * cos_l).max(1e-20)
}

/// An area light's width and height axes, unit and square to `dir`: the tangent's part square to it, or any such axis
/// when the tangent is zero, not finite or along `dir`.
pub(crate) fn area_axes(dir: [f32; 3], tangent: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let dir = norm(dir);
    let along = dot(tangent, dir);
    let mut t = [tangent[0] - dir[0] * along, tangent[1] - dir[1] * along, tangent[2] - dir[2] * along];
    let len2 = dot(t, t);
    if !(len2.is_finite() && len2 > 1e-8 * dot(tangent, tangent).max(1e-30)) {
        let up = if dir[2].abs() < 0.99 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
        t = cross(up, dir);
    }
    let t = norm(t);
    (t, norm(cross(dir, t)))
}

/// What the shader's ground and light picks weigh a lamp by: its rough irradiance at `at`.
pub fn importance(l: &Lamp, at: [f32; 3]) -> f32 {
    let c = lum(l.color);
    let d = [l.position[0] - at[0], l.position[1] - at[1], l.position[2] - at[2]];
    let d2 = dot(d, d).max(1e-6);
    match l.kind {
        LampKind::Point | LampKind::Spot => c * point_intensity(l.power) / d2,
        LampKind::Area => c * l.power / (PI * d2 * UNIT_M * UNIT_M),
        LampKind::Sun => c * l.power,
    }
}

/// The lamps' vec4s as `U.lamps` takes them, and each one's chance a light sample picks it, half evenly and half
/// by its irradiance at `centre`.
pub fn pack(lamps: &[Lamp], centre: [f32; 3]) -> Vec<[f32; 4]> {
    let weights: Vec<f32> = lamps.iter().map(|l| importance(l, centre)).collect();
    let total: f32 = weights.iter().sum();
    let n = lamps.len().max(1) as f32;
    let mut out = Vec::with_capacity(MAX_LAMPS * LAMP_VEC4S);
    for (l, w) in lamps.iter().zip(&weights) {
        let chance = if total > 0.0 { 0.5 / n + 0.5 * w / total } else { 1.0 / n };
        let dir = norm(l.direction);
        let rgb = |k: f32| [l.color[0] * k, l.color[1] * k, l.color[2] * k];
        let (emit, u, v, cone, smooth) = match l.kind {
            LampKind::Point | LampKind::Spot => {
                let i = point_intensity(l.power);
                let r = l.radius.max(0.0);
                let k = if r > 0.0 { i / (PI * r * r) } else { i };
                let (cos_half, smooth) = if l.kind == LampKind::Spot {
                    let c = (l.spot_angle.clamp(1.0, 180.0) * 0.5).to_radians().cos();
                    (c, (1.0 - c) * l.spot_blend.clamp(0.0, 1.0))
                } else {
                    (-2.0, 0.0)
                };
                (rgb(k), [0.0; 3], [0.0; 3], cos_half, smooth)
            }
            LampKind::Area => {
                let (t, b) = area_axes(dir, l.tangent);
                let (w, h) = (l.size[0].max(1e-3), l.size[1].max(1e-3));
                let u = t.map(|x| x * w * 0.5);
                let v = b.map(|x| x * h * 0.5);
                (rgb(area_radiance(l.power, w, h)), u, v, 0.0, 0.0)
            }
            LampKind::Sun => {
                let omc = sun_cone(l.angle);
                (rgb(sun_radiance(l.power, omc)), [0.0; 3], [0.0; 3], omc, 0.0)
            }
        };
        // A sun's direction is stored towards it, the way the shader samples it.
        let axis = if l.kind == LampKind::Sun { dir.map(|x| -x) } else { dir };
        out.push([l.position[0], l.position[1], l.position[2], l.kind.code()]);
        out.push([axis[0], axis[1], axis[2], l.radius.max(0.0)]);
        out.push([emit[0], emit[1], emit[2], chance]);
        out.push([u[0], u[1], u[2], cone]);
        out.push([v[0], v[1], v[2], smooth]);
    }
    out.resize(MAX_LAMPS * LAMP_VEC4S, [0.0; 4]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn f(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((self.0 >> 40) as f32) / (1u64 << 24) as f32
        }
    }

    #[test]
    fn a_point_light_gives_blenders_irradiance_in_millimetres() {
        // 1000 W at 1 m: 1000 / (4 pi) W/sr over 1 m².
        let e = point_intensity(1000.0) / (1000.0f32 * 1000.0);
        assert!((e - 1000.0 / (4.0 * PI)).abs() < 1e-2, "{e}");
    }

    #[test]
    fn a_sphere_light_sampled_by_its_cone_gives_intensity_over_distance_squared() {
        let (r, dist, power) = (50.0f32, 400.0f32, 100.0f32);
        let radiance = point_intensity(power) / (PI * r * r);
        let cos_max = sphere_cos_max(dist, r).unwrap();
        let pdf = 1.0 / (2.0 * PI * (1.0 - cos_max));
        let mut rng = Rng(7);
        let n = 200_000;
        let mut sum = 0.0f64;
        for _ in 0..n {
            // A receiver facing the light: radiance times the cosine over the cone's pdf.
            let c = 1.0 - rng.f() * (1.0 - cos_max);
            sum += (radiance * c / pdf) as f64;
        }
        let e = (sum / n as f64) as f32;
        let want = point_intensity(power) / (dist * dist);
        assert!((e / want - 1.0).abs() < 0.01, "{e} {want}");
    }

    #[test]
    fn an_area_light_sampled_by_area_gives_power_over_pi_distance_squared_far_away() {
        let (w, h, dist, power) = (20.0f32, 10.0f32, 2000.0f32, 50.0f32);
        let l = area_radiance(power, w, h);
        let mut rng = Rng(3);
        let n = 100_000;
        let mut sum = 0.0f64;
        for _ in 0..n {
            let q = [(rng.f() - 0.5) * w, (rng.f() - 0.5) * h, dist];
            let t = dot(q, q).sqrt();
            let cos = dist / t;
            sum += (l * cos / area_pdf(t, cos, w * h) * cos) as f64;
        }
        let e = (sum / n as f64) as f32;
        let want = power / (PI * dist * dist * UNIT_M * UNIT_M);
        assert!((e / want - 1.0).abs() < 0.01, "{e} {want}");
    }

    #[test]
    fn a_sun_disc_integrates_back_to_its_strength() {
        let omc = sun_cone(10.0);
        let solid = 2.0 * PI * omc;
        assert!((sun_radiance(3.0, omc) * solid - 3.0).abs() < 1e-4);
        assert_eq!(sun_radiance(3.0, 0.0), 3.0);
    }

    #[test]
    fn the_spot_mask_is_full_inside_none_outside_and_smooth_between() {
        let c = 30f32.to_radians().cos();
        let s = (1.0 - c) * 0.2;
        assert_eq!(spot_mask(1.0, c, s), 1.0);
        assert_eq!(spot_mask(c - 0.01, c, s), 0.0);
        let mid = spot_mask(c + s * 0.5, c, s);
        assert!((mid - 0.5).abs() < 1e-4);
        assert_eq!(spot_mask(c + 1e-4, c, 0.0), 1.0);
    }

    #[test]
    fn pack_chances_sum_to_one_and_dark_lamps_are_left_out() {
        let a = Lamp { position: [0.0, 0.0, 100.0], ..Default::default() };
        let b = Lamp { kind: LampKind::Sun, power: 3.0, ..Default::default() };
        let dark = Lamp { power: 0.0, ..Default::default() };
        let lamps = Lamps::new(&[a, dark, b]);
        assert_eq!(lamps.as_slice().len(), 2);
        let p = pack(lamps.as_slice(), [0.0; 3]);
        assert_eq!(p.len(), MAX_LAMPS * LAMP_VEC4S);
        let sum: f32 = (0..2).map(|k| p[k * LAMP_VEC4S + 2][3]).sum();
        assert!((sum - 1.0).abs() < 1e-5);
        // The sun points down, so it is stored towards the sky.
        assert_eq!(p[LAMP_VEC4S + 1][2], 1.0);
    }

    #[test]
    fn an_area_lights_axes_are_square_to_its_direction() {
        let l =
            Lamp { kind: LampKind::Area, direction: [0.0, 0.0, -1.0], tangent: [1.0, 0.2, 0.0], ..Default::default() };
        let p = pack(&[l], [0.0; 3]);
        let u = [p[3][0], p[3][1], p[3][2]];
        let v = [p[4][0], p[4][1], p[4][2]];
        assert!(dot(u, [0.0, 0.0, -1.0]).abs() < 1e-4 && dot(u, v).abs() < 1e-2);
        assert!((dot(u, u).sqrt() - 50.0).abs() < 1e-3);
    }

    #[test]
    fn an_area_light_with_its_tangent_along_its_direction_still_gets_square_axes() {
        let down = [0.0, 0.0, -1.0];
        for tangent in [down, [0.0, 0.0, 3.0], [0.0; 3], [f32::NAN, 0.0, 0.0], [1e-9, 0.0, 1.0]] {
            let l = Lamp { kind: LampKind::Area, direction: down, tangent, ..Default::default() };
            let p = pack(&[l], [0.0; 3]);
            let u = [p[3][0], p[3][1], p[3][2]];
            let v = [p[4][0], p[4][1], p[4][2]];
            assert!(u.iter().chain(&v).all(|x| x.is_finite()), "{tangent:?}");
            assert!((dot(u, u).sqrt() - 50.0).abs() < 1e-3 && (dot(v, v).sqrt() - 50.0).abs() < 1e-3, "{tangent:?}");
            assert!(dot(u, down).abs() < 1e-4 && dot(v, down).abs() < 1e-4 && dot(u, v).abs() < 1e-2, "{tangent:?}");
        }
    }
}
