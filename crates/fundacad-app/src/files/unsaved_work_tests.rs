//! Work done after the question about unsaved work was answered, while a dialog, an import or a save still runs.

use std::path::PathBuf;

use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::{dialog, new_document, open as open_dialog, should_close, write, Files};
use crate::overlay::{asking, press};
use crate::shell::test_app::open;
use crate::viewport::Viewport;

fn set_width(v: &Entity<Viewport>, width: f64, cx: &mut VisualTestContext) {
    let edit = move |d: &mut fundacad_client::Doc| {
        d.insert("parameters".into(), json!({ "width": width }));
        Ok(())
    };
    cx.update(|_, cx| v.update(cx, |v, cx| v.edit(edit, cx))).unwrap();
}

fn width(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> serde_json::Value {
    cx.update(|_, cx| v.read(cx).doc().unwrap()["parameters"]["width"].clone())
}

fn answer(keys: &[&str], cx: &mut VisualTestContext) {
    for key in keys {
        cx.update(|window, cx| press(window, cx, key));
    }
    cx.run_until_parked();
}

/// A document of its own file, `width` wide.
fn lid(tag: &str, width: f64) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-unsaved-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut doc = new_document();
    doc.insert("parameters".into(), json!({ "width": width }));
    let path = dir.join("lid.funda");
    write(&path, &doc, None).unwrap();
    path
}

#[gpui::test]
fn open_asks_again_about_work_done_while_its_dialog_was_up(app: &mut TestAppContext) {
    let path = lid("dialog", 17.5);
    let Some((files, v, cx)) = open(app, None) else { return };
    let picks = dialog::script_picks();
    cx.update(|window, cx| open_dialog(files.clone(), window, cx));
    cx.run_until_parked();
    set_width(&v, 40.0, cx);
    picks.try_send(path.clone()).unwrap();
    cx.run_until_parked();
    let asked = cx.update(|_, cx| asking(cx)).map(|(q, _)| q.to_string());
    assert!(asked.is_some_and(|q| q.contains("unsaved changes")), "the new width went without a word");
    answer(&["escape"], cx);
    assert_eq!(width(&v, cx), json!(40.0));

    cx.update(|window, cx| open_dialog(files.clone(), window, cx));
    cx.run_until_parked();
    answer(&["left", "enter"], cx);
    picks.try_send(path.clone()).unwrap();
    cx.run_until_parked();
    assert_eq!(cx.update(|_, cx| asking(cx)), None, "nothing changed since the answer");
    assert_eq!(width(&v, cx), json!(17.5));
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

/// Runs the app until a save is on its way to the disk.
fn start_save(files: &Entity<Files>, cx: &mut VisualTestContext) {
    while !cx.update(|_, cx| files.read(cx).writing()) {
        assert!(cx.executor().tick(), "no save began");
    }
}

#[gpui::test]
fn closing_asks_again_about_work_done_while_its_save_ran(app: &mut TestAppContext) {
    let path = lid("close", 17.5);
    let Some((files, v, cx)) = open(app, Some(path.clone())) else { return };
    set_width(&v, 20.0, cx);
    cx.run_until_parked();
    assert!(!cx.update(|window, cx| should_close(&files, window, cx)));
    cx.run_until_parked();
    cx.update(|window, cx| press(window, cx, "enter"));
    start_save(&files, cx);
    set_width(&v, 40.0, cx);
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1, "the window took the last width with it");
    assert!(cx.update(|_, cx| asking(cx)).is_some());
    let saved = || {
        serde_json::from_str::<serde_json::Value>(
            &fundacad_format::read_document(&path, path.parent().unwrap()).unwrap(),
        )
        .unwrap()
    };
    assert_eq!(saved()["parameters"]["width"], json!(20.0));

    cx.update(|window, cx| press(window, cx, "enter"));
    cx.run_until_parked();
    assert!(cx.windows().is_empty(), "everything is saved, so it closes");
    assert_eq!(saved()["parameters"]["width"], json!(40.0));
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}
