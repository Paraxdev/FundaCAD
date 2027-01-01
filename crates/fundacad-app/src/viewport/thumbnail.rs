//! Home's card picture of the open document, drawn offscreen by the viewport's renderer as FundaCAD 1's
//! renderThumbnail: the whole model from the home corner, framed to the picture, edges on and no overlays.

#[cfg(test)]
#[path = "thumbnail_tests.rs"]
mod tests;

use glam::Vec3;
use gpui::{size, DevicePixels, Size};

use super::camera::Camera;
use super::renderer::{Overlay, Picture};
use super::{picture_frame, Viewport};

/// FundaCAD 1's 480 by 300, the cards' 8 by 5.
pub const WIDTH: u32 = 480;
pub const HEIGHT: u32 = 300;

/// The camera of the home view framing the box `min` to `max` in a picture of WIDTH by HEIGHT, None for an empty box.
pub fn camera((min, max): (Vec3, Vec3)) -> Option<Camera> {
    if !(min.is_finite() && max.is_finite() && min.cmple(max).all()) {
        return None;
    }
    let mut cam = Camera::default();
    if !cam.fit_box(min, max, WIDTH as f32 / HEIGHT as f32) {
        cam.fit((min + max) * 0.5, (max - min).length() * 0.5);
    }
    Some(cam)
}

/// A row of `width` RGBA pixels padded to the 256 bytes a texture copy needs.
pub fn padded_row(width: u32) -> u32 {
    let align = gpui_wgpu::wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    (width * 4).div_ceil(align) * align
}

/// The tightly packed RGBA pixels of `height` rows `row` bytes apart, swapped from BGRA when `bgra`, opaque.
pub fn unpad(data: &[u8], row: u32, width: u32, height: u32, bgra: bool) -> Vec<u8> {
    let (row, line) = (row as usize, width as usize * 4);
    let mut out = Vec::with_capacity(line * height as usize);
    for y in 0..height as usize {
        let Some(src) = data.get(y * row..y * row + line) else { break };
        for px in src.chunks_exact(4) {
            let (r, b) = if bgra { (px[2], px[0]) } else { (px[0], px[2]) };
            out.extend_from_slice(&[r, px[1], b, 255]);
        }
    }
    out
}

/// What two renders of one still differ by with nothing changed, in bytes.
const NOISE: f32 = 1.5;

/// The picture drawn over black and over white with neither behind it: what shines through takes on the ground, so
/// the difference between the two is how clear a pixel is.
pub fn see_through(black: &[u8], white: &[u8]) -> Vec<u8> {
    let pairs = black.chunks_exact(4).zip(white.chunks_exact(4));
    pairs
        .flat_map(|(b, w)| {
            let clear = (0..3).map(|k| f32::from(w[k]) - f32::from(b[k])).sum::<f32>() / 3.;
            let alpha = if clear <= NOISE { 255. } else { 255. - clear };
            if alpha <= NOISE {
                return [0; 4];
            }
            let colour = |k: usize| (f32::from(b[k]) * 255. / alpha).round().min(255.) as u8;
            [colour(0), colour(1), colour(2), alpha.round() as u8]
        })
        .collect()
}

/// The most pixels a still has: with 4x MSAA colour and depth, the resolve and the readback, about 40 bytes each.
pub const STILL_PIXELS: u64 = 4096 * 4096;

/// Whether a still of this size fits the textures and the readback of the GPU and STILL_PIXELS.
pub fn still_fits((w, h): (u32, u32), (max_side, max_buffer): (u32, u64)) -> bool {
    let side = 1..=max_side;
    side.contains(&w)
        && side.contains(&h)
        && u64::from(w) * u64::from(h) <= STILL_PIXELS
        && u64::from(padded_row(w)) * u64::from(h) <= max_buffer
}

/// The size in device pixels of a still of a `w` by `h` view at `scale`, brought down until its texture fits
/// `max_side`, its padded readback fits `max_buffer` and it holds at most STILL_PIXELS. None when nothing fits.
pub fn still_size(w: f32, h: f32, scale: f32, limits: (u32, u64)) -> Option<(u32, u32)> {
    let (max_side, max_buffer) = limits;
    if !(w >= 1. && h >= 1. && scale > 0.) {
        return None;
    }
    let side = max_side as f32;
    let area = w * h;
    let budget = STILL_PIXELS.min(max_buffer / 4) as f32;
    let mut k = scale.min(side / w).min(side / h).min((budget / area).sqrt());
    for _ in 0..64 {
        let (pw, ph) = ((w * k).round() as u32, (h * k).round() as u32);
        if still_fits((pw, ph), limits) {
            return Some((pw, ph));
        }
        k *= 0.98;
    }
    None
}

impl Viewport {
    /// The picture of what is shown, queued on the GPU, None for an empty model or with no GPU.
    pub fn thumbnail(&mut self) -> Option<Picture> {
        self.with_own_lens(Self::own_thumbnail)
    }

    fn own_thumbnail(&mut self) -> Option<Picture> {
        let cam = camera(self.scene.aabb()?)?;
        // Home cards and versions show the model, not the analysis on screen when it was saved.
        let mut look =
            super::look::Look { zebra: None, body_colors: false, ..super::look::Look::of(&self.win.display) };
        let background = self.win.background;
        self.renderer()?;
        let renderer = self.win.renderer.as_mut()?;
        renderer.set_background(background);
        // Made by itself on open and save, so it never holds the window up for the studio.
        if !renderer.studio_built() {
            look.studio = None;
        }
        let overlay = Overlay { look, edges: true, ..Default::default() };
        let px: Size<DevicePixels> = size(DevicePixels(WIDTH as i32), DevicePixels(HEIGHT as i32));
        Some(renderer.picture(&self.scene, &cam, &overlay, px))
    }

    /// The picture that goes into the file of the open document. None when it would show something else than what is
    /// saved.
    pub fn picture_for_file(&mut self) -> Option<Picture> {
        // A build that failed or was canceled leaves the one before it on screen.
        let built = self.build_seen.built.unwrap_or(0);
        if self.building() || self.session.as_ref().is_some_and(|s| s.sent > built) {
            return None;
        }
        let picture = self.thumbnail()?;
        (!self.win.renderer.as_ref()?.uploading()).then_some(picture)
    }

    /// The view as shown, at `scale` device pixels per pixel, with edges and no hover: FundaCAD 1's
    /// renderStill(1, { edges: true }) behind the Screenshot button. None with no GPU or before the first frame.
    pub fn still(&mut self, scale: f32, accent: u32) -> Option<Picture> {
        let s = self.win.bounds.size;
        let (w, h) = ((s.width.as_f32() * scale).round() as i32, (s.height.as_f32() * scale).round() as i32);
        self.still_of((w, h), false, true, accent)
    }

    /// The still at `w` by `h` device pixels, `clear` with nothing behind it, and without `ground` leaving out the
    /// grid, the origin and the planes.
    pub fn still_of(&mut self, (w, h): (i32, i32), clear: bool, ground: bool, accent: u32) -> Option<Picture> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let mut overlay = self.overlay(accent);
        if !ground {
            (overlay.grid, overlay.sketch_grid, overlay.triad) = Default::default();
            (overlay.datums, overlay.datum_planes) = Default::default();
        }
        overlay.sketches = self.profile_triangles(accent);
        overlay.hover = Default::default();
        overlay.edges = true;
        let background = self.win.background;
        self.renderer()?;
        let renderer = self.win.renderer.as_mut()?;
        let px = size(DevicePixels(w), DevicePixels(h));
        if !clear {
            renderer.set_background(background);
            return Some(renderer.picture(&self.scene, &self.win.camera, &overlay, px));
        }
        if let Some(s) = overlay.look.studio.as_mut() {
            (s.behind, s.bloom) = (false, 0.);
        }
        let [black, white] = [[0; 3], [255; 3]].map(|fill| {
            renderer.set_background(fill);
            renderer.picture(&self.scene, &self.win.camera, &overlay, px)
        });
        renderer.set_background(background);
        Some(black.over_white(white))
    }

    /// Render's Save picture: the view at `scale` times its size or what its frame holds at the frame's size, as large
    /// as the GPU allows, without the grid, the origin, the sketches and the hover, as FundaCAD 1's renderStill. None
    /// with no GPU or before the first frame.
    pub fn render_still(&mut self, scale: f32, accent: u32, edges: bool, references: bool) -> Option<Picture> {
        let s = self.win.bounds.size;
        let (w, h) = (s.width.as_f32(), s.height.as_f32());
        if w < 1. || h < 1. {
            return None;
        }
        let overlay = self.overlay(accent).for_render(edges, references);
        let background = self.win.background;
        self.renderer()?;
        let part = self.picture_size(scale, false)?;
        let whole = self.picture_wanted().map_or(part, |_| picture_frame::whole((w, h), part));
        let renderer = self.win.renderer.as_mut()?;
        renderer.set_background(background);
        let [px, part] = [whole, part].map(|(w, h)| size(DevicePixels(w as i32), DevicePixels(h as i32)));
        Some(renderer.picture_middle(&self.scene, &self.win.camera, &overlay, px, part))
    }

    /// The size Save picture writes at `scale`, as the GPU will allow once it is known.
    pub fn still_size(&self, scale: f32) -> Option<(u32, u32)> {
        let s = self.win.bounds.size;
        still_size(s.width.as_f32(), s.height.as_f32(), scale, self.still_limits())
    }

    pub(super) fn still_limits(&self) -> (u32, u64) {
        self.win.renderer.as_ref().map_or((u32::MAX, u64::MAX), |r| r.picture_limits())
    }

    /// The size a path traced Save picture comes out at `scale`, None while Path traced is not running.
    pub fn traced_size(&self, scale: f32) -> Option<(u32, u32)> {
        let s = self.win.bounds.size;
        super::trace::picture::traced_size(s.width.as_f32(), s.height.as_f32(), scale, self.traced_limit()?)
    }

    /// The largest buffer the tracer binds, None while Path traced is not running.
    pub(super) fn traced_limit(&self) -> Option<u64> {
        if self.win.display.view_mode != super::ViewMode::Pathtraced || !self.win.trace.picture_ready() {
            return None;
        }
        Some(super::trace::worker::worker().status().buffer_limit).filter(|limit| *limit > 0)
    }

    /// How far the path traced picture on screen is, None once it is finished.
    pub fn trace_progress(&self) -> Option<super::trace::progress::Progress> {
        self.win.trace.progress()
    }

    /// The plain look stands in for Realtime while the graphics driver builds it, once after each update.
    pub fn realtime_preparing(&self) -> bool {
        self.win.renderer.as_ref().is_some_and(|r| r.preparing())
    }

    /// Takes Realtime over once it is built, also while the window draws nothing.
    pub fn realtime_ready(&mut self) -> bool {
        self.win.renderer.as_mut().is_none_or(|r| !r.preparing() || r.studio_built())
    }

    /// The first build of the open document is on screen.
    pub fn shows_model(&self) -> bool {
        self.fitted && self.scene.aabb().is_some()
    }
}
