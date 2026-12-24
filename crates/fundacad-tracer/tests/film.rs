mod common;

use common::{cuboid, matte, place};
use fundacad_tracer::{Camera, Estimator, Lights, Look, PageMaterial, Tracer, TracerOptions};

const W: u32 = 32;
const AT: [f32; 3] = [3.0, -2.0, 1.5];

/// The share of white light a film on a surface of index `n3` reflects at the cosine `c`, per linear sRGB channel:
/// both polarisations of the whole wave sum, integrated over the visible range.
fn spectral(c: f64, nm: f64, n2: f64, n3: f64) -> [f64; 3] {
    let lobe = |x: f64, m: f64, a: f64, b: f64| (-0.5 * ((x - m) / if x < m { a } else { b }).powi(2)).exp();
    let (c2, c3) = ((1.0 - (1.0 - c * c) / (n2 * n2)).sqrt(), (1.0 - (1.0 - c * c) / (n3 * n3)).sqrt());
    let pairs = [
        ((c - n2 * c2) / (c + n2 * c2), (n2 * c2 - n3 * c3) / (n2 * c2 + n3 * c3)),
        ((n2 * c - c2) / (n2 * c + c2), (n3 * c2 - n2 * c3) / (n3 * c2 + n2 * c3)),
    ];
    let (mut sum, mut white) = ([0.0; 3], [0.0; 3]);
    for l in (380..=780).step_by(2) {
        let l = l as f64;
        let phase = (4.0 * std::f64::consts::PI * n2 * nm * c2 / l).cos();
        let r = pairs.iter().map(|(a, b)| {
            let both = 2.0 * a * b * phase;
            (a * a + b * b + both) / (1.0 + a * a * b * b + both) / 2.0
        });
        let r: f64 = r.sum();
        let x = 1.056 * lobe(l, 599.8, 37.9, 31.0) + 0.362 * lobe(l, 442.0, 16.0, 26.7)
            - 0.065 * lobe(l, 501.1, 20.4, 26.2);
        let y = 0.821 * lobe(l, 568.8, 46.9, 40.5) + 0.286 * lobe(l, 530.9, 16.3, 31.1);
        let z = 1.217 * lobe(l, 437.0, 11.8, 36.0) + 0.681 * lobe(l, 459.0, 26.0, 13.8);
        let rgb = [
            3.2404542 * x - 1.5371385 * y - 0.4985314 * z,
            -0.969266 * x + 1.8760108 * y + 0.041556 * z,
            0.0556434 * x - 0.2040259 * y + 1.0572252 * z,
        ];
        for k in 0..3 {
            sum[k] += r * rgb[k];
            white[k] += rgb[k];
        }
    }
    [0, 1, 2].map(|k| (sum[k] / white[k]).clamp(0.0, 1.0))
}

fn tracer() -> Option<Tracer> {
    match common::tracer(TracerOptions::default()) {
        Ok(t) => Some(t),
        Err(e) => {
            println!("skipped, no GPU adapter: {e}");
            None
        }
    }
}

fn white() -> Look {
    let lights = Some(Lights::new(&[]));
    Look { sky_top: [1.0; 3], sky_bottom: [1.0; 3], bounces: 32, lights, exposure: 1.0, ..Look::default() }
}

/// What a square plate of `mat` shows of a white room seen at the cosine `c`.
fn seen(t: &mut Tracer, mat: &PageMaterial, c: f32, spp: u32) -> [f64; 3] {
    let s = (1.0 - c * c).sqrt();
    let eye = [AT[0] + 40.0 * s * 0.8, AT[1] + 40.0 * s * 0.6, AT[2] + 40.0 * c];
    t.resize(W, W);
    t.set_camera(Camera { eye, target: AT, up: [0.6, -0.8, 0.0], fov: 0.2, ..Default::default() });
    t.set_look(white());
    t.set_bodies(vec![]);
    for key in t.set_bodies(vec![place("plate", "plate.1", 1.0, AT, mat.clone())]) {
        t.add_mesh(&key, cuboid(6.0, 6.0, 1e-4));
    }
    t.apply();
    t.set_cap(spp);
    t.render_samples(spp);
    let hdr = t.read_hdr();
    [0, 1, 2].map(|k| hdr.iter().map(|p| f64::from(p[k])).sum::<f64>() / hdr.len() as f64)
}

fn filmed(nm: f32, ior: f32, m: PageMaterial) -> PageMaterial {
    PageMaterial { iridescence_thickness: Some(nm), iridescence_ior: Some(ior), ..m }
}

fn metal(f0: f32) -> PageMaterial {
    PageMaterial { metalness: Some(1.0), roughness: Some(0.0), ..matte([f0; 3]) }
}

fn glass() -> PageMaterial {
    PageMaterial { transmission: Some(1.0), roughness: Some(0.0), ior: Some(1.5), ..matte([1.0; 3]) }
}

fn spread(c: [f64; 3]) -> f64 {
    c.iter().cloned().fold(0.0, f64::max) - c.iter().cloned().fold(1.0, f64::min)
}

#[test]
fn a_film_has_the_colours_of_the_whole_spectrum() {
    let Some(mut t) = tracer() else { return };
    let f0 = 0.3f64;
    let n3 = (1.0 + f0.sqrt()) / (1.0 - f0.sqrt());
    let mut shifts = 0.0f64;
    for (nm, ior) in [(60.0, 2.2), (180.0, 1.33), (320.0, 1.5), (520.0, 1.33), (900.0, 1.4)] {
        let mut last: Option<[f64; 3]> = None;
        for c in [0.98f32, 0.75, 0.5] {
            let got = seen(&mut t, &filmed(nm, ior, metal(f0 as f32)), c, 16);
            let want = spectral(c.into(), nm.into(), ior.into(), n3);
            println!("{nm} nm {ior} at {c}: {got:.3?} for {want:.3?}");
            assert!((0..3).all(|k| (got[k] - want[k]).abs() < 0.03), "{nm} nm at {c}: {got:?} for {want:?}");
            if let Some(l) = last {
                shifts = shifts.max((0..3).map(|k| (l[k] - got[k]).abs()).fold(0.0, f64::max));
            }
            last = Some(got);
        }
    }
    assert!(shifts > 0.15, "the colour turns with the angle, {shifts}");
}

#[test]
fn no_film_and_a_vanishing_one_leave_the_surface_as_it_is() {
    let Some(mut t) = tracer() else { return };
    for m in [metal(0.6), PageMaterial { roughness: Some(0.0), ..matte([0.0; 3]) }] {
        for c in [0.95f32, 0.6] {
            let bare = seen(&mut t, &m, c, 64);
            let off = seen(&mut t, &filmed(0.0, 1.8, m.clone()), c, 64);
            let thin = seen(&mut t, &filmed(0.5, 1.33, m.clone()), c, 64);
            assert_eq!(bare, off);
            assert!((0..3).all(|k| (bare[k] - thin[k]).abs() < 0.05), "{bare:?} to {thin:?}");
        }
    }
}

/// White in, white out: what a film on glass keeps from reflecting goes through, smooth and frosted, thin and solid.
#[test]
fn a_film_on_glass_loses_and_adds_nothing() {
    let Some(mut t) = tracer() else { return };
    for e in [Estimator::Default, Estimator::Bsdf] {
        t.set_estimator(e);
        for thin_walled in [false, true] {
            for (roughness, floor) in [(0.0, 0.995), (0.3, 0.95)] {
                let m = PageMaterial { roughness: Some(roughness), thin_walled, ..glass() };
                let bare = seen(&mut t, &m, 0.6, 2048);
                let got = seen(&mut t, &filmed(400.0, 2.0, m), 0.6, 2048);
                println!("{e:?} thin {thin_walled} rough {roughness}: {bare:.4?} to {got:.4?}");
                assert!(got.iter().all(|g| *g < 1.005 && *g > floor), "{got:?}");
            }
        }
    }
}

/// Light from one side only: the film's colour is in what glass and plastic reflect, frosted or not, and a coat over
/// it keeps it.
#[test]
fn a_film_colours_glass_plastic_and_what_lies_under_a_coat() {
    let Some(mut t) = tracer() else { return };
    let dark = PageMaterial { roughness: Some(0.0), ..matte([0.0; 3]) };
    let coated = PageMaterial { clearcoat: Some(1.0), clearcoat_roughness: Some(0.2), ..metal(0.5) };
    for (name, m) in [("plastic", dark), ("coated metal", coated)] {
        let bare = spread(seen(&mut t, &m, 0.8, 256));
        let film = spread(seen(&mut t, &filmed(350.0, 2.0, m), 0.8, 256));
        println!("{name}: spread {bare:.4} to {film:.4}");
        assert!(bare < 0.01 && film > 0.05, "{name}: {bare} to {film}");
    }
}
