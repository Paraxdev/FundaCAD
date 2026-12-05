use super::{
    backdrop_key, blur_text, brightness_hint, brightness_text, command_target, dock_open, fov_text, key_angles_text,
    scene_lights_only, shadows_key, shot_size_text, slider_frac, slider_value, Background, Tab, Workspace,
    BRIGHTNESS_STEP, DEFAULT_KEY_AZIMUTH, DEFAULT_KEY_ELEVATION, FOV_MAX, FOV_MIN, MAX_BRIGHTNESS, MIN_BRIGHTNESS,
};

#[test]
fn the_dock_commands_open_their_workspace_and_tab() {
    assert_eq!(command_target("workspace-model"), Some((Workspace::Model, None)));
    assert_eq!(command_target("workspace-render"), Some((Workspace::Render, None)));
    assert_eq!(command_target("materials"), Some((Workspace::Render, None)));
    assert_eq!(command_target("render-tab-camera"), Some((Workspace::Render, Some(Tab::Camera))));
    assert_eq!(command_target("render-tab-material"), Some((Workspace::Render, Some(Tab::Material))));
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
    let help = brightness_hint();
    assert!(help.contains("0.40x"), "{help}");
    assert!(!help.contains("{floor}"), "{help}");
}

#[test]
fn the_picture_size_is_the_view_times_the_scale_in_whole_pixels() {
    assert_eq!(shot_size_text((800.4, 600.), 2), "1601 × 1200");
    assert_eq!(shot_size_text((1000., 500.), 1), "1000 × 500");
}

#[test]
fn blur_reads_off_at_zero_and_two_decimals_above() {
    assert_eq!(blur_text(0.), crate::i18n::t("render.camera.blurOff"));
    assert_eq!(blur_text(0.5), "0.50");
}
