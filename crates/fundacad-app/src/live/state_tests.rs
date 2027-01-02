use super::{reach_from, refusal, wanted, Mode, State};
use fundacad_client::Doc;
use serde_json::json;
use serde_json::Value;

fn doc(n: i64) -> Doc {
    json!({"features": [{"type": "box", "n": n}]}).as_object().unwrap().clone()
}

fn sent(s: &mut State) -> Value {
    serde_json::from_str(&s.request().expect("a request").full).unwrap()
}

#[test]
fn a_dev_build_shares_with_edits_and_a_release_build_waits_for_an_opt_in() {
    assert!(reach_from(None, true));
    assert_eq!(Mode::parse(None, true), Mode::Edit);
    assert!(wanted(reach_from(None, true), Mode::parse(None, true)));
    assert!(!reach_from(None, false));
    assert_eq!(Mode::parse(None, false), Mode::Off);
    assert_eq!(Mode::parse(Some("junk"), false), Mode::Off);
    assert!(reach_from(Some(true), false));
    assert_eq!(Mode::parse(Some("read"), true), Mode::Read);
    assert_eq!(Mode::parse(Some("off"), true), Mode::Off);
    assert!(!reach_from(Some(false), true));
}

#[test]
fn a_fresh_release_config_does_not_share_until_both_settings_are_on() {
    assert!(!wanted(reach_from(None, false), Mode::parse(None, false)));
    assert!(!wanted(reach_from(Some(true), false), Mode::parse(None, false)));
    assert!(!wanted(reach_from(None, false), Mode::parse(Some("edit"), false)));
    assert!(wanted(reach_from(Some(true), false), Mode::parse(Some("read"), false)));
}

#[test]
fn the_revision_moves_only_when_the_document_does() {
    let mut s = State::default();
    s.show("a", &doc(1), "Part", true, None);
    let first = sent(&mut s);
    assert_eq!(first["op"], "session_host");
    assert_eq!(first["revision"], 1);
    assert_eq!(first["doc"], "a");
    assert_eq!(first["status"]["canEdit"], true);
    s.show("a", &doc(1), "Part", true, None);
    assert!(s.request().is_none());
    s.show("a", &doc(2), "Part", true, None);
    assert_eq!(sent(&mut s)["revision"], 2);
}

#[test]
fn an_applied_edit_and_its_revision_go_out_together() {
    let mut s = State::default();
    s.show("a", &doc(1), "Part", true, None);
    let _ = sent(&mut s);
    s.applied("p1");
    s.refused("p2", "busy");
    s.show("a", &doc(2), "Part", true, None);
    let v = sent(&mut s);
    assert_eq!(v["revision"], 2);
    assert_eq!(v["status"]["applied"], json!(["p1"]));
    assert_eq!(v["status"]["refused"][0]["id"], "p2");
}

#[test]
fn another_document_starts_a_fresh_status_on_a_revision_that_never_goes_back() {
    let mut s = State::default();
    s.show("a", &doc(1), "Part", true, None);
    s.applied("p1");
    let _ = sent(&mut s);
    s.show("b", &doc(1), "Other", false, None);
    let v = sent(&mut s);
    assert_eq!(v["doc"], "b");
    assert_eq!(v["revision"], 2);
    assert_eq!(v["status"]["applied"], json!([]));
    assert_eq!(v["status"]["canEdit"], false);
}

#[test]
fn read_only_another_document_and_busy_refuse_by_name() {
    let d = json!({});
    assert!(refusal(Mode::Read, true, true, false, Some(&d)).unwrap().contains("read-only"));
    assert!(refusal(Mode::Edit, false, false, false, Some(&d)).unwrap().contains("another document"));
    assert!(refusal(Mode::Edit, true, true, true, Some(&d)).unwrap().contains("busy"));
    assert!(refusal(Mode::Edit, true, true, false, None).is_some());
    assert!(refusal(Mode::Edit, true, true, false, Some(&d)).is_none());
}

#[test]
fn an_unchanged_document_beats_without_it_and_a_changed_one_is_sent_whole() {
    let mut s = State::default();
    s.show("a", &doc(1), "Part", true, None);
    let first = s.request().unwrap();
    let beat: Value = serde_json::from_str(&first.beat).unwrap();
    assert!(beat.get("document").is_none());
    assert_eq!(beat["revision"], 1);
    assert!(!s.differs("a", &doc(1), None));
    assert!(s.differs("a", &doc(2), None));
    assert!(s.differs("b", &doc(1), None));
    s.refused("p1", "busy");
    assert_eq!(s.request().unwrap().copy, first.copy);
}

#[test]
fn body_ids_a_build_learned_go_out_without_refusing_the_edit_an_assistant_makes_meanwhile() {
    let mut s = State::default();
    s.show("a", &doc(1), "Part", true, None);
    let first = s.request().unwrap();
    let mut learned = doc(1);
    learned.insert("bodyIds".into(), json!({"box1:0": "body1"}));
    assert!(s.holds(Some(1), "a", &learned), "nobody edited the document");

    assert!(s.differs("a", &learned, None));
    s.show("a", &learned, "Part", true, None);
    let second = s.request().expect("the new ids go out");
    assert_ne!(second.copy, first.copy);
    let sent: Value = serde_json::from_str(&second.full).unwrap();
    assert_eq!((&sent["revision"], &sent["document"]["bodyIds"]), (&json!(1), &learned["bodyIds"]));
    assert!(s.holds(Some(1), "a", &learned));

    learned.insert("features".into(), json!([]));
    assert!(!s.holds(Some(1), "a", &learned));
    s.show("a", &learned, "Part", true, None);
    assert_eq!(s.request().unwrap().full.matches("\"revision\":2").count(), 1);
}

#[gpui::test]
fn an_edit_of_an_assistant_leaves_the_saved_versions(app: &mut gpui::TestAppContext) {
    use crate::home::versions::{commit, live_summary};
    let Some((_files, vp, _shell, cx)) = crate::shell::test_app::open_shell(app, None) else { return };
    let mut mine = doc(1);
    commit(&mut mine, "Mine", 100).unwrap();
    let mut other = doc(3);
    commit(&mut other, "From another file", 200).unwrap();
    let mut fork = mine.clone();
    fork["versions"]["branches"]["Lid"] = fork["versions"]["branches"]["main"].clone();
    fork["features"][0]["n"] = json!(4);
    cx.update(|_, cx| {
        cx.set_global(super::Live {
            shared: Default::default(),
            host: None,
            starting: None,
            generation: Default::default(),
            failed: false,
            state: State::default(),
            guests: Vec::new(),
        });
        vp.update(cx, |v, cx| v.open_doc(mine, cx)).unwrap();
        for (sent, taken) in [(doc(2), true), (other, false), (fork, false)] {
            let open = vp.read(cx).doc().unwrap().clone();
            let state = &mut cx.global_mut::<super::Live>().state;
            state.show("d", &open, "", true, None);
            let edit =
                json!({"id": "e", "doc": "d", "baseRevision": state.revision, "document": sent, "replaces": !taken});
            super::take(edit.as_object().unwrap().clone(), Mode::Edit, Some("d"), None, &vp, cx);
            let now = vp.read(cx).doc().unwrap();
            assert_eq!(now["features"][0]["n"], json!(2), "the file with versions of its own was put in place");
            assert_eq!(cx.global::<super::Live>().state.refused.is_empty(), taken);
            let kept: Vec<String> = live_summary(now).versions.into_iter().map(|v| v.message).collect();
            assert_eq!(kept, ["Mine"]);
        }
    });
}
