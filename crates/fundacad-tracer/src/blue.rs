//! A tileable blue noise texture by void and cluster, which shifts each pixel's sample sequence so neighbours take
//! different strata: what is left of the noise then sits at high frequencies, where the denoise takes it out,
//! instead of white noise whose low band survives every filter as blotches.

use std::sync::OnceLock;

pub const SIZE: usize = 64;
const N: usize = SIZE * SIZE;
const SIGMA: f32 = 1.9;

/// Four independent tiles as rgba, each a permutation of (rank + 0.5) / N.
pub fn tiles() -> &'static [[f32; 4]] {
    static T: OnceLock<Vec<[f32; 4]>> = OnceLock::new();
    T.get_or_init(|| {
        let chans: Vec<Vec<f32>> =
            (0..4).map(|k| tile(0x9e37_79b9 ^ (k as u32 + 1).wrapping_mul(0x85eb_ca6b))).collect();
        (0..N).map(|i| [chans[0][i], chans[1][i], chans[2][i], chans[3][i]]).collect()
    })
}

/// One tile, ranks spread so every threshold of it is evenly spaced points.
pub fn tile(seed: u32) -> Vec<f32> {
    let mut kernel = vec![0.0f32; N];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let d = |a: usize| a.min(SIZE - a) as f32;
            kernel[y * SIZE + x] = (-(d(x).powi(2) + d(y).powi(2)) / (2.0 * SIGMA * SIGMA)).exp();
        }
    }
    let mut energy = vec![0.0f32; N];
    let mut on = vec![false; N];
    let splat = |energy: &mut [f32], p: usize, s: f32| {
        let (px, py) = (p % SIZE, p / SIZE);
        for y in 0..SIZE {
            let ky = ((y + SIZE - py) % SIZE) * SIZE;
            for x in 0..SIZE {
                energy[y * SIZE + x] += s * kernel[ky + (x + SIZE - px) % SIZE];
            }
        }
    };
    let pick = |energy: &[f32], on: &[bool], want: bool, most: bool| -> usize {
        let mut best = usize::MAX;
        for i in 0..N {
            if on[i] != want {
                continue;
            }
            if best == usize::MAX || if most { energy[i] > energy[best] } else { energy[i] < energy[best] } {
                best = i;
            }
        }
        best
    };
    let mut s = seed.max(1);
    let mut next = || {
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        s
    };
    let start = N / 10;
    let mut placed = 0;
    while placed < start {
        let p = next() as usize % N;
        if !on[p] {
            on[p] = true;
            splat(&mut energy, p, 1.0);
            placed += 1;
        }
    }
    // Moves the tightest cluster into the largest void until they meet.
    loop {
        let c = pick(&energy, &on, true, true);
        on[c] = false;
        splat(&mut energy, c, -1.0);
        let v = pick(&energy, &on, false, false);
        on[v] = true;
        splat(&mut energy, v, 1.0);
        if v == c {
            break;
        }
    }
    let mut rank = vec![0usize; N];
    let (keep_on, keep_e) = (on.clone(), energy.clone());
    for r in (0..start).rev() {
        let c = pick(&energy, &on, true, true);
        on[c] = false;
        splat(&mut energy, c, -1.0);
        rank[c] = r;
    }
    let (mut on, mut energy) = (keep_on, keep_e);
    for r in start..N {
        let v = pick(&energy, &on, false, false);
        on[v] = true;
        splat(&mut energy, v, 1.0);
        rank[v] = r;
    }
    rank.iter().map(|&r| (r as f32 + 0.5) / N as f32).collect()
}

/// The texture the trace kernel reads the tiles from.
pub fn texture(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let size = wgpu::Extent3d { width: SIZE as u32, height: SIZE as u32, depth_or_array_layers: 1 };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("tracer-blue-noise"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let t = tiles();
    queue.write_texture(
        tex.as_image_copy(),
        crate::gpu::bytes(t),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SIZE as u32 * 16), rows_per_image: None },
        size,
    );
    tex.create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Thresholding the tile at any level leaves points with no two close together, unlike white noise.
    #[test]
    fn every_threshold_is_evenly_spread() {
        let t = tile(7);
        let mut sorted = t.clone();
        sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert!(sorted.windows(2).all(|w| w[0] < w[1]), "each value appears once");
        // Above a half the points left out are the sparse set.
        for level in [0.05, 0.1, 0.25, 0.75, 0.9, 0.95] {
            let pick = |v: f32| if level < 0.5 { v < level } else { v >= level };
            let on: Vec<usize> = (0..N).filter(|&i| pick(t[i])).collect();
            let close = on
                .iter()
                .filter(|&&i| {
                    let (x, y) = ((i % SIZE) as i32, (i / SIZE) as i32);
                    [(1, 0), (0, 1), (-1, 0), (0, -1)].iter().any(|(dx, dy)| {
                        let j = ((y + dy).rem_euclid(SIZE as i32) * SIZE as i32 + (x + dx).rem_euclid(SIZE as i32))
                            as usize;
                        pick(t[j])
                    })
                })
                .count() as f32
                / on.len() as f32;
            // White noise has a neighbour on of 1 - (1 - share)^4 of its points.
            let share = on.len() as f32 / N as f32;
            let white = 1.0 - (1.0 - share).powi(4);
            assert!(close < white * 0.8, "at {level}: {close:.2} of points touch another, white noise {white:.2}");
        }
    }
}
