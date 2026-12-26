//! Physical pixels per logical pixel, small enough that the app's smallest window fits the screen.

#[cfg(test)]
#[path = "scale_tests.rs"]
mod tests;

const LEAST: (f32, f32) = (1000., 640.);

/// `density` is the system's own scale. A phone held upright still gets at least one physical pixel per logical one.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn fitted(density: f32, width: i32, height: i32) -> f32 {
    let density = if density.is_finite() && density > 0. { density } else { 1. };
    if width <= 0 || height <= 0 {
        return density;
    }
    density.min(width as f32 / LEAST.0).min(height as f32 / LEAST.1).max(1.)
}
