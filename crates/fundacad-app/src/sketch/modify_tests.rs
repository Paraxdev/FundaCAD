use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{json, Value};

use super::*;

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(id: &str, x1: f64, y1: f64, x2: f64, y2: f64) -> Entity {
    Entity::Line { id: id.into(), x1, y1, x2, y2 }
}

fn close(v: &Value, k: &str, want: f64) {
    let got = v[k].as_f64().unwrap();
    assert!((got - want).abs() < 1e-6, "{k}: {got} != {want} in {v}");
}

#[test]
fn trim_cuts_a_line_back_to_the_crossings_either_side_of_the_click() {
    let ents = [line("a", 0.0, 0.0, 30.0, 0.0), line("b", 10.0, -5.0, 10.0, 5.0), line("c", 20.0, -5.0, 20.0, 5.0)];
    let cut = cutters(&ents, &[], "a");
    let pieces = trim(&ents[0], &cut, p(15.0, 0.0));
    assert_eq!(pieces.len(), 2);
    close(&pieces[0], "x1", 0.0);
    close(&pieces[0], "x2", 10.0);
    close(&pieces[1], "x1", 20.0);
    close(&pieces[1], "x2", 30.0);
    let end = trim(&ents[0], &cut, p(25.0, 0.0));
    assert_eq!(end.len(), 1);
    close(&end[0], "x2", 20.0);
}

#[test]
fn trim_deletes_a_curve_with_no_crossing_and_cuts_a_circle_to_the_far_arc() {
    let lone = [line("a", 0.0, 0.0, 10.0, 0.0)];
    assert!(trim(&lone[0], &cutters(&lone, &[], "a"), p(5.0, 0.0)).is_empty());
    let ents = [Entity::Circle { id: "c".into(), x: 0.0, y: 0.0, radius: 10.0 }, line("l", 0.0, -20.0, 0.0, 20.0)];
    let arc = trim(&ents[0], &cutters(&ents, &[], "c"), p(10.0, 0.0));
    assert_eq!(arc.len(), 1);
    assert_eq!(arc[0]["type"], "arc");
    close(&arc[0], "mx", -10.0);
    close(&arc[0], "my", 0.0);
}

#[test]
fn trim_on_an_arc_keeps_the_outer_spans() {
    let a = Entity::Arc { id: "a".into(), x1: 10.0, y1: 0.0, x2: -10.0, y2: 0.0, mx: 0.0, my: 10.0 };
    let ents = [a.clone(), line("l", 0.0, 0.0, 0.0, 20.0)];
    let pieces = trim(&a, &cutters(&ents, &[], "a"), p(-7.0, 7.0));
    assert_eq!(pieces.len(), 1);
    close(&pieces[0], "x1", 10.0);
    close(&pieces[0], "x2", 0.0);
    close(&pieces[0], "y2", 10.0);
}

#[test]
fn extend_runs_the_nearer_end_on_to_the_next_crossing() {
    let ents = [line("a", 0.0, 0.0, 10.0, 0.0), line("b", 25.0, -5.0, 25.0, 5.0), line("c", -8.0, -5.0, -8.0, 5.0)];
    let cut = cutters(&ents, &[], "a");
    let e = extend(&ents[0], &cut, p(9.0, 0.0)).unwrap();
    close(&e, "x1", 0.0);
    close(&e, "x2", 25.0);
    let s = extend(&ents[0], &cut, p(1.0, 0.0)).unwrap();
    close(&s, "x1", -8.0);
    assert!(extend(&ents[1], &cutters(&ents, &[], "b"), p(25.0, 4.0)).is_none());
}

#[test]
fn extend_grows_an_arc_along_its_circle() {
    let a = Entity::Arc { id: "a".into(), x1: 10.0, y1: 0.0, x2: 0.0, y2: 10.0, mx: 7.0710678, my: 7.0710678 };
    let ents = [a.clone(), line("l", -20.0, 0.0, 0.0, 0.0)];
    let e = extend(&a, &cutters(&ents, &[], "a"), p(1.0, 9.9)).unwrap();
    close(&e, "x1", 10.0);
    close(&e, "x2", -10.0);
    close(&e, "y2", 0.0);
}

#[test]
fn a_fillet_cuts_both_lines_to_tangent_points_of_the_arc() {
    let f = fillet((p(0.0, 0.0), p(20.0, 0.0)), (p(20.0, 0.0), p(20.0, 20.0)), 5.0).unwrap();
    assert_eq!(f.a, (p(0.0, 0.0), p(15.0, 0.0)));
    assert!((f.b.0 - p(20.0, 5.0)).length() < 1e-9 && f.b.1 == p(20.0, 20.0));
    close(&f.arc, "x1", 15.0);
    close(&f.arc, "y2", 5.0);
    let m = p(f.arc["mx"].as_f64().unwrap(), f.arc["my"].as_f64().unwrap());
    assert!((m.distance(p(15.0, 5.0)) - 5.0).abs() < 1e-9);
    assert!(fillet((p(0.0, 0.0), p(20.0, 0.0)), (p(20.0, 0.0), p(20.0, 20.0)), 30.0).is_none(), "too big");
    assert!(fillet((p(0.0, 0.0), p(10.0, 0.0)), (p(0.0, 5.0), p(10.0, 5.0)), 1.0).is_none(), "parallel");
}

#[test]
fn a_chamfer_cuts_both_lines_back_by_the_distance_and_bevels_between() {
    let (a, b, bevel) = chamfer((p(0.0, 0.0), p(20.0, 0.0)), (p(20.0, 20.0), p(20.0, 0.0)), 4.0).unwrap();
    assert_eq!(a, (p(0.0, 0.0), p(16.0, 0.0)));
    assert_eq!(b, (p(20.0, 20.0), p(20.0, 4.0)));
    close(&bevel, "x1", 16.0);
    close(&bevel, "y2", 4.0);
    assert!(chamfer((p(0.0, 0.0), p(20.0, 0.0)), (p(20.0, 0.0), p(20.0, 20.0)), 30.0).is_none(), "too big");
}

#[test]
fn a_break_splits_a_line_at_the_click_and_opens_a_circle() {
    let pieces = break_at(&line("l", 0.0, 0.0, 10.0, 0.0), p(3.0, 1.0));
    assert_eq!(pieces.len(), 2);
    close(&pieces[0], "x2", 3.0);
    close(&pieces[1], "x1", 3.0);
    close(&pieces[1], "x2", 10.0);
    let edge = break_at(&line("l", 0.0, 0.0, 10.0, 0.0), p(-5.0, 0.0));
    close(&edge[0], "x2", 0.2);
    let open = break_at(&Entity::Circle { id: "c".into(), x: 0.0, y: 0.0, radius: 5.0 }, p(5.0, 0.0));
    assert_eq!(open.len(), 1);
    assert_eq!(open[0]["type"], "arc");
}

#[test]
fn a_break_on_a_clockwise_arc_across_the_wrap_splits_at_the_click_or_the_nearer_end() {
    let (s, c) = (10f64.to_radians().sin() * 10.0, 10f64.to_radians().cos() * 10.0);
    let wrap = Entity::Arc { id: "a".into(), x1: -c, y1: -s, x2: -c, y2: s, mx: -10.0, my: 0.0 };
    let pieces = break_at(&wrap, p(-10.0, 0.0));
    close(&pieces[0], "x2", -10.0);
    close(&pieces[1], "x1", -10.0);
    let h = 50f64.sqrt();
    let quarter = Entity::Arc { id: "a".into(), x1: 0.0, y1: 10.0, x2: 10.0, y2: 0.0, mx: h, my: h };
    let before_start = break_at(&quarter, p(9.962, -0.8716));
    close(&before_start[0], "x2", 10.0 * 1.8f64.to_radians().cos());
}

#[test]
fn offset_grows_closed_shapes_and_shifts_lines_to_their_left() {
    let (c, linked) = offset(&json!({"type": "circle", "x": 0, "y": 0, "radius": 5}), 2.0).unwrap();
    assert!(linked);
    close(&c, "radius", 7.0);
    let (l, _) = offset(&json!({"type": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0}), 3.0).unwrap();
    close(&l, "y1", 3.0);
    close(&l, "y2", 3.0);
    let (r, linked) = offset(&json!({"type": "rectangle", "x": 0, "y": 0, "width": 10, "height": 4}), -1.0).unwrap();
    assert!(linked);
    close(&r, "width", 8.0);
    close(&r, "height", 2.0);
    assert!(offset(&json!({"type": "rectangle", "x": 0, "y": 0, "width": 10, "height": 4}), -2.0).is_none());
    let (poly, linked) =
        offset(&json!({"type": "polygon", "x": 0, "y": 0, "radius": 10, "sides": 4, "angle": 0}), 1.0).unwrap();
    assert!(!linked);
    close(&poly, "radius", 10.0 + 1.0 / (std::f64::consts::PI / 4.0).cos());
    assert!(offset(&json!({"type": "point", "x": 0, "y": 0}), 1.0).is_none());
}

#[test]
fn the_signed_offset_puts_the_copy_under_the_cursor() {
    let l = json!({"type": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0});
    assert!((signed_offset_at(&l, p(5.0, -2.0)).unwrap() + 2.0).abs() < 1e-9);
    let c = json!({"type": "circle", "x": 0, "y": 0, "radius": 5});
    assert!((signed_offset_at(&c, p(3.0, 0.0)).unwrap() + 2.0).abs() < 1e-9);
    let r = json!({"type": "rectangle", "x": 0, "y": 0, "width": 10, "height": 4});
    assert!((signed_offset_at(&r, p(0.0, 5.0)).unwrap() - 3.0).abs() < 1e-9);
}

#[test]
fn reflect_and_translate_move_every_point_and_turn_angles() {
    let a = json!({"type": "arc", "x1": 1, "y1": 1, "x2": 3, "y2": 1, "mx": 2, "my": 2});
    let m = reflect(&a, p(0.0, 0.0), p(1.0, 0.0));
    close(&m, "y1", -1.0);
    close(&m, "my", -2.0);
    let r = json!({"type": "rectangle", "x": 5, "y": 0, "width": 2, "height": 1, "angle": 30});
    let m = reflect(&r, p(0.0, 0.0), p(0.0, 1.0));
    close(&m, "x", -5.0);
    close(&m, "angle", 150.0);
    let s = translate(&json!({"type": "spline", "points": [{"x": 0, "y": 0}, {"x": 1, "y": 1}]}), p(2.0, 3.0));
    assert_eq!(s["points"][1], json!({"x": 3.0, "y": 4.0}));
}

#[test]
fn extend_keeps_a_clockwise_stored_arc_s_end_order() {
    let h = 50f64.sqrt();
    let arc = Entity::Arc { id: "a".into(), x1: 0.0, y1: 10.0, x2: 10.0, y2: 0.0, mx: h, my: h };
    let ents = [arc, line("l", -5.0, 0.0, -5.0, 20.0)];
    let grown = extend(&ents[0], &cutters(&ents, &[], "a"), p(1.0, 10.0)).unwrap();
    close(&grown, "x1", -5.0);
    close(&grown, "y1", 75f64.sqrt());
    close(&grown, "x2", 10.0);
    close(&grown, "y2", 0.0);
}

fn ell() -> Vec<Value> {
    vec![
        json!({"type": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0}),
        json!({"type": "line", "x1": 10, "y1": 10, "x2": 10, "y2": 0}),
    ]
}

#[test]
fn chain_offset_moves_every_piece_and_meets_them_at_the_corner() {
    let out = offset_chain(&ell(), 0, 1.0).unwrap();
    assert_eq!(out.len(), 2);
    let (a, b) = (&out[0].shape, &out[1].shape);
    close(a, "x1", 0.0);
    close(a, "y1", 1.0);
    close(a, "x2", 9.0);
    close(a, "y2", 1.0);
    close(b, "x1", 9.0);
    close(b, "y1", 1.0);
    close(b, "x2", 9.0);
    close(b, "y2", 10.0);
    assert_eq!((out[0].src, out[1].src), (0, 1));
    let back = offset_chain(&ell(), 1, -1.0).unwrap();
    close(&back[0].shape, "y1", 1.0);
}

#[test]
fn chain_offset_of_a_closed_loop_joins_the_last_corner_too() {
    let sq: Vec<Value> = [(0, 0, 10, 0), (10, 0, 10, 10), (10, 10, 0, 10), (0, 10, 0, 0)]
        .iter()
        .map(|(a, b, c, d)| json!({"type": "line", "x1": a, "y1": b, "x2": c, "y2": d}))
        .collect();
    let out = offset_chain(&sq, 0, 1.0).unwrap();
    assert_eq!(out.len(), 4);
    for piece in &out {
        for k in ["x1", "y1", "x2", "y2"] {
            let v = piece.shape[k].as_f64().unwrap();
            assert!((v - 1.0).abs() < 1e-6 || (v - 9.0).abs() < 1e-6, "{k} in {}", piece.shape);
        }
    }
    assert!(offset_chain(&sq, 0, 6.0).is_none(), "past the half width the loop is swallowed");
}

#[test]
fn chain_offset_skips_a_lone_curve_and_a_junction() {
    assert!(offset_chain(&ell()[..1], 0, 1.0).is_none());
    let mut three = ell();
    three.push(json!({"type": "line", "x1": 10, "y1": 0, "x2": 20, "y2": -5}));
    assert!(offset_chain(&three, 0, 1.0).is_none());
    assert_eq!(chain_members(&three, 0), [0]);
    assert_eq!(chain_members(&ell(), 1), [0, 1]);
}

#[test]
fn chain_offset_grows_an_arc_against_its_walk_and_flips_its_pair() {
    let shapes = vec![
        json!({"type": "line", "x1": 0, "y1": 0, "x2": 10, "y2": 0}),
        json!({"type": "arc", "x1": 10, "y1": 0, "x2": 10, "y2": 10, "mx": 15, "my": 5}),
    ];
    let out = offset_chain(&shapes, 0, -1.0).unwrap();
    close(&out[0].shape, "x2", 10.0);
    close(&out[0].shape, "y2", -1.0);
    let arc = &out[1].shape;
    let g = arc_geom(
        p(num(arc, "x1"), num(arc, "y1")),
        p(num(arc, "x2"), num(arc, "y2")),
        p(num(arc, "mx"), num(arc, "my")),
    )
    .unwrap();
    assert!((g.r - 6.0).abs() < 1e-6 && g.c.distance(p(10.0, 5.0)) < 1e-6);
    assert!(out[1].flip && !out[0].flip);
}

#[test]
fn rotate_turns_points_about_the_centre_and_a_rectangle_keeps_its_angle() {
    let l = rotate(&json!({"type": "line", "x1": 2, "y1": 0, "x2": 4, "y2": 0}), p(1.0, 0.0), 90.0);
    close(&l, "x1", 1.0);
    close(&l, "y1", 1.0);
    close(&l, "x2", 1.0);
    close(&l, "y2", 3.0);
    let r =
        rotate(&json!({"type": "rectangle", "x": 1, "y": 0, "width": 4, "height": 2, "angle": 30}), p(0.0, 0.0), -30.0);
    close(&r, "angle", 0.0);
    close(&r, "x", 30f64.to_radians().cos());
    close(&r, "width", 4.0);
}

#[test]
fn scale_moves_points_from_the_base_and_grows_lengths() {
    let c = scale(&json!({"type": "circle", "x": 3, "y": 1, "radius": 2}), p(1.0, 1.0), 2.0);
    close(&c, "x", 5.0);
    close(&c, "y", 1.0);
    close(&c, "radius", 4.0);
    let r = scale(&json!({"type": "rectangle", "x": 0, "y": 0, "width": 4, "height": 2}), p(2.0, 2.0), 0.5);
    close(&r, "x", 1.0);
    close(&r, "y", 1.0);
    close(&r, "width", 2.0);
    close(&r, "height", 1.0);
    let s = scale(&json!({"type": "spline", "points": [{"x": 2, "y": 0}, {"x": 0, "y": 2}]}), p(0.0, 0.0), 3.0);
    assert_eq!(pts(&s, "points"), [p(6.0, 0.0), p(0.0, 6.0)]);
}

#[test]
fn rotate_and_scale_treat_a_rectangle_as_centred_so_its_corners_follow() {
    use fundacad_sketch::geom::rect_corners;
    let corners =
        |r: &Value| rect_corners(num(r, "x"), num(r, "y"), num(r, "width"), num(r, "height"), num(r, "angle"));
    let src = json!({"type": "rectangle", "x": 2, "y": 1, "width": 4, "height": 2, "angle": 0});
    let want: Vec<DVec2> = corners(&src).iter().map(|c| rotate_point(p(c.x, c.y), p(0.0, 0.0), 90.0)).collect();
    let got = corners(&rotate(&src, p(0.0, 0.0), 90.0));
    for w in &want {
        assert!(got.iter().any(|g| p(g.x, g.y).distance(*w) < 1e-9), "{w} missing from {got:?}");
    }
    let scaled = corners(&scale(&src, p(0.0, 0.0), 2.0));
    assert!(scaled.iter().any(|g| p(g.x, g.y).distance(p(8.0, 4.0)) < 1e-9 && g.x.max(g.y) > 0.0), "{scaled:?}");
    assert!(scaled.iter().any(|g| p(g.x, g.y).distance(p(0.0, 0.0)) < 1e-9), "{scaled:?}");
}

#[test]
fn chain_offset_trims_a_reversed_spline_and_joins_the_next_spline() {
    let path = vec![
        json!({"type":"line","x1":3,"y1":7,"x2":13,"y2":7}),
        spline_json(&[p(13., 17.), p(13., 14.), p(13., 7.)]),
        spline_json(&[p(13., 17.), p(6., 17.), p(2., 17.)]),
    ];
    assert_eq!(chain_members(&path, 1), [0, 1, 2]);
    let pieces = offset_chain(&path, 1, -2.).unwrap();
    assert_eq!(pieces, offset_chain(&path, 0, 2.).unwrap());
    assert_eq!(pieces.len(), 3);
    assert_eq!(ends(&pieces[0].shape), (p(3., 9.), p(11., 9.)));
    assert_eq!(pts(&pieces[1].shape, "points"), [p(11., 9.), p(11., 14.), p(11., 15.)]);
    assert_eq!(pts(&pieces[2].shape, "points"), [p(11., 15.), p(6., 15.), p(2., 15.)]);
    assert!(offset_chain(&path, 0, 6.).is_none());
}

#[test]
fn a_curved_spline_meets_an_arc_on_the_offset_circle() {
    let path = vec![
        spline_json(&[p(3., 7.), p(7., 9.), p(13., 7.)]),
        json!({"type":"arc","x1":13,"y1":7,"mx":18,"my":12,"x2":13,"y2":17}),
    ];
    let pieces = offset_chain(&path, 0, 1.).unwrap();
    assert_eq!(pieces.len(), 2);
    let joined = ends(&pieces[0].shape).1;
    assert!(joined.distance(ends(&pieces[1].shape).0) < 1e-6);
    assert!((joined.distance(p(13., 12.)) - 4.).abs() < 1e-6);
    assert!(joined.distance(p(13., 7.)) < 4.);
}
