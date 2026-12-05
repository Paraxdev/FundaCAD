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

/// The band's outline around the screen polyline `pts`, `width` across with square ends, None for a line shorter
/// than the band is wide or bent tighter than half of it: there the band would fold over itself into a fan or an
/// hourglass, as an oversize round on a hole rim does.
pub fn ribbon(pts: &[Vec2], width: f32) -> Option<Vec<Vec2>> {
    let mut kept: Vec<Vec2> = Vec::with_capacity(pts.len());
    for p in pts {
        if kept.last().is_none_or(|q| q.distance(*p) > 1e-3) {
            kept.push(*p);
        }
    }
    let pts = &kept[..];
    let length: f32 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    if pts.len() < 2 || length < width {
        return None;
    }
    let dir = |i: usize| (pts[(i + 1).min(pts.len() - 1)] - pts[i.saturating_sub(1)]).normalize_or_zero();
    let side: Vec<Vec2> = (0..pts.len()).map(|i| dir(i).perp() * (width / 2.0)).collect();
    let folds = (0..pts.len() - 1).any(|i| {
        let along = pts[i + 1] - pts[i];
        // Note: a sub pixel segment, such as a closed curve's seam remainder, turns its side vectors by its
        // neighbours' chord turn and can reverse without any visible fold, an oversize band folds on long segments.
        if along.length() < 1.0 {
            return false;
        }
        let left = (pts[i + 1] + side[i + 1]) - (pts[i] + side[i]);
        let right = (pts[i + 1] - side[i + 1]) - (pts[i] - side[i]);
        along.dot(left) < 0.0 || along.dot(right) < 0.0
    });
    if folds {
        return None;
    }
    let left = pts.iter().zip(&side).map(|(p, s)| *p + *s);
    let right = pts.iter().zip(&side).rev().map(|(p, s)| *p - *s);
    Some(left.chain(right).collect())
}

/// The band's colour: `hot` while the engine has yet to show the size, none once it refused it, since the handle and
/// the readout already say so in the error colour and a band of a size that cannot build is no preview of anything.
pub fn band_colour<C>(refused: bool, behind: bool, hot: C) -> Option<C> {
    (!refused && behind).then_some(hot)
}

impl Viewport {
    /// Whether an edit is still on its way to the screen.
    pub(super) fn engine_behind(&self) -> bool {
        let Some(s) = &self.session else { return false };
        let seen = &self.build_seen;
        let done = seen.built.unwrap_or(0).max(seen.failed.as_ref().map_or(0, |(r, _)| *r)).max(seen.stopped);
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
        if self.display.view_mode == super::display::ViewMode::Pathtraced {
            return;
        }
        let at = |v: Vec2| point(bounds.origin.x + px(v.x), bounds.origin.y + px(v.y));
        for line in lines {
            let Some(mid) = line.get(line.len() / 2) else { continue };
            let width = band_px(value, self.mm_per_px(*mid));
            if width <= MIN_BAND_PX {
                continue;
            }
            let pts: Vec<Vec2> = line.iter().filter_map(|p| self.project(*p)).collect();
            let Some((first, rest)) = ribbon(&pts, width).and_then(|r| r.split_first().map(|(f, r)| (*f, r.to_vec())))
            else {
                continue;
            };
            let mut path = PathBuilder::fill();
            path.move_to(at(first));
            for p in rest {
                path.line_to(at(p));
            }
            path.close();
            if let Ok(p) = path.build() {
                window.paint_path(p, color.opacity(0.32));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{band_colour, band_px, ribbon};
    use glam::Vec2;

    #[test]
    fn the_band_spans_the_size_on_both_faces() {
        assert_eq!(band_px(2.0, 0.5), 8.0);
        assert_eq!(band_px(2.0, 0.0), 0.0);
        assert_eq!(band_px(f64::NAN, 1.0), 0.0);
    }

    #[test]
    fn the_band_ends_square_and_skips_short_arcs() {
        let r = ribbon(&[Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(20.0, 0.0)], 4.0).unwrap();
        assert_eq!(r.first(), Some(&Vec2::new(0.0, 2.0)));
        assert_eq!(r[2], Vec2::new(20.0, 2.0));
        assert_eq!(r[3], Vec2::new(20.0, -2.0));
        assert!(ribbon(&[Vec2::ZERO, Vec2::new(1.0, 1.0), Vec2::new(2.0, 0.0)], 8.0).is_none());
    }

    fn circle(r: f32, n: usize) -> Vec<Vec2> {
        (0..=n).map(|i| Vec2::from_angle(i as f32 / n as f32 * std::f32::consts::TAU) * r).collect()
    }

    #[test]
    fn a_band_wider_than_its_rim_bends_draws_nothing() {
        let rim = circle(40.0, 64);
        assert!(ribbon(&rim, 20.0).is_some());
        assert!(ribbon(&rim, 90.0).is_none(), "an oversize round folds the band into an hourglass");
        assert!(ribbon(&rim, 2080.0).is_none());
    }

    #[test]
    fn a_repeated_point_or_a_tiny_seam_keeps_a_valid_band() {
        let line = [Vec2::ZERO, Vec2::new(10.0, 0.0), Vec2::new(10.0, 0.0), Vec2::new(20.0, 0.0)];
        assert!(ribbon(&line, 4.0).is_some());
        let mut rim = circle(40.0, 64);
        rim.push(Vec2::from_angle(0.01) * 40.0);
        assert!(ribbon(&rim, 20.0).is_some());
    }

    #[test]
    fn a_refused_size_draws_no_band() {
        assert_eq!(band_colour(false, true, 1), Some(1));
        assert_eq!(band_colour(false, false, 1), None);
        assert_eq!(band_colour(true, true, 1), None);
        assert_eq!(band_colour(true, false, 1), None);
    }
}
