use std::io::Cursor;

use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use windows::Win32::Foundation::E_FAIL;
use windows::Win32::Graphics::Gdi::{CreateDIBSection, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP};
use windows_core::Result;

const MAX_SIDE: u32 = 2048;
const MAX_MEMORY: u64 = 64 << 20;

/// The picture with neither side over `size`, never larger than it is. The caller deletes the bitmap.
pub fn fitted(jpeg: &[u8], size: u32) -> Result<HBITMAP> {
    let img = decode(jpeg).ok_or(E_FAIL)?;
    let img = if img.width() > size || img.height() > size { img.thumbnail(size, size) } else { img };
    let bgra: Vec<u8> = img.to_rgb8().pixels().flat_map(|p| [p[2], p[1], p[0], 255]).collect();
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: img.width() as i32,
            // Negative for rows from the top down.
            biHeight: -(img.height() as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    // SAFETY: a section of this size holds exactly four bytes a pixel, rows of 32 bits have no padding.
    unsafe {
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast(), bgra.len());
        Ok(bitmap)
    }
}

fn decode(jpeg: &[u8]) -> Option<DynamicImage> {
    let mut limits = Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(MAX_SIDE), Some(MAX_SIDE));
    limits.max_alloc = Some(MAX_MEMORY);
    let mut reader = ImageReader::with_format(Cursor::new(jpeg), ImageFormat::Jpeg);
    reader.limits(limits);
    reader.decode().ok()
}
