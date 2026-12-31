//! The part a panel's drag or press brings, drawn over the view where it would land, as the view's own camera sees it.
//! Drawn on the CPU, so nothing of it touches the scene or the renderer before it is put down.

#[cfg(test)]
#[path = "guest_tests.rs"]
mod tests;

use std::sync::Arc;

use glam::{Mat3, Vec2, Vec3};
use gpui::{point, px, size, App, Bounds, Corners, Pixels, RenderImage, Window};

use super::camera::Camera;
use super::placing::{Placement, Spot};
use crate::plugins::shapes::{picture, still, Shape};

const SAMPLES: usize = 2;
/// The picture's longer side at most, in pixels, so a part that fills the view still follows the cursor.
const MOST: f32 = 420.0;

/// The turn of a part standing along `z`, column by column its X, Y and Z. The engine places one with OpenCASCADE's
/// gp_Ax3 of a point and a direction, which picks the X axis this way, and a hexagon has to stand as it will.
pub fn frame(z: Vec3) -> Mat3 {
    let (a, b, c) = (z.x.abs(), z.y.abs(), z.z.abs());
    let x = if b <= a && b <= c {
        if a > c {
            Vec3::new(-z.z, 0.0, z.x)
        } else {
            Vec3::new(z.z, 0.0, -z.x)
        }
    } else if a <= b && a <= c {
        if b > c {
            Vec3::new(0.0, -z.z, z.y)
        } else {
            Vec3::new(0.0, z.z, -z.y)
        }
    } else if a > b {
        Vec3::new(-z.y, z.x, 0.0)
    } else {
        Vec3::new(z.y, -z.x, 0.0)
    };
    let x = x.normalize();
    Mat3::from_cols(x, z.cross(x), z)
}

#[derive(Default)]
pub struct Guest {
    shape: Option<Arc<Shape>>,
    drawn: Option<Drawn>,
}

struct Drawn {
    of: (Placement, bool, Camera, Bounds<Pixels>, f32),
    /// Its place in the view, and nothing when all of it is out of sight.
    image: Option<(Bounds<Pixels>, Arc<RenderImage>)>,
}

/// `shape` at `place` as `camera` sees it in a view `area` big, its pixels and where they go, None out of sight.
pub fn picture(
    shape: &Shape,
    place: Placement,
    sunk: bool,
    camera: &Camera,
    area: Vec2,
    scale: f32,
) -> Option<(Vec2, Vec2, usize, usize, Vec<u8>)> {
    let turn = frame(place.z);
    let world = |p: Vec3| place.origin + turn * p;
    let m = camera.projection(area.x / area.y) * camera.view();
    let at = |p: Vec3| {
        let c = m * p.extend(1.0);
        (c.w > 1e-6).then(|| Vec2::new((c.x / c.w + 1.0) * 0.5 * area.x, (1.0 - c.y / c.w) * 0.5 * area.y))
    };
    let (mut lo, mut hi) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
    for p in &shape.mesh.positions {
        let q = at(world(*p))?;
        (lo, hi) = (lo.min(q), hi.max(q));
    }
    let lo = (lo - 2.0).max(Vec2::ZERO).floor();
    let hi = (hi + 2.0).min(area).ceil();
    let d = hi - lo;
    if d.min_element() < 1.0 {
        return None;
    }
    let k = scale.min(MOST / d.max_element());
    let (w, h) = ((d.x * k).ceil() as usize, (d.y * k).ceil() as usize);
    let fine = k * SAMPLES as f32;
    let deep = fine / camera.per_pixel(area.y).max(1e-9);
    let put = |p: Vec3| {
        let p = world(p);
        let q = (at(p).unwrap_or(lo) - lo) * fine;
        q.extend(-camera.depth(p) * deep)
    };
    let look = Mat3::from_mat4(camera.view()) * turn;
    let rgba = picture::render(&shape.mesh, &shape.threads, (w, h), SAMPLES, look, put, sunk);
    Some((lo, Vec2::new(w as f32, h as f32) / k, w, h, rgba))
}

impl Guest {
    pub fn shape(&self) -> Option<Arc<Shape>> {
        self.shape.clone()
    }

    pub fn take(&mut self, shape: Arc<Shape>) {
        if self.shape.as_ref().is_none_or(|s| !Arc::ptr_eq(s, &shape)) {
            self.shape = Some(shape);
            if let Some(d) = &mut self.drawn {
                d.of.4 = 0.0;
            }
        }
    }

    pub fn clear(&mut self, cx: &mut App) {
        self.shape = None;
        self.drop_drawn(cx);
    }

    fn drop_drawn(&mut self, cx: &mut App) {
        if let Some((_, image)) = self.drawn.take().and_then(|d| d.image) {
            cx.defer(move |cx| cx.drop_image(image, None));
        }
    }

    pub fn paint(&mut self, spot: &Spot, camera: &Camera, area: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let Some(shape) = self.shape.clone() else { return };
        let of = (spot.place, !spot.free, camera.clone(), area, window.scale_factor());
        if self.drawn.as_ref().is_none_or(|d| d.of != of) {
            self.drop_drawn(cx);
            let view = Vec2::new(area.size.width.as_f32().max(1.0), area.size.height.as_f32().max(1.0));
            let image = picture(&shape, of.0, of.1, camera, view, of.4).map(|(at, big, w, h, rgba)| {
                let from = point(area.origin.x + px(at.x), area.origin.y + px(at.y));
                (Bounds::new(from, size(px(big.x), px(big.y))), still(rgba, w, h))
            });
            self.drawn = Some(Drawn { of, image });
        }
        if let Some((bounds, image)) = self.drawn.as_ref().and_then(|d| d.image.clone()) {
            if let Err(e) = window.paint_image(bounds, bounds, Corners::default(), image, 0, false) {
                log::warn!("the part under the cursor was not drawn: {e}");
            }
        }
    }
}
