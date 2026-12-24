//! What the dock draws stays inside its rounded corners, and no words are cut, in every language.

use gpui::{point, px, size, Bounds, Pixels, TestAppContext, VisualTestContext};

use super::{Tab, CONTROL_R, DOCK_W, FADE_H, FOOT_GAP, LINE_H, ROW_GAP, SECTION_GAP, TILE_R};
use crate::shell::test_app;
use crate::theme::{inner_radius, DOCK_LABEL_W, FLOAT_RADIUS, FS_SMALL, S_3};

const LANGUAGES: [&str; 6] = ["en", "de", "es", "fr", "ja", "zh-CN"];
const ROOMS: [&str; 6] = ["studio", "softbox", "warm", "dusk", "bright", "flat"];

/// The real letters where the platform can be asked for them without a window, else the test platform's fixed widths.
fn app() -> TestAppContext {
    #[cfg(windows)]
    {
        use gpui::Platform as _;
        let platform = gpui_windows::WindowsPlatform::new(false).unwrap();
        let app = TestAppContext::build_with_text_system(gpui::TestDispatcher::new(0), None, platform.text_system());
        app.update(crate::theme::fonts::register);
        app
    }
    #[cfg(not(windows))]
    TestAppContext::single()
}

/// How far in from its box a rounded corner starts at `along`, both measured from the corner.
fn cut(radius: f32, along: f32, bounds: Bounds<Pixels>) -> f32 {
    let half = f32::from(bounds.size.width.min(bounds.size.height)) / 2.;
    let span = (1.85 * radius).min(half);
    if along >= span {
        return 0.;
    }
    span - (span.powi(4) - (span - along.max(0.)).powi(4)).max(0.).powf(0.25)
}

/// Whether an element's own outline, `radius` at its corners, lies in the dock's.
fn inside(child: Bounds<Pixels>, radius: f32, dock: Bounds<Pixels>) -> bool {
    let (w, h) = (f32::from(child.size.width), f32::from(child.size.height));
    let at = |v: Pixels| f32::from(v);
    (0..=32).all(|i| {
        let y = h * i as f32 / 32.;
        let x = cut(radius, y.min(h - y), child);
        let from_edge = |y: f32| cut(FLOAT_RADIUS, y.min(at(dock.size.height) - y), dock);
        let dock_y = at(child.top() - dock.top()) + y;
        let left = at(child.left() - dock.left()) + x;
        let right = at(child.left() - dock.left()) + w - x;
        let edge = from_edge(dock_y);
        dock_y >= 0.
            && dock_y <= at(dock.size.height)
            && left >= edge - 0.1
            && right <= at(dock.size.width) - edge + 0.1
    })
}

#[test]
fn a_square_in_the_docks_corner_is_out_and_one_past_the_curve_is_in() {
    let dock = Bounds::new(point(px(0.), px(0.)), size(px(DOCK_W), px(800.)));
    let square = |x: f32, y: f32| Bounds::new(point(px(x), px(y)), size(px(90.), px(32.)));
    assert!(!inside(square(1., 1.), 0., dock), "the old tabs");
    assert!(!inside(square(209., 767.), 0., dock), "the right end at the foot");
    assert!(inside(square(S_3, 7.), CONTROL_R, dock));
    assert!(inside(square(4., 800. - FOOT_GAP - 32.), 0., dock), "a scroll that ends above the foot");
}

#[test]
fn an_inner_corner_is_the_outer_one_less_its_inset() {
    assert_eq!([inner_radius(16., 5.), inner_radius(8., 8.), inner_radius(4., 9.)], [11., 0., 0.]);
}

fn run(command: &str, cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::commands::run(command, window, cx));
    cx.run_until_parked();
}

fn redraw(cx: &mut VisualTestContext) {
    // A pill eases into its place.
    for _ in 0..3 {
        cx.executor().advance_clock(std::time::Duration::from_millis(400));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn find(name: &str, cx: &mut VisualTestContext) -> Option<Bounds<Pixels>> {
    cx.debug_bounds(name.to_string().leak())
}

fn word_width(word: &str, cx: &mut VisualTestContext) -> f32 {
    let run = gpui::TextRun {
        len: word.len(),
        font: gpui::font(crate::theme::UI_FONT),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let word = gpui::SharedString::from(word.to_string());
    cx.update(|w, _| w.text_system().layout_line(&word, px(FS_SMALL), &[run], None).width.into())
}

const ENVIRONMENT: [&str; 9] = [
    "render.studio.title",
    "render.custom.title",
    "render.environment.label",
    "render.ground.title",
    "render.keyLight.title",
    "prefs.bloom.title",
    "render.denoise.title",
    "render.shadows.title",
    "render.printed.title",
];
const CAMERA: [&str; 3] = ["render.camera.lens", "render.camera.depthOfField", "render.camera.picture"];

fn controls(tab: Tab) -> Vec<(String, f32)> {
    let named = |names: &[&str]| names.iter().map(|n| (n.to_string(), CONTROL_R)).collect::<Vec<_>>();
    match tab {
        Tab::Environment => {
            let mut all: Vec<_> = ROOMS.iter().map(|r| (format!("rd-env-{r}"), TILE_R)).collect();
            all.extend(named(&["rd-floor-none", "rd-floor-shadow", "rd-shadows", "rd-key-aim", "rd-key-reset"]));
            all.extend(crate::prefs::Background::ALL.map(|b| (format!("rd-bg-{}", b.id()), CONTROL_R)));
            all
        }
        _ => {
            let stop = |f: &f32| (format!("rd-aperture-{}", (f * 10.) as usize), CONTROL_R);
            super::APERTURE_STOPS.iter().map(stop).collect()
        }
    }
}

fn check(tab: Tab, language: &str, cx: &mut VisualTestContext) {
    let why = |name: &str| format!("{name}, {} tab in {language}", tab.id());
    let at =
        |name: &str, cx: &mut VisualTestContext| find(name, cx).unwrap_or_else(|| panic!("{} is drawn", why(name)));
    let dock = at("renderdock", cx);
    assert_eq!(dock.size.width, px(DOCK_W));
    let mut before = dock.left();
    for tab in Tab::ALL {
        let name = format!("rd-tab-{}", tab.id());
        let (pill, words) = (at(&name, cx), at(&format!("{name}-label"), cx));
        assert!(inside(pill, CONTROL_R, dock), "{}: {pill:?} in {dock:?}", why(&name));
        assert!(pill.left() >= before && pill.right() <= dock.right() - px(S_3), "{}", why(&name));
        assert!(words.right() <= pill.right() - px(4.), "{}: {words:?} in {pill:?}", why(&name));
        before = pill.right();
    }
    if tab == Tab::Material {
        for name in ["rd-mat-apply", "rd-mat-clear", "rd-mat-more", "rd-mat-look", "rd-mat-search", "rd-mat-new"] {
            if let Some(b) = find(name, cx) {
                assert!(inside(b, CONTROL_R, dock), "{}: {b:?} in {dock:?}", why(name));
            }
        }
        return;
    }

    let pane = at("rd-scroll", cx);
    let content =
        Bounds::from_corners(pane.origin + point(px(S_3), px(0.)), pane.bottom_right() - point(px(S_3), px(0.)));
    // A switch's hover fill reaches S_2 past the content.
    let widest = Bounds::from_corners(pane.origin + point(px(4.), px(0.)), pane.bottom_right() - point(px(4.), px(0.)));
    assert!(inside(widest, 0., dock), "{}: {pane:?} in {dock:?}", why("the scroll"));

    let sections: Vec<_> = if tab == Tab::Environment { ENVIRONMENT.to_vec() } else { CAMERA.to_vec() };
    assert!(find(&format!("rd-section-{}", sections[0]), cx).unwrap().top() > pane.top(), "{}", why("the top"));
    for name in sections.iter().filter_map(|s| find(&format!("rd-section-{s}"), cx)) {
        assert!(name.left() >= content.left() && name.right() <= content.right() + px(0.1), "{}", why("a section"));
    }
    for (name, _) in controls(tab) {
        let b = at(&name, cx);
        assert!(
            b.left() >= content.left() - px(0.1) && b.right() <= content.right() + px(0.1),
            "{}: {b:?} in {content:?}",
            why(&name)
        );
        if let Some(note) = find(&format!("{name}-note"), cx) {
            assert!(note.bottom() <= b.bottom() - px(4.) && note.right() <= b.right() - px(4.), "{}", why(&name));
        }
    }
    let first_chips: &[(&str, &str)] = match tab {
        Tab::Environment => &[("render.floor", "rd-floor-none")],
        _ => &[("render.camera.aperture", "rd-aperture-14")],
    };
    for (label, chip) in first_chips {
        let words = at(&format!("rd-label-{}", crate::i18n::t(label)), cx);
        let chip = at(chip, cx);
        assert_eq!(words.top(), chip.top(), "{}", why(label));
        assert_eq!(chip.size.height, px(LINE_H), "{}", why(label));
    }

    let to_end = gpui::ScrollEvent {
        position: pane.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-9000.))),
        ..Default::default()
    };
    cx.simulate_event(to_end);
    redraw(cx);
    let shown: Vec<_> = sections.iter().filter_map(|s| find(&format!("rd-section-{s}"), cx)).collect();
    let end = shown.last().expect("the tab has sections").bottom();
    let clear = f32::from(pane.bottom() - end);
    let scrolled = shown[0].top() < pane.top();
    assert!(clear > FADE_H - 0.6 && (!scrolled || clear < FADE_H + 0.6), "{}: {clear}", why("the end"));
    let gaps: Vec<f32> = shown.windows(2).map(|w| f32::from(w[1].top() - w[0].bottom())).collect();
    assert!(gaps.len() > 1 && gaps.iter().all(|g| (g - SECTION_GAP).abs() < 0.6), "{}: {gaps:?}", why("gaps"));
}

#[test]
fn nothing_leaves_the_docks_corners_and_no_words_are_cut_in_any_language() {
    // The language is one for the process, so the other tests must not see it change.
    const ALONE: &str = "FUNDA_TEST_LANGUAGES";
    if std::env::var_os(ALONE).is_none() {
        let name = "shell::render_dock::dock_corners_tests::nothing_leaves_the_docks_corners_and_no_words_are_cut_in_any_language";
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", name])
            .env(ALONE, "1")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&ran.stdout).into_owned();
        assert!(ran.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&ran.stderr));
        return;
    }
    const { assert!(SECTION_GAP > ROW_GAP && FOOT_GAP + FADE_H > FLOAT_RADIUS) };
    let mut app = app();
    let Some((_files, _vp, cx)) = test_app::open(&mut app, None) else { return };
    for (language, height) in LANGUAGES.into_iter().flat_map(|l| [(l, 1000.), (l, 640.)]) {
        cx.update(|_, _| crate::i18n::set_language(language));
        cx.simulate_resize(size(px(1440.), px(height)));
        for (tab, command) in [
            (Tab::Material, "materials"),
            (Tab::Environment, "render-tab-environment"),
            (Tab::Camera, "render-tab-camera"),
        ] {
            run(command, cx);
            redraw(cx);
            check(tab, language, cx);
        }
        for key in [
            "render.rotation",
            "render.brightness",
            "render.backdrop",
            "render.floor",
            "render.amount",
            "render.exposure",
            "render.camera.fov",
            "render.camera.blur",
            "render.camera.aperture",
            "render.camera.samples",
            "toolbox.field.layerHeight",
        ] {
            let label = crate::i18n::t(key);
            let widest = label.split_whitespace().map(|w| word_width(w, cx)).fold(0., f32::max);
            // Chinese and Japanese break between any two letters.
            let fits = widest <= DOCK_LABEL_W || matches!(language, "ja" | "zh-CN");
            assert!(fits, "{label} in {language} is {widest} px wide");
        }
    }
    app.quit();
}
