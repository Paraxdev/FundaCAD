use serde_json::{json, Value};

use super::*;
use crate::tools::run::Run;
use crate::tools::{insert, started, tool};

fn doc(v: Value) -> Doc {
    v.as_object().unwrap().clone()
}

fn sel(picks: Vec<Pick>) -> Selection {
    Selection { picks }
}

fn face(point: [f32; 3]) -> Pick {
    Pick::Face { body: "body2".into(), face: 3, point, normal: [0., 0., 1.] }
}

fn area(sketch: &str, point: [f64; 3]) -> Pick {
    Pick::Area { sketch: sketch.into(), point }
}

fn rect_sketch(id: &str, plane: &str, construction: bool) -> Value {
    let mut entities = vec![json!({"type": "rectangle", "id": "r1", "x": 12, "y": 4, "width": 10, "height": 6})];
    if construction {
        entities.push(json!({"type": "line", "id": "l1", "x1": 30, "y1": -2, "x2": 30, "y2": 9, "construction": true}));
    }
    json!({"id": id, "type": "sketch", "plane": plane, "entities": entities})
}

fn path_sketch(id: &str) -> Value {
    json!({"id": id, "type": "sketch", "plane": "XZ", "entities": [{"type": "line", "id": "l1", "x1": 0, "y1": 0, "x2": 0, "y2": 25}]})
}

fn feat(start: &Start) -> Value {
    let mut f = start.feature.clone();
    f.as_object_mut().unwrap().remove("id");
    f
}

fn run_of(d: &Doc, id: &str, picks: Vec<Pick>) -> (Run, Doc, Start) {
    let (fid, start) = started(tool(id).unwrap(), d, &sel(picks)).unwrap();
    let mut now = d.clone();
    insert(&mut now, start.feature.clone()).unwrap();
    let mut r = Run::new(d.clone(), id.into(), format!("Add {id}"), fid, start.need.clone());
    r.set_arm(&mut now, start.arm());
    (r, now, start)
}

/// The feature the run added, the last in the list.
fn last(d: &Doc) -> Value {
    let mut f = d["features"].as_array().unwrap().last().unwrap().clone();
    f.as_object_mut().unwrap().remove("id");
    f
}

#[test]
fn operation_is_new_until_something_makes_a_solid() {
    assert_eq!(operation(&doc(json!({}))), "new");
    assert_eq!(
        operation(&doc(json!({"features": [rect_sketch("s1", "XY", false), {"id": "d1", "type": "datumPlane"}]}))),
        "new"
    );
    let boxed = json!({"features": [{"id": "b1", "type": "box"}, rect_sketch("s1", "XY", false)]});
    assert_eq!(operation(&doc(boxed.clone())), "join");
    let mut d = doc(boxed);
    d.insert("suppressed".into(), json!(["b1"]));
    assert_eq!(operation(&d), "new");
    d.remove("suppressed");
    d.insert("rollback".into(), json!(0));
    assert_eq!(operation(&d), "new");
}

#[test]
fn extrude_takes_a_face_as_press_pull_a_sketch_whole_its_areas_or_waits_for_areas() {
    let d = doc(json!({"features": [{"id": "b1", "type": "box"}, rect_sketch("s1", "XY", false)]}));
    let (_, s) = started(tool("extrude").unwrap(), &d, &sel(vec![face([4.5, -2.0, 7.0])])).unwrap();
    assert_eq!(
        feat(&s),
        json!({"type": "press-pull", "distance": 0, "mode": "auto", "body": "body2",
            "face": {"kind": "face", "by": "nearest", "point": [4.5, -2.0, 7.0], "body": "body2"}})
    );
    assert_eq!(s.need, vec![Target { field: "face", kind: PickKind::Face, many: false }]);
    assert_eq!(s.arm(), None);
    let other = Pick::Face { body: "body3".into(), face: 1, point: [9.0, 9.5, 1.0], normal: [0.0, 1.0, 0.0] };
    let three = sel(vec![face([4.5, -2.0, 7.0]), other, face([-3.0, 6.5, 2.0])]);
    for id in ["extrude", "presspull"] {
        let (_, s) = started(tool(id).unwrap(), &d, &three).unwrap();
        assert_eq!(
            feat(&s),
            json!({"type": "press-pull", "distance": 0, "mode": "auto", "body": "body2",
                "face": [{"kind": "face", "by": "nearest", "point": [4.5, -2.0, 7.0], "body": "body2"},
                    {"kind": "face", "by": "nearest", "point": [-3.0, 6.5, 2.0], "body": "body2"}]})
        );
    }
    assert!(leaves_faces_out(&three) && !leaves_faces_out(&sel(vec![face([4.5, -2.0, 7.0])])));
    assert!(!leaves_faces_out(&sel(vec![])));
    let (_, s) = started(tool("extrude").unwrap(), &d, &sel(vec![Pick::Sketch { feature: "s1".into() }])).unwrap();
    assert_eq!(feat(&s), json!({"type": "extrude", "distance": 0, "operation": "join", "sketch": "s1"}));
    assert!(s.need.is_empty());
    let picks = vec![area("s1", [13.0, 5.0, 0.0]), area("s9", [1.0, 1.0, 1.0]), area("s1", [15.0, 6.0, 0.0])];
    let (_, s) = started(tool("extrude").unwrap(), &d, &sel(picks)).unwrap();
    assert_eq!(
        feat(&s),
        json!({"type": "extrude", "distance": 0, "operation": "join", "sketch": "s1", "regions": [[13.0, 5.0, 0.0], [15.0, 6.0, 0.0]]})
    );
    assert_eq!(s.arm(), None);
    let (_, s) = started(tool("extrude").unwrap(), &d, &sel(vec![])).unwrap();
    assert_eq!(feat(&s), json!({"type": "extrude", "distance": 0, "operation": "join", "regions": []}));
    assert_eq!(s.arm(), Some(REGIONS));
}

#[test]
fn extrude_needs_a_profile_and_walls_an_open_sketch() {
    let words = "Extrude needs a profile, draw a closed sketch first";
    assert_eq!(started(tool("extrude").unwrap(), &doc(json!({})), &sel(vec![])).unwrap_err(), words);
    let d = doc(json!({"features": [path_sketch("p1"), {"id": "p2", "type": "sketch", "plane": "XY", "entities": [
        {"type": "line", "id": "c1", "x1": 3, "y1": 1, "x2": 9, "y2": 1, "construction": true}]}]}));
    assert_eq!(started(tool("extrude").unwrap(), &d, &sel(vec![])).unwrap_err(), words);
    let (_, s) = started(tool("extrude").unwrap(), &d, &sel(vec![Pick::Sketch { feature: "p1".into() }])).unwrap();
    assert_eq!(
        feat(&s),
        json!({"type": "extrude", "sketch": "p1", "distance": 10, "operation": "new", "thin": true, "curves": ["l1"],
            "thickness": 2, "side": "center"})
    );
    assert!(s.need.is_empty());
    let err = started(tool("extrude").unwrap(), &d, &sel(vec![Pick::Sketch { feature: "p2".into() }])).unwrap_err();
    assert_eq!(err, "The sketch has no curve to extrude");
}

#[test]
fn area_clicks_name_the_sketch_add_and_drop_regions_and_refuse_another_sketch() {
    let d = doc(json!({"features": [rect_sketch("s1", "XY", false), rect_sketch("s2", "XZ", false)]}));
    let (mut r, mut now, _) = run_of(&d, "extrude", vec![]);
    assert_eq!(r.missing(&now), Some("Pick the profiles first".into()));
    let pick = |sketch: &str, p: [f64; 3]| json!({"sketch": sketch, "point": p});
    r.pick(&mut now, pick("s1", [13.0, 5.0, 0.0]), None).unwrap();
    assert_eq!(last(&now)["sketch"], "s1");
    assert_eq!(last(&now)["regions"], json!([[13.0, 5.0, 0.0]]));
    r.pick(&mut now, pick("s1", [16.0, 3.0, 0.0]), None).unwrap();
    let err = r.pick(&mut now, pick("s2", [13.0, 0.0, 5.0]), None).unwrap_err();
    assert_eq!(err, "Pick areas of one sketch");
    assert_eq!(last(&now)["regions"], json!([[13.0, 5.0, 0.0], [16.0, 3.0, 0.0]]));
    r.pick(&mut now, Value::Null, Some(json!([13.0, 5.0, 0.0]))).unwrap();
    r.pick(&mut now, Value::Null, Some(json!([16.0, 3.0, 0.0]))).unwrap();
    assert_eq!(last(&now)["regions"], json!([]));
    r.pick(&mut now, pick("s2", [13.0, 0.0, 5.0]), None).unwrap();
    assert_eq!(last(&now)["sketch"], "s2", "an empty list takes another sketch");
    assert_eq!(r.missing(&now), None);
    let err = r.pick(&mut now, json!({"point": [0, 0, 0]}), None).unwrap_err();
    assert_eq!(err, "Click inside a closed sketch area");
}

#[test]
fn revolve_turns_about_the_construction_line_the_sketch_y_axis_or_a_straight_edge() {
    let d = doc(json!({"features": [rect_sketch("s1", "XZ", true), rect_sketch("s2", "XY", false)]}));
    let line = json!({"origin": [30.0, 0.0, -2.0], "dir": [0.0, 0.0, 11.0]});
    let y_axis = json!({"origin": [0.0, 0.0, 0.0], "dir": [0.0, 1.0, 0.0]});
    let (_, s) = started(tool("revolve").unwrap(), &d, &sel(vec![Pick::Sketch { feature: "s1".into() }])).unwrap();
    assert_eq!(feat(&s), json!({"type": "revolve", "angle": 360, "operation": "new", "sketch": "s1", "axis": line}));
    assert!(s.need.is_empty());
    let (_, s) = started(tool("revolve").unwrap(), &d, &sel(vec![Pick::Sketch { feature: "s2".into() }])).unwrap();
    assert_eq!(feat(&s), json!({"type": "revolve", "angle": 360, "operation": "new", "sketch": "s2", "axis": y_axis}));
    let edge = |dir| Pick::Edge { body: "b".into(), edge: 2, mid: [1.5, 2.0, -3.0], dir };
    let picks = vec![Pick::Sketch { feature: "s2".into() }, edge(Some([0.0, 0.6, 0.8]))];
    let (_, s) = started(tool("revolve").unwrap(), &d, &sel(picks)).unwrap();
    assert_eq!(s.feature["axis"], json!({"origin": [1.5, 2.0, -3.0], "dir": [0.0, 0.6, 0.8]}));
    assert_eq!(s.feature["axisEdge"], json!({"kind": "edge", "by": "nearest", "point": [1.5, 2.0, -3.0], "body": "b"}));
    let picks = vec![Pick::Sketch { feature: "s2".into() }, edge(None)];
    assert_eq!(started(tool("revolve").unwrap(), &d, &sel(picks)).unwrap_err(), crate::i18n::t(STRAIGHT));

    let (mut r, mut now, s) = run_of(&d, "revolve", vec![]);
    assert_eq!(s.feature["axis"], "Z");
    r.pick(&mut now, json!({"sketch": "s2", "point": [13.0, 5.0, 0.0]}), None).unwrap();
    assert_eq!(last(&now)["axis"], y_axis, "a sketch with no construction line turns about its Y axis");
    r.pick(&mut now, Value::Null, Some(json!([13.0, 5.0, 0.0]))).unwrap();
    r.pick(&mut now, json!({"sketch": "s1", "point": [13.0, 0.0, 5.0]}), None).unwrap();
    assert_eq!(last(&now)["axis"], line);
}

#[test]
fn a_revolve_axis_edge_picked_in_the_card_must_be_straight_and_stays_with_another_sketch() {
    let d = doc(json!({"features": [rect_sketch("s1", "XZ", true), rect_sketch("s2", "XY", false)]}));
    let (mut r, mut now, _) = run_of(&d, "revolve", vec![area("s2", [13.0, 5.0, 0.0])]);
    let id = r.feature.clone();
    r.set_arm(&mut now, Some(Target { field: "axisEdge", kind: PickKind::Edge, many: false }));
    let curved = Pick::Edge { body: "body1".into(), edge: 4, mid: [6.0, -2.5, 3.0], dir: None };
    assert_eq!(fits(&now, &id, "axisEdge", &curved).unwrap_err(), crate::i18n::t(STRAIGHT));
    let straight = Pick::Edge { body: "body1".into(), edge: 5, mid: [6.0, -2.5, 3.0], dir: Some([0.0, 0.0, -1.0]) };
    assert_eq!(fits(&now, &id, "axisEdge", &straight), Ok(()));
    assert_eq!(fits(&now, &id, "regions", &curved), Ok(()), "only the axis edge is checked");
    r.pick(&mut now, straight.selector().unwrap(), None).unwrap();
    after_pick(&mut now, &id, "axisEdge", &straight);
    let edge_line = json!({"origin": [6.0, -2.5, 3.0], "dir": [0.0, 0.0, -1.0]});
    assert_eq!(last(&now)["axis"], edge_line);
    assert_eq!(last(&now)["axisEdge"], straight.selector().unwrap());
    r.set_arm(&mut now, Some(REGIONS));
    r.pick(&mut now, Value::Null, Some(json!([13.0, 5.0, 0.0]))).unwrap();
    r.pick(&mut now, json!({"sketch": "s1", "point": [13.0, 0.0, 5.0]}), None).unwrap();
    assert_eq!((last(&now)["sketch"].clone(), last(&now)["axis"].clone()), (json!("s1"), edge_line));
}

#[test]
fn loft_takes_one_profile_per_sketch_and_waits_for_two() {
    let d = doc(json!({"features": [rect_sketch("s1", "XY", false), rect_sketch("s2", "XZ", false)]}));
    let picks = vec![area("s1", [13.0, 5.0, 0.0]), area("s1", [14.0, 5.0, 0.0]), area("s2", [13.0, 0.0, 5.0])];
    let (_, s) = started(tool("loft").unwrap(), &d, &sel(picks)).unwrap();
    assert_eq!(
        feat(&s),
        json!({"type": "loft", "operation": "new", "profiles": [{"sketch": "s1", "region": [13.0, 5.0, 0.0]},
            {"sketch": "s2", "region": [13.0, 0.0, 5.0]}]})
    );
    let (mut r, mut now, _) = run_of(&d, "loft", vec![]);
    assert_eq!(r.missing(&now), Some("Pick the profiles first".into()));
    r.pick(&mut now, json!({"sketch": "s1", "point": [13.0, 5.0, 0.0]}), None).unwrap();
    assert_eq!(r.missing(&now), Some("Pick two profiles first".into()));
    let err = r.pick(&mut now, json!({"sketch": "s1", "point": [20.0, 5.0, 0.0]}), None).unwrap_err();
    assert_eq!(err, "Pick one profile of each sketch");
    r.pick(&mut now, json!({"sketch": "s2", "point": [13.0, 0.0, 5.0]}), None).unwrap();
    assert_eq!(last(&now)["profiles"].as_array().unwrap().len(), 2);
    assert_eq!(r.missing(&now), None);
    assert!(r.finish(&mut now, true).unwrap().is_some());
}

fn slant_path(id: &str) -> Value {
    json!({"id": id, "type": "sketch", "plane": "XZ",
        "entities": [{"type": "line", "id": "l1", "x1": 7.5, "y1": -3, "x2": 19, "y2": 22.5}]})
}

#[test]
fn sweep_takes_the_only_profile_and_path_or_refuses_without_them() {
    let err = started(tool("sweep").unwrap(), &doc(json!({})), &sel(vec![])).err();
    assert_eq!(err, Some(t("tool.sweep.needProfile")));
    let only_path = doc(json!({"features": [slant_path("p1")]}));
    let err = started(tool("sweep").unwrap(), &only_path, &sel(vec![])).err();
    assert_eq!(err, Some(t("tool.sweep.needProfile")));
    let one = doc(json!({"features": [slant_path("p1"), rect_sketch("s1", "XY", false)]}));
    let (_, s) = started(tool("sweep").unwrap(), &one, &sel(vec![])).unwrap();
    let point = crate::sketch::areas::shown(&one, false, None)[1].areas[0].point;
    assert_eq!(feat(&s), json!({"type": "sweep", "operation": "new", "profile": "s1", "region": point, "path": "p1"}));
    assert_eq!(s.arm(), None);
    let lone = doc(json!({"features": [rect_sketch("s1", "XY", false)]}));
    let err = started(tool("sweep").unwrap(), &lone, &sel(vec![])).err();
    assert_eq!(err, Some(t("tool.sweep.needPath")));
}

#[test]
fn sweep_asks_the_profile_in_the_view_then_the_path_when_several_could_be_it() {
    let d =
        doc(json!({"features": [slant_path("p1"), rect_sketch("s1", "XY", false), rect_sketch("s2", "YZ", false)]}));
    let (mut r, mut now, s) = run_of(&d, "sweep", vec![]);
    assert_eq!(feat(&s), json!({"type": "sweep", "operation": "new"}));
    assert_eq!(r.arm, Some(PROFILE));
    assert_eq!(pick_prompt(&s.feature, &PROFILE), Some(t("tool.sweep.pickProfile")));
    r.pick(&mut now, json!({"sketch": "s2", "point": [0.0, 15.5, 7.25]}), None).unwrap();
    assert_eq!(
        last(&now),
        json!({"type": "sweep", "operation": "new", "profile": "s2", "region": [0.0, 15.5, 7.25], "path": null})
    );
    assert_eq!(r.arm, Some(PATH));
    assert_eq!(pick_prompt(&last(&now), &PATH), Some(t("tool.sweep.pickPath")));
    let fid = r.feature.clone();
    let own = Pick::Sketch { feature: "s2".into() };
    assert_eq!(fits(&now, &fid, "path", &own), Err(t("tool.sweep.needPath")));
    let other = Pick::Sketch { feature: "s1".into() };
    assert_eq!(fits(&now, &fid, "path", &other), Ok(()));
    r.pick(&mut now, crate::tools::entry(&other).unwrap(), None).unwrap();
    assert_eq!(
        last(&now),
        json!({"type": "sweep", "operation": "new", "profile": "s2", "region": [0.0, 15.5, 7.25], "path": "s1"})
    );
    assert_eq!((r.arm, r.missing(&now)), (None, None));
    assert_eq!(pick_prompt(&json!({"type": "loft"}), &PROFILE), None);
    assert_eq!(reopen(&last(&now)), Some(("tool.sweep", vec![PROFILE, PATH], None)));
    assert_eq!(reopen(&json!({"type": "loft", "sketches": ["s1", "s2"]})), None, "the form of older documents");
}

#[test]
fn sweep_refuses_a_profile_with_no_other_sketch_and_keeps_a_picked_path() {
    let pair = doc(json!({"features": [rect_sketch("s1", "XY", false), rect_sketch("s2", "XZ", false)]}));
    let (mut r, mut now, _) = run_of(&pair, "sweep", vec![]);
    let gone = doc(json!({"features": [rect_sketch("s1", "XY", false)]}));
    let mut solo = gone.clone();
    insert(&mut solo, json!({"id": "f2", "type": "sweep", "operation": "new"})).unwrap();
    let mut alone = Run::new(gone, "sweep".into(), "Add sweep".into(), "f2".into(), vec![PROFILE, PATH]);
    alone.set_arm(&mut solo, Some(PROFILE));
    let err = alone.pick(&mut solo, json!({"sketch": "s1", "point": [13.0, 5.0, 0.0]}), None).unwrap_err();
    assert_eq!(err, t("tool.sweep.needPath"));
    assert_eq!(last(&solo), json!({"type": "sweep", "operation": "new"}));
    r.pick(&mut now, json!({"sketch": "s1", "point": [13.0, 5.0, 0.0]}), None).unwrap();
    assert_eq!(last(&now)["path"], "s2");
    let d =
        doc(json!({"features": [slant_path("p1"), rect_sketch("s1", "XY", false), rect_sketch("s2", "XZ", false)]}));
    let (_, s) = started(tool("sweep").unwrap(), &d, &sel(vec![area("s2", [13.0, 0.0, 5.0])])).unwrap();
    assert_eq!(feat(&s), json!({"type": "sweep", "operation": "new", "profile": "s2", "region": [13.0, 0.0, 5.0]}));
    let picks = vec![Pick::Sketch { feature: "s1".into() }, Pick::Sketch { feature: "s2".into() }];
    let (_, s) = started(tool("sweep").unwrap(), &d, &sel(picks)).unwrap();
    assert_eq!(feat(&s), json!({"type": "sweep", "operation": "new", "profile": "s1", "path": "s2"}));
}

#[test]
fn sweep_keeps_the_chosen_area_when_the_path_changes_and_drops_it_with_the_profile() {
    let section = json!({"id": "s", "type": "sketch", "plane": "XY", "entities": [
        {"id": "a", "type": "circle", "x": 13, "y": -3, "radius": 4},
        {"id": "b", "type": "circle", "x": 25, "y": 8, "radius": 2}
    ]});
    let d = doc(json!({"features": [section, slant_path("p1"), slant_path("p2")]}));
    let shown = crate::sketch::areas::shown(&d, false, None);
    let [a, b] = shown[0].areas.as_slice() else { panic!("two areas") };
    let picks = vec![area("s", a.point), Pick::Sketch { feature: "p1".into() }];
    let (mut r, mut now, _) = run_of(&d, "sweep", picks);
    let expected = |region, path: &str| json!({"type": "sweep", "operation": "new", "profile": "s", "region": region, "path": path});
    assert_eq!(last(&now), expected(a.point, "p1"));
    r.set_arm(&mut now, Some(PATH));
    r.clear(&mut now).unwrap();
    assert_eq!(last(&now), json!({"type":"sweep", "operation":"new", "profile":"s", "region":a.point}));
    r.pick(&mut now, json!("p2"), None).unwrap();
    assert_eq!(last(&now), expected(a.point, "p2"));
    r.set_arm(&mut now, Some(PROFILE));
    r.pick(&mut now, crate::tools::entry(&area("s", b.point)).unwrap(), None).unwrap();
    assert_eq!(last(&now), expected(b.point, "p2"));
    r.set_arm(&mut now, Some(PROFILE));
    r.clear(&mut now).unwrap();
    assert_eq!(last(&now), json!({"type":"sweep", "operation":"new", "path":"p2"}));
    assert!(r.missing(&now).is_some());
}

#[test]
fn a_hole_takes_its_face_then_a_point_per_click() {
    let (_, s) = started(tool("hole").unwrap(), &doc(json!({})), &sel(vec![face([3.25, -8.0, 12.0])])).unwrap();
    assert_eq!(
        feat(&s),
        json!({"type": "hole", "holeType": "simple", "standard": "clearance", "size": "M3", "fit": "normal",
            "extent": "through", "depth": 10, "points": [[3.25, -8.0, 12.0]],
            "face": {"kind": "face", "by": "nearest", "point": [3.25, -8.0, 12.0], "body": "body2"}})
    );
    let d = doc(json!({"features": [{"id": "f1", "type": "box"}]}));
    let (mut r, mut now, s) = run_of(&d, "hole", vec![]);
    assert_eq!(s.arm().map(|t| t.field), Some("face"));
    let at = |x: f64| json!({"kind": "face", "by": "nearest", "point": [x, 2.0, 20.0], "body": "body1"});
    r.pick(&mut now, at(4.0), None).unwrap();
    assert_eq!(r.arm.map(|t| t.field), Some("points"));
    assert_eq!(last(&now)["points"], json!([[4.0, 2.0, 20.0]]));
    r.pick(&mut now, at(9.0), None).unwrap();
    r.pick(&mut now, at(-6.5), None).unwrap();
    assert_eq!(last(&now)["points"], json!([[4.0, 2.0, 20.0], [9.0, 2.0, 20.0], [-6.5, 2.0, 20.0]]));
    assert_eq!(last(&now)["face"], at(4.0));
    assert_eq!(r.pick(&mut now, json!("body1"), None).unwrap_err(), "Click on a face");
}

#[test]
fn a_face_picked_into_a_datum_plane_brings_its_plane_and_spot() {
    let mut d = doc(
        json!({"features": [{"id": "f1", "type": "datumPlane", "plane": "XY", "offset": 10}, {"id": "f2", "type": "hole"}]}),
    );
    let tilted = Pick::Face { body: "body1".into(), face: 2, point: [4.5, -3.0, 8.0], normal: [1.0, 0.0, 0.0] };
    after_pick(&mut d, "f1", "face", &tilted);
    assert_eq!(
        d["features"][0]["plane"],
        json!({"origin": [4.5, -3.0, 8.0], "normal": [1.0, 0.0, 0.0], "xdir": [0.0, 1.0, 0.0]})
    );
    assert_eq!(d["features"][0]["at"], json!([4.5, -3.0, 8.0]));
    let before = d.clone();
    after_pick(&mut d, "f2", "face", &tilted);
    after_pick(&mut d, "f1", "upTo", &tilted);
    after_pick(&mut d, "f1", "face", &Pick::Body { body: "body1".into() });
    assert_eq!(d, before);
}

#[test]
fn a_click_near_a_hole_point_finds_the_nearest_within_reach() {
    let held = vec![json!([4.0, 2.0, 20.0]), json!([9.0, 2.0, 20.0]), json!("f1"), json!([5.0, 2.0])];
    assert_eq!(point_near(&held, [4.5, 2.5, 20.0], 1.0), Some(json!([4.0, 2.0, 20.0])));
    assert_eq!(point_near(&held, [7.0, 2.0, 20.0], 2.0), Some(json!([9.0, 2.0, 20.0])), "both reach, the nearer wins");
    assert_eq!(point_near(&held, [7.0, 2.0, 20.0], 2.5), Some(json!([9.0, 2.0, 20.0])));
    assert_eq!(point_near(&held, [6.5, 2.0, 20.0], 2.5), Some(json!([4.0, 2.0, 20.0])));
    assert_eq!(point_near(&held, [6.5, 2.0, 20.0], 2.49), None);
    assert_eq!(point_near(&[], [4.0, 2.0, 20.0], 5.0), None);
    let (mut r, mut now, _) = run_of(&doc(json!({})), "hole", vec![face([3.25, -8.0, 12.0])]);
    r.set_arm(&mut now, Some(Target { field: "points", kind: PickKind::Point, many: true }));
    r.pick(&mut now, json!({"point": [6.0, -8.0, 12.0]}), None).unwrap();
    let had = point_near(&entries(&now, &r.feature, "points"), [3.5, -8.0, 12.0], 1.7);
    r.pick(&mut now, json!({"point": [3.5, -8.0, 12.0]}), had).unwrap();
    assert_eq!(last(&now)["points"], json!([[6.0, -8.0, 12.0]]));
}

#[test]
fn a_waiting_datum_plane_takes_a_face_a_world_plane_or_a_datum_plane() {
    let d = doc(
        json!({"features": [{"id": "f1", "type": "box"}, {"id": "f2", "type": "datumPlane", "plane": "XZ", "offset": 4}]}),
    );
    let (mut r, mut now, s) = run_of(&d, "offset-plane", vec![]);
    let id = r.feature.clone();
    assert_eq!(s.arm(), Some(PLANE));
    assert!(takes_plane(&now, &id, "plane"));
    assert!(!takes_plane(&now, &id, "face"));
    assert!(!takes_plane(&now, "f1", "plane"));
    assert_eq!(r.missing(&now), Some("Pick the face first".into()));
    let tilted = Pick::Face { body: "body1".into(), face: 2, point: [4.5, -3.0, 8.0], normal: [1.0, 0.0, 0.0] };
    r.pick(&mut now, tilted.selector().unwrap(), None).unwrap();
    after_pick(&mut now, &id, "plane", &tilted);
    assert_eq!(
        last(&now),
        json!({"type": "datumPlane", "offset": 10.0, "name": "Offset plane",
            "plane": {"origin": [4.5, -3.0, 8.0], "normal": [1.0, 0.0, 0.0], "xdir": [0.0, 1.0, 0.0]},
            "face": tilted.selector().unwrap(), "at": [4.5, -3.0, 8.0]})
    );
    assert_eq!(r.missing(&now), None);
    r.set_arm(&mut now, Some(PLANE));
    r.pick(&mut now, json!({"plane": "f2"}), None).unwrap();
    assert_eq!(
        last(&now),
        json!({"type": "datumPlane", "offset": 10.0, "name": "Offset plane", "plane": "XY", "planeId": "f2"})
    );
    r.set_arm(&mut now, Some(PLANE));
    r.pick(&mut now, json!({"plane": "YZ"}), None).unwrap();
    assert_eq!(last(&now), json!({"type": "datumPlane", "offset": 10.0, "name": "Offset plane", "plane": "YZ"}));
    assert!(r.finish(&mut now, true).unwrap().is_some());
}

#[test]
fn a_body_picked_into_a_mirror_names_its_plane() {
    let mut d = doc(json!({"features": [{"id": "f1", "type": "box"}, {"id": "f2", "type": "mirror", "plane": "YZ"}]}));
    after_pick(&mut d, "f2", "bodies", &Pick::Body { body: "f1".into() });
    assert_eq!(last(&d)["plane"], json!({"name": "YZ"}));
    assert_eq!(then(&d, "f2", "plane"), Some("bodies"));
    assert_eq!(then(&d, "f2", "bodies"), None);
}

fn slanted_face(body: &str, point: [f32; 3]) -> Pick {
    Pick::Face { body: body.into(), face: 7, point, normal: [0.6, 0., 0.8] }
}

#[test]
fn t_arms_the_stop_face_only_on_a_press_pull_with_a_face_pushed_along_its_normal() {
    let pushed = json!({"type": "press-pull", "distance": 4.5, "face": {"kind": "face", "by": "nearest", "point": [3.2, -1.5, 7.0]}});
    assert_eq!(stop_pick(&pushed, "t", false), Some(UP_TO));
    assert_eq!(stop_pick(&pushed, "x", false), None);
    let mut many = pushed.clone();
    many["face"] = json!([pushed["face"], {"kind": "face", "by": "nearest", "point": [8.1, 2.5, 7.0]}]);
    assert_eq!(stop_pick(&many, "t", false), Some(UP_TO));
    let mut bare = pushed.clone();
    bare["face"] = json!([]);
    assert_eq!(stop_pick(&bare, "t", false), None);
    let mut axis = pushed.clone();
    axis["direction"] = json!("axis");
    assert_eq!(stop_pick(&axis, "t", false), None);
    let mut normal = pushed.clone();
    normal["direction"] = json!("normal");
    assert_eq!(stop_pick(&normal, "t", false), Some(UP_TO));
    let mut extrude = pushed.clone();
    extrude["type"] = json!("extrude");
    assert_eq!(stop_pick(&extrude, "t", false), None);
}

#[test]
fn t_arms_no_stop_face_on_a_round_face_being_resized() {
    let shaft = json!({"type": "press-pull", "distance": -0.75, "mode": "auto",
        "face": {"kind": "face", "by": "nearest", "point": [7.25, 3.5, 4.0], "body": "b3"}});
    assert_eq!(stop_pick(&shaft, "t", true), None);
    assert_eq!(stop_pick(&shaft, "t", false), Some(UP_TO));
}

#[test]
fn the_stop_face_refuses_the_pushed_face_and_takes_another_then_disarms() {
    let d = doc(json!({"features": [{"id": "b", "type": "box", "length": 10, "width": 10, "height": 10}]}));
    let pushed = slanted_face("body2", [3.25, -1.5, 7.0]);
    let (mut r, mut now, _) = run_of(&d, "presspull", vec![pushed.clone()]);
    r.set_arm(&mut now, Some(UP_TO));
    let again = r.pick(&mut now, pushed.selector().unwrap(), None);
    assert_eq!(again, Err(crate::i18n::t("tool.pressPull.stopSelf")));
    assert_eq!(r.arm, Some(UP_TO));
    let stop = slanted_face("body1", [5.5, 2.25, 19.75]);
    r.pick(&mut now, stop.selector().unwrap(), None).unwrap();
    assert_eq!(r.arm, None);
    assert_eq!(
        last(&now),
        json!({
            "type": "press-pull", "distance": 0, "mode": "auto", "body": "body2",
            "face": {"kind": "face", "by": "nearest", "point": [3.25, -1.5, 7.0], "body": "body2"},
            "upTo": {"kind": "face", "by": "nearest", "point": [5.5, 2.25, 19.75], "body": "body1"},
        })
    );
}

#[test]
fn a_stop_face_drops_the_taper_the_engine_would_ignore_and_other_picks_keep_it() {
    let d = doc(json!({"features": [{"id": "p", "type": "press-pull", "distance": 6, "taper": 4.5}]}));
    let stop = slanted_face("body1", [5.5, 2.25, 19.75]);
    let mut kept = d.clone();
    after_pick(&mut kept, "p", "face", &stop);
    assert_eq!(kept, d);
    let mut now = d.clone();
    after_pick(&mut now, "p", "upTo", &stop);
    assert_eq!(now["features"][0], json!({"id": "p", "type": "press-pull", "distance": 6}));
}

#[test]
fn a_new_join_extrude_cuts_while_its_depth_is_under_zero() {
    let before = doc(json!({"features": [{"id": "e1", "type": "extrude", "distance": 20, "operation": "new"}]}));
    let mut d = before.clone();
    d["features"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id": "e2", "type": "extrude", "distance": 0, "operation": "join"}));
    let rule = SignedOp::for_run(&before, &d, "e2").expect("a new join extrude follows its sign");
    let op = |d: &Doc| d["features"][1]["operation"].as_str().unwrap().to_owned();
    d["features"][1]["distance"] = json!(-4.5);
    rule.apply(&mut d);
    assert_eq!(op(&d), "cut");
    d["features"][1]["distance"] = json!(3);
    rule.apply(&mut d);
    assert_eq!(op(&d), "join");
    assert_eq!(d["features"][0]["operation"], "new");
}

#[test]
fn a_depth_bound_to_a_parameter_leaves_the_operation_alone() {
    let before = doc(json!({"features": []}));
    let mut d = doc(json!({"features": [{"id": "e1", "type": "extrude", "distance": 0, "operation": "join"}]}));
    let rule = SignedOp::for_run(&before, &d, "e1").expect("a new join extrude follows its sign");
    d["features"][0]["distance"] = json!("-depth");
    rule.apply(&mut d);
    assert_eq!(d["features"][0]["operation"], "join");
}

#[test]
fn an_edited_or_first_extrude_keeps_its_operation() {
    let first = doc(json!({"features": [{"id": "e1", "type": "extrude", "distance": 0, "operation": "new"}]}));
    assert_eq!(SignedOp::for_run(&doc(json!({"features": []})), &first, "e1"), None);
    let edited = doc(json!({"features": [{"id": "e1", "type": "extrude", "distance": 5, "operation": "join"}]}));
    assert_eq!(SignedOp::for_run(&edited, &edited, "e1"), None);
}

#[test]
fn emboss_takes_a_whole_sketch_or_the_selected_areas_and_follows_the_face_pick() {
    let d = doc(json!({"features": [{"id": "b1", "type": "box"}, rect_sketch("s1", "XZ", false)]}));
    let sketch = Pick::Sketch { feature: "s1".into() };
    let (_, whole) = started(tool("emboss").unwrap(), &d, &sel(vec![sketch])).unwrap();
    assert_eq!(whole.arm().map(|t| t.field), Some("face"));
    assert_eq!(
        feat(&whole),
        json!({"type": "emboss", "sketch": "s1", "operation": "join", "depth": 1,
        "scale": 1, "angle": 0, "flip": false})
    );

    let target = face([3.125, -2.25, 4.5]);
    let first = area("s1", [15.0, 0.0, 7.0]);
    let (_, picked) = started(tool("emboss").unwrap(), &d, &sel(vec![first.clone(), target.clone()])).unwrap();
    assert_eq!(picked.arm(), None);
    assert_eq!(
        feat(&picked),
        json!({"type": "emboss", "sketch": "s1", "operation": "join", "depth": 1,
        "scale": 1, "angle": 0, "flip": false, "regions": [[15.0, 0.0, 7.0]], "point": [3.125, -2.25, 4.5],
        "face": {"kind": "face", "by": "nearest", "body": "body2", "point": [3.125, -2.25, 4.5]}})
    );

    let (mut run, mut now, start) = run_of(&d, "emboss", vec![]);
    assert_eq!(start.arm(), Some(EMBOSS_PROFILE));
    run.pick(&mut now, crate::tools::entry(&first).unwrap(), None).unwrap();
    assert_eq!(run.arm.map(|a| a.field), Some("face"));
    run.pick(&mut now, crate::tools::entry(&target).unwrap(), None).unwrap();
    after_pick(&mut now, &run.feature, "face", &target);
    assert_eq!((run.arm, last(&now)), (None, feat(&picked)));
    assert_eq!(run.finish(&mut now, true).unwrap().unwrap().0, d);
    assert!(!crate::items::sketch_visible(&now, "s1"));
    assert_eq!(reopen(&last(&now)), Some(("tool.emboss", start.need, None)));
    assert!(crate::items::sketch_visible(&d, "s1"));
}

#[test]
fn emboss_needs_a_closed_area_and_refuses_an_open_sketch_before_the_face_pick() {
    let d = doc(json!({"features": [path_sketch("open")]}));
    for picks in [vec![], vec![Pick::Sketch { feature: "open".into() }]] {
        assert_eq!(started(tool("emboss").unwrap(), &d, &sel(picks)).unwrap_err(), t("tool.emboss.needProfile"));
    }
}

#[test]
fn emboss_repicking_another_body_replaces_both_old_anchor_overrides() {
    let mut d = doc(json!({"features": [
        rect_sketch("s1", "XY", false),
        {"id":"mark","type":"emboss","sketch":"s1","depth":"=depth","scale":0.5,"angle":30,
         "body":"body1","at":[0.5,0.5],"operation":"cut",
         "face":{"kind":"face","by":"nearest","body":"body1","point":[0,0,1]}}
    ]}));
    let (_, need, _) = reopen(&last(&d)).unwrap();
    let mut run = Run::new(d.clone(), "Emboss".into(), "Move".into(), "mark".into(), need);
    run.set_arm(&mut d, Some(Target { field: "face", kind: PickKind::Face, many: false }));
    let target = face([4.5, 6., 10.]);
    run.pick(&mut d, crate::tools::entry(&target).unwrap(), None).unwrap();
    after_pick(&mut d, "mark", "face", &target);
    let mark = last(&d);
    assert_eq!(mark["face"]["body"], "body2");
    assert_eq!(mark["point"], json!([4.5, 6.0, 10.0]));
    assert!(mark.get("body").is_none() && mark.get("at").is_none());
    assert_eq!(mark["depth"], "=depth");
    assert_eq!(mark["scale"], 0.5);
    assert_eq!(mark["angle"], 30);
    assert_eq!(mark["operation"], "cut");
}
