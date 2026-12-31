//! Send to Slicer as the package, in the whole shell with a real engine and a program of our own as the slicer.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::ID;
use crate::plugins::calls::programs::tests::{stand_in, started_with};
use crate::plugins::ledger::{lock, PROGRAM};
use crate::plugins::logic::{Event, UiEvent};
use crate::plugins::running;
use crate::shell::test_app::{self, wait};
use crate::viewport::Viewport;

/// A red and a blue box in a document, and the stand in among the programs the person already answered for.
fn open<'a>(
    app: &'a mut TestAppContext,
    root: &Path,
) -> Option<(Entity<Viewport>, PathBuf, &'a mut VisualTestContext)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins").join(ID);
    if !["geometry.wasm", "logic.wasm"].iter().all(|f| dir.join(f).is_file()) {
        eprintln!("skipped: build {ID} with scripts/build-plugin-wasm.py");
        return None;
    }
    let _ = std::fs::remove_dir_all(root);
    crate::settings::use_config_in(&root.join("config"));
    let (_, vp, cx) = test_app::open(app, None)?;
    let slicer = stand_in(&root.join("programs"), "Slicer stand in");
    let parts = json!({
        "name": "Lid & base",
        "features": [
            {"type": "box", "id": "f1", "length": 31, "width": 17, "height": 9},
            {"type": "box", "id": "f2", "length": 5, "width": 5, "height": 40},
        ],
        "palette": [{"name": "Red", "color": "#D01020"}, {"name": "Blue", "color": "#1020D0"}],
        "bodyColors": {"body1": 0, "body2": 1},
    });
    let write = move |d: &mut serde_json::Map<String, Value>| {
        d.extend(parts.as_object().unwrap().clone());
        Ok(())
    };
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| v.edit(write, cx)).unwrap();
        let r = running::running(cx, ID).expect("the package runs in a normal build");
        lock(r.ledger()).set(PROGRAM, &slicer.to_string_lossy(), true);
    });
    wait("two bodies", cx, |cx| !vp.read(cx).building() && vp.read(cx).body_count() == 2);
    Some((vp, slicer, cx))
}

fn ui(node: &str, action: &str, value: Value, cx: &mut VisualTestContext) {
    let e = UiEvent { surface: "slicer".into(), node: node.into(), action: action.into(), value: value.to_string() };
    cx.update(|_, cx| {
        let r = running::running(cx, ID).unwrap();
        running::send(&r, Event::Ui(e), cx);
    });
}

fn panel(cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::commands::run("open-in-slicer", window, cx));
    wait("the panel with the stand in", cx, |cx| {
        running::open_panel(cx).is_some_and(|(_, tree)| format!("{tree:?}").contains("Slicer stand in"))
    });
}

fn told(what: &str, cx: &mut VisualTestContext) {
    wait(what, cx, |cx| {
        let notice = crate::overlay::notice(cx).map(|(n, _)| n);
        crate::overlay::toasts(cx).iter().chain(&notice).any(|t| t.contains(what))
    });
}

fn project(path: &Path) -> String {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut all = String::new();
    for i in 0..zip.len() {
        let _ = zip.by_index(i).unwrap().read_to_string(&mut all);
    }
    all.to_lowercase()
}

#[gpui::test]
fn sending_starts_the_slicer_on_the_colored_project_and_again_on_the_same_file(app: &mut TestAppContext) {
    let root = std::env::temp_dir().join(format!("funda-slicer-send-{}", std::process::id()));
    let Some((vp, slicer, cx)) = open(app, &root) else { return };
    panel(cx);
    ui("send", "press", Value::Null, cx);
    told("Opened in Slicer stand in", cx);
    let args = started_with(&slicer);
    let file = PathBuf::from(&args[0]);
    assert_eq!(args.len(), 1, "{args:?}");
    assert!(file.starts_with(root.join("config")) && file.ends_with("staging/Lid___base.3mf"), "{}", file.display());
    let sent = project(&file);
    assert!(sent.contains("#d01020") && sent.contains("#1020d0"), "each body keeps its color");

    std::fs::remove_file(slicer.with_extension("args")).unwrap();
    let hide = |d: &mut serde_json::Map<String, Value>| {
        d.insert("bodyVisibility".into(), json!({"body2": false}));
        Ok(())
    };
    cx.update(|window, cx| {
        vp.update(cx, |v, cx| v.edit(hide, cx)).unwrap();
        crate::commands::run("update-in-slicer", window, cx);
    });
    wait("the count of hidden bodies", cx, |cx| {
        running::open_panel(cx).is_some_and(|(_, tree)| format!("{tree:?}").contains("hiddenCount"))
    });
    wait("the second start", cx, |_| slicer.with_extension("args").is_file());
    assert_eq!(started_with(&slicer), args, "the same project again");
    let sent = project(&file);
    assert!(sent.contains("#d01020") && !sent.contains("#1020d0"), "the hidden body stays out");
    let _ = std::fs::remove_dir_all(root);
}

#[gpui::test]
fn a_slicer_that_was_refused_is_not_started_and_the_document_stays(app: &mut TestAppContext) {
    let root = std::env::temp_dir().join(format!("funda-slicer-refuse-{}", std::process::id()));
    let Some((vp, slicer, cx)) = open(app, &root) else { return };
    panel(cx);
    let before = cx.read(|cx| vp.read(cx).doc().unwrap().clone());
    let path = slicer.to_string_lossy().into_owned();
    cx.update(|_, cx| lock(running::running(cx, ID).unwrap().ledger()).ask_about(PROGRAM, &path));
    ui("send", "press", Value::Null, cx);
    wait("the question", cx, |cx| crate::overlay::asking(cx).is_some_and(|(q, _)| q.contains(&path)));
    cx.update(|window, cx| crate::overlay::press(window, cx, "enter"));
    told("may not be started", cx);
    assert!(!slicer.with_extension("args").exists());
    assert_eq!(cx.read(|cx| vp.read(cx).doc().unwrap().clone()), before);
    ui("name", "change", json!("Second"), cx);
    cx.update(|_, cx| lock(running::running(cx, ID).unwrap().ledger()).set(PROGRAM, &path, true));
    ui("send", "press", Value::Null, cx);
    wait("the start", cx, |_| slicer.with_extension("args").is_file());
    assert!(started_with(&slicer)[0].ends_with("Second.3mf"), "agreed to in Preferences it works at once");
    let _ = std::fs::remove_dir_all(root);
}

#[gpui::test]
fn a_slicer_refused_before_is_refused_in_the_same_words(app: &mut TestAppContext) {
    let root = std::env::temp_dir().join(format!("funda-slicer-refused-{}", std::process::id()));
    let Some((_, slicer, cx)) = open(app, &root) else { return };
    panel(cx);
    let path = slicer.to_string_lossy().into_owned();
    cx.update(|_, cx| lock(running::running(cx, ID).unwrap().ledger()).set(PROGRAM, &path, false));
    ui("send", "press", Value::Null, cx);
    told("Slicer stand in may not be started", cx);
    assert!(!slicer.with_extension("args").exists());
    let _ = std::fs::remove_dir_all(root);
}
