use glam::Vec3;
use serde_json::json;

use super::{click_commits, click_passes_through, fit_x, model_point};

#[test]
fn a_datum_plane_hangs_its_popup_beside_its_placed_origin() {
    let f = json!({"type": "datumPlane", "plane": "XY", "offset": 10});
    assert_eq!(model_point(&f, &[]), Some((Vec3::new(0., 0., 10.), [108., 16.])));
}

#[test]
fn a_move_or_split_with_no_shown_body_has_no_spot() {
    assert_eq!(model_point(&json!({"type": "move"}), &[]), None);
    assert_eq!(model_point(&json!({"type": "split", "plane": "XY"}), &[]), None);
}

#[test]
fn a_click_off_the_handles_commits_move_split_and_the_datum_plane_and_a_move_still_selects() {
    for ty in ["split", "move", "duplicate", "datumPlane"] {
        assert!(click_commits(ty, true) && click_commits(ty, false), "{ty}");
    }
    assert!(click_passes_through("move") && click_passes_through("duplicate"));
    assert!(!click_passes_through("split") && !click_passes_through("datumPlane"));
}

#[test]
fn a_popup_that_would_run_under_the_view_controls_flips_left_of_the_gizmo_or_is_held_clear() {
    assert_eq!(fit_x(500., 113., 300., 12., 1060.), 613.);
    assert_eq!(fit_x(900., 113., 300., 12., 1060.), 487.);
    assert_eq!(fit_x(300., 113., 300., 12., 500.), 200.);
    assert_eq!(fit_x(100., 113., 900., 12., 500.), 12.);
    assert_eq!(fit_x(720., 104., 365., 288., 1068.), 288.);
    assert_eq!(fit_x(560., 104., 410., 288., 1068.), 658.);
}

#[test]
fn a_popup_of_a_point_past_the_right_edge_ends_before_it() {
    assert_eq!(fit_x(1137., 16., 146., 12., 1065.), 919.);
    assert_eq!(fit_x(1500., 16., 146., 12., 1065.), 919.);
}

#[test]
fn a_gizmo_under_the_left_cards_keeps_its_popup_against_their_edge() {
    assert_eq!(fit_x(100., 50., 200., 288., 1068.), 288.);
    assert_eq!(fit_x(250., 104., 200., 288., 1068.), 354.);
}
