//! The smaller copies of a picture the texture samples when the image is shown small, so a photo seen from afar does
//! not shimmer. Each halves the last with a box filter in linear light, weighted by alpha so a transparent pixel's
//! colour does not bleed into its neighbours.

use std::sync::OnceLock;

use super::decode::Rgba;

fn to_linear() -> &'static [f32; 256] {
    static T: OnceLock<[f32; 256]> = OnceLock::new();
    T.get_or_init(|| {
        std::array::from_fn(|i| {
            let c = i as f32 / 255.0;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
    })
}

const ENCODE_STEPS: usize = 4096;

fn to_srgb() -> &'static [u8] {
    static T: OnceLock<Vec<u8>> = OnceLock::new();
    T.get_or_init(|| {
        (0..=ENCODE_STEPS)
            .map(|i| {
                let l = i as f32 / ENCODE_STEPS as f32;
                let c = if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
                (c * 255.0).round().clamp(0.0, 255.0) as u8
            })
            .collect()
    })
}

fn encode(l: f32) -> u8 {
    to_srgb()[(l.clamp(0.0, 1.0) * ENCODE_STEPS as f32).round() as usize]
}

/// The next level down: half each side, rounded down, never below one pixel.
pub fn half(src: &Rgba) -> Rgba {
    let (lin, w, h) = (to_linear(), src.width as usize, src.height as usize);
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut data = vec![0u8; nw * nh * 4];
    for y in 0..nh {
        for x in 0..nw {
            let mut sum = [0f32; 3];
            let (mut alpha, mut n) = (0f32, 0f32);
            for sy in [2 * y, 2 * y + 1] {
                for sx in [2 * x, 2 * x + 1] {
                    let i = (sy.min(h - 1) * w + sx.min(w - 1)) * 4;
                    let a = src.data[i + 3] as f32 / 255.0;
                    for (c, s) in sum.iter_mut().enumerate() {
                        *s += lin[src.data[i + c] as usize] * a;
                    }
                    alpha += a;
                    n += 1.0;
                }
            }
            let o = (y * nw + x) * 4;
            if alpha > 0.0 {
                for c in 0..3 {
                    data[o + c] = encode(sum[c] / alpha);
                }
            }
            data[o + 3] = (alpha / n * 255.0).round() as u8;
        }
    }
    Rgba { width: nw as u32, height: nh as u32, data, mips: Vec::new() }
}

/// Every level below `base` down to one pixel.
pub fn chain(base: &Rgba) -> Vec<Rgba> {
    let mut out: Vec<Rgba> = Vec::new();
    while let Some(last) = out.last().or(Some(base)).filter(|l| l.width > 1 || l.height > 1) {
        let next = half(last);
        out.push(next);
    }
    out
}
