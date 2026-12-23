use std::prelude::v1::test;
use std::rc::Rc;

use gpui::{px, AppContext as _, Entity, TestAppContext, VisualTestContext};
use serde_json::json;

use super::super::{shader_editor, value_field};
use super::mat_library;
use crate::overlay;
use crate::shell::Shell;
use crate::timeline::rows::Rows;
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

fn open(distance: f64, vp: &Entity<Viewport>, cx: &mut VisualTestContext) {
    let doc = json!({"parameters": {"wall": distance}, "features": [
        {"id": "ex1", "type": "sphere", "radius": distance},
        {"id": "mv1", "type": "move", "bodies": [], "dx": 3.5, "dy": -2.0, "dz": 7.25},
    ]});
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc.as_object().unwrap().clone(), cx).unwrap()));
    cx.run_until_parked();
}

fn no_engine() -> bool {
    let missing = fundacad_client::WorkerCommand::locate().is_err();
    if missing {
        eprintln!("skipped: no fundacad-engine to open a document in");
    }
    missing
}

#[test]
fn the_panels_start_anew_with_a_second_document() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, shell, cx) = shell(&mut app);
    open(4.5, &vp, cx);
    let picked = Rows { keys: vec!["m1".into()], anchor: Some("m1".into()) };
    cx.update(|window, cx| {
        shell.update(cx, |s, cx| {
            s.timeline.rows = Rows { keys: vec!["ex1".into()], anchor: Some("ex1".into()) };
            s.timeline.err_cycle = 3;
            s.timeline.related_off = true;
            s.timeline.reveal.set(Some("mv1".into()));
            s.items.selection.keys = vec!["b:old".into()];
            s.items.filter = crate::items::Filter::Bodies;
            s.open_export_with(None, window, cx);
            assert!(s.transfer.forget(), "Export was open");
            s.open_export_with(None, window, cx);
        });
        mat_library::set_picks(picked.clone(), cx);
        shader_editor::open("m1".into(), cx);
        value_field::begin(
            value_field::Entry::new(
                "rough",
                "0.5".into(),
                (0.0, 1.0),
                Rc::new(|_, _| panic!("written to the new document")),
            ),
            cx,
        );
        assert_eq!(mat_library::picks(cx).keys, picked.keys);
        assert!(value_field::is_active(cx, "rough"));
        cx.default_global::<shader_editor::Editor>().hide_previews = true;
    });
    open(-8.25, &vp, cx);
    cx.update(|_, cx| {
        shell.update(cx, |s, _| {
            assert_eq!((s.timeline.rows.keys.len(), s.timeline.err_cycle), (0, 0));
            assert_eq!(s.timeline.reveal.take(), None);
            assert!(s.timeline.related_off, "a filter is the window's");
            assert!(s.items.selection.keys.is_empty());
            assert!(s.items.filter == crate::items::Filter::Bodies);
            assert!(!s.transfer.forget(), "Export has closed");
            assert_eq!(s.source.as_ref().unwrap()["parameters"], json!({"wall": -8.25}));
        });
        assert!(mat_library::picks(cx).keys.is_empty());
        assert!(value_field::active(cx).is_none());
        let editor = cx.global::<shader_editor::Editor>();
        assert!(editor.material.is_none() && editor.hide_previews);
    });
}

#[test]
fn a_menu_and_a_ring_close_with_their_document() {
    if no_engine() {
        return;
    }
    let mut app = TestAppContext::single();
    let (vp, _shell, cx) = shell(&mut app);
    open(4.5, &vp, cx);
    let at = gpui::point(px(301.), px(287.));
    let item = || overlay::MenuItem::call("Hide", |_, _| panic!("run on the new document"));
    cx.update(|window, cx| overlay::open_menu(window, cx, at, vec![overlay::MenuRow::Item(item())]));
    assert!(cx.read(overlay::menu_open));
    open(-8.25, &vp, cx);
    assert!(!cx.read(overlay::menu_open));
    cx.update(|window, cx| {
        let items = vec![overlay::radial::RadialItem::new(item(), None)];
        overlay::radial::open_radial(window, cx, at, items, None);
    });
    assert!(cx.read(overlay::radial::radial_open));
    open(6.75, &vp, cx);
    assert!(!cx.read(overlay::radial::radial_open));
}

fn answer(keys: &[&str], cx: &mut VisualTestContext) {
    assert!(cx.read(overlay::asking).is_some());
    cx.update(|window, cx| keys.iter().for_each(|k| overlay::press(window, cx, k)));
    cx.run_until_parked();
    assert!(cx.read(overlay::asking).is_none());
}

#[test]
fn a_material_is_deleted_only_from_the_document_the_question_was_asked_in() {
    if no_engine() {
        return;
    }
    let worn = json!({
        "features": [],
        "materials": [{"id": "m1", "name": "Slate"}, {"id": "m2", "name": "Clay"}],
        "faceMaterials": {"b1#3": "m1"},
    });
    let worn = worn.as_object().unwrap();
    let mut app = TestAppContext::single();
    let (vp, _shell, cx) = shell(&mut app);
    let held = |cx: &VisualTestContext| {
        let lib = cx.read(|cx| vp.read(cx).doc().unwrap()["materials"].clone());
        lib.as_array().unwrap().iter().any(|m| m["id"] == "m1")
    };
    for other_opened in [false, true] {
        cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(worn.clone(), cx).unwrap()));
        cx.update(|window, cx| mat_library::delete(&vp, vec!["m1".into()], window, cx));
        if other_opened {
            cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(worn.clone(), cx).unwrap()));
        }
        answer(&["left", "enter"], cx);
        assert_eq!(held(cx), other_opened);
    }
}

#[test]
fn an_import_asked_about_one_document_is_not_made_in_the_next() {
    if no_engine() {
        return;
    }
    for (home, file) in [(false, "nowhere/rib.glb"), (true, "nowhere/rib.step")] {
        for other_opened in [false, true] {
            let mut app = TestAppContext::single();
            let (vp, shell, cx) = shell(&mut app);
            cx.update(|_, cx| crate::home::init(cx, false));
            open(4.5, &vp, cx);
            cx.update(|window, cx| {
                crate::home::set(cx, home);
                let plan = crate::files::drop::plan(&[file.into()]);
                crate::shell::take_drop(plan, None, window, cx);
            });
            cx.run_until_parked();
            if other_opened {
                open(-8.25, &vp, cx);
            }
            answer(&["enter"], cx);
            assert_eq!(cx.update(|_, cx| shell.update(cx, |s, _| s.transfer.is_busy())), !other_opened, "{file}");
            let said = cx.read(overlay::toasts);
            assert_eq!(said.iter().any(|m| *m == crate::i18n::t("import.stopped")), other_opened, "{file}: {said:?}");
        }
    }
}
