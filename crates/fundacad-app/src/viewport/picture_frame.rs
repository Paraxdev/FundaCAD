//! The shape and size Render's Save picture writes, and the frame that shows them in the view.

#[cfg(test)]
#[path = "picture_frame_tests.rs"]
mod tests;

use std::cell::Cell;

use gpui::{bounds, fill, point, px, rgb, size, Bounds, Hsla, Pixels, Window};

use super::studio::Workspace;
use super::thumbnail::still_fits;
use super::Viewport;
use crate::ui::tokens::BORDER;

/// A picture's width and height in pixels.
pub type Size = (u32, u32);

pub const SHAPES: [Size; 5] = [(1, 1), (4, 3), (4, 5), (16, 9), (9, 16)];
/// What a typed width or height is held to.
pub const SIDE: (u32, u32) = (16, 8192);
/// The short side of the picture a shape starts with.
const SHORT: u32 = 1080;
const KEY: &str = "renderPicture";
/// How much of the background lies over what the picture will not hold.
const VEIL: f32 = 0.55;

thread_local! {
    static WANTED: Cell<Option<Option<Size>>> = const { Cell::new(None) };
}

/// The size to write, None for the view's own shape.
pub fn wanted() -> Option<Size> {
    WANTED.get().unwrap_or_else(|| {
        let stored = held(crate::settings::read(KEY));
        WANTED.set(Some(stored));
        stored
    })
}

pub fn store(size: Option<Size>) {
    let size = held(size);
    if wanted() != size {
        WANTED.set(Some(size));
        crate::settings::write(KEY, &size);
    }
}

/// A size that was stored or is about to be, None when a side is out of range.
pub fn held(size: Option<Size>) -> Option<Size> {
    size.filter(|(w, h)| [w, h].into_iter().all(|s| (SIDE.0..=SIDE.1).contains(s)))
}

fn height_for(width: u32, (w, h): Size) -> u32 {
    (f64::from(width) * f64::from(h) / f64::from(w)).round() as u32
}

/// The shape of SHAPES a picture of `size` has.
pub fn shape_of(size: Size) -> Option<Size> {
    SHAPES.into_iter().find(|&s| height_for(size.0, s) == size.1)
}

/// The size that `shape` takes in place of `now`, the short side kept.
pub fn shaped(shape: Size, now: Option<Size>) -> Size {
    let short = now.map_or(SHORT, |(w, h)| w.min(h));
    let long = height_for(short, (shape.0.min(shape.1), shape.0.max(shape.1))).min(SIDE.1);
    if shape.0 > shape.1 {
        (long, short)
    } else {
        (short, long)
    }
}

/// `now` at another width, its height following while it has one of the shapes.
pub fn widened(now: Size, width: u32) -> Size {
    let height = shape_of(now).map_or(now.1, |s| height_for(width, s));
    (width, height.clamp(SIDE.0, SIDE.1))
}

/// The picture's place in a view of `view` px, centered, and the share of the view's height it covers.
pub fn frame(view: (f32, f32), picture: Size) -> (Bounds<f32>, f32) {
    let shape = picture.0.max(1) as f32 / picture.1.max(1) as f32;
    let (w, h) = if shape * view.1 > view.0 { (view.0, view.0 / shape) } else { (view.1 * shape, view.1) };
    let at = point((view.0 - w) * 0.5, (view.1 - h) * 0.5);
    (Bounds { origin: at, size: size(w, h) }, h / view.1.max(1e-6))
}

/// `want` brought down to what fits, its shape kept. An exact fit comes back unchanged.
pub fn fitted(want: Size, fits: impl Fn(u32, u32) -> bool) -> Option<Size> {
    if fits(want.0, want.1) {
        return Some(want);
    }
    let at = |k: f64| [want.0, want.1].map(|s| (f64::from(s) * k).round().max(1.) as u32);
    let (mut lo, mut hi, mut best) = (0., 1., None);
    for _ in 0..24 {
        let k = (lo + hi) * 0.5;
        let [w, h] = at(k);
        if fits(w, h) {
            (lo, best) = (k, Some((w, h)));
        } else {
            hi = k;
        }
    }
    best
}

/// The size of the whole view when a picture of `picture` pixels is cut from its middle, on the same pixels.
pub fn whole(view: (f32, f32), picture: Size) -> Size {
    let (at, _) = frame(view, picture);
    let k = f64::from(picture.0) / f64::from(at.size.width.max(1e-6));
    let side = |view: f32, own: u32| {
        let s = ((f64::from(view) * k).round() as u32).max(own);
        s + (s - own) % 2
    };
    (side(view.0, picture.0), side(view.1, picture.1))
}

/// The parts of the line `from` to `to` outside `covers`.
fn uncovered(from: f32, to: f32, mut covers: Vec<(f32, f32)>) -> Vec<(f32, f32)> {
    covers.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut at, mut out) = (from, Vec::new());
    for (start, end) in covers.into_iter().chain([(to, to)]) {
        if start.min(to) > at {
            out.push((at, start.min(to)));
        }
        at = at.max(end);
    }
    out
}

impl Viewport {
    /// The size asked for, None while the picture takes the view's shape.
    pub fn picture_wanted(&self) -> Option<Size> {
        (self.win.display.workspace == Workspace::Render).then(wanted)?
    }

    /// The size Save picture writes, `scale` counting only while the picture takes the view's shape. None before the
    /// first frame, and for a traced picture while Path traced is not running.
    pub fn picture_size(&self, scale: f32, traced: bool) -> Option<Size> {
        let Some(want) = self.picture_wanted() else {
            return if traced { self.traced_size(scale) } else { self.still_size(scale) };
        };
        let s = self.win.bounds.size;
        let view = (s.width.as_f32(), s.height.as_f32());
        if view.0 < 1. || view.1 < 1. {
            return None;
        }
        if traced {
            let limit = self.traced_limit()?;
            return fitted(want, |w, h| super::trace::picture::fits((w, h), limit));
        }
        let limits = self.still_limits();
        fitted(want, |w, h| still_fits(whole(view, (w, h)), limits))
    }

    /// How much of the view's height a picture holds.
    pub fn picture_share(&self) -> f32 {
        let s = self.win.bounds.size;
        self.picture_wanted().map_or(1., |want| frame((s.width.as_f32(), s.height.as_f32()), want).1)
    }

    /// Dims what the picture will not hold.
    pub(super) fn paint_picture_frame(&self, window: &mut Window) {
        let Some(want) = self.picture_wanted() else { return };
        let view = self.win.bounds;
        let (w, h) = (view.size.width.as_f32(), view.size.height.as_f32());
        if w < 1. || h < 1. {
            return;
        }
        let (at, _) = frame((w, h), want);
        let (x0, y0) = (at.origin.x, at.origin.y);
        let (x1, y1) = (x0 + at.size.width, y0 + at.size.height);
        let place = |x0: f32, y0: f32, x1: f32, y1: f32| -> Bounds<Pixels> {
            bounds(view.origin + point(px(x0), px(y0)), size(px(x1 - x0), px(y1 - y0)))
        };
        let [r, g, b] = self.win.background.map(u32::from);
        let veil = Hsla::from(rgb(r << 16 | g << 8 | b)).opacity(VEIL);
        for (x0, y0, x1, y1) in [(0., 0., w, y0), (0., y1, w, h), (0., y0, x0, y1), (x1, y0, w, y1)] {
            if x1 - x0 > 0.5 && y1 - y0 > 0.5 {
                window.paint_quad(fill(place(x0, y0, x1, y1), veil));
            }
        }
        let light = (r * 3 + g * 6 + b) / 10 > 127;
        let line = Hsla::from(rgb(if light { 0 } else { 0xffffff })).opacity(VEIL);
        // The panels are glass and blur only what the renderer draws, so a line painted here would show through them.
        let panels: Vec<[f32; 4]> = (self.win.frosted.iter())
            .map(|f| {
                let (a, b) = (f.bounds.origin - view.origin, f.bounds.bottom_right() - view.origin);
                [a.x, a.y, b.x, b.y].map(|v| v.as_f32())
            })
            .collect();
        let l = BORDER;
        for y in [y0, y1 - l] {
            let covers = panels.iter().filter(|p| p[1] < y + l && p[3] > y).map(|p| (p[0], p[2])).collect();
            for (a, b) in uncovered(x0, x1, covers) {
                window.paint_quad(fill(place(a, y, b, y + l), line));
            }
        }
        for x in [x0, x1 - l] {
            let covers = panels.iter().filter(|p| p[0] < x + l && p[2] > x).map(|p| (p[1], p[3])).collect();
            for (a, b) in uncovered(y0 + l, y1 - l, covers) {
                window.paint_quad(fill(place(x, a, x + l, b), line));
            }
        }
    }
}
