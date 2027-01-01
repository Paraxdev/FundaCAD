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

#[gpui::test]
fn the_experimental_page_opens_the_tracers_values_in_the_dock(app: &mut TestAppContext) {
    let Some((_files, vp, cx)) = crate::shell::test_app::open(app, None) else { return };
    cx.update(|window, cx| open_at(Page::Experimental, window, cx));
    press(cx, "prefs-open-tracer");
    cx.run_until_parked();
    assert!(cx.update(|_, cx| view(cx).is_none()), "Preferences closes");
    assert_eq!(cx.read(|cx| vp.read(cx).display().workspace), crate::viewport::studio::Workspace::Render);
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(shows(cx, "rd-tracer"));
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
    assert_eq!(now(cx), Contrast::Standard);
    key(cx, "right");
    assert_eq!(now(cx), Contrast::More);
    key(cx, "end");
    assert_eq!(now(cx), Contrast::Maximum);
    assert!(focused_is(cx, "prefs-contrast-3"), "the focus goes along");
    key(cx, "right");
    assert_eq!(now(cx), Contrast::System);
    key(cx, "tab");
    assert!(focused_is(cx, "solid"));
}

#[test]
fn the_screen_reader_preset_sets_its_four_choices_and_reset_takes_them_back() {
    use crate::commands;
    use crate::overlay::NoticeTime;
    use crate::prefs::announcements::{current, Level};
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Access);
    let now = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let solid = crate::theme::state(cx).settings().solid;
            (current(), commands::single_keys(cx), solid, NoticeTime::saved())
        })
    };
    let before = (Level::Normal, true, false, NoticeTime::Normal);
    assert_eq!(now(cx), before);
    assert!(tab_to(cx, "prefs-announcements-2"));
    key(cx, "home");
    assert_eq!(now(cx).0, Level::Off);
    key(cx, "shift-tab");
    assert!(focused_is(cx, "prefs-access-preset"));
    key(cx, "enter");
    assert_eq!(now(cx), (Level::Verbose, false, true, NoticeTime::UntilDismissed));
    cx.update(|_, cx| super::super::reset_access(cx));
    assert_eq!(now(cx), before);
}

#[test]
fn resetting_accessibility_drops_that_pages_choices_and_no_other() {
    use crate::commands;
    use crate::overlay::{NoticeTime, NOTICE_TIME_KEY};
    use crate::theme::Contrast;
    use crate::viewport::dwell;
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    cx.update(|window, cx| {
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        open_at(Page::Access, window, cx);
        super::super::set_theme(cx, |s| {
            (s.choice, s.contrast, s.solid, s.large_targets) = ("light".into(), Contrast::Maximum, true, true)
        });
        super::super::set_size(125, window, cx);
        dwell::set_dwell_ms(1200);
        commands::set_single_keys(cx, false);
        crate::settings::set(cx, NOTICE_TIME_KEY, &NoticeTime::UntilDismissed.id());
        view(cx).expect("open").update(cx, |p, cx| p.ask_reset_access(window, cx));
    });
    cx.run_until_parked();
    cx.update(|window, cx| ["left", "enter"].iter().for_each(|k| crate::overlay::press(window, cx, k)));
    cx.run_until_parked();
    cx.update(|_, cx| {
        let s = crate::theme::state(cx).settings();
        assert_eq!(
            (s.choice.as_str(), s.contrast, s.solid, s.large_targets),
            ("light", Contrast::System, false, false)
        );
        assert_eq!((super::super::size(), dwell::hover_dwell()), (125, dwell::HOVER_DWELL));
        assert!(commands::single_keys(cx));
        assert_eq!(NoticeTime::saved(), NoticeTime::Normal);
        assert!(!super::super::access_chosen());
    });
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
fn android_installs_what_the_check_found_from_the_updates_page() {
    use crate::diag::{update, update_install, updater};
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Updates);
    cx.update(|window, cx| {
        let asset = Some(update::Asset::default());
        let channel = update::Channel::Stable;
        cx.default_global::<updater::State>().found =
            Some(update::Release { version: "2.9.0".into(), channel, downgrade: false, asset });
        window.refresh();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("updates-install").is_none() && cx.debug_bounds("updates-page").is_some());
    update_install::POSE.set(Some(update_install::Target::Android { code: 100_300 }));
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.debug_bounds("updates-install").is_some() && cx.debug_bounds("updates-page").is_none());
}

#[test]
fn the_pane_scrolls_to_what_tab_reaches() {
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Experimental);
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(360.)));
    let pane = cx.read(|cx| view(cx).expect("open").read(cx).scroll.clone());
    assert_eq!(pane.offset().y, gpui::px(0.));
    assert!(tab_to(cx, "prefs-open-tracer"));
    let at = cx.debug_bounds("prefs-open-tracer").expect("drawn");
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

struct Lettered;

impl gpui::Render for Lettered {
    fn render(&mut self, window: &mut gpui::Window, cx: &mut gpui::Context<Self>) -> impl gpui::IntoElement {
        use gpui::{ParentElement as _, Styled as _};
        crate::ui::compact::begin(window, cx);
        gpui::div().size_full().font_family(crate::theme::UI_FONT).children(view(cx))
    }
}

#[test]
fn every_experimental_and_channel_control_stays_in_its_card_in_the_smallest_window() {
    let mut out = vec![];
    for code in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        crate::i18n::speak(code);
        // The test platform's own letters are all one width.
        let letters = std::sync::Arc::new(gpui_wgpu::CosmicTextSystem::new("Space Grotesk"));
        let mut app = TestAppContext::build_with_text_system(gpui::TestDispatcher::new(0), None, letters);
        app.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        });
        let (_host, cx) = app.add_window_view(|_, _| Lettered);
        for (w, h) in [(1000., 640.), (412., 915.)] {
            cx.simulate_resize(gpui::size(gpui::px(w), gpui::px(h)));
            let levels = (0..crate::diag::logfile::Level::ALL.len())
                .map(|i| (Page::Experimental, "pc-log-level", format!("prefs-log-level-{i}")));
            let tracer = (Page::Experimental, "pc-tracer", "prefs-open-tracer".into());
            let channels = (0..3).map(|i| (Page::Updates, "pc-updates-channel", format!("prefs-updates-channel-{i}")));
            for (page, card, control) in levels.chain([tracer]).chain(channels) {
                cx.update(|window, cx| open_at(page, window, cx));
                cx.run_until_parked();
                let control: &'static str = control.leak();
                assert!(shows(cx, card), "{card}");
                let (c, b) = (cx.debug_bounds(card).unwrap(), cx.debug_bounds(control).expect(control));
                let pad = gpui::px(crate::theme::S_4 - 1.);
                if b.left() < c.left() + pad || b.right() > c.right() - pad || b.bottom() > c.bottom() - pad {
                    out.push(format!("{code} {w} {control} {b:?} in {c:?}"));
                }
            }
        }
    }
    assert!(out.is_empty(), "{out:#?}");
}

#[test]
fn a_click_picks_the_channel_and_drops_what_the_last_one_said() {
    use crate::diag::{update, updater};
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Updates);
    let ids = ["stable", "rc", "develop"];
    for (i, id) in ids.into_iter().enumerate().rev() {
        cx.update(|_, cx| cx.default_global::<updater::State>().said = Some("No stable release yet".into()));
        click(cx, format!("prefs-updates-channel-{i}").leak());
        cx.update(|_, cx| {
            assert_eq!(updater::channel(cx).id(), id);
            assert_eq!(crate::settings::get::<String>(cx, update::CHANNEL_KEY).as_deref(), Some(id));
            let state = updater::state(cx).expect("a state");
            assert!(state.said.is_none() && state.found.is_none());
        });
    }
}

#[test]
fn each_channel_segment_has_its_own_icon() {
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Updates);
    for (i, icon) in ["icon-check", "icon-search", "icon-bug"].into_iter().enumerate() {
        let segment = cx.debug_bounds(format!("prefs-updates-channel-{i}").leak()).expect("segment");
        let glyph = cx.debug_bounds(icon).expect(icon);
        assert!(segment.contains(&glyph.center()), "{icon} {glyph:?} in {segment:?}");
    }
}

#[test]
fn escape_still_closes_after_each_channel_click() {
    for i in 0..3 {
        let mut app = TestAppContext::single();
        let cx = key_prefs(&mut app, Page::Updates);
        click(cx, format!("prefs-updates-channel-{i}").leak());
        assert!(cx.update(|_, cx| view(cx).is_some()), "open");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.update(|_, cx| view(cx).is_none()), "channel {i} lost Esc");
    }
}

#[test]
fn a_check_running_across_a_channel_change_asks_the_new_channel() {
    use crate::diag::update::{self, Channel};
    use crate::diag::updater;
    let feed = std::env::temp_dir().join(format!("fc2-channel-change-{}.json", std::process::id()));
    std::fs::write(&feed, r#"{"version":"9.9.9","platforms":{}}"#).unwrap();
    std::env::set_var(update::FEED_ENV, &feed);
    let mut app = TestAppContext::single();
    let cx = key_prefs(&mut app, Page::Updates);
    for (changes, want) in [(None, Channel::Stable), (Some("develop"), Channel::Develop), (Some("rc"), Channel::Rc)] {
        click(cx, "prefs-updates-channel-0");
        // The check's fetch has not run yet when the channel changes.
        cx.update(|_, cx| {
            updater::check_now(cx);
            if let Some(to) = changes {
                crate::settings::set(cx, update::CHANNEL_KEY, &to);
            }
        });
        cx.run_until_parked();
        cx.update(|_, cx| {
            let state = updater::state(cx).expect("a state");
            assert_eq!(state.found.as_ref().map(|r| (r.channel, r.version.as_str())), Some((want, "9.9.9")));
            assert_eq!(state.phase, updater::Phase::Idle);
        });
    }
    // The offer of a channel no longer picked, taken from a toast that is still on screen.
    let version = "9.9.8".to_string();
    let left_over = update::Release { version, channel: Channel::Stable, downgrade: false, asset: None };
    cx.update(|_, cx| {
        cx.default_global::<updater::State>().found = None;
        updater::start_install(left_over, cx);
    });
    cx.run_until_parked();
    assert_eq!(cx.opened_url(), None, "nothing of the old channel is fetched");
    cx.update(|_, cx| {
        let found = updater::state(cx).and_then(|s| s.found.as_ref()).map(|r| (r.channel, r.version.as_str()));
        assert_eq!(found, Some((Channel::Rc, "9.9.9")));
    });
    std::env::remove_var(update::FEED_ENV);
    let _ = std::fs::remove_file(feed);
}

#[test]
fn a_reset_asks_first_then_applies_the_defaults_and_says_where_the_old_settings_are() {
    use crate::diag::update::{Channel, Release};
    use crate::diag::updater;
    use crate::settings::{read, use_dir, write};
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-prefs-reset", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder");
    use_dir(&dir);
    write("recentFiles", &["D:/slanted part.funda"]);
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    cx.update(|window, cx| {
        crate::theme::init(crate::theme::Settings::default(), Vec::new(), cx);
        super::super::set_theme(cx, |s| (s.large_targets, s.contrast) = (true, crate::theme::Contrast::Maximum));
        super::super::set_size(150, window, cx);
        open_at(Page::Appearance, window, cx);
    });
    let ask = |cx: &mut VisualTestContext, keys: &[&str]| {
        cx.update(|window, cx| view(cx).expect("open").update(cx, |p, cx| p.ask_reset(window, cx)));
        cx.run_until_parked();
        cx.update(|window, cx| keys.iter().for_each(|k| crate::overlay::press(window, cx, k)));
        cx.run_until_parked();
    };
    ask(cx, &["enter"]);
    assert_eq!(super::super::size(), 150, "Enter on a destructive question is Cancel");

    let lens = crate::viewport::fov_y();
    cx.update(|_, cx| {
        crate::viewport::store_fov(70.);
        let found = Release { version: "9.0.0".into(), channel: Channel::Develop, downgrade: false, asset: None };
        cx.default_global::<updater::State>().found = Some(found);
    });
    ask(cx, &["left", "enter"]);
    assert_eq!(super::super::size(), 100);
    assert_eq!(crate::viewport::fov_y(), lens);
    cx.update(|_, cx| {
        let s = crate::theme::state(cx).settings();
        assert_eq!((s.large_targets, s.contrast), (false, crate::theme::Contrast::System));
        assert!(updater::state(cx).expect("a check").found.is_none(), "an update of the other channel stays on offer");
    });
    assert_eq!(read::<Vec<String>>("recentFiles"), Some(vec!["D:/slanted part.funda".into()]));
    let backups = dir.join("settings-backups");
    let kept = std::fs::read_dir(&backups).expect("a backup").flatten().next().expect("one").path();
    assert!(std::fs::read_to_string(&kept).expect("readable").contains("\"interfaceSize\": 150"));
    let said = cx.update(|_, cx| crate::overlay::toasts(cx));
    assert!(said.iter().any(|m| m.contains(&kept.display().to_string())), "{said:?}");
}
