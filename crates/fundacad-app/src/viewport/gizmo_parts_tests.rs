use super::*;
use crate::viewport::gizmo::Kind;

fn doc(v: Value) -> Doc {
    v.as_object().unwrap().clone()
}

#[test]
fn the_hull_of_a_cube_seen_corner_on_is_its_outline() {
    let pts = [Vec2::new(0.0, 0.0), Vec2::new(4.0, 0.0), Vec2::new(4.0, 4.0), Vec2::new(0.0, 4.0), Vec2::new(2.0, 2.0)];
    let h = hull(&pts);
    assert_eq!(h.len(), 5);
    assert_eq!(h.first(), h.last());
    assert!(!h.contains(&Vec2::new(2.0, 2.0)));
    assert!(inside(&h, Vec2::new(1.0, 3.0)));
    assert!(!inside(&h, Vec2::new(5.0, 3.0)));
}

#[test]
fn a_square_slides_both_axes_it_spans_on_the_step_and_leaves_the_third() {
    let start = json!({"type": "move", "dx": 1.0, "dy": 0.0, "dz": 2.0});
    let f = slid(&start, Vec3::ZERO, 2, DVec3::new(3.2, -1.4, 9.0), 0.5);
    assert_eq!((f["dx"].clone(), f["dy"].clone(), f["dz"].clone()), (json!(4.0), json!(-1.5), json!(2.0)));
}

#[test]
fn a_resize_lands_the_extent_on_whole_steps_never_under_one() {
    assert!((snap_scale_factor(1.13, 20.0, 1.0) - 1.15).abs() < 1e-12);
    assert!((snap_scale_factor(0.001, 20.0, 1.0) - 0.05).abs() < 1e-12);
    assert_eq!(snap_scale_factor(1.3, 0.0, 1.0), 1.3);
}

#[test]
fn a_cube_writes_its_scale_just_before_the_move_and_takes_it_out_at_one() {
    let before =
        doc(json!({"features": [{"id": "f1", "type": "box"}, {"id": "f2", "type": "move", "bodies": ["b0"]}]}));
    let mut d = before.clone();
    d.insert("rollback".into(), json!(2));
    set_companion(&mut d, "f2", "f3", [2.0, 1.0, 1.0], Vec3::new(1.0, 2.0, 3.0)).unwrap();
    let list = d["features"].as_array().unwrap();
    assert_eq!(list[1]["id"], json!("f3"));
    assert_eq!(list[1]["sx"], json!(2.0));
    assert_eq!(list[1]["bodies"], json!(["b0"]));
    assert_eq!(list[1]["about"], json!([1.0, 2.0, 3.0]));
    assert_eq!(d["rollback"], json!(3));
    assert_eq!(companion(&d, &before, "f2").and_then(|c| c.get("id")), Some(&json!("f3")));
    assert_eq!(factors(companion(&d, &before, "f2")), [2.0, 1.0, 1.0]);
    // A later drag keeps the centre the first one scaled about.
    set_companion(&mut d, "f2", "f3", [2.0, 3.0, 1.0], Vec3::ZERO).unwrap();
    assert_eq!(d["features"][1]["sy"], json!(3.0));
    assert_eq!(d["features"][1]["about"], json!([1.0, 2.0, 3.0]));
    set_companion(&mut d, "f2", "f3", [1.0; 3], Vec3::ZERO).unwrap();
    assert_eq!(d["features"].as_array().unwrap().len(), 2);
    assert_eq!(d["rollback"], json!(2));
    assert!(companion(&d, &before, "f2").is_none());
}

#[test]
fn a_scale_already_in_the_document_is_not_the_cubes() {
    let before =
        doc(json!({"features": [{"id": "f1", "type": "scale", "about": [0, 0, 0]}, {"id": "f2", "type": "move"}]}));
    assert!(companion(&before, &before, "f2").is_none());
}

#[test]
fn the_origin_snaps_to_the_strongest_point_in_reach_then_the_nearest() {
    let to = |p: Vec3| Some(Vec2::new(p.x, p.y));
    let cands = [
        (Vec3::new(1.0, 0.0, 0.0), PointKind::Surface),
        (Vec3::new(3.0, 0.0, 0.0), PointKind::Middle),
        (Vec3::new(8.0, 0.0, 0.0), PointKind::Corner),
        (Vec3::new(30.0, 0.0, 0.0), PointKind::Corner),
    ];
    assert_eq!(pick_point(&cands, to, Vec2::ZERO, 10.0), Some((Vec3::new(8.0, 0.0, 0.0), PointKind::Corner)));
    assert_eq!(pick_point(&cands[..2], to, Vec2::ZERO, 10.0), Some((Vec3::new(3.0, 0.0, 0.0), PointKind::Middle)));
    assert_eq!(pick_point(&cands[3..], to, Vec2::ZERO, 10.0), None);
}

#[test]
fn edges_give_their_ends_and_middles_and_a_face_its_centre() {
    let pts = edge_points(&[vec![Vec3::ZERO, Vec3::new(4.0, 0.0, 0.0)]]);
    assert_eq!(pts.len(), 3);
    assert!(pts.contains(&(Vec3::new(2.0, 0.0, 0.0), PointKind::Middle)));
    let square = [
        [Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 2.0, 0.0)],
        [Vec3::ZERO, Vec3::new(2.0, 2.0, 0.0), Vec3::new(0.0, 2.0, 0.0)],
    ];
    assert!(centre(&square).unwrap().abs_diff_eq(Vec3::new(1.0, 1.0, 0.0), 1e-5));
    assert_eq!(centre(&[]), None);
}

#[test]
fn the_pattern_arrow_in_use_is_the_chosen_one() {
    let lin = json!({"axis": "Y"});
    assert_eq!(chosen(Kind::Linear, &lin, 1), Some(true));
    assert_eq!(chosen(Kind::Linear, &lin, 0), Some(false));
    assert_eq!(chosen(Kind::Linear, &json!({}), 0), Some(true));
    assert_eq!(chosen(Kind::Circular, &json!({"axis": "Z"}), 2), Some(true));
    assert_eq!(chosen(Kind::Circular, &json!({"axis": "Z"}), 0), Some(false));
    assert_eq!(chosen(Kind::Rect, &json!({}), 0), None);
    assert_eq!(chosen(Kind::Move, &json!({}), 0), None);
}

#[test]
fn a_square_slide_leaves_the_turn_and_the_third_axis_exactly_as_typed() {
    let start = json!({"type": "move", "dx": 0.3, "dy": 2.0, "dz": 1.23456, "rx": 170.0, "ry": 120.0, "rz": 0.0});
    let pivot = Vec3::new(4.0, -2.0, 7.0);
    let (_, t) = decompose(&start, pivot.as_dvec3());
    let f = slid(&start, pivot, 2, DVec3::new(3.2, -1.4, 9.0), 0.5);
    for k in ["rx", "ry", "rz", "dz"] {
        assert_eq!(f[k], start[k], "{k}");
    }
    let (_, moved) = decompose(&f, pivot.as_dvec3());
    assert!((moved.x - snap(t.x + 3.2, 0.5)).abs() < 1e-3);
    assert!((moved.y - snap(t.y - 1.4, 0.5)).abs() < 1e-3);
}

#[test]
fn the_push_grab_shrinks_with_the_handle() {
    let (root, tip) = (Vec2::ZERO, Vec2::new(45.0, 0.0));
    assert!(push_reach(root, tip, Vec2::new(20.0, 9.0), 1.0) <= 0.0);
    assert!(push_reach(root, tip, Vec2::new(38.0, 16.0), 1.0) <= 0.0);
    let small = Vec2::new(45.0 * 0.45, 0.0);
    assert!(push_reach(root, small, Vec2::new(9.0, 9.0), 0.45) > 0.0);
    assert!(push_reach(root, small, Vec2::new(9.0, 4.0), 0.45) <= 0.0);
}

#[test]
fn turning_copy_on_takes_the_resize_out_and_puts_the_marker_back() {
    let before =
        doc(json!({"features": [{"id": "f1", "type": "box"}, {"id": "f2", "type": "duplicate", "bodies": ["b0"]}]}));
    let mut d = before.clone();
    d.insert("rollback".into(), json!(2));
    set_companion(&mut d, "f2", "f3", [2.0, 1.0, 1.0], Vec3::ZERO).unwrap();
    let sid = companion(&d, &before, "f2").and_then(|c| c.get("id")?.as_str()).unwrap().to_string();
    set_companion(&mut d, "f2", &sid, [1.0; 3], Vec3::ZERO).unwrap();
    assert_eq!(d, {
        let mut b = before.clone();
        b.insert("rollback".into(), json!(2));
        b
    });
}

#[test]
fn a_push_under_zero_turns_and_cuts_but_a_split_only_turns() {
    let off = |v: f64| json!({"type": "offsetFace", "distance": v});
    assert_eq!(push_tone(Kind::OffsetFace, &off(-2.0)), (true, true));
    assert_eq!(push_tone(Kind::OffsetFace, &off(2.0)), (false, false));
    assert_eq!(push_tone(Kind::OffsetFace, &off(0.0)), (false, false));
    assert_eq!(push_tone(Kind::Draft, &json!({"type": "draft", "angle": -3.0})), (true, true));
    assert_eq!(push_tone(Kind::Split, &json!({"type": "split", "offset": -4.0})), (true, false));
    assert_eq!(push_tone(Kind::Split, &json!({"type": "split"})), (false, false));
}

#[test]
fn an_extrude_or_press_pull_arrow_reads_red_while_its_depth_is_under_zero() {
    let ext = |v: f64, op: &str| json!({"type": "extrude", "sketch": "s2", "distance": v, "operation": op});
    let pp = |v: f64| json!({"type": "press-pull", "distance": v, "operation": "join", "mode": "auto"});
    let tones: Vec<(bool, bool)> = [
        push_tone(Kind::Extrude, &ext(-3.5, "new")),
        push_tone(Kind::Extrude, &ext(-0.001, "join")),
        push_tone(Kind::Extrude, &ext(0.0, "join")),
        push_tone(Kind::Extrude, &ext(7.25, "join")),
        push_tone(Kind::Extrude, &ext(4.5, "cut")),
        push_tone(Kind::OffsetFace, &pp(-2.75)),
        push_tone(Kind::OffsetFace, &pp(0.0)),
        push_tone(Kind::OffsetFace, &pp(6.5)),
    ]
    .to_vec();
    let want = [
        (true, true),
        (true, true),
        (false, false),
        (false, false),
        (false, true),
        (true, true),
        (false, false),
        (false, false),
    ];
    assert_eq!(tones, want.to_vec());
}
