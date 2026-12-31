//! Physical pixels per logical pixel: the system's own scale, so what is 7 mm on one screen is 7 mm on another.

#[cfg(test)]
#[path = "scale_tests.rs"]
mod tests;

/// The least logical width and height the app's desktop layout needs.
const ROOMY: (f32, f32) = (1000., 640.);
/// The least logical short side a larger font setting may leave.
const SHORT: f32 = 360.;

/// `density` is the system's scale, `font` its font size setting. A larger font enlarges all of the app as far as there
/// is room for it, a smaller one leaves it alone, as a finger needs the same target.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn fitted(density: f32, font: f32, width: i32, height: i32) -> f32 {
    let sane = |v: f32| if v.is_finite() && v > 0. { v } else { 1. };
    let density = sane(density).max(1.);
    if width <= 0 || height <= 0 {
        return density;
    }
    let (w, h) = (width as f32, height as f32);
    let roomy = (w / ROOMY.0).min(h / ROOMY.1);
    let room = if density <= roomy { roomy } else { w.min(h) / SHORT };
    (density * sane(font)).min(room).max(density)
}
