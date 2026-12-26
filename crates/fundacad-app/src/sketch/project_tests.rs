use serde_json::{json, Value};

use super::*;
use crate::sketch::{add_sketch, Editor};

fn editor() -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    let id = add_sketch(&mut d, json!("XY")).unwrap();
    Editor::open(&d, &id).unwrap()
}

fn fp(x: f64) -> Value {
    json!({"mid": [x, 0, 0], "dir": [1, 0, 0], "length": 10})
}

fn line(x: f64) -> Value {
    json!({"kind": "line", "x1": x, "y1": 0, "x2": x + 10.0, "y2": 0})
}

#[test]
fn an_edge_and_a_face_take_fc1s_nearest_sources() {
    let e = Target::Edge { body: "b1".into(), point: [1.0, 2.0, 3.0] }.source();
    assert_eq!(e["kind"], "edge");
    assert_eq!(e["sel"], json!({"kind": "edge", "by": "nearest", "point": [1.0, 2.0, 3.0]}));
    let f = Target::Face { body: "b1".into(), point: [0.0, 0.0, 5.0] }.source();
    assert_eq!(f["kind"], "faceBoundary");
    assert_eq!(f["sel"]["kind"], "face");
}

#[test]
fn fingerprints_match_through_float_noise_and_a_flipped_tangent() {
    let a = fp(0.0);
    let b = json!({"mid": [0.0004, 0, 0], "dir": [-1, 0, 0], "length": 10.0002});
    assert!(fp_close(&a, &b));
    assert!(!fp_close(&a, &fp(0.01)));
    assert!(!fp_close(&a, &json!({"mid": [0, 0, 0], "dir": [0, 1, 0]})));
}

#[test]
fn a_face_lands_as_grouped_siblings_each_matched_by_its_fingerprint() {
    let mut e = editor();
    let src = Target::Face { body: "b1".into(), point: [0.0, 0.0, 5.0] }.source();
    let curves = vec![json!({"fp": fp(0.0), "curve": line(0.0)}), json!({"fp": fp(20.0), "curve": line(20.0)})];
    assert!(e.add_projected(&src, &curves).is_some());
    let ps: Vec<&Value> = e.entities.iter().filter(|x| x["type"] == "projected").collect();
    assert_eq!(ps.len(), 2);
    assert_eq!(ps[0]["source"]["kind"], "faceBoundary");
    assert_eq!(ps[0]["source"]["sel"]["by"], "match");
    assert_eq!(ps[0]["source"]["group"], ps[0]["id"]);
    assert_eq!(ps[1]["source"]["group"], ps[0]["id"]);
    assert_eq!(e.solved.entities.len(), 2);
}

#[test]
fn an_edge_already_projected_is_skipped_with_fc1s_notice() {
    let mut e = editor();
    let src = Target::Edge { body: "b1".into(), point: [5.0, 0.0, 0.0] }.source();
    e.add_projected(&src, &[json!({"fp": fp(0.0), "curve": line(0.0)})]);
    assert!(e.add_projected(&src, &[json!({"fp": fp(0.0), "curve": line(0.0)})]).is_none());
    assert_eq!(e.notice.as_deref(), Some("That edge is already projected into this sketch"));
    assert_eq!(e.entities.len(), 1);
    assert!(e.entities[0]["source"].get("group").is_none());
}

#[test]
fn a_refresh_patches_the_curve_and_marks_a_lost_source_stale() {
    let mut es = vec![
        json!({"type": "projected", "id": "p1", "source": {}, "curve": line(0.0)}),
        json!({"type": "projected", "id": "p2", "source": {}, "curve": line(5.0), "stale": true}),
    ];
    let updates = vec![
        json!({"sketch": "s1", "entity": "p1", "stale": true}),
        json!({"sketch": "s1", "entity": "p2", "curve": line(7.0), "stale": false}),
        json!({"sketch": "s2", "entity": "p1", "curve": line(9.0), "stale": false}),
    ];
    assert!(apply_updates(&mut es, "s1", &updates));
    assert_eq!(es[0]["stale"], true);
    assert_eq!(es[0]["curve"], line(0.0));
    assert_eq!(es[1]["curve"], line(7.0));
    assert!(es[1].get("stale").is_none());
    assert_eq!(went_stale(&updates), vec!["s1".to_string()]);
}

#[test]
fn the_projection_reads_only_the_features_before_the_sketch() {
    let d = json!({"features": [{"id": "a"}, {"id": "s1"}, {"id": "b"}], "rollback": "b"});
    let p = prefix_doc(d.as_object().unwrap(), "s1");
    assert_eq!(p["features"], json!([{"id": "a"}]));
    assert!(p.get("rollback").is_none());
}

#[test]
fn a_silhouette_and_a_sketch_curve_take_fc1s_sources_and_refuse_a_repeat() {
    let mut e = editor();
    let body = Target::Silhouette { body: "b1".into() };
    let curve = Target::SketchCurve { sketch: "sketch1".into(), entity: "line1".into() };
    assert_eq!(body.source(), json!({"kind": "silhouette", "body": "b1"}));
    assert_eq!(curve.source(), json!({"kind": "sketchCurve", "sketch": "sketch1", "entity": "line1"}));
    assert_eq!(e.projected_already(&body), None);
    e.add_projected(&body.source(), &[json!({"curve": {"type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 0}})]);
    e.add_projected(&curve.source(), &[json!({"curve": {"type": "line", "x1": 0, "y1": 1, "x2": 1, "y2": 1}})]);
    assert_eq!(e.projected_already(&body), Some("sketch.project.silhouetteDup"));
    assert_eq!(e.projected_already(&curve), Some("sketch.project.curveDup"));
    assert_eq!(e.projected_already(&Target::Silhouette { body: "b2".into() }), None);
}

#[test]
fn the_shown_sketches_open_once_per_document() {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    let a = add_sketch(&mut d, json!("XY")).unwrap();
    let b = add_sketch(&mut d, json!("XZ")).unwrap();
    let seen: serde_json::Map<String, Value> =
        [(a.clone(), json!(true)), (b.clone(), json!(true))].into_iter().collect();
    d.insert("sketchVisibility".into(), Value::Object(seen));
    let mut shown = Shown::default();
    let first = shown.editors(&d, &b).as_ptr();
    assert_eq!(shown.editors(&d, &b).len(), 1);
    assert_eq!(shown.editors(&d, &b).as_ptr(), first);
    assert_eq!(shown.editors(&d, &a)[0].feature, b);
    d.insert("suppressed".into(), json!([b.clone()]));
    assert!(shown.editors(&d, &a).is_empty());
}

#[test]
fn a_hovered_sketch_curve_draws_whole_and_closed() {
    let mut e = editor();
    e.entities.push(json!({"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 20, "y2": 0}));
    e.entities.push(json!({"id": "r1", "type": "rectangle", "x": 50, "y": 0, "width": 10, "height": 4, "angle": 0}));
    e.entities.push(json!({"type": "polygon", "id": "p", "x": 0, "y": 50, "radius": 10, "sides": 6, "angle": 0}));
    e.resolve(true);
    assert_eq!(e.shape_lines("l1"), vec![vec![glam::DVec2::ZERO, glam::DVec2::new(20., 0.)]]);
    let rect = e.shape_lines("r1");
    assert_eq!(rect[0].len(), 5);
    assert_eq!(rect[0].first(), rect[0].last());
    assert_eq!(e.shape_lines("p")[0].len(), 7);
    assert!(e.shape_lines("gone").is_empty());
}

#[test]
fn every_curve_project_can_take_previews_on_hover() {
    let mut e = editor();
    let pts = json!([{"x": 3, "y": -4}, {"x": 11, "y": 6}, {"x": 24, "y": 1.5}]);
    e.entities.push(json!({"id": "s1", "type": "spline", "points": pts}));
    e.entities.push(json!({"id": "b1", "type": "bspline", "poles": pts}));
    let curves = [
        ("p1", json!({"kind": "line", "x1": 2, "y1": 40, "x2": 17, "y2": 47})),
        ("p2", json!({"kind": "circle", "x": -30, "y": 12, "r": 5})),
        ("p3", json!({"kind": "poly", "pts": [[-8, -9], [-3, -14], [4, -21]]})),
    ];
    let source = Target::Silhouette { body: "b1".into() }.source();
    for (id, curve) in &curves {
        e.entities.push(json!({"id": id, "type": "projected", "curve": curve, "source": source}));
    }
    e.resolve(true);
    for x in &e.solved.entities {
        let want = crate::sketch::curves::pick_path(x).unwrap();
        let lines = e.shape_lines(x.id());
        assert_eq!((lines.len(), want.len() > 1), (1, true), "{x:?}");
        let near = |p: &glam::DVec2| lines[0].iter().any(|q| p.distance(*q) < 0.6);
        assert!(want.iter().all(near), "{x:?}: {lines:?}");
    }
    assert_eq!(e.solved.entities.len(), 5);
}
