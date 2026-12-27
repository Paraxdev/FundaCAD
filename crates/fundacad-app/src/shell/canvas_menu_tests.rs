use super::{repeat_row, tidy};
use crate::overlay::{MenuItem, MenuRow};

fn item(label: &str) -> MenuRow {
    MenuRow::Item(MenuItem::call(label.to_string(), |_, _| {}))
}

fn shape(rows: &[MenuRow]) -> String {
    rows.iter()
        .map(|r| match r {
            MenuRow::Item(i) => i.label.to_string(),
            MenuRow::Separator => "-".into(),
            MenuRow::Back => "<".into(),
            MenuRow::Submenu { label, .. } => format!("{label}>"),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn separators_left_by_empty_sections_go() {
    let rows =
        vec![MenuRow::Separator, item("a"), MenuRow::Separator, MenuRow::Separator, item("b"), MenuRow::Separator];
    assert_eq!(shape(&tidy(rows)), "a - b");
}

#[test]
fn a_menu_of_separators_is_empty() {
    assert!(tidy(vec![MenuRow::Separator, MenuRow::Separator]).is_empty());
}

#[test]
fn a_flag_reads_on_only_when_every_body_has_it() {
    use crate::viewport::lights::{set_flag, Flag};
    let mut d = fundacad_client::Doc::default();
    set_flag(&mut d, &["a".to_string()], Flag::CastShadow, false);
    let both = ["a".to_string(), "b".to_string()];
    assert!(!super::flag_on(Some(&d), &both, Flag::CastShadow));
    assert!(super::flag_on(Some(&d), &both[1..], Flag::CastShadow));
    assert!(!super::flag_on(Some(&d), &both, Flag::Holdout));
}

#[test]
fn repeat_names_the_last_command_and_is_greyed_before_any() {
    use crate::commands::{register, run, Group};
    let mut app = gpui::TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let row = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| match repeat_row(cx) {
            MenuRow::Item(i) => (i.label.to_string(), i.disabled),
            _ => panic!("repeat is an item"),
        })
    };
    assert_eq!(row(cx), ("Repeat last command".to_string(), true));
    cx.update(|_, cx| register(cx, "shell", "Shell", Group::Tools, |_, _| {}));
    cx.update(|window, cx| run("shell", window, cx));
    assert_eq!(row(cx), ("Repeat Shell".to_string(), false));
}

#[test]
fn hide_selected_hides_the_selected_bodies_in_one_undo_step_and_asks_for_some_when_there_are_none() {
    use crate::selection::Pick;
    use crate::viewport::Viewport;
    use gpui::{AppContext as _, VisualTestContext};

    if fundacad_client::WorkerCommand::locate().is_err() {
        eprintln!("skipped: no fundacad-engine to open a document in");
        return;
    }
    let mut app = gpui::TestAppContext::single();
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
    let (_, cx) = app.add_window_view(|window, cx| {
        crate::shell::Shell::new(view, crate::document::Document::named("hide".into()), window, cx)
    });
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx).unwrap()));
    cx.run_until_parked();
    let hide = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| crate::commands::run("hide-selected", window, cx));
        cx.run_until_parked();
    };
    let hidden = |cx: &VisualTestContext| -> Vec<String> {
        cx.read(|cx| {
            let doc = vp.read(cx).doc().expect("a document is open");
            let mut out: Vec<String> = doc
                .get("bodyVisibility")
                .and_then(|v| v.as_object())
                .into_iter()
                .flatten()
                .filter(|(_, on)| **on == serde_json::json!(false))
                .map(|(id, _)| id.clone())
                .collect();
            out.sort();
            out
        })
    };
    hide(cx);
    assert!(hidden(cx).is_empty());
    let said = cx.read(|cx| crate::overlay::toasts(cx));
    assert!(said.iter().any(|s| s.contains("select bodies first")), "{said:?}");

    let body = |id: &str| Pick::Body { body: id.into() };
    cx.update(|_, cx| vp.update(cx, |v, cx| v.set_selection(vec![body("body1"), body("body2")], cx)));
    hide(cx);
    assert_eq!(hidden(cx), ["body1", "body2"]);
    cx.update(|_, cx| vp.update(cx, |v, cx| v.undo(cx)));
    cx.run_until_parked();
    assert!(hidden(cx).is_empty(), "one undo brings both back");

    cx.update(|_, cx| {
        vp.update(cx, |v, cx| {
            v.new_sketch(serde_json::json!("XY"), cx);
            v.set_selection(vec![body("body1")], cx);
            assert!(v.busy());
        })
    });
    hide(cx);
    assert!(hidden(cx).is_empty(), "an open sketch keeps the edit out, it would not be a step of its own");
}
