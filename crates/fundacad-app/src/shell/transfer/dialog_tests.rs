use std::path::{Path, PathBuf};

use fundacad_client::transfer::export::{BodyScope, ExportFormat};
use gpui::{px, AppContext as _, Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::export::start_dir;
use super::picker::{SAVE_ANSWER, SAVE_ASKS};
use super::Modal;
use crate::selection::Pick;
use crate::shell::Shell;
use crate::viewport::Viewport;

pub(super) fn shell(app: &mut TestAppContext) -> (Entity<Viewport>, Entity<Shell>, &mut VisualTestContext) {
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
pub(super) fn no_engine() -> bool {
    let missing = fundacad_client::WorkerCommand::locate().is_err();
    if missing {
        eprintln!("skipped: no fundacad-engine to open a document in");
    }
    missing
}

pub(super) fn open(vp: &Entity<Viewport>, cx: &mut VisualTestContext) {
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

#[test]
fn enter_runs_export_once_it_can() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(&vp, cx);
    let asked = || SAVE_ASKS.get();
    let up = |cx: &mut VisualTestContext| cx.read(|cx| shell.read(cx).transfer.modal.is_some());
    let enter = |cx: &mut VisualTestContext| {
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
    };

    export_scope(&shell, cx);
    cx.run_until_parked();
    cx.update(|_, cx| {
        shell.update(cx, |s, cx| {
            let Some(Modal::Export(d)) = &mut s.transfer.modal else { panic!("Export is open") };
            d.pick_format(ExportFormat::Dxf);
            cx.notify();
        })
    });
    enter(cx);
    assert_eq!((up(cx), asked()), (true, 0), "no sketch to draw");
    cx.simulate_keystrokes("escape");

    export_scope(&shell, cx);
    cx.run_until_parked();
    enter(cx);
    assert_eq!((up(cx), asked()), (false, 1));
    enter(cx);
    assert_eq!(asked(), 1, "no dialog, nothing to run");

    export_scope(&shell, cx);
    cx.run_until_parked();
    cx.update(|window, cx| {
        shell.update(cx, |s, cx| {
            let Some(Modal::Export(d)) = &mut s.transfer.modal else { panic!("Export is open") };
            d.toggle_more();
            d.focus_deviation(window, cx);
            cx.notify();
        })
    });
    cx.run_until_parked();
    enter(cx);
    assert_eq!((up(cx), asked()), (false, 2), "Enter in a number field exports too");
}

#[test]
fn an_export_asks_before_the_extension_it_adds_hits_a_file() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(&vp, cx);
    let dir = std::env::temp_dir().join(format!("funda-export-over-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let taken = dir.join("bracket.step");
    std::fs::write(&taken, "somebody else's part").unwrap();
    SAVE_ANSWER.set(Some(dir.join("bracket")));
    export_scope(&shell, cx);
    cx.update(|window, cx| {
        shell.update(cx, |s, cx| {
            let Some(Modal::Export(d)) = &mut s.transfer.modal else { panic!("Export is open") };
            d.pick_format(ExportFormat::Step);
            s.run_export(window, cx);
        })
    });
    cx.run_until_parked();
    let (question, _) = cx.read(crate::overlay::asking).expect("a question");
    assert!(question.contains("bracket.step"), "{question}");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&taken).unwrap(), "somebody else's part");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_import_picked_over_home_asks_where_it_goes() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(&vp, cx);
    cx.update(|_, cx| crate::home::init(cx, true));
    let pick = |cx: &mut VisualTestContext| {
        let opened = cx.read(|cx| vp.read(cx).opened());
        let paths = vec!["D:/nowhere/bracket.stl".to_owned()];
        cx.update(|window, cx| shell.update(cx, |s, cx| s.import_picked(paths, opened, false, window, cx)));
        cx.run_until_parked();
    };
    pick(cx);
    let (question, choices) = cx.read(crate::overlay::asking).expect("a question");
    assert!(question.contains("bracket.stl"), "{question}");
    assert_eq!(choices.len(), 3);
    assert!(cx.read(crate::home::is_shown), "Home stays until it is answered");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.read(|cx| crate::home::is_shown(cx) && crate::overlay::asking(cx).is_none()));
}
