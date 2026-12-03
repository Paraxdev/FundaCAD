use super::{decode, encode, QUALITY};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};

const SIDE: u32 = 128;

// A stand in for a studio render: a slanted gradient lit off centre, a hard highlight, a dark rim and the
// faint grain a denoised trace keeps.
fn studio_like() -> Vec<u8> {
    let mut out = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (fx, fy) = (x as f32 / SIDE as f32, y as f32 / SIDE as f32);
            let d = ((fx - 0.58).powi(2) + (fy - 0.41).powi(2)).sqrt();
            let grain = ((x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)) % 5) as f32 - 2.0;
            let shade = |base: f32, slope: f32| (base + slope * (0.7 * fx + 0.3 * fy) + grain).clamp(0.0, 255.0) as u8;
            let px = if ((fx - 0.37).powi(2) + (fy - 0.33).powi(2)).sqrt() < 0.06 {
                [255, 255, 255]
            } else if (0.34..0.38).contains(&d) {
                [18, 14, 22]
            } else if d < 0.34 {
                [shade(40.0, 150.0), shade(90.0, 110.0), shade(30.0, 60.0)]
            } else {
                [shade(110.0, 30.0), shade(110.0, 30.0), shade(112.0, 30.0)]
            };
            out.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
    }
    out
}

fn png_size(rgba: &[u8]) -> usize {
    let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let mut out = Vec::new();
    PngEncoder::new_with_quality(&mut out, CompressionType::Best, FilterType::Adaptive)
        .write_image(&rgb, SIDE, SIDE, ExtendedColorType::Rgb8)
        .unwrap();
    out.len()
}

fn psnr(a: &[u8], b_bgra: &[u8]) -> f64 {
    let mut sum = 0.0;
    for (p, q) in a.chunks_exact(4).zip(b_bgra.chunks_exact(4)) {
        for (c, d) in [(p[0], q[2]), (p[1], q[1]), (p[2], q[0])] {
            sum += (c as f64 - d as f64).powi(2);
        }
    }
    let mse = sum / (a.len() / 4 * 3) as f64;
    10.0 * (255.0f64 * 255.0 / mse).log10()
}

#[test]
fn jpeg_is_under_half_the_png_and_keeps_the_picture() {
    let src = studio_like();
    let jpeg = encode(&src, SIDE, SIDE).unwrap();
    let frame = decode(&jpeg).unwrap();
    let back = frame.buffer();
    assert_eq!(QUALITY, 85);
    assert_eq!(back.dimensions(), (SIDE, SIDE));
    let png = png_size(&src);
    assert!(jpeg.len() * 2 < png, "jpeg {} bytes, png {png}", jpeg.len());
    let db = psnr(&src, back.as_raw());
    assert!(db >= 35.0, "psnr {db:.1} dB");
}

#[test]
fn decode_gives_bgra_for_gpui() {
    let (w, h) = (24, 16);
    let red: Vec<u8> = (0..w * h).flat_map(|_| [255, 0, 0, 255]).collect();
    let frame = decode(&encode(&red, w, h).unwrap()).unwrap();
    let px = frame.buffer().get_pixel(9, 5).0;
    assert_eq!(frame.buffer().dimensions(), (w, h));
    assert_eq!([px[0] < 8, px[1] < 8, px[2] > 247, px[3] == 255], [true; 4], "{px:?}");
}

#[test]
fn encode_refuses_a_buffer_of_the_wrong_length() {
    let px = |n: usize| vec![90u8; n];
    assert!(encode(&px(12 * 7 * 4), 12, 7).is_ok());
    assert!(encode(&px(12 * 7 * 4 - 1), 12, 7).is_err());
    assert!(encode(&px(12 * 7 * 4 + 4), 12, 7).is_err());
    assert!(encode(&px(12 * 7 * 3), 12, 7).is_err());
    assert!(encode(&[], 0, 0).is_err());
}

#[test]
fn garbage_is_an_error_not_a_panic() {
    let png_magic = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 13];
    let half_header = [0xff, 0xd8, 0xff, 0xe0, 0x00];
    for bytes in [&b""[..], &b"not a picture at all"[..], &png_magic[..], &half_header[..]] {
        assert!(decode(bytes).is_err(), "{bytes:?}");
    }
}

#[test]
fn decode_refuses_a_picture_past_the_side_limit() {
    let wide = |w: u32| encode(&vec![120u8; (w * 8 * 4) as usize], w, 8).unwrap();
    assert!(decode(&wide(512)).is_ok());
    assert!(decode(&wide(513)).is_err());
}
