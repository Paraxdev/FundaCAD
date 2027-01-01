//! The section in a window of the whole shell, driven by commands, clicks and keys.

use fundacad_tracer::{Engine, Guides};
use gpui::{px, Entity, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext};

use super::{engines, number_rows, panel};
use crate::shell::render_dock::{tab_now, Tab, TRACER};
use crate::shell::test_app;
use crate::ui::look::child_id;
use crate::ui::reach::focused_is;
use crate::viewport::trace::limits::{self, Limit, Limits, Side};
use crate::viewport::trace::prefs::Denoise;
use crate::viewport::Viewport;

fn open(app: &mut TestAppContext) -> Option<(Entity<Viewport>, &mut VisualTestContext)> {
    let (_files, vp, cx) = test_app::open(app, None)?;
    // Tall enough that the whole tab shows without scrolling.
    cx.simulate_resize(gpui::size(px(1440.), px(2400.)));
    cx.run_until_parked();
    Some((vp, cx))
}

const PARTS: [(&'static str, Option<Side>); 26] = [
    ("rd-tracer-side-1", None),
    ("rd-tracer-row-sampleCap", None),
    ("rd-tracer-row-noiseOn", None),
    ("rd-tracer-row-noiseLimit", None),
    ("rd-tracer-row-fewestSamples", None),
    ("rd-tracer-row-timeLimit", None),
    ("rd-tracer-row-denoiseOn", None),
    ("rd-tracer-row-denoiser", None),
    ("rd-tracer-quality-1", None),
    ("rd-tracer-guides-2", None),
    ("rd-tracer-row-denoiseStrength", None),
    ("rd-tracer-row-denoiseStart", Some(Side::View)),
    ("rd-tracer-traceScale-3", Some(Side::View)),
    ("rd-tracer-row-bounces", None),
    ("rd-tracer-row-diffuseBounces", None),
    ("rd-tracer-row-glossyBounces", None),
    ("rd-tracer-row-transmissionBounces", None),
    ("rd-tracer-row-fireflyDirect", None),
    ("rd-tracer-row-firefly", None),
    ("rd-tracer-row-rouletteStart", None),
    ("rd-tracer-row-newSeed", Some(Side::Picture)),
    ("rd-tracer-row-seed", None),
    ("rd-tracer-pattern-1", None),
    ("rd-tracer-copy", None),
    ("rd-tracer-reset", None),
    ("rd-tracer-advanced", None),
];

fn draw(cx: &mut VisualTestContext) {
    // Twice, a field is made after the first draw asks for it.
    for _ in 0..2 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn run(command: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::commands::run(command, window, cx));
    draw(cx);
}

fn shown(name: &'static str, cx: &mut VisualTestContext) -> bool {
    cx.debug_bounds(name).is_some()
}

fn click(name: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn")).center();
    cx.simulate_click(at, Modifiers::none());
    draw(cx);
}

fn keys(k: &'static str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(k);
    // A focused control is pressed on the key's release.
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(k).unwrap() });
    draw(cx);
}

fn show(side: Side, cx: &mut VisualTestContext) {
    cx.update(|_, cx| panel(cx).side = side);
    draw(cx);
}

fn type_in(side: Side, limit: Limit, text: &str, cx: &mut VisualTestContext) {
    let input = cx.update(|_, cx| {
        panel(cx).fields.iter().find(|f| f.side == side && f.limit == limit).expect("the field is made").input.clone()
    });
    cx.update(|window, cx| {
        input.update(cx, |s, cx| {
            s.focus(window, cx);
            s.set_value(text.to_string(), window, cx);
        })
    });
    draw(cx);
}

/// Presses Tab until the control drawn as `name` has the focus.
fn tab_to(name: &'static str, cx: &mut VisualTestContext) -> bool {
    (0..40).any(|_| {
        keys("tab", cx);
        focused_is(cx, name)
    })
}

fn click_field(row: &'static str, cx: &mut VisualTestContext) {
    let b = cx.debug_bounds(row).unwrap_or_else(|| panic!("{row} is drawn"));
    cx.simulate_click(gpui::point(b.right() - px(24.), b.center().y - px(2.)), Modifiers::none());
    draw(cx);
}

fn focused(cx: &mut VisualTestContext) -> Option<Limit> {
    cx.update(|_, cx| panel(cx).focused.map(|(_, k)| k))
}

fn field_text(limit: Limit, cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| {
        let f = panel(cx).fields.iter().find(|f| (f.side, f.limit) == (Side::View, limit)).expect("the field is made");
        f.input.clone().read(cx).value().to_string()
    })
}

#[test]
fn a_value_that_would_change_nothing_has_no_field() {
    let l = Limits { noise_on: true, denoise: Denoise::High, new_seed: false, ..Side::View.defaults() };
    let plain = |side, l: &Limits| number_rows(side, l, false);
    use Limit::*;
    assert_eq!(plain(Side::View, &l), [SampleCap, Noise, FewestSamples, Time, DenoiseStrength, DenoiseStart]);
    assert_eq!(plain(Side::Picture, &l), [SampleCap, Noise, FewestSamples, Time, DenoiseStrength]);
    let off = Limits { noise_on: false, denoise: Denoise::Off, ..l };
    assert_eq!(plain(Side::View, &off), [SampleCap, Time]);
    let more = |side, l: &Limits| number_rows(side, l, true)[2..].to_vec();
    let bounces = [Bounces, DiffuseBounces, GlossyBounces, TransmissionBounces, FireflyDirect, Firefly, RouletteStart];
    assert_eq!(more(Side::Picture, &off), [&bounces[..], &[Seed]].concat());
    assert_eq!(more(Side::Picture, &Limits { new_seed: true, ..off }), bounces);
    assert_eq!(more(Side::View, &Limits { new_seed: true, ..off }), [&bounces[..], &[Seed]].concat());
}

#[test]
fn the_installed_denoiser_is_offered_only_when_it_is_there() {
    let base = [Engine::Auto, Engine::Funda, Engine::Filter];
    let all = [Engine::Auto, Engine::Funda, Engine::Filter, Engine::Oidn];
    assert_eq!(engines(false, Engine::Auto), base);
    assert_eq!(engines(true, Engine::Auto), all);
    assert_eq!(engines(false, Engine::Oidn), all, "the picked one stays listed");
}

#[gpui::test]
fn the_section_shows_once_asked_for_and_leaves_with_another_tab(app: &mut TestAppContext) {
    let Some((_vp, cx)) = open(app) else { return };
    run("render-tab-camera", cx);
    assert!(!shown("rd-tracer", cx), "the view is not path traced");
    run(TRACER, cx);
    assert_eq!(cx.read(tab_now), Tab::Camera);
    assert!(shown("rd-tracer", cx));
    assert!(focused_is(cx, "rd-tracer-side-0"), "the keyboard starts at the switch");
    run("render-tab-material", cx);
    assert!(!shown("rd-tracer", cx));
    run("render-tab-camera", cx);
    assert!(!shown("rd-tracer", cx));
}

#[gpui::test]
fn the_command_scrolls_the_section_to_the_top_of_a_short_dock(app: &mut TestAppContext) {
    let Some((_vp, cx)) = open(app) else { return };
    cx.simulate_resize(gpui::size(px(1440.), px(700.)));
    run(TRACER, cx);
    let (dock, section) = (cx.debug_bounds("rd-scroll").unwrap(), cx.debug_bounds("rd-tracer").unwrap());
    let gap = section.top() - dock.top();
    assert!(gap >= px(0.) && gap < px(40.), "{gap:?}");
}

#[gpui::test]
fn view_and_picture_are_edited_apart_and_copied_on_request(app: &mut TestAppContext) {
    let Some((_vp, cx)) = open(app) else { return };
    let (view, picture) = (limits::current(Side::View), limits::current(Side::Picture));
    run(TRACER, cx);
    assert!(!shown("rd-tracer-dot-sampleCap", cx));
    type_in(Side::View, Limit::SampleCap, "77", cx);
    keys("enter", cx);
    assert_eq!(limits::current(Side::View), Limits { sample_cap: 77, ..view });
    assert_eq!(limits::current(Side::Picture), picture);
    assert!(shown("rd-tracer-dot-sampleCap", cx), "a changed value is marked");

    show(Side::Picture, cx);
    assert!(!shown("rd-tracer-dot-sampleCap", cx));
    assert!(!shown("rd-tracer-row-denoiseStart", cx), "only the view denoises while it traces");
    click("rd-tracer-copy", cx);
    assert_eq!(limits::current(Side::Picture).sample_cap, 77);
    click("rd-tracer-reset", cx);
    assert_eq!(limits::current(Side::Picture), Side::Picture.defaults());
    assert_eq!(limits::current(Side::View).sample_cap, 77, "Reset is for the side shown");
}

#[gpui::test]
fn a_switch_takes_its_values_with_it_and_brings_them_back(app: &mut TestAppContext) {
    let Some((_vp, cx)) = open(app) else { return };
    run(TRACER, cx);
    limits::edit(Side::View, |l| {
        l.denoise = Denoise::High;
        l.denoiser = Engine::Funda;
        l.noise_on = true;
    });
    draw(cx);
    assert!(shown("rd-tracer-row-quality", cx) && shown("rd-tracer-row-fewestSamples", cx));
    click("rd-tracer-guides-0", cx);
    assert_eq!(limits::current(Side::View).guides, Guides::None);
    click("rd-tracer-noiseOn", cx);
    assert!(!shown("rd-tracer-row-fewestSamples", cx));
    click("rd-tracer-denoiseOn", cx);
    assert_eq!(limits::current(Side::View).denoise, Denoise::Off);
    assert!(!shown("rd-tracer-row-denoiser", cx) && !shown("rd-tracer-row-denoiseStrength", cx));
    click("rd-tracer-denoiseOn", cx);
    assert_eq!(limits::current(Side::View).denoise, Denoise::High, "the quality it had");
    limits::edit(Side::View, |l| l.denoiser = Engine::Filter);
    draw(cx);
    assert!(!shown("rd-tracer-row-quality", cx), "the filter has one quality");
}

#[gpui::test]
fn esc_in_a_field_puts_the_stored_value_back(app: &mut TestAppContext) {
    let Some((_vp, cx)) = open(app) else { return };
    run(TRACER, cx);
    let before = limits::current(Side::View);
    type_in(Side::View, Limit::SampleCap, "9", cx);
    keys("escape", cx);
    assert_eq!(limits::current(Side::View), before);
    let text = cx.update(|_, cx| panel(cx).fields[0].input.clone().read(cx).value().to_string());
    assert_eq!(text, before.sample_cap.to_string());
    assert!(shown("rd-tracer", cx));
}

/// Clicked and typed as a person does, as the blur then comes after a draw.
#[gpui::test]
fn a_typed_value_is_stored_however_the_field_is_left(app: &mut TestAppContext) {
    let Some((_vp, cx)) = open(app) else { return };
    run(TRACER, cx);
    let defaults = Side::View.defaults();
    let start = |typed: &str, cx: &mut VisualTestContext| {
        limits::reset(Side::View);
        show(Side::View, cx);
        click_field("rd-tracer-row-sampleCap", cx);
        assert_eq!(focused(cx), Some(Limit::SampleCap));
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input(typed);
        draw(cx);
        assert_eq!(limits::current(Side::View), defaults, "not while it is typed");
    };
    type Leave = fn(&mut VisualTestContext);
    let ways: [(&str, Leave); 6] = [
        ("enter", |cx| keys("enter", cx)),
        ("tab", |cx| keys("tab", cx)),
        ("another field", |cx| click_field("rd-tracer-row-timeLimit", cx)),
        ("a chip", |cx| click("rd-tracer-guides-2", cx)),
        ("the other side", |cx| click("rd-tracer-side-1", cx)),
        ("the viewport", |cx| {
            cx.simulate_click(gpui::point(px(600.), px(600.)), Modifiers::none());
            draw(cx);
        }),
    ];
    let picture = limits::current(Side::Picture);
    for (way, leave) in ways {
        start("99", cx);
        leave(cx);
        let guides = if way == "a chip" { Guides::ColorNormal } else { defaults.guides };
        assert_eq!(limits::current(Side::View), Limits { sample_cap: 99, guides, ..defaults }, "{way}");
        assert_eq!(limits::current(Side::Picture), picture, "{way}");
    }
    start("abc", cx);
    keys("tab", cx);
    assert_eq!(limits::current(Side::View), defaults);
    assert_eq!(field_text(Limit::SampleCap, cx), defaults.sample_cap.to_string(), "no number puts the stored one back");
    start("99", cx);
    keys("escape", cx);
    assert_eq!(limits::current(Side::View), defaults);
    start("99", cx);
    click("rd-tracer-guides-2", cx);
    click("rd-tracer-reset", cx);
    assert_eq!(limits::current(Side::View), defaults);
    assert_eq!(field_text(Limit::SampleCap, cx), defaults.sample_cap.to_string());
}

#[gpui::test]
fn the_keyboard_reaches_every_control_and_presses_it(app: &mut TestAppContext) {
    let Some((_vp, cx)) = open(app) else { return };
    run(TRACER, cx);
    let side = |cx: &mut VisualTestContext| cx.update(|_, cx| panel(cx).side);
    keys("right", cx);
    assert!(side(cx) == Side::Picture && focused_is(cx, "rd-tracer-side-1"), "the arrows pick inside the row");
    keys("left", cx);
    assert!(side(cx) == Side::View && focused_is(cx, "rd-tracer-side-0"));
    let noise = limits::current(Side::View).noise_on;
    for (key, on) in [("space", !noise), ("enter", noise)] {
        assert!(tab_to("rd-tracer-noiseOn", cx));
        keys(key, cx);
        assert_eq!(limits::current(Side::View).noise_on, on, "{key}");
    }
    assert!(tab_to("rd-tracer-guides-2", cx) || tab_to("rd-tracer-guides-1", cx), "the lit chip holds the stop");
    keys("home", cx);
    assert_eq!(limits::current(Side::View).guides, Guides::None);
    assert!(focused_is(cx, "rd-tracer-guides-0"));
    keys("tab", cx);
    assert_eq!(focused(cx), Some(Limit::DenoiseStrength), "one stop for the row");
    keys("shift-tab", cx);
    assert!(focused_is(cx, "rd-tracer-guides-0"));
    limits::reset(Side::View);

    assert!(tab_to("rd-tracer-advanced", cx));
    keys("enter", cx);
    assert!(shown("rd-tracer-row-bounces", cx), "the row opens");
    cx.update(|_, cx| super::enter(cx));
    draw(cx);
    let wanted = number_rows(Side::View, &limits::current(Side::View), true);
    let mut seen = Vec::new();
    for _ in 0..80 {
        if let Some((_, k)) = cx.update(|_, cx| panel(cx).focused) {
            if !seen.contains(&k) {
                seen.push(k);
            }
        }
        keys("tab", cx);
    }
    assert_eq!(seen, wanted, "every field in the order drawn");
}

#[gpui::test]
fn a_click_leaves_the_keyboard_with_the_app(app: &mut TestAppContext) {
    let Some((vp, cx)) = open(app) else { return };
    run(TRACER, cx);
    let before = cx.read(|cx| vp.read(cx).display().workspace);
    for name in ["rd-tracer-noiseOn", "rd-tracer-side-0", "rd-tracer-side-1", "rd-tracer-guides-0", "rd-tracer-reset"] {
        click(name, cx);
        assert!(!focused_is(cx, name), "{name}");
    }
    let guides = limits::current(Side::Picture).guides;
    keys("right", cx);
    assert_eq!((limits::current(Side::Picture).guides, cx.update(|_, cx| panel(cx).side)), (guides, Side::Picture));
    run("workspace-model", cx);
    assert_ne!(cx.read(|cx| vp.read(cx).display().workspace), before);
    assert!(!shown("rd-tracer", cx));
}

#[gpui::test]
fn tab_scrolls_a_short_dock_to_the_control_it_reaches(app: &mut TestAppContext) {
    let Some((_vp, cx)) = open(app) else { return };
    cx.simulate_resize(gpui::size(px(1440.), px(700.)));
    run(TRACER, cx);
    limits::edit(Side::View, |l| l.sample_cap = 77);
    assert!(tab_to("rd-tracer-reset", cx));
    draw(cx);
    let (dock, at) = (cx.debug_bounds("rd-scroll").unwrap(), cx.debug_bounds("rd-tracer-reset").unwrap());
    assert!(at.top() >= dock.top() && at.bottom() <= dock.bottom(), "{at:?} in {dock:?}");
}

#[test]
fn every_row_fits_the_dock_in_every_language() {
    // The test platform's own letters are all one width.
    let letters = std::sync::Arc::new(gpui_wgpu::CosmicTextSystem::new("Space Grotesk"));
    let mut app = TestAppContext::build_with_text_system(gpui::TestDispatcher::new(0), None, letters);
    let Some((_vp, cx)) = open(&mut app) else { return };
    run(TRACER, cx);
    cx.update(|_, cx| panel(cx).advanced = true);
    for side in [Side::View, Side::Picture] {
        limits::edit(side, |l| {
            l.noise_on = true;
            l.new_seed = false;
            l.denoise = Denoise::High;
            l.denoiser = Engine::Funda;
        });
    }
    for lang in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        crate::i18n::speak(lang);
        for side in [Side::View, Side::Picture] {
            show(side, cx);
            let dock = cx.debug_bounds("rd-scroll").expect("the tab is drawn");
            for (name, _) in PARTS.into_iter().filter(|(_, only)| only.is_none_or(|s| s == side)) {
                let b = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is drawn in {lang}"));
                assert!(b.left() >= dock.left() && b.right() <= dock.right(), "{name} sticks out in {lang}: {b:?}");
            }
        }
    }
}

#[gpui::test]
fn the_camera_tab_opens_at_its_top_after_it_was_left(app: &mut TestAppContext) {
    let Some((_vp, cx)) = open(app) else { return };
    cx.simulate_resize(gpui::size(px(1440.), px(700.)));
    for (away, back) in [("render-tab-environment", "render-tab-camera"), ("workspace-model", "workspace-render")] {
        run(TRACER, cx);
        let top = |cx: &mut VisualTestContext| cx.debug_bounds("rd-section-render.cameras.title").unwrap().top();
        let pane = cx.debug_bounds("rd-scroll").unwrap();
        assert!(top(cx) < pane.top(), "scrolled down to the section");
        run(away, cx);
        run(back, cx);
        assert_eq!(top(cx), pane.top() + px(crate::theme::S_3), "{away}");
    }
}

#[gpui::test]
fn a_pointer_pick_in_the_denoiser_list_gives_the_keys_back(app: &mut TestAppContext) {
    let Some((_vp, cx)) = open(app) else { return };
    run(TRACER, cx);
    limits::edit(Side::View, |l| l.denoise = Denoise::High);
    draw(cx);
    click("rd-tracer-denoiser", cx);
    assert!(cx.update(|_, cx| crate::ui::select::is_open(cx)));
    let list = child_id(&"rd-tracer-denoiser".into(), 1);
    click(child_id(&list, 2).to_string().leak(), cx);
    assert_eq!(limits::current(Side::View).denoiser, Engine::Filter);
    assert!(!focused_is(cx, "rd-tracer-denoiser"));
    keys("space", cx);
    assert!(!cx.update(|_, cx| crate::ui::select::is_open(cx)), "Space is the view's again");

    // Opened by the keyboard, the control keeps the keys.
    cx.update(|_, cx| super::enter(cx));
    draw(cx);
    assert!(tab_to("rd-tracer-denoiser", cx));
    keys("enter", cx);
    keys("up", cx);
    keys("enter", cx);
    assert_eq!(limits::current(Side::View).denoiser, Engine::Funda);
    assert!(focused_is(cx, "rd-tracer-denoiser"));
}

#[gpui::test]
fn esc_on_a_control_gives_the_keys_back_to_the_view(app: &mut TestAppContext) {
    let Some((_vp, cx)) = open(app) else { return };
    run(TRACER, cx);
    limits::edit(Side::View, |l| l.denoise = Denoise::High);
    cx.update(|_, cx| panel(cx).advanced = true);
    draw(cx);
    let controls = [
        "rd-tracer-side-0",
        "rd-tracer-noiseOn",
        "rd-tracer-denoiser",
        "rd-tracer-guides-2",
        "rd-tracer-advanced",
        "rd-tracer-copy",
    ];
    for name in controls {
        if name != "rd-tracer-side-0" {
            assert!(tab_to(name, cx), "{name}");
        }
        let before = limits::current(Side::View);
        keys("escape", cx);
        assert!(controls.iter().all(|c| !focused_is(cx, c)), "{name}");
        assert_eq!(limits::current(Side::View), before, "{name}");
        assert!(shown("rd-tracer", cx), "{name}");
        keys("tab", cx);
        assert!(focused_is(cx, "rd-tracer-side-0"), "the shell has the keys and Tab goes in again, {name}");
    }

    assert!(tab_to("rd-tracer-denoiser", cx));
    keys("enter", cx);
    keys("escape", cx);
    assert!(!cx.update(|_, cx| crate::ui::select::is_open(cx)));
    assert!(focused_is(cx, "rd-tracer-denoiser"), "the first Esc closes only the list");
    keys("escape", cx);
    assert!(!focused_is(cx, "rd-tracer-denoiser"));
}
