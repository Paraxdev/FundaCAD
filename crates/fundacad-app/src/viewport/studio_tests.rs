use super::*;
use crate::viewport::display::{Display, OverlayKind};
use crate::viewport::look::Look;

#[test]
fn a_stored_brightness_is_held_to_fundacad_1s_range() {
    assert_eq!(as_brightness(None), 1.0);
    assert_eq!(as_brightness(Some(f64::NAN)), 1.0);
    assert_eq!(as_brightness(Some(0.1)), MIN_BRIGHTNESS);
    assert_eq!(as_brightness(Some(9.0)), MAX_BRIGHTNESS);
    assert_eq!(as_brightness(Some(1.25)), 1.25);
}

#[test]
fn the_studio_starts_as_built() {
    assert_eq!(Studio::default(), Studio { brightness: 1.0 });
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
