use gpui::{KeyContext, TestAppContext};
use serde_json::json;
use std::prelude::v1::test;

use super::keys_reach;

#[test]
fn tab_walks_an_extrudes_profiles_past_the_roots_own_tab() {
    let mut app = TestAppContext::single();
    let mut doc = crate::files::new_document();
    let rect =
        |w: f64, x: f64| json!({"id": format!("r{w}"), "type": "rectangle", "width": w, "height": w, "x": x, "y": 0});
    let sketch = json!({"id": "s1", "type": "sketch", "plane": "XY", "entities": [rect(5., 0.), rect(20., 50.)]});
    doc.insert("features".into(), json!([sketch]));
    let Some((v, _, cx)) = crate::shell::regions::tests::with_bodies(&mut app, doc, vec![]) else { return };
    cx.update(|window, cx| crate::commands::run("extrude", window, cx));
    cx.run_until_parked();
    let picked = |cx: &mut gpui::VisualTestContext| {
        let regions = cx.read(|cx| v.read(cx).doc().unwrap()["features"][1]["regions"].clone());
        regions.as_array().map_or(vec![], |r| r.iter().map(|p| p.to_string()).collect())
    };
    assert_eq!(picked(cx), Vec::<String>::new());
    cx.simulate_keystrokes("tab space");
    let large = picked(cx);
    assert_eq!(large.len(), 1, "{large:?}");
    cx.simulate_keystrokes("space");
    assert_eq!(picked(cx), large, "a Space in the value box is typed");
    cx.simulate_keystrokes("tab space");
    assert_eq!(picked(cx).len(), 2, "after {large:?}");
}

fn stack(names: &[&str]) -> Vec<KeyContext> {
    names.iter().map(|n| KeyContext::parse(n).expect("a context")).collect()
}

#[test]
fn the_popup_takes_its_keys_from_the_view_and_from_its_own_field() {
    assert!(keys_reach(false, &stack(&["Shell", "Viewport"])));
    assert!(keys_reach(true, &stack(&["Shell", "Input"])));
}

#[test]
fn a_dialog_or_another_field_keeps_its_own_tab_enter_and_esc() {
    assert!(!keys_reach(false, &stack(&["Shell", crate::commands::MODAL])));
    assert!(!keys_reach(false, &stack(&["Shell", "Parameters", "Input"])));
}
