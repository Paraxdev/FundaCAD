use fundacad_client::Doc;
use fundacad_freeform::vec3;
use serde_json::{json, Value};

use super::*;

fn doc(sketches: Value) -> Doc {
    json!({"version": 1, "features": sketches}).as_object().unwrap().clone()
}

fn sketch(id: &str, plane: &str, entities: Value) -> Value {
    json!({"id": id, "type": "sketch", "plane": plane, "entities": entities})
}

fn line(id: &str, a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"type": "line", "id": id, "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]})
}

fn block(x: f64, y: f64) -> Value {
    json!({"type": "rectangle", "id": "r1", "x": x, "y": y, "width": 10, "height": 6})
}

/// A bent line, then a plate with a hole and a small area beside it.
fn two() -> Vec<Drawn> {
    all(&doc(json!([
        sketch("s1", "XZ", json!([line("a", [0., 0.], [40., 0.]), line("b", [40., 30.], [40., 0.])])),
        sketch(
            "s2",
            "XY",
            json!([block(30.0, 4.0), {"type": "circle", "id": "c1", "x": 30, "y": 4, "radius": 2},
                {"type": "circle", "id": "c2", "x": -20, "y": 0, "radius": 1}])
        ),
    ])))
}

fn bounds(cage: &Cage, at: P3) -> (P3, P3) {
    let spots = cage.spots().unwrap();
    let all = spots.iter().map(|p| vec3::add(*p, at));
    all.fold(([f64::MAX; 3], [f64::MIN; 3]), |(l, h), p| {
        (std::array::from_fn(|i| l[i].min(p[i])), std::array::from_fn(|i| h[i].max(p[i])))
    })
}

fn made(s: &Start, d: &[Drawn]) -> (P3, P3) {
    let (cage, at) = s.cage(d).unwrap();
    cage.check().unwrap();
    assert!(cage.is_closed() && cage.volume() > 0.0);
    bounds(&cage, at)
}

fn close(a: (P3, P3), low: P3, high: P3) {
    let off = vec3::distance(a.0, low).max(vec3::distance(a.1, high));
    assert!(off < 1e-3, "{a:?}");
}

#[test]
fn an_area_rises_from_where_it_was_drawn_with_its_hole() {
    let d = two();
    let mut s = start(Form::Extrusion, None, &d).unwrap();
    assert_eq!((s.from.sketch, s.from.piece), (1, 0));
    assert_eq!((s.sizes[0], s.counts), (5.0, [8, 2, 0]));
    close(made(&s, &d), [25.0, 1.0, 0.0], [35.0, 7.0, 5.0]);
    assert!(s.set_size(0, -8.0) && !s.set_size(0, 0.0));
    close(made(&s, &d), [25.0, 1.0, -8.0], [35.0, 7.0, 0.0]);
    let cage = s.cage(&d).unwrap().0;
    let (edges, faces) = (cage.edges().len(), cage.faces.len());
    assert_eq!(cage.points.len() + faces, edges, "one hole goes through it");
    assert_eq!(offer(&s, &d), Offer { sketches: vec![(1, d[1].name.clone())], pieces: 2, axes: vec![] });
    let small = with(s, From { piece: 1, ..s.from }, &d).unwrap();
    close(made(&small, &d), [-21.0, -1.0, -8.0], [-19.0, 1.0, 0.0]);
}

#[test]
fn a_revolution_offers_the_axes_beside_the_area() {
    let d = two();
    let s = start(Form::Revolution, None, &d).unwrap();
    let axes = [("y", 0), ("x", 0), ("line", 1), ("line", 2), ("line", 3), ("line", 4)];
    assert_eq!(offer(&s, &d).axes, axes);
    close(made(&s, &d), [-35.0, 1.0, -35.0], [35.0, 7.0, 35.0]);
    let mut own = with(s, From { axis: 1, ..s.from }, &d).unwrap();
    assert!(!own.set_size(0, 361.0) && own.set_size(0, 90.0));
    made(&own, &d);
}

#[test]
fn a_revolution_takes_the_construction_line_first() {
    let mut center = line("k", [25.0, 0.0], [25.0, 9.0]);
    center["construction"] = json!(true);
    let d = all(&doc(json!([sketch("s1", "XY", json!([block(30.0, 4.0), center]))])));
    let s = start(Form::Revolution, None, &d).unwrap();
    assert_eq!(offer(&s, &d).axes[0], ("construction", 1));
    close(made(&s, &d), [15.0, 1.0, -10.0], [35.0, 7.0, 10.0]);
    // Under a whole turn the side on the axis is an edge of both ends.
    let mut half = s;
    assert!(half.set_size(0, 180.0));
    let half = with(half, half.from, &d).unwrap();
    made(&half, &d);
}

#[test]
fn a_circle_round_the_origin_has_no_axis_to_turn_about() {
    let round = json!([{"type": "circle", "id": "c", "x": 0, "y": 0, "radius": 5}]);
    let d = all(&doc(json!([sketch("s1", "XY", round)])));
    assert_eq!(start(Form::Revolution, None, &d), Err(NO_AXIS));
    assert_eq!(start(Form::Extrusion, None, &[]), Err(NO_AREA));
    assert_eq!(start(Form::Pipe, None, &[]), Err(NO_LINE));
}

#[test]
fn a_pipe_follows_joined_lines_and_closes_on_a_ring() {
    let d = two();
    let s = start(Form::Pipe, Some(From::default()), &d).unwrap();
    assert_eq!((d[0].paths.len(), s.from.sketch, s.counts[0]), (1, 0, 4));
    let (low, high) = made(&s, &d);
    assert!(low[0].abs() < 1e-3 && (high[2] - 30.0).abs() < 1e-3, "{low:?} {high:?}");
    let ring = with(s, From { sketch: 1, piece: 1, axis: 0 }, &d).unwrap();
    assert_eq!(ring.counts[0], 8);
    let cage = ring.cage(&d).unwrap().0;
    assert_eq!(cage.points.len(), 64, "no ends");
}

#[test]
fn a_rectangle_takes_points_two_at_a_time() {
    let d = all(&doc(json!([sketch("s1", "XY", json!([block(0.0, 0.0)]))])));
    let mut s = start(Form::Extrusion, None, &d).unwrap();
    assert_eq!((s.counts[0], s.least(0)), (4, 4));
    assert!(!s.set_count(0, 3.0));
    assert!(s.set_count(0, 5.0));
    assert_eq!(s.counts[0], 6);
    assert!(s.set_count(0, 5.0));
    assert_eq!(s.counts[0], 4);
    assert!(s.set_count(0, 20.0));
    assert_eq!(s.cage(&d).unwrap().0.faces.len(), 20 * 2 + 2 * 24);
    assert_eq!(with(s, s.from, &d).unwrap().counts[0], 20, "the count stays with the same area");
}

#[test]
fn lines_join_at_two_ends_and_part_at_a_fork() {
    let p = |x: f64, y: f64| DVec2::new(x, y);
    let l = |a: DVec2, b: DVec2| vec![a, b];
    let one = joined(vec![l(p(1., 0.), p(2., 0.)), l(p(1., 0.), p(0., 0.)), l(p(3., 1.), p(2., 0.))]);
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].len(), 4);
    let fork = joined(vec![l(p(0., 0.), p(1., 0.)), l(p(1., 0.), p(2., 0.)), l(p(1., 0.), p(1., 5.))]);
    assert_eq!(fork.len(), 3);
    let ring = joined(vec![l(p(0., 0.), p(1., 0.)), l(p(1., 0.), p(1., 1.)), l(p(1., 1.), p(0., 0.))]);
    assert!(ring.len() == 1 && shut(&ring[0]));
}

fn disc(id: &str, x: f64, y: f64, r: f64) -> Value {
    json!({"type": "circle", "id": id, "x": x, "y": y, "radius": r})
}

/// A closed run of lines through `at`.
fn outline(at: &[[f64; 2]]) -> Vec<Value> {
    (0..at.len()).map(|i| line(&format!("l{i}"), at[i], at[(i + 1) % at.len()])).collect()
}

#[test]
fn a_hole_near_the_rim_gets_the_points_it_needs() {
    let turn = std::f64::consts::PI / 8.0;
    let hole = disc("h", 44.0 * turn.cos(), 44.0 * turn.sin(), 3.0);
    let d = all(&doc(json!([sketch("s1", "XY", json!([disc("c", 0.0, 0.0, 50.0), hole]))])));
    let mut s = start(Form::Extrusion, None, &d).unwrap();
    assert!(s.cage(&d).is_ok(), "{s:?}");
    assert!(s.set_count(0, s.least(0) as f64));
    assert_eq!(s.cage(&d).err(), Some(TOO_FEW));
}

#[test]
fn simple_holes_take_fewer_points_than_a_long_rim() {
    let rim: Vec<[f64; 2]> = (0..200)
        .map(|i| (i as f64 / 200.0 * std::f64::consts::TAU, if i % 2 == 0 { 100.0 } else { 90.0 }))
        .map(|(a, r)| [r * a.cos(), r * a.sin()])
        .collect();
    let mut all_of = outline(&rim);
    all_of.extend((0..8).map(|i| disc(&format!("h{i}"), i as f64 * 14.0 - 49.0, 0.0, 4.0)));
    let d = all(&doc(json!([sketch("s1", "XY", Value::Array(all_of))])));
    let mut s = start(Form::Extrusion, None, &d).unwrap();
    assert_eq!(d[0].areas[s.from.piece].holes.len(), 8);
    let faces = s.cage(&d).unwrap().0.faces.len();
    assert!(faces < 2000, "{faces}");
    s.counts = [4000, 40, s.counts[2]];
    let began = std::time::Instant::now();
    assert_eq!(s.cage(&d).err(), Some(TOO_LARGE));
    assert!(began.elapsed().as_secs_f64() < 2.0);
}

#[test]
fn a_sketch_without_an_axis_is_not_swapped_for_another() {
    let d = all(&doc(json!([
        sketch("s1", "XY", json!([disc("c", 0.0, 0.0, 5.0)])),
        sketch("s2", "XY", json!([block(30.0, 4.0)])),
    ])));
    assert_eq!(start(Form::Revolution, Some(From::default()), &d), Err(NO_AXIS));
    assert_eq!(start(Form::Revolution, None, &d).map(|s| s.from.sketch), Ok(1));
}

#[test]
fn a_pipe_is_thin_enough_for_its_line_until_a_size_is_typed() {
    let zigzag: Vec<Value> = (0..10)
        .map(|i| {
            let at = |i: usize| [i as f64 * 2.0, if i % 2 == 0 { 0.0 } else { 40.0 }];
            line(&format!("z{i}"), at(i), at(i + 1))
        })
        .collect();
    let d = all(&doc(json!([
        sketch("s1", "XY", Value::Array(zigzag)),
        sketch("s2", "XY", json!([line("a", [0.0, 0.0], [120.0, 0.0]), line("b", [120.0, 0.0], [120.0, 90.0])])),
    ])));
    let s = start(Form::Pipe, Some(From::default()), &d).unwrap();
    assert!(s.sizes[0] > 0.0 && s.sizes[0] <= 4.0, "{}", s.sizes[0]);
    let far = From { sketch: 1, ..From::default() };
    let wide = with(s, far, &d).unwrap();
    assert!(wide.sizes[0] > 8.0, "{}", wide.sizes[0]);
    let mut typed = s;
    typed.sizes[0] = 1.25;
    assert_eq!(with(typed, far, &d).unwrap().sizes[0], 1.25);
}

#[test]
fn a_ring_with_a_hair_of_a_gap_is_closed() {
    let mut ring = outline(&[[0.0, 0.0], [40.0, 0.0], [40.0, 30.0]]);
    ring[2] = line("l2", [40.0, 30.0], [0.0004, 0.0]);
    let d = all(&doc(json!([sketch("s1", "XY", Value::Array(ring))])));
    let s = start(Form::Pipe, None, &d).unwrap();
    assert!(shut(&d[0].paths[0]));
    let cage = s.cage(&d).unwrap().0;
    assert_eq!(cage.points.len(), s.counts[0] * s.counts[1], "no ends");
}

#[test]
fn a_line_drawn_twice_makes_one_pipe() {
    let twice = json!([line("a", [0.0, 0.0], [10.0, 0.0]), line("b", [10.0, 0.0], [0.0, 0.0])]);
    let d = all(&doc(json!([sketch("s1", "XY", twice)])));
    let s = start(Form::Pipe, None, &d).unwrap();
    assert_eq!((d[0].paths.len(), d[0].paths[0].len()), (1, 2));
    assert!(s.sizes[0] > 0.5, "{}", s.sizes[0]);
    let (low, high) = made(&s, &d);
    assert!(low[0].abs() < 1e-3 && (high[0] - 10.0).abs() < 1e-3, "{low:?} {high:?}");
}

#[test]
fn a_hole_that_touches_or_nearly_touches_the_rim_still_starts() {
    for (r, turn) in [(5.0, 0.0f64), (4.93, 0.4), (4.9, 22.5), (4.8, 13.0)] {
        let (y, x) = turn.to_radians().sin_cos();
        let two = json!([disc("c", 0.0, 0.0, 50.0), disc("h", 45.0 * x, 45.0 * y, r)]);
        let d = all(&doc(json!([sketch("s1", "XY", two)])));
        let s = start(Form::Extrusion, None, &d).unwrap();
        let mut cage = s.cage(&d).unwrap().0;
        for _ in 0..3 {
            cage.refine().unwrap();
        }
        cage.points = cage.spots().unwrap();
        let part = cage.volume() / s.sizes[0] / size(&d[0].areas[0]);
        assert!((part - 1.0).abs() < 0.01, "{r} at {turn}: {part}");
    }
}
