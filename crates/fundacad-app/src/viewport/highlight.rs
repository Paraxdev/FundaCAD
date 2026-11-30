//! FundaCAD 1's hover and selection look: highlight.ts colours for edges and faces, and selectionGlow.ts, the accent
//! fresnel overlay a hovered or selected body gets.

use glam::{Mat4, Vec3, Vec4};

#[cfg(test)]
#[path = "highlight_tests.rs"]
mod tests;

/// highlight.ts HOVER, pale hot amber under the cursor.
pub const HOVER: u32 = 0xffd089;
/// highlight.ts SELECT.
pub const SELECT: u32 = 0xff7a3c;
/// selectionGlow.ts makeFaceHoverOverlay, a face hover drawn again over a glowing body.
pub const FACE_OVER_GLOW: f32 = 0.72;
/// selectionGlow.ts fresnel exponent.
pub const GLOW_POWER: f32 = 2.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Intensity {
    pub fill: f32,
    pub rim: f32,
}

/// selectionGlow.ts INTENSITY.
pub const GLOW_SELECT: Intensity = Intensity { fill: 0.14, rim: 0.85 };
pub const GLOW_HOVER: Intensity = Intensity { fill: 0.06, rim: 0.5 };

/// The glow of a body selected as a whole by `selected` and hovered as a whole by `hovered`, both 0 to 1. A selected
/// body glows at the select intensity whether hovered or not.
pub fn intensity(selected: f32, hovered: f32) -> Intensity {
    let (s, h) = (selected.clamp(0.0, 1.0), hovered.clamp(0.0, 1.0));
    Intensity {
        fill: (GLOW_SELECT.fill * s).max(GLOW_HOVER.fill * h),
        rim: (GLOW_SELECT.rim * s).max(GLOW_HOVER.rim * h),
    }
}

/// selectionGlow.ts screenCoverage: the share of the view the box's projected corners cover, clipped to the screen.
/// A corner behind the eye means the eye is among the box, which is the whole view.
pub fn screen_coverage(min: Vec3, max: Vec3, view_proj: Mat4) -> f32 {
    if !min.cmple(max).all() {
        return 0.0;
    }
    let (mut lo, mut hi) = (glam::Vec2::INFINITY, glam::Vec2::NEG_INFINITY);
    for i in 0..8 {
        let corner = Vec3::select(glam::BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0), max, min);
        let p: Vec4 = view_proj * corner.extend(1.0);
        if p.w <= 1e-9 {
            return 1.0;
        }
        let ndc = p.truncate().truncate() / p.w;
        (lo, hi) = (lo.min(ndc), hi.max(ndc));
    }
    let w = (hi.x.min(1.0) - lo.x.max(-1.0)).max(0.0);
    let h = (hi.y.min(1.0) - lo.y.max(-1.0)).max(0.0);
    w * h / 4.0
}

/// selectionGlow.ts glowFade: a body filling the screen is already the one looked at, so its glow eases down to a
/// quarter rather than washing the view.
pub fn glow_fade(coverage: f32) -> f32 {
    let t = ((coverage - 0.4) / 0.5).clamp(0.0, 1.0);
    1.0 - 0.75 * t * t * (3.0 - 2.0 * t)
}
