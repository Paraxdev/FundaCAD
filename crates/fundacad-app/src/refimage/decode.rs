//! The picture's pixels for the texture, cut to `MAX_TEXTURE` a side: a 12 MP photo is a 48 MB texture, the file keeps
//! every pixel, the view does not need them.

use std::io::Cursor;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder as _, ImageFormat, ImageReader, Limits};

use super::Refusal;

pub const MAX_TEXTURE: u32 = 4096;
/// A picture claiming more pixels than this is refused before it is decoded.
const MAX_PIXELS: u64 = 120_000_000;

#[derive(PartialEq, Eq)]
pub struct Rgba {
    pub width: u32,
    pub height: u32,
    /// sRGB, four bytes a pixel, rows top first.
    pub data: Vec<u8>,
    /// The smaller levels for the texture, half a side each down to one pixel. Empty on a level itself.
    pub mips: Vec<Rgba>,
}

impl std::fmt::Debug for Rgba {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Rgba({}x{})", self.width, self.height)
    }
}

fn reader(bytes: &[u8]) -> Result<ImageReader<Cursor<&[u8]>>, Refusal> {
    let format = match super::sniff(bytes) {
        Some("image/png") => ImageFormat::Png,
        Some("image/webp") => ImageFormat::WebP,
        Some(_) => ImageFormat::Jpeg,
        None => return Err(Refusal::Type),
    };
    let mut r = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_alloc = Some(MAX_PIXELS * 4);
    r.limits(limits);
    Ok(r)
}

/// The picture's size in pixels, read from its header.
pub fn size(bytes: &[u8]) -> Result<[u32; 2], Refusal> {
    let (w, h) = reader(bytes)?.into_dimensions().map_err(|_| Refusal::Unreadable)?;
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err(Refusal::Unreadable);
    }
    Ok([w, h])
}

/// How the camera was held, as its file says.
fn orientation(bytes: &[u8]) -> Orientation {
    let read = || reader(bytes).ok()?.into_decoder().ok()?.orientation().ok();
    read().unwrap_or(Orientation::NoTransforms)
}

fn upright([w, h]: [u32; 2], held: Orientation) -> [u32; 2] {
    use Orientation::{Rotate270, Rotate270FlipH, Rotate90, Rotate90FlipH};
    if matches!(held, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH) {
        [h, w]
    } else {
        [w, h]
    }
}

/// The size of the picture as a viewer shows it, turned the way the camera was held.
pub fn photo_size(bytes: &[u8]) -> Result<[u32; 2], Refusal> {
    std::panic::catch_unwind(|| Ok(upright(size(bytes)?, orientation(bytes)))).unwrap_or(Err(Refusal::Unreadable))
}

/// The pixels of a reference image. Entries from before `upright` hold the size the file stores, and FundaCAD 1's the
/// turned one, so theirs is turned only where that size tells.
pub fn photo(bytes: &[u8], marked: bool, px: [u32; 2]) -> Result<Rgba, Refusal> {
    std::panic::catch_unwind(|| {
        let (stored, held) = (size(bytes)?, orientation(bytes));
        let turned = upright(stored, held);
        decoded(bytes, if marked || (px != stored && px == turned) { held } else { Orientation::NoTransforms })
    })
    .unwrap_or(Err(Refusal::Unreadable))
}

/// The file written again with its pixels the way the camera was held, none when they already are. For a picture a
/// material names by its hash alone, which has no place for how it was held.
pub fn turned(bytes: &[u8]) -> Result<Option<Vec<u8>>, Refusal> {
    std::panic::catch_unwind(|| {
        let held = orientation(bytes);
        if held == Orientation::NoTransforms {
            return Ok(None);
        }
        let read = reader(bytes)?;
        let format = read.format();
        let mut img = read.decode().map_err(|_| Refusal::Unreadable)?;
        img.apply_orientation(held);
        let mut out = Cursor::new(Vec::new());
        let written = if format == Some(ImageFormat::Jpeg) {
            let rgb = DynamicImage::ImageRgb8(img.into_rgb8());
            rgb.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 95))
        } else {
            img.write_to(&mut out, ImageFormat::Png)
        };
        written.map_err(|_| Refusal::Unreadable)?;
        let out = out.into_inner();
        if out.len() as u64 > super::MAX_BYTES {
            return Err(Refusal::TooLarge);
        }
        Ok(Some(out))
    })
    .unwrap_or(Err(Refusal::Unreadable))
}

/// A decoder panic on a hostile file is a refusal, not a crash of the thread that decodes it.
pub fn pixels(bytes: &[u8]) -> Result<Rgba, Refusal> {
    std::panic::catch_unwind(|| decoded(bytes, Orientation::NoTransforms)).unwrap_or(Err(Refusal::Unreadable))
}

fn decoded(bytes: &[u8], held: Orientation) -> Result<Rgba, Refusal> {
    size(bytes)?;
    let img = reader(bytes)?.decode().map_err(|_| Refusal::Unreadable)?;
    let (w, h) = fit(img.width(), img.height());
    let mut img: DynamicImage = if (w, h) == (img.width(), img.height()) {
        img
    } else {
        img.resize_exact(w, h, image::imageops::FilterType::Triangle)
    };
    img.apply_orientation(held);
    let mut out =
        Rgba { width: img.width(), height: img.height(), data: img.into_rgba8().into_raw(), mips: Vec::new() };
    out.mips = super::mips::chain(&out);
    Ok(out)
}

/// The texture size for a picture of `w` by `h`, the same aspect within `MAX_TEXTURE`.
pub fn fit(w: u32, h: u32) -> (u32, u32) {
    let k = (MAX_TEXTURE as f64 / w.max(h).max(1) as f64).min(1.0);
    let side = |n: u32| ((n as f64 * k).round() as u32).max(1);
    (side(w), side(h))
}
