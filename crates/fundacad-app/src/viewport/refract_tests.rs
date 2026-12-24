use super::*;
use crate::prefs::render_mode::RenderMode;

fn cube(side: f32) -> (Vec<[f32; 3]>, Vec<u32>) {
    let p =
        (0..8).map(|i| [(i & 1) as f32 * side, ((i >> 1) & 1) as f32 * side, ((i >> 2) & 1) as f32 * side]).collect();
    let quads = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let idx = quads.iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).collect();
    (p, idx)
}

#[test]
fn a_cube_is_a_third_of_its_edge_thick() {
    let (p, i) = cube(6.0);
    let t = mean_thickness(p.into_iter(), &i).unwrap();
    assert!((t - 2.0).abs() < 1e-4, "{t}");
}

#[test]
fn a_flat_mesh_has_no_mean_thickness() {
    let p = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
    assert_eq!(mean_thickness(p.into_iter(), &[0, 1, 2]), None);
}

#[test]
fn the_chain_halves_down_to_a_few_texels() {
    assert_eq!(levels(1, 1), 1);
    assert_eq!(levels(16, 16), 2);
    assert_eq!(levels(2560, 1440), 8);
    let (w, h) = (2560u32, 1440u32);
    assert!((h >> (levels(w, h) - 1)) >= SMALLEST);
}

#[test]
fn the_cheap_copy_is_half_size() {
    assert_eq!(behind_size((1280, 800), Refraction::Full), (1280, 800));
    assert_eq!(behind_size((1280, 800), Refraction::Cheap), (640, 400));
    assert_eq!(behind_size((1, 1), Refraction::Cheap), (1, 1));
}

#[test]
fn performance_refracts_the_cheap_way() {
    use super::super::power;
    assert!(power::of(RenderMode::Normal).full_refraction);
    assert!(!power::of(RenderMode::Performance).full_refraction);
}

#[test]
fn refracting_glass_keeps_its_nearest_face_and_hides_nothing_behind() {
    let d = glass_depth(wgpu::TextureFormat::Depth32Float);
    assert_eq!(d.depth_write_enabled, Some(false), "edges and sketches drawn after the glass stay visible through it");
    assert_eq!(d.depth_compare, Some(wgpu::CompareFunction::LessEqual));
    let shader = include_str!("glass_walk.wgsl");
    let glass = &shader[shader.find("fn fs_glass_walk(").expect("the refracting shader")..];
    let fold = glass.find("s > w.a").expect("a face behind the nearest layer is dropped");
    assert!(glass[fold..].find("discard").is_some_and(|d| d < 80), "and discarded");
}

fn draw(ior: f32, distance: f32, rough: f32) -> [[f32; 4]; 4] {
    [[0.2, 0.4, 0.6, 9.0], [1.0, ior, 3.0, 1.0], [0.5, 0.7, 0.9, distance], [0.0, rough, 0.0, 0.0]]
}

#[test]
fn the_walk_holds_every_glass_draw_in_order_and_keeps_solids_apart() {
    let mut w = Walk::new();
    w.glass((Vec3::new(3.0, -8.0, 1.0), Vec3::new(9.0, -2.0, 7.0)), draw(1.52, 12.0, 0.3));
    w.glass((Vec3::new(-4.0, 5.0, 2.0), Vec3::new(1.0, 6.0, 11.0)), draw(0.4, 0.0, 0.0));
    assert_eq!((w.lo, w.hi), ([-4.0, -8.0, 1.0, 0.0], [9.0, 6.0, 11.0, 0.0]), "no solid drawn yet");
    let first = Medium { paint: [0.2, 0.4, 0.6, 1.52], absorb: [0.5, 0.7, 0.9, 12.0], finish: [0.3, 0.0, 0.0, 0.0] };
    let second = Medium { paint: [0.2, 0.4, 0.6, 1.0], absorb: [0.5, 0.7, 0.9, 0.0], finish: [0.0; 4] };
    assert_eq!(w.media[..2], [first, second], "an IOR under 1 bends nothing");

    w.solid((Vec3::new(-50.0, 3.0, 0.0), Vec3::new(-20.0, 9.0, 4.0)));
    assert_eq!((w.lo, w.hi), ([-4.0, -8.0, 1.0, 1.0], [9.0, 6.0, 11.0, 0.0]), "the glass box is the glass alone");
    assert_eq!((w.solid_lo, w.solid_hi), ([-50.0, 3.0, 0.0, 0.0], [-20.0, 9.0, 4.0, 0.0]));
}

#[test]
fn a_half_opaque_body_is_a_pane_that_bends_nothing() {
    let mut w = Walk::new();
    let rows = [[0.2, 0.4, 0.6, 9.0], [0.0, 1.5, 3.0, 0.25], [0.5, 0.7, 0.9, 12.0], [0.0, 0.3, 0.0, 0.0]];
    w.glass((Vec3::new(3.0, -8.0, 1.0), Vec3::new(9.0, -2.0, 7.0)), rows);
    let pane = Medium { paint: [0.75, 0.75, 0.75, 1.0], absorb: [0.2, 0.4, 0.6, 0.0], finish: [0.0, 0.25, 0.0, 0.0] };
    assert_eq!(w.media[0], pane);
}

#[test]
fn more_glass_than_media_still_grows_the_box() {
    let mut w = Walk::new();
    for i in 0..=MEDIA {
        let at = Vec3::splat(i as f32);
        w.glass((at, at + 1.0), draw(1.0 + i as f32, 0.0, 0.0));
    }
    assert_eq!(w.media[MEDIA - 1].paint[3], MEDIA as f32, "the last kept");
    let far = MEDIA as f32 + 1.0;
    assert_eq!(w.hi, [far, far, far, 0.0]);
}

#[test]
fn the_layers_span_the_glass_along_a_slanted_view() {
    let (lo, hi) = (Vec3::new(3.0, -8.0, 1.0), Vec3::new(9.0, -2.0, 21.0));
    let mut w = Walk::new();
    w.glass((lo, hi), draw(1.5, 0.0, 0.0));
    let forward = Vec3::new(0.5, 0.7, -0.4).normalize();
    w.look(forward);
    let plane = glam::Vec4::from(w.plane);
    let depths: Vec<f32> = (0..8)
        .map(|i| {
            let pick = |bit: usize, k: usize| if i >> bit & 1 == 1 { hi[k] } else { lo[k] };
            plane.dot(Vec3::new(pick(0, 0), pick(1, 1), pick(2, 2)).extend(1.0))
        })
        .collect();
    let (near, far) = depths.iter().fold((f32::MAX, f32::MIN), |(a, b), d| (a.min(*d), b.max(*d)));
    assert!(near > 0.0 && near < 2e-3, "{near}");
    assert!(far < 1.0 && far > 1.0 - 2e-3, "{far}");
    let step = plane.dot(((lo + hi) * 0.5 + forward).extend(1.0)) - plane.dot(((lo + hi) * 0.5).extend(1.0));
    assert!(step > 0.0, "deeper is farther from the eye");
}

#[test]
fn no_glass_leaves_the_plane_alone() {
    let mut w = Walk::new();
    w.look(Vec3::NEG_Z);
    assert_eq!(w.plane, [0.0; 4]);
}

#[test]
fn dense_glass_is_peeled_half_as_deep() {
    assert_eq!([0, DENSE, DENSE + 1, u32::MAX].map(peels_for), [PEELS, PEELS, PEELS / 2, PEELS / 2]);
}
