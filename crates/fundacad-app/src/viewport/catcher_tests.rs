use super::*;
use crate::viewport::studio_look::{floor_at, floor_drawn};
use glam::Vec3;

const PLACED: Catcher = Catcher { position: [5.0, -3.0, -20.0], size: 80.0 };

#[test]
fn a_placed_catcher_survives_the_document_and_leaves_nothing_once_it_is_back_under_the_model() {
    let mut doc = Doc::new();
    write(&mut doc, Some(PLACED));
    doc[KEY]["tint"] = json!("kept");
    let moved = Catcher { size: 90.0, ..PLACED };
    write(&mut doc, Some(moved));
    assert_eq!(read(&doc), Some(moved));
    assert_eq!(doc[KEY]["tint"], "kept", "a newer build's keys stay");
    write(&mut doc, None);
    assert!(doc.is_empty());
}

#[test]
fn an_entry_that_is_no_catcher_leaves_the_floor_under_the_model() {
    for bad in
        [json!(3), json!({}), json!({"position": [1, 2], "size": 5}), json!({"position": [1, 2, "x"], "size": 5})]
    {
        let mut doc = Doc::new();
        doc.insert(KEY.into(), bad.clone());
        assert_eq!(read(&doc), None, "{bad}");
    }
    let mut doc = Doc::new();
    doc.insert(KEY.into(), json!({"position": [1e300, 0, 0], "size": -4}));
    assert_eq!(read(&doc), Some(Catcher { position: [FAR, 0.0, 0.0], size: SIDE.0 }));
}

#[test]
fn the_floor_lies_where_it_was_placed_and_sees_the_whole_model_above_it() {
    let (lo, hi) = (Vec3::new(-10.0, -10.0, 0.0), Vec3::new(10.0, 10.0, 30.0));
    assert_eq!(floor_at(lo, hi, None), floor_of(lo, hi));
    let f = floor_at(lo, hi, Some(PLACED.place())).unwrap();
    assert_eq!((f.centre, f.z, f.extent, f.height), ([5.0, -3.0], -20.0, 80.0, 50.0));
    let above = Catcher { position: [0.0, 0.0, 40.0], ..PLACED };
    assert_eq!(floor_at(lo, hi, Some(above.place())).unwrap().height, 0.0);
    assert_eq!(floor_at(Vec3::INFINITY, Vec3::NEG_INFINITY, Some(PLACED.place())), None, "no model casts nothing");
}

#[test]
fn realtime_draws_a_huge_catcher_only_round_the_model_and_never_past_its_edge() {
    let (lo, hi) = (Vec3::new(-10.0, -10.0, 0.0), Vec3::new(10.0, 10.0, 30.0));
    let drawn = |c: Catcher| floor_drawn(lo, hi, Some(c.place())).unwrap();
    assert_eq!(Some(drawn(PLACED)), floor_at(lo, hi, Some(PLACED.place())), "a small one is drawn whole");
    let huge = drawn(Catcher { size: 5000.0, ..PLACED });
    assert_eq!((huge.centre, huge.z, huge.extent, huge.height), ([0.0, 0.0], -20.0, 232.0, 50.0));
    let beside = drawn(Catcher { position: [2000.0, 0.0, -20.0], size: 4000.0 });
    assert_eq!((beside.centre, beside.extent), ([116.0, 0.0], 232.0));
}
