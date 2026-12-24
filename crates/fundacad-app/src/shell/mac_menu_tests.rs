use gpui::{MenuItem, TestAppContext};
use serde_json::json;

use super::*;
use crate::overlay::asking;
use crate::shell::test_app;

#[test]
fn the_app_menu_offers_about_updates_preferences_and_quit() {
    let menus = menus();
    let names = menus[0].items.iter().map(|i| match i {
        MenuItem::Action { name, .. } => name.to_string(),
        _ => String::new(),
    });
    let names: Vec<_> = names.collect();
    let want = ["About FundaCAD 2", "Check for Updates…", "", "Preferences…", "", "Quit FundaCAD 2"];
    assert_eq!((menus.len(), names), (1, want.map(String::from).to_vec()));
}

#[gpui::test]
fn quit_asks_about_unsaved_changes_and_only_then(cx: &mut TestAppContext) {
    let Some((_files, viewport, cx)) = test_app::open(cx, None) else { return };
    cx.update(|_, cx| install(cx));
    cx.simulate_keystrokes("cmd-q");
    assert!(cx.update(|_, cx| asking(cx)).is_none(), "nothing to lose");

    cx.update(|_, cx| {
        let edit = |d: &mut fundacad_client::Doc| {
            d.insert("parameters".into(), json!({"width": 12.5}));
            Ok(())
        };
        viewport.update(cx, |v, cx| v.edit(edit, cx)).unwrap();
    });
    cx.run_until_parked();
    cx.simulate_keystrokes("cmd-q");
    let (question, choices) = cx.update(|_, cx| asking(cx)).expect("asks first");
    assert!(question.starts_with("Save changes to"), "{question}");
    assert_eq!(choices, ["Save", "Don't save", "Cancel"]);
}
