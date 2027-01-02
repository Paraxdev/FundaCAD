mod common;

use std::f64::consts::PI;

use common::{cuboid, matte, place};
use fundacad_tracer::lobes::{chalk, chalk_out, coat_f0, sheen_albedo, sheen_exp, sheen_lobe, stretch_ab};
use fundacad_tracer::{Camera, Estimator, Lights, Look, Mesh, PageMaterial, Tracer, TracerOptions};

const W: u32 = 32;
const AT: [f32; 3] = [3.0, -2.0, 1.5];

/// The integral of `f(nl, l.v, squared sine to the half vector)` times n.l over the hemisphere, v at the cosine `nv`.
fn over_hemisphere(nv: f32, f: impl Fn(f32, f32, f32) -> f32) -> f64 {
    let (nz, np) = (600, 180);
    let sv = f64::from(1.0 - nv * nv).sqrt();
    let mut sum = 0.0;
    for i in 0..nz {
        let u = (f64::from(i) + 0.5) / f64::from(nz);
        let z = u * u;
        let s = (1.0 - z * z).sqrt();
        for k in 0..np {
            let ph = PI * (f64::from(k) + 0.5) / f64::from(np);
            let lv = s * ph.cos() * sv + z * f64::from(nv);
            let (hz, h2) = (z + f64::from(nv), 2.0 + 2.0 * lv);
            let s2 = 1.0 - hz * hz / h2;
            sum += f64::from(f(z as f32, lv as f32, s2 as f32)) * z * 2.0 * u;
        }
    }
    sum * 2.0 * PI / f64::from(nz * np)
}

#[test]
fn the_sheen_fit_is_its_lobe_over_a_white_room() {
    for rough in [0.3f32, 0.4, 0.5, 0.7, 1.0] {
        for nv in [0.02f32, 0.1, 0.3, 0.6, 1.0] {
            let e = sheen_exp(rough);
            let got = over_hemisphere(nv, |nl, _, s2| sheen_lobe(s2, nl, nv, e));
            let fit = f64::from(sheen_albedo(nv, rough));
            assert!((got - fit).abs() < 0.016, "{rough} at {nv}: {got:.4} by {fit:.4}");
        }
    }
}

#[test]
fn a_chalky_white_surface_gives_back_all_light() {
    for r in [0.0f32, 0.2, 0.6, 1.0] {
        for nv in [0.05f32, 0.3, 0.7, 1.0] {
            let got = over_hemisphere(nv, |nl, lv, _| chalk(1.0, r, nl, nv, lv)) / PI;
            assert!((got - 1.0).abs() < 0.004, "{r} at {nv}: {got}");
            assert!(chalk_out(nv, r) <= 1.0 + 1e-3);
        }
        assert!((chalk(0.5, 0.0, 0.7, 0.4, 0.2) - 1.0).abs() < 1e-6, "smooth is Lambert's");
    }
}

#[test]
fn a_coat_of_glass_reflects_four_percent_and_a_round_highlight_stays_round() {
    assert!((coat_f0(1.5) - 0.04).abs() < 1e-7);
    assert_eq!(stretch_ab(0.25, 0.0), [0.25, 0.25]);
    let [a, b] = stretch_ab(0.25, 1.0);
    assert!(a > 0.7 && b < 0.09 && (a * b - 0.0625).abs() < 1e-6);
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

/// What a square plate `thick` through shows of a white room seen at the cosine `c`.
fn seen_in(t: &mut Tracer, look: Look, mat: &PageMaterial, c: f32, thick: f32, spp: u32) -> [f64; 3] {
    seen_of(t, look, mat, c, cuboid(6.0, 6.0, thick), spp)
}

fn seen_of(t: &mut Tracer, look: Look, mat: &PageMaterial, c: f32, mesh: Mesh, spp: u32) -> [f64; 3] {
    let s = (1.0 - c * c).sqrt();
    let eye = [AT[0] + 40.0 * s * 0.8, AT[1] + 40.0 * s * 0.6, AT[2] + 40.0 * c];
    t.resize(W, W);
    t.set_camera(Camera { eye, target: AT, up: [0.6, -0.8, 0.0], fov: 0.2, ..Default::default() });
    t.set_look(look);
    // The tracer keeps a mesh it was given under a key.
    let key = format!("plate.{}.{:?}", mesh.indices.len(), mesh.positions[0]);
    t.set_bodies(vec![]);
    for key in t.set_bodies(vec![place("plate", &key, 1.0, AT, mat.clone())]) {
        t.add_mesh(&key, mesh.clone());
    }
    t.apply();
    t.set_cap(spp);
    t.render_samples(spp);
    let hdr = t.read_hdr();
    [0, 1, 2].map(|k| hdr.iter().map(|p| f64::from(p[k])).sum::<f64>() / hdr.len() as f64)
}

fn seen(t: &mut Tracer, mat: &PageMaterial, c: f32) -> [f64; 3] {
    seen_in(t, white(), mat, c, 1e-4, 1024)
}

fn velvet(rough: f32, m: PageMaterial) -> PageMaterial {
    PageMaterial { sheen: Some(1.0), sheen_color: Some([1.0; 3]), sheen_roughness: Some(rough), ..m }
}

fn shiny(metal: f32, rough: f32) -> PageMaterial {
    PageMaterial { metalness: Some(metal), roughness: Some(rough), ..matte([1.0; 3]) }
}

/// A coat facing the way `coat` over a surface facing the way `base`, both as a graph's normals.
fn tipped(coat: [f32; 3], base: [f32; 3], m: PageMaterial) -> PageMaterial {
    let row = |[x, y, z]: [f32; 3]| [x, y, z, 1.0];
    let graph = vec![
        [4.0, 0.0, 0.0, 0.0],
        [1.0, 1.0, 0.0, 0.0],
        row(base),
        [24.0, 0.0, 1.0, 0.0],
        [1.0, 0.0, 0.0, 0.0],
        [1.0, 2.0, 0.0, 0.0],
        row(coat),
        [25.0, 0.0, 2.0, 0.0],
        [16.0, -1.0, 1.0, 1.0],
    ];
    PageMaterial { graph, clearcoat: Some(1.0), clearcoat_roughness: Some(0.05), ..m }
}

const LEVEL: [f32; 3] = [0.0, 0.0, 1.0];
const TIPPED: [f32; 3] = [0.2, -0.1, 0.97];

/// White in, white out: no lobe on white makes light, and what it holds back from the surface it gives back itself.
#[test]
fn no_lobe_adds_or_loses_light_in_a_white_room() {
    let Some(mut t) = tracer() else { return };
    let coated = |m| PageMaterial { clearcoat: Some(1.0), clearcoat_roughness: Some(0.1), ..m };
    let stretched = |by, turn, m| PageMaterial { anisotropy: Some(by), anisotropy_rotation: Some(turn), ..m };
    let (paint, metal, half) = (shiny(0.0, 0.9), shiny(1.0, 0.3), shiny(0.5, 0.4));
    let cases = [
        ("sheen", velvet(0.4, paint.clone()), paint.clone()),
        ("soft sheen on metal", velvet(0.9, metal.clone()), metal.clone()),
        ("stretched", stretched(0.8, 0.0, metal.clone()), metal.clone()),
        ("turned", stretched(1.0, 1.0, metal.clone()), metal),
        ("chalk", PageMaterial { diffuse_roughness: Some(1.0), ..paint.clone() }, paint.clone()),
        ("dense coat", PageMaterial { clearcoat_ior: Some(2.2), ..coated(paint.clone()) }, coated(paint)),
        ("all", coated(velvet(0.6, stretched(0.6, 0.0, half.clone()))), coated(half.clone())),
        ("level coat over a bump", tipped(LEVEL, TIPPED, half.clone()), coated(half.clone())),
        ("bent coat over a level base", tipped(TIPPED, LEVEL, half.clone()), coated(half)),
    ];
    for (name, m, plain) in &cases {
        for c in [0.95f32, 0.5, 0.15] {
            let (got, was) = (seen(&mut t, m, c)[1], seen(&mut t, plain, c)[1]);
            println!("{name} at {c}: {got:.4} from {was:.4}");
            assert!(got < 1.012 && got > was - 0.1, "{name} at {c}: {got} from {was}");
        }
    }
}

/// Every lobe finds the light the same way by sampling it and by sampling the lights.
#[test]
fn the_lobes_agree_whichever_way_the_light_is_found() {
    let Some(mut t) = tracer() else { return };
    let sun = Lights::new(&[fundacad_tracer::LightDesc {
        direction: [0.3, 0.5, 0.8],
        color: [2.0; 3],
        angular_radius: 30.0,
    }]);
    let look = || Look { sky_top: [0.0; 3], sky_bottom: [0.0; 3], lights: Some(sun.clone()), ..white() };
    let coat = PageMaterial { clearcoat: Some(1.0), clearcoat_color: Some([0.9, 0.4, 0.2]), ..shiny(0.0, 0.5) };
    for (name, m) in [
        ("sheen", velvet(0.5, matte([0.1; 3]))),
        ("stretched", PageMaterial { anisotropy: Some(0.9), anisotropy_rotation: Some(0.5), ..shiny(1.0, 0.4) }),
        ("chalk", PageMaterial { diffuse_roughness: Some(1.0), ..matte([0.6, 0.3, 0.1]) }),
        ("dyed", coat.clone()),
        ("two ways", tipped(LEVEL, TIPPED, PageMaterial { metalness: Some(0.6), ..coat })),
    ] {
        let mut by = |e| {
            t.set_estimator(e);
            seen_in(&mut t, look(), &m, 0.5, 1e-4, 4096)
        };
        let (nee, bsdf, both) = (by(Estimator::Nee), by(Estimator::Bsdf), by(Estimator::Default));
        println!("{name}: {nee:.4?} {bsdf:.4?} {both:.4?}");
        for k in 0..3 {
            assert!((nee[k] - bsdf[k]).abs() < 0.03 * nee[k].max(0.02), "{name}: {nee:?} {bsdf:?}");
            assert!((nee[k] - both[k]).abs() < 0.03 * nee[k].max(0.02), "{name}: {nee:?} {both:?}");
        }
    }
}

#[test]
fn a_dyed_coat_colours_what_lies_under_it_and_more_at_a_slant() {
    let Some(mut t) = tracer() else { return };
    let coat = |color| PageMaterial { clearcoat: Some(1.0), clearcoat_color: color, ..matte([0.8; 3]) };
    let bare = seen(&mut t, &coat(None), 0.9);
    let ones = seen(&mut t, &coat(Some([1.0; 3])), 0.9);
    let red = seen(&mut t, &coat(Some([1.0, 0.5, 0.2])), 0.9);
    let mut under = |color| {
        let m = coat(Some([1.0, 0.5, 0.2]));
        seen(&mut t, &PageMaterial { color, ..m }, 0.3)
    };
    let (lit, black) = (under(Some([0.8; 3])), under(Some([0.0; 3])));
    let slant = [0, 1, 2].map(|k| lit[k] - black[k]);
    assert!((0..3).all(|k| (bare[k] - ones[k]).abs() < 0.004), "{bare:?} {ones:?}");
    assert!((red[0] - bare[0]).abs() < 0.01 && red[1] < 0.65 * bare[1] && red[2] < 0.35 * bare[2], "{red:?}");
    assert!(slant[1] / slant[0] < red[1] / red[0], "{slant:?} {red:?}");
}

/// A smooth coat keeps its clear highlight over a surface that faces another way.
#[test]
fn a_coat_faces_its_own_way() {
    let Some(mut t) = tracer() else { return };
    // Seen straight down, a small lamp shows in what is level and not in what is tipped.
    let lamp = Lights::new(&[fundacad_tracer::LightDesc {
        direction: [0.0, 0.0, 1.0],
        color: [1.0; 3],
        angular_radius: 6.0,
    }]);
    let look = || Look { sky_top: [0.0; 3], sky_bottom: [0.0; 3], lights: Some(lamp.clone()), ..white() };
    let black = PageMaterial { roughness: Some(0.05), metalness: Some(0.0), ..matte([0.0; 3]) };
    let mut by = |coat, base| seen_in(&mut t, look(), &tipped(coat, base, black.clone()), 0.9999, 1e-4, 1024)[1];
    let (level, bent) = (by(LEVEL, TIPPED), by(TIPPED, TIPPED));
    println!("level {level:.4} bent {bent:.4}");
    assert!(level > 20.0 * bent.max(1e-6), "{level} {bent}");
}

/// Light behind a wall a few free paths thick: scattering that goes on forward lets more of it through.
#[test]
fn scattering_forward_carries_more_light_through_a_wall() {
    let Some(mut t) = tracer() else { return };
    let sun = Lights::new(&[fundacad_tracer::LightDesc {
        direction: [0.0, 0.0, -1.0],
        color: [3.0; 3],
        angular_radius: 0.0,
    }]);
    let mut by = |lean: f32| {
        let m = PageMaterial {
            subsurface: Some(1.0),
            subsurface_radius: Some([1.0; 3]),
            subsurface_scale: Some(0.5),
            subsurface_direction: Some(lean),
            specular_intensity: Some(0.0),
            ..matte([0.9; 3])
        };
        let look = Look { sky_top: [0.0; 3], sky_bottom: [0.0; 3], lights: Some(sun.clone()), ..white() };
        seen_in(&mut t, look, &m, 0.9, 0.5, 2048)[1]
    };
    let (back, even, forward) = (by(-0.8), by(0.0), by(0.8));
    println!("back {back:.4} even {even:.4} forward {forward:.4}");
    assert!(even > 0.0 && forward > 1.1 * even && back < 0.95 * even, "{back} {even} {forward}");
}

/// A scan or a surface with no thickness: light that goes under it and gets out where the mesh is open stands for
/// plain diffuse light.
#[test]
fn light_that_leaves_an_open_mesh_under_the_surface_is_not_lost() {
    let Some(mut t) = tracer() else { return };
    let plain = |color| PageMaterial { specular_intensity: Some(0.0), ..matte(color) };
    let waxy = |color| PageMaterial {
        subsurface: Some(1.0),
        subsurface_radius: Some([1.0, 0.2, 0.1]),
        subsurface_scale: Some(1.0),
        ..plain(color)
    };
    let closed = cuboid(6.0, 6.0, 1.0);
    // A quad has six indices, the last face is the top and the one before it the bottom.
    let part = |faces: &[usize]| {
        let indices = faces.iter().flat_map(|f| closed.indices[f * 6..f * 6 + 6].to_vec()).collect();
        Mesh { indices, ..closed.clone() }
    };
    let (sheet, bowl) = (part(&[5]), part(&[0, 1, 2, 3, 5]));
    for (name, mesh) in [("sheet", sheet), ("no floor", bowl)] {
        let mut by = |m: &PageMaterial| seen_of(&mut t, white(), m, 0.9, mesh.clone(), 2048);
        let color = [0.8, 0.5, 0.3];
        let (got, want, full) = (by(&waxy(color)), by(&plain(color)), by(&waxy([1.0; 3])));
        println!("{name}: {got:.3?} for {want:.3?}, white {full:.3?}");
        assert!((0..3).all(|k| (got[k] - want[k]).abs() < 0.06), "{name}: {got:?} for {want:?}");
        assert!(full.iter().all(|f| (0.75..1.02).contains(f)), "{name}: {full:?}");
    }
}

/// What follows the color under it takes the one a graph paints there.
#[test]
fn a_sheen_without_a_color_follows_the_painted_base() {
    let Some(mut t) = tracer() else { return };
    // graph.wgsl: a constant color into register 1, the output's base color from there.
    let blue = vec![
        [2.0, 0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 1.0],
        [20.0, 0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0, 0.0],
    ];
    let red = PageMaterial { graph: blue, sheen_color: Some([1.0, 0.5, 0.5]), ..velvet(0.4, matte([1.0, 0.0, 0.0])) };
    let held = seen(&mut t, &red, 0.15);
    let follows = seen(&mut t, &PageMaterial { sheen_of_base: true, ..red }, 0.15);
    println!("held {held:?} follows {follows:?}");
    assert!(held[0] > follows[0] + 0.1 && follows[2] > follows[0] + 0.1, "{held:?} {follows:?}");
}
