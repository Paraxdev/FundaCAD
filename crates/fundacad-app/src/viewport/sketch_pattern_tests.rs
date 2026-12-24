use gpui::{TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::polish_tests::{click_on, editor, keys, read, run, sketch_on_xy, View};
use crate::shell::test_app::open;

/// Bolt Circle placed and kept, then opened again by its badge.
fn edited(v: &View, cx: &mut VisualTestContext) -> Vec<Value> {
    sketch_on_xy(v, cx);
    run(cx, "boltCircle");
    click_on(v, cx, -13.0, 8.0);
    keys(cx, "enter");
    let kept = editor(v, cx, |e| e.patterns.clone());
    assert_eq!(kept.len(), 1);
    let (x, y) = (kept[0]["cx"].as_f64().unwrap(), kept[0]["cy"].as_f64().unwrap());
    click_on(v, cx, x, y);
    assert!(editor(v, cx, |e| e.pattern.as_ref().is_some_and(|q| q.original.is_some())));
    kept
}

#[gpui::test]
fn esc_in_the_box_of_a_fresh_pattern_keeps_the_pattern(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    run(cx, "honeycomb");
    click_on(&v, cx, -13.0, 8.0);
    keys(cx, "escape");
    assert_eq!(editor(&v, cx, |e| (e.pattern.is_none(), e.patterns.len())), (true, 1));
}

#[gpui::test]
fn delete_on_a_pattern_opened_by_its_badge_removes_it_in_one_step(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let kept = edited(&v, cx);
    keys(cx, "delete");
    assert_eq!(editor(&v, cx, |e| (e.pattern.is_none(), e.patterns.len())), (true, 0));
    keys(cx, "ctrl-z");
    assert_eq!(editor(&v, cx, |e| e.patterns.clone()), kept);
}

#[gpui::test]
fn an_opened_pattern_takes_typed_digits_and_tab_in_its_boxes(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let kept = edited(&v, cx);
    let names: Vec<&str> = crate::sketch::pattern::fields("boltCircle").iter().map(|f| f.name).collect();
    keys(cx, "1 4");
    let mut want = kept[0].clone();
    want[names[0]] = json!(14.0);
    let pat = |cx: &mut VisualTestContext| editor(&v, cx, |e| e.pattern.as_ref().unwrap().pat.clone());
    assert!(crate::sketch::pattern::same(&pat(cx), &want), "{} != {want}", pat(cx));
    keys(cx, "tab 7");
    want[names[1]] = json!(7.0);
    assert!(crate::sketch::pattern::same(&pat(cx), &want), "{} != {want}", pat(cx));
    keys(cx, "backspace 9 enter");
    want[names[1]] = json!(9.0);
    assert!(read(&v, cx, |v| v.sketch.as_ref().unwrap().pattern.is_none()));
    assert!(crate::sketch::pattern::same(&editor(&v, cx, |e| e.patterns[0].clone()), &want));
}

#[gpui::test]
fn tab_opens_the_first_box_of_a_pattern_opened_by_its_badge(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    edited(&v, cx);
    keys(cx, "tab");
    let focused = cx.update(|window, cx| {
        let v = v.read(cx);
        let (_, inputs) = v.sketch_ui.pattern_fields.as_ref().unwrap();
        inputs.iter().map(|(_, i)| gpui::Focusable::focus_handle(i, cx).is_focused(window)).collect::<Vec<_>>()
    });
    assert!(focused[0] && !focused[1..].contains(&true), "{focused:?}");
}
