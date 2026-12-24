use gpui::{TestAppContext, VisualTestContext};

use super::{open_at, view, Page};
use crate::i18n::tr;
use crate::theme::custom;

const ID: &str = "custom-prefs-view-test-ember";

fn ask(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        let prefs = view(cx).expect("Preferences open");
        prefs.update(cx, |p, cx| p.ask_remove_theme(ID.into(), window, cx));
    });
    cx.run_until_parked();
}

#[test]
fn removing_a_theme_asks_first_and_cancel_keeps_it() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let (mut theme, _) = custom::parse(r##"{"--accent": "#f0982d"}"##, "Ember.json", &[]).expect("a theme");
    theme.id = ID.into();
    cx.update(|window, cx| {
        crate::theme::init(crate::theme::Settings::default(), vec![theme], cx);
        super::super::set_theme(cx, |s| s.choice = ID.into());
        open_at(Page::Appearance, window, cx);
    });
    let present =
        |cx: &mut VisualTestContext| cx.update(|_, cx| crate::theme::state(cx).custom().iter().any(|c| c.id == ID));

    ask(cx);
    let asked = cx.update(|_, cx| crate::overlay::asking(cx)).expect("a question");
    assert_eq!(asked.0.as_ref(), tr!("prefs.theme.removeTitle", name = "Ember"));
    cx.update(|window, cx| crate::overlay::press(window, cx, "escape"));
    cx.run_until_parked();
    assert!(present(cx));

    ask(cx);
    cx.update(|window, cx| crate::overlay::press(window, cx, "enter"));
    cx.run_until_parked();
    assert!(present(cx), "Enter on a destructive question is Cancel");

    ask(cx);
    cx.update(|window, cx| {
        crate::overlay::press(window, cx, "left");
        crate::overlay::press(window, cx, "enter");
    });
    cx.run_until_parked();
    assert!(!present(cx));
    assert_eq!(cx.update(|_, cx| crate::theme::state(cx).settings().choice.clone()), crate::theme::SYSTEM_ID);
}

#[test]
fn the_home_background_row_sets_the_setting_and_clears_an_old_error() {
    use crate::home::background::{self, Background};
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    cx.update(|window, cx| {
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        open_at(Page::Appearance, window, cx);
    });
    for b in [Background::Workspace, Background::Paper] {
        cx.update(|window, cx| {
            let prefs = view(cx).expect("Preferences open");
            prefs.update(cx, |p, cx| {
                p.home_image_error = Some("old".into());
                p.pick_home_background(b, window, cx);
                assert_eq!(p.home_image_error, None);
            });
        });
        assert_eq!(background::get(), b);
    }
}

struct Host;

impl gpui::Render for Host {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{ParentElement as _, Styled as _};
        gpui::div().size_full().children(view(cx))
    }
}

fn viewport_prefs(app: &mut TestAppContext) -> &mut VisualTestContext {
    app.update(|cx| crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx));
    let (_host, cx) = app.add_window_view(|_, _| Host);
    cx.update(|window, cx| open_at(Page::Viewport, window, cx));
    cx.run_until_parked();
    cx
}

fn shows(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.debug_bounds(selector).is_some()
}

/// A click with a painted frame between press and release, which a Button's on_click needs.
fn press(cx: &mut VisualTestContext, selector: &'static str) {
    let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
    cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
    cx.simulate_mouse_down(at, gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.simulate_mouse_up(at, gpui::MouseButton::Left, gpui::Modifiers::none());
    cx.run_until_parked();
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let at = cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
}

#[test]
fn the_rendering_mode_select_picks_each_mode_and_follows_outside_changes() {
    use super::super::render_mode::{self, RenderMode};
    let mut app = TestAppContext::single();
    let cx = viewport_prefs(&mut app);
    assert!(shows(cx, "prefs-render-mode=0"), "Normal with nothing stored");

    for (row, mode, flags) in [
        ("prefs-render-mode-1-1", RenderMode::Performance, (true, false)),
        ("prefs-render-mode-1-2", RenderMode::Potato, (false, true)),
        ("prefs-render-mode-1-0", RenderMode::Normal, (false, false)),
    ] {
        click(cx, "prefs-render-mode");
        assert!(shows(cx, row), "the list is open");
        click(cx, row);
        assert_eq!(render_mode::current(), mode);
        let stored = (crate::settings::read("performanceMode"), crate::settings::read("potatoMode"));
        assert_eq!(stored, (Some(flags.0), Some(flags.1)));
        assert!(!shows(cx, row), "picking closes the list");
    }

    cx.update(|_, cx| render_mode::set(RenderMode::Performance, cx));
    assert!(shows(cx, "prefs-render-mode=1"));
    crate::settings::write("potatoMode", &true);
    assert!(shows(cx, "prefs-render-mode=2"), "both flags on shows Potato");
}

#[test]
fn escape_closes_the_open_rendering_mode_list_before_preferences() {
    use super::super::render_mode::{self, RenderMode};
    let mut app = TestAppContext::single();
    let cx = viewport_prefs(&mut app);
    cx.update(|_, cx| render_mode::set(RenderMode::Potato, cx));
    assert!(shows(cx, "prefs-render-mode=2"));

    click(cx, "prefs-render-mode");
    assert!(shows(cx, "prefs-render-mode-1-0"));
    cx.simulate_keystrokes("escape");
    assert!(!shows(cx, "prefs-render-mode-1-0"), "Esc closes the list");
    assert!(cx.update(|_, cx| view(cx).is_some()), "and leaves Preferences open");
    assert_eq!(render_mode::current(), RenderMode::Potato, "without changing the mode");

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view(cx).is_none()), "a second Esc closes Preferences");
}

#[test]
fn the_experimental_limits_show_what_is_stored() {
    use crate::viewport::trace::limits::{self, Limit, Side};
    let mut app = TestAppContext::single();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
    });
    let (_host, cx) = app.add_window_view(|_, _| Host);
    limits::set(Side::View, Limit::Bounces, 9.0);
    cx.update(|window, cx| open_at(Page::Experimental, window, cx));
    assert!(shows(cx, "prefs-x-sampleCap"));
    assert!(!shows(cx, "prefs-x-batterySampleCap"), "no battery cap without a battery reading");
    let shown = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let prefs = view(cx).expect("Preferences open");
            prefs.read(cx).limits.iter().map(|(k, i, _)| (k.id(), i.read(cx).value().to_string())).collect::<Vec<_>>()
        })
    };
    let fields = shown(cx);
    assert_eq!(
        fields,
        [
            ("sampleCap", "256"),
            ("bounces", "9"),
            ("firefly", "10"),
            ("traceScale", ""),
            ("diffuseBounces", "64"),
            ("glossyBounces", "64"),
            ("transmissionBounces", "64"),
            ("fireflyDirect", "0"),
            ("rouletteStart", "3"),
            ("denoiseStrength", "1"),
        ]
        .map(|(k, v)| (k, v.to_string()))
    );
    assert!(shows(cx, "prefs-experimental-reset"));
    // The pane scrolls, and Reset sits below its fold in the test window.
    let pane = cx.debug_bounds("prefs-x-sampleCap").expect("a limit drawn").center();
    cx.simulate_event(gpui::ScrollEvent {
        position: pane,
        delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(-2000.))),
        ..Default::default()
    });
    assert!(shows(cx, "prefs-experimental-reset"));
    press(cx, "prefs-experimental-reset");
    assert_eq!(limits::current(Side::View), limits::DEFAULT, "Reset clears a changed limit");
    assert!(shows(cx, "prefs-x-bounces"));
    assert_eq!(shown(cx)[1].1, "6", "a field not being typed in follows the stored value");
    crate::settings::write(Side::View.key(), &serde_json::json!({ "envWidth": 4096 }));
    press(cx, "prefs-experimental-reset");
    assert_eq!(
        crate::settings::read::<serde_json::Value>(Side::View.key()),
        Some(serde_json::json!({ "envWidth": 4096 })),
        "with nothing changed Reset does nothing"
    );
}

#[test]
fn the_notification_time_row_is_picked_by_keyboard_and_kept() {
    use crate::overlay::NoticeTime;
    let mut app = TestAppContext::single();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        crate::commands::bind(cx);
    });
    let (_host, cx) = app.add_window_view(|_, _| Host);
    cx.update(|window, cx| {
        window.activate_window();
        open_at(Page::Access, window, cx);
    });
    cx.run_until_parked();
    assert!(shows(cx, "prefs-notice-time=0"));
    let key = |cx: &mut VisualTestContext, name: &str| {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.simulate_keystrokes(name);
        cx.run_until_parked();
    };
    // The contrast and switch rows take no focus, so the first Tab lands on the select.
    key(cx, "tab");
    key(cx, "enter");
    key(cx, "end");
    key(cx, "enter");
    assert_eq!(NoticeTime::saved(), NoticeTime::UntilDismissed);
    assert!(shows(cx, "prefs-notice-time=2"));
}
