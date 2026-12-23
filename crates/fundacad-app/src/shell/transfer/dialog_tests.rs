use std::path::{Path, PathBuf};

use fundacad_client::transfer::export::BodyScope;
use gpui::{px, AppContext as _, Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::export::start_dir;
use super::Modal;
use crate::selection::Pick;
use crate::shell::Shell;
use crate::viewport::Viewport;

fn shell(app: &mut TestAppContext) -> (Entity<Viewport>, Entity<Shell>, &mut VisualTestContext) {
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        crate::theme::kit::bind(cx);
        crate::overlay::init(cx);
        crate::prefs::install(cx);
        crate::commands::bind(cx);
    });
    let vp = app.update(|cx| cx.new(|_| Viewport::new()));
    let view = vp.clone();
    let (shell, cx) =
        app.add_window_view(|window, cx| Shell::new(view, crate::document::Document::named("a".into()), window, cx));
    cx.simulate_resize(gpui::size(px(1440.), px(1000.)));
    (vp, shell, cx)
}

/// A document runs in the engine process, which the app's CI job does not build.
fn no_engine() -> bool {
    let missing = fundacad_client::WorkerCommand::locate().is_err();
    if missing {
        eprintln!("skipped: no fundacad-engine to open a document in");
    }
    missing
}

fn open(vp: &Entity<Viewport>, cx: &mut VisualTestContext) {
    let doc = json!({"bodyIds": {"a": "body1", "b": "body2"}, "bodyNames": {"body2": "Lid"}, "features": [
        {"id": "ex1", "type": "sphere", "radius": 4.5},
    ]});
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| {
            v.open_doc(doc.as_object().unwrap().clone(), cx).unwrap();
            v.ignore_builds();
        })
    });
    cx.run_until_parked();
}

fn export_scope(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> (BodyScope, Vec<String>) {
    cx.update(|window, cx| {
        shell.update(cx, |s, cx| {
            s.open_export_with(None, window, cx);
            let Some(Modal::Export(d)) = &s.transfer.modal else { panic!("Export is open") };
            (d.scope.clone(), d.start.selected.clone())
        })
    })
}

#[test]
fn export_starts_on_the_selected_bodies() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(&vp, cx);
    let pick = |bodies: &[&str], cx: &mut VisualTestContext| {
        let picks = bodies.iter().map(|b| Pick::Body { body: b.to_string() }).collect();
        cx.update(|_, cx| vp.update(cx, |v, cx| v.set_selection(picks, cx)));
        export_scope(&shell, cx)
    };
    assert_eq!(pick(&[], cx), (BodyScope::All, vec![]));
    cx.simulate_keystrokes("escape");
    assert_eq!(pick(&["body2"], cx), (BodyScope::Body("body2".into()), vec!["body2".into()]));
    cx.simulate_keystrokes("escape");
    assert_eq!(pick(&["body2", "body1"], cx), (BodyScope::Selected, vec!["body1".into(), "body2".into()]));
}

#[test]
fn a_first_export_starts_where_save_would_never_in_the_temp_folder() {
    let p = Path::new;
    let documents = || Some(PathBuf::from("D:/Users/me/Documents"));
    let dir =
        |stored, doc: Option<&str>, folder: Option<&str>| start_dir(stored, doc.map(p), folder.map(p), documents());
    assert_eq!(dir(Some("E:/out"), Some("D:/a/part.funda"), Some("D:/home")), Some("E:/out".into()));
    assert_eq!(dir(None, Some("D:/a/part.funda"), Some("D:/home")), Some("D:/a".into()));
    assert_eq!(dir(None, None, Some("D:/home")), Some("D:/home".into()));
    assert_eq!(dir(None, None, None), documents());
    assert_eq!(start_dir(None, None, None, None), None);
}
