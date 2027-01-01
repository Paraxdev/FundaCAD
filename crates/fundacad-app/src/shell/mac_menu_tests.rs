use gpui::{Entity, KeyBinding, MenuItem, TestAppContext, VisualTestContext};
use serde_json::json;

use super::*;
use crate::commands::{self, Group};
use crate::i18n::Label;
use crate::overlay::{self, asking, toasts};
use crate::shell::test_app;
use crate::viewport::Viewport;

fn change(viewport: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let edit = |d: &mut fundacad_client::Doc| {
            d.insert("parameters".into(), json!({"width": 12.5}));
            Ok(())
        };
        viewport.update(cx, |v, cx| v.edit(edit, cx)).unwrap();
    });
    cx.run_until_parked();
}

fn press(cx: &mut VisualTestContext, keys: &[&str]) {
    for key in keys {
        cx.update(|window, cx| overlay::press(window, cx, key));
    }
    cx.run_until_parked();
}

/// Every row as `(path, action, greyed)`, the path as "File/Open Recent/Lid.funda".
fn shown(cx: &mut VisualTestContext) -> Vec<(String, Box<dyn Action>, bool)> {
    fn walk(path: &str, items: Vec<MenuItem>, out: &mut Vec<(String, Box<dyn Action>, bool)>) {
        for item in items {
            match item {
                MenuItem::Action { name, action, disabled, .. } => {
                    out.push((format!("{path}/{name}"), action, disabled))
                }
                MenuItem::Submenu(m) => walk(&format!("{path}/{}", m.name), m.items, out),
                _ => {}
            }
        }
    }
    cx.update(|_, cx| {
        let mut out = Vec::new();
        for m in menus(&mut Native { cx, calls: Vec::new(), shown: String::new() }) {
            walk(&m.name, m.items, &mut out);
        }
        out
    })
}

fn command_ids(rows: &[MenuRow]) -> Vec<SharedString> {
    let of = |row: &MenuRow| match row {
        MenuRow::Item(overlay::MenuItem { run: RowRun::Command(id), .. }) => vec![id.clone()],
        MenuRow::Submenu { rows, .. } => command_ids(rows),
        _ => Vec::new(),
    };
    rows.iter().flat_map(of).collect()
}

#[gpui::test]
fn every_row_of_the_menu_bar_runs_a_command_there_is(cx: &mut TestAppContext) {
    let Some((_files, _viewport, cx)) = test_app::open(cx, None) else { return };
    cx.update(|_, cx| {
        crate::prefs::install(cx);
        crate::diag::init(cx);
        crate::guide::install(cx);
    });
    let names = cx.update(|_, cx| {
        menus(&mut Native { cx, calls: Vec::new(), shown: String::new() })
            .iter()
            .map(|m| m.name.to_string())
            .collect::<Vec<_>>()
    });
    assert_eq!(names, ["FundaCAD 2", "File", "Edit", "View", "Tools", "Window", "Help"]);
    for mode in [commands::Mode::Model, commands::Mode::Sketch] {
        cx.update(|_, cx| {
            commands::set_mode(cx, mode);
            let ids = command_ids(&shared(cx));
            let missing: Vec<_> = ids.iter().filter(|id| !commands::registered(cx, id)).collect();
            assert!(ids.len() > 60 && missing.is_empty(), "{mode:?}, {} rows, not there: {missing:?}", ids.len());
        });
    }
}

#[gpui::test]
fn a_key_shown_in_the_menu_bar_is_one_the_window_answers_even_from_a_text_field(cx: &mut TestAppContext) {
    let Some((_files, _viewport, cx)) = test_app::open(cx, None) else { return };
    let typing = ["Workspace", "Model", "Input"].map(|c| gpui::KeyContext::parse(c).unwrap());
    let mut keyed = 0;
    for (path, action, _) in shown(cx) {
        let keys =
            cx.update(|_, cx| cx.key_bindings().borrow().bindings_for_action(&*action).cloned().collect::<Vec<_>>());
        for key in &keys {
            let held = key.keystrokes()[0].modifiers();
            assert!(held.control || held.platform, "{path} is on a bare key");
            assert!(key.predicate().is_none_or(|p| p.depth_of(&typing).is_some()), "{path} has a key a field keeps");
        }
        keyed += usize::from(!keys.is_empty());
    }
    assert!(keyed >= 5, "{keyed}");
}

#[gpui::test]
fn the_menu_bar_follows_what_can_be_done_and_runs_it(cx: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = test_app::open(cx, None) else { return };
    cx.update(|_, cx| install(cx));
    let undo = |cx: &mut VisualTestContext| {
        let menus = cx.update(|_, cx| cx.get_menus()).unwrap();
        let edit = menus.into_iter().find(|m| m.name == "Edit").unwrap();
        edit.items.into_iter().find_map(|i| match i {
            gpui::OwnedMenuItem::Action { name, action, disabled, .. } if name == "Undo" => Some((action, disabled)),
            _ => None,
        })
    };
    let (action, off) = undo(cx).unwrap();
    assert!(off && !cx.update(|window, cx| window.is_action_available(&*action, cx)), "macOS asks for this to grey it");

    change(&viewport, cx);
    cx.executor().advance_clock(SETTLE * 2);
    cx.run_until_parked();
    let (action, off) = undo(cx).unwrap();
    assert!(!off && cx.update(|window, cx| window.is_action_available(&*action, cx)));
    cx.update(|window, cx| window.dispatch_action(action, cx));
    cx.run_until_parked();
    assert!(!viewport.read_with(cx, |v, _| v.can_undo()));

    let open = cx.update(|_, cx| crate::home::is_shown(cx));
    let home = shown(cx).into_iter().find(|(path, ..)| path == "File/Home").unwrap().1;
    cx.update(|window, cx| window.dispatch_action(home, cx));
    cx.run_until_parked();
    assert_ne!(cx.update(|_, cx| crate::home::is_shown(cx)), open);
}

#[gpui::test]
fn a_menu_pick_waits_while_a_question_is_open_as_its_key_does(cx: &mut TestAppContext) {
    let Some((_files, _viewport, cx)) = test_app::open(cx, None) else { return };
    cx.update(|window, cx| {
        install(cx);
        // Bound without a predicate, as the console is, so it reaches through a dialog.
        commands::register(cx, "console", Label::Key("console.title"), Group::Help, |_, cx| {
            overlay::toast(cx, overlay::Toast::info("console"))
        });
        cx.bind_keys([KeyBinding::new("ctrl-`", Run::new("console"), None)]);
        drop(overlay::confirm(window, cx, "Sure?", vec![overlay::Choice::plain("Yes")]));
    });
    cx.run_until_parked();
    let before = cx.update(|_, cx| toasts(cx));
    for id in ["about", "check-updates", "preferences"] {
        cx.dispatch_action(Run::new(id));
    }
    assert_eq!(cx.update(|_, cx| toasts(cx)), before, "nothing ran behind the question");
    assert!(cx.update(|_, cx| asking(cx)).is_some());
    cx.dispatch_action(Run::new("console"));
    assert_eq!(cx.update(|_, cx| toasts(cx)).len(), before.len() + 1);

    press(cx, &["escape"]);
    cx.dispatch_action(Run::new("about"));
    let shown = cx.update(|_, cx| toasts(cx));
    assert!(shown.last().is_some_and(|m| m.starts_with("FundaCAD 2")), "{shown:?}");
}

#[gpui::test]
fn quit_brings_a_minimized_window_up_only_to_ask(cx: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = test_app::open(cx, None) else { return };
    let up = |cx: &mut VisualTestContext| cx.update(|_, cx| cx.active_window().is_some());
    cx.update(|_, cx| install(cx));
    cx.deactivate_window();
    cx.update(|_, cx| quit(cx));
    cx.run_until_parked();
    assert_eq!((up(cx), cx.quit_answer()), (false, Some(true)), "nothing to ask");

    change(&viewport, cx);
    assert!(!up(cx));
    cx.update(|_, cx| quit(cx));
    cx.run_until_parked();
    assert!(up(cx) && cx.update(|_, cx| asking(cx)).is_some());
}

#[gpui::test]
fn the_systems_quit_request_waits_for_the_answer_about_unsaved_changes(cx: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = test_app::open(cx, None) else { return };
    cx.update(|_, cx| install(cx));
    assert!(cx.simulate_quit_request(), "nothing to lose");

    change(&viewport, cx);
    assert!(!cx.simulate_quit_request());
    cx.run_until_parked();
    assert!(cx.update(|_, cx| asking(cx)).is_some());
    assert_eq!(cx.quit_answer(), None, "the system waits");
    press(cx, &["escape"]);
    assert_eq!(cx.quit_answer(), Some(false));

    assert!(!cx.simulate_quit_request());
    cx.run_until_parked();
    press(cx, &["right", "enter"]);
    assert_eq!((cx.quit_answer(), cx.windows().len()), (Some(true), 0));
}

#[gpui::test]
fn quit_asks_about_unsaved_changes_and_only_then(cx: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = test_app::open(cx, None) else { return };
    cx.update(|_, cx| install(cx));
    cx.simulate_keystrokes("cmd-q");
    assert!(cx.update(|_, cx| asking(cx)).is_none(), "nothing to lose");

    change(&viewport, cx);
    cx.simulate_keystrokes("cmd-q");
    let (question, choices) = cx.update(|_, cx| asking(cx)).expect("asks first");
    assert!(question.starts_with("Save changes to"), "{question}");
    assert_eq!(choices, ["Save", "Don't save", "Cancel"]);
}

#[gpui::test]
fn a_second_way_to_quit_keeps_the_open_question_and_the_system_waiting(cx: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = test_app::open(cx, None) else { return };
    cx.update(|_, cx| install(cx));
    change(&viewport, cx);
    for dock_first in [true, false] {
        for dock in [dock_first, !dock_first, true] {
            if dock {
                assert!(!cx.simulate_quit_request());
            } else {
                cx.simulate_keystrokes("cmd-q");
            }
            cx.run_until_parked();
        }
        assert!(cx.update(|_, cx| asking(cx)).is_some());
        assert_eq!(cx.quit_answer(), None, "dock first: {dock_first}");
        press(cx, &["escape"]);
        assert_eq!(cx.quit_answer(), Some(false));
        assert!(cx.update(|_, cx| asking(cx)).is_none());
    }
    cx.simulate_keystrokes("cmd-q");
    assert!(!cx.simulate_quit_request());
    cx.run_until_parked();
    press(cx, &["right", "enter"]);
    assert_eq!((cx.quit_answer(), cx.windows().len()), (Some(true), 0));
}

#[gpui::test]
fn a_file_opened_while_quit_asks_waits_for_that_answer(cx: &mut TestAppContext) {
    let Some((files, viewport, cx)) = test_app::open(cx, None) else { return };
    cx.update(|_, cx| install(cx));
    let dir = std::env::temp_dir().join(format!("funda-held-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let other = dir.join("Lid.funda");
    files::write(&other, &files::new_document(), None).unwrap();
    change(&viewport, cx);
    assert!(!cx.simulate_quit_request());
    cx.run_until_parked();
    let close = cx.update(|_, cx| asking(cx)).expect("asks first");

    cx.update(|window, cx| files::drop::open_paths(vec![other.clone()], window, cx));
    cx.run_until_parked();
    assert_eq!((cx.update(|_, cx| asking(cx)), cx.quit_answer()), (Some(close), None));

    press(cx, &["escape"]);
    assert_eq!(cx.quit_answer(), Some(false));
    let next = cx.update(|_, cx| asking(cx)).map(|(q, _)| q.to_string());
    assert_eq!(next.as_deref(), Some("Discard unsaved changes and open Lid.funda?"));
    press(cx, &["escape"]);
    assert!(cx.update(|_, cx| !files.read(cx).is_at(&other)));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn gpui_knows_the_window_menu_by_its_name_in_every_language() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let gpui = std::fs::read_to_string(root.join("../../third_party/gpui/gpui-pre-macos/src/platform.rs")).unwrap();
    let mut seen = 0;
    for file in std::fs::read_dir(root.join("src/i18n/locales")).unwrap() {
        let path = file.unwrap().path();
        let texts: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let name = texts["menu.window"].as_str().unwrap();
        assert!(gpui.contains(&format!("\"{name}\"")), "{name} of {}", path.display());
        seen += 1;
    }
    assert!(seen >= 6);
}
