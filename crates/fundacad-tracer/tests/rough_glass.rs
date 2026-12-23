//! Frosted and dispersing glass: white light stays white, and the light samples a rough interface takes give the mean
//! bounces alone find, with less noise.

mod common;

use common::{frosted, place, pot};
use fundacad_tracer::{Camera, Estimator, Look, Mesh, PageMaterial, Tracer, TracerOptions};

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
