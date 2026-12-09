//! Shadow maps for the scene's lamps in the Realtime view. The strongest few lamps get depth maps from where they
//! stand, an orthographic one for a sun, and studio.wgsl lamp_lit softens each edge by the lamp's size as the
//! tracer's lamps.rs sizes it: a point or spot's radius, an area's extent, a sun's angular diameter.

#[cfg(test)]
#[path = "lamp_shadows_tests.rs"]
mod tests;

use glam::{Mat4, Vec3};

use super::lights::{Kind, Light};
use super::look;
use super::studio_lamps;
use super::studio_look::{self, Floor};

/// The most lamps that cast shadows, the strongest on the model; the rest light without.
pub const MAX_SHADOWED: usize = 4;
/// The map layers there is room for, so at most two lamps take six faces.
pub const LAYERS: usize = 12;
pub const MAP: u32 = 1024;
/// A lamp whose casters fit in a cone this wide takes one map, a wider one takes six.
const MAX_HALF: f32 = 60.0 * std::f32::consts::PI / 180.0;
/// The six faces reach a little past 90 degrees, so soft taps near a face's edge still land on it.
pub const CUBE_TAN: f32 = 1.1;

/// FUNDACAD_REALTIME_LAMP_SHADOWS=0 turns them off, for measuring.
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FUNDACAD_REALTIME_LAMP_SHADOWS").map_or(true, |v| v != "0"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Projection {
    Perspective { near: f32, far: f32, tan_half: f32 },
    Ortho { side: f32, depth: f32 },
}

/// A lamp that casts, and the layers it draws into.
#[derive(Clone, Debug, PartialEq)]
pub struct Shadowed {
    /// Its place among the lamps [`studio_lamps::pack`] takes.
    pub lamp: usize,
    pub first: usize,
    /// One view, or six in the order +x, -x, +y, -y, +z, -z.
    pub views: Vec<Mat4>,
    pub projection: Projection,
    /// The radius in mm the penumbra grows from, or the tangent of a sun's angular radius.
    pub size: f32,
}

/// What lamp `l` gives the model's middle `at`, a rough irradiance to rank the lamps by; 0 for one that misses
/// the sphere of `radius` round it.
pub fn weight(l: &Light, at: Vec3, radius: f32) -> f32 {
    let [r, g, b, _] = look::linear(l.color, 1.0);
    let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let to = at - pos(l);
    let d = to.length().max(1e-3);
    let aim = dir(l);
    let reach = (radius / d).min(1.0).asin();
    let off = aim.dot(to / d).clamp(-1.0, 1.0).acos();
    let power = l.power.max(0.0) as f32;
    let d_m = d * 0.001;
    let w = match l.kind {
        Kind::Point => power / (4.0 * std::f32::consts::PI) / (d_m * d_m),
        Kind::Spot if off - reach > (l.spot_angle as f32).to_radians() * 0.5 => 0.0,
        Kind::Spot => power / (4.0 * std::f32::consts::PI) / (d_m * d_m),
        Kind::Area if off - reach >= std::f32::consts::FRAC_PI_2 => 0.0,
        Kind::Area => power / std::f32::consts::PI / (d_m * d_m),
        Kind::Sun => power,
    };
    (lum * w).max(0.0)
}

fn pos(l: &Light) -> Vec3 {
    Vec3::from(l.position.map(|x| x as f32))
}

fn dir(l: &Light) -> Vec3 {
    Vec3::from(l.direction.map(|x| x as f32)).try_normalize().unwrap_or(Vec3::NEG_Z)
}

/// How wide the light that casts is, as [`Shadowed::size`] holds it.
pub fn size(l: &Light) -> f32 {
    match l.kind {
        Kind::Point | Kind::Spot => l.radius.max(0.0) as f32,
        Kind::Area => ((l.size[0] * l.size[1]).max(0.0) / std::f64::consts::PI).sqrt() as f32,
        Kind::Sun => (l.angle.clamp(0.0, 179.0).to_radians() * 0.5).tan() as f32,
    }
}

fn up_for(axis: Vec3) -> Vec3 {
    if axis.z.abs() > 0.99 {
        Vec3::Y
    } else {
        Vec3::Z
    }
}

pub const CUBE_AXES: [Vec3; 6] = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];

/// The views of a lamp at `at` that cover `points`: one aimed at them, or down a spot's cone, when either fits in
/// [`MAX_HALF`], else the six faces round it.
pub fn perspective_fit(at: Vec3, points: &[Vec3], centre: Vec3, spot: Option<(Vec3, f32)>) -> (Vec<Mat4>, Projection) {
    let radius = points.iter().map(|p| p.distance(centre)).fold(1e-3, f32::max);
    let to = centre - at;
    let d = to.length();
    let small = radius * 1e-3;
    let far = d + radius * 1.02;
    let mut best: Option<(Vec3, f32)> = None;
    if d > radius * 1.01 {
        best = Some((to / d, (radius / d).asin()));
    }
    if let Some((aim, half)) = spot {
        if best.is_none_or(|(_, h)| half < h) {
            best = Some((aim, half));
        }
    }
    match best.filter(|(_, half)| *half <= MAX_HALF) {
        Some((axis, half)) => {
            let near = points.iter().map(|p| (*p - at).dot(axis)).fold(f32::INFINITY, f32::min);
            let near = (near * 0.98).max(small);
            let far = points.iter().map(|p| (*p - at).dot(axis)).fold(near * 1.01, f32::max) * 1.02;
            let tan_half = (half * 1.02).tan();
            let view = Mat4::look_at_rh(at, at + axis, up_for(axis));
            let projection = Mat4::perspective_rh(2.0 * tan_half.atan(), 1.0, near, far);
            (vec![projection * view], Projection::Perspective { near, far, tan_half })
        }
        None => {
            let near = small;
            let projection = Mat4::perspective_rh(2.0 * CUBE_TAN.atan(), 1.0, near, far);
            let views = CUBE_AXES.iter().map(|a| projection * Mat4::look_at_rh(at, at + *a, up_for(*a))).collect();
            (views, Projection::Perspective { near, far, tan_half: CUBE_TAN })
        }
    }
}

/// Which of the packed lamps cast and their maps, for the model box and, with `floor`, the catcher under it.
pub fn plan(lights: &[Light], bounds: Option<(Vec3, Vec3)>, floor: bool) -> Vec<Shadowed> {
    let Some((lo, hi)) = bounds.filter(|(lo, hi)| lo.is_finite() && hi.is_finite() && lo.cmple(*hi).all()) else {
        return Vec::new();
    };
    let f: Option<Floor> = if floor { studio_look::floor_of(lo, hi) } else { None };
    let points = studio_look::fit_points(lo, hi, f);
    let centre = (lo + hi) * 0.5;
    let radius = points.iter().map(|p| p.distance(centre)).fold(1e-3, f32::max);
    let used = studio_lamps::packed(lights);
    let mut ranked: Vec<(usize, f32)> = used
        .iter()
        .enumerate()
        .map(|(i, l)| (i, weight(l, centre, radius)))
        .filter(|(_, w)| *w > 0.0 && w.is_finite())
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut out = Vec::new();
    let mut first = 0;
    for (i, _) in ranked.into_iter().take(MAX_SHADOWED) {
        let l = used[i];
        let (views, projection) = match l.kind {
            Kind::Sun => {
                let (m, side, depth) = studio_look::ortho_fit(lo, hi, f, -dir(l));
                (vec![m], Projection::Ortho { side, depth })
            }
            Kind::Spot => {
                let half = (l.spot_angle as f32).to_radians() * 0.5;
                perspective_fit(pos(l), &points, centre, Some((dir(l), half)))
            }
            Kind::Point | Kind::Area => perspective_fit(pos(l), &points, centre, None),
        };
        if first + views.len() > LAYERS {
            continue;
        }
        let n = views.len();
        out.push(Shadowed { lamp: i, first, views, projection, size: size(l) });
        first += n;
    }
    out
}

pub fn layers(plan: &[Shadowed]) -> usize {
    plan.iter().map(|s| s.views.len()).sum()
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LampShadowUniforms {
    pub view_proj: [[[f32; 4]; 4]; LAYERS],
    /// Per packed lamp: x its first layer or -1 with none, y its layers, z [`Shadowed::size`], w 1 for a sun.
    pub slot: [[f32; 4]; studio_lamps::MAX],
    /// Per packed lamp: x the near plane, y the far one or a sun's depth, z uv per mm at a mm away or per mm for a
    /// sun, w a texel's mm at a mm away or a sun's texel.
    pub fit: [[f32; 4]; studio_lamps::MAX],
    /// x as the key's params.x: 0 off, 1 for the catcher alone, 2 for the bodies too.
    pub info: [f32; 4],
}

pub fn uniforms(plan: &[Shadowed], mode: f32) -> LampShadowUniforms {
    let mut u = LampShadowUniforms {
        view_proj: [Mat4::IDENTITY.to_cols_array_2d(); LAYERS],
        slot: [[-1.0, 0.0, 0.0, 0.0]; studio_lamps::MAX],
        fit: [[0.0; 4]; studio_lamps::MAX],
        info: [if plan.is_empty() { 0.0 } else { mode }, MAP as f32, 0.0, 0.0],
    };
    for s in plan {
        for (k, m) in s.views.iter().enumerate() {
            u.view_proj[s.first + k] = m.to_cols_array_2d();
        }
        let (fit, ortho) = match s.projection {
            Projection::Perspective { near, far, tan_half } => {
                ([near, far, 0.5 / tan_half, 2.0 * tan_half / MAP as f32], 0.0)
            }
            Projection::Ortho { side, depth } => ([0.0, depth, 1.0 / side, side / MAP as f32], 1.0),
        };
        u.slot[s.lamp] = [s.first as f32, s.views.len() as f32, s.size, ortho];
        u.fit[s.lamp] = fit;
    }
    u
}

/// What the maps hold: they bake again only when this changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Baked {
    pub scene_revision: u64,
    pub casters: u64,
    pub views: Vec<[u32; 16]>,
}

pub fn baked(plan: &[Shadowed], scene_revision: u64, casters: u64) -> Baked {
    let views = plan.iter().flat_map(|s| s.views.iter()).map(|m| m.to_cols_array().map(f32::to_bits)).collect();
    Baked { scene_revision, casters, views }
}
