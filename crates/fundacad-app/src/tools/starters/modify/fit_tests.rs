use std::cell::Cell;
use std::sync::Arc;

use glam::Vec3;
use serde_json::{json, Value};

use super::{fit, sources_extent, Fitted};
use crate::selection::{Pick, PickKind, Selection};
use crate::tools::{started, tool, Doc, Target};
use crate::viewport::scene::tests::block;
use crate::viewport::scene::Body;

fn doc(features: Value) -> Doc {
    json!({ "features": features }).as_object().cloned().unwrap()
}

fn plain() -> Doc {
    doc(json!([{"id": "f1", "type": "box"}, {"id": "f2", "type": "box"}]))
}

fn holed() -> Doc {
    doc(json!([
        {"id": "f1", "type": "box"},
        {"id": "f2", "type": "extrude", "operation": "cut"},
        {"id": "f3", "type": "hole"},
        {"id": "f4", "type": "extrude", "operation": "new"},
    ]))
}

fn named(id: &str, mut b: Body) -> Arc<Body> {
    b.id = id.into();
    Arc::new(b)
}

/// `blocks` joined into one body, block k's faces numbered from 6k.
fn joined(id: &str, blocks: &[(Vec3, Vec3, &str)]) -> Arc<Body> {
    let mut out = Body { id: id.into(), ..Default::default() };
    for (k, (lo, hi, owner)) in blocks.iter().enumerate() {
        let b = block(*lo, *hi, owner);
        let base = out.positions.len() as u32 / 3;
        out.positions.extend(&b.positions);
        out.indices.extend(b.indices.iter().map(|i| i + base));
        out.face_ids.extend(b.face_ids.iter().map(|f| f + 6 * k as u32));
        out.face_owners.extend(b.face_owners);
    }
    Arc::new(out)
}

fn face(body: &str, face: u32) -> Pick {
    Pick::Face { body: body.into(), face, point: [4.0, -2.5, 7.0], normal: [0.0, 0.0, 1.0] }
}

fn fitted(id: &str, d: &Doc, picks: Vec<Pick>, shown: &[Arc<Body>]) -> Fitted {
    let s = Selection { picks };
    let (_, start) = started(tool(id).unwrap(), d, &s).unwrap();
    fit(id, start, d, &s, shown)
}

fn feature(id: &str, d: &Doc, picks: Vec<Pick>, shown: &[Arc<Body>]) -> Value {
    let f = fitted(id, d, picks, shown);
    assert_eq!(f.before, Vec::<Value>::new());
    f.start.feature
}

fn two_bodies() -> Vec<Arc<Body>> {
    vec![
        named("b1", block(Vec3::new(5.0, -3.0, 2.0), Vec3::new(35.0, 9.0, 9.0), "f1")),
        named("b2", block(Vec3::new(-40.0, 1.0, 0.5), Vec3::new(-27.5, 18.25, 4.0), "f2")),
    ]
}

#[test]
fn a_linear_pattern_spaces_the_active_body_by_its_length() {
    let f = feature("pattern-linear", &plain(), vec![], &two_bodies());
    assert_eq!(f, json!({"id": "f3", "type": "patternLinear", "count": 4, "spacing": 12.5, "axis": "X"}));
}

#[test]
fn a_pattern_with_nothing_built_keeps_twenty() {
    let f = feature("pattern-linear", &plain(), vec![], &[]);
    assert_eq!(f, json!({"id": "f3", "type": "patternLinear", "count": 4, "spacing": 20.0, "axis": "X"}));
    let flat = vec![named("b1", block(Vec3::new(3.0, 1.0, 0.0), Vec3::new(3.0, 8.0, 5.0), "f1"))];
    let f = feature("pattern-linear", &plain(), vec![], &flat);
    assert_eq!(f["spacing"], json!(20.0));
}

#[test]
fn a_rect_pattern_spaces_the_picked_bodies_both_ways() {
    let picks = vec![Pick::Body { body: "b1".into() }];
    let f = feature("pattern-rect", &plain(), picks, &two_bodies());
    assert_eq!(
        f,
        json!({"id": "f3", "type": "patternRect", "countX": 3, "countY": 3, "spacingX": 30.0, "spacingY": 12.0,
            "bodies": ["b1"]})
    );
    let picks = vec![Pick::Body { body: "b2".into() }, Pick::Body { body: "b1".into() }];
    let f = feature("pattern-rect", &plain(), picks, &two_bodies());
    assert_eq!((f["spacingX"].clone(), f["spacingY"].clone()), (json!(75.0), json!(21.25)));
}

fn drilled() -> Vec<Arc<Body>> {
    vec![joined(
        "b1",
        &[
            (Vec3::new(5.0, -3.0, 2.0), Vec3::new(35.0, 9.0, 9.0), "f1"),
            (Vec3::new(10.0, 0.0, 2.0), Vec3::new(14.5, 4.0, 9.0), "f3"),
            (Vec3::new(20.0, 1.0, 2.0), Vec3::new(21.0, 6.0, 9.0), "f2"),
            (Vec3::new(30.0, 1.0, 2.0), Vec3::new(31.0, 2.0, 9.0), "f4"),
        ],
    )]
}

#[test]
fn a_face_of_a_hole_patterns_the_hole() {
    let f = feature("pattern-linear", &holed(), vec![face("b1", 8)], &drilled());
    assert_eq!(
        f,
        json!({"id": "f5", "type": "patternLinear", "count": 4, "spacing": 4.5, "axis": "X", "features": ["f3"]})
    );
}

#[test]
fn a_face_of_a_rib_or_a_web_patterns_the_wall_and_not_its_body() {
    for kind in ["rib", "web"] {
        let mut d = holed();
        d["features"][2] = json!({"id": "f3", "type": "rib", "kind": kind, "sketch": "s1", "thickness": 2});
        let f = feature("pattern-linear", &d, vec![face("b1", 8)], &drilled());
        assert_eq!(
            f,
            json!({"id": "f5", "type": "patternLinear", "count": 4, "spacing": 4.5, "axis": "X", "features": ["f3"]})
        );
    }
}

#[test]
fn faces_of_several_cuts_pattern_them_in_timeline_order() {
    let picks = vec![face("b1", 8), face("b1", 13), face("b1", 7)];
    let f = feature("pattern-rect", &holed(), picks, &drilled());
    assert_eq!(
        f,
        json!({"id": "f5", "type": "patternRect", "countX": 3, "countY": 3, "spacingX": 11.0, "spacingY": 6.0,
            "features": ["f2", "f3"]})
    );
}

#[test]
fn a_face_of_a_box_or_a_new_extrude_patterns_its_body() {
    for picked in [1, 19] {
        let f = feature("pattern-linear", &holed(), vec![face("b1", picked)], &drilled());
        assert_eq!(
            f,
            json!({"id": "f5", "type": "patternLinear", "count": 4, "spacing": 30.0, "axis": "X", "bodies": ["b1"]})
        );
    }
}

#[test]
fn a_circular_pattern_of_a_hole_keeps_its_angle() {
    let f = feature("pattern-circular", &holed(), vec![Pick::Body { body: "b1".into() }, face("b1", 6)], &drilled());
    assert_eq!(f["features"], json!(["f3"]));
    assert_eq!(f.get("bodies"), None);
    assert_eq!(f.get("spacing"), None);
    assert_eq!(f["angle"], json!(360));
}

#[test]
fn a_split_by_a_datum_alone_cuts_every_shown_body() {
    let picks = vec![Pick::Plane { id: "f2".into() }];
    let f = feature("split", &plain(), picks, &two_bodies());
    assert_eq!(
        f,
        json!({"id": "f3", "type": "split", "keep": "both", "groupSides": true, "planeId": "f2", "bodies": ["b1", "b2"]})
    );
    let picks = vec![Pick::Plane { id: "f2".into() }, Pick::Body { body: "b2".into() }];
    assert_eq!(feature("split", &plain(), picks, &two_bodies())["bodies"], json!(["b2"]));
    let picks = vec![Pick::Plane { id: "XZ".into() }];
    assert_eq!(feature("split", &plain(), picks, &two_bodies()).get("bodies"), None);
}

#[test]
fn separate_takes_the_only_body_or_waits_for_a_pick() {
    let one = vec![two_bodies().remove(1)];
    let s = fitted("separate", &plain(), vec![], &one).start;
    assert_eq!(s.feature, json!({"id": "f3", "type": "separate", "bodies": ["b2"]}));
    assert_eq!(s.arm(), None);
    let s = fitted("separate", &plain(), vec![], &two_bodies()).start;
    assert_eq!(s.feature, json!({"id": "f3", "type": "separate", "bodies": []}));
    assert_eq!(s.arm(), Some(Target { field: "bodies", kind: PickKind::Body, many: true }));
    let s = fitted("separate", &plain(), vec![face("b1", 2)], &two_bodies()).start;
    assert_eq!(s.feature["bodies"], json!(["b1"]));
}

#[test]
fn a_mirror_about_a_flat_face_puts_a_mirror_plane_before_it() {
    let f = fitted("mirror", &plain(), vec![face("b1", 5)], &two_bodies());
    assert_eq!(f.start.feature, json!({"id": "f3", "type": "mirror", "plane": {"name": "f4"}, "bodies": ["b1"]}));
    assert_eq!(
        f.before,
        vec![json!({"id": "f4", "type": "datumPlane", "offset": 0, "name": "Mirror plane",
            "plane": {"origin": [4.0, -2.5, 7.0], "normal": [0.0, 0.0, 1.0], "xdir": [1.0, 0.0, 0.0]},
            "face": {"kind": "face", "by": "nearest", "point": [4.0, -2.5, 7.0], "body": "b1"}, "at": [4.0, -2.5, 7.0]})]
    );
}

#[test]
fn a_mirror_with_a_plane_picked_needs_no_datum() {
    let picks = vec![face("b1", 5), Pick::Plane { id: "YZ".into() }];
    let f = feature("mirror", &plain(), picks, &two_bodies());
    assert_eq!(f, json!({"id": "f3", "type": "mirror", "plane": {"name": "YZ"}, "bodies": ["b1"]}));
    assert_eq!(
        feature("mirror", &plain(), vec![], &two_bodies()),
        json!({"id": "f3", "type": "mirror", "plane": "XY"})
    );
}

fn slanted_blocks(n: usize) -> Vec<Arc<Body>> {
    let turn = glam::Quat::from_euler(glam::EulerRot::XYZ, 0.31, -0.57, 0.83);
    (0..n)
        .map(|k| {
            let at = k as f32;
            let mut b =
                block(Vec3::new(4.5 + 3.0 * at, -2.25, 1.5), Vec3::new(6.0 + 3.0 * at, 1.75 + 0.5 * at, 7.0), "f1");
            for p in b.positions.chunks_exact_mut(3) {
                let q = turn * Vec3::from_slice(p) + Vec3::new(37.5, -12.25, 8.0);
                p.copy_from_slice(&q.to_array());
            }
            named(&format!("b{k}"), b)
        })
        .collect()
}

fn box_of(bodies: &[&Arc<Body>]) -> ([f32; 3], [f32; 3]) {
    let points = || bodies.iter().flat_map(|b| b.positions.chunks_exact(3).map(Vec3::from_slice));
    (points().fold(Vec3::INFINITY, Vec3::min).to_array(), points().fold(Vec3::NEG_INFINITY, Vec3::max).to_array())
}

#[test]
fn a_pattern_of_named_slanted_bodies_boxes_only_those() {
    let shown = slanted_blocks(5);
    let got = super::sources_extent(&json!({ "bodies": ["b2", "b4"] }), &shown);
    assert_eq!(got, Some(box_of(&[&shown[2], &shown[4]])));
    assert_ne!(got, Some(box_of(&[&shown[0], &shown[4]])));
}

#[test]
fn a_pattern_naming_no_body_boxes_the_last_shown_one() {
    let shown = slanted_blocks(5);
    assert_eq!(super::sources_extent(&json!({ "bodies": [] }), &shown), Some(box_of(&[&shown[4]])));
    assert_eq!(super::sources_extent(&json!({}), &shown[..1]), Some(box_of(&[&shown[0]])));
    assert_eq!(super::sources_extent(&json!({}), &[]), None);
}

#[test]
fn a_pattern_naming_only_hidden_bodies_has_no_box() {
    let shown = slanted_blocks(3);
    assert_eq!(super::sources_extent(&json!({ "bodies": ["b7", "gone"] }), &shown), None);
    assert_eq!(super::sources_extent(&json!({ "bodies": ["gone", "b1"] }), &shown), Some(box_of(&[&shown[1]])));
}

#[test]
fn two_thousand_named_bodies_box_fast() {
    let shown = slanted_blocks(2000);
    let names: Vec<String> = (0..2000).rev().map(|k| format!("b{k}")).collect();
    let f = json!({ "bodies": names });
    let start = std::time::Instant::now();
    let got = super::sources_extent(&f, &shown);
    let took = start.elapsed().as_millis();
    assert_eq!(got, Some(box_of(&shown.iter().collect::<Vec<_>>())));
    assert!(took < 50, "took {took} ms");
}

thread_local! {
    pub(super) static WALKS: Cell<usize> = const { Cell::new(0) };
}

fn moved(ids: &[&str]) -> Value {
    json!({ "type": "move", "bodies": ids })
}

fn slanted(id: &str, k: f32) -> Arc<Body> {
    let mut b =
        block(Vec3::new(3.5 * k - 7.0, -2.25 * k, 1.5 + k), Vec3::new(4.0 * k + 1.0, 6.5 - k, 9.0 + 2.0 * k), "f1");
    // A vertex no triangle uses stays out of the box.
    b.positions.extend([900.0, -900.0, 900.0]);
    named(id, b)
}

#[test]
fn a_move_over_many_bodies_walks_each_body_once_however_often_its_box_is_asked() {
    let shown: Vec<Arc<Body>> = (0..40).map(|k| slanted(&format!("b{k}"), k as f32)).collect();
    let ids: Vec<String> = (0..40).map(|k| format!("b{k}")).collect();
    let all = json!({ "type": "move", "bodies": ids });
    let start = WALKS.get();
    let first = sources_extent(&all, &shown);
    for _ in 0..5 {
        assert_eq!(sources_extent(&all, &shown), first);
    }
    assert_eq!(WALKS.get() - start, 40);
    assert_eq!(first, Some(([-7.0, -87.75, 1.5], [157.0, 6.5, 87.0])));
}

#[test]
fn the_box_folds_none_one_or_many_named_bodies() {
    let shown: Vec<Arc<Body>> =
        [2.0, -3.0, 5.0].iter().enumerate().map(|(i, &k)| slanted(&format!("b{i}"), k)).collect();
    assert_eq!(sources_extent(&moved(&["gone"]), &shown), None);
    assert_eq!(sources_extent(&moved(&["b1"]), &shown), Some(([-17.5, 6.75, -1.5], [-11.0, 9.5, 3.0])));
    assert_eq!(sources_extent(&moved(&["b0", "b2"]), &shown), Some(([0.0, -11.25, 3.5], [21.0, 4.5, 19.0])));
    assert_eq!(sources_extent(&moved(&["b2", "b1", "b0"]), &shown), Some(([-17.5, -11.25, -1.5], [21.0, 9.5, 19.0])));
}

#[test]
fn a_rebuilt_body_under_the_same_id_gets_its_own_box() {
    let first = vec![slanted("b7", 1.5)];
    let before = sources_extent(&moved(&["b7"]), &first);
    drop(first);
    let again = vec![slanted("b7", 4.0)];
    let after = sources_extent(&moved(&["b7"]), &again);
    assert_eq!(before, Some(([-1.75, -3.375, 3.0], [7.0, 5.0, 12.0])));
    assert_eq!(after, Some(([7.0, -9.0, 5.5], [17.0, 2.5, 17.0])));
    let start = WALKS.get();
    let copy = vec![Arc::new((*again[0]).clone())];
    assert_eq!(sources_extent(&moved(&["b7"]), &copy), after);
    assert_eq!(WALKS.get() - start, 1);
}
