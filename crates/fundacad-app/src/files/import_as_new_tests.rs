use std::path::PathBuf;

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::Files;
use crate::overlay;
use crate::shell::test_app::{open, open_shell_on, wait};
use crate::viewport::Viewport;

const STL: &str = "solid t
facet normal 0 0 0
outer loop
vertex 1 2 3
vertex 1 12 5
vertex 11 2 3
endloop
endfacet
facet normal 0 0 0
outer loop
vertex 1 2 3
vertex 11 2 3
vertex 2 3 14
endloop
endfacet
facet normal 0 0 0
outer loop
vertex 11 2 3
vertex 1 12 5
vertex 2 3 14
endloop
endfacet
facet normal 0 0 0
outer loop
vertex 1 12 5
vertex 1 2 3
vertex 2 3 14
endloop
endfacet
endsolid t
";

fn file(test: &str, name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

/// One slanted triangle, the view alone reads only binary ones.
fn binary_stl() -> Vec<u8> {
    let mut out = vec![0; 80];
    out.extend(1u32.to_le_bytes());
    let numbers = [0f32, 0., 0., 1., 2., 3., 11., 2., 3., 1., 12., 5.];
    numbers.iter().for_each(|n| out.extend(n.to_le_bytes()));
    out.extend([0, 0]);
    out
}

fn unsaved_work(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.edit(
                |d| {
                    d.insert("parameters".into(), json!({"keepMe": 12.5}));
                    Ok(())
                },
                cx,
            )
        })
        .unwrap();
    });
    cx.run_until_parked();
}

fn import(path: PathBuf, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.spawn(cx, async move |cx| super::import_as_new(path, cx)).detach();
    });
}

fn press(key: &str, cx: &mut VisualTestContext) {
    wait("the unit question", cx, |cx| overlay::asking(cx).is_some());
    cx.update(|window, cx| overlay::press(window, cx, key));
    cx.run_until_parked();
}

/// The parameters, the feature types, the file and whether there are unsaved changes.
fn shown(
    files: &Entity<Files>,
    v: &Entity<Viewport>,
    cx: &mut VisualTestContext,
) -> (Value, Vec<Value>, Option<PathBuf>, bool) {
    cx.update(|_, cx| {
        let (f, d) = (files.read(cx), v.read(cx).doc().unwrap());
        let types = d["features"].as_array().unwrap().iter().map(|f| f["type"].clone()).collect();
        (d["parameters"].clone(), types, f.path().map(PathBuf::from), f.dirty())
    })
}

#[gpui::test]
fn cancelling_the_unit_question_keeps_the_open_document(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    unsaved_work(&v, cx);
    import(file("cancel", "Model.GLB", "junk"), cx);
    press("escape", cx);
    assert_eq!(shown(&files, &v, cx), (json!({"keepMe": 12.5}), vec![], None, true));
    assert!(cx.update(|_, cx| v.read(cx).can_undo()));
}

#[gpui::test]
fn a_file_that_cannot_be_read_keeps_the_open_document(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    unsaved_work(&v, cx);
    import(file("broken", "Broken.STEP", "not a step"), cx);
    wait("the refusal", cx, |cx| overlay::notice(cx).is_some() || !overlay::toasts(cx).is_empty());
    assert_eq!(shown(&files, &v, cx), (json!({"keepMe": 12.5}), vec![], None, true));
}

#[gpui::test]
fn a_file_that_reads_becomes_the_document_with_its_geometry(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    unsaved_work(&v, cx);
    let turn = |v: &Viewport| (v.camera().yaw, v.camera().pitch);
    let home = cx.update(|_, cx| turn(v.read(cx)));
    cx.update(|_, cx| v.update(cx, |v, cx| v.look_along(glam::Vec3::new(-2.0, 1.0, -3.0), cx)));
    import(file("reads", "Part.STL", STL), cx);
    wait("the import", cx, |cx| !v.read(cx).doc().unwrap()["features"].as_array().unwrap().is_empty());
    assert_eq!(shown(&files, &v, cx), (json!({}), vec![json!("import")], None, true));
    cx.update(|_, cx| {
        let v = v.read(cx);
        let geom = v.doc().unwrap()["features"][0]["geom"].as_str().unwrap().to_string();
        assert!(v.blob_dir().unwrap().join(format!("{geom}.bbrep")).is_file());
    });
    wait("the body", cx, |cx| v.read(cx).body_count() == 1);
    assert_eq!(cx.update(|_, cx| turn(v.read(cx))), home, "a new document starts at the home view");
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    cx.run_until_parked();
    assert_eq!(
        shown(&files, &v, cx),
        (json!({}), vec![], None, false),
        "one undo step, the old document is not under it"
    );
}

#[gpui::test]
fn work_done_while_the_file_is_read_is_asked_about_before_it_goes(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    import(file("edited", "Part.STL", STL), cx);
    cx.run_until_parked();
    unsaved_work(&v, cx);
    wait("the question", cx, |cx| overlay::asking(cx).is_some());
    assert_eq!(shown(&files, &v, cx), (json!({"keepMe": 12.5}), vec![], None, true));
    press("escape", cx);
    wait("the word on it", cx, |cx| !overlay::toasts(cx).is_empty());
    assert_eq!(shown(&files, &v, cx), (json!({"keepMe": 12.5}), vec![], None, true));
}

#[gpui::test]
fn an_import_with_only_a_mesh_on_screen_keeps_it_until_the_file_is_read(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    let mesh = file("looked-at", "Look.stl", "");
    std::fs::write(&mesh, binary_stl()).unwrap();
    assert!(cx.update(|window, cx| files.update(cx, |f, cx| f.open_now(&mesh, window, cx))));
    import(file("looked-at", "Model.GLB", "junk"), cx);
    press("escape", cx);
    cx.update(|_, cx| {
        assert!(v.read(cx).doc().is_none());
        assert_eq!(files.read(cx).path(), Some(mesh.as_path()));
    });
    import(file("looked-at", "Part.STL", STL), cx);
    wait("the import", cx, |cx| v.read(cx).doc().is_some_and(|d| !d["features"].as_array().unwrap().is_empty()));
    assert_eq!(shown(&files, &v, cx), (json!({}), vec![json!("import")], None, true));
}

#[gpui::test]
fn a_mesh_or_cad_file_on_the_command_line_is_imported(app: &mut TestAppContext) {
    let path = file("start", "Part.STEP", "not a step");
    let Some((files, v, cx)) = open(app, Some(path)) else { return };
    wait("the refusal", cx, |cx| overlay::notice(cx).is_some() || !overlay::toasts(cx).is_empty());
    let said = cx.update(|_, cx| overlay::notice(cx).map(|n| n.0).or_else(|| overlay::toasts(cx).first().cloned()));
    assert!(said.as_ref().is_some_and(|s| s.starts_with("Couldn't import Part.STEP")), "{said:?}");
    assert_eq!(shown(&files, &v, cx), (json!({}), vec![], None, false));
}

#[gpui::test]
fn several_files_on_the_command_line_open_the_document_and_import_the_rest(app: &mut TestAppContext) {
    let mesh = file("start-many", "Lid.STL", STL);
    let doc = json!({ "version": 10, "parameters": { "w": 17.5 }, "features": [] }).to_string();
    let doc = file("start-many", "Plate.funda", &doc);
    let Some((files, v, _, cx)) = open_shell_on(app, vec![mesh, doc.clone()]) else { return };
    wait("the import", cx, |cx| v.read(cx).doc().is_some_and(|d| !d["features"].as_array().unwrap().is_empty()));
    let (parameters, features, _, _) = shown(&files, &v, cx);
    assert_eq!((parameters, features), (json!({ "w": 17.5 }), vec![json!("import")]));
    cx.update(|_, cx| assert_eq!(files.read(cx).path(), Some(doc.as_path())));
}

#[test]
fn a_launch_reads_every_file_it_was_given_and_no_switch() {
    let args = ["fc2", "--safe-mode", "D:/a.funda", "D:/b c.step"].map(std::ffi::OsString::from).to_vec();
    assert_eq!(super::startup_paths(args), [PathBuf::from("D:/a.funda"), PathBuf::from("D:/b c.step")]);
}
