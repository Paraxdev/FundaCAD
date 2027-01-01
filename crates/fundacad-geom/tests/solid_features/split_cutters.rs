//! A split by planes, faces, bodies and sketch curves at once, on a 40 by 30 by 20 block on a slanted plane.

use std::f64::consts::PI;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::kernel;
use fundacad_isolated_test::isolated_test as test;
use glam::DVec3;
use serde_json::{json, Value};

const O: DVec3 = DVec3::new(5.0, -3.0, 11.0);
const X: DVec3 = DVec3::new(0.0, 0.8, 0.6);
const N: DVec3 = DVec3::new(1.0, 0.0, 0.0);

fn plane(at: [f64; 3], normal: DVec3) -> Value {
    let y = N.cross(X);
    let origin = O + X * at[0] + y * at[1] + N * at[2];
    let x = if normal.cross(X).length() > 0.1 { X } else { N };
    json!({"origin": origin.to_array(), "normal": normal.to_array(), "xdir": x.to_array()})
}

fn sketch(id: &str, entities: Value) -> Value {
    json!({"id": id, "type": "sketch", "plane": plane([0.0; 3], N), "entities": entities})
}

fn line(id: &str, a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"type": "line", "id": id, "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]})
}

/// Along the block's own axes it spans -7 to 33, -22 to 8 and 0 to 20.
fn build(more: &[Value], split: Value) -> Rebuild {
    let mut features = vec![
        sketch("s", json!([{"type": "rectangle", "id": "r", "x": 13, "y": -7, "width": 40, "height": 30}])),
        json!({"id": "block", "type": "extrude", "sketch": "s", "distance": 20, "operation": "new"}),
        json!({"id": "across", "type": "datumPlane", "plane": plane([3.0, 0.0, 0.0], X), "offset": 0}),
        json!({"id": "flat", "type": "datumPlane", "plane": plane([0.0, 0.0, 5.0], N), "offset": 0}),
    ];
    features.extend_from_slice(more);
    let mut f = json!({"id": "cut", "type": "split", "keep": "both", "bodies": ["body1"]});
    f.as_object_mut().unwrap().extend(split.as_object().unwrap().clone());
    features.push(f);
    let raw = json!({"version": 10, "parameters": {}, "bodyIds": {}, "features": features});
    let doc: CadDocument = serde_json::from_value(raw.clone()).expect("a document");
    builder::rebuild(&doc, &raw, &NoWatch).expect("not cancelled")
}

/// The volumes of the bodies, the first one's first.
fn volumes(more: &[Value], split: Value) -> Vec<f64> {
    let r = build(more, split);
    let said: Vec<_> = r.errors.iter().map(|e| &e.message).collect();
    assert!(said.is_empty(), "{said:?}");
    r.bodies.iter().map(|b| kernel::volume_precise(&b.shape)).collect()
}

fn same(got: &[f64], want: &[f64]) {
    let near = got.len() == want.len() && got.iter().zip(want).all(|(g, w)| (g - w).abs() < w * 1e-4);
    assert!(near, "got {got:?}, want {want:?}");
}

fn refused(more: &[Value], split: Value, why: &str) {
    let r = build(more, split);
    let said: Vec<_> = r.errors.iter().map(|e| e.message.as_str()).collect();
    assert_eq!(said, [why]);
    same(&[kernel::volume_precise(&r.bodies[0].shape)], &[24000.0]);
}

#[test]
fn two_planes_make_four_pieces_and_the_front_is_the_one_before_both() {
    let by = |keep: &str| json!({"keep": keep, "cutters": [{"plane": "across"}, {"plane": "flat"}]});
    same(&volumes(&[], by("both")), &[13500.0, 4500.0, 4500.0, 1500.0]);
    same(&volumes(&[], by("top")), &[13500.0]);
    same(&volumes(&[], by("bottom")), &[10500.0]);
    let grouped = json!({"planeId": "across", "groupSides": true, "cutters": [{"plane": "flat"}]});
    same(&volumes(&[], grouped), &[13500.0, 4500.0, 4500.0, 1500.0]);
}

#[test]
fn a_plane_cuts_the_same_as_a_cutter_and_as_the_split_plane() {
    for keep in ["both", "top", "bottom"] {
        let alone = volumes(&[], json!({"keep": keep, "planeId": "across"}));
        same(&volumes(&[], json!({"keep": keep, "cutters": [{"plane": "across"}]})), &alone);
    }
}

#[test]
fn sketch_lines_cut_along_their_corner_and_may_end_on_another_cutter() {
    let corner = sketch("c", json!([line("a", [3.0, -22.0], [3.0, -12.0]), line("b", [3.0, -12.0], [40.0, -12.0])]));
    let mut got = volumes(&[corner], json!({"cutters": [{"sketch": "c"}]}));
    got.sort_by(f64::total_cmp);
    same(&got, &[6000.0, 18000.0]);

    let half = sketch("c", json!([line("a", [3.0, -12.0], [40.0, -12.0])]));
    let both = json!({"cutters": [{"sketch": "c"}, {"plane": "across"}]});
    let mut got = volumes(std::slice::from_ref(&half), both);
    got.sort_by(f64::total_cmp);
    same(&got, &[6000.0, 6000.0, 12000.0]);
    refused(
        &[half],
        json!({"cutters": [{"sketch": "c"}]}),
        "Split: a cutter ends inside the body, extend it past the body's sides or to another cutter",
    );
}

#[test]
fn a_circle_keeps_its_outside_in_front() {
    let round = sketch("c", json!([{"type": "circle", "id": "o", "x": 10, "y": -8, "radius": 5}]));
    let core = PI * 25.0 * 20.0;
    let by = |keep: &str| json!({"keep": keep, "cutters": [{"sketch": "c"}]});
    same(&volumes(std::slice::from_ref(&round), by("top")), &[24000.0 - core]);
    same(&volumes(&[round], by("bottom")), &[core]);
}

/// A rod of radius 4 standing in the block from 12 up, out of its top.
fn rod() -> [Value; 2] {
    let mut foot = sketch("f", json!([{"type": "circle", "id": "o", "x": 20, "y": -10, "radius": 4}]));
    foot["plane"] = plane([0.0, 0.0, 12.0], N);
    [foot, json!({"id": "rod", "type": "extrude", "sketch": "f", "distance": 30, "operation": "new"})]
}

#[test]
fn a_body_cuts_with_its_skin_and_stays() {
    let (sunk, rod_volume) = (PI * 16.0 * 8.0, PI * 16.0 * 30.0);
    let by = |keep: &str| json!({"keep": keep, "cutters": [{"body": "body2"}]});
    same(&volumes(&rod(), by("both")), &[24000.0 - sunk, rod_volume, sunk]);
    same(&volumes(&rod(), by("top")), &[24000.0 - sunk, rod_volume]);
    same(&volumes(&rod(), by("bottom")), &[sunk, rod_volume]);
    refused(
        &[],
        json!({"cutters": [{"body": "body1"}]}),
        "Split: a body cannot be cut by itself, pick another body to cut with",
    );
}

#[test]
fn a_face_cuts_with_the_whole_surface_it_lies_on() {
    let face = |at: [f64; 3]| {
        let p = O + X * at[0] + N.cross(X) * at[1] + N * at[2];
        json!({"face": {"kind": "face", "by": "nearest", "point": p.to_array(), "body": "body2"}})
    };
    let core = PI * 16.0 * 20.0;
    let round = json!({"keep": "bottom", "cutters": [face([24.0, -10.0, 27.0])]});
    same(&volumes(&rod(), round)[..1], &[core]);
    let foot = json!({"keep": "top", "cutters": [face([20.0, -10.0, 12.0])]});
    same(&volumes(&rod(), foot)[..1], &[40.0 * 30.0 * 12.0]);
}

#[test]
fn cutters_that_miss_or_leave_nothing_say_so() {
    let far = json!({"id": "far", "type": "datumPlane", "plane": plane([0.0, 0.0, 50.0], N), "offset": 0});
    refused(&[far], json!({"cutters": [{"plane": "far"}]}), "Split: the cutters do not go through the body");
    let up = json!({"id": "up", "type": "datumPlane", "plane": plane([0.0, 0.0, 15.0], N), "offset": 0});
    let down = json!({"id": "down", "type": "datumPlane", "plane": plane([0.0, 0.0, 5.0], -N), "offset": 0});
    refused(
        &[up, down],
        json!({"keep": "top", "cutters": [{"plane": "up"}, {"plane": "down"}]}),
        "Split: no piece lies in front of every cutter, keep the pieces behind or all of them",
    );
    refused(&[], json!({"cutters": []}), "Split needs a plane, face, sketch or body to cut with");
}

#[test]
fn a_body_the_cutters_miss_is_named_while_the_others_are_cut() {
    let said = |r: &Rebuild| -> Vec<Value> {
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        r.diagnostics.iter().filter(|d| d["kind"] == "splitMissed").cloned().collect()
    };
    let mut foot = sketch("g", json!([{"type": "rectangle", "id": "r", "x": 0, "y": 0, "width": 10, "height": 10}]));
    foot["plane"] = plane([200.0, 0.0, 50.0], N);
    let far = [foot, json!({"id": "other", "type": "extrude", "sketch": "g", "distance": 10, "operation": "new"})];
    for keep in ["both", "top", "bottom"] {
        let by = |bodies: Value| json!({"keep": keep, "bodies": bodies, "cutters": [{"plane": "across"}, {"plane": "flat"}]});
        let r = build(&far, by(json!(["body1", "body2"])));
        let told = said(&r);
        assert_eq!(told.len(), 1, "{keep}: {told:?}");
        assert_eq!(told[0]["feature_id"], "cut");
        assert_eq!(told[0]["reason"], "the cutters do not go through body2, move them to split there");
        let volume = |id: &str| kernel::volume_precise(&r.bodies.iter().find(|b| b.id == id).unwrap().shape);
        assert!(volume("body1") < 23000.0, "{keep}");
        same(&[volume("body2")], &[1000.0]);
        assert_eq!(said(&build(&far, by(json!(["body1"])))), Vec::<Value>::new(), "{keep}");
    }
}

#[test]
fn a_missed_body_of_loose_parts_is_named_too() {
    let at = |id: &str, x: f64, z: f64, n: DVec3| json!({"id": id, "type": "datumPlane", "plane": plane([x, 0.0, z], n), "offset": 0});
    let mut foot = sketch("g", json!([{"type": "rectangle", "id": "r", "x": 0, "y": 0, "width": 10, "height": 10}]));
    foot["plane"] = plane([200.0, 0.0, 50.0], N);
    let more = [
        at("low", 0.0, 5.0, N),
        at("high", 0.0, 15.0, -N),
        json!({"id": "gap", "type": "split", "body": "body1", "keep": "bottom", "cutters": [{"plane": "low"}, {"plane": "high"}]}),
        foot,
        json!({"id": "other", "type": "extrude", "sketch": "g", "distance": 10, "operation": "new"}),
        at("there", 198.0, 0.0, X),
        at("beyond", 202.0, 0.0, X),
    ];
    for (keep, parts) in [("both", 5), ("bottom", 2)] {
        let cutters = json!([{"plane": "there"}, {"plane": "beyond"}]);
        let r = build(&more, json!({"keep": keep, "bodies": ["body1", "body2"], "cutters": cutters}));
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.bodies.len(), parts, "{keep}");
        let told: Vec<&Value> = r.diagnostics.iter().filter(|d| d["kind"] == "splitMissed").collect();
        assert_eq!(told.len(), 1, "{keep}: {told:?}");
        assert_eq!(told[0]["reason"], "the cutters do not go through body1, move them to split there", "{keep}");
    }
}
