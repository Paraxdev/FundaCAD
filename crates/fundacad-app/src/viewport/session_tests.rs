use serde_json::json;

use super::row_label;
use crate::selection::Pick;

fn named(id: &str) -> String {
    format!("Box {}", &id[1..])
}

#[test]
fn a_pick_list_row_names_what_it_holds_and_marks_what_this_build_lacks() {
    let edge = Pick::Edge { body: "b2".into(), edge: 3, mid: [0.0; 3], dir: None };
    let face = Pick::Face { body: "b1".into(), face: 0, point: [0.0; 3], normal: [0.0, 0.0, 1.0] };
    let sel = json!({"kind": "edge", "by": "nearest", "point": [0, 0, 0], "body": "b2"});
    assert_eq!(row_label(&sel, Some(&edge), named), ("Edge of Box 2".to_string(), true));
    assert_eq!(row_label(&sel, Some(&face), named), ("Face of Box 1".to_string(), true));
    assert_eq!(row_label(&sel, None, named), ("Edge not on this build".to_string(), false));
    let gone_face = json!({"kind": "face", "by": "nearest", "point": [0, 0, 0], "body": "b2"});
    assert_eq!(row_label(&gone_face, None, named), ("Face not on this build".to_string(), false));
    let body = Pick::Body { body: "b3".into() };
    assert_eq!(row_label(&json!("b3"), Some(&body), named), ("Box 3".to_string(), true));
    assert_eq!(row_label(&json!("b4"), None, named), ("Box 4".to_string(), false));
}

#[test]
fn ok_on_an_ambient_move_that_never_moved_and_made_no_scale_writes_nothing() {
    use super::finish_ok;
    let mut seen = Vec::new();
    for ok in [false, true] {
        for ambient in [false, true] {
            for still in [false, true] {
                for companion in [false, true] {
                    seen.push(finish_ok(ok, ambient, still, companion));
                }
            }
        }
    }
    #[rustfmt::skip]
    let want = vec![
        false, false, false, false, false, false, false, false,
        true, true, true, true, true, true, false, true,
    ];
    assert_eq!(seen, want);
}

#[test]
fn a_viewport_click_settles_only_a_move_the_selection_gizmo_started() {
    use super::click_settles;
    use crate::tools::run::ToolRun;
    let mut run = ToolRun::new(Default::default(), "Move".into(), "Add Move 3".into(), "move3".into(), vec![]);
    assert!(!click_settles(None));
    assert!(!click_settles(Some(&run)));
    run.ambient = true;
    assert!(click_settles(Some(&run)));
}
