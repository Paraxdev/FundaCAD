//! Previews are stored as baseline JPEG: the studio backdrop is opaque, so no alpha is kept.

#[cfg(test)]
#[path = "codec_tests.rs"]
mod tests;

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, Frame, ImageFormat, ImageReader, Limits, RgbaImage};

// Measured on the starter library: about 4x smaller than the best PNG with no visible blocking on chrome or glass,
// q80 rings round highlights, q90 costs about a quarter more for no visible gain.
pub const QUALITY: u8 = 85;
const MAX_SIDE: u32 = 512;

pub fn encode(rgba: &[u8], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let want = w as usize * h as usize * 4;
    if w == 0 || h == 0 || rgba.len() != want {
        return Err(format!("preview of {w} x {h} needs {want} bytes, got {}", rgba.len()));
    }
    let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, QUALITY)
        .encode(&rgb, w, h, ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// The picture in GPUI's BGRA order.
pub fn decode(bytes: &[u8]) -> Result<Frame, String> {
    std::panic::catch_unwind(|| decode_unguarded(bytes))
        .unwrap_or_else(|_| Err("preview could not be decoded: the decoder failed".into()))
}

fn decode_unguarded(bytes: &[u8]) -> Result<Frame, String> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    reader.limits(limits);
    Ok(bgra(reader.decode().map_err(|e| format!("preview could not be decoded: {e}"))?.into_rgba8()))
}

/// RGBA rows as a picture, None when they are not `w` by `h`.
pub fn frame(rgba: Vec<u8>, w: u32, h: u32) -> Option<Frame> {
    RgbaImage::from_raw(w, h, rgba).map(bgra)
}

fn bgra(mut rgba: RgbaImage) -> Frame {
    for px in rgba.pixels_mut() {
        px.0.swap(0, 2);
    }
    Frame::new(rgba)
}
