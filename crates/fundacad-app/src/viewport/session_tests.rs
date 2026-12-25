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
fn ok_on_an_ambient_or_new_move_that_never_moved_and_made_no_scale_writes_nothing() {
    use super::finish_ok;
    let mut seen = Vec::new();
    for ok in [false, true] {
        for ambient in [false, true] {
            for added in [false, true] {
                for still in [false, true] {
                    for companion in [false, true] {
                        seen.push(finish_ok(ok, ambient, added, still, companion));
                    }
                }
            }
        }
    }
    #[rustfmt::skip]
    let want = vec![
        false, false, false, false, false, false, false, false, false, false, false, false, false, false, false, false,
        true, true, true, true, true, true, false, true, true, true, false, true, true, true, false, true,
    ];
    assert_eq!(seen, want);
}

#[test]
fn a_viewport_click_settles_only_a_move_the_selection_gizmo_started() {
    use super::click_settles;
    use crate::viewport::ToolRun;
    let mut run = ToolRun::new(Default::default(), "Move".into(), "Add Move 3".into(), "move3".into(), vec![]);
    assert!(!click_settles(None));
    assert!(!click_settles(Some(&run)));
    run.ambient = true;
    assert!(click_settles(Some(&run)));
}

fn opened(features: serde_json::Value) -> crate::tools::Doc {
    match json!({ "features": features }) {
        serde_json::Value::Object(m) => m,
        _ => unreachable!(),
    }
}

#[test]
fn only_an_added_move_that_moves_nothing_opens_without_a_build() {
    use super::opens_still;
    let base = json!({"id": "f1", "type": "box", "size": 12.5});
    let still = json!({"id": "m3", "type": "move", "bodies": ["b2", "b9"], "dx": 0.0, "dy": 0.0, "rz": 0.0});
    let before = opened(json!([base]));
    let with = |f: serde_json::Value| opened(json!([base, f]));
    let mut seen = Vec::new();
    for (name, after) in [
        ("still", with(still.clone())),
        ("no fields", with(json!({"id": "m3", "type": "move", "bodies": ["b2"]}))),
        ("tiny", with(json!({"id": "m3", "type": "move", "bodies": ["b2"], "dx": 1e-10, "ry": -1e-10}))),
        ("moved", with(json!({"id": "m3", "type": "move", "bodies": ["b2", "b9"], "dx": 0.0, "dy": -2.5}))),
        ("turned", with(json!({"id": "m3", "type": "move", "bodies": ["b2"], "rx": 15.0}))),
        ("scaled", with(json!({"id": "m3", "type": "move", "bodies": ["b2"], "scale": 1.75}))),
        ("unit scale", with(json!({"id": "m3", "type": "move", "bodies": ["b2"], "scale": 1.0}))),
        ("no bodies", with(json!({"id": "m3", "type": "move", "bodies": []}))),
        ("duplicate", with(json!({"id": "m3", "type": "duplicate", "bodies": ["b2"]}))),
        ("with another", opened(json!([base, {"id": "p1", "type": "datumPlane"}, still]))),
    ] {
        seen.push((name, opens_still(&before, &after, "m3")));
    }
    seen.push(("already there", opens_still(&with(still.clone()), &with(still.clone()), "m3")));
    seen.push(("other id", opens_still(&before, &with(still), "m4")));
    assert_eq!(
        seen,
        vec![
            ("still", true),
            ("no fields", true),
            ("tiny", true),
            ("moved", false),
            ("turned", false),
            ("scaled", false),
            ("unit scale", true),
            ("no bodies", false),
            ("duplicate", false),
            ("with another", false),
            ("already there", false),
            ("other id", false),
        ]
    );
}

#[test]
fn a_double_click_ends_another_steps_edit_before_it_opens_and_keeps_its_own() {
    use super::{step_open, StepOpen};
    assert_eq!(step_open("fillet2", None), StepOpen::Open);
    assert_eq!(step_open("fillet2", Some("fillet1")), StepOpen::EndThenOpen);
    assert_eq!(step_open("fillet2", Some("fillet2")), StepOpen::AlreadyOpen);
}

#[test]
fn a_double_click_on_the_step_the_tool_edits_keeps_the_tool_running() {
    use gpui::{AppContext as _, TestAppContext};

    use crate::viewport::{ToolRun, Viewport};
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|w, cx| {
        v.update(cx, |v, cx| {
            assert_eq!(v.editing_step(), None);
            v.tool = Some(ToolRun::new(Default::default(), "Fillet".into(), "Fillet".into(), "fillet1".into(), vec![]));
            assert_eq!(v.editing_step(), Some("fillet1"));
            assert!(v.open_step("fillet1", w, cx));
            assert_eq!(v.editing_step(), Some("fillet1"));
        })
    });
}

#[test]
fn a_tool_that_cannot_finish_stays_and_opens_no_other_step() {
    use gpui::{AppContext as _, TestAppContext};

    use crate::viewport::{ToolRun, Viewport};
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|w, cx| {
        v.update(cx, |v, cx| {
            v.tool = Some(ToolRun::new(Default::default(), "Fillet".into(), "Fillet".into(), "fillet1".into(), vec![]));
            assert!(!v.end_editing(cx));
            assert!(!v.open_step("sketch1", w, cx));
            assert_eq!(v.editing_step(), Some("fillet1"));
        })
    });
}
