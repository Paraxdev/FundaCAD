use glam::Vec3;
use serde_json::json;

use super::{click_commits, model_point};

#[test]
fn a_datum_plane_hangs_its_popup_beside_its_placed_origin() {
    let f = json!({"type": "datumPlane", "plane": "XY", "offset": 10});
    assert_eq!(model_point(&f, &[]), Some((Vec3::new(0., 0., 10.), [108., 16.])));
}

#[test]
fn a_move_or_split_with_no_shown_body_has_no_spot_and_a_split_click_commits() {
    assert_eq!(model_point(&json!({"type": "move"}), &[]), None);
    assert_eq!(model_point(&json!({"type": "split", "plane": "XY"}), &[]), None);
    assert!(click_commits("split", true));
    assert!(!click_commits("move", false));
}
