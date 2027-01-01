use fundacad_tracer::atrous::filter;
use fundacad_tracer::denoise::Input;

fn flat(w: usize, h: usize, noise: bool) -> Input {
    let mut color = Vec::new();
    let mut seed = 12345u32;
    for _ in 0..w * h {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let v = if noise { 0.1 + 0.8 * (seed >> 8) as f32 / (1u32 << 24) as f32 } else { 0.5 };
        color.extend([v, v, v]);
    }
    Input {
        width: w,
        height: h,
        color,
        albedo: vec![0.5; w * h * 3],
        normal: [0.0, 0.0, 1.0].repeat(w * h),
        depth: vec![5.0; w * h],
        samples: 64,
        surface: None,
        gpu: None,
    }
}

#[test]
fn a_flat_surface_keeps_its_colour() {
    let out = filter(&flat(16, 12, false), 64);
    assert!(out.iter().all(|v| (v - 0.5).abs() < 1e-4), "{:?}", &out[..6]);
}

#[test]
fn noise_on_one_surface_is_smoothed_toward_its_mean() {
    let input = flat(32, 32, true);
    let out = filter(&input, 64);
    let rms = |v: &[f32]| (v.iter().map(|x| (x - 0.5) * (x - 0.5)).sum::<f32>() / v.len() as f32).sqrt();
    assert!(rms(&out) < rms(&input.color) * 0.5, "rms {} from {}", rms(&out), rms(&input.color));
}

#[test]
fn the_background_stays_as_traced() {
    let mut input = flat(16, 16, true);
    input.depth = vec![0.0; 16 * 16];
    assert_eq!(filter(&input, 64), input.color);
}

/// A noisy wall above a clean pane with an edge behind it, which neither depth nor normal knows of.
#[test]
fn an_edge_seen_through_glass_stays_sharp() {
    let (w, h) = (64, 48);
    let mut input = flat(w, h, true);
    let (wall, pane) = (8_388_608.0, 8_388_609.0);
    let mut surface = Vec::new();
    for i in 0..w * h {
        if i / w >= 24 {
            let v = if i % w < 32 { 0.4 } else { 0.5 };
            input.color[i * 3..i * 3 + 3].fill(v);
            surface.push([pane, pane, 1.0, v * v]);
        } else {
            surface.push([wall, wall, 1.0, 1.0]);
        }
    }
    input.surface = Some(surface);
    let out = filter(&input, 64);
    for x in [2, 30, 31, 32, 33, 60] {
        let i = (36 * w + x) * 3;
        assert!((out[i] - input.color[i]).abs() < 0.005, "{x}: {} from {}", out[i], input.color[i]);
    }
}

/// Two faces at one depth with a column of pixels between them that saw both.
#[test]
fn a_pixel_that_saw_two_faces_stays_as_traced_unless_all_round_it_did_too() {
    let (w, h) = (32, 16);
    for edge_only in [true, false] {
        let mut input = flat(w, h, true);
        input.surface = Some(vec![[8_388_608.0, 8_388_610.0, 0.5, 1.0]; w * h]);
        if edge_only {
            for i in (0..w * h).filter(|i| i % w != 16) {
                input.surface.as_mut().unwrap()[i][2] = 1.0;
            }
        }
        let out = filter(&input, 64);
        let kept = (0..h).all(|y| out[(y * w + 16) * 3] == input.color[(y * w + 16) * 3]);
        assert_eq!(kept, edge_only);
    }
}
