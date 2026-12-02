use super::*;
use crate::viewport::display::{Display, OverlayKind};
use crate::viewport::look::Look;

#[test]
fn a_stored_brightness_is_held_to_zero_through_two() {
    assert_eq!(as_brightness(None), 1.0);
    assert_eq!(as_brightness(Some(f64::NAN)), 1.0);
    assert_eq!(as_brightness(Some(f64::INFINITY)), 1.0);
    let held = [-0.3, 0.0, 0.13, 1.25, 2.0, 2.7].map(|v| as_brightness(Some(v)));
    assert_eq!(held, [0.0, 0.0, 0.13, 1.25, 2.0, 2.0]);
    assert_eq!((MIN_BRIGHTNESS, MAX_BRIGHTNESS), (0.0, 2.0));
}

#[test]
fn the_studio_starts_as_built() {
    assert_eq!(Studio::default().brightness, 1.0);
    assert!(!Studio::default().shadows);
    assert_eq!(Studio::default().ground, Ground::None);
    assert_eq!(Display::default().workspace, Workspace::Model);
}

#[test]
fn render_keeps_the_edge_outlines_as_the_overlays_switch_says() {
    let mut d = Display::default();
    d.workspace = Workspace::Render;
    assert!(d.shows(OverlayKind::Edges));
    assert!(d.shows(OverlayKind::Grid));
    d.overlays.set(OverlayKind::Edges, false);
    assert!(!d.shows(OverlayKind::Edges));
    d.overlays.set(OverlayKind::Edges, true);
    d.overlays.on = false;
    assert!(!d.shows(OverlayKind::Edges));
}

#[test]
fn brightness_reaches_the_lit_shading_and_the_matcap_alike() {
    let mut d = Display::default();
    assert_eq!(Look::of(&d).light(), [1.0, 0.0, 0.0, 0.0]);
    d.studio.brightness = 1.6;
    assert_eq!(Look::of(&d).light(), [1.6, 0.0, 0.0, 0.0]);
    d.view_mode = crate::viewport::display::ViewMode::Matcap;
    assert_eq!(Look::of(&d).light()[0], 1.6);
}

#[test]
fn workspaces_keep_fundacad_1s_ids() {
    assert_eq!([Workspace::Model, Workspace::Render].map(Workspace::id), ["model", "render"]);
}

/// keyLight.ts keyAngles: azimuth round Z from +X and elevation, in degrees.
fn key_angles(d: [f32; 3]) -> (f32, f32) {
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(f32::MIN_POSITIVE);
    let flat = d[0].hypot(d[1]);
    let azimuth = if flat < 1e-12 { 0.0 } else { d[1].atan2(d[0]).to_degrees() };
    (azimuth, (d[2] / len).clamp(-1.0, 1.0).asin().to_degrees())
}

#[test]
fn the_default_key_is_fundacad_1s_over_the_right_shoulder() {
    let (a, e) = key_angles([40.0, -60.0, 80.0]);
    assert!((a - DEFAULT_KEY_AZIMUTH).abs() < 1e-3);
    assert!((e - DEFAULT_KEY_ELEVATION).abs() < 1e-3);
    let d = key_direction(a, e);
    let n = (40f32 * 40. + 3600. + 6400.).sqrt();
    for (got, want) in d.iter().zip([40.0 / n, -60.0 / n, 80.0 / n]) {
        assert!((got - want).abs() < 1e-5);
    }
    assert!(Studio::default().key_is_default());
}

#[test]
fn stored_key_angles_fall_back_together() {
    assert_eq!(as_key(None, Some(10.0)), (DEFAULT_KEY_AZIMUTH, DEFAULT_KEY_ELEVATION));
    assert_eq!(as_key(Some(f64::NAN), Some(10.0)), (DEFAULT_KEY_AZIMUTH, DEFAULT_KEY_ELEVATION));
    assert_eq!(as_key(Some(30.0), Some(120.0)), (30.0, 90.0));
}

#[test]
fn grounds_keep_fundacad_1s_ids() {
    assert_eq!(Ground::ALL.map(Ground::id), ["none", "shadow"]);
    assert_eq!(serde_json::to_string(&Ground::Shadow).unwrap(), "\"shadow\"");
}

#[test]
fn a_stored_layer_height_is_held_to_the_range() {
    assert_eq!(as_layer_height(None), DEFAULT_LAYER_HEIGHT);
    assert_eq!(as_layer_height(Some(f64::NAN)), DEFAULT_LAYER_HEIGHT);
    assert_eq!(as_layer_height(Some(0.0)), MIN_LAYER_HEIGHT);
    assert_eq!(as_layer_height(Some(5.0)), MAX_LAYER_HEIGHT);
    assert_eq!(as_layer_height(Some(0.12)), 0.12);
}
