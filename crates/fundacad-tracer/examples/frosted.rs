//! Frosted glass against a long reference: a hollow pot under the key light alone, traced at FROSTED_SPP and denoised
//! by each engine. FROSTED_OUT for the pictures, FROSTED_ROUGH and FROSTED_DISPERSION for the glass, FROSTED_REF the
//! reference's samples (kept in FROSTED_OUT), FROSTED_OIDN an installed Open Image Denoise.

#[path = "../tests/common/mod.rs"]
#[allow(dead_code)]
mod common;

use fundacad_tracer::{
    denoise, encode_png, Camera, Engine, Ground, GroundMode, LightDesc, Lights, Look, Quality, Tracer, TracerOptions,
    Tuning,
};

fn env(k: &str, d: &str) -> String {
    std::env::var(k).unwrap_or_else(|_| d.to_string())
}

fn num(k: &str, d: &str) -> f32 {
    env(k, d).parse().unwrap()
}

const W: u32 = 560;
const H: u32 = 420;

fn scene() -> Tracer {
    let mut t = common::tracer(TracerOptions::default()).expect("a GPU adapter");
    t.resize(W, H);
    t.set_cap(1 << 20);
    t.set_camera(Camera { eye: [2.6, -4.2, 3.6], target: [0.0, 0.0, 0.95], fov: 36.0, ..Default::default() });
    t.set_look(Look {
        sky_top: [0.12; 3],
        sky_bottom: [0.03; 3],
        lights: Some(Lights::new(&[LightDesc { direction: [-0.5, -0.5, 0.75], color: [2.2; 3], angular_radius: 6.0 }])),
        background: Some([0.12; 3]),
        ground: Some(Ground { mode: GroundMode::Shadow, z: -0.001, extent: 30.0, ..Default::default() }),
        bounces: 16,
        ..Look::default()
    });
    let bodies = vec![
        common::place(
            "pot",
            "pot.1",
            1.0,
            [0.0; 3],
            common::frosted(num("FROSTED_ROUGH", "0.4"), num("FROSTED_DISPERSION", "8")),
        ),
        common::place("cube", "part.1", 0.4, [1.5, 0.9, 0.2], common::matte([0.7, 0.35, 0.2])),
    ];
    for key in t.set_bodies(bodies) {
        t.add_mesh(&key, if key.starts_with("pot") { common::pot(96) } else { common::cuboid(1.0, 0.7, 0.5) });
    }
    t.apply();
    t.set_denoise(Quality::High);
    t
}

fn rgb(v: &[f32]) -> Vec<[f32; 3]> {
    v.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect()
}

fn main() {
    let out = std::path::PathBuf::from(env("FROSTED_OUT", "target/frosted"));
    std::fs::create_dir_all(&out).unwrap();
    let png = |name: &str, hdr: &[[f32; 3]]| {
        std::fs::write(out.join(format!("{name}.png")), encode_png(W, H, &denoise::tone_map(hdr)).unwrap()).unwrap()
    };
    if let Ok(d) = std::env::var("FROSTED_OIDN") {
        fundacad_tracer::oidn::load(std::path::Path::new(&d)).expect("Open Image Denoise loads");
    }
    let mut t = scene();
    let (rf, refs) = (out.join("reference.f32"), num("FROSTED_REF", "4096") as u32);
    let reference = if rf.is_file() {
        rgb(&std::fs::read(&rf)
            .unwrap()
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
            .collect::<Vec<_>>())
    } else {
        t.render_samples(refs);
        let r = t.read_hdr();
        std::fs::write(&rf, r.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>()).unwrap();
        r
    };
    png("reference", &reference);
    let depth = {
        let mut t = scene();
        t.render_samples(4);
        t.denoise_input_now()
    };
    // The glass away from its edges.
    let surface = depth.surface.as_ref().unwrap();
    let mask: Vec<bool> = (0..reference.len())
        .map(|i| depth.depth[i] > 0.0 && surface[i][2] >= 1.0 && depth.albedo[i * 3 + 2] > 0.9)
        .collect();
    let (w, h) = (W as usize, H as usize);
    for spp in env("FROSTED_SPP", "64,256").split(',').map(|s| s.parse::<u32>().unwrap()) {
        let mut t = scene();
        t.set_denoise_tuning(Tuning { engine: Engine::Funda, ..Tuning::default() });
        t.render_samples(1);
        let t0 = std::time::Instant::now();
        t.render_samples(spp);
        let ms = t0.elapsed().as_secs_f64() * 1e3 / (spp - 1).max(1) as f64;
        let input = t.denoise_input_now();
        let show = |name: &str, c: &[[f32; 3]]| {
            let (lo, hi) = common::blotch(c, &reference, &mask, w, h, 6);
            println!("{spp:>4} spp {name:<7} low {lo:.4} fine {hi:.4}");
            png(&format!("{spp}-{name}"), c);
        };
        println!("{spp:>4} spp {ms:.2} ms a sample");
        show("raw", &rgb(&input.color));
        for (name, engine) in [("funda", Engine::Funda), ("filter", Engine::Filter), ("oidn", Engine::Oidn)] {
            if engine == Engine::Oidn && fundacad_tracer::oidn::api().is_none() {
                continue;
            }
            let (c, by, note) = denoise::run(&input, Quality::High, Tuning { engine, ..Tuning::default() });
            show(name, &rgb(&c));
            if let Some(n) = note {
                println!("  {by:?} {n}");
            }
        }
    }
}
