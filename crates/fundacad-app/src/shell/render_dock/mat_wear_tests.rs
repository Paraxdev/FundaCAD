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
    assert!(!drawn("rd-val-wearAmount", cx), "folded while it does nothing");
    click("rd-sec-wear", cx);
    assert!(drawn("rd-val-wearAmount", cx) && drawn("rd-val-dirtAmount", cx));
    for hidden in ["rd-val-wearWidth", "rd-val-wearMetalness", "rd-val-wearRoughness"] {
        assert!(!drawn(hidden, cx), "{hidden} waits for an amount");
    }
    typed("rd-val-dirtAmount", "0.3", cx);
    assert!(drawn("rd-val-wearWidth", cx) && !drawn("rd-val-wearMetalness", cx));
    typed("rd-val-wearAmount", "0.6", cx);
    typed("rd-val-wearWidth", "2.5", cx);
    typed("rd-val-wearRoughness", "0.7", cx);
    let want = json!({"id": "m-a", "name": "A", "color": "#336699",
        "dirtAmount": 0.3, "wearAmount": 0.6, "wearWidth": 2.5, "wearRoughness": 0.7});
    assert_eq!(entry(&vp, cx), want);
    typed("rd-val-wearAmount", "0", cx);
    typed("rd-val-dirtAmount", "0", cx);
    assert!(!drawn("rd-val-wearWidth", cx));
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
        "rd-val-wearAmount",
        "rd-val-wearWidth",
        "rd-val-wearBreakup",
        "rd-val-wearMetalness",
        "rd-val-wearRoughness",
        "rd-val-dirtAmount",
    ] {
        drag(name, 85.0, 70.0, cx);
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
    for name in ["rd-val-wearAmount", "rd-val-roughness"] {
        drag(name, 85.0, 70.0, cx);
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

#[gpui::test]
fn a_reach_past_the_slider_s_end_stays_when_its_knob_is_clicked(app: &mut TestAppContext) {
    let Some((_files, vp, cx)) = test_app::open(app, None) else { return };
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(3000.)));
    let start = json!({"id": "m-a", "name": "A", "color": "#336699", "subsurfaceWeight": 0.5,
        "subsurfaceRadius": [2.5, 0.4, 0.2]});
    let mut doc = crate::files::new_document();
    doc.insert("materials".into(), json!([start.clone()]));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    cx.update(|window, cx| crate::commands::run("materials", window, cx));
    cx.run_until_parked();
    click("rd-mat-m-a", cx);
    if cx.debug_bounds("rd-mat-reach").is_none() {
        click("rd-sec-subsurface", cx);
    }
    click("rd-mat-reach", cx);
    let track = cx.debug_bounds("rd-mat-subsurfaceRadiusR").expect("the red reach is drawn");
    let press = |x, cx: &mut VisualTestContext| {
        cx.simulate_click(gpui::point(x, track.center().y), Modifiers::none());
        cx.run_until_parked();
    };
    press(track.right() - gpui::px(0.5), cx);
    assert_eq!(entry(&vp, cx), start);
    press(track.center().x, cx);
    assert_ne!(entry(&vp, cx)["subsurfaceRadius"], start["subsurfaceRadius"]);
}

#[gpui::test]
fn the_finer_settings_write_the_material_each_as_one_undo_step(app: &mut TestAppContext) {
    let Some((_files, vp, cx)) = test_app::open(app, None) else { return };
    cx.simulate_resize(gpui::size(gpui::px(1440.), gpui::px(3000.)));
    let start = json!({"id": "m-a", "name": "A", "color": "#336699"});
    let mut doc = crate::files::new_document();
    doc.insert("materials".into(), json!([start.clone()]));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    cx.update(|window, cx| crate::commands::run("materials", window, cx));
    cx.run_until_parked();
    click("rd-mat-m-a", cx);
    let undo = if cfg!(target_os = "macos") { "cmd-z" } else { "ctrl-z" };
    let drawn = |name: &'static str, cx: &mut VisualTestContext| cx.debug_bounds(name).is_some();
    assert!(!drawn("rd-val-specular", cx), "folded while nothing is changed");
    for section in ["rd-sec-glass", "rd-sec-subsurface", "rd-sec-highlight", "rd-sec-sheen"] {
        click(section, cx);
    }

    click("rd-mat-thinWall", cx);
    assert_eq!(entry(&vp, cx)["thinWalled"], json!(true));
    cx.simulate_keystrokes(undo);
    cx.run_until_parked();
    assert_eq!(entry(&vp, cx), start);

    assert!(!drawn("rd-val-subsurfaceRadiusG", cx));
    click("rd-mat-reach", cx);
    typed("rd-val-subsurfaceRadiusG", "0.6", cx);
    assert_eq!(entry(&vp, cx)["subsurfaceRadius"], json!([1, 0.6, 0.1]));
    click("rd-mat-reach", cx);
    assert!(!drawn("rd-val-subsurfaceRadiusG", cx));
    cx.simulate_keystrokes(undo);
    cx.run_until_parked();

    click("rd-soft-jade", cx);
    let jade = entry(&vp, cx);
    assert_eq!((&jade["color"], &jade["subsurfaceScale"]), (&json!("#6fb58a"), &json!(2)));
    cx.simulate_keystrokes(undo);
    cx.run_until_parked();
    assert_eq!(entry(&vp, cx), start, "a pick is one step");

    click("rd-ior-diamond", cx);
    assert_eq!(entry(&vp, cx)["ior"], json!(2.42));
    click("rd-ior-water", cx);
    assert_eq!(entry(&vp, cx)["ior"], json!(1.33));
    for want in [json!(2.42), Value::Null] {
        cx.simulate_keystrokes(undo);
        cx.run_until_parked();
        assert_eq!(entry(&vp, cx)["ior"], want, "each pick is a step of its own");
    }

    typed("rd-val-specular", "0.4", cx);
    typed("rd-val-anisotropyRotation", "45", cx);
    typed("rd-val-sheen", "0.5", cx);
    let want = json!({"id": "m-a", "name": "A", "color": "#336699",
        "specularIntensity": 0.4, "anisotropyRotation": 45, "sheen": 0.5});
    assert_eq!(entry(&vp, cx), want);
}
