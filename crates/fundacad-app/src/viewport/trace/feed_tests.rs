use super::feed::*;
use crate::viewport::camera::Camera as ViewCamera;
use crate::viewport::material::finish_of;
use crate::viewport::material_library::built_in;
use crate::viewport::scene::Body;
use crate::viewport::studio::key_direction;
use fundacad_tracer::{PageMaterial, Printed};
use glam::Vec3;

const KEY: [f32; 3] = [0.6, 0.0, 0.8];

fn triangle(normals: bool) -> Body {
    Body {
        id: "b1".into(),
        etag: "e7".into(),
        positions: vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
        normals: normals.then(|| vec![0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]),
        indices: vec![0, 1, 2],
        ..Default::default()
    }
}

#[test]
fn a_mesh_is_keyed_by_body_and_etag() {
    let b = triangle(true);
    let d = body_desc(&b, None, Default::default(), &[]);
    assert_eq!(d.key, "b1@e7");
    assert_eq!(d.id, "b1");
    assert_eq!(d.xf(), [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    let m = &d.materials[0];
    assert_eq!((m.metalness, m.roughness), (Some(METALNESS), Some(ROUGHNESS)));
}

#[test]
fn a_print_keeps_a_picked_finish_and_makes_the_rest_plastic() {
    let printed = |worn: bool| {
        let mut own = vec![page_material(None), page_material(built_in("wax").and_then(finish_of).as_ref())];
        print(&mut own, worn);
        own.iter().map(|m| m.printed).collect::<Vec<_>>()
    };
    assert_eq!(printed(false), [Printed::Plastic, Printed::Lines]);
    assert_eq!(printed(true), [Printed::Lines, Printed::Lines]);
    let kernel = |m: PageMaterial| fundacad_tracer::kernel_of([m].iter());
    let plain = page_material(None);
    assert_ne!(kernel(PageMaterial { printed: Printed::Lines, ..plain.clone() }), kernel(plain));
}

#[test]
fn a_mesh_without_normals_gets_flat_ones() {
    let m = mesh_of(&triangle(false), &[]);
    assert_eq!(m.positions.len(), 3);
    assert_eq!(m.normals, vec![[0.0, 0.0, 1.0]; 3]);
    assert_eq!(m.tri_count(), 1);
    let given = mesh_of(&triangle(true), &[]);
    assert_eq!(given.indices, vec![0, 1, 2]);
}

#[test]
fn the_traced_camera_looks_where_the_viewport_does() {
    let cam = ViewCamera::default();
    let c = camera_of(&cam, 1.5);
    let eye = Vec3::from(c.eye);
    let fwd = (Vec3::from(c.target) - eye).normalize();
    assert!((eye - cam.eye()).length() < 1e-4);
    assert!(fwd.dot((cam.target - cam.eye()).normalize()) > 0.9999);
    assert!(c.ortho.is_none());
    assert!((c.fov - crate::viewport::camera::fov_y().to_degrees()).abs() < 1e-4);
}

#[test]
fn the_background_round_trips_through_the_neutral_tone_map() {
    let bg = background_of([0x2a, 0x2e, 0x33]);
    assert!(bg.iter().all(|v| *v > 0.0 && *v < 0.1));
    let white = inverse_neutral([0.95, 0.95, 0.95]);
    assert!(white[0] > 0.95, "a light ground maps above itself, {white:?}");
}

#[test]
fn the_rig_is_key_and_fill_at_the_brightness() {
    let l = look_of(1.5, KEY, [0.1; 3], None, Default::default(), Default::default());
    let lights = l.lights.unwrap();
    let s = lights.as_slice();
    assert_eq!(s.len(), 2);
    assert_eq!(s[0].color, [KEY_INTENSITY * 1.5; 3]);
    assert_eq!(s[1].color, [FILL_INTENSITY * 1.5; 3]);
    assert_eq!(l.env_intensity, 1.5);
    assert_eq!(l.background, Some([0.1; 3]));
}

#[test]
fn the_key_light_shines_from_where_it_is_aimed() {
    let at = |azimuth, elevation| {
        let l = look_of(1.0, key_direction(azimuth, elevation), [0.1; 3], None, Default::default(), Env::default());
        let lit = l.lights.unwrap().as_slice().iter().map(|l| l.direction).collect::<Vec<_>>();
        (l, lit)
    };
    let ((a, lit_a), (b, lit_b)) = (at(-35.0, 25.0), at(110.0, 62.5));
    // The compiler works out some of these angles itself, which can round the last digit the other way.
    let same = |got: &[[f32; 3]], want: &[[f32; 3]]| {
        let close = got.iter().flatten().zip(want.iter().flatten()).all(|(g, w)| (g - w).abs() < 1e-6);
        assert!(got.len() == want.len() && close, "{got:?} is not {want:?}");
    };
    same(&[a.sun_dir, b.sun_dir], &[key_direction(-35.0, 25.0), key_direction(110.0, 62.5)]);
    same(&lit_a, &[key_direction(-35.0, 25.0), fill_direction()]);
    same(&lit_b, &[key_direction(110.0, 62.5), fill_direction()]);
    assert!(a != b, "a changed look restarts the trace");
}

#[test]
fn brightness_zero_leaves_the_scene_lamps_alone_to_light_the_model() {
    use fundacad_tracer::{Lamp, LampKind, Lamps};
    let lamps = Lamps::new(&[
        Lamp {
            kind: LampKind::Point,
            position: [3.2, -1.7, 4.4],
            color: [1.0, 0.8, 0.6],
            power: 250.0,
            ..Lamp::default()
        },
        Lamp {
            kind: LampKind::Sun,
            direction: [-0.3, 0.5, -0.81],
            color: [0.7, 0.9, 1.0],
            power: 3.5,
            ..Lamp::default()
        },
    ]);
    let ground = [0.21, 0.23, 0.26];
    let off = look_of(0.0, KEY, ground, None, lamps.clone(), Default::default());
    assert!(off.lights.unwrap().as_slice().is_empty());
    assert!(off.light_list().as_slice().is_empty());
    assert_eq!((off.env_intensity, off.sun_color), (0.0, [0.0; 3]));
    assert_eq!(off.lamps, lamps);
    assert_eq!(off.lamps.as_slice().len(), 2);
    assert_eq!((off.background, off.sky_top, off.sky_bottom), (Some(ground), ground, ground));
    let on = look_of(1.25, KEY, ground, None, lamps.clone(), Default::default());
    let colours: Vec<[f32; 3]> = on.lights.unwrap().as_slice().iter().map(|l| l.color).collect();
    assert_eq!(colours, vec![[KEY_INTENSITY * 1.25; 3], [FILL_INTENSITY * 1.25; 3]]);
    assert_eq!((on.env_intensity, on.lamps, on.background), (1.25, lamps, Some(ground)));
}

#[test]
fn traced_bloom_shows_under_its_threshold_or_on_a_shiny_model() {
    assert!(bloom_of(DEFAULT_BLOOM, [0.0; 3], 800, 600, false).is_none());
    assert!(bloom_of(DEFAULT_BLOOM, [0.0; 3], 800, 600, true).is_some(), "bloomWanted takes a bloomable model");
    assert!(bloom_of(0.0, [0.0; 3], 800, 600, true).is_none());
    let b = bloom_of(1.0, [0.0; 3], 800, 600, false).unwrap();
    assert!((b.strength - 0.7).abs() < 1e-6);
    assert!((b.threshold - 0.8).abs() < 1e-6);
    assert_eq!(b.side, 400);
    assert!(bloom_of(1.0, [1.0; 3], 800, 600, false).unwrap().threshold > 1.0, "the ground never blooms");
}

#[test]
fn realtime_bloom_runs_at_any_amount_but_only_with_a_glowing_face() {
    assert!(realtime_bloom_of(DEFAULT_BLOOM, [0.0; 3], 800, 600, false).is_none());
    assert!(realtime_bloom_of(1.0, [0.0; 3], 800, 600, false).is_none(), "a lit face never blooms on its own");
    assert!(realtime_bloom_of(0.0, [0.0; 3], 800, 600, true).is_none());
    let b = realtime_bloom_of(DEFAULT_BLOOM, [0.0; 3], 800, 600, true).unwrap();
    assert!((b.threshold - (2.0 - 1.2 * DEFAULT_BLOOM)).abs() < 1e-6);
    assert_eq!(Some(b), bloom_of(DEFAULT_BLOOM, [0.0; 3], 800, 600, true), "both read bloomSettings");
}

#[test]
fn a_material_reaches_the_tracer_as_three_would_copy_it() {
    use crate::viewport::material::finish_of;
    use crate::viewport::material_library::built_in;
    let finish = |id: &str| finish_of(built_in(id).unwrap()).unwrap();
    let lit = finish("light-green");
    let m = page_material(Some(&lit));
    assert_eq!(m.emissive, m.color);
    assert!((m.emissive_intensity.unwrap() - 0.8 * 4.0).abs() < 1e-6);
    assert!(!m.no_light);
    let paint = finish("carpaint-blue");
    let m = page_material(Some(&paint));
    assert_eq!((m.metalness, m.roughness, m.clearcoat), (Some(0.7), Some(0.32), Some(1.0)));
    assert_eq!((m.emissive, m.opacity), (None, None));
    let glass = page_material(Some(&finish("glass-green")));
    assert_eq!((glass.opacity, glass.transmission, glass.attenuation_distance), (None, Some(1.0), Some(30.0)));
    let wax = page_material(built_in("wax").and_then(finish_of).as_ref());
    assert_eq!((wax.subsurface, wax.subsurface_scale, wax.transmission), (Some(1.0), Some(1.5), None));
    let diamond = finish("diamond");
    assert_eq!(page_material(Some(&diamond)).dispersion, Some(5.0), "dispersion reaches the tracer");
    assert_eq!(page_material(Some(&lit)).dispersion, None);
}

#[test]
fn a_frame_with_an_unsampled_band_is_held_back() {
    let (w, h) = (40u32, 30u32);
    let mut px = vec![255u8; (w * h * 4) as usize];
    assert!(every_pixel_sampled(&px, w, h));
    for x in 0..w {
        px[(((h - 1) * w + x) * 4 + 3) as usize] = 0;
    }
    assert!(!every_pixel_sampled(&px, w, h), "the last row is not sampled yet");
    px.iter_mut().skip(3).step_by(4).for_each(|a| *a = 128);
    assert!(every_pixel_sampled(&px, w, h), "a coarse picture's marker alpha counts as sampled");
    assert!(!every_pixel_sampled(&px[..8], w, h), "a short buffer is not a whole frame");
}

#[test]
fn a_one_pixel_frame_is_checked_at_that_pixel() {
    assert!(every_pixel_sampled(&[9, 9, 9, 255], 1, 1));
    assert!(!every_pixel_sampled(&[9, 9, 9, 0], 1, 1));
}

#[test]
fn a_dressed_face_is_its_own_group_and_material_and_in_the_key() {
    use crate::viewport::material::Finish;
    use fundacad_tracer::material::Group;
    let mut b = triangle(true);
    b.positions.extend([1.0, 1.0, 0.0]);
    b.normals.as_mut().unwrap().extend([0.0, 0.0, 1.0]);
    b.indices = vec![0, 1, 2, 1, 3, 2, 0, 1, 3];
    b.face_ids = vec![0, 4, 4];
    let faces = vec![(4, Finish::plain(0xff0000))];
    let d = body_desc(&b, None, Default::default(), &faces);
    assert_eq!(d.key, "b1@e7#4");
    assert_eq!(d.materials.len(), 2);
    let m = mesh_of(&b, &faces);
    assert_eq!(m.groups, vec![Group { start: 0, count: 3, slot: 0 }, Group { start: 3, count: 6, slot: 1 }]);
}

#[test]
fn a_body_without_face_ids_numbers_its_faces_by_triangle() {
    use crate::viewport::material::Finish;
    use fundacad_tracer::material::Group;
    let mut b = triangle(true);
    b.positions.extend([1.0, 1.0, 0.0]);
    b.normals.as_mut().unwrap().extend([0.0, 0.0, 1.0]);
    b.indices = vec![0, 1, 2, 1, 3, 2];
    let m = mesh_of(&b, &[(1, Finish::plain(0xff0000))]);
    assert_eq!(m.groups, vec![Group { start: 0, count: 3, slot: 0 }, Group { start: 3, count: 3, slot: 1 }]);
}

#[test]
fn the_lens_focuses_on_the_target_and_only_with_blur_on_a_perspective_view() {
    let cam = crate::viewport::camera::Camera::default();
    assert!(lens_of(&cam, 1.5, 4.0, 0.0).is_none());
    let lens = lens_of(&cam, 1.5, 4.0, 0.5).unwrap();
    assert_eq!(lens.focus_distance, cam.distance);
    assert!(lens.aperture_radius > 0.0);
    let wide = lens_of(&cam, 1.5, 1.4, 1.0).unwrap();
    assert!(wide.aperture_radius >= lens.aperture_radius);
}

#[test]
fn a_bright_sun_in_a_panorama_stays_a_finite_half_float() {
    use crate::viewport::panorama::{hold, Pano, PanoLook};
    let id = 0x5a11_0000_0000_0002;
    let mut rgb = vec![[1.0f32; 3]; 8 * 4];
    rgb[5] = [2.0e5, 1.0e5, 7.0e4];
    hold(id, Pano { width: 8, height: 4, rgb });
    let look = PanoLook { id, turn: 0.0, exposure: 4.0 };
    let env = environment_of((crate::viewport::trace::rooms::Room::Studio, Some(look), false));
    assert!(env.rgba.iter().all(|h| h & 0x7c00 != 0x7c00), "no inf or NaN");
    assert!(env.rgba.iter().any(|h| *h == 0x7bff), "the sun is held at the largest half");
}

#[test]
fn an_imported_panorama_is_the_only_light_and_turns_with_its_own_field() {
    use crate::viewport::panorama::{hold, Pano, PanoLook};
    let id = 0x5a11_0000_0000_0003;
    hold(id, Pano { width: 2, height: 1, rgb: vec![[1.0; 3]; 2] });
    use crate::viewport::trace::TracePrefs;
    let room = TracePrefs { turn: 30.0, behind: true, ..Default::default() };
    let lit = look_of(1.0, KEY, [0.1; 3], None, Default::default(), Env::of(&room));
    assert_eq!((lit.env_turn, lit.environment_behind, lit.lights.unwrap().as_slice().len()), (30.0, true, 2));
    let hdr = TracePrefs { pano: Some(PanoLook { id, turn: 75.0, exposure: 0.0 }), ..room };
    let alone = look_of(1.0, KEY, [0.1; 3], None, Default::default(), Env::of(&hdr));
    assert_eq!((alone.env_turn, alone.lights.unwrap().as_slice().len()), (75.0, 0));
}
