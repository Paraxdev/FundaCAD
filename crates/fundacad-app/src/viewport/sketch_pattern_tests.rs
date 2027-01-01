use gpui::{point, px, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::polish_tests::{click, click_on, editor, features, keys, read, run, sketch_on_xy, View};
use crate::shell::test_app::open;
use crate::sketch::Tool;

fn cross(cx: &mut VisualTestContext) {
    let at = cx.debug_bounds("pattern:pattern1:cancel").expect("the box shows its cross").center();
    click(cx, at);
}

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
fn the_cross_on_a_fresh_pattern_drops_it(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let before = features(&v, cx);
    for (id, x, y) in [("boltCircle", -13.0, 8.0), ("gridHoles", 9.0, -11.0), ("hexHoles", 4.0, 6.0)] {
        run(cx, id);
        click_on(&v, cx, x, y);
        assert!(editor(&v, cx, |e| e.pattern.is_some()), "{id}");
        cross(cx);
        assert_eq!(editor(&v, cx, |e| (e.pattern.is_none(), e.patterns.len(), e.tool)), (true, 0, Tool::Select));
        assert_eq!(features(&v, cx), before, "{id}");
    }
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
fn the_cross_on_an_edited_pattern_puts_its_values_back(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let kept = edited(&v, cx);
    let before = features(&v, cx);
    cx.update(|_, cx| v.update(cx, |v, _| v.sketch.as_mut().unwrap().pattern.as_mut().unwrap().set("count", 9.)));
    cross(cx);
    assert_eq!(editor(&v, cx, |e| (e.pattern.is_none(), e.patterns.clone())), (true, kept));
    assert_eq!(features(&v, cx), before);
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

/// A line with its length set and the place of that label, beside a placed bolt circle opened again by its badge.
fn edited_beside_a_length(v: &View, cx: &mut VisualTestContext) -> (Vec<Value>, Point<Pixels>) {
    sketch_on_xy(v, cx);
    keys(cx, "l");
    click_on(v, cx, -30.0, -12.0);
    click_on(v, cx, 3.0, 10.0);
    keys(cx, "escape d");
    let line = editor(v, cx, |e| e.entities[0].clone());
    let half = |a: &str, b: &str| (line[a].as_f64().unwrap() + line[b].as_f64().unwrap()) / 2.0;
    click_on(v, cx, half("x1", "x2"), half("y1", "y2"));
    keys(cx, "3 0 enter");
    run(cx, "boltCircle");
    click_on(v, cx, 22.0, -10.0);
    keys(cx, "enter");
    let kept = editor(v, cx, |e| e.patterns.clone());
    click_on(v, cx, kept[0]["cx"].as_f64().unwrap(), kept[0]["cy"].as_f64().unwrap());
    assert!(editor(v, cx, |e| e.pattern.is_some() && e.patterns.is_empty()));
    let c = read(v, cx, |v| v.placed_dims()[0].pill.c);
    (kept, point(px(c.x as f32), px(c.y as f32)))
}

#[gpui::test]
fn an_opened_pattern_stays_in_the_document_when_something_else_is_saved(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let (kept, label) = edited_beside_a_length(&v, cx);
    let before = features(&v, cx);
    let to = label - point(px(20.), px(35.));
    cx.simulate_mouse_move(label, None, Modifiers::none());
    cx.simulate_mouse_down(label, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let after = features(&v, cx);
    assert_ne!(after, before, "the label has a new place");
    assert_eq!(after[0]["patterns"], json!(kept));
    keys(cx, "escape");
    assert_eq!(editor(&v, cx, |e| e.patterns.clone()), kept);
    run(cx, "finish-sketch");
    assert_eq!(features(&v, cx), after);
}

#[gpui::test]
fn digits_for_an_open_length_stay_out_of_an_opened_pattern(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let (kept, label) = edited_beside_a_length(&v, cx);
    click(cx, label);
    keys(cx, "2 5");
    assert_eq!(read(&v, cx, |v| v.sketch_ui.typing.as_ref().map(|t| t.1.clone())), Some("25".into()));
    assert_eq!(editor(&v, cx, |e| e.pattern.as_ref().unwrap().pat["count"].clone()), kept[0]["count"]);
    keys(cx, "enter");
    assert_eq!(editor(&v, cx, |e| e.constraints.last().unwrap()["value"].as_f64()), Some(25.0));
}

#[gpui::test]
fn a_pattern_box_takes_the_decimal_mark_the_user_set(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    crate::i18n::speak("de");
    edited(&v, cx);
    let place = crate::sketch::pattern::fields("boltCircle").iter().position(|f| f.name == "diameter").unwrap();
    keys(cx, &vec!["tab"; place + 1].join(" "));
    keys(cx, "6 , 5");
    let now = |cx: &mut VisualTestContext| editor(&v, cx, |e| e.pattern.as_ref().unwrap().value("diameter"));
    assert_eq!(now(cx), Some(6.5));
    keys(cx, "backspace backspace backspace x");
    assert_eq!(now(cx), Some(6.0));
    let popup = cx.debug_bounds("pattern:pattern1:problem");
    crate::i18n::speak("en");
    assert!(popup.is_some(), "a box that is no number says so");
}

#[gpui::test]
fn a_refused_count_keeps_the_pattern_open_until_it_is_put_right(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let kept = edited(&v, cx);
    let before = features(&v, cx);
    let problem = |cx: &mut VisualTestContext| cx.debug_bounds("pattern:pattern1:problem").is_some();
    keys(cx, "5 0 0 0 0 enter");
    assert!(problem(cx) && editor(&v, cx, |e| e.pattern.is_some()), "Enter");
    let tick = cx.debug_bounds("pattern:pattern1:ok").expect("the box shows its tick").center();
    click(cx, tick);
    assert!(editor(&v, cx, |e| e.pattern.is_some()), "the tick");
    click_on(&v, cx, 30.0, -20.0);
    assert!(editor(&v, cx, |e| e.pattern.is_some()), "a click in the sketch");
    assert_eq!(features(&v, cx), before);
    keys(cx, "0");
    assert!(problem(cx), "no copies at all");
    keys(cx, "backspace 8 enter");
    assert!(editor(&v, cx, |e| e.pattern.is_none()));
    assert_eq!(editor(&v, cx, |e| e.patterns[0]["count"].as_f64()), Some(8.0));
    assert_ne!(json!(kept), json!(editor(&v, cx, |e| e.patterns.clone())));
}

#[gpui::test]
fn closing_the_sketch_on_a_refused_count_says_which_value_was_kept(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    edited(&v, cx);
    keys(cx, "5 0 0 0 0");
    let count = crate::sketch::pattern::fields("boltCircle")[0].label;
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish_sketch(cx)));
    cx.run_until_parked();
    let said = cx.update(|_, cx| crate::overlay::toasts(cx));
    let label = crate::i18n::t(count);
    assert!(said.iter().any(|s| s.contains(&label) && s.contains("keeps 5000")), "{said:?}");
}
