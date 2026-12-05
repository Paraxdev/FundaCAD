use super::{refusal, Mode, State};
use fundacad_client::Doc;
use serde_json::json;
use serde_json::Value;

fn doc(n: i64) -> Doc {
    json!({"features": [{"type": "box", "n": n}]}).as_object().unwrap().clone()
}

fn sent(s: &mut State) -> Value {
    serde_json::from_str(&s.request().expect("a request")).unwrap()
}

#[test]
fn a_dev_build_allows_edits_and_a_release_build_asks_until_chosen() {
    assert_eq!(Mode::parse(None, true), Mode::Edit);
    assert_eq!(Mode::parse(None, false), Mode::Ask);
    assert_eq!(Mode::parse(Some("read"), true), Mode::Read);
    assert_eq!(Mode::parse(Some("off"), false), Mode::Off);
    assert_eq!(Mode::parse(Some("junk"), false), Mode::Ask);
    assert_eq!(Mode::Ask.id(), "edit");
}

#[test]
fn the_revision_moves_only_when_the_document_does() {
    let mut s = State::default();
    s.show("a", &doc(1), "Part", true);
    let first = sent(&mut s);
    assert_eq!(first["op"], "session_host");
    assert_eq!(first["revision"], 1);
    assert_eq!(first["doc"], "a");
    assert_eq!(first["status"]["canEdit"], true);
    s.show("a", &doc(1), "Part", true);
    assert!(s.request().is_none());
    s.show("a", &doc(2), "Part", true);
    assert_eq!(sent(&mut s)["revision"], 2);
}

#[test]
fn an_applied_edit_and_its_revision_go_out_together() {
    let mut s = State::default();
    s.show("a", &doc(1), "Part", true);
    let _ = sent(&mut s);
    s.applied("p1");
    s.refused("p2", "busy");
    s.show("a", &doc(2), "Part", true);
    let v = sent(&mut s);
    assert_eq!(v["revision"], 2);
    assert_eq!(v["status"]["applied"], json!(["p1"]));
    assert_eq!(v["status"]["refused"][0]["id"], "p2");
}

#[test]
fn another_document_starts_a_fresh_status_on_a_revision_that_never_goes_back() {
    let mut s = State::default();
    s.show("a", &doc(1), "Part", true);
    s.applied("p1");
    let _ = sent(&mut s);
    s.show("b", &doc(1), "Other", false);
    let v = sent(&mut s);
    assert_eq!(v["doc"], "b");
    assert_eq!(v["revision"], 2);
    assert_eq!(v["status"]["applied"], json!([]));
    assert_eq!(v["status"]["canEdit"], false);
}

#[test]
fn read_only_ask_and_busy_refuse_by_name() {
    let d = json!({});
    assert!(refusal(Mode::Read, false, Some(&d)).unwrap().contains("read-only"));
    assert!(refusal(Mode::Ask, false, Some(&d)).is_some());
    assert!(refusal(Mode::Edit, true, Some(&d)).unwrap().contains("busy"));
    assert!(refusal(Mode::Edit, false, None).is_some());
    assert!(refusal(Mode::Edit, false, Some(&d)).is_none());
}
