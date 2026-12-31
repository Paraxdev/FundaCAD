//! The scene's lights as the Realtime look's studio.wgsl reads them: up to [`MAX`] lamps as three vec4 each.

#[cfg(test)]
#[path = "studio_lamps_tests.rs"]
mod tests;

use super::lights::{Kind, Light};
use super::look;

pub const MAX: usize = 64;

pub type Packed = [[f32; 4]; MAX * 3];

/// The lights the Realtime look shows, in document order. Past [`MAX`] the suns and the strongest others stay.
pub fn packed(lights: &[Light]) -> Vec<&Light> {
    let mut shown: Vec<&Light> = lights.iter().filter(|l| l.visible).collect();
    if shown.len() > MAX {
        let rank = |l: &Light| if l.kind == Kind::Sun { f32::INFINITY } else { l.power as f32 * luminance(l) };
        let mut order: Vec<usize> = (0..shown.len()).collect();
        order.sort_by(|a, b| rank(shown[*b]).total_cmp(&rank(shown[*a])));
        order.truncate(MAX);
        order.sort_unstable();
        shown = order.into_iter().map(|i| shown[i]).collect();
    }
    shown
}

/// How many visible lights the Realtime look has no room for.
pub fn left_out(lights: &[Light]) -> usize {
    lights.iter().filter(|l| l.visible).count().saturating_sub(MAX)
}

pub fn luminance(l: &Light) -> f32 {
    let [r, g, b, _] = look::linear(l.color, 1.0);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Per lamp, in order:
/// 0. xyz the position in mm, or toward a sun, w the kind (0 point, 1 spot, 2 area, 3 sun), 4 more when no
///    reflection shows it
/// 1. rgb the colour times its intensity (W/sr, or W/m² for a sun), w the spot's outer cosine
/// 2. xyz the way it shines, w the spot's inner cosine
pub fn pack(lights: &[Light]) -> (f32, Packed) {
    let mut out = [[0.0; 4]; MAX * 3];
    let used = packed(lights);
    for (i, l) in used.iter().enumerate() {
        let dir = l.direction.map(|x| x as f32);
        let [r, g, b, _] = look::linear(l.color, 1.0);
        let intensity = match l.kind {
            Kind::Point | Kind::Spot => l.power / (4.0 * std::f64::consts::PI),
            Kind::Area => l.power / std::f64::consts::PI,
            Kind::Sun => l.power,
        } as f32;
        let (outer, inner) = if l.kind == Kind::Spot {
            let outer = (l.spot_angle.to_radians() * 0.5).cos() as f32;
            (outer, outer + (1.0 - outer) * l.spot_blend as f32)
        } else {
            (-1.0, -1.0)
        };
        let kind = match l.kind {
            Kind::Point => 0.0,
            Kind::Spot => 1.0,
            Kind::Area => 2.0,
            Kind::Sun => 3.0,
        };
        let kind = if l.in_reflections { kind } else { kind + 4.0 };
        let at = if l.kind == Kind::Sun { dir.map(|x| -x) } else { l.position.map(|x| x as f32) };
        out[i * 3] = [at[0], at[1], at[2], kind];
        out[i * 3 + 1] = [r * intensity, g * intensity, b * intensity, outer];
        out[i * 3 + 2] = [dir[0], dir[1], dir[2], inner];
    }
    (used.len() as f32, out)
}
