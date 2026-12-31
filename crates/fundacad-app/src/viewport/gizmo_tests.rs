use glam::{DQuat, DVec3, EulerRot, Vec2, Vec3};
use serde_json::{json, Value};

use super::*;

/// Where the kernel puts `p` for a move's values: turned about the origin (Rx Ry Rz), then translated.
fn placed(f: &Value, p: DVec3) -> DVec3 {
    let n = |k: &str| f.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let rot = DQuat::from_rotation_x(n("rx").to_radians())
        * DQuat::from_rotation_y(n("ry").to_radians())
        * DQuat::from_rotation_z(n("rz").to_radians());
    rot * p + DVec3::new(n("dx"), n("dy"), n("dz"))
}

fn near(a: DVec3, b: DVec3) {
    assert!(a.abs_diff_eq(b, 1e-3), "{a} != {b}");
}

#[test]
fn glam_xyz_is_the_kernels_intrinsic_order() {
    let (a, b, c) = (0.3, -0.7, 1.1);
    let q = DQuat::from_euler(EulerRot::XYZ, a, b, c);
    let k = DQuat::from_rotation_x(a) * DQuat::from_rotation_y(b) * DQuat::from_rotation_z(c);
    near(q * DVec3::new(1.0, 2.0, 3.0), k * DVec3::new(1.0, 2.0, 3.0));
}

#[test]
fn kinds_and_their_handles() {
    assert_eq!(kind(&json!({"type": "fillet"})), None);
    assert_eq!(kind(&json!({})), None);
    assert_eq!(kind(&json!({"type": "duplicate"})), Some(Kind::Move));
    assert_eq!(kind(&json!({"type": "patternCircular"})), Some(Kind::Circular));
    use Handle::*;
    assert_eq!(handles(Kind::Rect), vec![Arrow(0), Arrow(1)]);
    assert_eq!(handles(Kind::Linear), vec![Arrow(0), Arrow(1), Arrow(2)]);
    assert_eq!(
        handles(Kind::Move),
        vec![
            Arrow(0),
            Arrow(1),
            Arrow(2),
            Ring(0),
            Ring(1),
            Ring(2),
            Plane(0),
            Plane(1),
            Plane(2),
            Cube(0),
            Cube(1),
            Cube(2),
            Origin
        ]
    );
}

#[test]
fn compose_turns_about_the_pivot() {
    let pivot = DVec3::new(12.0, -4.0, 7.5);
    let mut f = json!({"id": "f3", "type": "move", "bodies": ["f1"]});
    let rot = DQuat::from_euler(EulerRot::XYZ, 0.2, -0.4, 0.9);
    compose(&mut f, pivot, rot, DVec3::new(3.0, 0.0, -2.0));
    near(placed(&f, pivot), pivot + DVec3::new(3.0, 0.0, -2.0));
    let (back, travel) = decompose(&f, pivot);
    near(travel, DVec3::new(3.0, 0.0, -2.0));
    near(back * DVec3::X, rot * DVec3::X);
    assert_eq!(f["bodies"], json!(["f1"]));
    let (still, none) = decompose(&json!({}), pivot);
    assert!(still.abs_diff_eq(DQuat::IDENTITY, 1e-12));
    near(none, DVec3::ZERO);
}

#[test]
fn pivot_of_undoes_the_move_and_leaves_patterns() {
    let f = json!({"type": "move", "dx": 5, "dy": -2, "rz": 90});
    let pivot = Vec3::new(10.0, 3.0, 1.0);
    let centre = placed(&f, pivot.as_dvec3()).as_vec3();
    near(pivot_of(Kind::Move, &f, centre).as_dvec3(), pivot.as_dvec3());
    near(anchor(Kind::Move, &f, pivot).as_dvec3(), centre.as_dvec3());
    assert_eq!(pivot_of(Kind::Linear, &f, centre), centre);
    assert_eq!(anchor(Kind::Rect, &f, pivot), pivot);
}

#[test]
fn a_move_arrow_slides_in_steps() {
    let start = json!({"id": "f3", "type": "move", "dx": 1.5, "bodies": ["f1"]});
    let pivot = Vec3::new(20.0, 5.0, -3.0);
    let f = dragged(Kind::Move, &start, pivot, Handle::Arrow(1), 13.7, 5.0, false);
    assert_eq!(f, json!({"id": "f3", "type": "move", "bodies": ["f1"], "dx": 1.5, "dy": 15.0}));
    let back = dragged(Kind::Move, &start, pivot, Handle::Arrow(0), -0.4, 5.0, false);
    assert_eq!(back["dx"], json!(0.0));
    let typed = dragged(Kind::Move, &start, pivot, Handle::Arrow(0), 2.4, 5.0, false);
    assert_eq!(typed["dx"], json!(5.0), "a typed value lands on the step lattice, as FundaCAD 1's snap(grab + travel)");
    let fine = dragged(Kind::Move, &json!({"type": "move", "dx": 0.1}), pivot, Handle::Arrow(0), 0.2, 0.1, false);
    assert_eq!(fine["dx"], json!(0.3));
}

#[test]
fn a_move_arrow_leaves_the_turn_and_the_other_axes_exactly_as_typed() {
    let start = json!({"type": "move", "dx": 0.123456, "dy": 2.0, "dz": 1.23456, "rx": 170.0, "ry": 120.0, "rz": 0.0});
    let pivot = Vec3::new(4.0, -2.0, 7.0);
    let (_, t) = decompose(&start, pivot.as_dvec3());
    let f = dragged(Kind::Move, &start, pivot, Handle::Arrow(1), 3.2, 0.5, false);
    for k in ["rx", "ry", "rz", "dx", "dz"] {
        assert_eq!(f[k], start[k], "{k}");
    }
    let (_, moved) = decompose(&f, pivot.as_dvec3());
    assert!((moved.y - snap(t.y + 3.2, 0.5)).abs() < 1e-3);
    assert!((moved.x - t.x).abs() < 1e-9 && (moved.z - t.z).abs() < 1e-9);
}

#[test]
fn a_move_ring_turns_in_fifteens_about_the_pivot_shift_in_ones() {
    let start = json!({"id": "f3", "type": "move", "dx": 4, "bodies": ["f1"]});
    let pivot = Vec3::new(20.0, 5.0, -3.0);
    let f = dragged(Kind::Move, &start, pivot, Handle::Ring(2), 37.0, 1.0, false);
    assert_eq!(f["rz"], json!(30.0));
    assert_eq!((f["rx"].clone(), f["ry"].clone()), (json!(0.0), json!(0.0)));
    near(placed(&f, pivot.as_dvec3()), placed(&start, pivot.as_dvec3()));
    let fine = dragged(Kind::Move, &start, pivot, Handle::Ring(0), 37.4, 1.0, true);
    assert_eq!(fine["rx"], json!(37.0));
    near(placed(&fine, pivot.as_dvec3()), DVec3::new(24.0, 5.0, -3.0));
}

#[test]
fn pattern_arrows_set_spacing_axis_and_angle() {
    let lin = json!({"id": "f4", "type": "patternLinear", "count": 4, "spacing": 64, "axis": "X"});
    assert_eq!(
        dragged(Kind::Linear, &lin, Vec3::ZERO, Handle::Arrow(2), -21.3, 2.0, false),
        json!({"id": "f4", "type": "patternLinear", "count": 4, "spacing": 42.0, "axis": "Z"})
    );
    let rect = json!({"type": "patternRect", "spacingX": 20, "spacingY": 30});
    let r = dragged(Kind::Rect, &rect, Vec3::ZERO, Handle::Arrow(1), 7.0, 5.0, false);
    assert_eq!(r, json!({"type": "patternRect", "spacingX": 20, "spacingY": 35.0}));
    let circ = json!({"type": "patternCircular", "angle": 360, "axis": "Z"});
    assert_eq!(dragged(Kind::Circular, &circ, Vec3::ZERO, Handle::Arrow(2), -97.0, 1.0, false)["angle"], json!(270.0));
    assert_eq!(dragged(Kind::Circular, &circ, Vec3::ZERO, Handle::Arrow(2), 40.0, 1.0, false)["angle"], json!(360.0));
    assert_eq!(dragged(Kind::Circular, &circ, Vec3::ZERO, Handle::Arrow(2), -3.4, 1.0, true)["angle"], json!(357.0));
}

#[test]
fn a_circular_arrow_switches_the_axis_through_the_same_point() {
    let named = json!({"type": "patternCircular", "axis": "Z"});
    assert_eq!(grabbed_axis(&named, 2), named);
    assert_eq!(grabbed_axis(&named, 0), json!({"type": "patternCircular", "axis": "X"}));
    let mid = json!({"type": "patternCircular", "axis": {"origin": [10.0, 4.5, 2.0], "dir": [0, 0, 1]}});
    assert_eq!(grabbed_axis(&mid, 2), mid);
    assert_eq!(grabbed_axis(&mid, 1)["axis"], json!({"origin": [10.0, 4.5, 2.0], "dir": [0.0, 1.0, 0.0]}));
    let edge = json!({"type": "patternCircular", "axis": {"origin": [1, 2, 3], "dir": [0, 0, 1]}, "axisRef": {"kind": "edge"}});
    assert_eq!(grabbed_axis(&edge, 2), json!({"type": "patternCircular", "axis": "Z"}));
}

#[test]
fn the_turn_line_and_where_a_circular_gizmo_sits() {
    assert_eq!(turn_line(&json!({"axis": "Y"})), Some((Vec3::ZERO, Vec3::Y)));
    assert_eq!(
        turn_line(&json!({"axis": {"origin": [1, 2, 3], "dir": [0, 0, 2]}})),
        Some((Vec3::new(1.0, 2.0, 3.0), Vec3::Z))
    );
    assert_eq!(turn_line(&json!({"axis": "Z", "axisRef": {}})), None);
    assert_eq!(turn_line(&json!({"axis": {"origin": [1, 2], "dir": [0, 0, 1]}})), None);
    let f = json!({"axis": {"origin": [10, 4, 0], "dir": [0, 0, 1]}});
    assert_eq!(anchor(Kind::Circular, &f, Vec3::new(30.0, -6.0, 5.0)), Vec3::new(10.0, 4.0, 5.0));
    assert_eq!(anchor(Kind::Circular, &json!({"axisRef": {}}), Vec3::new(3.0, 1.0, 2.0)), Vec3::new(3.0, 1.0, 2.0));
}

#[test]
fn wrap_takes_the_short_way() {
    assert_eq!(wrap(0.0), 0.0);
    assert_eq!(wrap(350.0), -10.0);
    assert_eq!(wrap(-350.0), 10.0);
    assert_eq!(wrap(170.0), 170.0);
}

#[test]
fn hit_picks_the_nearest_handle_within_reach() {
    let shapes = vec![
        (Handle::Arrow(0), vec![Vec2::new(100.0, 100.0), Vec2::new(168.0, 100.0)]),
        (Handle::Ring(2), vec![Vec2::new(130.0, 60.0), Vec2::new(130.0, 140.0)]),
    ];
    assert_eq!(hit(&[], Vec2::new(100.0, 100.0), 1.0), None);
    assert_eq!(hit(&shapes, Vec2::new(150.0, 104.0), 1.0), Some(Handle::Arrow(0)));
    assert_eq!(hit(&shapes, Vec2::new(133.0, 70.0), 1.0), Some(Handle::Ring(2)));
    assert_eq!(hit(&shapes, Vec2::new(131.0, 101.0), 1.0), Some(Handle::Arrow(0)));
    assert_eq!(hit(&shapes, Vec2::new(150.0, 114.0), 1.0), None);
    assert_eq!(hit(&shapes, Vec2::new(182.0, 100.0), 1.0), None);
}

#[test]
fn outline_sizes_handles_in_pixels() {
    let at = Vec3::new(5.0, -2.0, 1.0);
    let lines = outline(Kind::Move, at, 0.5);
    assert_eq!(lines.len(), 13);
    assert_eq!(lines[1], (Handle::Arrow(1), vec![at, at + Vec3::Y * 47.5]));
    let (h, ring) = &lines[5];
    assert_eq!(*h, Handle::Ring(2));
    assert_eq!(ring.len(), RING_STEPS + 1);
    assert!(ring.iter().all(|p| (p.distance(at) - 32.0).abs() < 1e-3 && (p.z - at.z).abs() < 1e-5));
    let rect = outline(Kind::Rect, at, 1.0);
    assert!(rect.iter().all(|(h, l)| matches!(h, Handle::Arrow(0 | 1)) && l.len() == 2 && l[0].distance(l[1]) == 45.0));
}

#[test]
fn a_value_bound_to_a_parameter_leaves_the_handles_off() {
    assert_eq!(kind(&json!({"type": "move", "dx": 4, "rz": 15})), Some(Kind::Move));
    assert_eq!(kind(&json!({"type": "move", "dx": "gap"})), None);
    assert_eq!(kind(&json!({"type": "duplicate", "ry": "tilt"})), None);
    assert_eq!(kind(&json!({"type": "patternLinear", "spacing": "pitch"})), None);
    assert_eq!(kind(&json!({"type": "patternLinear", "spacing": 12, "count": "n"})), Some(Kind::Linear));
    assert_eq!(kind(&json!({"type": "patternRect", "spacingX": 3, "spacingY": "row"})), None);
    assert_eq!(kind(&json!({"type": "patternCircular", "angle": "sweep"})), None);
    assert_eq!(kind(&json!({"type": "patternCircular", "angle": null})), Some(Kind::Circular));
    assert_eq!(kind(&json!({"type": "draft", "angle": "lean"})), None);
    assert_eq!(kind(&json!({"type": "fillet"})), None);
}

#[test]
fn a_linear_arrow_for_another_axis_spaces_the_copies_one_body_length_along_it() {
    let f = json!({"type": "patternLinear", "count": 4, "spacing": 30, "axis": "X"});
    let extent = Some(([5.0, -3.0, 2.0], [35.0, 9.5, 9.0]));
    assert_eq!(linear_axis(&f, 0, extent), f);
    assert_eq!(linear_axis(&f, 1, extent), json!({"type": "patternLinear", "count": 4, "spacing": 12.5, "axis": "Y"}));
    assert_eq!(linear_axis(&f, 2, extent), json!({"type": "patternLinear", "count": 4, "spacing": 7.0, "axis": "Z"}));
    assert_eq!(linear_axis(&f, 2, None), json!({"type": "patternLinear", "count": 4, "spacing": 20.0, "axis": "Z"}));
    let flat = Some(([0.0, 1.0, 4.0], [10.0, 1.0, 6.0]));
    assert_eq!(linear_axis(&f, 1, flat)["spacing"], json!(20.0));
}

#[test]
fn split_draft_and_face_offset_get_one_normal_arrow_unless_bound() {
    assert_eq!(kind(&json!({"type": "split", "plane": "XY"})), Some(Kind::Split));
    assert_eq!(kind(&json!({"type": "split", "planeId": "dp", "offset": 2})), None);
    assert_eq!(kind(&json!({"type": "split", "cutters": [{"sketch": "s1"}]})), None);
    assert_eq!(kind(&json!({"type": "draft", "angle": 3})), Some(Kind::Draft));
    assert_eq!(kind(&json!({"type": "offsetFace", "distance": "t"})), None);
    assert!(Kind::OffsetFace.along_normal() && !Kind::Move.along_normal());
    let arrow = outline_along(Vec3::ZERO, Vec3::NEG_Y, 0.5, 1.0);
    assert_eq!(arrow, vec![(Handle::Push(1), vec![Vec3::ZERO, Vec3::new(0.0, -22.5, 0.0)])]);
    let small = outline_along(Vec3::ZERO, Vec3::X, 1.0, 0.45);
    assert_eq!(small[0].1[1], Vec3::new(45.0 * 0.45, 0.0, 0.0));
}

#[test]
fn a_split_plane_is_the_frame_the_builder_names() {
    assert_eq!(split_plane(&json!({"plane": "XZ"})), Some((Vec3::ZERO, Vec3::NEG_Y)));
    assert_eq!(split_plane(&json!({})), None);
    let face = json!({"plane": {"origin": [1, 2, 3], "normal": [0, 0, 2], "xdir": [1, 0, 0]}});
    assert_eq!(split_plane(&face), Some((Vec3::new(1.0, 2.0, 3.0), Vec3::Z)));
}

#[test]
fn dragging_a_split_or_a_face_offset_adds_the_snapped_travel() {
    let f = json!({"type": "split", "plane": "XY", "offset": 2});
    assert_eq!(pushed(Kind::Split, &f, 0.0, 3.4, 1.0, false)["offset"], json!(5.0));
    assert_eq!(pushed(Kind::Split, &f, 0.0, -2.2, 1.0, false).get("offset"), None);
    let o = json!({"type": "offsetFace", "distance": 1});
    assert_eq!(pushed(Kind::OffsetFace, &o, 0.0, -0.26, 0.1, true)["distance"], json!(0.7));
    assert_eq!(along(Kind::OffsetFace, &o, 0.0), 1.0);
}

#[test]
fn a_draft_drag_reads_as_the_angle_about_its_neutral_line() {
    assert_eq!(draft_lever(Vec3::new(5.0, 0.0, 12.0), Vec3::new(0.0, 0.0, 2.0), "Z"), 10.0);
    assert_eq!(draft_lever(Vec3::new(5.0, 0.0, 12.0), Vec3::ZERO, "X"), 5.0);
    let f = json!({"type": "draft", "angle": 0});
    assert_eq!(pushed(Kind::Draft, &f, 10.0, 10.0, 1.0, false)["angle"], json!(-45.0));
    assert_eq!(pushed(Kind::Draft, &f, 10.0, -1000.0, 1.0, false)["angle"], json!(60.0));
    assert_eq!(pushed(Kind::Draft, &f, 10.0, -0.5, 1.0, true)["angle"], json!(2.9));
    assert_eq!(pushed(Kind::Draft, &f, 0.0, 5.0, 1.0, false), f);
    let d = draft_delta(30.0, 10.0);
    assert!((draft_angle(d, 10.0) - 30.0).abs() < 1e-9);
    assert!((along(Kind::Draft, &json!({"angle": 45}), 4.0) + 4.0).abs() < 1e-6);
}

#[test]
fn a_face_arrow_is_framed_by_the_first_face_alone() {
    let face = |x: f64| json!({"kind": "face", "point": [x, 0, 0], "body": "b"});
    let f = json!({"type": "offsetFace", "faces": [face(1.0), face(2.0)], "distance": 1});
    let mut g = f.clone();
    g["distance"] = json!(5);
    g["axis"] = json!("X");
    g["faces"][1] = face(3.0);
    assert_eq!(frame_key(Kind::OffsetFace, &f), frame_key(Kind::OffsetFace, &g));
    g["faces"][0] = face(4.0);
    assert_ne!(frame_key(Kind::OffsetFace, &f), frame_key(Kind::OffsetFace, &g));
    assert_eq!(frame_key(Kind::Draft, &json!({"faces": face(1.0)})), face(1.0).to_string());
}

#[test]
fn a_draft_on_its_neutral_plane_has_no_arrow() {
    let f = json!({"type": "draft", "angle": 45});
    assert_eq!(arrow_at(Kind::Draft, &f, Vec3::ZERO, Vec3::X, 0.0), None);
    assert_eq!(arrow_at(Kind::Draft, &f, Vec3::ZERO, Vec3::X, 2.0).map(|v| (v.x * 1e4).round()), Some(-2e4));
    assert_eq!(
        arrow_at(Kind::OffsetFace, &json!({"distance": 3}), Vec3::Z, Vec3::X, 0.0),
        Some(Vec3::new(3.0, 0.0, 1.0))
    );
}

#[test]
fn a_split_arrow_sits_on_the_bodies_the_engine_cuts() {
    assert_eq!(split_sources(&json!({"bodies": ["a"], "body": "b"})), json!({"bodies": ["a"]}));
    assert_eq!(split_sources(&json!({"bodies": [], "body": "b"})), json!({"bodies": ["b"]}));
    assert_eq!(split_sources(&json!({"body": ""})), json!({}));
}

#[test]
fn the_origin_wins_over_a_square_and_a_square_over_a_ring() {
    let square = vec![
        Vec2::new(10.0, 10.0),
        Vec2::new(30.0, 10.0),
        Vec2::new(30.0, 30.0),
        Vec2::new(10.0, 30.0),
        Vec2::new(10.0, 10.0),
    ];
    let shapes = vec![
        (Handle::Ring(0), vec![Vec2::new(0.0, 20.0), Vec2::new(40.0, 20.0)]),
        (Handle::Plane(2), square),
        (Handle::Origin, vec![Vec2::new(12.0, 12.0)]),
    ];
    assert_eq!(hit(&shapes, Vec2::new(25.0, 20.0), 1.0), Some(Handle::Plane(2)));
    assert_eq!(hit(&shapes, Vec2::new(14.0, 14.0), 1.0), Some(Handle::Origin));
    assert_eq!(hit(&shapes, Vec2::new(35.0, 21.0), 1.0), Some(Handle::Ring(0)));
    assert_eq!(hit(&shapes, Vec2::new(35.0, 35.0), 1.0), None);
}

#[test]
fn a_push_handle_shrinks_over_a_small_model_down_to_its_floor() {
    assert_eq!(push_scale(None, 1.0), 1.0);
    assert_eq!(push_scale(Some(1000.0), 1.0), 1.0);
    assert!((push_scale(Some(50.0), 1.0) - 0.5).abs() < 1e-6);
    assert_eq!(push_scale(Some(1.0), 1.0), 0.45);
}

#[test]
fn move_squares_and_cubes_keep_clear_of_the_arrows() {
    let lines = outline(Kind::Move, Vec3::ZERO, 1.0);
    let (_, square) = lines.iter().find(|(h, _)| *h == Handle::Plane(2)).unwrap();
    let c = square[..4].iter().copied().sum::<Vec3>() / 4.0;
    assert!(c.abs_diff_eq(Vec3::new(35.0, 35.0, 0.0), 1e-4));
    let (_, cube) = lines.iter().find(|(h, _)| *h == Handle::Cube(0)).unwrap();
    let c = cube.iter().copied().sum::<Vec3>() / 8.0;
    assert!(c.abs_diff_eq(Vec3::new(110.4, 0.0, 0.0), 1e-4));
}

#[test]
fn an_extrude_off_a_sketch_pushes_its_depth_and_leans_its_walls_as_fc1() {
    assert_eq!(kind(&json!({"type": "extrude", "sketch": "s1", "distance": 10})), Some(Kind::Extrude));
    assert_eq!(kind(&json!({"type": "extrude", "sketch": "s1", "thin": true})), None);
    let f = json!({"type": "extrude", "sketch": "s1", "distance": 10.0, "taper": 0.0});
    assert_eq!(pushed(Kind::Extrude, &f, 1.0, 4.6, 1.0, false)["distance"], json!(14.6), "no step, as FC1");
    assert_eq!(pushed(Kind::Extrude, &f, 1.0, 0.12345, 1.0, true)["distance"], json!(10.123));
    let lean = tapered(&f, 10.0, false)["taper"].as_f64().unwrap();
    assert_eq!(lean, -45.0);
    assert_eq!(tapered(&f, -1e6, false)["taper"], json!(88.0));
    let flat = json!({"type": "extrude", "sketch": "s1", "distance": 0.0, "taper": 3.0});
    assert_eq!(tapered(&flat, 5.0, false), flat);
}

#[test]
fn letting_go_of_the_depth_arrow_finishes_a_press_and_holds_a_drag() {
    let ext = json!({"id": "e1", "type": "extrude", "sketch": "s2", "distance": 7.5, "taper": 0.0});
    let push = json!({"id": "p1", "type": "press-pull", "face": {"kind": "face", "by": "nearest", "point": [3.1, -2.4, 6.7]},
        "distance": -4.25, "mode": "auto"});
    let offset = json!({"id": "o1", "type": "offsetFace", "faces": [], "distance": 2.5});
    let got: Vec<Release> = [&ext, &push, &offset]
        .into_iter()
        .flat_map(|f| [released(Handle::Push(2), false, f, Some(f)), released(Handle::Push(2), true, f, Some(f))])
        .collect();
    assert_eq!(got, [Release::Finish, Release::Hold, Release::Finish, Release::Hold, Release::Stay, Release::Stay]);
    let swung = json!({"id": "e1", "type": "extrude", "sketch": "s2", "distance": 7.5, "taper": 3.5});
    assert_eq!(released(Handle::Taper, false, &ext, Some(&swung)), Release::Finish);
    assert_eq!(released(Handle::Taper, false, &ext, Some(&ext)), Release::Stay);
    assert_eq!(released(Handle::Taper, true, &ext, Some(&ext)), Release::Finish);
}

#[test]
fn letting_go_of_the_taper_finishes_only_after_a_drag_with_depth() {
    let start = json!({"distance": 10.0, "taper": 0.0});
    assert!(!taper_commits(false, &start, Some(&start)), "a click that never travelled");
    assert!(taper_commits(true, &start, Some(&start)), "a drag back to where it began");
    assert!(taper_commits(
        false,
        &json!({"distance": 10.0, "taper": 0.0}),
        Some(&json!({"distance": 10.0, "taper": 2.0}))
    ));
    let flat = json!({"distance": 0.0005, "taper": 0.0});
    assert!(!taper_commits(true, &flat, Some(&flat)), "no depth to swing about");
}

#[test]
fn the_taper_leans_in_against_the_sketch_x_for_a_join_and_a_cut_as_fc1() {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    crate::sketch::add_sketch(&mut d, json!("XY")).unwrap();
    let f = json!({"type": "extrude", "sketch": "sketch1", "distance": 10.0, "taper": 0.0});
    assert!(extrude_side(&d, &f).unwrap().abs_diff_eq(Vec3::X, 1e-6), "extrudeTool.ts taperAxis is the sketch's +X");
    // inset = grabInset + (grabProj - proj): a drag toward -X insets the top, a positive taper leans the walls in.
    assert_eq!(tapered(&f, -10.0, false)["taper"], json!(45.0));
    assert_eq!(tapered(&f, 10.0, false)["taper"], json!(-45.0));
    let cut = json!({"type": "extrude", "sketch": "sketch1", "distance": -10.0, "taper": 0.0});
    assert_eq!(tapered(&cut, -10.0, false)["taper"], json!(45.0), "a cut's depth sign does not flip the drag");
    assert_eq!(tapered(&f, -1.0, true)["taper"], json!(5.7), "Shift snaps to a tenth");
}

#[test]
fn the_taper_handle_floats_past_the_far_face_and_only_with_depth() {
    let f = json!({"distance": 10.0});
    let at = taper_at(&f, Vec3::new(0.0, 0.0, 10.0), Vec3::Z, 0.5).unwrap();
    assert!(at.abs_diff_eq(Vec3::new(0.0, 0.0, 10.0 + TAPER_PX * 0.5), 1e-5));
    assert_eq!(TAPER_PX, 48.0, "extrudeTool.ts TAPER_ABOVE_PX");
    let cut = json!({"distance": -10.0});
    let at = taper_at(&cut, Vec3::new(0.0, 0.0, -10.0), -Vec3::Z, 0.5).unwrap();
    assert!(at.z < -10.0, "a cut's handle stands on the cut side, {at}");
    assert_eq!(taper_at(&json!({"distance": 0.9}), Vec3::ZERO, Vec3::Z, 1.0), None);
}

#[test]
fn the_depth_follows_the_cursor_along_the_normal_as_fc1() {
    let screen = |w: Vec3| Some(Vec2::new(w.x * 10.0, -w.z * 10.0));
    // Side on, the ray down -Y through x 3, z 7 passes the Z axis at 7.
    let ray = (Vec3::new(3.0, 50.0, 7.0), Vec3::NEG_Y);
    let r = follow::axis_drag_distance(Vec3::ZERO, Vec3::Z, ray, Vec2::ZERO, screen, 0.1).unwrap();
    assert!((r - 7.0).abs() < 1e-4, "{r}");
    // Looking straight down the axis the cursor's height drives it, up toward the viewer.
    let flat = |_: Vec3| Some(Vec2::new(100.0, 100.0));
    let down = (Vec3::new(0.0, 0.0, 50.0), Vec3::NEG_Z);
    let r = follow::axis_drag_distance(Vec3::ZERO, Vec3::Z, down, Vec2::new(100.0, 80.0), flat, 0.5).unwrap();
    assert!((r - 10.0).abs() < 1e-4, "{r}");
    let f = json!({"type": "extrude", "distance": 10.0});
    assert_eq!(follow::followed(&f, -3.14159)["distance"], json!(-3.142), "negative reads as a cut");
    assert_eq!(follow::followed(&f, -0.0001)["distance"], json!(0.0));
}

#[test]
fn the_depth_follows_from_where_the_cursor_took_over_both_ways() {
    // E seeds 0, the first reach taken (7.25 above the root) stands for it, not a jump to 7.25.
    assert_eq!(follow::follow_depth(None, 0.0, 7.25), (7.25, 0.0));
    assert_eq!(follow::follow_depth(Some(7.25), 0.0, 11.5), (7.25, 4.25));
    assert_eq!(follow::follow_depth(Some(7.25), 4.25, 2.0), (7.25, -5.25), "inward past zero is a cut");
    // A new frame mid follow (another area picked) carries on from the depth as it was.
    assert_eq!(follow::follow_depth(None, -5.25, -1.5), (3.75, -5.25));
    assert_eq!(follow::follow_depth(Some(3.75), -5.25, 6.0), (3.75, 2.25));
}

#[test]
fn a_new_extrude_whole_or_by_areas_and_a_press_pull_follow_the_cursor() {
    let face = json!({"kind": "face", "by": "nearest", "point": [4.5, -2.0, 7.0], "body": "body2"});
    let cases = [
        (json!({"type": "extrude", "distance": 0, "operation": "join", "sketch": "s1"}), true),
        (
            json!({"type": "extrude", "distance": 0, "sketch": "s1", "regions": [[13.0, 5.0, 0.0], [15.0, 6.0, 0.0]]}),
            true,
        ),
        (json!({"type": "press-pull", "distance": 0, "mode": "auto", "body": "body2", "face": face}), true),
        (json!({"type": "press-pull", "distance": 0, "body": "body2", "face": [face.clone(), face.clone()]}), true),
        (json!({"type": "offsetFace", "distance": 2.5, "faces": [face]}), false),
        (json!({"type": "extrude", "distance": 0, "sketch": "s1", "thin": true}), false),
        (json!({"type": "press-pull", "distance": "depth", "face": face}), false),
        (json!({"type": "move", "dx": 3.0}), false),
    ];
    let got: Vec<bool> = cases.iter().map(|(f, _)| follow::follows(f)).collect();
    assert_eq!(got, cases.iter().map(|(_, w)| *w).collect::<Vec<_>>());
}

#[test]
fn the_taper_arc_is_fc1s_21_px_sweep_with_its_crest_past_the_far_face() {
    let f = json!({"distance": 10.0});
    let c = taper_at(&f, Vec3::new(0.0, 0.0, 10.0), Vec3::Z, 0.5).unwrap();
    let arc = taper_arc(c, Vec3::X, Vec3::Z, 0.5);
    assert_eq!(arc.len(), feel::TAPER_ARC_STEPS + 1);
    let crest = arc.iter().map(|p| p.z).fold(f32::MIN, f32::max);
    assert!((crest - (10.0 + 69.0 * 0.5)).abs() < 1e-3, "48 px out plus the 21 px radius, {crest}");
    assert!(arc.iter().all(|p| (p.distance(c) - 21.0 * 0.5).abs() < 1e-4 && p.y.abs() < 1e-6));
    let (a, b) = (arc[0], arc[arc.len() - 1]);
    assert!((a.x + b.x).abs() < 1e-4 && a.x > 0.0, "the sweep centres on the normal");
    let cut = taper_arc(Vec3::ZERO, Vec3::X, -Vec3::Z, 1.0);
    assert!(cut.iter().all(|p| p.z < 0.0), "a cut's arc swings on the cut side");
}

#[test]
fn the_taper_guide_leans_from_the_wall_on_the_far_side_as_fc1() {
    let straight = json!({"distance": 10.0, "taper": 0.0});
    assert_eq!(taper_guide(&straight, Vec3::ZERO, Vec3::X, Vec3::Z, 5.0), None);
    let f = json!({"distance": 10.0, "taper": 30.0});
    let g = taper_guide(&f, Vec3::ZERO, Vec3::X, Vec3::Z, 5.0).unwrap();
    let base = Vec3::new(5.0, 0.0, 0.0);
    assert!(g[0].abs_diff_eq(base, 1e-6) && g[g.len() - 1].abs_diff_eq(base, 1e-6));
    assert!(g[1].abs_diff_eq(base + Vec3::Z * 6.0, 1e-5), "the straight wall, 0.6 of the depth");
    let leaning = g[g.len() - 2];
    let want = base + Vec3::new(-(30f32.to_radians().sin()), 0.0, 30f32.to_radians().cos()) * 6.0;
    assert!(leaning.abs_diff_eq(want, 1e-4), "a positive taper leans in, {leaning}");
}

#[test]
fn an_extrude_chosen_as_a_cut_draws_red_whichever_way_it_points() {
    let cut = json!({"type": "extrude", "distance": 5.0, "operation": "cut"});
    assert_eq!(parts::push_tone(Kind::Extrude, &cut), (false, true));
    let join = json!({"type": "extrude", "distance": -5.0, "operation": "join"});
    assert_eq!(parts::push_tone(Kind::Extrude, &join), (true, true));
    let new = json!({"type": "extrude", "distance": 5.0, "operation": "new"});
    assert_eq!(parts::push_tone(Kind::Extrude, &new), (false, false));
}

#[test]
fn a_press_pull_on_a_face_gets_the_face_arrow_framed_by_its_face() {
    let face = |x: f64| json!({"kind": "face", "by": "nearest", "point": [x, 7.5, -3.25], "body": "body2"});
    let f = json!({"type": "press-pull", "distance": 10, "mode": "auto", "face": face(12.5), "body": "body2"});
    assert_eq!(kind(&f), Some(Kind::OffsetFace));
    assert_eq!(kind(&json!({"type": "press-pull", "distance": "depth", "face": face(12.5)})), None);
    assert_eq!(frame_key(Kind::OffsetFace, &f), face(12.5).to_string());
    let mut g = f.clone();
    g["distance"] = json!(-4.5);
    assert_eq!(frame_key(Kind::OffsetFace, &f), frame_key(Kind::OffsetFace, &g));
    g["face"] = face(-6.0);
    assert_ne!(frame_key(Kind::OffsetFace, &f), frame_key(Kind::OffsetFace, &g));
    let n = Vec3::new(0.6, 0.0, 0.8);
    let at = arrow_at(Kind::OffsetFace, &g, Vec3::new(2.0, 1.0, -1.0), n, 0.0).expect("an arrow");
    assert!(at.abs_diff_eq(Vec3::new(-0.7, 1.0, -4.6), 1e-5), "{at}");
    assert_eq!(pushed(Kind::OffsetFace, &f, 0.0, 2.26, 0.5, false)["distance"], json!(12.5));
    assert_eq!(parts::push_tone(Kind::OffsetFace, &g), (true, true));
}

#[test]
fn a_round_face_press_pull_has_no_normal_arrow() {
    let pp = json!({"type": "press-pull", "distance": 1.25,
        "face": {"kind": "face", "by": "nearest", "point": [7.25, 3.5, 4.0], "body": "b3"}});
    assert_eq!(arrow_kind(&pp, true), None);
    assert_eq!(arrow_kind(&pp, false), Some(Kind::OffsetFace));
    let pattern = json!({"type": "patternLinear", "spacing": 6.5});
    assert_eq!([arrow_kind(&pattern, true), arrow_kind(&pattern, false)], [Some(Kind::Linear); 2]);
}

#[test]
fn a_move_is_still_only_while_every_offset_and_turn_is_within_a_billionth() {
    let base = json!({"type": "move", "id": "move4", "bodies": ["b2", "b7"], "dx": 0.0, "dy": 0.0, "dz": 0.0,
        "rx": 0.0, "ry": 0.0, "rz": 0.0});
    let with = |k: &str, v: f64| {
        let mut f = base.clone();
        f[k] = json!(v);
        f
    };
    assert!(still_move(&base));
    assert!(still_move(&json!({"type": "move", "bodies": ["b2"]})));
    assert!(!still_move(&with("dx", 0.5)));
    assert!(!still_move(&with("rz", -15.0)));
    assert!(!still_move(&with("ry", 2.75)));
    assert!(!still_move(&with("dz", -3.25)));
    assert!(still_move(&with("dx", 1e-12)));
    assert!(!still_move(&with("dy", 1e-6)));
    assert!(still_move(&with("dy", 0.9e-9)));
    assert!(still_move(&with("rx", -0.9e-9)));
    assert!(!still_move(&with("dy", 1.1e-9)));
    assert!(!still_move(&with("rx", -1.1e-9)));
    assert!(!still_move(&json!({"type": "duplicate", "bodies": ["b2"], "dx": 0.0, "dy": 0.0, "dz": 0.0})));
    assert!(!still_move(&json!({"bodies": ["b2"]})));
}

#[test]
fn a_shell_drags_its_thickness_inward_from_the_opening_and_never_under_zero() {
    let face = json!({"kind": "face", "point": [1, 2, 3], "body": "b"});
    let f = json!({"type": "shell", "thickness": 2, "faces": [face]});
    assert_eq!(kind(&f), Some(Kind::Shell));
    assert_eq!(arrow_kind(&f, true), Some(Kind::Shell));
    assert!(Kind::Shell.along_normal());
    assert_eq!(kind(&json!({"type": "shell", "thickness": "wall"})), None);
    assert_eq!(frame_key(Kind::Shell, &f), face.to_string());
    assert_eq!(pushed(Kind::Shell, &f, 0.0, 1.26, 0.5, false)["thickness"], json!(3.5));
    assert_eq!(pushed(Kind::Shell, &f, 0.0, -1.9, 0.1, true)["thickness"], json!(0.1));
    assert_eq!(pushed(Kind::Shell, &f, 0.0, -2.04, 0.1, true)["thickness"], json!(0.0));
    assert_eq!(pushed(Kind::Shell, &f, 0.0, -40.0, 1.0, false)["thickness"], json!(0.0));
    let at = Vec3::new(1.0, 2.0, 3.0);
    assert_eq!(arrow_at(Kind::Shell, &f, at, Vec3::NEG_Z, 0.0), Some(at));
    assert_eq!(parts::push_tone(Kind::Shell, &f), (false, false));
    assert_eq!(face_arrow(Kind::Shell, Vec3::Z), Vec3::NEG_Z);
    assert_eq!(face_arrow(Kind::OffsetFace, Vec3::Z), Vec3::Z);
}

#[test]
fn thicken_rides_the_face_offset_arrow_on_its_signed_thickness() {
    let t = json!({"type": "thicken", "faces": [], "thickness": 1});
    assert_eq!(kind(&t), Some(Kind::OffsetFace));
    assert_eq!(push_key(&t), "thickness");
    assert_eq!(along(Kind::OffsetFace, &t, 0.0), 1.0);
    let p = pushed(Kind::OffsetFace, &t, 0.0, -3.04, 0.5, false);
    assert_eq!(p["thickness"], json!(-2.0));
    assert_eq!(p.get("distance"), None);
    assert_eq!(push_key(&json!({"type": "offsetFace"})), "distance");
}

#[test]
fn a_ribs_arrow_carries_half_the_thickness_when_centred_and_all_of_it_on_a_side() {
    let f = json!({"type": "rib", "sketch": "s1", "thickness": 5.0, "side": "center"});
    assert_eq!(kind(&f), Some(Kind::Rib));
    assert_eq!(kind(&json!({"type": "rib", "thickness": 5.0})), None, "no line yet, nowhere to stand");
    let mut side = f.clone();
    side["side"] = json!("outside");
    assert_eq!((along(Kind::Rib, &f, 0.0), along(Kind::Rib, &side, 0.0)), (2.5, 5.0));
    let to = |f: &Value, travel: f64| pushed(Kind::Rib, f, 0.0, travel, 1.0, false)["thickness"].as_f64().unwrap();
    assert_eq!((to(&f, 1.6), to(&side, 1.6)), (8.0, 7.0));
    assert_eq!((to(&f, -40.0), to(&side, -40.0)), (1.0, 1.0), "never thinner than a step");
}

#[test]
fn a_pipes_arrow_carries_its_radius_and_changes_its_diameter() {
    let f = json!({"type": "pipe", "path": "s1", "diameter": 12.0});
    assert_eq!((kind(&f), along(Kind::Pipe, &f, 0.0)), (Some(Kind::Pipe), 6.0));
    assert_eq!(kind(&json!({"type": "pipe", "diameter": 12.0, "edges": []})), None, "no path yet, nowhere to stand");
    let to = |travel: f64| pushed(Kind::Pipe, &f, 0.0, travel, 1.0, false)["diameter"].as_f64().unwrap();
    assert_eq!((to(1.6), to(-40.0)), (15.0, 1.0), "never thinner than a step");
}

#[test]
fn emboss_depth_points_out_and_engrave_depth_points_in_with_positive_values() {
    let mut f = json!({"type": "emboss", "depth": 1.25, "operation": "join"});
    assert_eq!(kind(&f), Some(Kind::OffsetFace));
    let k = Kind::OffsetFace;
    assert_eq!(along(k, &f, 0.), 1.25);
    assert_eq!(parts::push_tone(k, &f), (false, false));
    assert_eq!(pushed(k, &f, 0., 0.75, 0.25, false)["depth"], json!(2.0));
    f["operation"] = json!("cut");
    assert_eq!(along(k, &f, 0.), -1.25);
    assert_eq!(parts::push_tone(k, &f), (true, true));
    assert_eq!(pushed(k, &f, 0., -0.75, 0.25, false), json!({"type":"emboss", "depth":2.0, "operation":"cut"}));
    assert_eq!(pushed(k, &f, 0., 2.0, 0.25, false)["depth"], json!(0.25));
    f["depth"] = json!("height");
    assert_eq!(kind(&f), None);
}

#[test]
fn a_head_on_face_arrow_points_in_the_direction_that_increases_depth() {
    assert_eq!(follow::screen_axis(Vec2::new(0.1, 0.2), true).normalize(), Vec2::NEG_Y);
    assert_eq!(follow::screen_axis(Vec2::ZERO, false).normalize(), Vec2::Y);
    let slanted = Vec2::new(7., -18.);
    assert_eq!(follow::screen_axis(slanted, true), slanted);
}
