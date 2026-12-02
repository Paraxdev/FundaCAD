//! Home's card picture of the open document, drawn offscreen by the viewport's renderer as FundaCAD 1's
//! renderThumbnail: the whole model from the home corner, framed to the picture, edges on and no overlays.

#[cfg(test)]
#[path = "thumbnail_tests.rs"]
mod tests;

use glam::Vec3;
use gpui::{size, DevicePixels, Size};

use super::camera::Camera;
use super::renderer::{Overlay, Picture};
use super::Viewport;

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

impl Viewport {
    /// The picture of what is shown, queued on the GPU, None for an empty model or with no GPU.
    pub fn thumbnail(&mut self) -> Option<Picture> {
        let cam = camera(self.scene.aabb()?)?;
        // Home cards and versions show the model, not the analysis on screen when it was saved.
        let look = super::look::Look { zebra: false, body_colors: false, ..super::look::Look::of(&self.display) };
        let overlay = Overlay { look, edges: true, ..Default::default() };
        let background = self.background;
        self.renderer()?;
        let renderer = self.renderer.as_mut()?;
        renderer.set_background(background);
        let px: Size<DevicePixels> = size(DevicePixels(WIDTH as i32), DevicePixels(HEIGHT as i32));
        Some(renderer.picture(&self.scene, &cam, &overlay, px))
    }

    /// The view as shown, at `scale` device pixels per pixel, with edges and no hover: FundaCAD 1's
    /// renderStill(1, { edges: true }) behind the Screenshot button. None with no GPU or before the first frame.
    pub fn still(&mut self, scale: f32, accent: u32) -> Option<Picture> {
        let s = self.bounds.size;
        let (w, h) = ((s.width.as_f32() * scale).round() as i32, (s.height.as_f32() * scale).round() as i32);
        if w <= 0 || h <= 0 {
            return None;
        }
        let mut overlay = self.overlay(accent);
        overlay.sketches = self.profile_triangles(accent);
        overlay.hover = Default::default();
        overlay.edges = true;
        let background = self.background;
        self.renderer()?;
        let renderer = self.renderer.as_mut()?;
        renderer.set_background(background);
        Some(renderer.picture(&self.scene, &self.camera, &overlay, size(DevicePixels(w), DevicePixels(h))))
    }

    /// The first build of the open document is on screen.
    pub fn shows_model(&self) -> bool {
        self.fitted && self.scene.aabb().is_some()
    }
}
