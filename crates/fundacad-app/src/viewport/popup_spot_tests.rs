use glam::Vec3;
use serde_json::json;

use super::model_point;

#[test]
fn an_extrude_hangs_its_popup_past_the_centre_of_its_profiles() {
    let f = json!({"type": "extrude", "regions": [[0, 0, 0], [10, 4, 0]]});
    assert_eq!(model_point(&f, &[]), Some((Vec3::new(5., 2., 0.), [28., 28.])));
}

#[test]
fn an_extrude_with_no_profile_yet_has_no_spot() {
    assert_eq!(model_point(&json!({"type": "extrude", "regions": []}), &[]), None);
}

#[test]
fn a_face_tool_hangs_it_by_the_first_face_at_the_cursor_offset() {
    let face = json!({"body": "b", "point": [1, 2, 3]});
    let shell = json!({"type": "shell", "faces": [face.clone()]});
    assert_eq!(model_point(&shell, &[]), Some((Vec3::new(1., 2., 3.), [16., 16.])));
    let pp = json!({"type": "press-pull", "face": face});
    assert_eq!(model_point(&pp, &[]), Some((Vec3::new(1., 2., 3.), [16., 16.])));
}

#[test]
fn a_tool_with_no_popup_has_no_spot() {
    assert_eq!(model_point(&json!({"type": "fillet", "edges": []}), &[]), None);
}

#[test]
fn a_click_commits_the_popup_tools_and_a_circular_pattern_keeps_the_part_for_its_axis() {
    use super::click_commits;
    assert!(click_commits("shell", true));
    assert!(click_commits("patternCircular", false));
    assert!(!click_commits("patternCircular", true));
    assert!(!click_commits("fillet", false));
}
