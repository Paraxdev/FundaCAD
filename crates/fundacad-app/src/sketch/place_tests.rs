use glam::DVec2;
use serde_json::json;

use super::place::{clamp, read, write, LabelDrag, PlaceAt};

#[test]
fn a_placement_is_kept_where_fc1_keeps_it() {
    let mut es = vec![json!({"type": "line", "id": "a", "x1": 0, "y1": 0, "x2": 10, "y2": 0})];
    let mut cs = vec![json!({"type": "angle", "id": "d1", "l1": "a", "l2": "b", "value": 30})];
    let line = PlaceAt::Entity { id: "a".into(), field: "length" };
    let angle = PlaceAt::Constraint { id: "d1".into() };
    write(&mut es, &mut cs, &line, Some(DVec2::new(0., 5.)));
    write(&mut es, &mut cs, &angle, Some(DVec2::new(1., 2.)));
    assert_eq!(es[0]["dimPlace"], json!({"length": {"ox": 0.0, "oy": 5.0}}));
    assert_eq!(cs[0]["place"], json!({"ox": 1.0, "oy": 2.0}));
    assert_eq!(read(&es, &cs, &line), Some(DVec2::new(0., 5.)));
    write(&mut es, &mut cs, &line, None);
    write(&mut es, &mut cs, &angle, None);
    assert!(es[0].get("dimPlace").is_none() && cs[0].get("place").is_none());
}

#[test]
fn a_placement_too_near_is_dropped_and_a_far_one_held() {
    assert_eq!(clamp(DVec2::new(1., 0.), 0.1), None);
    assert_eq!(clamp(DVec2::new(3.123456, 0.), 0.1), Some(DVec2::new(3.1235, 0.)));
    assert_eq!(clamp(DVec2::new(0., 100.), 0.1), Some(DVec2::new(0., 60.)));
}

#[test]
fn a_press_is_a_click_until_it_moves() {
    let mut d = LabelDrag {
        key: "k".into(),
        at: None,
        start_px: DVec2::ZERO,
        from: DVec2::new(1., 1.),
        base: DVec2::new(0., 2.),
        moved: false,
    };
    assert_eq!(d.to(DVec2::new(2., 2.), DVec2::new(5., 5.)), None);
    assert_eq!(d.to(DVec2::new(5., 0.), DVec2::new(2., 3.)), Some(DVec2::new(1., 4.)));
    assert!(d.moved);
}
