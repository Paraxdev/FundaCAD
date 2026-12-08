//! Low frequency blotches left by the denoise on flat matte faces: a green part on a dark backdrop traced at a few
//! sample counts, every denoiser against a long reference. BLOTCH_OUT for the pictures, BLOTCH_OIDN for the folder of
//! an installed Open Image Denoise, BLOTCH_ADAPT=1 to spend the samples where the noise is.

#[path = "../tests/common/mod.rs"]
#[allow(dead_code)]
mod common;

use fundacad_tracer::{
    denoise, encode_png, BodyDesc, Camera, Engine, Look, Mesh, PageMaterial, Quality, Tracer, TracerOptions, Tuning,
};

fn env(k: &str, d: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| d.to_string())
}

fn body(id: &str, at: [f32; 3], color: [f32; 3]) -> BodyDesc {
    let mut matrix = [0.0; 16];
    for k in 0..4 {
        matrix[k * 5] = 1.0;
    }
    matrix[12..15].copy_from_slice(&at);
    BodyDesc {
        id: id.into(),
        key: format!("{id}.1"),
        matrix,
        visible: true,
        materials: vec![PageMaterial { color: Some(color), roughness: Some(0.9), ..Default::default() }],
        ..Default::default()
    }
}

fn wall(s: f32) -> Mesh {
    Mesh {
        positions: vec![[-s, 0.0, 0.0], [s, 0.0, 0.0], [s, 0.0, s], [-s, 0.0, s]],
        normals: vec![[0.0, -1.0, 0.0]; 4],
        indices: vec![0, 2, 1, 0, 3, 2],
        ..Default::default()
    }
}

pub fn scene(w: u32, h: u32, cap: u32) -> Tracer {
    let mut t = common::tracer(TracerOptions::default()).expect("a GPU adapter");
    t.resize(w, h);
    t.set_cap(cap);
    t.set_camera(Camera {
        eye: [3.2, -5.0, 2.4],
        target: [0.0, 0.0, 0.6],
        up: [0.0, 0.0, 1.0],
        fov: 38.0,
        ..Default::default()
    });
    t.set_look(Look {
        sky_top: [0.7, 0.75, 0.8],
        sky_bottom: [0.15, 0.15, 0.15],
        env_intensity: 1.0,
        sun_dir: [-0.5, -0.6, 0.8],
        sun_color: [1.2, 1.15, 1.1],
        exposure: 1.2,
        ..Look::default()
    });
    let green = [0.12, 0.42, 0.14];
    let bodies = vec![
        body("part", [0.0, 0.0, 0.45], green),
        body("dome", [0.0, 0.0, 1.0], green),
        body("floor", [0.0, 0.0, 0.0], [0.04, 0.04, 0.045]),
        body("wall", [0.0, 3.0, 0.0], [0.04, 0.04, 0.045]),
    ];
    for key in t.set_bodies(bodies) {
        let m = match key.split('.').next().unwrap() {
            "part" => common::cuboid(1.2, 0.8, 0.45),
            "dome" => fundacad_tracer::selfcheck::sphere(0.6, 96, 48),
            "floor" => fundacad_tracer::selfcheck::floor(30.0),
            _ => wall(30.0),
        };
        t.add_mesh(&key, m);
    }
    t.apply();
    t
}

fn png(dir: &std::path::Path, name: &str, w: u32, h: u32, hdr: &[[f32; 3]]) {
    std::fs::write(dir.join(format!("{name}.png")), encode_png(w, h, &denoise::tone_map(hdr)).unwrap()).unwrap();
}

fn rgb(v: &[f32]) -> Vec<[f32; 3]> {
    v.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect()
}

fn main() {
    let (w, h) = (env("BLOTCH_W", "480").parse().unwrap(), env("BLOTCH_H", "270").parse().unwrap());
    let out = std::path::PathBuf::from(env("BLOTCH_OUT", "D:/fxt-denoise/blotch"));
    std::fs::create_dir_all(&out).unwrap();
    if let Ok(d) = std::env::var("BLOTCH_OIDN") {
        fundacad_tracer::oidn::load(std::path::Path::new(&d)).expect("Open Image Denoise loads");
    }
    let ref_spp: u32 = env("BLOTCH_REF", "4096").parse().unwrap();
    let mut r = scene(w, h, ref_spp);
    r.set_denoise(Quality::Standard);
    r.render_samples(ref_spp);
    let reference = r.read_hdr();
    let guides = r.denoise_input_now();
    png(&out, "reference", w, h, &reference);
    drop(r);
    // Faces away from their edges: every sample on one surface.
    let surf = guides.surface.as_ref().unwrap();
    let mask: Vec<bool> = (0..reference.len()).map(|i| guides.depth[i] > 0.0 && surf[i][2] >= 1.0).collect();
    let (wu, hu) = (w as usize, h as usize);
    let part: Vec<bool> = (0..reference.len()).map(|i| mask[i] && guides.albedo[i * 3 + 1] > 0.3).collect();

    // The raw noise's spatial correlation at 1 spp: white noise gives about 0 at every offset and a blur ratio of 1.
    let mut t = scene(w, h, 1);
    t.set_denoise(Quality::Standard);
    t.render_samples(1);
    let one = t.read_hdr();
    let l = |c: &[f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let e: Vec<f32> = one.iter().zip(&reference).map(|(a, b)| l(a) - l(b)).collect();
    let corr = |dx: usize, dy: usize| {
        let (mut sab, mut saa, mut sbb) = (0.0f64, 0.0f64, 0.0f64);
        for y in 0..hu - dy {
            for x in 0..wu - dx {
                let (i, j) = (y * wu + x, (y + dy) * wu + x + dx);
                if mask[i] && mask[j] {
                    sab += (e[i] * e[j]) as f64;
                    saa += (e[i] * e[i]) as f64;
                    sbb += (e[j] * e[j]) as f64;
                }
            }
        }
        sab / (saa * sbb).sqrt().max(1e-30)
    };
    let low = common::masked_blur(&e, &mask, wu, hu, 4);
    let var = |v: &[f32]| {
        let s: Vec<f64> = v.iter().zip(&mask).filter(|(_, m)| **m).map(|(x, _)| *x as f64).collect();
        let m = s.iter().sum::<f64>() / s.len() as f64;
        s.iter().map(|x| (x - m).powi(2)).sum::<f64>() / s.len() as f64
    };
    // A box of 9 taps passed twice per axis keeps sum k^2 = (19/81)^2 of the variance of white noise.
    let kk = (0..19)
        .map(|d: i32| {
            let c = 9 - (d - 9).abs();
            (c as f64 / 81.0).powi(2)
        })
        .sum::<f64>()
        .powi(2);
    println!(
        "1 spp noise: corr dx1 {:.3} dy1 {:.3} dx2 {:.3} dy7 {:.3}, blur ratio {:.2} (white = 1)",
        corr(1, 0),
        corr(0, 1),
        corr(2, 0),
        corr(0, 7),
        var(&low) / (var(&e) * kk)
    );
    drop(t);

    let adapt = env("BLOTCH_ADAPT", "0") == "1";
    let engines: Vec<(&str, Engine)> = {
        let mut v = vec![("funda", Engine::Funda), ("filter", Engine::Filter)];
        if fundacad_tracer::oidn::api().is_some() {
            v.push(("oidn", Engine::Oidn));
        }
        v
    };
    let quality = if env("BLOTCH_QUALITY", "standard") == "high" { Quality::High } else { Quality::Standard };
    for spp in env("BLOTCH_SPP", "4,16,64").split(',').map(|s| s.parse::<u32>().unwrap()) {
        let mut t = scene(w, h, spp);
        t.set_denoise(quality);
        t.set_denoise_tuning(Tuning { engine: Engine::Funda, ..Tuning::default() });
        // The first sample carries the scene's upload, so the clock starts after it.
        t.render_samples(1);
        let t0 = std::time::Instant::now();
        t.render_samples(spp);
        let mut took = t0.elapsed();
        let mut passes = spp - 1;
        if adapt {
            // The same time as the plain run, the samples going where the noise is.
            let budget = took;
            t = scene(w, h, spp * 16);
            t.set_denoise(quality);
            t.set_denoise_tuning(Tuning { engine: Engine::Funda, ..Tuning::default() });
            t.set_adaptive(true);
            t.render_samples(1);
            let t0 = std::time::Instant::now();
            while t0.elapsed() < budget && !t.done() {
                t.render_samples(t.samples() + 1);
            }
            took = t0.elapsed();
            passes = t.samples() - 1;
            let counts = t.read_counts();
            let mean = |m: &[bool]| {
                let v: Vec<f32> = counts.iter().zip(m).filter(|(_, k)| **k).map(|(c, _)| *c).collect();
                v.iter().sum::<f32>() / v.len().max(1) as f32
            };
            let floor: Vec<bool> = (0..counts.len()).map(|i| mask[i] && !part[i]).collect();
            println!(
                "{spp:>4} spp adaptive: {} passes, mean samples part {:.1} backdrop {:.1}",
                t.samples(),
                mean(&part),
                mean(&floor)
            );
        }
        let input = t.denoise_input_now();
        if std::env::var("BLOTCH_SIGMA").is_ok() {
            let surf = input.surface.as_ref().unwrap();
            let mut v: Vec<f32> = (0..surf.len())
                .map(|i| {
                    let c = &input.color[i * 3..i * 3 + 3];
                    let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                    (surf[i][3] - l * l).max(0.0).sqrt() / (l + 0.02)
                })
                .collect();
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let q = |f: f32| v[((v.len() - 1) as f32 * f) as usize];
            println!(
                "sigma_rel p10 {:.3} p25 {:.3} p50 {:.3} p75 {:.3} p90 {:.3}",
                q(0.1),
                q(0.25),
                q(0.5),
                q(0.75),
                q(0.9)
            );
        }
        let raw = rgb(&input.color);
        let (lo, hi) = common::blotch(&raw, &reference, &mask, wu, hu, 6);
        let (plo, _) = common::blotch(&raw, &reference, &part, wu, hu, 6);
        println!(
            "{spp:>4} spp raw     low {lo:.4} fine {hi:.4} part low {plo:.4}  trace {:.0} ms, {:.2} ms per pass",
            took.as_secs_f64() * 1e3,
            took.as_secs_f64() * 1e3 / passes.max(1) as f64
        );
        png(&out, &format!("{spp}-raw"), w, h, &raw);
        for (name, engine) in &engines {
            let t0 = std::time::Instant::now();
            let (c, by, note) = denoise::run(&input, quality, Tuning { engine: *engine, ..Tuning::default() });
            let c = rgb(&c);
            let (lo, hi) = common::blotch(&c, &reference, &mask, wu, hu, 6);
            let (plo, _) = common::blotch(&c, &reference, &part, wu, hu, 6);
            println!(
                "{spp:>4} spp {name:<7} low {lo:.4} fine {hi:.4} part low {plo:.4}  {:.0} ms {by:?} {}",
                t0.elapsed().as_secs_f64() * 1e3,
                note.unwrap_or_default()
            );
            png(&out, &format!("{spp}-{name}"), w, h, &c);
            let err: Vec<[f32; 3]> = c
                .iter()
                .zip(&reference)
                .map(|(a, b)| {
                    let d = (0..3).map(|k| a[k] - b[k]).sum::<f32>() / 3.0 * 8.0;
                    [d.max(0.0), 0.0, (-d).max(0.0)]
                })
                .collect();
            png(&out, &format!("{spp}-{name}-err"), w, h, &err);
        }
    }
}
