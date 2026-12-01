use gpui::KeyContext;

use super::{plane_picks, typed_elsewhere};
use crate::selection::{Pick, Selection};

#[test]
fn a_dialog_or_a_field_keeps_enter_and_tab_from_the_running_tool() {
    let ctx = |s: &str| KeyContext::parse(s).unwrap();
    assert!(!typed_elsewhere(&[ctx("Workspace"), ctx("Viewport")]));
    assert!(typed_elsewhere(&[ctx("Workspace"), ctx("Modal")]));
    assert!(typed_elsewhere(&[ctx("Palette"), ctx("Input")]));
}

#[test]
fn a_plane_tool_leaves_a_curved_selected_face_out_and_asks_for_a_pick() {
    let face = |f: u32| Pick::Face { body: "b0".into(), face: f, point: [0.0; 3], normal: [0.0, 0.0, 1.0] };
    let sel = Selection { picks: vec![face(1), face(2), Pick::Plane { id: "XY".into() }] };
    let flat = |p: &Pick| matches!(p, Pick::Face { face: 1, .. });
    assert_eq!(plane_picks("offset-plane", &sel, flat).picks, vec![face(1), Pick::Plane { id: "XY".into() }]);
    assert_eq!(plane_picks("datum-plane", &sel, flat).picks.len(), 2);
    assert_eq!(plane_picks("extrude", &sel, flat), sel);
}
