use glam::Vec3;

use super::*;

#[test]
fn the_bent_box_holds_the_surface_at_any_scale_either_way() {
    let at = (Vec3::ZERO, Vec3::ONE);
    let moves = (Vec3::new(-1., 0., 0.), Vec3::new(0., 0., 2.));
    assert_eq!(bent_box(at, moves, 0.), at);
    assert_eq!(bent_box(at, moves, 10.), (Vec3::new(-10., 0., 0.), Vec3::new(1., 1., 21.)));
    assert_eq!(bent_box(at, moves, -1.), (Vec3::new(0., 0., -2.), Vec3::new(2., 1., 1.)));
}

#[test]
fn the_overlay_is_capped_only_where_the_plane_runs_through_it() {
    let bent = bent_box((Vec3::ZERO, Vec3::splat(10.)), (Vec3::ZERO, Vec3::ZERO), 1.);
    assert!(body_cap(Some([0., 0., 1., 5.]), bent)[3] > 0.);
    assert_eq!(body_cap(Some([0., 0., 1., 50.]), bent)[3], 0.);
    assert_eq!(body_cap(None, bent)[3], 0.);
}

#[test]
fn the_cap_takes_the_bodys_paint_or_the_bodies_grey() {
    let painted = |c: serde_json::Value| Body {
        fields: [("partColor".to_string(), c)].into_iter().collect(),
        ..Default::default()
    };
    assert_eq!(cap_paint(None), UNPAINTED);
    assert_eq!(cap_paint(Some(&Body::default())), UNPAINTED);
    assert_eq!(cap_paint(Some(&painted("not a colour".into()))), UNPAINTED);
    let red = cap_paint(Some(&painted("#ff0000".into())));
    assert_eq!(red, [1., 0., 0.]);
    assert_eq!(cap_paint(Some(&painted("00ff00".into()))), [0., 1., 0.]);
}
