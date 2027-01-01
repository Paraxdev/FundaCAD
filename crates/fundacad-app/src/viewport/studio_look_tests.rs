use super::*;

fn close(a: f32, b: f32, eps: f32) -> bool {
    (a - b).abs() <= eps
}

#[test]
fn the_floor_sits_at_the_model_bottom_under_its_footprint() {
    let f = floor_of(Vec3::new(-10.0, 0.0, 5.0), Vec3::new(30.0, 20.0, 40.0)).unwrap();
    assert_eq!(f.z, 5.0);
    assert_eq!(f.centre, [10.0, 10.0]);
    assert!(close(f.extent, 40.0 * EXTENT_SCALE, 1e-4));
    assert!(close(f.reach(), f.extent * REACH, 1e-4));
}

#[test]
fn the_contact_reach_stops_at_the_model_top_as_fundacad_1s_does() {
    let flat = floor_of(Vec3::new(0.0, 0.0, 1.0), Vec3::new(100.0, 50.0, 3.0)).unwrap();
    assert_eq!(flat.height, 2.0);
    assert!(close(flat.reach(), 2.0, 1e-5));
    let tall = floor_of(Vec3::ZERO, Vec3::new(10.0, 10.0, 100.0)).unwrap();
    assert!(close(tall.reach(), tall.extent * REACH, 1e-4));
    let sheet = floor_of(Vec3::ZERO, Vec3::new(10.0, 10.0, 0.0)).unwrap();
    assert_eq!(sheet.reach(), 1e-3);
}

#[test]
fn a_tiny_or_missing_model_gets_fundacad_1s_floor_or_none() {
    let f = floor_of(Vec3::ZERO, Vec3::splat(0.1)).unwrap();
    assert_eq!(f.extent, MIN_EXTENT);
    assert_eq!(floor_of(Vec3::INFINITY, Vec3::NEG_INFINITY), None);
}

#[test]
fn the_key_view_holds_the_model_and_the_floor() {
    let (lo, hi) = (Vec3::new(-5.0, -2.0, 0.0), Vec3::new(15.0, 8.0, 30.0));
    let floor = floor_of(lo, hi);
    for toward in [Vec3::new(40.0, -60.0, 80.0), Vec3::Z, Vec3::new(1.0, 0.0, 0.05)] {
        let (m, texel) = key_fit(lo, hi, floor, toward);
        assert!(texel > 0.0);
        let f = floor.unwrap();
        let h = f.extent * 0.5;
        let mut points = corners(lo, hi).to_vec();
        points.push(Vec3::new(f.centre[0] - h, f.centre[1] - h, f.z));
        points.push(Vec3::new(f.centre[0] + h, f.centre[1] + h, f.z));
        for p in points {
            let c = m.project_point3(p);
            assert!(c.x.abs() <= 1.0 && c.y.abs() <= 1.0, "{p} lands at {c}");
            assert!((0.0..=1.0).contains(&c.z), "{p} depth {}", c.z);
        }
    }
}

#[test]
fn nearer_the_key_reads_shallower_in_its_map() {
    let (m, _) = key_fit(Vec3::ZERO, Vec3::splat(10.0), None, Vec3::Z);
    assert!(m.project_point3(Vec3::new(5.0, 5.0, 10.0)).z < m.project_point3(Vec3::new(5.0, 5.0, 0.0)).z);
}

#[test]
fn the_contact_view_looks_up_from_the_floor_to_the_model_top() {
    let f = Floor { centre: [3.0, 4.0], z: 2.0, extent: 10.0, height: 5.0 };
    let m = contact_fit(f);
    let on = m.project_point3(Vec3::new(3.0, 4.0, 2.0));
    let top = m.project_point3(Vec3::new(3.0, 4.0, 2.0 + f.height));
    assert!(on.z >= 0.0 && on.z < 0.01);
    assert!(top.z > 0.99 && top.z <= 1.0);
    let corner = m.project_point3(Vec3::new(8.0, 9.0, 2.5));
    assert!(close(corner.x.abs(), 1.0, 1e-4) && close(corner.y.abs(), 1.0, 1e-4));
}

#[test]
fn a_constant_sky_lights_every_normal_alike() {
    let sh = irradiance_sh(|_| [0.5, 1.0, 2.0]);
    for d in [Vec3::Z, -Vec3::Z, Vec3::X, Vec3::new(1.0, -1.0, 0.5).normalize()] {
        let e = eval_sh(&sh, d);
        assert!(close(e[0], 0.5, 0.01) && close(e[1], 1.0, 0.01) && close(e[2], 2.0, 0.02), "{d}: {e:?}");
    }
}

#[test]
fn light_from_above_reaches_up_facing_normals_most() {
    let sh = irradiance_sh(|d| [d.z.max(0.0); 3]);
    let (up, side, down) = (eval_sh(&sh, Vec3::Z)[0], eval_sh(&sh, Vec3::X)[0], eval_sh(&sh, -Vec3::Z)[0]);
    // The exact means are 2/3, 1/4 and 0; nine coefficients ring a little.
    assert!(close(up, 2.0 / 3.0, 0.05) && close(side, 0.25, 0.05) && down.abs() < 0.05, "{up} {side} {down}");
}

#[test]
fn every_room_lights_and_the_flat_one_keeps_fundacad_1s_y_up_hemisphere() {
    for room in Room::ALL {
        let e = eval_sh(room_sh(room), Vec3::Z);
        assert!(e.iter().all(|v| v.is_finite() && *v > 0.0), "{room:?}: {e:?}");
    }
    let flat = room_sh(Room::None);
    assert!(eval_sh(flat, Vec3::Y)[2] > eval_sh(flat, -Vec3::Y)[2]);
    assert!(eval_sh(room_sh(Room::Bright), Vec3::Z)[1] > eval_sh(room_sh(Room::Dusk), Vec3::Z)[1]);
}

#[test]
fn the_uniform_carries_the_switches_and_lights() {
    let look = StudioLook {
        room: Room::Studio,
        pano: None,
        turn: 0.0,
        behind: false,
        key: [0.0, 0.0, 2.0],
        shadows: true,
        floor: true,
        placed: None,
        bloom: 0.4,
        refraction: Default::default(),
        rich: true,
    };
    let u = uniforms(look, Some((Vec3::ZERO, Vec3::splat(10.0))));
    assert_eq!(u.key, [0.0, 0.0, 1.0, KEY_INTENSITY]);
    assert_eq!(u.params[0], 2.0);
    assert!(u.params[1] > 0.0);
    assert_eq!(u.floor[2], 0.0);
    assert!(close(u.floor[3], 8.0, 1e-4));
    let off = uniforms(StudioLook { shadows: false, ..look }, None);
    assert_eq!(off.params[0], 1.0, "the catcher keeps the key's shadow, as the tracer's does");
    assert_eq!(off.floor[3], 0.0);
    assert_eq!(uniforms(StudioLook { shadows: false, floor: false, ..look }, None).params[0], 0.0);
}

#[test]
fn an_imported_panorama_lights_alone_with_its_own_diffuse_light() {
    use super::super::panorama::{hold, Pano, PanoLook};
    let id = 0x5eed_0000_0000_0001;
    let sky = (0..8).map(|i| if i < 4 { [2.0, 2.0, 2.0] } else { [0.0; 3] }).collect();
    hold(id, Pano { width: 4, height: 2, rgb: sky });
    let pano = PanoLook { id, turn: 0.0, exposure: 1.0 };
    let look = StudioLook {
        room: Room::Studio,
        pano: Some(pano),
        turn: 0.0,
        behind: false,
        key: [0.0, 0.0, 1.0],
        shadows: true,
        floor: true,
        placed: None,
        bloom: 0.0,
        refraction: Default::default(),
        rich: true,
    };
    let u = uniforms(look, None);
    assert_eq!((u.key[3], u.fill[3]), (0.0, 0.0));
    let sh = super::pano_sh(pano).unwrap();
    let up = eval_sh(&sh, Vec3::Z)[0];
    let down = eval_sh(&sh, -Vec3::Z)[0];
    // A white sky of radiance 4 above an unlit ground: about 4 lighting a face turned up, little a face turned down.
    assert!((up - 4.0).abs() < 0.5 && down < 0.5, "{up} {down}");
    let unknown = PanoLook { id: id + 1, ..pano };
    assert_eq!(uniforms(StudioLook { pano: Some(unknown), ..look }, None).key[3], KEY_INTENSITY);
}

#[test]
fn an_open_floor_sees_its_whole_sky() {
    assert_eq!(floor_sky_occlusion(Vec2::ZERO, 5.0, |_| None), 0.0);
    assert_eq!(floor_sky_occlusion(Vec2::ZERO, 0.0, |_| Some((0.1, 0.2))), 0.0);
}

#[test]
fn the_floor_under_an_overhang_is_darkest_in_the_middle_and_open_far_from_it() {
    let slab = |q: Vec2| (q.x.abs() < 3.0 && q.y.abs() < 3.0).then_some((1.0, 1.2));
    let middle = floor_sky_occlusion(Vec2::ZERO, 4.0, slab);
    let edge = floor_sky_occlusion(Vec2::new(2.9, 0.0), 4.0, slab);
    let beside = floor_sky_occlusion(Vec2::new(3.5, 0.0), 4.0, slab);
    let far = floor_sky_occlusion(Vec2::new(9.0, 0.0), 4.0, slab);
    assert!(middle > 0.8, "{middle}");
    assert!(middle > edge && edge > beside && beside > far, "{middle} {edge} {beside} {far}");
    assert_eq!(far, 0.0);
}

#[test]
fn a_body_standing_on_the_floor_hides_more_sky_than_one_held_high() {
    let low = floor_sky_occlusion(Vec2::ZERO, 4.0, |q: Vec2| (q.x > 0.5 && q.x < 1.5).then_some((0.0, 1.0)));
    let high = floor_sky_occlusion(Vec2::ZERO, 4.0, |q: Vec2| (q.x > 0.5 && q.x < 1.5).then_some((2.0, 3.0)));
    assert!(low > high && high > 0.0, "{low} {high}");
}

#[test]
fn a_thin_plate_on_the_floor_hides_only_the_low_sky_beside_it() {
    let plate = |q: Vec2| (q.x > 0.5 && q.x < 4.0 && q.y.abs() < 4.0).then_some((0.0, 0.02));
    let block = |q: Vec2| (q.x > 0.5 && q.x < 4.0 && q.y.abs() < 4.0).then_some((0.0, 3.0));
    let thin = floor_sky_occlusion(Vec2::ZERO, 4.0, plate);
    let tall = floor_sky_occlusion(Vec2::ZERO, 4.0, block);
    assert!(thin < 0.01 && tall > 0.2, "{thin} {tall}");
}

#[test]
fn rings_that_overlap_in_elevation_count_once() {
    let wall = |q: Vec2| (q.x > 0.5).then_some((0.0, 100.0));
    let hidden = floor_sky_occlusion(Vec2::ZERO, 4.0, wall);
    // A tall wall beside the point hides about half the sky, never more for adding rings behind it.
    assert!(hidden > 0.3 && hidden <= 0.5001, "{hidden}");
}

#[test]
fn the_stored_heights_are_a_share_of_the_model_in_any_unit() {
    let f = |extent: f32, height: f32| Floor { centre: [0.0; 2], z: 0.0, extent, height };
    assert_eq!(height_scale(f(48_000.0, 30_000.0)), 30_000.0);
    assert!(height_scale(f(10.0, 0.0)) > 0.0);
}

#[test]
fn turned_coefficients_are_those_of_the_turned_light() {
    use crate::viewport::panorama::uv;
    let of = |turn: f32| {
        move |d: Vec3| {
            let (u, v) = uv(d, turn);
            let a = u * std::f32::consts::TAU;
            [1.0 + a.cos() * (1.0 - v), 1.0 + a.sin() * v, 1.0 + (2.0 * a).sin()]
        }
    };
    let (got, want) = (turned_sh(irradiance_sh(of(0.0)), 70.0), irradiance_sh(of(70.0)));
    for k in 0..9 {
        (0..3).for_each(|i| assert!((got[k][i] - want[k][i]).abs() < 1e-2, "{k} {i}: {got:?} {want:?}"));
    }
}

#[test]
fn a_room_turns_by_its_setting_and_the_shader_is_told() {
    let look = StudioLook {
        room: Room::Warm,
        pano: None,
        turn: 90.0,
        behind: true,
        key: [0.0, 0.0, 1.0],
        shadows: false,
        floor: false,
        placed: None,
        bloom: 0.0,
        refraction: Default::default(),
        rich: true,
    };
    let u = uniforms(look, None);
    assert_eq!(&u.lamp_count[2..], &[0.25, 2.0]);
    let pano = super::super::panorama::PanoLook { id: 1, turn: 90.0, exposure: 0.0 };
    assert_eq!(uniforms(StudioLook { pano: Some(pano), ..look }, None).lamp_count[3], 1.0);
    assert_eq!(uniforms(StudioLook { behind: false, ..look }, None).lamp_count[3], 0.0);
    // The flat room is the hemisphere itself, so it is not added a second time.
    assert_eq!(uniforms(StudioLook { room: Room::None, ..look }, None).lamp_count[3], 1.0);
    assert_ne!(u.sh, uniforms(StudioLook { turn: 0.0, ..look }, None).sh);
}
