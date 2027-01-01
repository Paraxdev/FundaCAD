use super::*;
use glam::Vec4Swizzles;

/// [`super::plan`] with the floor under `bounds`, or none.
fn plan(lights: &[Light], bounds: Option<(Vec3, Vec3)>, floor: bool) -> Vec<Shadowed> {
    let under = bounds.filter(|_| floor).and_then(|(lo, hi)| studio_look::floor_of(lo, hi));
    super::plan(lights, bounds, under)
}

const BOX: (Vec3, Vec3) = (Vec3::new(-10.0, -10.0, 0.0), Vec3::new(10.0, 10.0, 20.0));

fn lamp(kind: Kind, at: [f64; 3], power: f64) -> Light {
    let mut l = Light::new(kind, "a", "a");
    l.position = at;
    let to = [-at[0], -at[1], 10.0 - at[2]];
    l.direction = super::super::lights::normalize(to);
    l.power = power;
    l
}

fn uv_depth(m: Mat4, p: Vec3) -> Vec3 {
    let c = m * p.extend(1.0);
    c.xyz() / c.w
}

fn covers(m: Mat4, p: Vec3) -> bool {
    let n = uv_depth(m, p);
    n.x.abs() <= 1.0 && n.y.abs() <= 1.0 && (0.0..=1.0).contains(&n.z)
}

#[test]
fn the_four_strongest_lamps_cast_and_the_rest_light_without() {
    let lights: Vec<Light> = (1..=6).map(|k| lamp(Kind::Point, [0.0, -200.0, 200.0], k as f64)).collect();
    let plan = plan(&lights, Some(BOX), false);
    let mut cast: Vec<usize> = plan.iter().map(|s| s.lamp).collect();
    cast.sort();
    assert_eq!(cast, [2, 3, 4, 5]);
    assert_eq!(plan[0].lamp, 5, "the strongest comes first");
}

#[test]
fn dark_hidden_and_turned_away_lamps_cast_nothing() {
    let mut off = lamp(Kind::Point, [0.0, -200.0, 200.0], 10.0);
    off.visible = false;
    let black = Light { color: 0, ..lamp(Kind::Point, [0.0, -200.0, 200.0], 10.0) };
    let mut away = lamp(Kind::Spot, [0.0, -200.0, 200.0], 10.0);
    away.direction = [0.0, -1.0, 0.0];
    away.spot_angle = 30.0;
    let lit = lamp(Kind::Point, [0.0, -200.0, 200.0], 10.0);
    let plan = plan(&[off, black, away, lit], Some(BOX), false);
    // The hidden light is not packed, so the lit one sits third among the packed lamps.
    assert_eq!(plan.iter().map(|s| s.lamp).collect::<Vec<_>>(), [2]);
    assert!(super::plan(&[lamp(Kind::Point, [0.0, 0.0, 100.0], 1.0)], None, None).is_empty());
}

#[test]
fn a_far_point_takes_one_map_round_the_model_and_one_inside_takes_six() {
    let far = plan(&[lamp(Kind::Point, [0.0, -300.0, 300.0], 10.0)], Some(BOX), true);
    assert_eq!(far[0].views.len(), 1);
    let floor = studio_look::floor_of(BOX.0, BOX.1);
    for p in studio_look::fit_points(BOX.0, BOX.1, floor) {
        assert!(covers(far[0].views[0], p), "{p} is outside the map");
    }
    let inside = plan(&[lamp(Kind::Point, [0.0, 0.0, 5.0], 10.0)], Some(BOX), false);
    assert_eq!(inside[0].views.len(), 6);
    assert!(matches!(inside[0].projection, Projection::Perspective { tan_half, .. } if tan_half == CUBE_TAN));
}

#[test]
fn every_point_round_a_lamp_falls_on_the_face_of_its_major_axis() {
    let at = Vec3::new(1.0, 2.0, 5.0);
    let plan = plan(&[lamp(Kind::Point, [1.0, 2.0, 5.0], 10.0)], Some(BOX), false);
    let views = &plan[0].views;
    for d in [Vec3::new(3.0, 1.0, -1.0), Vec3::new(-2.0, 0.5, 1.9), Vec3::new(0.1, 4.0, 3.9), Vec3::new(1.0, -5.0, 2.0)]
        .into_iter()
        .chain([Vec3::new(-0.3, 0.2, 2.0), Vec3::new(0.9, 1.0, -1.1)])
    {
        let a = d.abs();
        let face = if a.x >= a.y && a.x >= a.z {
            usize::from(d.x <= 0.0)
        } else if a.y >= a.z {
            2 + usize::from(d.y <= 0.0)
        } else {
            4 + usize::from(d.z <= 0.0)
        };
        let n = uv_depth(views[face], at + d);
        assert!(n.x.abs() <= 1.0 / CUBE_TAN + 1e-4 && n.y.abs() <= 1.0 / CUBE_TAN + 1e-4, "{d} on face {face}: {n}");
        assert!((0.0..=1.0).contains(&n.z));
    }
}

#[test]
fn a_narrow_spot_aims_its_map_down_its_cone() {
    let mut s = lamp(Kind::Spot, [0.0, -100.0, 100.0], 10.0);
    s.spot_angle = 10.0;
    let plan = plan(&[s.clone()], Some(BOX), true);
    let Projection::Perspective { tan_half, .. } = plan[0].projection else { panic!("a spot is seen in perspective") };
    assert!((tan_half - (5f32.to_radians() * 1.02).tan()).abs() < 1e-5);
    let down = Vec3::new(0.0, 100.0, -90.0).normalize() * 100.0 + Vec3::new(0.0, -100.0, 100.0);
    let n = uv_depth(plan[0].views[0], down);
    assert!(n.x.abs() < 1e-3 && n.y.abs() < 1e-3, "{n}");
}

#[test]
fn a_sun_is_fitted_like_the_key_from_where_it_shines() {
    let mut sun = lamp(Kind::Sun, [0.0; 3], 3.0);
    sun.direction = [0.0, 0.0, -1.0];
    sun.angle = 2.0;
    let plan = plan(&[sun], Some(BOX), false);
    let Projection::Ortho { side, depth } = plan[0].projection else { panic!("a sun is orthographic") };
    assert!(side > 20.0 && depth > 20.0, "{side} {depth}");
    assert!((plan[0].size - 1f32.to_radians().tan()).abs() < 1e-6);
    let top = uv_depth(plan[0].views[0], Vec3::new(0.0, 0.0, 20.0)).z;
    let bottom = uv_depth(plan[0].views[0], Vec3::new(0.0, 0.0, 0.0)).z;
    assert!(top < bottom, "the sun sees the top first");
}

#[test]
fn the_penumbra_grows_from_the_lamps_size() {
    let mut p = lamp(Kind::Point, [0.0, -300.0, 300.0], 10.0);
    p.radius = 12.0;
    let mut a = lamp(Kind::Area, [0.0, -300.0, 300.0], 10.0);
    a.size = [40.0, 10.0];
    assert_eq!(size(&p), 12.0);
    assert!((size(&a) - (400.0 / std::f32::consts::PI).sqrt()).abs() < 1e-4);
}

#[test]
fn layers_run_out_before_a_third_lamp_takes_six() {
    let inside: Vec<Light> = (0..3).map(|k| lamp(Kind::Point, [k as f64, 0.0, 5.0], 10.0 - k as f64)).collect();
    let far = lamp(Kind::Point, [0.0, -300.0, 300.0], 0.5);
    let mut all = inside.clone();
    all.push(far);
    let plan = plan(&all, Some(BOX), false);
    assert_eq!(plan.iter().map(|s| (s.lamp, s.first, s.views.len())).collect::<Vec<_>>(), [(0, 0, 6), (1, 6, 6)]);
    assert_eq!(layers(&plan), LAYERS);
}

#[test]
fn the_uniforms_place_each_lamp_at_its_packed_slot() {
    let mut sun = lamp(Kind::Sun, [0.0; 3], 3.0);
    sun.direction = [0.0, 0.0, -1.0];
    let lights = [lamp(Kind::Point, [0.0, 0.0, 5.0], 10.0), sun];
    let plan = plan(&lights, Some(BOX), true);
    let u = uniforms(&plan, 2.0);
    assert_eq!(u.info[0], 2.0);
    let sun_at = plan.iter().find(|s| s.lamp == 1).expect("the sun casts");
    assert_eq!(u.slot[1][..2], [sun_at.first as f32, 1.0]);
    assert_eq!(u.slot[1][3], 1.0);
    assert_eq!(u.slot[0][1], 6.0);
    assert_eq!(u.slot[2][0], -1.0);
    assert_eq!(u.view_proj[sun_at.first], sun_at.views[0].to_cols_array_2d());
    assert_eq!(uniforms(&[], 2.0).info[0], 0.0);
}

#[test]
fn the_maps_bake_again_when_a_lamp_moves_but_not_when_it_changes_colour() {
    let a = lamp(Kind::Point, [0.0, -300.0, 300.0], 10.0);
    let key = |l: &Light, rev, casters| baked(&plan(std::slice::from_ref(l), Some(BOX), true), rev, casters);
    let base = key(&a, 1, 7);
    assert_eq!(key(&Light { color: 0xff8000, ..a.clone() }, 1, 7), base);
    assert_eq!(key(&Light { power: 20.0, ..a.clone() }, 1, 7), base);
    assert_ne!(key(&Light { position: [0.0, -300.0, 310.0], ..a.clone() }, 1, 7), base);
    assert_ne!(key(&a, 2, 7), base);
    assert_ne!(key(&a, 1, 8), base);
}

#[test]
fn the_shadow_uniform_matches_the_shader_field_for_field() {
    use gpui_wgpu::wgpu::naga;
    use std::mem::offset_of;
    let module = naga::front::wgsl::parse_str(&crate::viewport::renderer::studio_source()).expect("parses");
    let (members, span) = module
        .types
        .iter()
        .find_map(|(_, ty)| match (&ty.name, &ty.inner) {
            (Some(n), naga::TypeInner::Struct { members, span }) if n == "LampShadows" => {
                Some((members.clone(), *span))
            }
            _ => None,
        })
        .expect("studio.wgsl has LampShadows");
    let rust = [
        ("view_proj", offset_of!(LampShadowUniforms, view_proj)),
        ("slot", offset_of!(LampShadowUniforms, slot)),
        ("fit", offset_of!(LampShadowUniforms, fit)),
        ("info", offset_of!(LampShadowUniforms, info)),
    ];
    let wgsl: Vec<_> = members.iter().map(|m| (m.name.clone().unwrap_or_default(), m.offset as usize)).collect();
    assert_eq!(wgsl, rust.map(|(n, o)| (n.to_string(), o)).to_vec());
    assert_eq!(span as usize, std::mem::size_of::<LampShadowUniforms>());
    let src = include_str!("studio.wgsl");
    assert!(src.contains(&format!("array<mat4x4<f32>, {LAYERS}>")));
}

#[test]
fn a_zero_degree_spot_still_has_a_finite_map() {
    let mut spot = lamp(Kind::Spot, [0.0, -100.0, 100.0], 10.0);
    spot.spot_angle = 0.0;
    let plan = plan(&[spot], Some(BOX), false);
    assert_eq!(plan.len(), 1);
    let Projection::Perspective { tan_half, .. } = plan[0].projection else { panic!("a spot is perspective") };
    assert!(tan_half > 0.0);
    assert!(plan[0].views.iter().all(|m| m.is_finite()));
    let u = uniforms(&plan, 2.0);
    assert!(u.fit.iter().flatten().all(|x| x.is_finite()));
}

#[test]
fn nan_sizes_and_angles_give_uniforms_that_equal_themselves() {
    let mut sun = lamp(Kind::Sun, [0.0, -200.0, 200.0], 3.0);
    sun.angle = f64::NAN;
    let mut spot = lamp(Kind::Spot, [0.0, -100.0, 100.0], 10.0);
    spot.spot_angle = f64::NAN;
    spot.radius = f64::INFINITY;
    let mut area = lamp(Kind::Area, [0.0, -200.0, 200.0], 10.0);
    area.size = [f64::NAN, 5.0];
    let lights = [sun, spot, area];
    for l in &lights {
        assert_eq!(size(l), 0.0);
    }
    let plan = plan(&lights, Some(BOX), false);
    assert_eq!(plan.len(), 3);
    let u = uniforms(&plan, 2.0);
    assert_eq!(u, u, "a NaN would make every frame look changed");
}
