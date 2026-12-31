//! A round pipe along a sketch's curves or a chain of model edges, measured by its middle line: a pipe that nowhere
//! folds is as big as its slice times that length.

use std::f64::consts::PI;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use serde_json::{json, Value};

fn build(features: Value) -> Rebuild {
    let raw = json!({"version": 10, "parameters": {"d": 8}, "bodyIds": {}, "features": features});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    assert_eq!(serde_json::to_value(&doc).unwrap(), raw, "the document survives a save");
    builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
}

/// A sketch on a slanted plane off the origin.
fn sketch(entities: Value) -> Value {
    json!({"id": "s", "type": "sketch", "entities": entities,
           "plane": {"origin": [13, -7, 4], "normal": [0, -0.6, 0.8], "xdir": [1, 0, 0]}})
}

fn lines(points: &[[f64; 2]]) -> Value {
    let line = |(i, w): (usize, &[[f64; 2]])| json!({"type": "line", "id": format!("l{i}"), "x1": w[0][0], "y1": w[0][1], "x2": w[1][0], "y2": w[1][1]});
    points.windows(2).enumerate().map(line).collect()
}

fn pipe(more: Value) -> Value {
    let mut f = json!({"id": "p", "type": "pipe", "path": "s", "diameter": "d", "operation": "new"});
    for (k, v) in more.as_object().unwrap() {
        if v.is_null() {
            f.as_object_mut().unwrap().remove(k);
        } else {
            f[k] = v.clone();
        }
    }
    f
}

fn volume(r: &Rebuild) -> f64 {
    let said: Vec<_> = r.errors.iter().map(|e| &e.message).collect();
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(r.bodies.len(), 1);
    assert_eq!(kernel::count(&r.bodies[0].shape, Kind::Solid), 1);
    kernel::volume_precise(&r.bodies[0].shape)
}

fn along(entities: Value, more: Value) -> f64 {
    volume(&build(json!([sketch(entities), pipe(more)])))
}

fn refused(entities: Value, more: Value) -> String {
    let r = build(json!([sketch(entities), pipe(more)]));
    assert!(r.bodies.is_empty());
    assert_eq!(r.errors.len(), 1, "{:?}", r.errors);
    assert_eq!(r.errors[0].feature_id.as_deref(), Some("p"));
    r.errors[0].message.clone()
}

fn close(got: f64, want: f64) {
    assert!((got - want).abs() < want.abs() * 1e-4, "got {got}, want {want}");
}

const DISC: f64 = PI * 16.0;
const RING: f64 = PI * (16.0 - 9.0);
const ELBOW: [[f64; 2]; 3] = [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0]];

#[test]
fn a_pipe_is_solid_or_has_a_wall_and_its_corner_is_mitered_or_bent() {
    close(along(lines(&ELBOW), json!({})), DISC * 70.0);
    close(along(lines(&ELBOW), json!({"thickness": 1})), RING * 70.0);
    // A bend of 10 trades 20 mm of corner for a quarter circle.
    let bent = 70.0 - 20.0 + 5.0 * PI;
    close(along(lines(&ELBOW), json!({"bendRadius": 10})), DISC * bent);
    close(along(lines(&ELBOW), json!({"bendRadius": 10, "thickness": 1})), RING * bent);
    // As far as the shorter line reaches, which leaves nothing of it.
    close(along(lines(&ELBOW), json!({"bendRadius": 30})), DISC * (10.0 + 15.0 * PI));
}

#[test]
fn a_straight_stretch_is_a_cylinder_and_a_bend_part_of_a_torus() {
    let r = build(json!([sketch(lines(&ELBOW)), pipe(json!({"bendRadius": 10}))]));
    volume(&r);
    let mut kinds: Vec<String> = kernel::subshapes(&r.bodies[0].shape, Kind::Face)
        .iter()
        .map(|f| format!("{:?}", opencascade::select_access::face_probe(f).unwrap().surface))
        .collect();
    kinds.sort();
    assert_eq!(kinds, ["Cylinder", "Cylinder", "Plane", "Plane", "Torus"]);
}

#[test]
fn arcs_splines_and_closed_paths_are_followed() {
    let arc = json!([{"type": "line", "id": "l", "x1": -20, "y1": 30, "x2": 0, "y2": 30},
                     {"type": "arc", "id": "a", "x1": 0, "y1": 30, "x2": 0, "y2": -30, "mx": 30, "my": 0}]);
    close(along(arc, json!({"thickness": 1})), RING * (20.0 + 30.0 * PI));
    let ring = json!([{"type": "circle", "id": "c", "x": 0, "y": 0, "radius": 25}]);
    close(along(ring, json!({"thickness": 1})), RING * 50.0 * PI);
    let square = lines(&[[0.0, 0.0], [50.0, 0.0], [50.0, 40.0], [0.0, 40.0], [0.0, 0.0]]);
    close(along(square.clone(), json!({})), DISC * 180.0);
    close(along(square, json!({"bendRadius": 15, "thickness": 1})), RING * (180.0 - 120.0 + 30.0 * PI));
    // A corner between a line and an arc, bent within the plane both lie in.
    let hook = json!([{"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 40, "y2": 0},
                      {"type": "arc", "id": "a", "x1": 40, "y1": 0, "x2": 100, "y2": 0, "mx": 70, "my": 30}]);
    let mitered = along(hook.clone(), json!({}));
    assert!((mitered / (DISC * (40.0 + 30.0 * PI)) - 1.0).abs() < 0.01, "{mitered}");
    let bent = along(hook, json!({"bendRadius": 10}));
    assert!(bent < mitered - DISC && bent > mitered * 0.9, "{bent} against {mitered}");
    let spline = json!([{"type": "spline", "id": "p", "points": [{"x": 0, "y": 0}, {"x": 30, "y": 25}, {"x": 60, "y": -10}, {"x": 100, "y": 20}]}]);
    let r = build(json!([sketch(spline), pipe(json!({"thickness": 1}))]));
    let solid = volume(&r);
    assert!(solid > RING * 135.2 && solid < RING * 160.0, "{solid}");
}

#[test]
fn a_line_meets_an_arc_in_a_miter_on_any_plane() {
    let hook = json!([{"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 40, "y2": 0},
                      {"type": "arc", "id": "a", "x1": 40, "y1": 0, "x2": 100, "y2": 0, "mx": 70, "my": 30}]);
    let normals =
        [[0.0, 0.0, 1.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.3, 0.5, -0.8], [-0.7, 0.2, 0.4], [0.9, -0.3, 0.1]];
    for n in normals {
        let n = glam::DVec3::from(n).normalize();
        let x = n.any_orthonormal_vector();
        let plane = json!({"origin": [13, -7, 4], "normal": n.to_array(), "xdir": x.to_array()});
        for more in [json!({}), json!({"thickness": 1})] {
            let area = if more == json!({}) { DISC } else { RING };
            let r = build(json!([{"id": "s", "type": "sketch", "entities": hook, "plane": plane}, pipe(more)]));
            let share = volume(&r) / (area * (40.0 + 30.0 * PI));
            assert!((share - 1.0).abs() < 0.01, "{share} on {n}");
        }
    }
}

#[test]
fn a_pipe_follows_model_edges_and_joins_or_cuts() {
    let cube = json!({"id": "b", "type": "box", "length": 60, "width": 40, "height": 20});
    let edge = |p: [f64; 3]| json!({"kind": "edge", "by": "nearest", "point": p, "body": "body1"});
    let rim =
        json!([edge([0.0, -20.0, 10.0]), edge([30.0, 0.0, 10.0]), edge([0.0, 20.0, 10.0]), edge([-30.0, 0.0, 10.0])]);
    let on_rim = |more: Value| {
        let mut f = pipe(json!({"path": null, "edges": rim}));
        f.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        build(json!([cube, f]))
    };
    let r = on_rim(json!({}));
    assert_eq!(r.bodies.len(), 2, "{:?}", r.errors);
    close(kernel::volume_precise(&r.bodies[1].shape), DISC * 200.0);
    // A quarter of the pipe is inside the box, its length shrinks towards the middle at each miter.
    let inside = 4.0 * PI * 200.0 - 8.0 * 64.0 / 3.0;
    let cut = volume(&on_rim(json!({"operation": "cut"})));
    let joined = volume(&on_rim(json!({"operation": "join"})));
    close(joined - cut, DISC * 200.0);
    close(48000.0 - cut, inside);
}

#[test]
fn a_pattern_repeats_a_pipe_that_cuts() {
    let block = json!({"id": "b", "type": "box", "length": 80, "width": 80, "height": 80});
    let line = json!({"id": "s", "type": "sketch", "plane": "XY",
                      "entities": [{"type": "line", "id": "l", "x1": -50, "y1": -20, "x2": 50, "y2": -20}]});
    let copies = json!({"id": "n", "type": "patternLinear", "count": 3, "spacing": 20, "axis": "Y", "features": ["p"]});
    let r = build(json!([block, line, pipe(json!({"operation": "cut"})), copies]));
    close(volume(&r), 512000.0 - 3.0 * DISC * 80.0);
}

#[test]
fn a_pipe_that_cannot_be_built_says_why() {
    let elbow = || lines(&ELBOW);
    for (path, more, words) in [
        (elbow(), json!({"diameter": 0}), "diameter must be greater than 0"),
        (elbow(), json!({"thickness": 4}), "it has to be thinner than 4 mm"),
        (elbow(), json!({"thickness": 0}), "thickness must be greater than 0"),
        (
            elbow(),
            json!({"bendRadius": 4}),
            "a bend radius of 4 mm is too tight, a pipe 8 mm wide needs more than 4 mm",
        ),
        (elbow(), json!({"bendRadius": -1}), "bendRadius must be 0 or more"),
        (elbow(), json!({"bendRadius": 31}), "has room for 30 mm"),
        (elbow(), json!({"path": null}), "pick a path to follow"),
        (elbow(), json!({"path": "gone"}), "gone"),
        (json!([{"type": "circle", "id": "c", "x": 0, "y": 0, "radius": 4}]), json!({}), "bends with a radius of 4 mm"),
        (lines(&[[0.0, 0.0], [40.0, 0.0], [40.0, 7.0], [0.0, 7.0]]), json!({}), "too short for the corners"),
        (
            lines(&[[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [20.0, 30.0], [20.0, -30.0]]),
            json!({}),
            "runs into itself at",
        ),
        (
            json!([{"type": "spline", "id": "p", "points": [{"x": 0, "y": 0}, {"x": 10, "y": 0}, {"x": 12, "y": 3}, {"x": 14, "y": 0}, {"x": 24, "y": 0}]}]),
            json!({}),
            "bends with a radius of",
        ),
    ] {
        let said = refused(path, more.clone());
        assert!(said.contains(words), "{more}: {said}");
    }
}

/// Legs side by side with a little room and an almost closed ring are built, legs that touch are not.
#[test]
fn a_pipe_beside_itself_is_built_as_long_as_it_stays_clear() {
    let hairpin = |gap: f64| lines(&[[0.0, 0.0], [40.0, 0.0], [40.0, gap], [0.0, gap]]);
    close(along(hairpin(8.2), json!({})), DISC * 88.2);
    let coil = |gap: f64| lines(&[[0.0, 0.0], [60.0, 0.0], [60.0, 60.0], [20.0, 60.0], [20.0, gap], [40.0, gap]]);
    close(along(coil(8.2), json!({})), DISC * (60.0 + 60.0 + 40.0 + 51.8 + 20.0));
    assert!(refused(coil(8.0), json!({})).contains("runs into itself"));
    assert!(refused(coil(5.0), json!({})).contains("runs into itself"));
    let turn = PI / 60.0;
    let (s, c) = (30.0 * turn.sin(), 30.0 * turn.cos());
    let open = json!([{"type": "arc", "id": "a", "x1": c, "y1": s, "x2": c, "y2": -s, "mx": -30, "my": 0}]);
    close(along(open, json!({})), DISC * 30.0 * (2.0 * PI - 2.0 * turn));
}
