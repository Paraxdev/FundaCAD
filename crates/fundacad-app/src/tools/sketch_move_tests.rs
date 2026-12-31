use super::*;

fn doc(features: Value) -> Doc {
    let v = json!({"parameters": {"far": 7.0}, "paramDefs": {}, "features": features,
        "bodyIds": {"pad:0": "b1", "other:0": "b2"}});
    v.as_object().unwrap().clone()
}

fn at(v: &Value) -> DVec3 {
    vec3(v).unwrap()
}

fn near(v: &Value, p: DVec3) {
    assert!((at(v) - p).length() < 1e-5, "{v} is not {p}");
}

/// A pad on a slanted plane off the origin, a fillet on it, a lid sketched on its top, and a box of its own.
fn part() -> Doc {
    let top = json!({"kind": "face", "by": "tracked", "body": "b1", "point": [32.0, 9.0, 17.0],
        "normal": [0.6, 0.0, 0.8], "extent": [1.0, 2.0, 3.0, 4.0]});
    doc(json!([
        {"id": "s", "type": "sketch", "plane": {"origin": [20.0, 5.0, 8.0], "normal": [0.6, 0.0, 0.8], "xdir": [0.8, 0.0, -0.6]},
         "entities": [{"id": "r", "type": "rect", "x": 4.0, "y": 2.0, "width": 10.0, "height": 6.0}], "constraints": []},
        {"id": "pad", "type": "extrude", "sketch": "s", "regions": [[24.0, 7.0, 5.0]], "distance": 12.0, "operation": "new"},
        {"id": "round", "type": "fillet", "radius": 1.0,
         "edges": [{"kind": "edge", "by": "nearest", "body": "b1", "point": [30.0, 6.0, 15.0], "dir": [0.0, 1.0, 0.0]}]},
        {"id": "t", "type": "sketch", "plane": {"origin": [19.68, 0.0, 26.24], "normal": [0.6, 0.0, 0.8], "xdir": [0.8, 0.0, -0.6]},
         "face": top, "entities": [{"id": "c", "type": "circle", "x": 5.0, "y": 9.0, "radius": 2.0}], "constraints": []},
        {"id": "lid", "type": "extrude", "sketch": "t", "regions": [[23.68, 9.0, 23.24]], "distance": 3.0, "operation": "join"},
        {"id": "other", "type": "box", "length": 5.0, "width": 5.0, "height": 5.0},
        {"id": "far", "type": "fillet", "radius": 1.0,
         "edges": [{"kind": "edge", "by": "nearest", "body": "b2", "point": [2.5, 0.0, 2.5]}]},
    ]))
}

fn moving(doc: &Doc, sketch: &str, patch: Value) -> (Moved, Doc) {
    let mut f = json!({"id": "mv", "type": "move", "sketches": [sketch], "dx": 0.0, "dy": 0.0, "dz": 0.0});
    f.as_object_mut().unwrap().extend(patch.as_object().unwrap().clone());
    let moved = Moved::of(doc, &f, None).expect("the sketch moves");
    let mut next = doc.clone();
    crate::tools::insert(&mut next, f).unwrap();
    moved.apply(&mut next);
    (moved, next)
}

#[test]
fn what_is_built_on_a_moved_sketch_goes_along() {
    let was = part();
    let patch = json!({"dx": 3.0, "dy": -4.0, "dz": "far", "rz": 90.0});
    let (moved, mut now) = moving(&was, "s", patch.clone());
    let to = |p: [f64; 3]| DVec3::new(-p[1] + 3.0, p[0] - 4.0, p[2] + 7.0);
    let get = |d: &Doc, id: &str| feature(d, id).unwrap().clone();
    let plane = &get(&now, "s")["plane"];
    near(&plane["origin"], to([20.0, 5.0, 8.0]));
    near(&plane["normal"], DVec3::new(0.0, 0.6, 0.8));
    near(&plane["xdir"], DVec3::new(0.0, 0.8, -0.6));
    near(&get(&now, "pad")["regions"][0], to([24.0, 7.0, 5.0]));
    let edge = &get(&now, "round")["edges"][0];
    near(&edge["point"], to([30.0, 6.0, 15.0]));
    near(&edge["dir"], DVec3::new(-1.0, 0.0, 0.0));
    assert_eq!(get(&now, "far"), get(&was, "far"), "another part stays");
    assert!(moved.detached.is_empty());

    // The lid's sketch follows the pad's top, so its circle keeps its place in the sketch, wherever that lands.
    let lid = get(&now, "t");
    near(&lid["face"]["point"], to([32.0, 9.0, 17.0]));
    let (before, after) = (Editor::open(&was, "t").unwrap().plane, Editor::open(&now, "t").unwrap().plane);
    let (p, q) = (at(&get(&was, "lid")["regions"][0]), at(&get(&now, "lid")["regions"][0]));
    assert!((before.to_2d(p) - after.to_2d(q)).length() < 1e-5);

    let once = now.clone();
    moved.apply(&mut now);
    assert_eq!(now, once, "counted from the start, not from the last write");
    for k in TURN {
        let list = now.get_mut("features").unwrap().as_array_mut().unwrap();
        list.iter_mut().find(|f| f["id"] == "mv").unwrap()[k] = json!(0.0);
    }
    moved.apply(&mut now);
    strip(&mut now, &was, "mv");
    assert_eq!(now, was, "back where it was, down to the numbers");
}

#[test]
fn an_edit_of_a_step_that_goes_along_survives_the_move() {
    let was = part();
    let (moved, mut now) = moving(&was, "s", json!({"dx": 3.0}));
    let list = now.get_mut("features").unwrap().as_array_mut().unwrap();
    list[1]["distance"] = json!(20.0);
    list[0]["name"] = json!("Base");
    list.iter_mut().find(|f| f["id"] == "mv").unwrap()["dx"] = json!(5.0);
    moved.apply(&mut now);
    assert_eq!(feature(&now, "pad").unwrap()["distance"], 20.0);
    assert_eq!(feature(&now, "s").unwrap()["name"], "Base");
    near(&feature(&now, "pad").unwrap()["regions"][0], DVec3::new(29.0, 7.0, 5.0));
}

#[test]
fn a_moved_sketch_leaves_the_face_it_followed() {
    let was = part();
    let (moved, now) = moving(&was, "t", json!({"dx": 5.0}));
    assert_eq!(moved.detached, ["t"]);
    let t = feature(&now, "t").unwrap();
    assert!(t.get("face").is_none(), "{t}");
    let (p, q) = (Editor::open(&was, "t").unwrap().plane, Editor::open(&now, "t").unwrap().plane);
    assert!((q.origin - p.origin - DVec3::X * 5.0).length() < 1e-5);
    near(&feature(&now, "lid").unwrap()["regions"][0], DVec3::new(28.68, 9.0, 23.24));
    assert_eq!(feature(&now, "pad"), feature(&was, "pad"));
    assert_eq!(feature(&now, "s"), feature(&was, "s"));
}

#[test]
fn a_body_built_on_the_moved_sketch_is_not_moved_twice() {
    let named = vec!["b1".to_string(), "b2".to_string()];
    assert_eq!(not_built_on(&part(), &["s".into()], named.clone()), ["b2"]);
    assert_eq!(not_built_on(&part(), &["other".into()], named), ["b1"]);
}

#[test]
fn what_is_built_on_a_pipe_goes_along_with_its_path() {
    let was = doc(json!([
        {"id": "s", "type": "sketch", "plane": {"origin": [20.0, 5.0, 8.0], "normal": [0.6, 0.0, 0.8], "xdir": [0.8, 0.0, -0.6]},
         "entities": [{"id": "l", "type": "line", "x1": 4.0, "y1": 2.0, "x2": 30.0, "y2": 2.0}], "constraints": []},
        {"id": "pad", "type": "pipe", "path": "s", "diameter": 8.0, "operation": "new"},
        {"id": "round", "type": "fillet", "radius": 1.0,
         "edges": [{"kind": "edge", "by": "nearest", "body": "b1", "point": [23.2, 11.0, 5.6]}]},
    ]));
    let (_, now) = moving(&was, "s", json!({"dx": 3.0, "dy": -4.0, "dz": 5.0}));
    near(&feature(&now, "round").unwrap()["edges"][0]["point"], DVec3::new(26.2, 7.0, 10.6));
    assert_eq!(feature(&now, "pad"), feature(&was, "pad"));
}

const U: DVec3 = DVec3::new(0.8, 0.0, -0.6);
const N: DVec3 = DVec3::new(0.6, 0.0, 0.8);

fn on_plane(x: f64, y: f64, h: f64) -> DVec3 {
    DVec3::new(20.0, 5.0, 8.0) + U * x + DVec3::Y * y + N * h
}

fn shift(v: DVec3) -> Value {
    json!({"dx": v.x, "dy": v.y, "dz": v.z})
}

fn with(steps: Value) -> Doc {
    let mut d = part();
    let list = d.get_mut("features").unwrap().as_array_mut().unwrap();
    list.extend(steps.as_array().unwrap().iter().cloned());
    d
}

fn edge(p: DVec3) -> Value {
    json!({"kind": "edge", "by": "nearest", "body": "b1", "point": p.to_array(), "dir": [0.0, 1.0, 0.0]})
}

#[test]
fn picks_after_a_turned_move_of_the_body_go_the_turned_way() {
    let turned = DVec3::new(-7.0, 34.0, 15.0);
    let was = with(json!([
        {"id": "turn", "type": "move", "bodies": ["b1"], "dx": 0.0, "dy": 4.0, "dz": 0.0, "rx": 0.0, "ry": 0.0, "rz": 90.0},
        {"id": "late", "type": "chamfer", "distance": 1.0, "edges": [edge(turned)]},
    ]));
    let (_, now) = moving(&was, "s", json!({"dx": 3.0, "dz": 1.0}));
    near(&feature(&now, "late").unwrap()["edges"][0]["point"], turned + DVec3::new(0.0, 3.0, 1.0));
    near(&feature(&now, "round").unwrap()["edges"][0]["point"], DVec3::new(33.0, 6.0, 16.0));
}

/// A round hole of radius 1.5 through the slanted pad from its own sketch, with a pick on its far rim, one on its wall
/// and one on the pad's own corner.
fn holed() -> (Doc, [DVec3; 3]) {
    let at = [on_plane(5.5, 2.0, 12.0), on_plane(4.0, 3.5, 6.0), on_plane(9.0, 2.0, 12.0)];
    let d = with(json!([
        {"id": "h", "type": "sketch", "plane": {"origin": [20.0, 5.0, 8.0], "normal": [0.6, 0.0, 0.8], "xdir": [0.8, 0.0, -0.6]},
         "entities": [{"id": "c", "type": "circle", "x": 4.0, "y": 2.0, "radius": 1.5}], "constraints": []},
        {"id": "cut", "type": "extrude", "sketch": "h", "distance": 40.0, "operation": "cut", "targets": ["b1"]},
        {"id": "rim", "type": "chamfer", "distance": 0.2, "edges": [edge(at[0]), edge(at[1]), edge(at[2])]},
    ]));
    (d, at)
}

#[test]
fn picks_on_a_hole_go_with_the_sketch_that_cut_it() {
    let (was, at) = holed();
    let rims = |now: &Doc| feature(now, "rim").unwrap()["edges"].clone();

    let by = U * 1.0 + DVec3::Y * 0.5;
    let now = rims(&moving(&was, "h", shift(by)).1);
    near(&now[0]["point"], at[0] + by);
    near(&now[1]["point"], at[1] + by);
    near(&now[2]["point"], at[2]);

    let now = rims(&moving(&was, "h", shift(U + N * 2.0)).1);
    near(&now[0]["point"], at[0] + U);

    let now = rims(&moving(&was, "s", shift(by)).1);
    near(&now[0]["point"], at[0]);
    near(&now[2]["point"], at[2] + by);
}

#[test]
fn a_projected_curve_stays_linked_only_to_what_moves_along() {
    let line = |x: f64| json!({"kind": "line", "x1": x, "y1": 0.0, "x2": x, "y2": 5.0});
    let source =
        |b: &str, p: [f64; 3]| json!({"kind": "edge", "body": b, "sel": {"kind": "edge", "by": "nearest", "point": p}});
    let mut was = part();
    let list = was.get_mut("features").unwrap().as_array_mut().unwrap();
    list.push(json!({"id": "p", "type": "sketch", "plane": "XY", "constraints": [], "entities": [
        {"id": "a", "type": "projected", "curve": line(3.0), "source": source("b1", [30.0, 6.0, 15.0])},
        {"id": "b", "type": "projected", "curve": line(8.0), "source": source("b2", [2.5, 0.0, 2.5])},
    ]}));
    let shapes = |d: &Doc| feature(d, "p").unwrap()["entities"].clone();

    let (moved, now) = moving(&was, "p", json!({"dx": 5.0}));
    assert_eq!(moved.left_behind(), Some("tool.sketchMove.unlinked"));
    assert_eq!(shapes(&now)[0], json!({"id": "a", "type": "line", "x1": 3.0, "y1": 0.0, "x2": 3.0, "y2": 5.0}));

    let f = json!({"id": "mv", "type": "move", "sketches": ["s", "p"], "dx": 5.0, "dy": 0.0, "dz": 0.0});
    let moved = Moved::of(&was, &f, None).unwrap();
    let mut now = was.clone();
    crate::tools::insert(&mut now, f).unwrap();
    moved.apply(&mut now);
    let both = shapes(&now);
    assert_eq!(both[0]["type"], "projected", "its body goes along");
    near(&both[0]["source"]["sel"]["point"], DVec3::new(35.0, 6.0, 15.0));
    assert_eq!(both[1]["type"], "line");
}
