use super::*;
use serde_json::json;

fn doc(v: i64) -> Doc {
    json!({ "v": v }).as_object().unwrap().clone()
}

#[test]
fn ten_drags_of_one_face_undo_as_one_step() {
    let mut u = UndoStack::default();
    for v in 0..10 {
        u.record(doc(v), Some("e1 distance".into()), None);
    }
    assert_eq!(u.undo(doc(10)), Some(doc(0)));
    assert!(!u.can_undo());
    assert_eq!(u.redo(doc(0)), Some(doc(10)));
}

#[test]
fn another_key_or_a_close_starts_a_new_step() {
    let mut u = UndoStack::default();
    u.record(doc(0), Some("a".into()), None);
    u.record(doc(1), Some("b".into()), None);
    u.close();
    u.record(doc(2), Some("b".into()), None);
    u.record(doc(3), None, None);
    u.record(doc(4), None, None);
    let mut back = Vec::new();
    let mut now = doc(5);
    while let Some(d) = u.undo(now.clone()) {
        back.push(d["v"].as_i64().unwrap());
        now = d;
    }
    assert_eq!(back, [4, 3, 2, 1, 0]);
}

#[test]
fn a_new_step_drops_the_redo_and_an_undo_ends_the_merge() {
    let mut u = UndoStack::default();
    u.record(doc(0), Some("a".into()), None);
    assert_eq!(u.undo(doc(1)), Some(doc(0)));
    u.record(doc(0), Some("a".into()), None);
    assert!(!u.can_redo());
    assert!(u.can_undo());
    assert_eq!(u.undo(doc(2)), Some(doc(0)));
    u.record(doc(0), Some("a".into()), None);
    u.record(doc(2), Some("a".into()), None);
    assert_eq!(u.undo(doc(3)), Some(doc(0)), "the second drag merged into the first after the undo");
}

#[test]
fn a_step_goes_by_its_own_label_or_by_what_changed() {
    let named =
        |n: &str| json!({ "features": [{"id": "f1", "type": "fillet", "name": n}] }).as_object().unwrap().clone();
    let mut u = UndoStack::default();
    assert_eq!(u.label(true, &named("A")), None);
    u.record(named("A"), None, None);
    assert_eq!(u.label(true, &named("B")).as_deref(), Some("Rename A"));
    assert_eq!(u.label(false, &named("B")), None);
    u.record(named("B"), None, Some("Move B".into()));
    assert_eq!(u.label(true, &named("C")).as_deref(), Some("Move B"));
    let back = u.undo(named("C")).unwrap();
    assert_eq!(u.label(false, &back).as_deref(), Some("Move B"), "the label travels with the step");
    assert_eq!(u.label(true, &back).as_deref(), Some("Rename A"));
}

#[test]
fn a_reference_image_insert_and_an_opacity_drag_undo_one_step_each() {
    use crate::refimage::{self, Anchor};
    let opacity = |d: &Doc| refimage::list(d).first().map(|r| r.opacity);
    let mut u = UndoStack::default();
    let mut now = Doc::new();
    u.record(now.clone(), None, None);
    refimage::insert(
        &mut now,
        refimage::entry("ri1", "a.png", &"0".repeat(32), "image/png", [4, 2], &Anchor::Named("XY".into())),
    );
    for o in [0.4, 0.3, 0.2] {
        u.record(now.clone(), Some("refImage:ri1:opacity".into()), None);
        let mut change = serde_json::Map::new();
        change.insert("opacity".into(), json!(o));
        refimage::patch(&mut now, "ri1", &change).unwrap();
    }
    u.close();
    assert_eq!(opacity(&now), Some(0.2));
    let before_drag = u.undo(now.clone()).unwrap();
    assert_eq!(opacity(&before_drag), Some(0.5));
    let before_insert = u.undo(before_drag).unwrap();
    assert!(refimage::list(&before_insert).is_empty());
    assert!(!u.can_undo());
}

#[test]
fn a_cancelled_drag_takes_its_open_step_back_and_leaves_the_earlier_ones() {
    let mut u = UndoStack::default();
    u.record(doc(0), None, None);
    u.close();
    assert_eq!(u.take_open("refImage:ri1:move"), None, "nothing open under that key");
    for v in [1, 2, 3] {
        u.record(doc(v), Some("refImage:ri1:move".into()), None);
    }
    assert_eq!(u.take_open("refImage:ri1:move"), Some(doc(1)));
    assert_eq!(u.take_open("refImage:ri1:move"), None, "taken once");
    assert_eq!(u.undo(doc(1)), Some(doc(0)));
    assert!(!u.can_undo());
}

#[test]
fn a_closed_drag_step_is_not_taken_by_a_later_cancel() {
    let mut u = UndoStack::default();
    u.record(doc(0), Some("refImage:ri1:move".into()), None);
    u.close();
    assert_eq!(u.take_open("refImage:ri1:move"), None);
    assert!(u.can_undo());
}

#[test]
fn a_held_session_stops_undo_and_redo_at_its_start() {
    let mut u = UndoStack::default();
    u.record(doc(0), None, None);
    u.record(doc(1), None, None);
    assert_eq!(u.undo(doc(2)), Some(doc(1)));
    u.hold();
    assert_eq!((u.can_undo(), u.can_redo()), (false, false));
    assert_eq!((u.undo(doc(1)), u.redo(doc(1))), (None, None), "the older redo step is not the session's");
    u.record(doc(1), None, None);
    assert_eq!(u.undo(doc(5)), Some(doc(1)));
    assert_eq!((u.undo(doc(1)), u.label(true, &doc(1))), (None, None));
    assert_eq!(u.redo(doc(1)), Some(doc(5)));
    u.release();
    assert_eq!(u.undo(doc(5)), Some(doc(1)));
    assert_eq!(u.undo(doc(1)), Some(doc(0)));
}

#[test]
fn a_session_does_not_merge_into_a_step_from_before_it() {
    let mut u = UndoStack::default();
    u.record(doc(0), Some("a".into()), None);
    u.hold();
    u.record(doc(1), Some("a".into()), None);
    assert_eq!(u.undo(doc(2)), Some(doc(1)));
}

#[test]
fn a_session_at_the_limit_still_stops_undo_at_its_start() {
    let mut u = UndoStack::default();
    for v in 0..200 {
        u.record(doc(v), None, None);
    }
    u.hold();
    u.record(doc(1000), None, None);
    u.record(doc(1001), None, None);
    assert_eq!(u.undo(doc(1002)), Some(doc(1001)));
    assert_eq!(u.undo(doc(1001)), Some(doc(1000)));
    assert_eq!(u.undo(doc(1000)), None);
}

fn redoable() -> UndoStack {
    let mut u = UndoStack::default();
    u.record(doc(0), None, None);
    assert_eq!(u.undo(doc(1)), Some(doc(0)));
    u
}

#[test]
fn a_step_taken_back_at_once_brings_the_redo_back() {
    let mut u = redoable();
    u.record(doc(0), Some("a".into()), None);
    assert_eq!(u.take_open("b"), None);
    assert!(!u.can_redo());
    assert_eq!(u.take_open("a"), Some(doc(0)));
    assert_eq!(u.redo(doc(0)), Some(doc(1)));

    let mut u = redoable();
    u.record(doc(0), Some("a".into()), None);
    u.close();
    u.amend("a", true, |_| panic!("no step came after it"));
    assert!(!u.can_undo());
    assert_eq!(u.redo(doc(0)), Some(doc(1)));
}

#[test]
fn a_session_cannot_redo_past_its_start_after_a_step_taken_back() {
    let mut u = redoable();
    u.hold();
    u.record(doc(0), Some("a".into()), None);
    u.take_open("a");
    assert!(!u.can_redo());
    u.release();
    assert!(u.can_redo());

    let mut u = redoable();
    u.record(doc(0), Some("a".into()), None);
    u.hold();
    u.amend("a", true, |_| ());
    assert!(!u.can_undo() && !u.can_redo());
}

#[test]
fn a_step_amended_under_later_ones_leaves_no_trace_of_what_it_did() {
    let steps = || {
        let mut u = redoable();
        u.record(doc(0), Some("a".into()), None);
        u.record(doc(9), None, None);
        u.record(doc(9), None, None);
        u
    };
    let mut u = steps();
    u.amend("a", true, |d| *d = doc(0));
    assert_eq!([u.undo(doc(5)), u.undo(doc(0)), u.undo(doc(0))], [Some(doc(0)), Some(doc(0)), None]);
    let mut u = steps();
    u.amend("a", false, |d| *d = doc(3));
    let back = [u.undo(doc(5)), u.undo(doc(3)), u.undo(doc(3)), u.undo(doc(0))];
    assert_eq!(back, [Some(doc(3)), Some(doc(3)), Some(doc(0)), None]);
    let mut u = steps();
    u.amend("b", true, |_| panic!("no such step"));
    assert_eq!(u.undo(doc(5)), Some(doc(9)));
}

#[test]
fn a_canceled_session_leaves_the_steps_from_before_it() {
    let mut u = UndoStack::default();
    u.record(doc(0), None, None);
    u.hold();
    u.record(doc(1), Some("a".into()), None);
    u.record(doc(2), None, None);
    assert_eq!(u.undo(doc(3)), Some(doc(2)));
    u.rewind();
    u.release();
    assert!(!u.can_redo());
    assert_eq!(u.undo(doc(1)), Some(doc(0)));
    assert!(!u.can_undo());
}

#[test]
fn a_canceled_session_brings_back_the_redo_and_the_steps_from_before_it() {
    let mut u = UndoStack::default();
    for v in 0..limit() as i64 {
        u.record(doc(v), None, None);
    }
    let now = u.undo(doc(limit() as i64)).unwrap();
    u.hold();
    for v in 0..limit() as i64 + 5 {
        u.record(doc(1000 + v), None, None);
    }
    assert!(!u.can_redo());
    u.rewind();
    assert!(!u.can_undo() && !u.can_redo(), "the session still runs");
    u.release();
    assert_eq!(u.redo(now), Some(doc(limit() as i64)));
    let mut left = 0;
    while u.undo(doc(0)).is_some() {
        left += 1;
    }
    assert_eq!(left, limit(), "the session pushed older steps out");
}

#[test]
fn an_undo_keeps_the_versions_saved_since_and_goes_back_to_the_branch_of_its_step() {
    use crate::home::versions::{branch_log, commit, live_summary, start_branch};
    let feature = |n: i64| json!([{ "id": "f1", "type": "box", "width": n }]);
    let mut now = json!({ "features": feature(1) }).as_object().unwrap().clone();
    let mut u = UndoStack::default();
    commit(&mut now, "One", 100).unwrap();
    u.record(now.clone(), None, None);
    now.insert("features".into(), feature(2));
    commit(&mut now, "Two", 200).unwrap();
    let first = branch_log(&live_summary(&now), "main")[1].id.clone();
    u.record(now.clone(), None, None);
    start_branch(&mut now, "side", &first).unwrap();

    let kept = |d: &Doc| {
        let s = live_summary(d);
        (s.current.clone(), s.versions.len(), s.branches.len(), d["features"][0]["width"].as_i64())
    };
    let back = u.undo(now).unwrap();
    assert_eq!(kept(&back), ("main".into(), 2, 2, Some(2)));
    let back = u.undo(back).unwrap();
    assert_eq!(kept(&back), ("main".into(), 2, 2, Some(1)));
    let on = u.redo(back).unwrap();
    let on = u.redo(on).unwrap();
    assert_eq!(kept(&on), ("side".into(), 2, 2, Some(1)));
}
