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

#[test]
fn the_sheet_lists_the_keys_of_the_focused_view_between_the_mouse_and_the_fixed_ones() {
    let mut app = TestAppContext::single();
    let cx = shortcuts(&mut app);
    let groups = cx.read(|cx| {
        let (rows, problems) = crate::commands::rows(cx);
        super::groups(&rows, &problems, &[], &[])
    });
    let names: Vec<_> = groups.iter().map(|g| g.name).collect();
    let at = names.iter().position(|n| *n == "shortcuts.group.focus").expect("the group is there");
    assert_eq!((names[at - 1], names[at + 1]), ("shortcuts.group.mouse", "shortcuts.group.always"));
    let keys: Vec<_> = groups[at].rows.iter().map(|r| r.key.to_string()).collect();
    assert_eq!(keys, ["] / [", "Shift+] / Shift+[", "Enter", "Space", "Esc"]);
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

fn tab_to(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    (0..200).any(|_| {
        key(cx, "tab");
        focused_is(cx, selector)
    })
}

fn asking(cx: &mut VisualTestContext) -> bool {
    cx.read(|cx| crate::overlay::asking(cx).is_some())
}

#[test]
fn tab_stays_in_the_question_over_preferences() {
    use crate::prefs::{open_at, view as prefs, Page};
    let mut app = TestAppContext::single();
    let cx = shortcuts(&mut app);
    cx.update(|window, _| window.activate_window());
    cx.update(super::toggle);
    let id = "custom-tab-question-ember";
    let (mut theme, _) =
        crate::theme::custom::parse(r##"{"--accent": "#f0982d"}"##, "Ember.json", &[]).expect("a theme");
    theme.id = id.into();
    cx.update(|window, cx| {
        crate::theme::init(crate::theme::Settings::default(), vec![theme], cx);
        crate::prefs::set_theme(cx, |s| s.choice = id.into());
        open_at(Page::Appearance, window, cx);
    });
    cx.run_until_parked();
    let present =
        |cx: &mut VisualTestContext| cx.read(|cx| crate::theme::state(cx).custom().iter().any(|c| c.id == id));
    assert!(tab_to(cx, "theme-remove"));

    // Remove, then Cancel, which Enter and Space press at first.
    for keys in [&["tab", "shift-tab", "tab", "tab", "enter"][..], &["tab", "tab", "space"], &["tab", "escape"]] {
        key(cx, "enter");
        assert!(asking(cx));
        let question = cx.update(|window, cx| window.focused(cx));
        let (last, walk) = keys.split_last().unwrap();
        for k in walk {
            key(cx, k);
            assert_eq!((asking(cx), cx.update(|window, cx| window.focused(cx))), (true, question.clone()), "{keys:?}");
        }
        key(cx, last);
        assert_eq!((asking(cx), present(cx)), (false, true), "{keys:?}");
        assert!(cx.read(|cx| prefs(cx).is_some()), "{keys:?} left Preferences open");
        assert!(focused_is(cx, "theme-remove"), "{keys:?} gave the keys back");
    }

    key(cx, "enter");
    key(cx, "tab");
    key(cx, "enter");
    assert_eq!((asking(cx), present(cx), cx.read(|cx| prefs(cx).is_some())), (false, false, true));
}

#[test]
fn tab_stays_in_the_question_over_the_shortcuts() {
    let mut app = TestAppContext::single();
    let cx = shortcuts(&mut app);
    cx.update(|window, _| window.activate_window());
    let (chip, _) = chip(cx);
    assert!(tab_to(cx, chip));
    key(cx, "enter");
    key(cx, "ctrl-shift-y");
    assert_eq!(changed(cx), 1);
    assert!(tab_to(cx, "sc-reset-all"));
    for last in ["enter", "escape"] {
        key(cx, "enter");
        assert!(asking(cx));
        for _ in 0..4 {
            key(cx, "tab");
            assert!(asking(cx));
        }
        key(cx, last);
        assert_eq!((asking(cx), capturing(cx), changed(cx)), (false, None, 1), "{last}");
        assert!(cx.read(|cx| super::view(cx).is_some()));
        assert!(focused_is(cx, "sc-reset-all"), "{last}");
    }
    key(cx, "enter");
    key(cx, "shift-tab");
    key(cx, "enter");
    assert_eq!((asking(cx), changed(cx)), (false, 0));
}

#[test]
fn a_plugins_commands_are_a_group_of_their_own_which_resets_alone() {
    let mut app = TestAppContext::single();
    let cx = shortcuts(&mut app);
    let _stop = cx.update(|_, cx| crate::plugins::run_probe(&[("probe.count", "B")], cx));
    let (extrude, _) = chip(cx);
    click(extrude, cx);
    cx.simulate_keystrokes("ctrl-shift-y");
    cx.run_until_parked();

    let group = |cx: &mut VisualTestContext| {
        let groups = cx.read(|cx| {
            let (rows, problems) = crate::commands::rows(cx);
            super::groups(&rows, &problems, &crate::commands::user_keys(cx), &[])
        });
        let at = groups.iter().position(|g| g.plugin.is_some()).expect("the plugin's group");
        (at, groups[at].clone())
    };
    let (at, own) = group(cx);
    assert_eq!((own.title().as_str(), own.rows.len()), ("Probe", 1));
    assert_eq!((own.rows[0].key.as_str(), own.rows[0].changed), ("", false));
    assert!(own.rows[0].note.as_ref().is_some_and(|n| n.starts_with("B ")), "{:?}", own.rows[0].note);

    let (chip, pane) = ("sc-key:Test.Probe.probe.count|plugin", cx.debug_bounds("sc-pane").unwrap());
    let down = cx.debug_bounds(chip).expect("the command's key").center().y - pane.center().y;
    cx.update(|window, cx| {
        let scroll = &super::view(cx).unwrap().read(cx).scroll;
        scroll.set_offset(scroll.offset() - point(px(0.), down));
        window.refresh();
    });
    cx.run_until_parked();
    click(chip, cx);
    assert_eq!(capturing(cx).as_deref(), Some("Test.Probe.probe.count|plugin"));
    cx.simulate_keystrokes("ctrl-shift-j");
    cx.run_until_parked();
    let (_, own) = group(cx);
    assert_eq!((own.rows[0].key.clone(), own.rows[0].changed), (crate::commands::keys::shown("Ctrl+Shift+J"), true));
    assert_eq!(own.rows[0].note, None);

    click(format!("sc-reset-group-{at}").leak(), cx);
    let (title, _) = cx.read(crate::overlay::asking).expect("a question");
    assert!(title.contains("Probe"), "{title}");
    cx.update(|window, cx| {
        crate::overlay::press(window, cx, "left");
        crate::overlay::press(window, cx, "enter");
    });
    cx.run_until_parked();
    assert_eq!(changed(cx), 1, "Extrude keeps its key");
    assert!(!group(cx).1.rows[0].changed);
}

#[test]
fn plugins_with_the_same_name_reset_independently() {
    use crate::commands::keys::{OfPlugin, Shortcut};
    let row = |id: &str, action| {
        Shortcut::of_plugin(action, "Count", OfPlugin { id: id.into(), name: "Probe".into(), wants: None })
    };
    let rows = [row("A", "A.count"), row("B", "B.count")];
    let groups = super::plugin_groups(&rows, &[]);
    assert_eq!(groups.len(), 2);
    for (group, row) in groups.iter().zip(&rows) {
        assert_eq!(group.rows.len(), 1);
        assert_eq!(group.rows[0].id.as_ref(), Some(&row.id));
    }
    assert_ne!(groups[0].title(), groups[1].title());
}
