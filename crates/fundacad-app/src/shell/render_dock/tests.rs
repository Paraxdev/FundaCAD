use super::{
    backdrop_key, brightness_text, command_target, dock_open, fov_text, slider_frac, slider_value, Background, Tab,
    Workspace, BRIGHTNESS_STEP, FOV_MAX, FOV_MIN, MAX_BRIGHTNESS, MIN_BRIGHTNESS,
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
    assert_eq!(slider_value(MIN_BRIGHTNESS, MAX_BRIGHTNESS, BRIGHTNESS_STEP, 0.0), 0.4);
    assert_eq!(slider_value(MIN_BRIGHTNESS, MAX_BRIGHTNESS, BRIGHTNESS_STEP, 1.0), 2.0);
    assert_eq!(slider_value(MIN_BRIGHTNESS, MAX_BRIGHTNESS, BRIGHTNESS_STEP, 0.375), 1.0);
    assert_eq!(slider_value(MIN_BRIGHTNESS, MAX_BRIGHTNESS, BRIGHTNESS_STEP, 0.38), 1.0);
    assert_eq!(slider_value(MIN_BRIGHTNESS, MAX_BRIGHTNESS, BRIGHTNESS_STEP, -3.0), 0.4);
    assert_eq!(slider_value(FOV_MIN, FOV_MAX, 1., 0.5), 43.0);
    assert_eq!(slider_value(FOV_MIN, FOV_MAX, 1., 2.0), FOV_MAX);
}

#[test]
fn a_value_maps_back_to_where_its_thumb_sits() {
    assert_eq!(slider_frac(FOV_MIN, FOV_MAX, FOV_MIN), 0.0);
    assert_eq!(slider_frac(FOV_MIN, FOV_MAX, FOV_MAX), 1.0);
    assert!((slider_frac(0.4, 2.0, 1.2) - 0.5).abs() < 1e-6);
    assert_eq!(slider_frac(1.0, 1.0, 1.0), 0.0);
    for b in [0.4_f32, 0.85, 1.0, 1.55, 2.0] {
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
    for key in ["render.mat.notYet", "render.shadows.off"] {
        assert_ne!(crate::i18n::t(key), key);
    }
}
