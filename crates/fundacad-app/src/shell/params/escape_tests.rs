use gpui::{px, Entity, Focusable as _, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{state, Key, ParamsPanel};
use crate::shell::test_app::open_shell;
use crate::theme::T_FAST;
use crate::viewport::Viewport;

const EXPR: &str = r#"param-field:Row("wall", Expr)"#;

pub(super) fn opened(
    app: &mut TestAppContext,
) -> Option<(Entity<Viewport>, Entity<ParamsPanel>, &mut VisualTestContext)> {
    let (_files, v, shell, cx) = open_shell(app, None)?;
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut doc = crate::files::new_document();
    doc.insert(
        "features".into(),
        json!([{"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0},
            {"id": "f2", "type": "move", "bodies": ["body1"], "dx": 7.0, "dy": -4.0, "dz": 3.0,
             "rx": 10.0, "ry": 20.0, "rz": 35.0}]),
    );
    doc.insert("paramDefs".into(), json!({"wall": {"expr": "2.5", "value": 2.5, "unit": "mm"}}));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    redraw(cx);
    let panel = cx.update(|_, cx| shell.read(cx).params.clone());
    cx.update(|_, cx| panel.update(cx, |p, cx| p.toggle(cx)));
    redraw(cx);
    Some((v, panel, cx))
}

pub(super) fn redraw(cx: &mut VisualTestContext) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
}

fn doc(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Value {
    cx.update(|_, cx| Value::Object(v.read(cx).doc().unwrap().clone()))
}

fn type_in(cx: &mut VisualTestContext, keys: &str) {
    let at = cx.debug_bounds(EXPR).expect("the row drawn").center();
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    redraw(cx);
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_keystrokes(keys);
    redraw(cx);
}

fn fade(cx: &mut VisualTestContext) {
    for _ in 0..6 {
        cx.executor().advance_clock(T_FAST);
        redraw(cx);
    }
}

#[gpui::test]
fn escape_drops_half_typed_row_text(app: &mut TestAppContext) {
    let Some((v, panel, cx)) = opened(app) else { return };
    let before = doc(&v, cx);
    let key = Key::Row("wall".into(), state::Col::Expr);
    type_in(cx, "7 1");
    let typed = cx.update(|window, cx| {
        let f = &panel.read(cx).fields[&key];
        (f.input.read(cx).value().to_string(), f.input.focus_handle(cx).is_focused(window))
    });
    assert_eq!(typed, ("71".to_string(), true));
    cx.simulate_keystrokes("escape");
    fade(cx);
    assert!(!cx.update(|_, cx| panel.read(cx).open));
    assert_eq!(doc(&v, cx), before);

    cx.update(|_, cx| panel.update(cx, |p, cx| p.toggle(cx)));
    fade(cx);
    assert_eq!(cx.update(|_, cx| panel.read(cx).fields[&key].input.read(cx).value().to_string()), "2.5");
    type_in(cx, "7 1 enter");
    assert_eq!(doc(&v, cx)["paramDefs"]["wall"]["expr"], json!("71"), "Enter still writes");
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(doc(&v, cx), before);
}

#[gpui::test]
fn f6_leaves_a_row_and_sets_what_was_typed(app: &mut TestAppContext) {
    let Some((v, panel, cx)) = opened(app) else { return };
    let key = Key::Row("wall".into(), state::Col::Expr);
    for (keys, typed, step) in [("7 1", "71", "f6"), ("4 . 5", "4.5", "shift-f6")] {
        type_in(cx, keys);
        cx.simulate_keystrokes(step);
        redraw(cx);
        let held = cx.update(|w, cx| panel.read(cx).fields[&key].input.focus_handle(cx).is_focused(w));
        assert_eq!((held, cx.debug_bounds("ring").is_some()), (false, true), "{step}");
        assert_eq!(doc(&v, cx)["paramDefs"]["wall"]["expr"], json!(typed), "{step}");
    }
}

#[gpui::test]
fn closing_with_the_caret_in_a_row_gives_the_keys_back(app: &mut TestAppContext) {
    let Some((_v, panel, cx)) = opened(app) else { return };
    type_in(cx, "7 1");
    cx.update(|_, cx| panel.update(cx, |p, cx| p.toggle(cx)));
    fade(cx);
    assert!(cx.debug_bounds(EXPR).is_none() && cx.debug_bounds("param-box-wall").is_some());
    cx.simulate_keystrokes("ctrl-shift-1");
    redraw(cx);
    assert!(cx.debug_bounds("param-box-wall").is_none(), "the key hides Items");
}
