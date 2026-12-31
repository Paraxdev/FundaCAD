use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use crate::shell::test_app::{open, wait};
use crate::viewport::Viewport;

fn boxes(ids: &[&str]) -> Value {
    ids.iter()
        .enumerate()
        .map(|(i, id)| json!({"id": id, "type": "box", "length": 11.0 + i as f64, "width": 7.0, "height": 3.5}))
        .collect()
}

fn built(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    wait("the model", cx, |cx| v.read(cx).shows_model() && !v.read(cx).building());
}

fn shown(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Vec<String> {
    let mut ids: Vec<String> = cx.update(|_, cx| v.read(cx).bodies().iter().map(|b| b.id.clone()).collect());
    ids.sort();
    ids
}

fn delete(v: &Entity<Viewport>, id: &str, cx: &mut VisualTestContext) {
    let gone = vec![id.to_string()];
    cx.update(|_, cx| v.update(cx, |v, cx| v.edit(move |d| crate::timeline::ops::delete(d, &gone), cx)).unwrap());
    built(v, cx);
}

#[gpui::test]
fn bodies_keep_their_ids_through_a_deleted_step_an_undo_and_a_save(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), boxes(&["f1", "f2", "f3"]));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    built(&v, cx);
    cx.update(|window, cx| files.update(cx, |f, cx| f.mark_saved(None, window, cx)));
    let table = |v: &Entity<Viewport>, cx: &mut VisualTestContext| {
        cx.update(|_, cx| v.read(cx).doc_for_save().unwrap()["bodyIds"].clone())
    };
    assert_eq!(table(&v, cx), json!({"f1:0": "body1", "f2:0": "body2", "f3:0": "body3"}));
    let (dirty, undo) = cx.update(|_, cx| (files.read(cx).dirty(), v.read(cx).can_undo()));
    assert!(!dirty && !undo, "what a build recorded is no edit");

    delete(&v, "f1", cx);
    assert_eq!(shown(&v, cx), ["body2", "body3"]);
    let set = |v: &mut Viewport, cx: &mut gpui::Context<Viewport>| {
        v.edit(
            |d| {
                d["features"][0]["length"] = json!(23.0);
                Ok(())
            },
            cx,
        )
    };
    cx.update(|_, cx| v.update(cx, set).unwrap());
    built(&v, cx);
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    built(&v, cx);
    assert_eq!(shown(&v, cx), ["body2", "body3"]);

    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-body-ids", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("three.funda");
    let saved = cx.update(|_, cx| v.read(cx).doc_for_save().unwrap().into_owned());
    super::write(&path, &saved, None).unwrap();
    cx.update(|window, cx| files.update(cx, |f, cx| f.open_now(&path, window, cx)));
    built(&v, cx);
    assert_eq!(shown(&v, cx), ["body2", "body3"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[gpui::test]
fn a_tool_that_is_opened_and_closed_on_a_fresh_document_leaves_no_step(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), boxes(&["f1"]));
    doc["features"][0]["type"] = json!("extrude");
    doc["features"][0]["sketch"] = json!("s1");
    doc["features"][0]["distance"] = json!(4.5);
    let circle = json!([{"id": "c1", "type": "circle", "x": 0.0, "y": 0.0, "radius": 6.0}]);
    doc["features"]
        .as_array_mut()
        .unwrap()
        .insert(0, json!({"id": "s1", "type": "sketch", "plane": "XY", "entities": circle}));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    assert!(cx.update(|_, cx| v.update(cx, |v, cx| v.open_tool_step("f1", cx))));
    built(&v, cx);
    wait("the table", cx, |cx| v.read(cx).doc().unwrap()["bodyIds"] != json!({}));
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(true, cx)));
    assert!(!cx.update(|_, cx| v.read(cx).can_undo()));
    assert_eq!(cx.update(|_, cx| v.read(cx).doc().unwrap()["bodyIds"].clone()), json!({"f1:0": "body1"}));
}
