//! The FundaCAD denoise on a made up picture: two flat faces side by side with noise on each.

mod common;

use fundacad_tracer::denoise::{self, Input};
use fundacad_tracer::funda::{Gpu, Options};
use fundacad_tracer::{Engine, Quality, TracerOptions, Tuning};

const W: usize = 64;
const H: usize = 48;
const SAMPLES: u32 = 16;
const LEFT: f32 = 0.2;
const RIGHT: f32 = 0.8;

fn noise(i: usize) -> f32 {
    let mut x = (i as u32).wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65535.0 - 0.5
}

fn picture() -> Input {
    let n = W * H;
    let var_mean = 0.2f32 * 0.2 / 12.0;
    let mut color = Vec::with_capacity(n * 3);
    let mut surface = Vec::with_capacity(n);
    for i in 0..n {
        let left = i % W < W / 2;
        let c = if left { LEFT } else { RIGHT } + 0.2 * noise(i);
        color.extend([c; 3]);
        let id = if left { 8_388_608.0 + 4.0 } else { 8_388_608.0 + 8.0 };
        surface.push([id, id, 1.0, c * c + var_mean * SAMPLES as f32]);
    }
    Input {
        width: W,
        height: H,
        color,
        albedo: vec![0.5; n * 3],
        normal: [0.0, 0.0, 1.0].repeat(n),
        depth: vec![5.0; n],
        samples: SAMPLES,
        surface: Some(surface),
        gpu: None,
    }
}

fn mean_of(img: &[f32], cols: std::ops::Range<usize>) -> f32 {
    let mut sum = 0.0;
    let mut k = 0;
    for y in 0..H {
        for x in cols.clone() {
            sum += img[(y * W + x) * 3];
            k += 1;
        }
    }
    sum / k as f32
}

fn spread(img: &[f32], cols: std::ops::Range<usize>) -> f32 {
    let m = mean_of(img, cols.clone());
    let mut sum = 0.0;
    let mut k = 0;
    for y in 0..H {
        for x in cols.clone() {
            sum += (img[(y * W + x) * 3] - m).powi(2);
            k += 1;
        }
    }
    (sum / k as f32).sqrt()
}

fn denoiser(full: bool) -> Option<std::sync::Arc<Gpu>> {
    let opts = TracerOptions { full, ..Default::default() };
    let t = match common::tracer(opts) {
        Ok(t) => t,
        Err(e) => {
            println!("skipped, no adapter: {e}");
            return None;
        }
    };
    let gpu = t.denoise_input_now().gpu;
    if gpu.is_none() {
        println!("skipped, the device built no FundaCAD denoise");
    }
    gpu
}

#[test]
fn flat_noise_keeps_its_mean_and_the_face_edge_stays_sharp() {
    let Some(gpu) = denoiser(false) else { return };
    let input = picture();
    let out = gpu.denoise(&input, Quality::Standard, Options::default()).expect("the denoise runs");
    assert_eq!(out.len(), W * H * 3);
    for (cols, want) in [(0..W / 2, LEFT), (W / 2..W, RIGHT)] {
        let m = mean_of(&out, cols.clone());
        assert!((m - want).abs() < 0.02, "the mean moved from {want} to {m}");
        let (before, after) = (spread(&input.color, cols.clone()), spread(&out, cols));
        assert!(after < before * 0.5, "the noise only went from {before} to {after}");
    }
    // The columns either side of the edge keep their own face's brightness.
    let (l, r) = (mean_of(&out, W / 2 - 1..W / 2), mean_of(&out, W / 2..W / 2 + 1));
    assert!((l - LEFT).abs() < 0.04 && (r - RIGHT).abs() < 0.04, "the edge bled: {l} | {r}");
}

#[test]
fn rough_glass_keeps_no_patches_of_its_strong_noise() {
    let Some(gpu) = denoiser(false) else { return };
    let mut input = picture();
    let rare = |i: usize| 0.1 + (noise(i) + 0.5).powi(8);
    input.color = (0..W * H).flat_map(|i| [rare(i); 3]).collect();
    let mut left = |id: f32| {
        for (i, s) in input.surface.as_mut().unwrap().iter_mut().enumerate() {
            *s = [id, id, 1.0, rare(i).powi(2) + 0.0465 * SAMPLES as f32];
        }
        spread(&gpu.denoise(&input, Quality::Standard, Options::default()).expect("the denoise runs"), 0..W)
    };
    let (solid, glass) = (left(8_388_612.0), left(8_388_613.0));
    assert!(glass < 0.7 * solid, "{glass} on rough glass, {solid} on a solid");
}

#[test]
fn half_floats_denoise_like_full_ones() {
    let (Some(half), Some(full)) = (denoiser(false), denoiser(true)) else { return };
    let mut input = picture();
    // A dim part and one far brighter than white, where a half float has its coarsest steps.
    for (i, c) in input.color.iter_mut().enumerate() {
        *c *= [0.01, 1.0, 40.0][i / 3 / W / (H / 3)];
    }
    for (i, s) in input.surface.as_mut().unwrap().iter_mut().enumerate() {
        s[3] *= [0.0001, 1.0, 1600.0][i / W / (H / 3)];
    }
    for quality in [Quality::Standard, Quality::High] {
        let a = half.denoise(&input, quality, Options::default()).expect("the half denoise runs");
        let b = full.denoise(&input, quality, Options::default()).expect("the full denoise runs");
        for (i, (a, b)) in a.iter().zip(&b).enumerate() {
            assert!((a - b).abs() <= 0.01 * b.abs() + 1e-4, "{quality:?} at {i}: {a} for {b}");
        }
    }
}

#[test]
fn a_nearly_black_pattern_gets_no_specks() {
    let mut input = picture();
    let n = W * H;
    input.albedo = (0..n).flat_map(|i| [if i / 3 % 2 == 0 { 0.017 } else { 0.023 }; 3]).collect();
    input.color = (0..n).flat_map(|i| [0.05 + 0.01 * noise(i); 3]).collect();
    for (i, s) in input.surface.as_mut().unwrap().iter_mut().enumerate() {
        (s[0], s[1], s[3]) = (8_388_612.0, 8_388_612.0, input.color[i * 3].powi(2) + 1e-5 * SAMPLES as f32);
    }
    let filter = Tuning { engine: Engine::Filter, ..Default::default() };
    let mut runs = vec![denoise::run(&input, Quality::Standard, filter).0];
    if let Some(gpu) = denoiser(false) {
        runs.push(gpu.denoise(&input, Quality::Standard, Options::default()).expect("the denoise runs"));
    }
    for out in runs {
        let (lo, hi) = out.iter().fold((f32::MAX, 0f32), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
        assert!(lo > 0.03 && hi < 0.08, "0.05 all over became {lo} to {hi}");
    }
}

#[test]
fn a_thin_outline_against_a_bright_sky_gets_no_dots() {
    let Some(gpu) = denoiser(false) else { return };
    let mut input = picture();
    let (sky, body) = (0.0, 8_388_612.0);
    let of = |x: usize, share: f32| if x == W / 2 { share } else { 0.0 };
    for i in 0..W * H {
        // One column is half a dark bar and half sky, and which of them its first sample met is chance.
        let bar = of(i % W, 0.5 + 0.1 * noise(i));
        let first = if noise(i + 7) > 0.0 { (body, sky, bar) } else { (sky, body, 1.0 - bar) };
        let (a, b, share) = if bar > 0.0 { first } else { (sky, sky, 1.0) };
        let c = bar * 0.01 + (1.0 - bar) * 0.9;
        input.color[i * 3..i * 3 + 3].fill(c);
        input.albedo[i * 3..i * 3 + 3].fill(bar * 0.05 + (1.0 - bar) * 0.9);
        input.surface.as_mut().unwrap()[i] = [a, b, share, bar * 1e-4 + (1.0 - bar) * 0.81];
    }
    let out = gpu.denoise(&input, Quality::Standard, Options::default()).expect("the denoise runs");
    for y in 0..H {
        let (raw, c) = (input.color[(y * W + W / 2) * 3], out[(y * W + W / 2) * 3]);
        assert!((raw - c).abs() < 0.08, "row {y} went from {raw} to {c}");
    }
}
