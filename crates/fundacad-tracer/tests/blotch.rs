//! The noise the denoise is handed: blue across pixels so no low frequency blotch survives the filter, and with
//! adaptive sampling more samples where the noise is.

mod common;

use fundacad_tracer::{BodyDesc, Camera, Look, PageMaterial, Quality, Tracer, TracerOptions};

const W: u32 = 96;
const H: u32 = 64;

fn body(id: &str, z: f32, color: [f32; 3]) -> BodyDesc {
    let mut matrix = [0.0; 16];
    for k in 0..4 {
        matrix[k * 5] = 1.0;
    }
    matrix[14] = z;
    BodyDesc {
        id: id.into(),
        key: format!("{id}.1"),
        matrix,
        visible: true,
        materials: vec![PageMaterial { color: Some(color), roughness: Some(1.0), ..Default::default() }],
        ..Default::default()
    }
}

/// A matte green block on a flat matte floor under a sky and a sun.
fn scene(cap: u32) -> Option<Tracer> {
    let mut t = match common::tracer(TracerOptions { software: true, ..Default::default() }) {
        Ok(t) => t,
        Err(e) => {
            println!("skipped, no GPU adapter: {e}");
            return None;
        }
    };
    t.resize(W, H);
    t.set_cap(cap);
    t.set_camera(Camera {
        eye: [3.0, -5.0, 3.0],
        target: [0.0, 0.0, 0.3],
        up: [0.0, 0.0, 1.0],
        fov: 40.0,
        ..Default::default()
    });
    t.set_look(Look {
        sky_top: [0.7, 0.75, 0.8],
        sky_bottom: [0.15; 3],
        sun_dir: [-0.5, -0.6, 0.8],
        sun_color: [1.2; 3],
        exposure: 1.2,
        ..Look::default()
    });
    for key in t.set_bodies(vec![body("part", 0.4, [0.12, 0.42, 0.14]), body("floor", 0.0, [0.3; 3])]) {
        let m = if key.starts_with("part") { common::cuboid(1.0, 0.7, 0.4) } else { common::floor(20.0) };
        t.add_mesh(&key, m);
    }
    t.apply();
    t.set_denoise(Quality::Standard);
    Some(t)
}

fn lum(c: &[f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

#[test]
fn one_sample_noise_is_blue_so_little_is_left_at_low_frequencies() {
    let Some(mut r) = scene(1024) else { return };
    r.render_samples(1024);
    let reference = r.read_hdr();
    let input = r.denoise_input_now();
    drop(r);
    let surf = input.surface.unwrap();
    let mask: Vec<bool> = (0..reference.len()).map(|i| input.depth[i] > 0.0 && surf[i][2] >= 1.0).collect();
    let mut t = scene(1).unwrap();
    t.render_samples(1);
    let e: Vec<f32> = t.read_hdr().iter().zip(&reference).map(|(a, b)| lum(a) - lum(b)).collect();
    let low = common::masked_blur(&e, &mask, W as usize, H as usize, 4);
    let var = |v: &[f32]| {
        let s: Vec<f64> = v.iter().zip(&mask).filter(|(_, m)| **m).map(|(x, _)| *x as f64).collect();
        let m = s.iter().sum::<f64>() / s.len() as f64;
        s.iter().map(|x| (x - m).powi(2)).sum::<f64>() / s.len() as f64
    };
    // White noise keeps sum k^2 of its variance through the two box passes per axis.
    let kk = (0..19).map(|d: i32| ((9 - (d - 9).abs()) as f64 / 81.0).powi(2)).sum::<f64>().powi(2);
    let ratio = var(&low) / (var(&e) * kk);
    println!("low frequency share of the 1 spp noise against white noise: {ratio:.2}");
    // White noise per pixel measured 1.1 on the lab scene, the blue noise sequence 0.3.
    assert!(ratio < 0.6, "the noise is not blue: {ratio:.2} of white noise's low band");
}

#[test]
fn adaptive_sampling_spends_more_where_the_noise_is() {
    let Some(mut t) = scene(64) else { return };
    t.set_adaptive(true);
    t.render_samples(64);
    let counts = t.read_counts();
    // The spread per sample from the guides, which the denoise input scales on a thinned tile.
    let (aov, hdr) = (t.read_aovs(), t.read_hdr());
    let e2 = 1.2f32 * 1.2;
    let noise: Vec<f32> = (0..counts.len())
        .map(|i| {
            let l = lum(&hdr[i]);
            (aov[i * 3 + 2][3] * e2 - l * l).max(0.0).sqrt() / (l + 0.02)
        })
        .collect();
    let mut order: Vec<usize> = (0..counts.len()).collect();
    order.sort_by(|a, b| noise[*a].partial_cmp(&noise[*b]).unwrap());
    let q = order.len() / 4;
    let mean = |ix: &[usize]| ix.iter().map(|&i| counts[i]).sum::<f32>() / ix.len() as f32;
    let (quiet, loud) = (mean(&order[..q]), mean(&order[order.len() - q..]));
    println!("mean samples: quietest quarter {quiet:.1}, noisiest quarter {loud:.1} of 64");
    assert!(loud > quiet * 1.3, "adaptive sampling did not favour the noisy pixels: {quiet:.1} vs {loud:.1}");
    assert!(counts.iter().all(|&c| c >= 8.0), "every pixel takes the first samples");

    let mut plain = scene(16).unwrap();
    plain.render_samples(16);
    assert!(plain.read_counts().iter().all(|&c| c == 16.0), "without it every pixel takes every sample");
}

#[test]
fn adaptive_sampling_keeps_the_mean() {
    let Some(mut long) = scene(1024) else { return };
    long.render_samples(1024);
    let reference = long.read_hdr();
    drop(long);
    let mut plain = scene(64).unwrap();
    plain.render_samples(64);
    let plain = plain.read_hdr();
    let mut t = scene(64).unwrap();
    t.set_adaptive(true);
    t.render_samples(64);
    let counts = t.read_counts();
    let adaptive = t.read_hdr();
    // The thinned pixels are where a stopping rule would bias the mean, the quiet ones it stops early.
    let thinned: Vec<usize> = (0..counts.len()).filter(|&i| counts[i] < 48.0).collect();
    assert!(thinned.len() > counts.len() / 8, "too few pixels thinned to judge: {}", thinned.len());
    let mean = |img: &[[f32; 3]]| thinned.iter().map(|&i| lum(&img[i]) as f64).sum::<f64>() / thinned.len() as f64;
    let (r, p, a) = (mean(&reference), mean(&plain), mean(&adaptive));
    println!(
        "mean luminance over {} thinned pixels: reference {r:.5}, plain 64 {p:.5}, adaptive 64 {a:.5}",
        thinned.len()
    );
    assert!((a - r).abs() < 0.003 * r, "adaptive sampling moved the mean: {a:.5} against {r:.5}");
}
