use serde_json::json;

use super::*;

fn highlight(seq: i64, step: i64) -> Value {
    json!({"kind": "highlight", "seq": seq, "step": step, "of": 3, "caption": "Click Fillet", "target": {"ui": "pick:fillet"}})
}

fn wait(seq: i64, until: &str) -> Value {
    json!({"kind": "wait", "seq": seq, "until": [until]})
}

#[test]
fn a_command_is_taken_once_and_next_answers_the_wait() {
    let now = Snapshot::default();
    let mut s = Session::default();
    s.apply(&[highlight(1, 1), wait(2, "next")], &now);
    assert!(s.unlocated() && s.waiting());
    assert!(s.located(Found::Yes) && !s.located(Found::Yes));
    s.next();
    assert!(s.showing().is_none());
    s.apply(&[highlight(1, 1), wait(2, "next")], &now);
    let state = s.json();
    assert_eq!(state["ack"], 2);
    assert_eq!(state["step"]["next"], true);
    assert_eq!(state["wait"]["done"], "next");
}

#[test]
fn next_pressed_before_the_wait_came_still_counts() {
    let now = Snapshot::default();
    let mut s = Session::default();
    s.apply(&[highlight(1, 1)], &now);
    s.next();
    s.apply(&[wait(2, "next")], &now);
    assert_eq!(s.json()["wait"]["done"], "next");
}

#[test]
fn stop_says_where_and_counts_up() {
    let mut s = Session::default();
    s.apply(&[highlight(1, 2), wait(2, "tool")], &Snapshot::default());
    s.stop();
    let state = s.json();
    assert!(!s.active() && state["step"].is_null());
    assert_eq!(state["stopped"], json!({"n": 1, "step": 2, "of": 3}));
    assert_eq!(state["wait"]["done"], "stopped");
    assert_eq!(state["wait"]["what"], "the user stopped the guide at step 2 of 3, everything is cleared");
    s.stop();
    assert_eq!(s.json()["stopped"]["n"], 2);
}

#[test]
fn a_folded_target_names_what_opens_it() {
    let mut s = Session::default();
    s.apply(&[highlight(1, 1)], &Snapshot::default());
    s.located(Found::Via("family:cat:MODIFY".into()));
    assert_eq!(s.json()["step"]["via"], "family:cat:MODIFY");
    s.located(Found::No { missing: "no control".into(), near: vec!["pick:hole".into()] });
    let step = &s.json()["step"];
    assert_eq!((&step["found"], &step["near"]), (&json!(false), &json!(["pick:hole"])));
}
