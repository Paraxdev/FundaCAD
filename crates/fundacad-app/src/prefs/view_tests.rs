use gpui::{TestAppContext, VisualTestContext};

use super::{open_at, view, Page};
use crate::i18n::tr;
use crate::theme::custom;
use crate::ui::reach::focused_is;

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
    use crate::viewport::trace::limits::{self, Limit};
    let mut app = TestAppContext::single();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
    });
    let (_host, cx) = app.add_window_view(|_, _| Host);
    limits::set(Limit::Bounces, 9.0);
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
    assert_eq!(limits::current(), limits::DEFAULT, "Reset clears a changed limit");
    assert!(shows(cx, "prefs-x-bounces"));
    assert_eq!(shown(cx)[1].1, "6", "a field not being typed in follows the stored value");
    crate::settings::write(limits::KEY, &serde_json::json!({ "envWidth": 4096 }));
    press(cx, "prefs-experimental-reset");
    assert_eq!(
        crate::settings::read::<serde_json::Value>(limits::KEY),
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
    assert!(tab_to(cx, "prefs-notice-time"));
    key(cx, "enter");
    key(cx, "end");
    key(cx, "enter");
    assert_eq!(NoticeTime::saved(), NoticeTime::UntilDismissed);
    assert!(shows(cx, "prefs-notice-time=2"));
}

/// The prefs panel over a control of the window behind it.
struct Over(gpui::FocusHandle);

impl gpui::Render for Over {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{InteractiveElement as _, ParentElement as _, Styled as _};
        gpui::div().size_full().child(gpui::div().size(gpui::px(9.)).track_focus(&self.0)).children(view(cx))
    }
}

fn key_prefs(app: &mut TestAppContext, page: Page) -> &mut VisualTestContext {
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::ui::reach::init(cx);
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        crate::commands::bind(cx);
    });
    // The app's own window root, which binds Tab.
    let (_, cx) = app.add_window_view(|window, cx| {
        use gpui::AppContext as _;
        let over = cx.new(|cx| Over(cx.focus_handle().tab_stop(true)));
        gpui_kit::base::Root::new(over, window, cx)
    });
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(800.)));
    cx.update(|window, cx| {
        window.activate_window();
        open_at(page, window, cx);
    });
    cx.run_until_parked();
    cx
}

/// A key pressed and let go, with a painted frame before each.
fn key(cx: &mut VisualTestContext, name: &'static str) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.simulate_keystrokes(name);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    cx.simulate_event(gpui::KeyUpEvent { keystroke: gpui::Keystroke::parse(name).unwrap() });
    cx.run_until_parked();
}

/// Presses Tab until the control drawn as `selector` has the focus.
fn tab_to(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    (0..60).any(|_| {
        key(cx, "tab");
        focused_is(cx, selector)
    })
}

fn page(cx: &mut VisualTestContext) -> Page {
    cx.read(|cx| view(cx).expect("open").read(cx).page)
}

#[test]
fn tab_reaches_the_page_list_and_enter_or_space_turns_the_page() {
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Appearance);
    assert!(tab_to(cx, "tab-1"));
    key(cx, "enter");
    assert_eq!(page(cx), Page::Viewport);
    key(cx, "tab");
    key(cx, "space");
    assert_eq!(page(cx), Page::Navigation);
}

#[test]
fn a_switch_flips_once_for_a_key_and_once_for_a_click() {
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Access);
    let on = |cx: &mut VisualTestContext| cx.read(|cx| crate::theme::state(cx).settings().large_targets);
    let was = on(cx);
    assert!(tab_to(cx, "targets"));
    key(cx, "space");
    assert_eq!(on(cx), !was);
    key(cx, "enter");
    assert_eq!(on(cx), was);
    assert!(shows(cx, "targets"));
    press(cx, "targets");
    assert_eq!(on(cx), !was);
}

#[test]
fn a_segmented_row_is_one_stop_and_its_arrows_pick() {
    use crate::theme::Contrast;
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Access);
    let now = |cx: &mut VisualTestContext| cx.read(|cx| crate::theme::state(cx).settings().contrast);
    assert!(tab_to(cx, "prefs-contrast-0"));
    key(cx, "right");
    assert_eq!(now(cx), Contrast::More);
    key(cx, "end");
    assert_eq!(now(cx), Contrast::Maximum);
    assert!(focused_is(cx, "prefs-contrast-2"), "the focus goes along");
    key(cx, "right");
    assert_eq!(now(cx), Contrast::Standard);
    key(cx, "tab");
    assert!(focused_is(cx, "motion"));
}

#[test]
fn arrows_on_the_home_background_only_move_until_a_press() {
    use crate::home::background::{self, Background};
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Appearance);
    background::set(Background::ALL[0]);
    assert!(tab_to(cx, "prefs-home-background-0"));
    key(cx, "right");
    assert_eq!(background::get(), Background::ALL[0]);
    assert!(focused_is(cx, "prefs-home-background-1"));
    key(cx, "enter");
    assert_eq!(background::get(), Background::ALL[1]);
}

#[test]
fn arrows_move_the_hover_delay() {
    use crate::viewport::dwell;
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Access);
    dwell::set_dwell_ms(600);
    assert!(tab_to(cx, "motion"));
    key(cx, "tab");
    key(cx, "right");
    assert_eq!(dwell::hover_dwell().as_millis(), 800);
    key(cx, "home");
    assert_eq!(dwell::hover_dwell().as_millis(), dwell::MIN_DWELL_MS as u128);
    key(cx, "left");
    assert_eq!(dwell::hover_dwell().as_millis(), dwell::MIN_DWELL_MS as u128);
}

#[test]
fn tab_goes_round_inside_preferences_both_ways() {
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Updates);
    assert!(tab_to(cx, "done"));
    key(cx, "tab");
    assert!(focused_is(cx, "prefs-close"));
    key(cx, "shift-tab");
    assert!(focused_is(cx, "done"));
    let panel = cx.update(|_, cx| view(cx).expect("open").read(cx).focus.clone());
    for name in ["tab", "shift-tab"] {
        for _ in 0..40 {
            key(cx, name);
            assert!(cx.update(|window, cx| panel.contains_focused(window, cx)), "{name}");
        }
    }
    key(cx, "escape");
    assert!(cx.read(|cx| view(cx).is_none()));
}

#[test]
fn the_pane_scrolls_to_what_tab_reaches() {
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Experimental);
    crate::viewport::trace::limits::set_guides(!crate::viewport::trace::limits::DEFAULT.denoise_guides);
    let pane = cx.read(|cx| view(cx).expect("open").read(cx).scroll.clone());
    assert_eq!(pane.offset().y, gpui::px(0.));
    assert!(tab_to(cx, "prefs-experimental-reset"));
    let at = cx.debug_bounds("prefs-experimental-reset").expect("drawn");
    assert!(pane.offset().y < gpui::px(0.));
    assert!(at.top() >= pane.bounds().top() && at.bottom() <= pane.bounds().bottom(), "{at:?} in {:?}", pane.bounds());
}

#[test]
fn the_keys_stay_in_preferences_when_the_focused_control_goes_away() {
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Access);
    assert!(tab_to(cx, "targets"));
    cx.update(|_, cx| {
        view(cx).expect("open").update(cx, |p, cx| {
            p.page = Page::Mcp;
            cx.notify();
        })
    });
    cx.run_until_parked();
    let panel = cx.update(|_, cx| view(cx).expect("open").read(cx).focus.clone());
    assert!(cx.update(|window, _| panel.is_focused(window)));
}

#[test]
fn turning_an_open_window_to_a_page_shows_it_from_the_top() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    cx.update(|window, cx| {
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        open_at(Page::Plugins, window, cx);
    });
    let scroll = cx.update(|_, cx| view(cx).expect("Preferences open").read(cx).scroll.clone());
    scroll.set_offset(gpui::point(gpui::px(0.), gpui::px(-420.)));
    cx.update(|window, cx| open_at(Page::Plugins, window, cx));
    assert_eq!(scroll.offset(), gpui::point(gpui::px(0.), gpui::px(0.)));
}

#[test]
fn the_trace_scale_placeholder_reads_in_a_new_language_at_the_next_draw() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    cx.update(|window, cx| {
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        open_at(Page::Experimental, window, cx);
        view(cx).expect("Preferences open").update(cx, |p, cx| {
            let trace = |p: &mut super::PrefsWindow, window: &mut gpui::Window, cx: &mut gpui::Context<_>| {
                let inputs = p.limit_inputs(window, cx);
                inputs.into_iter().find(|(k, _)| *k == super::Limit::TraceScale).unwrap().1
            };
            let input = trace(p, window, cx);
            input.update(cx, |s, cx| s.set_placeholder("Automatisch", window, cx));
            p.limits_language = "none".into();
            trace(p, window, cx);
            assert_eq!(input.read(cx).presentation().placeholder().as_ref(), crate::i18n::t("prefs.experimental.auto"));
        });
    });
}

#[test]
fn a_typed_limit_is_kept_however_the_field_is_left() {
    use crate::viewport::trace::limits::{self, Limit};
    const FIELD: &str = "prefs-x-sampleCap";
    for (typed, way, kept) in [
        ("33", "tab", "33"),
        ("47", "shift-tab", "47"),
        ("58", "enter", "58"),
        ("71", "prefs-x-bounces", "71"),
        ("86", "done", "86"),
        ("nonsense", "tab", "256"),
    ] {
        let mut app = TestAppContext::single();
        let cx = key_prefs(&mut app, Page::Experimental);
        limits::reset();
        assert!(shows(cx, FIELD));
        press(cx, FIELD);
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input(typed);
        cx.run_until_parked();
        let shown = |cx: &mut VisualTestContext| {
            cx.read(|cx| view(cx).map(|v| v.read(cx).limits[0].1.read(cx).value().to_string()))
        };
        assert_eq!(shown(cx).as_deref(), Some(typed));
        match way {
            "tab" | "shift-tab" | "enter" => key(cx, way),
            _ => press(cx, way),
        }
        assert_eq!(Limit::SampleCap.text(&limits::current()), kept, "{typed} left by {way}");
        assert_eq!(shown(cx).as_deref(), (way != "done").then_some(kept), "{typed} left by {way}");
        assert_eq!(Limit::Bounces.get(&limits::current()), Limit::Bounces.get(&limits::DEFAULT));

        limits::reset();
        shows(cx, FIELD);
        assert_eq!(shown(cx).as_deref(), (way != "done").then_some(if way == "enter" { kept } else { "256" }));
    }
}

struct Lettered;

impl gpui::Render for Lettered {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{ParentElement as _, Styled as _};
        gpui::div().size_full().font_family(crate::theme::UI_FONT).children(view(cx))
    }
}

#[test]
fn every_experimental_control_stays_in_its_card_in_the_smallest_window() {
    use crate::viewport::trace::limits::Limit;
    let mut out = vec![];
    for code in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        crate::i18n::use_on_this_thread(code);
        // The test platform's own letters are all one width.
        let letters = std::sync::Arc::new(gpui_wgpu::CosmicTextSystem::new("Space Grotesk"));
        let mut app = TestAppContext::build_with_text_system(gpui::TestDispatcher::new(0), None, letters);
        app.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        });
        let (_host, cx) = app.add_window_view(|_, _| Lettered);
        cx.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(640.)));
        cx.update(|window, cx| open_at(Page::Experimental, window, cx));
        let limits =
            Limit::ALL.into_iter().map(|k| (format!("pc-x-{}", k.id()), format!("prefs-x-{}-control", k.id())));
        let quality = (0..3).map(|i| ("pc-x-denoise-quality".into(), format!("prefs-x-denoise-quality-{i}")));
        let guides = (0..2).map(|i| ("pc-x-denoise-guides".into(), format!("prefs-x-denoise-guides-{i}")));
        for (card, control) in limits.chain(quality).chain(guides) {
            let (card, control): (&'static str, &'static str) = (card.leak(), control.leak());
            assert!(shows(cx, card), "{card}");
            let (c, b) = (cx.debug_bounds(card).unwrap(), cx.debug_bounds(control).expect(control));
            let pad = gpui::px(crate::theme::S_4 - 1.);
            if b.left() < c.left() + pad || b.right() > c.right() - pad || b.bottom() > c.bottom() - pad {
                out.push(format!("{code} {control} {b:?} in {c:?}"));
            }
        }
    }
    assert!(out.is_empty(), "{out:#?}");
}
