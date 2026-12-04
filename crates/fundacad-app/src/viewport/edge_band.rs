//! The fillet and chamfer drags' stand in while the engine catches up: a translucent band along each dragged edge,
//! as wide as the size the handle reads, until the build of that size is on screen.

use glam::{Vec2, Vec3};
use gpui::{point, px, Bounds, Hsla, PathBuilder, Pixels, Window};
use serde_json::Value;

use super::Viewport;

/// A size this many pixels across or less draws no band, the edge line alone shows it.
const MIN_BAND_PX: f32 = 1.5;

/// The band's width on screen across an edge for a blend of `value` mm, the reach on both faces beside it.
pub fn band_px(value: f64, mm_per_px: f64) -> f32 {
    if mm_per_px <= 0.0 || !value.is_finite() {
        return 0.0;
    }
    (2.0 * value / mm_per_px) as f32
}

impl Viewport {
    /// Whether an edit is still on its way to the screen.
    pub(super) fn engine_behind(&self) -> bool {
        let Some(s) = &self.session else { return false };
        let seen = &self.build_seen;
        let done = seen.built.unwrap_or(0).max(seen.failed.as_ref().map_or(0, |(r, _)| *r));
        s.sent > done
    }

    /// The lines of the edges `entries` name in the scene on screen.
    pub(super) fn entry_lines(&self, entries: &[Value]) -> Vec<Vec<Vec3>> {
        entries.iter().filter_map(|e| super::blend_tool::exact_line(&self.scene, self.picking.lines(), e)).collect()
    }

    pub(super) fn paint_band<'a>(
        &self,
        lines: impl IntoIterator<Item = &'a Vec<Vec3>>,
        value: f64,
        bounds: Bounds<Pixels>,
        color: Hsla,
        window: &mut Window,
    ) {
        let at = |v: Vec2| point(bounds.origin.x + px(v.x), bounds.origin.y + px(v.y));
        for line in lines {
            let Some(mid) = line.get(line.len() / 2) else { continue };
            let width = band_px(value, self.mm_per_px(*mid));
            if width <= MIN_BAND_PX {
                continue;
            }
            let pts: Vec<Vec2> = line.iter().filter_map(|p| self.project(*p)).collect();
            let Some((first, rest)) = pts.split_first().filter(|(_, r)| !r.is_empty()) else { continue };
            let mut path = PathBuilder::stroke(px(width));
            path.move_to(at(*first));
            for p in rest {
                path.line_to(at(*p));
            }
            if let Ok(p) = path.build() {
                window.paint_path(p, color.opacity(0.32));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::band_px;

    #[test]
    fn the_band_spans_the_size_on_both_faces() {
        assert_eq!(band_px(2.0, 0.5), 8.0);
        assert_eq!(band_px(2.0, 0.0), 0.0);
        assert_eq!(band_px(f64::NAN, 1.0), 0.0);
    }
}
