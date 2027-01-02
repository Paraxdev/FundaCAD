//! Frosted and dispersing glass: white light stays white, and the light samples a rough interface takes give the mean
//! bounces alone find, with less noise.

mod common;

use common::{cuboid, env_of, floor, frosted, furnace, matte, place, pot, sphere};
use fundacad_tracer::lamps::{Lamp, LampKind, Lamps};
use fundacad_tracer::{
    Camera, Environment, Estimator, LightDesc, Lights, Look, Mesh, PageMaterial, Tracer, TracerOptions, Up,
};

const W: u32 = 96;
const H: u32 = 72;

fn tracer() -> Option<Tracer> {
    match common::tracer(TracerOptions::default()) {
        Ok(t) => Some(t),
        Err(e) => {
            println!("skipped, no GPU adapter: {e}");
            None
        }
    }
}

/// The mean of each channel over the picture of `mesh`, off the origin.
fn channels(t: &mut Tracer, look: &Look, mesh: Mesh, mat: PageMaterial, spp: u32) -> [f64; 3] {
    t.resize(W, H);
    t.set_camera(Camera { eye: [4.6, -3.4, 5.0], target: [2.0, 1.0, 1.4], fov: 38.0, ..Default::default() });
    t.set_look(look.clone());
    t.set_bodies(vec![]);
    for key in t.set_bodies(vec![place("glass", "glass.1", 1.0, [2.0, 1.0, 0.5], mat)]) {
        t.add_mesh(&key, mesh.clone());
    }
    t.apply();
    t.set_cap(spp);
    t.render_samples(spp);
    let hdr = t.read_hdr();
    [0, 1, 2].map(|k| hdr.iter().map(|c| c[k] as f64).sum::<f64>() / hdr.len() as f64)
}

/// Clear glass as rough as it goes gives a white room all its light back, as the smooth one does.
#[test]
fn frosted_glass_swallows_no_light() {
    let Some(mut t) = tracer() else { return };
    for thin_walled in [false, true] {
        for roughness in [0.0, 0.4, 0.7, 1.0] {
            let glass = PageMaterial { color: Some([1.0; 3]), thin_walled, ..frosted(roughness, 0.0) };
            furnace(&mut t, glass, (W, H));
            t.set_cap(1024);
            t.render_samples(1024);
            // The ball's own pixels: the room is white round it.
            let hdr = t.read_hdr();
            let at = |x: u32, y: u32| f64::from(hdr[(y * W + x) as usize][1]);
            let mid: Vec<f64> = (30..42).flat_map(|y| (42..54).map(move |x| (x, y))).map(|(x, y)| at(x, y)).collect();
            let mean = mid.iter().sum::<f64>() / mid.len() as f64;
            println!("thin {thin_walled} rough {roughness}: {mean:.4}");
            assert!((0.98..1.005).contains(&mean), "thin {thin_walled} rough {roughness}: {mean}");
        }
    }
}

#[test]
fn dispersing_glass_in_white_light_stays_white() {
    let Some(mut t) = tracer() else { return };
    t.set_estimator(Estimator::Mis);
    let look = Look { sky_top: [1.0; 3], sky_bottom: [1.0; 3], sun_color: [0.0; 3], bounces: 64, ..Look::default() };
    for rough in [0.0, 0.4] {
        let glass = |d| PageMaterial { color: Some([1.0; 3]), ..frosted(rough, d) };
        let plain = channels(&mut t, &look, pot(48), glass(0.0), 2048);
        let fire = channels(&mut t, &look, pot(48), glass(10.0), 2048);
        println!("roughness {rough}: plain {plain:.4?}, dispersed {fire:.4?}");
        for k in 0..3 {
            assert!((fire[k] / plain[k] - 1.0).abs() < 0.006, "channel {k}: {fire:?} against {plain:?}");
        }
    }
}

const AT: [f32; 3] = [2.0, 1.0, 0.5];

/// `mesh` over a floor that glows a little at one side, under `look`.
fn staged(t: &mut Tracer, look: &Look, mesh: &Mesh, mat: &PageMaterial) {
    t.resize(W, H);
    t.set_camera(Camera { eye: [4.6, -3.4, 5.0], target: [2.0, 1.0, 1.4], fov: 38.0, ..Default::default() });
    t.set_look(look.clone());
    let glow = PageMaterial { emissive: Some([3.0, 2.0, 1.0]), ..matte([0.0; 3]) };
    // Dark, so the noise is the glass's own.
    let ground = PageMaterial { specular_intensity: Some(0.0), ..matte([0.02; 3]) };
    let bodies = vec![
        place("glass", "glass.1", 1.0, AT, mat.clone()),
        place("floor", "floor.1", 1.0, [0.0, 0.0, 0.2], ground),
        place("glow", "glow.1", 0.5, [0.6, 2.8, 1.2], glow),
    ];
    t.set_bodies(vec![]);
    for key in t.set_bodies(bodies) {
        let m = match key.as_str() {
            "glass.1" => mesh.clone(),
            "floor.1" => floor(20.0),
            _ => sphere(1.0, 24, 12),
        };
        t.add_mesh(&key, m);
    }
    t.apply();
}

fn run(t: &mut Tracer, e: Estimator, spp: u32) -> Vec<[f32; 3]> {
    t.set_estimator(e);
    t.set_cap(spp);
    t.render_samples(spp);
    t.read_hdr()
}

/// The means of 12 by 12 pixel blocks, by luminance.
fn blocks(hdr: &[[f32; 3]]) -> Vec<f64> {
    let (w, n) = (W as usize, 12);
    let mut out = vec![0.0; w / n * (H as usize / n)];
    for (i, c) in hdr.iter().enumerate() {
        out[i / w / n * (w / n) + i % w / n] += (c[0] + c[1] + c[2]) as f64 / (3 * n * n) as f64;
    }
    out
}

fn rough_scenes() -> Vec<(&'static str, Mesh, PageMaterial)> {
    let sheet = PageMaterial { thin_walled: true, color: Some([0.9, 0.7, 0.5]), ..frosted(0.45, 0.0) };
    let coated = PageMaterial { clearcoat: Some(1.0), clearcoat_roughness: Some(0.4), ..frosted(0.3, 0.0) };
    vec![
        ("slab", cuboid(1.0, 0.8, 0.1), frosted(0.4, 0.0)),
        ("ball", sphere(1.0, 96, 48), frosted(0.5, 6.0)),
        ("pot", pot(64), frosted(0.4, 8.0)),
        ("coated ball", sphere(1.0, 96, 48), coated),
        ("thin sheet", cuboid(1.0, 0.8, 0.001), sheet),
    ]
}

/// The light samples against bounces alone under `look`: the same mean by blocks, less than `share` of the variance.
fn same_mean_less_noise(look: Look, map: Option<Environment>, share: f64) {
    let Some(mut t) = tracer() else { return };
    t.set_environment(map);
    for (name, mesh, mat) in rough_scenes() {
        staged(&mut t, &look, &mesh, &mat);
        let old = blocks(&run(&mut t, Estimator::Bsdf, 3072));
        let truth = run(&mut t, Estimator::Mis, 3072);
        let new = blocks(&truth);
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let off = old.iter().zip(&new).map(|(a, b)| (a - b).abs()).sum::<f64>() / old.len() as f64 / mean(&old);
        let mut noise = |e| {
            let hdr = run(&mut t, e, 64);
            let v = hdr.iter().zip(&truth).map(|(a, b)| (0..3).map(|k| ((a[k] - b[k]) as f64).powi(2)).sum::<f64>());
            v.sum::<f64>() / hdr.len() as f64
        };
        let (before, after) = (noise(Estimator::Bsdf), noise(Estimator::Mis));
        let (old, new) = (mean(&old), mean(&new));
        println!("{name}: mean {old:.4} and {new:.4}, blocks apart {off:.4}, variance {before:.5} to {after:.5}");
        assert!((new / old - 1.0).abs() < 0.02 && off < 0.035, "{name}");
        assert!(after < share * before, "{name}: variance {before} to {after}");
    }
}

fn dark() -> Look {
    let lights = Some(Lights::new(&[]));
    Look { sky_top: [0.05; 3], sky_bottom: [0.02; 3], bounces: 48, lights, ..Look::default() }
}

#[test]
fn frosted_glass_samples_the_key_light() {
    let key = LightDesc { direction: [-0.5, -0.4, 0.8], color: [2.0; 3], angular_radius: 9.0 };
    same_mean_less_noise(Look { lights: Some(Lights::new(&[key])), ..dark() }, None, 0.5);
}

#[test]
fn frosted_glass_samples_an_area_lamp() {
    let area = Lamp {
        kind: LampKind::Area,
        position: [3.4, 2.6, 4.2],
        direction: [-0.3, -0.35, -0.9],
        tangent: [1.0, 0.0, -0.3],
        power: 6e-4,
        size: [1.4, 1.0],
        ..Default::default()
    };
    same_mean_less_noise(Look { lamps: Lamps::new(&[area]), ..dark() }, None, 0.7);
}

#[test]
fn frosted_glass_samples_a_map() {
    let sky = env_of("sky", (128, 64), Up::Z, |d| {
        let sun = f32::from(d[0] * 0.48 - d[1] * 0.36 + d[2] * 0.8 > 0.985);
        [0.05 + 60.0 * sun, 0.05 + 54.0 * sun, 0.08 + 45.0 * sun]
    });
    same_mean_less_noise(Look { environment_behind: true, ..dark() }, Some(sky), 0.75);
}

/// A hard sun no bounce can hit lights frosted glass as it does a matte face.
#[test]
fn frosted_glass_shows_a_hard_light() {
    let Some(mut t) = tracer() else { return };
    let mut mean = |radius| {
        let key = LightDesc { direction: [-0.5, -0.4, 0.8], color: [2.0; 3], angular_radius: radius };
        staged(&mut t, &Look { lights: Some(Lights::new(&[key])), ..dark() }, &pot(64), &frosted(0.4, 0.0));
        blocks(&run(&mut t, Estimator::Mis, 2048)).iter().sum::<f64>()
    };
    let (hard, soft) = (mean(0.0), mean(1.0));
    println!("hard {hard:.4}, soft {soft:.4}");
    assert!((hard / soft - 1.0).abs() < 0.01, "{hard} against {soft}");
}
