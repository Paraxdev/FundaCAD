use super::*;

fn lamp(kind: Kind) -> Light {
    let mut l = Light::new(kind, "a", "a");
    l.position = [10.0, 20.0, 30.0];
    l.direction = [0.0, 0.0, -1.0];
    l.power = 4.0 * std::f64::consts::PI;
    l
}

#[test]
fn a_point_light_carries_its_intensity_per_steradian() {
    let (n, p) = pack(&[lamp(Kind::Point)]);
    assert_eq!(n, 1.0);
    assert_eq!(p[0], [10.0, 20.0, 30.0, 0.0]);
    assert!((p[1][0] - 1.0).abs() < 1e-5);
}

#[test]
fn an_area_light_spreads_its_power_over_pi() {
    let (_, p) = pack(&[lamp(Kind::Area)]);
    assert!((p[1][0] - 4.0).abs() < 1e-5);
    assert_eq!(p[0][3], 2.0);
}

#[test]
fn a_sun_gives_the_direction_toward_it_and_its_strength() {
    let mut s = lamp(Kind::Sun);
    s.power = 3.0;
    let (_, p) = pack(&[s]);
    assert_eq!(p[0], [0.0, 0.0, 1.0, 3.0]);
    assert!((p[1][0] - 3.0).abs() < 1e-5);
}

#[test]
fn a_spot_blends_from_its_inner_to_its_outer_cone() {
    let mut s = lamp(Kind::Spot);
    s.spot_angle = 90.0;
    s.spot_blend = 0.5;
    let (_, p) = pack(&[s]);
    let outer = 45f32.to_radians().cos();
    assert!((p[1][3] - outer).abs() < 1e-5);
    assert!((p[2][3] - (outer + (1.0 - outer) * 0.5)).abs() < 1e-5);
}

#[test]
fn hidden_lights_are_left_out_and_past_the_limit_the_weakest() {
    let mut off = lamp(Kind::Point);
    off.visible = false;
    assert_eq!(pack(&[off.clone()]).0, 0.0);
    assert_eq!(pack(&[off.clone(), lamp(Kind::Sun)]).0, 1.0);
    let mut many: Vec<Light> = (0..MAX + 3).map(|i| Light { power: 1.0 + i as f64, ..lamp(Kind::Point) }).collect();
    many.push(off);
    many.push(Light { power: 0.1, ..lamp(Kind::Sun) });
    let shown = packed(&many);
    assert_eq!((shown.len(), left_out(&many)), (MAX, 4));
    assert_eq!((shown[0].power, shown[MAX - 1].kind), (5.0, Kind::Sun));
    assert_eq!(left_out(&many[..MAX]), 0);
}

#[test]
fn a_light_no_reflection_shows_is_marked_in_its_kind() {
    let (_, p) = pack(&[Light { in_reflections: false, ..lamp(Kind::Area) }]);
    assert_eq!(p[0][3], 6.0);
}
