//! Real files dropped on the whole app's window, through the platform's own drop events.

use std::path::{Path, PathBuf};

use gpui::{
    point, px, Entity, ExternalPaths, FileDropEvent, Modifiers, MouseButton, TestAppContext, VisualTestContext,
};
use serde_json::{json, Value};

use crate::overlay;
use crate::shell::test_app::{open, open_shell, wait};
use crate::viewport::Viewport;

type View = Entity<Viewport>;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures").join(name)
}

fn temp(test: &str, name: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-drop-test-{}-{test}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

/// A slanted tetrahedron off the origin.
fn stl() -> Vec<u8> {
    let p = [[1f32, 2., 3.], [1., 12., 5.], [11., 2., 3.], [2., 3., 14.]];
    let mut out = vec![0; 80];
    out.extend(4u32.to_le_bytes());
    for [a, b, c] in [[0, 1, 2], [0, 2, 3], [2, 1, 3], [1, 0, 3]] {
        let numbers = [0f32; 3].into_iter().chain(p[a]).chain(p[b]).chain(p[c]);
        numbers.for_each(|n| out.extend(n.to_le_bytes()));
        out.extend([0, 0]);
    }
    out
}

fn hdr() -> Vec<u8> {
    let mut out = b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y 8 +X 16\n".to_vec();
    (0..16 * 8u8).for_each(|i| out.extend([128, 64 + i / 4, 32, 129]));
    out
}

fn plate(test: &str, name: &str) -> PathBuf {
    let doc = json!({"version": 10, "parameters": {"w": 17.5}, "features": [
        {"id": "f1", "type": "box", "name": "Plate", "length": 17.5, "width": 9, "height": 4},
    ]});
    temp(test, name, doc.to_string().as_bytes())
}

fn enter(paths: &[PathBuf], cx: &mut VisualTestContext) {
    let position = point(px(311.), px(207.));
    let paths = ExternalPaths(paths.iter().cloned().collect());
    cx.simulate_event(FileDropEvent::Entered { position, paths });
    cx.simulate_event(FileDropEvent::Pending { position });
    cx.run_until_parked();
}

fn drop_files(paths: &[PathBuf], cx: &mut VisualTestContext) {
    enter(paths, cx);
    cx.simulate_event(FileDropEvent::Submit { position: point(px(311.), px(207.)) });
    cx.run_until_parked();
}

fn names(v: &View, cx: &mut VisualTestContext) -> Vec<(String, String)> {
    let doc = cx.update(|_, cx| v.read(cx).doc().cloned()).unwrap();
    let text = |f: &Value, k: &str| f[k].as_str().unwrap_or_default().to_string();
    doc["features"].as_array().unwrap().iter().map(|f| (text(f, "type"), text(f, "name"))).collect()
}

fn steps(kind: &str, names: &[&str]) -> Vec<(String, String)> {
    names.iter().map(|n| (kind.to_string(), n.to_string())).collect()
}

fn undo(v: &View, cx: &mut VisualTestContext) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    cx.run_until_parked();
}

fn steps_reach(n: usize, v: &View, cx: &mut VisualTestContext) {
    wait("the imports", cx, |cx| {
        let count = v.read(cx).doc().map_or(0, |d| d["features"].as_array().unwrap().len());
        let failed = overlay::notice(cx).map(|n| n.0);
        assert!(failed.is_none(), "{failed:?}");
        count == n && !v.read(cx).busy()
    });
}

fn unsaved_work(v: &View, cx: &mut VisualTestContext) {
    let add = |d: &mut fundacad_client::Doc| {
        d.insert("parameters".into(), json!({"keepMe": 12.5}));
        Ok(())
    };
    cx.update(|_, cx| v.update(cx, |v, cx| v.edit(add, cx))).unwrap();
    cx.run_until_parked();
}

fn answer(keys: &[&str], cx: &mut VisualTestContext) {
    assert!(cx.update(|_, cx| overlay::asking(cx)).is_some());
    cx.update(|window, cx| keys.iter().for_each(|k| overlay::press(window, cx, k)));
    cx.run_until_parked();
}

const LAYERS: [&str; 9] = ["Plate", "Cam", "Mirror", "Curves", "Spline", "Knots", "Double", "Open", "Half"];

#[gpui::test]
fn files_import_in_drop_order_one_undo_step_each(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let mesh = temp("order", "tri v2.stl", &stl());
    drop_files(&[fixture("asm_flat.step"), fixture("dxf_shapes.dxf"), mesh.clone()], cx);
    steps_reach(11, &v, cx);
    let step = steps("import", &["asm_flat"]);
    let drawn = [step.clone(), steps("sketch", &LAYERS)].concat();
    let all = [drawn.clone(), steps("import", &["tri v2"])].concat();
    assert_eq!(names(&v, cx), all);
    let source = cx.update(|_, cx| v.read(cx).doc().unwrap()["features"][10]["source"].clone());
    assert_eq!(source, json!(mesh.to_string_lossy()));
    for left in [drawn, step, vec![]] {
        undo(&v, cx);
        assert_eq!(names(&v, cx), left);
    }
}

#[gpui::test]
fn a_dropped_drawing_becomes_its_named_sketches_in_one_undo_step(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let drawings: [(&str, &[&str]); 3] = [
        ("dxf_shapes.dxf", &LAYERS),
        ("svg_icon.svg", &["Base", "Marks", "Marks strokes"]),
        ("svg_overlap.svg", &["svg_overlap"]),
    ];
    for (file, sketches) in drawings {
        drop_files(&[fixture(file)], cx);
        steps_reach(sketches.len(), &v, cx);
        assert_eq!(names(&v, cx), steps("sketch", sketches));
        wait("the end of the import", cx, |cx| !overlay::toasts(cx).is_empty());
        undo(&v, cx);
        assert_eq!(names(&v, cx), []);
    }
}

#[gpui::test]
fn the_first_document_opens_and_the_rest_lands_in_it(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    let (one, two) = (plate("mixed", "one.funda"), plate("mixed", "two.funda"));
    let mesh = temp("mixed", "tri.stl", &stl());
    let sky = temp("mixed", "dusk.hdr", &hdr());
    let notes = temp("mixed", "notes.txt", b"hello");
    drop_files(&[mesh, one.clone(), sky, two, notes], cx);
    steps_reach(2, &v, cx);
    assert_eq!(names(&v, cx), [steps("box", &["Plate"]), steps("import", &["tri"])].concat());
    wait("the light", cx, |cx| v.read(cx).doc_env().is_some());
    let (path, env) = cx.update(|_, cx| (files.read(cx).path().map(PathBuf::from), v.read(cx).doc_env().unwrap().name));
    assert_eq!((path, env), (Some(one), "dusk.hdr".to_string()));
    let left_out = "Not imported, FundaCAD cannot read notes.txt. Only one document opens at a time, so two.funda \
                    stayed closed.";
    let said = cx.update(|_, cx| overlay::toasts(cx));
    assert_eq!(said.iter().filter(|m| m.as_ref() == left_out).count(), 1, "{said:?}");
}

#[gpui::test]
fn a_dropped_panorama_lights_the_document_in_one_undo_step(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    drop_files(&[temp("sky", "noon.hdr", &hdr()), temp("sky", "dusk.hdr", &hdr())], cx);
    wait("the light", cx, |cx| v.read(cx).doc_env().is_some());
    let env = cx.update(|_, cx| v.read(cx).doc_env().unwrap());
    assert_eq!((env.name.as_str(), env.turn, env.exposure), ("dusk.hdr", 0., 0.));
    assert_eq!(names(&v, cx), []);
    undo(&v, cx);
    assert_eq!(cx.update(|_, cx| v.read(cx).doc_env()), None);
}

#[gpui::test]
fn an_unknown_file_gets_one_notice_and_adds_nothing(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let before = cx.update(|_, cx| v.read(cx).doc().cloned());
    drop_files(&[temp("unknown", "a.txt", b"hello")], cx);
    let said = cx.update(|_, cx| overlay::toasts(cx));
    assert_eq!(said, ["Nothing was imported, FundaCAD cannot read a.txt."]);
    assert_eq!(cx.update(|_, cx| (v.read(cx).doc().cloned(), v.read(cx).can_undo())), (before, false));
}

#[gpui::test]
fn a_dropped_document_asks_before_unsaved_changes_go(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    unsaved_work(&v, cx);
    let (doc, mesh) = (plate("asks", "Lid.funda"), temp("asks", "tri.stl", &stl()));
    drop_files(&[doc.clone(), mesh.clone()], cx);
    let asked = cx.update(|_, cx| overlay::asking(cx)).map(|a| a.0.to_string());
    assert_eq!(asked.as_deref(), Some("Discard unsaved changes and open Lid.funda?"));
    answer(&["escape"], cx);
    let kept = cx.update(|_, cx| (files.read(cx).path().map(PathBuf::from), files.read(cx).dirty()));
    assert_eq!((kept, names(&v, cx)), ((None, true), vec![]), "cancelling keeps the mesh out as well");

    drop_files(&[doc.clone(), mesh], cx);
    answer(&["left", "enter"], cx);
    steps_reach(2, &v, cx);
    assert_eq!(names(&v, cx), [steps("box", &["Plate"]), steps("import", &["tri"])].concat());
    assert_eq!(cx.update(|_, cx| files.read(cx).path().map(PathBuf::from)), Some(doc));
}

#[gpui::test]
fn an_unreadable_document_keeps_the_open_one_and_the_mesh_beside_it_out(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    drop_files(&[temp("broken", "broken.funda", b"not a document"), temp("broken", "late.stl", &stl())], cx);
    assert!(cx.update(|_, cx| overlay::notice(cx).is_some() || !overlay::toasts(cx).is_empty()));
    assert_eq!((cx.update(|_, cx| files.read(cx).path().map(PathBuf::from)), names(&v, cx)), (None, vec![]));
}

/// The document after `take` handed `path` to the app with a box tool open, and whether the tool still runs.
fn beside_a_tool(app: &mut TestAppContext, dropped: bool, path: PathBuf) -> Option<(Value, bool, bool)> {
    let (_, v, shell, cx) = open_shell(app, None)?;
    let begun = cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let add = |d: &mut fundacad_client::Doc| {
                let list = d["features"].as_array_mut().ok_or("no features")?;
                list.push(json!({"id": "f1", "type": "box", "name": "Box", "length": 7.5, "width": 9, "height": 4}));
                Ok(())
            };
            v.begin_tool("Box".into(), "Box".into(), "f1".into(), Vec::new(), add, cx)
        })
    });
    assert_eq!(begun, Ok(()));
    if dropped {
        drop_files(&[path], cx);
    } else {
        cx.update(|window, cx| {
            let opened = v.read(cx).opened();
            shell.update(cx, |s, cx| {
                s.import_picked(vec![path.to_string_lossy().into_owned()], opened, false, window, cx)
            });
        });
    }
    wait("the import", cx, |cx| v.read(cx).doc().unwrap()["features"].as_array().unwrap().len() == 2);
    Some(cx.update(|_, cx| {
        let v = v.read(cx);
        (v.doc().unwrap()["features"].clone(), v.busy(), v.can_undo())
    }))
}

#[test]
fn a_drop_with_a_tool_open_does_what_import_does() {
    let mesh = temp("tool", "tri.stl", &stl());
    let Some(dropped) = beside_a_tool(&mut TestAppContext::single(), true, mesh.clone()) else { return };
    let picked = beside_a_tool(&mut TestAppContext::single(), false, mesh).unwrap();
    assert_eq!(dropped, picked);
    assert!(dropped.1, "the tool goes on");
    assert_eq!(dropped.0[1]["name"], "tri");
}

#[gpui::test]
fn a_drop_while_a_build_runs_adds_after_what_is_there(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let f = json!({"id": "f1", "type": "box", "name": "Box", "length": 7.5, "width": 9, "height": 4});
            v.edit(
                move |d| {
                    d["features"].as_array_mut().ok_or("no features")?.push(f.clone());
                    Ok(())
                },
                cx,
            )
        })
    })
    .unwrap();
    drop_files(&[temp("build", "tri.stl", &stl())], cx);
    steps_reach(2, &v, cx);
    assert_eq!(names(&v, cx), [steps("box", &["Box"]), steps("import", &["tri"])].concat());
    wait("both bodies", cx, |cx| v.read(cx).body_count() == 2);
}

#[gpui::test]
fn a_drop_during_an_import_waits_for_it(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let (first, second) = (temp("waits", "first.stl", &stl()), temp("waits", "second.stl", &stl()));
    drop_files(&[first], cx);
    enter(std::slice::from_ref(&second), cx);
    let queued = "drop-line The files open once the current task is done.";
    assert!(cx.debug_bounds(queued).is_some());
    cx.simulate_event(FileDropEvent::Submit { position: point(px(311.), px(207.)) });
    steps_reach(2, &v, cx);
    assert_eq!(names(&v, cx), steps("import", &["first", "second"]));
}

#[gpui::test]
fn a_mesh_dropped_beside_one_opened_only_to_look_at_starts_a_document(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    let look = temp("look", "look.stl", &stl());
    assert!(cx.update(|window, cx| files.update(cx, |f, cx| f.open_now(&look, window, cx))));
    let (mesh, sky) = (temp("look", "tri.stl", &stl()), temp("look", "dusk.hdr", &hdr()));
    enter(&[mesh.clone(), sky.clone()], cx);
    assert!(cx.debug_bounds("drop-line Starts a new document with tri.stl").is_some());
    drop_files(&[mesh, sky], cx);
    steps_reach(1, &v, cx);
    assert_eq!(names(&v, cx), steps("import", &["tri"]));
    wait("the light", cx, |cx| v.read(cx).doc_env().is_some());
    assert_eq!(cx.update(|_, cx| files.read(cx).path().map(PathBuf::from)), None);
}

#[gpui::test]
fn a_document_of_a_newer_version_is_refused_by_name_and_the_open_one_stays(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    let before = names(&v, cx);
    let version = fundacad_core::schema::DOCUMENT_VERSION + 2;
    let newer = temp("newer", "gear.funda", json!({"version": version, "features": []}).to_string().as_bytes());
    assert!(!cx.update(|window, cx| files.update(cx, |f, cx| f.open_now(&newer, window, cx))));
    let said = "gear.funda was saved by a newer FundaCAD that this version can't read. Update FundaCAD to open it.";
    assert_eq!(cx.update(|_, cx| overlay::notice(cx)).map(|n| n.0.to_string()).as_deref(), Some(said));
    assert_eq!(names(&v, cx), before);
}

#[gpui::test]
fn a_later_panorama_waits_for_a_slow_one_that_came_with_a_new_document(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    let look = temp("slow", "look.stl", &stl());
    assert!(cx.update(|window, cx| files.update(cx, |f, cx| f.open_now(&look, window, cx))));
    let (release, gate) = async_channel::bounded(1);
    crate::shell::test_app::LIGHT_GATE.set(Some(gate));
    drop_files(&[temp("slow", "tri.stl", &stl()), temp("slow", "dusk.hdr", &hdr())], cx);
    steps_reach(1, &v, cx);
    let mut dawn = hdr();
    *dawn.last_mut().unwrap() = 130;
    drop_files(&[temp("slow", "dawn.hdr", &dawn)], cx);
    let lit = |cx: &gpui::App| v.read(cx).doc_env().map(|e| e.name.clone());
    wait("the new document's body", cx, |cx| v.read(cx).body_count() == 1);
    let mut rounds = 30;
    wait("a light that did not wait", cx, |cx| {
        rounds -= 1;
        rounds == 0 || lit(cx).is_some()
    });
    assert_eq!(cx.read(lit), None, "the first one is still being read");
    drop(release);
    wait("the later light", cx, |cx| lit(cx).as_deref() == Some("dawn.hdr"));
    cx.run_until_parked();
    assert_eq!(cx.read(lit).as_deref(), Some("dawn.hdr"));
}

#[gpui::test]
fn the_hint_follows_the_files_over_the_window_and_goes_with_them(app: &mut TestAppContext) {
    let Some((_, _, cx)) = open(app, None) else { return };
    let adds = "drop-line Adds tri.stl to Untitled";
    let unknown = "drop-title FundaCAD cannot read a.txt";
    let shown = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        [adds, unknown].map(|s| cx.debug_bounds(s).is_some())
    };
    assert_eq!(shown(cx), [false, false]);
    enter(&["C:/scan/tri.stl".into()], cx);
    assert_eq!(shown(cx), [true, false]);
    cx.simulate_event(FileDropEvent::Exited);
    assert_eq!(shown(cx), [false, false]);
    enter(&["C:/scan/a.txt".into()], cx);
    assert_eq!(shown(cx), [false, true]);
    cx.simulate_event(FileDropEvent::Exited);
    assert_eq!(shown(cx), [false, false]);
}

#[gpui::test]
fn a_panorama_beside_a_looked_at_mesh_says_it_needs_a_document(app: &mut TestAppContext) {
    let Some((files, v, cx)) = open(app, None) else { return };
    let look = temp("unlit", "look.stl", &stl());
    assert!(cx.update(|window, cx| files.update(cx, |f, cx| f.open_now(&look, window, cx))));
    let sky = temp("unlit", "dusk.hdr", &hdr());
    enter(std::slice::from_ref(&sky), cx);
    let shown = ["drop-line Lights the view with dusk.hdr", "drop-title Open a FundaCAD document first."]
        .map(|s| cx.debug_bounds(s).is_some());
    assert_eq!(shown, [false, true]);
    cx.simulate_event(FileDropEvent::Exited);
    drop_files(&[sky], cx);
    let said = cx.update(|_, cx| overlay::notice(cx)).map(|n| n.0.to_string());
    assert_eq!(said.as_deref(), Some("Open a FundaCAD document first."));
    assert_eq!(cx.update(|_, cx| v.read(cx).doc_env()), None);
}

#[gpui::test]
fn every_drop_waiting_behind_an_import_lands_in_the_order_it_came(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    for name in ["a.stl", "b.stl", "c.stl"] {
        drop_files(&[temp("queue", name, &stl())], cx);
    }
    wait("the imports", cx, |cx| {
        let said = overlay::toasts(cx);
        assert!(said.iter().all(|m| !m.starts_with("FundaCAD is busy")), "{said:?}");
        v.read(cx).doc().is_some_and(|d| d["features"].as_array().unwrap().len() == 3) && !v.read(cx).busy()
    });
    assert_eq!(names(&v, cx), steps("import", &["a", "b", "c"]));
}

/// Whether the hint is built again while a history row is dragged, after the files are gone by `ends`.
fn hint_under_a_row_drag(
    app: &mut TestAppContext,
    test: &str,
    ends: fn(&View, &mut VisualTestContext),
) -> Option<bool> {
    let (_, v, cx) = open(app, None)?;
    drop_files(&[plate(test, "Lid.funda")], cx);
    steps_reach(1, &v, cx);
    enter(&[temp(test, "tri.stl", &stl())], cx);
    let hint = "drop-line Adds tri.stl to Lid";
    assert!(cx.debug_bounds(hint).is_some());
    ends(&v, cx);
    cx.run_until_parked();
    let from = cx.debug_bounds("step-f1").expect("the history row").center();
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(from + point(px(7.), px(31.)), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(cx.update(|_, cx| cx.has_active_drag()));
    Some(cx.debug_bounds(hint).is_some())
}

#[gpui::test]
fn a_row_dragged_after_the_files_left_builds_no_hint(app: &mut TestAppContext) {
    let left = hint_under_a_row_drag(app, "left", |_, cx| cx.simulate_event(FileDropEvent::Exited));
    assert_ne!(left, Some(true));
}

#[gpui::test]
fn a_row_dragged_after_the_drag_ended_builds_no_hint(app: &mut TestAppContext) {
    let ended = hint_under_a_row_drag(app, "ended", |_, cx| {
        cx.simulate_event(FileDropEvent::Exited);
        cx.simulate_event(FileDropEvent::Ended);
    });
    assert_ne!(ended, Some(true));
}

#[gpui::test]
fn a_row_dragged_after_a_drop_builds_no_hint(app: &mut TestAppContext) {
    let dropped = hint_under_a_row_drag(app, "dropped", |v, cx| {
        let position = point(px(311.), px(207.));
        cx.simulate_event(FileDropEvent::Submit { position });
        steps_reach(2, v, cx);
        wait("the end of the import", cx, |cx| !overlay::toasts(cx).is_empty());
    });
    assert_ne!(dropped, Some(true));
}
