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
fn hidden_lights_are_left_out_and_eight_is_the_most() {
    let mut off = lamp(Kind::Point);
    off.visible = false;
    assert_eq!(pack(&[off.clone()]).0, 0.0);
    let many = vec![lamp(Kind::Point); 12];
    assert_eq!(pack(&many).0, MAX as f32);
    assert_eq!(pack(&[off, lamp(Kind::Sun)]).0, 1.0);
}
