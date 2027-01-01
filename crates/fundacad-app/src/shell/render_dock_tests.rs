use super::{
    backdrop_key, blur_text, brightness_hint, brightness_text, command_target, dock_open, fov_text, key_angles_text,
    scene_lights_only, shadows_key, shot_size_text, slider_frac, slider_value, Background, Tab, Workspace,
    BRIGHTNESS_STEP, DEFAULT_KEY_AZIMUTH, DEFAULT_KEY_ELEVATION, FOV_MAX, FOV_MIN, MAX_BRIGHTNESS, MIN_BRIGHTNESS,
};

#[test]
fn the_dock_commands_open_their_workspace_and_tab() {
    assert_eq!(command_target("workspace-model"), Some((Workspace::Model, None)));
    assert_eq!(command_target("workspace-render"), Some((Workspace::Render, None)));
    assert_eq!(command_target("materials"), Some((Workspace::Render, Some(Tab::Material))));
    assert_eq!(command_target("render-tab-camera"), Some((Workspace::Render, Some(Tab::Camera))));
    assert_eq!(command_target("render-tab-material"), Some((Workspace::Render, Some(Tab::Material))));
    assert_eq!(command_target("render-tracer"), Some((Workspace::Render, Some(Tab::Camera))));
    assert_eq!(command_target("render-tab-nope"), None);
}

#[test]
fn every_tab_has_a_command_back_to_it() {
    for tab in Tab::ALL {
        assert_eq!(command_target(tab.command()), Some((Workspace::Render, Some(tab))));
    }
    assert_eq!(Tab::ALL.map(Tab::id), ["material", "environment", "camera"]);
}

#[test]
fn the_dock_shows_only_in_render_with_home_and_sketch_away() {
    assert!(dock_open(Workspace::Render, false, false));
    assert!(!dock_open(Workspace::Model, false, false));
    assert!(!dock_open(Workspace::Render, true, false));
    assert!(!dock_open(Workspace::Render, false, true));
}

#[test]
fn a_slider_snaps_to_its_steps_and_stays_in_range() {
    let at = [0.0, 0.01, 0.02, 0.375, 0.38, 0.5, 1.0, -3.0]
        .map(|f| slider_value(MIN_BRIGHTNESS, MAX_BRIGHTNESS, BRIGHTNESS_STEP, f));
    assert_eq!(at, [0.0, 0.0, 0.05, 0.75, 0.75, 1.0, 2.0, 0.0]);
    assert_eq!(slider_value(FOV_MIN, FOV_MAX, 1., 0.5), 43.0);
    assert_eq!(slider_value(FOV_MIN, FOV_MAX, 1., 2.0), FOV_MAX);
}

#[test]
fn a_value_maps_back_to_where_its_thumb_sits() {
    assert_eq!(slider_frac(FOV_MIN, FOV_MAX, FOV_MIN), 0.0);
    assert_eq!(slider_frac(FOV_MIN, FOV_MAX, FOV_MAX), 1.0);
    assert!((slider_frac(0.4, 2.0, 1.2) - 0.5).abs() < 1e-6);
    assert_eq!(slider_frac(1.0, 1.0, 1.0), 0.0);
    for b in [0.0_f32, 0.05, 0.4, 0.85, 1.0, 1.55, 2.0] {
        let f = slider_frac(MIN_BRIGHTNESS, MAX_BRIGHTNESS, b);
        assert_eq!(slider_value(MIN_BRIGHTNESS, MAX_BRIGHTNESS, BRIGHTNESS_STEP, f), b);
    }
}

#[test]
fn readouts_match_fundacad_1() {
    assert_eq!(brightness_text(1.0), "1.00x");
    assert_eq!(brightness_text(0.45), "0.45x");
    assert_eq!(fov_text(44.6), "45°");
}

#[test]
fn backdrops_use_fundacad_1s_labels() {
    let keys = Background::ALL.map(backdrop_key);
    assert_eq!(keys[2], "render.background.grey");
    for k in keys {
        assert!(!crate::i18n::t(k).is_empty());
        assert_ne!(crate::i18n::t(k), k);
    }
}

#[test]
fn every_glyph_the_dock_draws_is_in_the_icon_pack() {
    use gpui::AssetSource as _;
    let glyphs = Tab::ALL.map(Tab::icon).into_iter().chain(["box", "material", "search"]);
    for g in glyphs {
        let path = crate::ui::icon_path(g);
        assert!(crate::assets::Assets.load(&path).ok().flatten().is_some(), "{path}");
    }
}

#[test]
fn the_tab_commands_read_their_label_when_shown() {
    let labels = Tab::ALL.map(|t| t.command_label().text().to_string());
    assert_eq!(labels, ["Render: Material", "Render: Environment", "Render: Camera"]);
    for key in ["render.mat.howto", "render.shadows.off"] {
        assert_ne!(crate::i18n::t(key), key);
    }
}

#[test]
fn the_shadows_chip_names_its_state() {
    assert_eq!(shadows_key(false), "render.shadows.off");
    assert_eq!(shadows_key(true), "render.shadows.on");
}

#[test]
fn key_angles_read_in_whole_degrees() {
    let (a, e) = key_angles_text(DEFAULT_KEY_AZIMUTH, DEFAULT_KEY_ELEVATION);
    assert_eq!((a.as_str(), e.as_str()), ("-56°", "48°"));
    assert_eq!(key_angles_text(-0.2, 89.6), ("0°".to_string(), "90°".to_string()));
}

#[test]
fn key_reset_is_live_only_once_the_key_has_moved() {
    let mut s = crate::viewport::studio::Studio::default();
    assert!(s.key_is_default());
    s.key_azimuth = 10.0;
    assert!(!s.key_is_default());
}

#[test]
fn the_scene_lights_hint_shows_only_at_zero_brightness() {
    let at = [0.0, 0.05, 0.4, 1.35, MIN_BRIGHTNESS, MAX_BRIGHTNESS].map(scene_lights_only);
    assert_eq!(at, [true, false, false, false, true, false]);
}

#[test]
fn the_brightness_help_names_the_model_workspace_floor() {
    let help = brightness_hint(false);
    assert!(help.contains("0.40x"), "{help}");
    assert!(!help.contains("{floor}"), "{help}");
    assert!(!brightness_hint(true).contains("0.40x"), "a panorama is lifted by how dark it is");
}

#[test]
fn the_picture_size_reads_width_by_height() {
    assert_eq!(shot_size_text((1601, 1200)), "1601 × 1200");
}

#[test]
fn blur_reads_off_at_zero_and_two_decimals_above() {
    assert_eq!(blur_text(0.), crate::i18n::t("render.camera.blurOff"));
    assert_eq!(blur_text(0.5), "0.50");
}

#[test]
fn the_picture_button_cancels_while_a_trace_runs() {
    use super::button_key;
    assert_eq!(button_key(false, false), "render.picture.save");
    assert_eq!(button_key(true, false), "render.picture.saving");
    assert_eq!(button_key(false, true), "render.picture.cancel");
}

#[test]
fn a_picture_job_follows_the_tracer_then_ends() {
    use super::{advance, Job};
    use crate::viewport::trace::picture::{Phase, Shot};
    let job = Job { id: 7, done: 0, total: 256, denoising: false };
    let traced = advance(job, &Phase::Tracing { samples: 64, total: 256 });
    assert_eq!(traced, Some(Job { done: 64, ..job }));
    assert_eq!(advance(job, &Phase::Tracing { samples: 999, total: 256 }).map(|j| j.done), Some(256));
    assert_eq!(advance(job, &Phase::Denoising { total: 256 }), Some(Job { done: 256, denoising: true, ..job }));
    let shot = std::sync::Arc::new(Shot { pixels: vec![0; 4], width: 1, height: 1 });
    assert_eq!(advance(job, &Phase::Done(Ok(shot))), None);
    assert_eq!(advance(job, &Phase::Done(Err("no".into()))), None);
}

#[test]
fn the_progress_row_counts_samples_then_says_denoising() {
    use super::{progress_text, Job};
    let job = Job { id: 1, done: 64, total: 256, denoising: false };
    assert_eq!(progress_text(&job), "64 of 256 samples");
    assert_eq!(progress_text(&Job { denoising: true, ..job }), crate::i18n::t("render.progress.denoising"));
}

#[test]
fn the_traced_picture_lines_are_in_all_six_languages() {
    let keys = [
        "render.camera.pathTraced",
        "render.camera.tracedHint",
        "render.camera.failed",
        "render.picture.cancel",
        "render.progress.samples",
        "render.progress.denoising",
        "render.progress.preparing",
        "render.progress.cancelled",
        "render.picture.traceNotReady",
    ];
    for (code, text) in [
        ("en", include_str!("../i18n/locales/en.json")),
        ("de", include_str!("../i18n/locales/de.json")),
        ("es", include_str!("../i18n/locales/es.json")),
        ("fr", include_str!("../i18n/locales/fr.json")),
        ("ja", include_str!("../i18n/locales/ja.json")),
        ("zh-CN", include_str!("../i18n/locales/zh-CN.json")),
    ] {
        let table: std::collections::HashMap<String, String> = serde_json::from_str(text).unwrap();
        for k in keys {
            let line = table.get(k).unwrap_or_else(|| panic!("{code} has no {k}"));
            assert!(!line.contains(" - ") && !line.contains('\u{2014}') && !line.contains('\u{2013}'), "{code} {k}");
        }
    }
}

#[test]
fn a_tile_lifts_under_the_pointer_unless_it_is_the_selected_one() {
    for theme in crate::theme::palette::SHIPPED {
        let t = crate::ui::tokens::tests::theme(theme.id);
        let lifted = crate::motion::Wash::bg(t.raised).edge(t.line_strong);
        assert_eq!(super::tile_wash(&t, false), lifted, "{}", theme.id);
        assert!(t.line_strong != t.float_bg_solid && t.line_strong != t.raised, "{}: the outline shows", theme.id);
        assert_eq!(super::tile_wash(&t, true), crate::motion::Wash::default());
    }
}

#[test]
fn a_render_command_finishes_the_sketch_and_lands_in_render() {
    use gpui::{px, AppContext as _, TestAppContext};

    use crate::viewport::Viewport;
    if fundacad_client::WorkerCommand::locate().is_err() {
        eprintln!("skipped: no fundacad-engine to open a document in");
        return;
    }
    let mut app = TestAppContext::single();
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        crate::theme::kit::bind(cx);
        crate::overlay::init(cx);
        crate::prefs::install(cx);
        crate::commands::bind(cx);
    });
    let vp = app.update(|cx| cx.new(|_| Viewport::new()));
    let view = vp.clone();
    let (_, cx) = app.add_window_view(|window, cx| {
        crate::shell::Shell::new(view, crate::document::Document::named("a".into()), window, cx)
    });
    cx.simulate_resize(gpui::size(px(1440.), px(1000.)));
    let doc = serde_json::json!({"features": [{"id": "sketch1", "type": "sketch", "plane": "XY", "entities": [
        {"type": "rectangle", "x": 3.5, "y": -2.0, "width": 7.0, "height": 4.0}]}]});
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| {
            v.open_doc(doc.as_object().unwrap().clone(), cx).unwrap();
            v.ignore_builds();
            v.edit_sketch("sketch1", cx);
            assert!(v.sketching());
        })
    });
    for command in ["materials", "workspace-render"] {
        cx.update(|window, cx| crate::commands::run(command, window, cx));
        cx.run_until_parked();
        cx.read(|cx| {
            let v = vp.read(cx);
            assert_eq!((v.sketching(), v.display().workspace), (false, Workspace::Render), "{command}");
        });
    }
}
