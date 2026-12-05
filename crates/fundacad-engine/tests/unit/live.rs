use fundacad_engine::live::*;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

const APP: &str = "app";
const AGENT: &str = "agent";
const OTHER: &str = "other";

fn session() -> (LiveSession, Arc<AtomicU64>) {
    let t = Arc::new(AtomicU64::new(1000.0f64.to_bits()));
    let c = t.clone();
    (LiveSession::new(Box::new(move || f64::from_bits(c.load(Ordering::SeqCst)))), t)
}

fn advance(t: &AtomicU64, by: f64) {
    t.store((f64::from_bits(t.load(Ordering::SeqCst)) + by).to_bits(), Ordering::SeqCst);
}

fn doc(n: usize) -> Value {
    json!({"parameters": {}, "features": (0..n).map(|i| json!({"id": format!("f{i}"), "type": "box"})).collect::<Vec<_>>()})
}

fn publish(s: &mut LiveSession, host: &str, d: Value, rev: i64) -> Value {
    s.publish(host, d, rev, Value::Null, Value::Null)
}

/// The `n` of a `p<nonce>-<n>` proposal id.
fn seq(id: &Value) -> u64 {
    id.as_str().and_then(|s| s.rsplit_once('-')).and_then(|(_, n)| n.parse().ok()).unwrap_or(0)
}

fn features(v: &Value) -> usize {
    v["features"].as_array().map_or(0, Vec::len)
}

#[test]
fn nothing_is_shared_until_an_app_shares_it() {
    let (mut s, _) = session();
    let st = s.state(Some(AGENT), None);
    assert_eq!(st["attached"], false);
    assert!(st["document"].is_null());
    let r = s.propose(AGENT, doc(1), 0, None, None);
    assert_eq!((r["ok"].clone(), r["reason"].clone()), (json!(false), json!("no-host")));
}

#[test]
fn a_guest_reads_exactly_what_the_app_published() {
    let (mut s, _) = session();
    s.publish(APP, doc(3), 7, json!("spool.funda"), json!({"errors": []}));
    let st = s.state(Some(AGENT), None);
    assert_eq!(st["attached"], true);
    assert_eq!((st["revision"].clone(), st["title"].clone()), (json!(7), json!("spool.funda")));
    assert_eq!(features(&st["document"]), 3);
}

#[test]
fn a_guest_cannot_install_a_document_only_offer_one() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(3), 7);
    let r = s.propose(AGENT, doc(99), 7, Some(&json!("add a hole")), None);
    assert_eq!(r["ok"], true);
    assert_eq!(seq(&r["proposal"]), 1);
    let st = s.state(Some(OTHER), None);
    assert_eq!(features(&st["document"]), 3);
    assert_eq!(st["revision"], 7);
}

#[test]
fn the_host_collects_proposals_once() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(3), 7);
    s.propose(AGENT, doc(4), 7, Some(&json!("add a hole")), None);
    let got = publish(&mut s, APP, doc(3), 7);
    let p = &got["proposals"];
    assert_eq!(p.as_array().unwrap().len(), 1);
    assert_eq!(p[0]["note"], "add a hole");
    assert_eq!(features(&p[0]["document"]), 4);
    let keys: Vec<&String> = p[0].as_object().unwrap().keys().collect();
    assert_eq!(keys, ["id", "guest", "name", "note", "baseRevision", "document", "at"]);
    assert_eq!(publish(&mut s, APP, doc(4), 8)["proposals"], json!([]));
}

#[test]
fn an_edit_against_an_older_document_is_refused() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(3), 7);
    publish(&mut s, APP, doc(5), 8);
    let r = s.propose(AGENT, doc(4), 7, None, None);
    assert_eq!((r["ok"].clone(), r["reason"].clone(), r["revision"].clone()), (json!(false), json!("stale"), json!(8)));
    assert!(r["message"].as_str().unwrap().contains("8"));
    assert_eq!(s.propose(AGENT, doc(4), 8, None, None)["ok"], true);
}

#[test]
fn a_backlog_is_refused_rather_than_grown() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(1), 1);
    for _ in 0..MAX_PENDING {
        assert_eq!(s.propose(AGENT, doc(2), 1, None, None)["ok"], true);
    }
    assert_eq!(s.propose(AGENT, doc(2), 1, None, None)["reason"], "backlog");
}

#[test]
fn a_guest_lease_is_refreshed_by_working_and_expires_by_not() {
    let (mut s, t) = session();
    publish(&mut s, APP, doc(1), 1);
    s.state(Some(AGENT), Some(&json!("an assistant")));
    assert_eq!(s.guest_names(), ["an assistant"]);
    advance(&t, GUEST_TTL - 1.0);
    assert_eq!(s.guest_names(), ["an assistant"]);
    advance(&t, 2.0);
    assert!(s.guest_names().is_empty());
}

#[test]
fn an_expired_guest_takes_its_unread_proposals_with_it() {
    let (mut s, t) = session();
    publish(&mut s, APP, doc(1), 1);
    s.propose(AGENT, doc(2), 1, None, Some(&json!("an assistant")));
    advance(&t, GUEST_TTL + 1.0);
    assert_eq!(publish(&mut s, APP, doc(1), 1)["proposals"], json!([]));
}

#[test]
fn leaving_withdraws_only_that_guests_edits() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(1), 1);
    s.propose(AGENT, doc(2), 1, None, None);
    s.propose(OTHER, doc(3), 1, None, None);
    s.leave(AGENT);
    let got = publish(&mut s, APP, doc(1), 1);
    assert_eq!(got["proposals"].as_array().unwrap().len(), 1);
    assert_eq!(got["proposals"][0]["guest"], OTHER);
}

#[test]
fn a_new_host_takes_over_and_inherits_no_edits() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(3), 7);
    s.propose(AGENT, doc(4), 7, None, None);
    assert_eq!(publish(&mut s, "app2", doc(9), 1)["proposals"], json!([]));
    assert_eq!(s.state(None, None)["revision"], 1);
}

#[test]
fn only_the_host_can_end_the_session() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(3), 7);
    assert_eq!(s.release(AGENT)["ok"], false);
    assert_eq!(s.state(None, None)["attached"], true);
    assert_eq!(s.release(APP)["ok"], true);
    let st = s.state(None, None);
    assert_eq!(st["attached"], false);
    assert!(st["document"].is_null());
}

#[test]
fn a_connection_is_named_by_its_part_in_the_session() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(1), 1);
    s.state(Some(AGENT), Some(&json!("Claude")));
    assert_eq!(s.role_of(APP), json!({"who": "app"}));
    assert_eq!(s.role_of(AGENT), json!({"who": "assistant", "name": "Claude"}));
    assert_eq!(s.role_of(OTHER), json!({"who": "session"}));
}

#[test]
fn a_guest_note_is_capped() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(1), 1);
    s.propose(AGENT, doc(2), 1, Some(&json!("x".repeat(10_000))), None);
    let note = publish(&mut s, APP, doc(1), 1)["proposals"][0]["note"].as_str().unwrap().len();
    assert_eq!(note, MAX_NOTE);
}

#[test]
fn the_wire_ops_read_revisions_like_python() {
    let (mut s, _) = session();
    let req = |v: Value| v.as_object().unwrap().clone();
    let r =
        session_reply(&mut s, "c1", "session_host", &req(json!({"document": doc(1), "revision": 3.0, "title": "t"})))
            .unwrap();
    assert_eq!(r, json!({"ok": true, "guests": [], "proposals": []}));
    let r =
        session_reply(&mut s, "c2", "session_propose", &req(json!({"document": doc(2), "baseRevision": 3}))).unwrap();
    assert_eq!(r, json!({"ok": true, "proposal": r["proposal"], "revision": 3}));
    assert_eq!(seq(&r["proposal"]), 1);
    let st = session_reply(&mut s, "c2", "session_state", &req(json!({}))).unwrap();
    assert_eq!(st["guests"], json!(["c2"]));
    assert!(session_reply(&mut s, "c2", "session_nope", &req(json!({}))).is_err());
}

fn wire(s: &mut LiveSession, who: &str, op: &str, v: Value) -> Value {
    session_reply(s, who, op, v.as_object().unwrap()).unwrap()
}

fn highlight(ui: &str) -> Value {
    json!({"command": {"kind": "highlight", "target": {"ui": ui}, "caption": "here", "step": 1, "of": 3}})
}

#[test]
fn a_guide_command_reaches_the_host_once_and_never_carries_the_document() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(3), 1);
    let r = wire(&mut s, AGENT, "session_guide", highlight("pick:fillet"));
    assert_eq!(r["ok"], true);
    assert!(r.get("document").is_none());
    let seq = r["seq"].as_i64().unwrap();
    let h = wire(&mut s, APP, "session_guide", json!({"state": {"ack": seq}}));
    let cmds = h["commands"].as_array().unwrap();
    assert_eq!(cmds.len(), 1);
    assert_eq!((cmds[0]["seq"].clone(), cmds[0]["target"]["ui"].clone()), (json!(seq), json!("pick:fillet")));
    let h = wire(&mut s, APP, "session_guide", json!({"state": {"ack": seq}}));
    assert_eq!(h["commands"], json!([]));
    let g = wire(&mut s, AGENT, "session_guide", json!({}));
    assert_eq!(g["guide"]["ack"], seq);
    assert!(g["seq"].is_null());
    assert!(g.get("document").is_none());
    assert_eq!(s.guest_names(), [AGENT]);
}

#[test]
fn a_guide_needs_a_window_sharing_its_document() {
    let (mut s, _) = session();
    let r = wire(&mut s, AGENT, "session_guide", highlight("pick:fillet"));
    assert_eq!((r["ok"].clone(), r["reason"].clone()), (json!(false), json!("no-host")));
}

#[test]
fn only_the_newest_step_and_the_newest_wait_are_kept() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(1), 1);
    wire(&mut s, AGENT, "session_guide", highlight("a"));
    wire(&mut s, AGENT, "session_guide", json!({"command": {"kind": "wait", "until": "next"}}));
    wire(&mut s, AGENT, "session_guide", highlight("b"));
    let w = wire(&mut s, AGENT, "session_guide", json!({"command": {"kind": "wait", "until": "tool"}}))["seq"].clone();
    let cmds = wire(&mut s, APP, "session_guide", json!({"state": {}}))["commands"].clone();
    let got: Vec<(Value, Value)> =
        cmds.as_array().unwrap().iter().map(|c| (c["kind"].clone(), c["seq"].clone())).collect();
    assert_eq!(got, [(json!("highlight"), json!(3)), (json!("wait"), w)]);
    assert_eq!(cmds[0]["target"]["ui"], "b");
}

#[test]
fn a_leaving_or_expired_guest_takes_its_guide_commands_with_it() {
    let (mut s, t) = session();
    publish(&mut s, APP, doc(1), 1);
    wire(&mut s, AGENT, "session_guide", highlight("a"));
    s.leave(AGENT);
    assert_eq!(wire(&mut s, APP, "session_guide", json!({"state": {}}))["commands"], json!([]));
    wire(&mut s, AGENT, "session_guide", highlight("a"));
    advance(&t, GUEST_TTL + 1.0);
    assert_eq!(wire(&mut s, APP, "session_guide", json!({"state": {}}))["commands"], json!([]));
}

#[test]
fn a_new_host_inherits_no_guide() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(1), 1);
    wire(&mut s, APP, "session_guide", json!({"state": {"ack": 4}}));
    wire(&mut s, AGENT, "session_guide", highlight("a"));
    publish(&mut s, "app2", doc(1), 1);
    assert!(wire(&mut s, AGENT, "session_guide", json!({}))["guide"].is_null());
    assert_eq!(wire(&mut s, "app2", "session_guide", json!({"state": null}))["commands"], json!([]));
}

#[test]
fn only_the_host_reports_what_the_guide_shows() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(1), 1);
    let r = wire(&mut s, AGENT, "session_guide", json!({"state": {"ack": 9}}));
    assert_eq!((r["ok"].clone(), r["reason"].clone()), (json!(false), json!("not the host")));
    assert!(wire(&mut s, OTHER, "session_guide", json!({}))["guide"].is_null());
    assert!(is_session_op("session_guide"));
}

#[test]
fn a_guide_caption_and_its_keys_are_capped() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(1), 1);
    let long = "x".repeat(5000);
    wire(&mut s, AGENT, "session_guide", json!({"command": {"kind": "highlight", "caption": long, "keys": long}}));
    let c = &wire(&mut s, APP, "session_guide", json!({"state": {}}))["commands"][0];
    assert_eq!(c["caption"].as_str().unwrap().len(), MAX_CAPTION);
    assert_eq!(c["keys"].as_str().unwrap().len(), MAX_CAPTION);
}

#[test]
fn a_guide_step_without_keys_reaches_the_window_without_them() {
    let (mut s, _) = session();
    publish(&mut s, APP, doc(1), 1);
    wire(&mut s, AGENT, "session_guide", json!({"command": {"kind": "highlight", "caption": "Open Fillet"}}));
    let c = &wire(&mut s, APP, "session_guide", json!({"state": {}}))["commands"][0];
    assert_eq!(c["caption"], json!("Open Fillet"));
    assert!(c.get("keys").is_none());
}

#[test]
fn a_proposal_for_a_document_the_app_closed_never_reaches_the_next_one() {
    let (mut s, _) = session();
    s.publish_doc(APP, json!("doc-a"), doc(3), 7, Value::Null, Value::Null);
    assert_eq!(s.state(Some(AGENT), None)["doc"], "doc-a");
    let accepted = s.propose_doc(AGENT, doc(4), 7, Some(&json!("doc-a")), None, None);
    s.guide_guest(AGENT, Some(&json!({"kind": "wait", "text": "Press Next"})), None);

    // The app opened B before its next publish: what was asked for A is dropped, not handed to B.
    let handed = s.publish_doc(APP, json!("doc-b"), doc(0), 8, Value::Null, Value::Null);
    let late = s.propose_doc(AGENT, doc(5), 8, Some(&json!("doc-a")), None, None);
    let for_b = s.propose_doc(AGENT, doc(1), 8, Some(&json!("doc-b")), None, None);
    let unnamed = s.propose(AGENT, doc(2), 8, None, None);
    let next = s.publish_doc(APP, json!("doc-b"), doc(0), 8, Value::Null, Value::Null);
    let proposals: Vec<(Value, usize)> = next["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p.get("doc").cloned().unwrap_or(Value::Null), features(&p["document"])))
        .collect();
    assert_eq!(
        (accepted["ok"].clone(), handed["proposals"].clone(), late["reason"].clone(), late["message"].clone()),
        (json!(true), json!([]), json!("doc-changed"), json!("the document in the app changed, nothing was applied"))
    );
    assert_eq!((for_b["ok"].clone(), unnamed["ok"].clone()), (json!(true), json!(true)));
    assert_eq!(proposals, vec![(json!("doc-b"), 1), (json!("doc-b"), 2)]);
    assert_eq!(s.guide_host(APP, Value::Null)["commands"], json!([]), "a guide command made for A reached B");

    // A host that names no document keeps today's behaviour, and its state carries no doc.
    let (mut plain, _) = session();
    publish(&mut plain, APP, doc(1), 1);
    plain.propose(AGENT, doc(2), 1, None, None);
    assert_eq!(features(&publish(&mut plain, APP, doc(1), 1)["proposals"][0]["document"]), 2);
    assert!(plain.state(Some(AGENT), None).get("doc").is_none());
}

#[test]
fn a_whole_other_document_reaches_the_app_marked_so_it_can_refuse_it_during_an_import() {
    let (mut s, _) = session();
    s.publish_doc(APP, json!("doc-a"), doc(3), 7, Value::Null, Value::Null);
    let replacing = wire(
        &mut s,
        AGENT,
        "session_propose",
        json!({"document": doc(0), "baseRevision": 7,
        "doc": "doc-a", "replaces": true}),
    );
    let edit = wire(&mut s, AGENT, "session_propose", json!({"document": doc(4), "baseRevision": 7, "doc": "doc-a"}));
    let unmarked = wire(
        &mut s,
        AGENT,
        "session_propose",
        json!({"document": doc(5), "baseRevision": 7,
        "doc": "doc-a", "replaces": false}),
    );
    // A refused proposal leaves nothing marked behind.
    let late = s.propose_replacing(AGENT, doc(0), 7, Some(&json!("doc-b")), None, None, true);
    let handed = s.publish_doc(APP, json!("doc-a"), doc(3), 7, Value::Null, Value::Null);
    let marks: Vec<(usize, Value)> = handed["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (features(&p["document"]), p.get("replaces").cloned().unwrap_or(Value::Null)))
        .collect();
    assert_eq!(
        (replacing["ok"].clone(), edit["ok"].clone(), unmarked["ok"].clone(), late["reason"].clone()),
        (json!(true), json!(true), json!(true), json!("doc-changed"))
    );
    assert_eq!(marks, vec![(0, json!(true)), (4, Value::Null), (5, Value::Null)]);
}

fn refused_ids(s: &mut LiveSession) -> Vec<Value> {
    let st = s.state(Some(OTHER), None);
    st["status"]["refused"].as_array().cloned().unwrap_or_default().iter().map(|r| r["id"].clone()).collect()
}

#[test]
fn a_proposal_the_app_moved_past_before_collecting_it_is_refused_not_handed_over() {
    let (mut s, _) = session();
    s.publish(APP, doc(3), 7, Value::Null, json!({"refused": [{"id": "p0", "message": "import running"}]}));
    s.propose(AGENT, doc(4), 7, Some(&json!("add a hole")), None);
    s.propose(OTHER, doc(6), 7, None, None);
    // An import landed in the app between the read and the next publish.
    let handed =
        s.publish(APP, doc(5), 8, Value::Null, json!({"refused": [{"id": "p0", "message": "import running"}]}));
    let st = s.state(Some(AGENT), None);
    let refused = st["status"]["refused"].as_array().cloned().unwrap();
    assert_eq!((handed["proposals"].clone(), features(&st["document"]), refused.len()), (json!([]), 5, 3));
    assert_eq!(refused.iter().map(|r| seq(&r["id"])).collect::<Vec<_>>(), [0, 1, 2]);
    assert_eq!(refused[0]["id"], "p0");
    let why = refused[1]["message"].as_str().unwrap();
    assert!(why.contains("7 -> 8") && why.contains("doc_get") && why.contains("nothing was applied"), "{why}");

    // Control: one made against the revision now published is handed over and refused nothing more.
    s.propose(AGENT, doc(9), 8, None, None);
    let fresh = publish(&mut s, APP, doc(5), 8);
    assert_eq!(fresh["proposals"].as_array().map(|p| (p.len(), seq(&p[0]["id"]))), Some((1, 3)));
    assert_eq!(
        refused_ids(&mut s).iter().map(seq).collect::<Vec<_>>(),
        [1, 2],
        "a host status of null keeps the engine's refusals"
    );
}

#[test]
fn the_engines_refusals_are_capped_and_go_with_the_document() {
    let (mut s, _) = session();
    let mut rev = 3;
    s.publish_doc(APP, json!("doc-a"), doc(1), rev, Value::Null, json!({"canEdit": true}));
    for _ in 0..17 {
        s.propose_doc(AGENT, doc(2), rev, Some(&json!("doc-a")), None, None);
        rev += 1;
        s.publish_doc(APP, json!("doc-a"), doc(1), rev, Value::Null, json!({"canEdit": true}));
    }
    let ids = refused_ids(&mut s);
    assert_eq!((ids.len(), seq(&ids[0]), seq(&ids[15])), (MAX_REFUSED, 2, 17));
    assert_eq!(s.state(None, None)["status"]["canEdit"], true);

    s.publish_doc(APP, json!("doc-b"), doc(1), rev + 1, Value::Null, json!({"canEdit": true}));
    assert_eq!(s.state(None, None)["status"], json!({"canEdit": true}), "doc-a's refusals reached doc-b");
}

fn proposal_ids(s: &mut LiveSession, rev: i64, count: usize) -> Vec<String> {
    publish(s, APP, doc(2), rev);
    (0..count).map(|_| s.propose(AGENT, doc(3), rev, None, None)["proposal"].as_str().unwrap().to_string()).collect()
}

#[test]
fn proposal_ids_never_repeat_across_a_release_or_a_new_session() {
    let (mut s, _) = session();
    let mut ids = proposal_ids(&mut s, 7, 3);
    assert_eq!(s.release(APP)["ok"], true);
    ids.extend(proposal_ids(&mut s, 7, 1));
    assert_eq!(s.release(APP)["ok"], true);
    assert_eq!(proposal_ids(&mut s, 7, 0), Vec::<String>::new());
    ids.extend(proposal_ids(&mut s, 12, 2));
    // A restarted engine builds a fresh session, an app that kept its lists must not see these ids again.
    ids.extend(proposal_ids(&mut session().0, 7, 3));
    ids.extend(proposal_ids(&mut LiveSession::monotonic(), 7, 2));
    ids.extend(proposal_ids(&mut LiveSession::monotonic(), 7, 2));
    let mut unique = ids.clone();
    unique.sort();
    unique.dedup();
    assert_eq!((ids.len(), unique.len()), (13, 13), "{ids:?}");
    assert!(ids.iter().all(|id| id.starts_with('p')), "{ids:?}");
}

fn ask(s: &mut LiveSession, who: &str, path: &str) -> Value {
    wire(
        s,
        who,
        "session_ask",
        json!({"name": "Claude", "ask": {"kind": "save", "tool": "doc_save", "path": path, "exts": ["funda"]}}),
    )
}

fn poll(s: &mut LiveSession, who: &str, id: &Value) -> Value {
    wire(s, who, "session_ask", json!({"askId": id}))
}

fn host(s: &mut LiveSession, who: &str) -> Value {
    wire(s, who, "session_host", json!({"document": doc(1), "revision": 1}))
}

#[test]
fn an_ask_reaches_the_app_until_answered_and_its_answer_goes_back_once() {
    let (mut s, _) = session();
    host(&mut s, APP);
    let r = ask(&mut s, AGENT, "/home/u/bracket.funda");
    assert_eq!(r["ok"], true);
    let id = r["askId"].clone();
    assert!(id.as_str().is_some_and(|i| i.starts_with('a')));
    let asks = host(&mut s, APP)["asks"].clone();
    assert_eq!(
        asks,
        json!([{"askId": id, "kind": "save", "tool": "doc_save", "path": "/home/u/bracket.funda",
            "exts": ["funda"], "name": "Claude"}])
    );
    // A reply lost on its way to the window must not lose the ask, so every reply hands it until it is answered.
    assert_eq!(host(&mut s, APP)["asks"], asks);
    assert_eq!(poll(&mut s, AGENT, &id), json!({"ok": true, "answered": false}));
    let picked = "/run/user/1000/doc/ab12/bracket.funda";
    assert_eq!(wire(&mut s, APP, "session_answer", json!({"askId": id, "path": picked})), json!({"ok": true}));
    assert!(host(&mut s, APP).get("asks").is_none());
    assert_eq!(poll(&mut s, AGENT, &id), json!({"ok": true, "answered": true, "path": picked}));
    assert_eq!(poll(&mut s, AGENT, &id)["reason"], "unknown");
}

#[test]
fn a_declined_ask_answers_no_path() {
    let (mut s, _) = session();
    host(&mut s, APP);
    let id = ask(&mut s, AGENT, "/home/u/a.funda")["askId"].clone();
    host(&mut s, APP);
    wire(&mut s, APP, "session_answer", json!({"askId": id, "path": null}));
    assert_eq!(poll(&mut s, AGENT, &id), json!({"ok": true, "answered": true, "path": null}));
}

#[test]
fn without_a_host_nobody_can_be_asked() {
    let (mut s, _) = session();
    let r = ask(&mut s, AGENT, "/home/u/a.funda");
    assert_eq!((r["ok"].clone(), r["reason"].clone()), (json!(false), json!("no-host")));
}

#[test]
fn a_guest_has_one_ask_open_at_a_time() {
    let (mut s, _) = session();
    host(&mut s, APP);
    assert_eq!(ask(&mut s, AGENT, "/a.funda")["ok"], true);
    assert_eq!(ask(&mut s, AGENT, "/b.funda")["reason"], "busy");
    assert_eq!(ask(&mut s, OTHER, "/b.funda")["ok"], true);
    assert_eq!(host(&mut s, APP)["asks"].as_array().map(Vec::len), Some(2));
}

#[test]
fn a_cancelled_ask_is_never_handed_over_or_answered() {
    let (mut s, _) = session();
    host(&mut s, APP);
    let id = ask(&mut s, AGENT, "/a.funda")["askId"].clone();
    assert_eq!(wire(&mut s, AGENT, "session_ask", json!({"askId": id, "cancel": true})), json!({"ok": true}));
    assert!(host(&mut s, APP).get("asks").is_none());
    assert_eq!(wire(&mut s, APP, "session_answer", json!({"askId": id, "path": "/x"}))["reason"], "unknown");
    assert_eq!(ask(&mut s, AGENT, "/b.funda")["ok"], true);
}

#[test]
fn a_release_or_a_new_host_closes_open_asks() {
    let (mut s, _) = session();
    host(&mut s, APP);
    let id = ask(&mut s, AGENT, "/a.funda")["askId"].clone();
    host(&mut s, APP);
    wire(&mut s, APP, "session_release", json!({}));
    assert_eq!(poll(&mut s, AGENT, &id), json!({"ok": true, "answered": true, "path": null, "closed": true}));

    host(&mut s, APP);
    let id = ask(&mut s, AGENT, "/a.funda")["askId"].clone();
    assert!(host(&mut s, "app2").get("asks").is_none());
    assert_eq!(poll(&mut s, AGENT, &id)["closed"], true);
}

#[test]
fn the_same_host_keeps_its_asks_when_it_opens_another_document() {
    let (mut s, _) = session();
    host(&mut s, APP);
    let id = ask(&mut s, AGENT, "/a.funda")["askId"].clone();
    let r = wire(&mut s, APP, "session_host", json!({"doc": "d2", "document": doc(1), "revision": 1}));
    assert_eq!(r["asks"][0]["askId"], id);
}

#[test]
fn an_expired_guest_takes_its_ask_with_it() {
    let (mut s, t) = session();
    host(&mut s, APP);
    let id = ask(&mut s, AGENT, "/a.funda")["askId"].clone();
    advance(&t, GUEST_TTL + 1.0);
    assert!(host(&mut s, APP).get("asks").is_none());
    assert_eq!(wire(&mut s, APP, "session_answer", json!({"askId": id, "path": "/x"}))["reason"], "unknown");
    assert_eq!(poll(&mut s, AGENT, &id)["reason"], "unknown");
}

#[test]
fn a_leaving_guest_takes_its_ask_with_it() {
    let (mut s, _) = session();
    host(&mut s, APP);
    let id = ask(&mut s, AGENT, "/a.funda")["askId"].clone();
    wire(&mut s, AGENT, "session_leave", json!({}));
    assert!(host(&mut s, APP).get("asks").is_none());
    assert_eq!(poll(&mut s, AGENT, &id)["reason"], "unknown");
}

#[test]
fn only_a_guest_asks_and_only_the_host_answers() {
    let (mut s, _) = session();
    host(&mut s, APP);
    assert_eq!(ask(&mut s, APP, "/a.funda")["reason"], "not a guest");
    let id = ask(&mut s, AGENT, "/a.funda")["askId"].clone();
    assert_eq!(wire(&mut s, OTHER, "session_answer", json!({"askId": id, "path": "/x"}))["reason"], "not the host");
    assert_eq!(poll(&mut s, OTHER, &id)["reason"], "unknown");
    assert_eq!(poll(&mut s, AGENT, &id)["answered"], false);
}

#[test]
fn a_malformed_ask_is_refused_and_a_long_one_is_trimmed() {
    let (mut s, _) = session();
    host(&mut s, APP);
    let bad = |s: &mut LiveSession, a: Value| wire(s, AGENT, "session_ask", json!({"ask": a}))["reason"].clone();
    assert_eq!(bad(&mut s, json!({"kind": "delete", "path": "/a"})), "bad-ask");
    assert_eq!(bad(&mut s, json!({"kind": "open", "path": ""})), "bad-ask");
    assert_eq!(bad(&mut s, json!({"kind": "open", "path": 3})), "bad-ask");
    assert_eq!(bad(&mut s, json!({"kind": "open", "path": "/".repeat(MAX_ASK_PATH + 1)})), "bad-ask");
    assert_eq!(bad(&mut s, Value::Null), "bad-ask");
    let exts: Vec<String> = (0..20).map(|i| format!("e{i}")).chain(["../x".into(), "s t l".into()]).collect();
    let r = wire(
        &mut s,
        AGENT,
        "session_ask",
        json!({"ask": {"kind": "folder", "tool": "x".repeat(500), "path": "/out", "exts": exts}}),
    );
    assert_eq!(r["ok"], true);
    let a = host(&mut s, APP)["asks"][0].clone();
    assert_eq!(a["exts"].as_array().map(Vec::len), Some(MAX_ASK_EXTS));
    assert_eq!(a["tool"].as_str().map(str::len), Some(MAX_ASK_TOOL));
    assert_eq!(a["name"], AGENT);
    assert!(is_session_op("session_ask") && is_session_op("session_answer"));
}

#[test]
fn a_proposal_carries_its_edit_so_the_app_can_apply_it_as_an_edit() {
    let (mut s, _) = session();
    s.publish_doc(APP, json!("doc-a"), doc(3), 7, Value::Null, Value::Null);
    let edit = json!({"kind": "materials", "bodies": {"body1": "m-steel"}});
    let carried = wire(
        &mut s,
        AGENT,
        "session_propose",
        json!({"document": doc(3), "baseRevision": 7, "doc": "doc-a", "edit": edit}),
    );
    let bare = wire(&mut s, AGENT, "session_propose", json!({"document": doc(4), "baseRevision": 7, "doc": "doc-a"}));
    let odd = wire(
        &mut s,
        AGENT,
        "session_propose",
        json!({"document": doc(5), "baseRevision": 7, "doc": "doc-a", "edit": 1}),
    );
    // A refused proposal leaves its edit on nothing.
    let late = wire(
        &mut s,
        AGENT,
        "session_propose",
        json!({"document": doc(6), "baseRevision": 6, "doc": "doc-a", "edit": edit}),
    );
    let handed = s.publish_doc(APP, json!("doc-a"), doc(3), 7, Value::Null, Value::Null);
    let edits: Vec<(usize, Value)> = handed["proposals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (features(&p["document"]), p.get("edit").cloned().unwrap_or(Value::Null)))
        .collect();
    assert_eq!(
        (carried["ok"].clone(), bare["ok"].clone(), odd["ok"].clone(), late["reason"].clone()),
        (json!(true), json!(true), json!(true), json!("stale"))
    );
    assert_eq!(edits, vec![(3, edit), (4, Value::Null), (5, Value::Null)]);
}

fn starting(s: &mut LiveSession) -> Value {
    s.state(Some(AGENT), None)["starting"].clone()
}

#[test]
fn an_engine_is_starting_until_a_host_publishes_or_the_grace_passes() {
    let (s, t) = session();
    let mut s = s.with_start_grace(12.5);
    assert_eq!(starting(&mut s), true);
    advance(&t, 12.4);
    assert_eq!(starting(&mut s), true);
    advance(&t, 0.1);
    assert_eq!(starting(&mut s), false, "the grace ends at its exact length");
    assert_eq!(s.state(Some(AGENT), None)["attached"], false);
}

#[test]
fn a_publish_ends_starting_and_a_release_does_not_bring_it_back() {
    let (s, t) = session();
    let mut s = s.with_start_grace(30.0);
    advance(&t, 3.0);
    assert_eq!(starting(&mut s), true);
    publish(&mut s, APP, doc(2), 4);
    let st = s.state(Some(AGENT), None);
    assert_eq!((st["attached"].clone(), st["starting"].clone()), (json!(true), json!(false)));
    assert_eq!(s.release(APP)["ok"], true);
    let st = s.state(Some(AGENT), None);
    assert_eq!((st["attached"].clone(), st["starting"].clone()), (json!(false), json!(false)));
    publish(&mut s, OTHER, doc(1), 1);
    assert_eq!(s.release(OTHER)["ok"], true);
    assert_eq!(starting(&mut s), false);
}

#[test]
fn a_default_engine_gives_a_window_the_named_grace() {
    let (mut s, t) = session();
    advance(&t, START_GRACE - 0.5);
    assert_eq!(starting(&mut s), true);
    advance(&t, 1.0);
    assert_eq!(starting(&mut s), false);
}

#[test]
fn a_host_that_leaves_its_document_out_keeps_the_one_it_published() {
    let (mut s, _) = session();
    wire(&mut s, APP, "session_host", json!({"doc": "d1", "document": doc(1), "revision": 1}));
    wire(&mut s, APP, "session_host", json!({"doc": "d1", "revision": 1, "title": "t"}));
    let st = wire(&mut s, AGENT, "session_state", json!({}));
    assert_eq!(st["document"], doc(1));
    assert_eq!(st["title"], "t");
    wire(&mut s, APP, "session_host", json!({"doc": "d2", "revision": 2}));
    assert!(wire(&mut s, AGENT, "session_state", json!({}))["document"].is_null());
}
