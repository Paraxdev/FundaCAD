use gpui::{px, Modifiers, TestAppContext};
use serde_json::json;

use super::super::test_app::{open, wait};
use crate::selection::Pick;

#[gpui::test]
fn a_click_on_the_measured_line_copies_its_value(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), json!([{"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.5}]));
    doc.insert("bodyIds".into(), json!({"f1:0": "body1"}));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let shown = v.clone();
    wait("the body", cx, |cx| shown.read(cx).shows_model() && !shown.read(cx).bodies().is_empty());
    assert!(cx.debug_bounds("quick-measure").is_none(), "nothing is selected");
    v.update(cx, |v, cx| v.set_selection(vec![Pick::Body { body: "body1".into() }], cx));
    let read = v.clone();
    wait("the size", cx, |cx| read.read(cx).quick_readout().is_some());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let at = cx.debug_bounds("quick-measure").expect("the line").center();
    cx.simulate_click(at, Modifiers::none());
    let copied = cx.update(|_, cx| cx.read_from_clipboard()).and_then(|c| c.text());
    assert_eq!(copied.as_deref(), Some("30 × 18 × 12.5 mm"));
    assert_eq!(v.read_with(cx, |v, _| v.selection().picks.len()), 1, "the click is not one on the canvas");
}
