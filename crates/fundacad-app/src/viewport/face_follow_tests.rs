use std::time::{Duration, Instant};

use super::super::section_tool::tests::mounted;
use super::super::Viewport;
use super::*;
use gpui::{Context, Entity, TestAppContext, VisualTestContext};
use serde_json::json;

/// Two unit squares side by side in z = 0, face 0 the left one, or the right one when `swapped`.
fn plate(swapped: bool, etag: &str) -> Arc<Body> {
    let (a, b) = if swapped { (1.0, 0.0) } else { (0.0, 1.0) };
    let mut positions = vec![];
    for x in [a, b] {
        positions.extend_from_slice(&[x, 0.0, 0.0, x + 1.0, 0.0, 0.0, x + 1.0, 1.0, 0.0, x, 1.0, 0.0]);
    }
    let mut fields = Map::new();
    fields.insert("faceCount".into(), json!(2));
    Arc::new(Body {
        id: "body1".into(),
        etag: etag.into(),
        positions,
        indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
        face_ids: vec![0, 0, 1, 1],
        fields,
        ..Default::default()
    })
}

fn doc_with(materials: Value) -> Doc {
    let mut d = Doc::new();
    d.insert(FACE_KEY.into(), materials);
    d
}

#[test]
fn a_second_document_keeps_nothing_of_the_first_ones_track() {
    let built = [plate(false, "a")];
    let mut follower = Follower::default();
    follower.follow(&mut doc_with(json!({"body1#0": "red"})), &[], &built, None, false);
    let follow = FaceFollow { follower, opened: 1, ..Default::default() };
    let second = doc_with(json!({"body1#0": "blue"}));
    let worn = follow.worn(Some(&second), &built, 2);
    assert_eq!(worn.get("body1"), Some(&vec![(0, "blue".to_string())]));
    assert!(follow.worn(None, &built, 2).is_empty());
}

#[test]
fn the_drawn_faces_follow_the_track_of_this_document() {
    let mut doc = doc_with(json!({"body1#0": "red"}));
    let mut follower = Follower::default();
    follower.follow(&mut doc, &[], &[plate(false, "a")], None, false);
    let follow = FaceFollow { follower, opened: 3, builds: 2, ..Default::default() };
    let worn = follow.worn(Some(&doc), &[plate(true, "b")], 3);
    assert_eq!(worn.get("body1"), Some(&vec![(1, "red".to_string())]));
}

/// Runs `f`, waits until what it asked for is built and on screen and gives the document it left.
fn built(
    v: &Entity<Viewport>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&mut Viewport, &mut Context<Viewport>),
) -> Doc {
    cx.update(|_, cx| v.update(cx, f));
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        cx.run_until_parked();
        let doc = cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                v.drain(cx);
                let sent = v.session.as_ref().unwrap().sent;
                (v.build_seen.built >= Some(sent)).then(|| v.doc().unwrap().clone())
            })
        });
        if let Some(doc) = doc {
            return doc;
        }
        assert!(Instant::now() < end, "the engine did not answer");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn add(feature: Value) -> impl FnOnce(&mut Viewport, &mut Context<Viewport>) {
    move |v, cx| {
        let put = move |d: &mut Doc| {
            d["features"].as_array_mut().unwrap().push(feature.clone());
            Ok(())
        };
        v.edit(put, cx).unwrap();
    }
}

/// The face materials as body, material and the height of the face.
fn caps(doc: &Doc) -> Vec<(String, String, f64)> {
    let materials = doc.get(FACE_KEY).and_then(Value::as_object).cloned().unwrap_or_default();
    let cap = |(k, m): (&String, &Value)| {
        let z = doc[PRINTS_KEY][k]["centroid"][2].as_f64().unwrap();
        (k.split('#').next().unwrap().to_owned(), m.as_str().unwrap().to_owned(), z)
    };
    let mut out: Vec<_> = materials.iter().map(cap).collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

/// A document whose `features` were built once, its body in steel and the face at the height `top` in glass.
fn dressed(v: &Entity<Viewport>, cx: &mut VisualTestContext, features: Value, top: f32) -> Doc {
    let doc = json!({"parameters": {}, "features": features}).as_object().unwrap().clone();
    built(v, cx, |v, cx| v.open_doc(doc, cx).unwrap());
    built(v, cx, |v, cx| {
        let b = &v.built[0];
        let high = |t: &usize| (0..3).all(|j| (b.positions[3 * b.indices[3 * t + j] as usize + 2] - top).abs() < 1e-4);
        let face = b.face_ids[(0..b.face_ids.len()).find(high).unwrap()];
        let id = b.id.clone();
        let put = move |d: &mut Doc| {
            d.insert(ASSIGN_KEY.into(), json!({&id: "m-steel"}));
            d.insert(FACE_KEY.into(), json!({format!("{id}#{face}"): "m-glass"}));
            Ok(())
        };
        v.edit(put, cx).unwrap();
        v.follow_edited_faces();
    })
}

fn told(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| crate::overlay::toasts(cx).len())
}

fn no_engine(app: &mut TestAppContext) -> bool {
    app.executor().allow_parking();
    let none = fundacad_client::WorkerCommand::locate().is_err();
    if none {
        eprintln!("skipped: no fundacad-engine");
    }
    none
}

fn glass(body: &str, z: f64) -> (String, String, f64) {
    (body.into(), "m-glass".into(), z)
}

#[gpui::test]
fn a_split_leaves_both_halves_dressed_after_undo_redo_and_reopening(app: &mut TestAppContext) {
    if no_engine(app) {
        return;
    }
    let (v, cx) = mounted(app);
    let block = json!([{"id": "b", "type": "box", "length": 30, "width": 20, "height": 10}]);
    let whole = dressed(&v, cx, block, 5.0);
    assert_eq!(caps(&whole), [glass("body1", 5.0)]);
    let halves = built(&v, cx, add(json!({"id": "s", "type": "split", "plane": "YZ", "offset": 4.0, "keep": "both"})));
    assert_eq!(halves[ASSIGN_KEY], json!({"body1": "m-steel", "body2": "m-steel"}));
    assert_eq!(caps(&halves), [glass("body1", 5.0), glass("body2", 5.0)]);

    let undone = built(&v, cx, |v, cx| v.undo(cx));
    assert_eq!([&undone[ASSIGN_KEY], &undone[FACE_KEY]], [&whole[ASSIGN_KEY], &whole[FACE_KEY]]);
    let redone = built(&v, cx, |v, cx| v.redo(cx));
    let again = built(&v, cx, |v, cx| v.open_doc(halves.clone(), cx).unwrap());
    for key in [ASSIGN_KEY, FACE_KEY] {
        assert_eq!([&redone[key], &again[key]], [&halves[key]; 2], "{key}");
    }
    assert_eq!(told(cx), 0);
}

#[gpui::test]
fn undoing_split_suppression_keeps_the_plain_half_bare(app: &mut TestAppContext) {
    if no_engine(app) {
        return;
    }
    let (v, cx) = mounted(app);
    let split = json!([
        {"id": "b", "type": "box", "length": 30, "width": 20, "height": 10},
        {"id": "s", "type": "split", "plane": "YZ", "offset": 4.0, "keep": "both"},
    ]);
    let halves = dressed(&v, cx, split, 5.0);
    assert_eq!(halves[ASSIGN_KEY], json!({"body1": "m-steel"}));
    assert_eq!(caps(&halves), [glass("body1", 5.0)]);
    built(&v, cx, |v, cx| {
        v.edit(|d| crate::timeline::ops::set_suppressed(d, &["s".into()], true), cx).unwrap();
    });
    assert_eq!(cx.update(|_, cx| v.read(cx).built.len()), 1);
    let undone = built(&v, cx, |v, cx| v.undo(cx));
    assert_eq!(cx.update(|_, cx| v.read(cx).built.len()), 2);
    assert_eq!([&undone[ASSIGN_KEY], &undone[FACE_KEY]], [&halves[ASSIGN_KEY], &halves[FACE_KEY]]);
}

/// Cuts a boss with a glass cap off with `sketch` and takes it back.
fn cut_off(app: &mut TestAppContext, sketch: &str) {
    if no_engine(app) {
        return;
    }
    let (v, cx) = mounted(app);
    let features = json!([
        {"id": "b", "type": "box", "length": 30, "width": 20, "height": 10},
        {"id": "sk", "type": "sketch", "plane": "XY",
         "entities": [{"type": "circle", "id": "c", "x": 4, "y": -2, "radius": 5}]},
        {"id": "boss", "type": "extrude", "sketch": "sk", "distance": 15, "operation": "join"},
        {"id": "wide", "type": "sketch", "plane": "XY",
         "entities": [{"type": "circle", "id": "c", "x": 4, "y": -2, "radius": 7}]},
    ]);
    let whole = dressed(&v, cx, features, 15.0);
    let cap = caps(&whole);
    assert_eq!((cap.len(), cap[0].2), (1, 15.0));
    let cut = json!({"id": "pit", "type": "extrude", "sketch": sketch, "distance": 20, "operation": "cut"});
    built(&v, cx, add(cut));
    assert_eq!(told(cx), 1, "the loss is told");
    let worn = cx.update(|_, cx| {
        let v = v.read(cx);
        v.faces.worn(v.doc(), &v.built, v.win.opened)
    });
    assert!(worn.values().all(Vec::is_empty), "{worn:?}");
    let undone = built(&v, cx, |v, cx| v.undo(cx));
    assert_eq!(caps(&undone), cap);
    assert_eq!(undone[FACE_KEY], whole[FACE_KEY]);
}

#[gpui::test]
fn cutting_off_a_boss_says_its_glass_is_lost_and_undo_brings_it_back(app: &mut TestAppContext) {
    cut_off(app, "sk");
}

#[gpui::test]
fn a_cut_wider_than_the_boss_loses_its_glass_too(app: &mut TestAppContext) {
    cut_off(app, "wide");
}
