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
