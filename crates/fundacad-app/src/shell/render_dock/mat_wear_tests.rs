use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use crate::shell::test_app;
use crate::viewport::Viewport;

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

fn typed(name: &'static str, keys: &str, cx: &mut VisualTestContext) {
    click(name, cx);
    for k in keys.chars() {
        cx.simulate_keystrokes(&k.to_string());
    }
    cx.simulate_keystrokes("enter");
    cx.run_until_parked();
}

fn entry(vp: &Entity<Viewport>, cx: &VisualTestContext) -> Value {
    cx.read(|cx| vp.read(cx).doc().unwrap()["materials"][0].clone())
}

#[gpui::test]
fn the_wear_section_opens_with_its_amount_and_writes_the_material(app: &mut TestAppContext) {
    let Some((_files, vp, cx)) = test_app::open(app, None) else { return };
    // Tall enough that the whole tab shows without scrolling.
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(2400.)));
    let mut doc = crate::files::new_document();
    doc.insert("materials".into(), json!([{"id": "m-a", "name": "A", "color": "#336699"}]));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    cx.update(|window, cx| crate::commands::run("materials", window, cx));
    cx.run_until_parked();
    click("rd-mat-m-a", cx);
    let drawn = |name: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(name).is_some();
    assert!(drawn("rd-val-wear-wearAmount", cx) && drawn("rd-val-wear-dirtAmount", cx));
    for hidden in ["rd-val-wear-wearWidth", "rd-val-wear-wearMetalness", "rd-val-wear-wearRoughness"] {
        assert!(!drawn(hidden, cx), "{hidden} waits for an amount");
    }
    typed("rd-val-wear-dirtAmount", "0.3", cx);
    assert!(drawn("rd-val-wear-wearWidth", cx) && !drawn("rd-val-wear-wearMetalness", cx));
    typed("rd-val-wear-wearAmount", "0.6", cx);
    typed("rd-val-wear-wearWidth", "2.5", cx);
    typed("rd-val-wear-wearRoughness", "0.7", cx);
    let want = json!({"id": "m-a", "name": "A", "color": "#336699",
        "dirtAmount": 0.3, "wearAmount": 0.6, "wearWidth": 2.5, "wearRoughness": 0.7});
    assert_eq!(entry(&vp, cx), want);
    typed("rd-val-wear-wearAmount", "0", cx);
    typed("rd-val-wear-dirtAmount", "0", cx);
    assert!(!drawn("rd-val-wear-wearWidth", cx));
    cx.simulate_keystrokes(if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" });
    cx.run_until_parked();
    assert_eq!(entry(&vp, cx)["dirtAmount"], json!(0.3), "one undo step per value");
}

fn drag(name: &'static str, from: f32, to: f32, cx: &mut VisualTestContext) {
    let v = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn"));
    // The track lies left of its value.
    let at = |dx: f32| gpui::point(v.origin.x - gpui::px(dx), v.center().y);
    cx.simulate_mouse_down(at(from), gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at((from + to) / 2.0), Some(gpui::MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_move(at(to), Some(gpui::MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(at(to), gpui::MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
fn each_drag_of_a_wear_slider_is_one_undo_step(app: &mut TestAppContext) {
    let Some((_files, vp, cx)) = test_app::open(app, None) else { return };
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(2400.)));
    let start = json!({"id": "m-a", "name": "A", "color": "#336699", "wearAmount": 0.05, "dirtAmount": 0.05});
    let mut doc = crate::files::new_document();
    doc.insert("materials".into(), json!([start.clone()]));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    cx.update(|window, cx| crate::commands::run("materials", window, cx));
    cx.run_until_parked();
    click("rd-mat-m-a", cx);
    let undo = if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" };
    for name in [
        "rd-val-wear-wearAmount",
        "rd-val-wear-wearWidth",
        "rd-val-wear-wearBreakup",
        "rd-val-wear-wearMetalness",
        "rd-val-wear-wearRoughness",
        "rd-val-wear-dirtAmount",
    ] {
        drag(name, 110.0, 80.0, cx);
        let first = entry(&vp, cx);
        drag(name, 60.0, 25.0, cx);
        let second = entry(&vp, cx);
        assert!(first != start && second != first, "{name}: {first} then {second}");
        for want in [&first, &start] {
            cx.simulate_keystrokes(undo);
            cx.run_until_parked();
            assert_eq!(&entry(&vp, cx), want, "{name}");
        }
    }
}

#[gpui::test]
fn a_typed_value_after_a_drag_is_an_undo_step_of_its_own(app: &mut TestAppContext) {
    let Some((_files, vp, cx)) = test_app::open(app, None) else { return };
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(2400.)));
    let start = json!({"id": "m-a", "name": "A", "color": "#336699", "wearAmount": 0.05});
    let mut doc = crate::files::new_document();
    doc.insert("materials".into(), json!([start.clone()]));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    cx.update(|window, cx| crate::commands::run("materials", window, cx));
    cx.run_until_parked();
    click("rd-mat-m-a", cx);
    let undo = if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" };
    for name in ["rd-val-wear-wearAmount", "rd-val-bsdf-roughness"] {
        drag(name, 110.0, 80.0, cx);
        let dragged = entry(&vp, cx);
        drag(name, 60.0, 40.0, cx);
        let again = entry(&vp, cx);
        typed(name, "0.93", cx);
        let last = entry(&vp, cx);
        assert!(dragged != start && again != dragged && last != again, "{name}: {dragged}, {again}, {last}");
        for want in [&again, &dragged, &start] {
            cx.simulate_keystrokes(undo);
            cx.run_until_parked();
            assert_eq!(&entry(&vp, cx), want, "{name}");
        }
    }
}
