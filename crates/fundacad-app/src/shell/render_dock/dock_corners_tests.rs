//! What the dock draws stays inside its rounded corners, and no words are cut, in every language.

use gpui::{point, px, size, Bounds, Pixels, TestAppContext, VisualTestContext};

use super::materials::{mat_head::INPUT_PAD, mat_library};
use super::tracer_panel::{number_rows, words};
use super::{Tab, CONTROL_R, DOCK_W, FADE_H, FOOT_GAP, LINE_H, ROW_GAP, SECTION_GAP, TILE_R};
use crate::shell::test_app;
use crate::theme::{inner_radius, DOCK_LABEL_W, FLOAT_RADIUS, FS_MICRO, FS_SMALL, S_1, S_2, S_3};
use crate::ui::tokens::BORDER;
use crate::viewport::studio::Ground;
use crate::viewport::trace::limits::{self, Limit, Side};
use crate::viewport::trace::prefs::Denoise;
use crate::viewport::{material, Viewport};

const LANGUAGES: [&str; 6] = ["en", "de", "es", "fr", "ja", "zh-CN"];
const WORN: &str = "satin-transparent";
const ROOMS: [&str; 6] = ["studio", "softbox", "warm", "dusk", "bright", "flat"];

/// Whether `app` measures real letters. The test platform's have one fixed width, wider than any real text.
const REAL_LETTERS: bool = cfg!(windows);

/// The real letters where the platform can be asked for them without a window, else the test platform's.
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

fn letters(said: &str, weight: gpui::FontWeight) -> gpui::TextRun {
    gpui::TextRun {
        len: said.len(),
        font: gpui::Font { weight, ..gpui::font(crate::theme::UI_FONT) },
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

fn width_of(said: &str, fs: f32, weight: gpui::FontWeight, cx: &mut VisualTestContext) -> f32 {
    let line = gpui::SharedString::from(said.to_string());
    let run = letters(said, weight);
    cx.update(|w, _| w.text_system().layout_line(&line, px(fs), &[run], None).width.into())
}

/// The lines `said` breaks into over `width`, and the width of its longest word.
fn needs(said: &str, fs: f32, weight: gpui::FontWeight, width: f32, cx: &mut VisualTestContext) -> (usize, f32) {
    let (text, run) = (gpui::SharedString::from(said.to_string()), letters(said, weight));
    let shaped = cx.update(|w, _| w.text_system().shape_text(text, px(fs), &[run], Some(px(width)), None)).unwrap();
    let lines = shaped.iter().map(|l| l.wrap_boundaries().len() + 1).sum();
    (lines, said.split_whitespace().map(|word| width_of(word, fs, weight, cx)).fold(0., f32::max))
}

/// What a text drawn in the box `name`, `pad` in from its sides, lacks to show all of `said`.
fn lacks(name: &str, said: &str, (fs, pad): (f32, f32), cx: &mut VisualTestContext) -> Option<String> {
    let Some(b) = find(name, cx) else { return Some(format!("{name} is not drawn")) };
    let weight = if name.ends_with("-title") { crate::theme::W_SEMIBOLD } else { gpui::FontWeight::NORMAL };
    // A box as wide as its text is rounded to the pixel.
    let room = f32::from(b.size.width) - 2. * pad + 0.6;
    let (lines, word) = needs(said, fs, weight, room, cx);
    let tall = lines as f32 * f32::from(crate::theme::line_normal(fs));
    // Chinese and Japanese break between any two letters.
    let breaks = said.chars().any(|c| c >= '\u{3000}');
    (tall > f32::from(b.size.height) + 0.6 || (word > room && !breaks))
        .then(|| format!("{name} {b:?} cuts {said:?}: {lines} lines, a word of {word}"))
}

/// The texts of a tab as `(box, words, (size, side padding))`.
fn texts(tab: Tab, cx: &mut VisualTestContext) -> Vec<(String, String, (f32, f32))> {
    let t = crate::i18n::t;
    let mut all: Vec<_> = Tab::ALL
        .map(|tab| (format!("rd-tab-{}-label", tab.id()), t(&format!("render.tab.{}", tab.id())), (11.5, 0.)))
        .into();
    let chip = |id: String, said: String| (id, said, (FS_MICRO, S_2 + BORDER));
    let hint = |key: &str| (format!("rd-hint-{}", t(key)), t(key), (11., 0.));
    let label = |key: &str| (format!("rd-label-{}", t(key)), t(key), (FS_SMALL, 0.));
    match tab {
        Tab::Material => {
            for m in cx.read(|cx| material::library(vp(cx).read(cx).doc())) {
                let id = material::id_of(&m).unwrap().to_string();
                let words = super::materials::finish_words(&material::finish_of(&m).unwrap());
                all.push((format!("rd-mat-{id}-finish"), words, (FS_MICRO, S_1)));
            }
            let n = |key: &str, n: usize| crate::i18n::t_with(key, &[("n", n.into())]);
            let count = format!("{}, {}", n("render.mat.usedBodies", 12), n("render.mat.usedFaces", 24));
            all.push((format!("rd-used-{WORN}-count"), count, (FS_MICRO, 0.)));
            for s in crate::viewport::shader_graph::SECTIONS {
                all.push((
                    format!("rd-sec-{}-title", s.key),
                    super::materials::mat_fields::title_of(s),
                    (FS_SMALL, 0.),
                ));
            }
        }
        Tab::Environment => {
            for r in ROOMS {
                let id = format!("rd-env-{r}");
                all.push((format!("{id}-name"), t(&format!("prefs.env.{r}")), (FS_SMALL, S_1)));
                all.push((format!("{id}-note"), t(&format!("prefs.env.{r}.note")), (10., S_1)));
            }
            let ground = Ground::ALL.map(|g| (format!("rd-floor-{}", g.id()), t(&format!("render.ground.{}", g.id()))));
            let back = crate::prefs::Background::ALL.map(|b| (format!("rd-bg-{}", b.id()), t(super::backdrop_key(b))));
            let rest = [
                ("rd-env-import", "render.import"),
                ("rd-env-save", "render.saveAs"),
                ("rd-key-aim", "render.keyLight.aim"),
                ("rd-key-reset", "render.keyLight.reset"),
            ]
            .map(|(id, key)| (id.to_string(), t(key)));
            all.extend(ground.into_iter().chain(back).chain(rest).map(|(id, said)| chip(id, said)));
            all.extend(["render.ground.hint", "render.bloom.hint", "render.shadows.hint"].map(hint));
            all.push(hint("render.printed.hint"));
            all.extend(["render.rotation", "render.brightness", "render.backdrop", "render.floor"].map(label));
            all.extend(["render.amount", "toolbox.field.layerHeight"].map(label));
        }
        Tab::Camera => {
            all.extend(
                super::APERTURE_STOPS.map(|f| chip(format!("rd-aperture-{}", (f * 10.) as usize), format!("f/{f}"))),
            );
            all.extend(["render.camera.lensHint", "render.camera.focusHint", "render.camera.blurTraced"].map(hint));
            all.push(hint("render.camera.leftOut"));
            all.extend(["render.camera.fov", "render.camera.blur", "render.camera.aperture"].map(label));
        }
    }
    all
}

fn vp(cx: &gpui::App) -> gpui::Entity<Viewport> {
    cx.global::<Seen>().0.clone()
}

/// The viewport of the test's window.
struct Seen(gpui::Entity<Viewport>);

impl gpui::Global for Seen {}

/// Every finish a material can have, and twelve bodies to wear one.
fn finishes() -> crate::viewport::material::Doc {
    let mut doc = crate::files::new_document();
    let glosses = [("glossy", 0.1), ("satin", 0.3), ("matte", 0.8)];
    let kinds = [("plain", "ior", 1.5), ("lit", "emissionStrength", 1.), ("transparent", "transmissionWeight", 0.6)];
    let all: Vec<_> = glosses
        .into_iter()
        .flat_map(|g| kinds.into_iter().chain([("metallic", "metalness", 0.9)]).map(move |k| (g, k)))
        .map(|((gloss, rough), (kind, key, v))| {
            serde_json::json!({"id": format!("{gloss}-{kind}"), "name": kind, "color": "#336699", "roughness": rough, key: v})
        })
        .collect();
    doc.insert("materials".into(), all.into());
    let boxes: Vec<_> = (0..12)
        .map(|i| serde_json::json!({"id": format!("f{i}"), "type": "box", "length": 5.0, "width": 6.0, "height": 7.0}))
        .collect();
    doc.insert("features".into(), boxes.into());
    doc
}

const ENVIRONMENT: [&str; 8] = [
    "render.studio.title",
    "render.custom.title",
    "render.environment.label",
    "render.ground.title",
    "render.keyLight.title",
    "prefs.bloom.title",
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
        assert!(!REAL_LETTERS || inside(pill, CONTROL_R, dock), "{}: {pill:?} in {dock:?}", why(&name));
        assert!(pill.left() >= before, "{}", why(&name));
        assert!(!REAL_LETTERS || pill.right() <= dock.right() - px(S_3), "{}", why(&name));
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

fn show_tracer(side: Side, cx: &mut VisualTestContext) {
    let click = |name: &str, cx: &mut VisualTestContext| {
        let at = find(name, cx).unwrap_or_else(|| panic!("{name} is drawn")).center();
        cx.simulate_click(at, gpui::Modifiers::none());
        redraw(cx);
    };
    // Tall enough that nothing pressed here is scrolled away.
    cx.simulate_resize(size(px(1440.), px(2400.)));
    run(super::TRACER, cx);
    redraw(cx);
    click(if side == Side::View { "rd-tracer-side-0" } else { "rd-tracer-side-1" }, cx);
    if find("rd-tracer-row-bounces", cx).is_none() {
        click("rd-tracer-advanced", cx);
    }
}

/// The Path tracer section with all its rows on, under the rest of the Camera tab.
fn check_tracer(side: Side, language: &str, cx: &mut VisualTestContext) -> Vec<String> {
    use Limit::*;
    let t = crate::i18n::t;
    let why = |what: &str| format!("{what}, {} in {language}", if side == Side::View { "view" } else { "picture" });
    let at = |name: &str, cx: &mut VisualTestContext| find(name, cx).unwrap_or_else(|| panic!("no {}", why(name)));
    let (dock, pane) = (at("renderdock", cx), at("rd-scroll", cx));
    let to_end = gpui::ScrollEvent {
        position: pane.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(0.), px(-9000.))),
        ..Default::default()
    };
    cx.simulate_event(to_end);
    redraw(cx);

    let sections = CAMERA.into_iter().chain([
        "render.tracer.heading",
        "render.tracer.sampling",
        "render.denoise.title",
        "tracer-advanced",
        "tracer-foot",
    ]);
    let shown: Vec<_> = sections.map(|s| at(&format!("rd-section-{s}"), cx)).collect();
    let gaps: Vec<f32> = shown.windows(2).map(|w| f32::from(w[1].top() - w[0].bottom())).collect();
    assert!(gaps.iter().all(|g| (g - SECTION_GAP).abs() < 0.6), "{}: {gaps:?}", why("the gaps"));
    let clear = f32::from(pane.bottom() - shown.last().unwrap().bottom());
    assert!((clear - FADE_H).abs() < 0.6, "{}: {clear}", why("the end"));

    let view = side == Side::View;
    let mut denoise = vec!["denoiseOn", "denoiser", "quality", "guides", DenoiseStrength.id()];
    denoise.extend(view.then_some(DenoiseStart.id()));
    let mut more: Vec<_> = view.then_some("traceScale").into_iter().collect();
    more.extend([Bounces, DiffuseBounces, GlossyBounces, TransmissionBounces].map(Limit::id));
    more.extend([FireflyDirect, Firefly, RouletteStart].map(Limit::id));
    more.extend((!view).then_some("newSeed"));
    more.extend([Seed.id(), "pattern"]);
    let row = |name: &str| format!("rd-tracer-row-{name}");
    let named = |rows: &[&str]| rows.iter().map(|n| row(n)).collect::<Vec<_>>();
    let noise_hint = format!("rd-hint-{}", t("render.tracer.noise.hint"));
    let sampling = [row(SampleCap.id()), row("noiseOn"), noise_hint, row(Noise.id())];
    let columns = [
        [&sampling[..], &named(&[FewestSamples.id(), Time.id()])].concat(),
        named(&denoise),
        [&["rd-tracer-advanced".to_string()][..], &named(&more)].concat(),
    ];
    for column in columns {
        let rows: Vec<_> = column.iter().map(|n| (n, at(n, cx))).collect();
        for w in rows.windows(2) {
            let gap = f32::from(w[1].1.top() - w[0].1.bottom());
            assert!((gap - ROW_GAP).abs() < 0.6, "{} is {gap} under {}", why(w[1].0), w[0].0);
        }
        // A row's hover fill reaches S_2 past the content.
        let (left, right) = (pane.left() + px(S_3 - S_2 - 0.1), pane.right() - px(S_3 - S_2 - 0.1));
        for (name, b) in rows {
            assert!(b.left() >= left && b.right() <= right, "{}: {b:?} in {dock:?}", why(name));
        }
    }

    let mut texts =
        vec![("rd-tracer-label-denoiser".to_string(), t("prefs.experimental.denoiser.title"), (FS_SMALL, 0.))];
    for k in number_rows(side, &limits::current(side), true) {
        texts.push((format!("rd-tracer-label-{}", k.id()), words(k).0, (FS_SMALL, 0.)));
    }
    let mut choices = vec![
        ("quality", "render.tracer.quality", [Denoise::Standard, Denoise::High].map(|q| t(q.key())).to_vec()),
        (
            "guides",
            "render.tracer.guides",
            ["none", "color", "colorNormal"].map(|g| t(&format!("render.tracer.guides.{g}"))).to_vec(),
        ),
        (
            "pattern",
            "render.tracer.pattern",
            ["blue", "random"].map(|p| t(&format!("render.tracer.pattern.{p}"))).to_vec(),
        ),
    ];
    if view {
        choices.push(("traceScale", "render.tracer.resolution", vec![t("prefs.experimental.auto")]));
    }
    for (name, key, chips) in choices {
        let label = format!("rd-label-{}", t(key));
        let chip = |i: usize| format!("rd-tracer-{name}-{i}");
        let first = at(&chip(0), cx);
        assert_eq!(at(&label, cx).top(), first.top(), "{}", why(name));
        assert_eq!(first.size.height, px(LINE_H), "{}", why(name));
        texts.push((label, t(key), (FS_SMALL, 0.)));
        texts.extend(chips.into_iter().enumerate().map(|(i, said)| (chip(i), said, (FS_MICRO, S_2 + BORDER))));
    }
    if !REAL_LETTERS {
        return Vec::new();
    }
    texts
        .iter()
        .filter_map(|(name, said, look)| lacks(name, said, *look, cx))
        .map(|why| format!("{language}: {why}"))
        .collect()
}

/// The tiles of one row name their materials at one height, however many lines their finishes take.
fn rows_line_up(language: &str, cx: &mut VisualTestContext) {
    let ids: Vec<String> = cx.read(|cx| {
        material::library(vp(cx).read(cx).doc()).iter().filter_map(material::id_of).map(str::to_string).collect()
    });
    let mut uneven = 0;
    for row in ids.chunks(2).filter(|r| r.len() == 2) {
        let [a, b] = [0, 1].map(|i| {
            let part = |of: &str| format!("rd-mat-{}{of}", row[i]);
            [part(""), part("-label"), part("-finish")].map(|name| find(&name, cx).unwrap())
        });
        assert_eq!([a[0].top(), a[1].top(), a[2].top()], [b[0].top(), b[1].top(), b[2].top()], "{row:?} in {language}");
        uneven += usize::from(a[2].size.height != b[2].size.height);
    }
    assert!(language != "de" || uneven > 0, "no row has finishes of one and two lines");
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
    let Some((_files, vp, cx)) = test_app::open(&mut app, None) else { return };
    cx.update(|_, cx| {
        cx.set_global(Seen(vp.clone()));
        vp.update(cx, |v, cx| v.open_doc(finishes(), cx)).unwrap()
    });
    test_app::wait("twelve bodies", cx, |cx| vp.read(cx).bodies().len() == 12);
    cx.update(|_, cx| {
        let ids: Vec<String> = vp.read(cx).bodies().iter().map(|b| b.id.clone()).collect();
        let dress = move |d: &mut material::Doc| {
            material::assign(d, &ids, Some(WORN));
            let faces: Vec<_> = ids.iter().flat_map(|b| [(b.clone(), 0), (b.clone(), 3)]).collect();
            material::assign_faces(d, &faces, Some(WORN));
            Ok(())
        };
        vp.update(cx, |v, cx| v.edit_step(None, None, dress, cx)).unwrap();
        mat_library::set_picks(mat_library::only(WORN), cx);
    });
    for side in [Side::View, Side::Picture] {
        limits::edit(side, |l| {
            (l.noise_on, l.new_seed) = (true, false);
            (l.denoise, l.denoiser) = (Denoise::High, fundacad_tracer::Engine::Funda);
        });
    }
    let mut cut = Vec::new();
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
            if !REAL_LETTERS {
                continue;
            }
            if tab == Tab::Material {
                let field = find("rd-mat-search-field", cx).unwrap().size.width;
                for (key, room) in [("render.mat.search", field.into()), ("shader.search", super::source_picker::W)] {
                    let said = crate::i18n::t(key);
                    let (w, room) = (width_of(&said, FS_SMALL, gpui::FontWeight::NORMAL, cx), room - 2. * INPUT_PAD);
                    if w > room {
                        cut.push(format!("{language}: the search says {said:?}, {w} px in {room}"));
                    }
                }
            }
            for (name, said, look) in texts(tab, cx) {
                cut.extend(lacks(&name, &said, look, cx).map(|why| format!("{language}: {why}")));
            }
            let is_mat = tab == Tab::Material;
            for tile in [format!("rd-mat-{WORN}"), "rd-mat-matte-plain".into()].iter().filter(|_| is_mat) {
                let (b, words) = (find(tile, cx).unwrap(), find(&format!("{tile}-finish"), cx).unwrap());
                assert!(words.bottom() <= b.bottom() - px(S_1), "{tile} in {language}: {words:?} in {b:?}");
            }
            if is_mat {
                rows_line_up(language, cx);
            }
        }
        for side in [Side::View, Side::Picture] {
            show_tracer(side, cx);
            cx.simulate_resize(size(px(1440.), px(height)));
            redraw(cx);
            cut.extend(check_tracer(side, language, cx));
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
            "render.tracer.quality",
            "render.tracer.guides",
            "render.tracer.resolution",
            "render.tracer.pattern",
            "prefs.experimental.denoiser.title",
            "toolbox.field.layerHeight",
        ]
        .into_iter()
        .filter(|_| REAL_LETTERS)
        {
            let label = crate::i18n::t(key);
            let widest = needs(&label, FS_SMALL, gpui::FontWeight::NORMAL, DOCK_LABEL_W, cx).1;
            // Chinese and Japanese break between any two letters.
            let fits = widest <= DOCK_LABEL_W || matches!(language, "ja" | "zh-CN");
            assert!(fits, "{label} in {language} is {widest} px wide");
        }
    }
    assert!(cut.is_empty(), "{}", cut.join("\n"));
    app.quit();
}
