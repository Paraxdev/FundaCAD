use gpui::{point, px, AppContext as _, Modifiers, TestAppContext, VisualTestContext};

use crate::shell::Shell;
use crate::ui::reach::focused_is;
use crate::viewport::Viewport;

fn shortcuts(app: &mut TestAppContext) -> &mut VisualTestContext {
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::ui::reach::init(cx);
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        crate::theme::kit::bind(cx);
        crate::overlay::init(cx);
        crate::prefs::install(cx);
        crate::commands::bind(cx);
    });
    let view = app.update(|cx| cx.new(|_| Viewport::new()));
    let (_, cx) = app.add_window_view(|window, cx| {
        let shell = cx.new(|cx| Shell::new(view, crate::document::Document::named("a".into()), window, cx));
        gpui_kit::base::Root::new(shell, window, cx)
    });
    cx.simulate_resize(gpui::size(px(1440.), px(2400.)));
    cx.update(super::toggle);
    cx.run_until_parked();
    cx
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    let b = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(b.center(), Modifiers::default());
    cx.run_until_parked();
}

fn capturing(cx: &mut VisualTestContext) -> Option<String> {
    cx.read(|cx| super::view(cx).and_then(|v| v.read(cx).capturing.clone()))
}

fn query(cx: &mut VisualTestContext) -> String {
    cx.read(|cx| super::view(cx).map(|v| v.read(cx).query(cx)).unwrap_or_default())
}

fn changed(cx: &mut VisualTestContext) -> usize {
    cx.read(|cx| crate::commands::user_keys(cx).len())
}

/// Extrude's key chip in the model group, and the id of its row.
fn chip(cx: &mut VisualTestContext) -> (&'static str, String) {
    let id = cx.read(|cx| {
        let (rows, _) = crate::commands::rows(cx);
        rows.iter().find(|r| r.id.starts_with("extrude|")).expect("a row").id.clone()
    });
    (format!("sc-key:{id}").leak(), id)
}

#[test]
fn a_click_on_the_search_box_or_beside_the_row_ends_the_key_capture() {
    let mut app = TestAppContext::single();
    let cx = shortcuts(&mut app);
    let (key, id) = chip(cx);
    click(key, cx);
    assert_eq!(capturing(cx).as_deref(), Some(id.as_str()));
    click("sc-search", cx);
    assert_eq!(capturing(cx), None);
    cx.simulate_input("ex");
    assert_eq!((query(cx).as_str(), changed(cx)), ("ex", 0));

    click(key, cx);
    let pane = cx.debug_bounds("sc-pane").unwrap();
    cx.simulate_click(pane.origin + point(px(3.), px(3.)), Modifiers::default());
    cx.run_until_parked();
    assert_eq!(capturing(cx), None);

    click(key, cx);
    cx.simulate_keystrokes("ctrl-shift-y");
    cx.run_until_parked();
    assert_eq!((capturing(cx), changed(cx)), (None, 1), "a chip still takes the next key");
}

#[test]
fn the_window_opens_ready_to_search_and_escape_clears_then_closes() {
    let mut app = TestAppContext::single();
    let cx = shortcuts(&mut app);
    cx.simulate_input("ex");
    assert_eq!(query(cx), "ex");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(query(cx), "");
    cx.simulate_input("z");
    assert_eq!(query(cx), "z", "the box keeps the caret");
    cx.simulate_keystrokes("escape");
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.read(|cx| super::view(cx).is_none()));
}

#[test]
fn reset_all_asks_first_and_says_it_was_done() {
    let mut app = TestAppContext::single();
    let cx = shortcuts(&mut app);
    let (key, _) = chip(cx);
    click(key, cx);
    cx.simulate_keystrokes("ctrl-shift-y");
    cx.run_until_parked();
    let before = cx.read(crate::commands::user_keys);
    assert!(!before.is_empty());
    click("sc-reset-all", cx);
    let (_, choices) = cx.read(crate::overlay::asking).expect("a question");
    assert_eq!(choices.len(), 2);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert_eq!(cx.read(crate::commands::user_keys), before);
    assert!(cx.read(|cx| super::view(cx).is_some()), "Escape answered the question only");
    click("sc-reset-all", cx);
    cx.update(|window, cx| {
        crate::overlay::press(window, cx, "left");
        crate::overlay::press(window, cx, "enter");
    });
    cx.run_until_parked();
    assert_eq!(changed(cx), 0);
    let said = crate::i18n::t("shortcuts.resetPage.done");
    assert!(cx.read(crate::overlay::toasts).iter().any(|m| m.as_ref() == said));
}

fn key(cx: &mut VisualTestContext, name: &'static str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.simulate_keystrokes(name);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse(name).unwrap() });
    cx.run_until_parked();
}

#[test]
fn a_key_is_changed_without_the_mouse_and_the_focus_returns_to_it() {
    let mut app = TestAppContext::single();
    let cx = shortcuts(&mut app);
    cx.update(|window, _| window.activate_window());
    let (chip, id) = chip(cx);
    let panel = cx.read(|cx| super::view(cx).unwrap().read(cx).focus.clone());
    let reached = (0..200).any(|_| {
        key(cx, "tab");
        assert!(cx.update(|window, cx| panel.contains_focused(window, cx)));
        focused_is(cx, chip)
    });
    assert!(reached);
    key(cx, "enter");
    assert_eq!(capturing(cx).as_deref(), Some(id.as_str()));
    key(cx, "ctrl-shift-y");
    assert_eq!((capturing(cx), changed(cx)), (None, 1));
    assert!(focused_is(cx, chip));
    key(cx, "space");
    assert_eq!(capturing(cx).as_deref(), Some(id.as_str()));
    key(cx, "escape");
    assert_eq!((capturing(cx), changed(cx)), (None, 1));
    assert!(focused_is(cx, chip));
}

#[test]
fn tab_scrolls_the_shortcuts_to_the_key_it_reaches() {
    let mut app = TestAppContext::single();
    let cx = shortcuts(&mut app);
    cx.simulate_resize(gpui::size(px(1280.), px(800.)));
    cx.update(|window, _| window.activate_window());
    let (chip, _) = chip(cx);
    let pane = cx.read(|cx| super::view(cx).unwrap().read(cx).scroll.clone());
    let reached = (0..200).any(|_| {
        key(cx, "tab");
        focused_is(cx, chip)
    });
    assert!(reached);
    for _ in 0..12 {
        key(cx, "tab");
    }
    assert!(pane.offset().y < px(0.), "{:?} of {:?}", pane.offset(), pane.max_offset());
}

#[test]
fn a_key_capture_hears_tab_and_says_what_holds_it() {
    let mut app = TestAppContext::single();
    let cx = shortcuts(&mut app);
    cx.update(|window, _| window.activate_window());
    let (chip, id) = chip(cx);
    click(chip, cx);
    assert_eq!(capturing(cx).as_deref(), Some(id.as_str()));
    key(cx, "tab");
    let refused = cx.read(|cx| super::view(cx).unwrap().read(cx).pending.as_ref().map(|p| p.id.clone()));
    assert_eq!((capturing(cx), refused, changed(cx)), (None, Some(id), 0));
    assert!(focused_is(cx, chip));
}

#[test]
fn the_mouse_rows_follow_the_preset_and_the_radial_trigger() {
    use crate::plugins::navigation::table::{table_for, Preset, RadialDrag};
    let shown = |preset, radial, drag| {
        let groups = super::groups(&[], &[], &[], &table_for(preset, radial, drag).0);
        let mouse = groups.into_iter().find(|g| g.name == "shortcuts.group.mouse").unwrap();
        mouse.rows.into_iter().map(|r| format!("{}: {}", r.key, r.label)).collect::<Vec<_>>()
    };
    let with = |drags: &[&str]| {
        let mut all: Vec<String> = drags.iter().map(|s| s.to_string()).collect();
        all.extend([
            "Wheel: Zoom".to_string(),
            "Left drag: Box select (see Always, below)".to_string(),
            "Left click: Select a body, then a face on it (pause over it to light the face up first)".to_string(),
        ]);
        all
    };
    assert_eq!(
        shown(Preset::Right, false, RadialDrag::AltRight),
        with(&["Right drag: Orbit", "Shift+right drag: Pan", "Middle drag: Pan"])
    );
    assert_eq!(
        shown(Preset::MiddleShift, true, RadialDrag::Right),
        with(&[
            "Middle drag: Orbit",
            "Shift+middle drag: Pan",
            "Ctrl+middle drag: Zoom",
            "Right drag: The radial menu"
        ])
    );
    assert_eq!(
        shown(Preset::MiddleCtrl, false, RadialDrag::Right),
        with(&["Middle drag: Orbit", "Ctrl+middle drag: Pan", "Shift+middle drag: Zoom"])
    );
    assert_eq!(
        shown(Preset::AltLeft, true, RadialDrag::AltRight),
        with(&[
            "Alt+left drag: Orbit",
            "Right drag: Orbit",
            "Shift+Alt+left drag: Pan",
            "Shift+right drag: Pan",
            "Middle drag: Pan",
            "Ctrl+Alt+left drag: Zoom",
            "Alt+right drag: The radial menu",
        ])
    );
}
