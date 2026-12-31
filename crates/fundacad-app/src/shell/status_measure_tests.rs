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

#[gpui::test]
fn on_a_phone_the_size_stands_clear_of_the_rails_labels(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let mut doc = crate::files::new_document();
    doc.insert(
        "features".into(),
        json!([{"id": "f1", "type": "box", "length": 56.034, "width": 38.519, "height": 12.125}]),
    );
    doc.insert("bodyIds".into(), json!({"f1:0": "body1"}));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let shown = v.clone();
    wait("the body", cx, |cx| shown.read(cx).shows_model() && !shown.read(cx).bodies().is_empty());
    v.update(cx, |v, cx| v.set_selection(vec![Pick::Body { body: "body1".into() }], cx));
    let read = v.clone();
    wait("the size", cx, |cx| read.read(cx).quick_readout().is_some());
    let line_at = |cx: &mut gpui::VisualTestContext, w: f32, h: f32| {
        cx.simulate_resize(gpui::size(px(w), px(h)));
        for _ in 0..6 {
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
        }
        let line = cx.debug_bounds("quick-measure").expect("the line");
        let column = cx.debug_bounds("view-controls").expect("the column");
        assert!(!line.intersects(&column) && line.right() <= px(w), "{w}x{h}: {line:?} {column:?}");
        line
    };
    line_at(cx, 360., 560.);
    let body = line_at(cx, 390., 844.);
    let face = Pick::Face { body: "body1".into(), face: 0, point: [0.; 3], normal: [0., 0., 1.] };
    v.update(cx, |v, cx| v.set_selection(vec![face], cx));
    let read = v.clone();
    wait("the area", cx, |cx| read.read(cx).quick_readout().is_some_and(|(_, value)| value.contains('²')));
    let line = line_at(cx, 390., 844.);
    // The label of Measure, the lowest in the rail, ends at 125 in a still of the phone window.
    assert!(line.left() > px(130.) && line.left() > body.left(), "{line:?}");
}
