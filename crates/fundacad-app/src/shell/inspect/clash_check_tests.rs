use gpui::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use crate::selection::Pick;
use crate::viewport::inspecting::Card;
use crate::viewport::Viewport;

/// The shell with the Interference card open and no document, so a check only records what it would ask.
fn card(app: &mut TestAppContext) -> (Entity<Viewport>, &mut VisualTestContext) {
    app.executor().allow_parking();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::settings::init(cx);
        crate::i18n::init(cx);
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        crate::theme::kit::bind(cx);
        crate::overlay::init(cx);
        crate::prefs::install(cx);
        crate::commands::bind(cx);
        crate::diag::init(cx);
        crate::home::init(cx, false);
        crate::files::set_startup(cx, Vec::new());
    });
    let vp = app.new(|_| Viewport::new());
    let shown = vp.clone();
    let (_, cx) = app.add_window_view(|window, cx| {
        crate::shell::Shell::new(shown, crate::document::Document::named("clash".into()), window, cx)
    });
    cx.simulate_resize(gpui::size(gpui::px(1600.), gpui::px(1100.)));
    cx.update(|_, cx| vp.update(cx, |v, cx| v.open_card(Some(Card::Interference), cx)));
    cx.run_until_parked();
    (vp, cx)
}

fn press(cx: &mut VisualTestContext, selector: &'static str) {
    let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
    cx.simulate_click(at, Modifiers::none());
    cx.run_until_parked();
}

fn asked(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Option<Value> {
    cx.update(|_, cx| v.update(cx, |v, _| v.take_last_ask().map(|(_, f)| Value::Object(f))))
}

#[gpui::test]
fn changing_the_clearance_mode_or_gap_checks_again(app: &mut TestAppContext) {
    let (v, cx) = card(app);
    assert_eq!(asked(&v, cx), None);
    press(cx, "clearance");
    assert_eq!(asked(&v, cx), Some(json!({ "clearance": 0.2 })));
    press(cx, "gap:up");
    assert_eq!(asked(&v, cx), Some(json!({ "clearance": 0.25 })));
    press(cx, "gap:down");
    assert_eq!(asked(&v, cx), Some(json!({ "clearance": 0.2 })));
    press(cx, "clearance");
    assert_eq!(asked(&v, cx), Some(json!({})));
}

#[gpui::test]
fn check_looks_at_every_body_after_a_clash_row_selected_two(app: &mut TestAppContext) {
    let (v, cx) = card(app);
    let pair = ["body1", "body3"].map(|b| Pick::Body { body: b.into() }).to_vec();
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(pair, cx)));
    press(cx, "interference:check");
    assert_eq!(asked(&v, cx), Some(json!({})));
}
