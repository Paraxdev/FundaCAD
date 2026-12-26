//! Editing a gradient's stops, stored as `position:#colour` pairs in one text. Colours mix in linear light, as the
//! renderers mix them, so the bar and a new stop's colour match the material.

#[cfg(test)]
#[path = "shader_ramp_tests.rs"]
mod tests;

use super::look;

pub const MIN_STOPS: usize = 2;
/// The most stops the editor adds, past it one gradient would take a material's whole shader program.
pub const MAX_STOPS: usize = 12;

/// (position, sRGB colour), sorted by position.
pub type Stops = Vec<(f32, u32)>;

pub fn text(stops: &[(f32, u32)]) -> String {
    let part = |(at, rgb): &(f32, u32)| format!("{}:#{rgb:06x}", (f64::from(*at) * 1000.0).round() / 1000.0);
    stops.iter().map(part).collect::<Vec<_>>().join(";")
}

fn mixed(a: u32, b: u32, t: f32) -> u32 {
    let (a, b) = (look::linear(a, 1.0), look::linear(b, 1.0));
    (0..3).fold(0, |rgb, k| {
        let x = (a[k] + (b[k] - a[k]) * t).clamp(0.0, 1.0);
        let s = if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
        rgb << 8 | (s * 255.0).round() as u32
    })
}

/// The gradient's colour at `at`, flat before the first stop and after the last.
pub fn colour_at(stops: &[(f32, u32)], at: f32) -> u32 {
    let k = stops.partition_point(|s| s.0 <= at);
    match (k.checked_sub(1).and_then(|k| stops.get(k)), stops.get(k)) {
        (Some(a), Some(b)) => mixed(a.1, b.1, (at - a.0) / (b.0 - a.0).max(1e-6)),
        (Some(s), None) | (None, Some(s)) => s.1,
        (None, None) => 0,
    }
}

fn insert(mut stops: Stops, stop: (f32, u32)) -> (Stops, usize) {
    let k = stops.partition_point(|s| s.0 <= stop.0);
    stops.insert(k, stop);
    (stops, k)
}

/// A stop added at `at` in the colour already there, so the gradient looks the same, and its index. None when full.
pub fn add(stops: &[(f32, u32)], at: f32) -> Option<(Stops, usize)> {
    let at = at.clamp(0.0, 1.0);
    (stops.len() < MAX_STOPS).then(|| insert(stops.to_vec(), (at, colour_at(stops, at))))
}

/// Stop `k` moved to `at`, past its neighbours too, and the index it then has.
pub fn shift(stops: &[(f32, u32)], k: usize, at: f32) -> Option<(Stops, usize)> {
    let (_, rgb) = *stops.get(k)?;
    let mut rest = stops.to_vec();
    rest.remove(k);
    Some(insert(rest, (at.clamp(0.0, 1.0), rgb)))
}

pub fn recolour(stops: &[(f32, u32)], k: usize, rgb: u32) -> Option<Stops> {
    let mut out = stops.to_vec();
    out.get_mut(k)?.1 = rgb;
    Some(out)
}

/// The gradient without stop `k`, None when it would be left with too few.
pub fn remove(stops: &[(f32, u32)], k: usize) -> Option<Stops> {
    (stops.len() > MIN_STOPS && k < stops.len()).then(|| {
        let mut out = stops.to_vec();
        out.remove(k);
        out
    })
}

/// The stop whose handle lies within `reach` of `at`. Of stops that share a place the last one, drawn on top.
pub fn grab(stops: &[(f32, u32)], at: f32, reach: f32) -> Option<usize> {
    let near = |k: &usize| (stops[*k].0.clamp(0.0, 1.0) - at).abs();
    (0..stops.len()).rev().filter(|k| near(k) <= reach).min_by(|a, b| near(a).total_cmp(&near(b)))
}
