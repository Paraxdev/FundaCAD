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
    assert!(!click_commits("fillet", true));
}

#[test]
fn a_click_on_nothing_commits_a_primitive_or_a_plugins_part_and_one_on_the_model_does_not() {
    use super::click_commits;
    for ty in ["box", "cylinder", "sphere", "boss", "fastener"] {
        assert!(click_commits(ty, false), "{ty}");
        assert!(!click_commits(ty, true), "{ty}");
    }
}

fn block(id: &str, min: Vec3, max: Vec3) -> std::sync::Arc<crate::viewport::scene::Body> {
    let b = crate::viewport::scene::tests::block(min, max, "ex1");
    std::sync::Arc::new(crate::viewport::scene::Body { id: id.into(), ..b })
}

#[test]
fn a_face_with_no_point_hangs_the_popup_by_the_middle_of_its_body_not_the_origin() {
    use super::body_centre;
    let shown = [block("a", Vec3::ZERO, Vec3::splat(2.)), block("b", Vec3::splat(10.), Vec3::splat(14.))];
    let tracked = json!({"type": "shell", "faces": [{"kind": "face", "by": "tracked", "body": "b"}]});
    assert_eq!(model_point(&tracked, &shown), None);
    assert_eq!(body_centre(&tracked, &shown), Some(Vec3::splat(12.)));
    let whole = json!({"type": "extrude", "sketch": "s1"});
    assert_eq!(body_centre(&whole, &shown), Some(Vec3::splat(7.)));
    assert_eq!(body_centre(&whole, &[]), None);
}

#[test]
fn a_face_centre_lies_on_the_face_and_faces_its_way() {
    use super::face_centre;
    let body = crate::viewport::scene::SceneBody::new(block("a", Vec3::ZERO, Vec3::new(4., 6., 8.)));
    let (at, n) = face_centre(&body, 5).expect("the +Z face");
    assert_eq!(at.z, 8.);
    assert!(at.x > 0. && at.x < 4. && at.y > 0. && at.y < 6.);
    assert_eq!(n, Vec3::Z);
    assert_eq!(face_centre(&body, 9), None);
}

fn body(id: &str) -> crate::selection::Pick {
    crate::selection::Pick::Body { body: id.into() }
}

#[test]
fn a_move_or_duplicate_gives_back_its_bodies_as_picks() {
    use super::moving_picks;
    let many = json!({"type": "move", "bodies": ["b2", "b7"], "translate": [3.5, -1.2, 0.8]});
    assert_eq!(moving_picks(&many), vec![body("b2"), body("b7")]);
    let dup = json!({"type": "duplicate", "bodies": ["b2", "b7"]});
    assert_eq!(moving_picks(&dup), vec![body("b2"), body("b7")]);
    assert_eq!(moving_picks(&json!({"type": "move", "bodies": ["b4"]})), vec![body("b4")]);
    assert_eq!(moving_picks(&json!({"type": "move", "bodies": []})), vec![]);
    assert_eq!(moving_picks(&json!({"type": "move"})), vec![]);
}

#[test]
fn a_tool_that_moves_nothing_gives_no_picks() {
    use super::moving_picks;
    let face = json!({"type": "offsetFace", "bodies": ["b2"], "faces": [{"body": "b2", "point": [1, 2, 3]}]});
    assert_eq!(moving_picks(&face), vec![]);
    assert_eq!(moving_picks(&json!({"bodies": ["b2"]})), vec![]);
}

#[test]
fn merging_the_moving_bodies_adds_only_the_ones_not_selected() {
    use super::merge_picks;
    let mut picks = vec![];
    assert!(!merge_picks(&mut picks, vec![]));
    assert_eq!(picks, vec![]);
    assert!(merge_picks(&mut picks, vec![body("b2")]));
    assert_eq!(picks, vec![body("b2")]);
    assert!(merge_picks(&mut picks, vec![body("b2"), body("b7"), body("b9")]));
    assert_eq!(picks, vec![body("b2"), body("b7"), body("b9")]);
    assert!(!merge_picks(&mut picks, vec![body("b7"), body("b9")]));
    assert_eq!(picks, vec![body("b2"), body("b7"), body("b9")]);
}
