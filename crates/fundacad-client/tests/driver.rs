//! The driver against a scripted fake worker: this test binary runs itself as the worker when `FC_FAKE_SCRIPT` is
//! set, so resyncs, stale stubs, cancels, crashes and bad frames are covered without an engine build. The script is
//! one action per rebuild request, counted across restarts through the request log.

use fundacad_client::{Client, Doc, Event, Mesh, Options, Requests, WorkerCommand};
use fundacad_protocol::{read_message, write_message, Message};
use serde_json::{json, Map, Value};
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn main() {
    if let Ok(script) = std::env::var("FC_FAKE_SCRIPT") {
        let log = PathBuf::from(std::env::var_os("FC_FAKE_LOG").expect("FC_FAKE_LOG"));
        return fake_worker(&script, &log);
    }
    let tests: &[(&str, fn())] = &[
        ("revisions_move_only_on_load_and_real_edits", revisions_move_only_on_load_and_real_edits),
        ("a_held_edit_builds_with_the_next_edit_or_not_at_all", a_held_edit_builds_with_the_next_edit_or_not_at_all),
        ("a_resync_resends_whole_at_the_same_revision", a_resync_resends_whole_at_the_same_revision),
        ("a_stale_stub_resends_at_the_same_revision", a_stale_stub_resends_at_the_same_revision),
        ("a_cancelled_reply_resends", a_cancelled_reply_resends),
        ("a_compute_all_stays_one_until_answered", a_compute_all_stays_one_until_answered),
        ("a_crash_resends_once_and_keeps_the_last_stderr", a_crash_resends_once_and_keeps_the_last_stderr),
        ("a_second_crash_fails_that_revision_only", a_second_crash_fails_that_revision_only),
        ("a_reply_for_a_replaced_document_is_dropped", a_reply_for_a_replaced_document_is_dropped),
        (
            "a_build_under_way_teaches_no_ids_to_the_older_document_put_in_place",
            a_build_under_way_teaches_no_ids_to_the_older_document_put_in_place,
        ),
        ("a_build_of_a_replaced_document_teaches_no_body_ids", a_build_of_a_replaced_document_teaches_no_body_ids),
        ("a_corrupt_frame_fails_and_the_next_edit_goes_whole", a_corrupt_frame_fails_and_the_next_edit_goes_whole),
        ("an_engine_error_names_its_revision_and_feature", an_engine_error_names_its_revision_and_feature),
        (
            "the_worker_builds_up_to_the_rollback_without_suppressed",
            the_worker_builds_up_to_the_rollback_without_suppressed,
        ),
        ("one_shot_requests_answer_beside_rebuilds", one_shot_requests_answer_beside_rebuilds),
        ("a_cancel_stops_the_requests_of_its_own_caller_only", a_cancel_stops_the_requests_of_its_own_caller_only),
        ("a_stream_shows_each_chunk_before_the_mesh", a_stream_shows_each_chunk_before_the_mesh),
        ("a_stream_for_a_replaced_document_shows_nothing", a_stream_for_a_replaced_document_shows_nothing),
        ("a_stopped_build_is_not_resent_until_an_edit", a_stopped_build_is_not_resent_until_an_edit),
        ("cancel_build_with_nothing_in_flight_sends_nothing", cancel_build_with_nothing_in_flight_sends_nothing),
        ("an_edit_overtaking_a_young_build_cancels_it_once", an_edit_overtaking_a_young_build_cancels_it_once),
        ("a_load_forgets_how_long_builds_took", a_load_forgets_how_long_builds_took),
        ("a_second_cancel_sends_nothing_more", a_second_cancel_sends_nothing_more),
        ("a_stopped_build_that_crashes_is_not_resent", a_stopped_build_that_crashes_is_not_resent),
        ("a_kernel_call_that_ignores_a_stop_costs_the_worker", a_kernel_call_that_ignores_a_stop_costs_the_worker),
        (
            "an_edit_gets_past_a_kernel_call_that_ignores_its_cancel",
            an_edit_gets_past_a_kernel_call_that_ignores_its_cancel,
        ),
        (
            "a_request_behind_a_full_mesh_that_ignores_its_cancel_is_answered_by_the_next_worker",
            a_request_behind_a_full_mesh_that_ignores_its_cancel_is_answered_by_the_next_worker,
        ),
        ("a_draft_is_meshed_in_full_once_the_edits_rest", a_draft_is_meshed_in_full_once_the_edits_rest),
        ("a_drag_of_drafts_is_meshed_in_full_once_at_its_end", a_drag_of_drafts_is_meshed_in_full_once_at_its_end),
        ("an_edit_or_a_request_goes_before_the_full_mesh", an_edit_or_a_request_goes_before_the_full_mesh),
        ("a_full_mesh_that_fails_leaves_the_draft_quietly", a_full_mesh_that_fails_leaves_the_draft_quietly),
        ("only_importing_frames_of_a_request_become_stages", only_importing_frames_of_a_request_become_stages),
        ("the_size_that_fits_comes_once_the_edits_rest", the_size_that_fits_comes_once_the_edits_rest),
        (
            "a_request_pauses_the_size_search_and_an_edit_drops_it",
            a_request_pauses_the_size_search_and_an_edit_drops_it,
        ),
        ("a_build_that_runs_too_long_gives_way_to_a_newer_edit", a_build_that_runs_too_long_gives_way_to_a_newer_edit),
        ("a_drag_does_not_stop_the_build_sent_in_place", a_drag_does_not_stop_the_build_sent_in_place),
        (
            "a_new_environment_waits_for_the_build_and_says_nothing",
            a_new_environment_waits_for_the_build_and_says_nothing,
        ),
        ("an_unchanged_environment_keeps_the_worker", an_unchanged_environment_keeps_the_worker),
        (
            "a_size_search_the_old_engine_never_gave_up_leaves_the_new_one_alone",
            a_size_search_the_old_engine_never_gave_up_leaves_the_new_one_alone,
        ),
        ("an_insert_keeps_what_its_source_could_not_build", an_insert_keeps_what_its_source_could_not_build),
        (
            "a_document_over_the_frame_limit_fails_and_the_next_edit_builds",
            a_document_over_the_frame_limit_fails_and_the_next_edit_builds,
        ),
        (
            "a_worker_that_stops_reading_holds_up_neither_an_edit_nor_a_stop",
            a_worker_that_stops_reading_holds_up_neither_an_edit_nor_a_stop,
        ),
        ("a_worker_that_stops_reading_is_replaced", a_worker_that_stops_reading_is_replaced),
        (
            "an_engine_that_will_not_start_fails_the_build_until_it_is_back",
            an_engine_that_will_not_start_fails_the_build_until_it_is_back,
        ),
    ];
    let only = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    let mut ran = 0;
    for (name, t) in tests {
        if only.as_deref().is_some_and(|o| !name.contains(o)) {
            continue;
        }
        t();
        ran += 1;
        println!("test {name} ... ok");
    }
    println!("{ran} passed");
}

fn fake_worker(script: &str, log: &PathBuf) {
    let actions: Vec<&str> = script.split(',').collect();
    let mut stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();
    let mut held: Option<Value> = None;
    let mut waiting: Vec<Value> = Vec::new();
    while let Ok(Some(Message::Text(t))) = read_message(&mut stdin) {
        let req: Value = serde_json::from_str(&t).unwrap();
        if req["op"] == "cancel" && req["id"].as_str().is_some_and(|i| i.starts_with("cx")) {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(log.with_extension("cx")).unwrap();
            f.write_all(format!("{}\n", req["target"]).as_bytes()).unwrap();
            let at = waiting.iter().position(|id| *id == req["target"]);
            if let Some(id) = at.map(|i| waiting.remove(i)).or_else(|| held.take_if(|h| *h == req["target"])) {
                let no = json!({"id": id, "ok": false, "cancelled": true, "error": {"message": "cancelled"}});
                write_message(&mut stdout, &Message::Text(no.to_string())).unwrap();
            }
            continue;
        }
        if req["op"] == "wait" {
            waiting.push(req["id"].clone());
            continue;
        }
        if req["op"] == "blendFit" && req["document"]["name"] == "held" {
            held = Some(req["id"].clone());
            continue;
        }
        if req["op"] != "rebuild" && req["op"] != "computeAll" {
            one_shot(&req, &mut stdout);
            continue;
        }
        let n = std::fs::read_to_string(log).map(|s| s.lines().count()).unwrap_or(0);
        let action = actions.get(n).copied().unwrap_or("ok");
        let doc = req.get("document");
        let entry = json!({
            "revision": req["revision"],
            "base": req.get("baseRevision"),
            "full": doc.is_some(),
            "bodyIds": doc.and_then(|d| d.get("bodyIds")).is_some(),
            "fresh": req["op"] == "computeAll",
            "draft": req["draft"] == true,
            "features": match doc {
                Some(d) => json!(d["features"].as_array().map_or(0, Vec::len)),
                None => req["ops"]["length"].clone(),
            },
        });
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(log).unwrap();
        // One write per line, the tests read this log while the worker appends to it.
        f.write_all(format!("{entry}\n").as_bytes()).unwrap();
        drop(f);
        let id = &req["id"];
        let ok = json!({"id": id, "ok": true, "result": {
            "bodies": [{"id": "body1", "etag": format!("e{}", req["revision"]),
                        "positions": [0, 0, 0, 1, 0, 0, 0, 1, 0], "indices": [0, 1, 2]}],
            "bodyIds": {"f1:0": "body1"},
        }});
        let reply = match action {
            "crash" => {
                let mut e = std::io::stderr();
                let _ = e.write_all(b"\xff\xfe not utf-8\n");
                let _ = writeln!(e, "last words");
                std::process::exit(3);
            }
            "slow" => {
                std::thread::sleep(Duration::from_millis(400));
                ok
            }
            "draft" => {
                let mut ok = ok;
                ok["result"]["draft"] = json!(true);
                ok
            }
            "resync" => json!({"id": id, "ok": true, "result": {"resync": true}}),
            "stub" => {
                json!({"id": id, "ok": true, "result": {"bodies": [{"id": "body1", "etag": "gone", "unchanged": true}]}})
            }
            "cancel" => json!({"id": id, "ok": false, "cancelled": true, "error": {"message": "cancelled"}}),
            "deaf" => loop {
                std::thread::sleep(Duration::from_secs(1));
            },
            "hold" => {
                held = Some(id.clone());
                continue;
            }
            "stream" | "slowstream" => {
                if action == "slowstream" {
                    std::thread::sleep(Duration::from_millis(400));
                }
                let tri = |n: &str| json!({"id": n, "etag": n, "positions": [3, 1, 2, 5, 1.5, 2, 3.5, 4, 2.5], "indices": [0, 1, 2]});
                let head = json!({"bodyIds": {"f1:0": "b1"}, "manifest": [{"id": "b1"}, {"id": "b2"}, {"id": "b3"}]});
                let frames = [
                    (0, false, head),
                    (1, false, json!({"bodies": [tri("b1"), tri("b2")]})),
                    (2, true, json!({"bodies": [tri("b3")]})),
                ];
                for (seq, fin, result) in frames {
                    let mut env = json!({"id": id, "stream": {"sid": "s", "seq": seq, "final": fin}, "result": result});
                    env[if fin { "ok" } else { "status" }] = if fin { json!(true) } else { json!("chunk") };
                    let h = env.to_string().into_bytes();
                    let mut frame = (h.len() as u32).to_le_bytes().to_vec();
                    frame.extend_from_slice(&h);
                    frame.resize(frame.len() + (4 - h.len() % 4) % 4, 0);
                    write_message(&mut stdout, &Message::Binary(frame)).unwrap();
                }
                continue;
            }
            "fail" => json!({"id": id, "ok": false, "error": {"message": "boom", "feature_id": "f1"}}),
            "garbage" => {
                let head =
                    json!({"id": id, "ok": true, "result": {"$buffers": [{"len": u64::MAX / 2, "dtype": "f32"}]}});
                let mut frame = Vec::new();
                let h = head.to_string().into_bytes();
                frame.extend_from_slice(&(h.len() as u32).to_le_bytes());
                frame.extend_from_slice(&h);
                write_message(&mut stdout, &Message::Binary(frame)).unwrap();
                continue;
            }
            _ => ok,
        };
        write_message(&mut stdout, &Message::Text(reply.to_string())).unwrap();
    }
}

/// Requests other than rebuilds, answered without touching the rebuild script.
fn one_shot(req: &Value, out: &mut impl std::io::Write) {
    let id = &req["id"];
    fn say(out: &mut impl std::io::Write, v: Value) {
        write_message(out, &Message::Text(v.to_string())).unwrap();
    }
    match req["op"].as_str().unwrap() {
        "export" => {
            let mut result = json!({
                "path": req["path"], "features": req["document"]["features"].as_array().map(Vec::len),
            });
            if req["document"]["features"][0]["type"] == "broken" {
                result["warnings"] = json!([{"feature_id": "f1", "message": "no such step"}]);
            }
            say(out, json!({"id": id, "ok": true, "result": result}));
        }
        "import" => {
            say(out, json!({"id": id, "status": "queued"}));
            say(out, json!({"id": id, "status": "importing", "phase": "read", "label": "Reading", "pct": 37}));
            say(out, json!({"id": id, "status": "importing", "phase": "heal", "label": "Healing", "pct": -1}));
            say(out, json!({"id": id, "ok": true, "result": {"name": req["path"], "geom": {}}}));
        }
        "blendFit" => say(
            out,
            json!({"id": id, "ok": true, "result": {"refusal": {
                "feature_id": req["feature"], "message": format!("{} fits", req["document"]["name"]),
            }}}),
        ),
        "refuse" => say(out, json!({"id": id, "ok": false, "error": {"message": "no such body"}})),
        "cancel" => say(out, json!({"id": id, "ok": true, "result": {"cancelled": false}})),
        "stop" => say(out, json!({"id": id, "ok": false, "cancelled": true, "error": {"message": "cancelled"}})),
        _ => std::process::exit(4),
    }
}

struct Fake {
    client: Client,
    rx: Receiver<Event>,
    log: PathBuf,
}

fn fake(script: &str) -> Fake {
    fake_of(&std::env::current_exe().unwrap(), script, Options::default())
}

fn fake_of(exe: &std::path::Path, script: &str, options: Options) -> Fake {
    let log = std::env::temp_dir().join(format!("fc-fake-{}-{}.log", std::process::id(), rand_tag()));
    let _ = std::fs::remove_file(&log);
    let cmd = WorkerCommand::new(exe).env("FC_FAKE_SCRIPT", script).env("FC_FAKE_LOG", &log);
    let (client, rx) = Client::spawn(cmd, options).unwrap();
    Fake { client, rx, log }
}

fn rand_tag() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
}

fn doc(name: &str) -> Doc {
    match json!({"name": name, "features": [{"id": "f1", "type": "box", "size": 1.0}], "parameters": {}}) {
        Value::Object(m) => m,
        _ => unreachable!(),
    }
}

impl Fake {
    fn event(&self) -> Event {
        loop {
            match self.rx.recv_timeout(Duration::from_secs(20)).expect("an event within 20 s") {
                Event::Progress { .. } | Event::Partial { .. } | Event::Stage { .. } => {}
                e => return e,
            }
        }
    }

    fn mesh(&self) -> Arc<Mesh> {
        loop {
            match self.event() {
                Event::Mesh(m) => return m,
                Event::WorkerRestarted { .. } => {}
                e => panic!("expected a mesh, got {e:?}"),
            }
        }
    }

    /// What each request carried: (revision, base revision, sent whole, carried bodyIds).
    fn sent(&self) -> Vec<(u64, Option<u64>, bool, bool)> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(|l| {
                let v: Value = serde_json::from_str(l).unwrap();
                (v["revision"].as_u64().unwrap(), v["base"].as_u64(), v["full"] == true, v["bodyIds"] == true)
            })
            .collect()
    }

    /// Which requests were a computeAll.
    fn fresh_sent(&self) -> Vec<bool> {
        std::fs::read_to_string(&self.log).unwrap_or_default().lines().map(|l| l.contains("\"fresh\":true")).collect()
    }

    /// Which requests took a draft.
    fn drafts_sent(&self) -> Vec<bool> {
        std::fs::read_to_string(&self.log).unwrap_or_default().lines().map(|l| l.contains("\"draft\":true")).collect()
    }

    fn wait_sent(&self, n: usize) {
        while self.sent().len() < n {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// How many features each request carried, the document's or the delta's length.
    fn features_sent(&self) -> Vec<u64> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap()["features"].as_u64().unwrap())
            .collect()
    }

    fn grow(&self) -> Option<u64> {
        self.client
            .edit(|d| {
                let f = &mut d.get_mut("features").unwrap()[0]["size"];
                *f = json!(f.as_f64().unwrap() + 1.0);
                Ok(())
            })
            .unwrap()
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.log);
    }
}

fn revisions_move_only_on_load_and_real_edits() {
    let f = fake("");
    assert_eq!(f.client.load(doc("a")).unwrap(), 1);
    assert_eq!(f.mesh().revision, 1);

    assert_eq!(f.client.edit(|_| Ok(())).unwrap(), None);
    let err = f.client.edit(|d| {
        d.insert("x".into(), json!(1));
        Err("refused".into())
    });
    assert_eq!(err, Err("refused".into()));
    assert_eq!(f.client.edit(|d| if d.contains_key("x") { Err("kept".into()) } else { Ok(()) }).unwrap(), None);
    let panicked = f.client.edit(|d| {
        d.insert("x".into(), json!(1));
        panic!("in the edit")
    });
    assert!(panicked.unwrap_err().contains("in the edit"));
    assert_eq!(f.client.edit(|d| if d.contains_key("x") { Err("kept".into()) } else { Ok(()) }).unwrap(), None);

    assert_eq!(f.grow(), Some(2));
    let m = f.mesh();
    assert_eq!((m.revision, m.timing.full_send), (2, false));
    f.client.rebuild();
    let m = f.mesh();
    assert_eq!((m.revision, m.timing.full_send), (2, true));
    assert_eq!(f.sent(), vec![(1, None, true, false), (2, Some(1), false, false), (2, None, true, true)]);
    f.client.compute_all();
    let m = f.mesh();
    assert_eq!((m.revision, m.timing.full_send), (2, true));
    assert_eq!(f.grow(), Some(3));
    f.mesh();
    assert_eq!(f.fresh_sent(), vec![false, false, false, true, false]);
    assert_eq!(f.sent()[3..], [(2, None, true, true), (3, Some(2), false, false)]);
}

fn moves(on: bool) -> impl FnOnce(&mut Doc) -> Result<(), String> + Send + 'static {
    move |d| {
        let features = d.get_mut("features").unwrap().as_array_mut().unwrap();
        features.retain(|f| f["id"] != "m1");
        if on {
            features.push(json!({"id": "m1", "type": "move", "bodies": ["b1"], "dx": 0.0}));
        }
        Ok(())
    }
}

fn a_held_edit_builds_with_the_next_edit_or_not_at_all() {
    let f = fake("");
    assert_eq!(f.client.load(doc("a")).unwrap(), 1);
    assert_eq!(f.mesh().revision, 1);

    assert_eq!(f.client.edit_held(moves(true)).unwrap(), Some(1));
    assert_eq!(f.client.edit(moves(false)).unwrap(), Some(1));
    assert_eq!(f.client.edit_held(moves(true)).unwrap(), Some(1));
    assert_eq!(
        f.client
            .edit_held(|d| {
                d.insert("note".into(), json!("held twice"));
                Ok(())
            })
            .unwrap(),
        Some(1)
    );
    assert_eq!(f.grow(), Some(2));
    assert_eq!(f.mesh().revision, 2);
    assert_eq!(f.client.edit(moves(false)).unwrap(), Some(3));
    assert_eq!(f.mesh().revision, 3);
    assert_eq!(f.sent(), vec![(1, None, true, false), (2, Some(1), false, false), (3, Some(2), false, false)]);
}

fn a_resync_resends_whole_at_the_same_revision() {
    let f = fake("ok,resync");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    assert_eq!(f.grow(), Some(2));
    assert_eq!(f.mesh().revision, 2);
    assert_eq!(f.sent()[1..], [(2, Some(1), false, false), (2, None, true, true)]);
}

fn a_stale_stub_resends_at_the_same_revision() {
    let f = fake("ok,stub");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    let m = f.mesh();
    assert_eq!((m.revision, m.fresh), (2, 1));
    assert_eq!(f.sent()[1..], [(2, Some(1), false, false), (2, Some(2), false, false)]);
}

fn a_cancelled_reply_resends() {
    let f = fake("ok,cancel");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    assert_eq!(f.mesh().revision, 2);
    assert_eq!(f.sent()[2], (2, None, true, true));
}

fn a_compute_all_stays_one_until_answered() {
    let f = fake("ok,cancel,resync,crash");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.client.compute_all();
    let m = f.mesh();
    assert_eq!((m.revision, m.computed_all), (1, true));
    assert_eq!(f.fresh_sent(), vec![false, true, true, true, true]);
    f.grow();
    assert!(!f.mesh().computed_all);
    assert_eq!(f.fresh_sent().last(), Some(&false));
}

fn a_crash_resends_once_and_keeps_the_last_stderr() {
    let f = fake("ok,crash");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    match f.event() {
        Event::WorkerRestarted { stderr_tail, .. } => {
            assert_eq!(stderr_tail.last().map(String::as_str), Some("last words"), "{stderr_tail:?}")
        }
        e => panic!("expected a restart, got {e:?}"),
    }
    let m = f.mesh();
    assert_eq!((m.revision, m.timing.full_send), (2, true));
    assert_eq!(f.sent()[2], (2, None, true, true));
}

fn a_new_environment_waits_for_the_build_and_says_nothing() {
    let f = fake("ok,slow,crash");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    f.wait_sent(2);
    f.client.set_env(vec![("FC_FAKE_SCRIPT", Some("ok,slow,ok".into()))]);
    assert!(matches!(f.event(), Event::Mesh(m) if m.revision == 2));
    f.grow();
    assert!(matches!(f.event(), Event::Mesh(m) if m.revision == 3), "the new worker read the new script");
    assert_eq!(f.sent()[1..], [(2, Some(1), false, false), (3, None, true, true)]);
}

fn an_unchanged_environment_keeps_the_worker() {
    let f = fake("ok,ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.client.set_env(vec![("FC_FAKE_SCRIPT", Some("ok,ok".into())), ("FC_FAKE_UNSET", None)]);
    f.grow();
    assert!(!f.mesh().timing.full_send, "the worker still holds the document");
}

fn a_size_search_the_old_engine_never_gave_up_leaves_the_new_one_alone() {
    let f = fake("ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.client.find_fit(1, doc("held"), "f7");
    std::thread::sleep(Duration::from_millis(400));
    f.client.set_env(vec![("FC_FAKE_SCRIPT", Some("ok,ok,ok".into()))]);
    f.grow();
    assert!(matches!(f.event(), Event::Mesh(m) if m.revision == 2 && m.timing.full_send), "the new engine builds it");
    // Past the time the old engine had to answer the cancel.
    std::thread::sleep(Duration::from_millis(10_500));
    f.grow();
    assert!(matches!(f.event(), Event::Mesh(m) if m.revision == 3 && !m.timing.full_send), "the same engine goes on");
    let _ = std::fs::remove_file(f.log.with_extension("cx"));
}

fn a_second_crash_fails_that_revision_only() {
    let f = fake("ok,crash,crash");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    let mut restarts = 0;
    let failed = loop {
        match f.event() {
            Event::WorkerRestarted { .. } => restarts += 1,
            Event::Failed { revision, message, .. } => break (revision, message),
            e => panic!("expected a restart or a failure, got {e:?}"),
        }
    };
    assert!(matches!(f.event(), Event::WorkerRestarted { .. }));
    assert_eq!(restarts, 1);
    assert_eq!(failed.0, 2);
    assert!(failed.1.contains("crashed"), "{}", failed.1);
    assert_eq!(f.grow(), Some(3));
    assert_eq!(f.mesh().revision, 3);
}

fn a_reply_for_a_replaced_document_is_dropped() {
    let f = fake("ok,slow");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    assert_eq!(f.grow(), Some(2));
    assert_eq!(f.client.load(doc("b")).unwrap(), 3);
    assert_eq!(f.mesh().revision, 3);
    assert_eq!(f.sent()[2], (3, None, true, false), "document b went out without a's bodyIds");
}

fn a_build_under_way_teaches_no_ids_to_the_older_document_put_in_place() {
    for (ids, saved) in [(json!({}), Value::Null), (Value::Null, Value::Null), (json!({}), json!({"f1:0": "body7"}))] {
        let f = fake("slow,slow");
        let mut now = doc("a");
        now.insert("bodyIds".into(), ids);
        f.client.load(now).unwrap();
        let restored = saved.clone();
        let older = move |d: &mut Doc| {
            d.insert("bodyIds".into(), restored.clone());
            d["features"][0]["size"] = json!(2.0);
            Ok(())
        };
        f.client.edit(older).unwrap();
        assert_eq!(f.mesh().revision, 1);
        assert_eq!(f.client.body_ids(), Some(saved.clone()));
        assert_eq!(f.mesh().revision, 2);
        if saved.is_null() {
            assert_eq!(f.client.body_ids(), Some(json!({"f1:0": "body1"})));
        }
    }
}

fn a_build_of_a_replaced_document_teaches_no_body_ids() {
    let f = fake("ok,slow,deaf");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    assert_eq!(f.grow(), Some(2));
    f.wait_sent(2);
    let own = json!({"f1:0": "body7"});
    let mut other = doc("b");
    other.insert("bodyIds".into(), own.clone());
    let put = move |d: &mut Doc| {
        *d = other;
        Ok(())
    };
    assert_eq!(f.client.replace(put).unwrap(), Some(3));
    f.wait_sent(3);
    assert_eq!(f.client.body_ids(), Some(own));
}

fn a_corrupt_frame_fails_and_the_next_edit_goes_whole() {
    let f = fake("ok,garbage");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    match f.event() {
        Event::Failed { revision, .. } => assert_eq!(revision, 2),
        e => panic!("expected a failure, got {e:?}"),
    }
    assert_eq!(f.grow(), Some(3));
    let m = f.mesh();
    assert_eq!((m.revision, m.timing.full_send), (3, true));
}

fn an_engine_error_names_its_revision_and_feature() {
    let f = fake("ok,fail");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    match f.event() {
        Event::Failed { revision, message, feature_id } => {
            assert_eq!((revision, message.as_str(), feature_id.as_deref()), (2, "boom", Some("f1")))
        }
        e => panic!("expected a failure, got {e:?}"),
    }
    assert_eq!(f.grow(), Some(3));
    let m = f.mesh();
    assert_eq!((m.revision, m.timing.full_send), (3, false));
}

fn the_worker_builds_up_to_the_rollback_without_suppressed() {
    let f = fake("");
    let mut d = doc("a");
    d["features"]
        .as_array_mut()
        .unwrap()
        .extend([json!({"id": "f2", "type": "box"}), json!({"id": "f3", "type": "box"})]);
    d.insert("rollback".into(), json!(2));
    f.client.load(d).unwrap();
    f.mesh();
    f.client.edit(|d| Ok(drop(d.insert("suppressed".into(), json!(["f1"]))))).unwrap();
    f.mesh();
    f.client.edit(|d| Ok(drop(d.insert("rollback".into(), Value::Null)))).unwrap();
    f.mesh();
    assert_eq!(f.features_sent(), [2, 1, 2]);
    let kept = f.client.edit(|d| if d["features"].as_array().unwrap().len() == 3 { Ok(()) } else { Err("cut".into()) });
    assert_eq!(kept, Ok(None), "the client keeps every feature");
}

fn one_shot_requests_answer_beside_rebuilds() {
    let f = fake("slow");
    let missing = f.client.export(Map::new());
    assert_eq!(missing.unwrap_err().message, "no document is open");
    let mut d = doc("a");
    d["features"].as_array_mut().unwrap().push(json!({"id": "f2", "type": "box"}));
    d.insert("rollback".into(), json!(1));
    f.client.load(d).unwrap();
    let mut req = Map::new();
    req.insert("path".into(), json!("C:/out/a.step"));
    let out = f.client.export(req).unwrap();
    assert_eq!(Value::Object(out), json!({"path": "C:/out/a.step", "features": 1}));
    let mut flat = Map::new();
    flat.insert("path".into(), json!("C:/out/a.dxf"));
    flat.insert("sketch".into(), json!("f2"));
    let out = f.client.export(flat).unwrap();
    assert_eq!(out["features"], json!(2));
    let mut face = Map::new();
    face.insert("path".into(), json!("C:/out/b.dxf"));
    face.insert("face".into(), json!({"body": "body1"}));
    let out = f.client.export(face).unwrap();
    assert_eq!(out["features"], json!(1), "a face is cut from the bodies on screen");
    f.client.of(Requests::default()).cancel();
    let mut imp = Map::new();
    imp.insert("path".into(), json!("s.ply"));
    assert_eq!(f.client.request("import", imp).unwrap()["name"], json!("s.ply"));
    let no = f.client.request("refuse", Map::new()).unwrap_err();
    assert_eq!((no.message.as_str(), no.cancelled), ("no such body", false));
    assert!(f.client.request("stop", Map::new()).unwrap_err().cancelled);
    f.mesh();
    let died = f.client.request("die", Map::new()).unwrap_err();
    assert!(died.message.contains("stopped"), "{died:?}");
}

fn a_cancel_stops_the_requests_of_its_own_caller_only() {
    let f = fake("");
    let (run, export) = (Requests::default(), Requests::default());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::scope(|s| {
        for (name, of) in [("run", run), ("export", export)] {
            let (tx, client) = (tx.clone(), &f.client);
            s.spawn(move || tx.send((name, client.of(of).request("wait", Map::new()))));
        }
        for (name, of) in [("export", export), ("run", run)] {
            let (who, answer) = loop {
                f.client.of(of).cancel();
                if let Ok(a) = rx.recv_timeout(Duration::from_millis(100)) {
                    break a;
                }
            };
            assert_eq!(who, name);
            assert!(answer.unwrap_err().cancelled);
        }
    });
}

fn ids(bodies: &[Arc<fundacad_client::Body>]) -> Vec<&str> {
    bodies.iter().map(|b| b.id.as_str()).collect()
}

fn a_stream_shows_each_chunk_before_the_mesh() {
    let f = fake("stream");
    f.client.load(doc("a")).unwrap();
    let mut seen = Vec::new();
    let mesh = loop {
        match f.rx.recv_timeout(Duration::from_secs(20)).unwrap() {
            Event::Partial { revision, bodies, total } => seen.push((revision, ids(&bodies).join(","), total)),
            Event::Mesh(m) => break m,
            Event::Progress { .. } => {}
            e => panic!("{e:?}"),
        }
    };
    assert_eq!(seen, [(1, "b1,b2".to_owned(), 3)], "the final chunk closes with the mesh, not a partial");
    assert_eq!(ids(&mesh.bodies), ["b1", "b2", "b3"]);
    assert_eq!((mesh.revision, mesh.fresh), (1, 3));
}

fn a_stream_for_a_replaced_document_shows_nothing() {
    let f = fake("slowstream,ok");
    f.client.load(doc("a")).unwrap();
    while f.sent().is_empty() {
        std::thread::sleep(Duration::from_millis(10));
    }
    f.client.load(doc("b")).unwrap();
    let mut partials = 0;
    let mesh = loop {
        match f.rx.recv_timeout(Duration::from_secs(20)).unwrap() {
            Event::Partial { .. } => partials += 1,
            Event::Mesh(m) => break m,
            _ => {}
        }
    };
    assert_eq!((partials, mesh.revision, ids(&mesh.bodies)), (0, 2, vec!["body1"]));
}

fn cancels(f: &Fake) -> Vec<String> {
    std::fs::read_to_string(f.log.with_extension("cx")).unwrap_or_default().lines().map(str::to_owned).collect()
}

fn a_stopped_build_is_not_resent_until_an_edit() {
    let f = fake("ok,hold,ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    while f.sent().len() < 2 {
        std::thread::sleep(Duration::from_millis(10));
    }
    f.client.cancel_build();
    match f.event() {
        Event::Stopped { revision } => assert_eq!(revision, 2),
        e => panic!("expected a stop, got {e:?}"),
    }
    assert_eq!(cancels(&f).len(), 1);
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(f.sent().len(), 2, "a stopped build is not sent again on its own");
    assert_eq!(f.grow(), Some(3));
    assert_eq!(f.mesh().revision, 3);
    assert_eq!(f.sent()[2], (3, None, true, true));
    let _ = std::fs::remove_file(f.log.with_extension("cx"));
}

fn cancel_build_with_nothing_in_flight_sends_nothing() {
    let f = fake("ok,cancel");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.client.cancel_build();
    f.grow();
    assert_eq!(f.mesh().revision, 2, "an unstopped cancelled reply still resends");
    assert_eq!((cancels(&f).len(), f.sent().len()), (0, 3));
}

fn an_edit_overtaking_a_young_build_cancels_it_once() {
    let f = fake("ok,slow,hold,hold");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    assert_eq!(f.mesh().revision, 2);
    f.grow();
    f.grow();
    while f.sent().len() < 4 {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(cancels(&f).len(), 1, "the build an edit overtook is cancelled");
    assert_eq!(f.sent()[3], (4, None, true, true), "the newest goes whole in its place");
    f.grow();
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!((cancels(&f).len(), f.sent().len()), (1, 4), "the replacement runs to the end");
    f.client.hurry();
    assert_eq!(f.mesh().revision, 5, "a hurry cancels even the replacement for the edit that ends a drag");
    assert_eq!((cancels(&f).len(), f.sent()[4]), (2, (5, None, true, true)));
    let _ = std::fs::remove_file(f.log.with_extension("cx"));
}

fn a_load_forgets_how_long_builds_took() {
    let f = fake("ok,slow,ok,hold,ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    assert_eq!(f.mesh().revision, 2);
    f.client.load(doc("b")).unwrap();
    assert_eq!(f.mesh().revision, 3);
    f.grow();
    f.grow();
    while f.sent().len() < 4 {
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(cancels(&f).len(), 0, "no build time is known for the new document yet");
    f.client.cancel_build();
    match f.event() {
        Event::Stopped { revision } => assert_eq!(revision, 5, "the stop covers the edit queued behind the build"),
        e => panic!("expected a stop, got {e:?}"),
    }
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(f.sent().len(), 4, "the queued edit is not built after the stop");
    f.grow();
    assert_eq!(f.mesh().revision, 6);
    let _ = std::fs::remove_file(f.log.with_extension("cx"));
}

fn a_second_cancel_sends_nothing_more() {
    let f = fake("ok,hold");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    while f.sent().len() < 2 {
        std::thread::sleep(Duration::from_millis(10));
    }
    f.client.cancel_build();
    f.client.cancel_build();
    match f.event() {
        Event::Stopped { revision } => assert_eq!(revision, 2),
        e => panic!("expected a stop, got {e:?}"),
    }
    assert_eq!(cancels(&f).len(), 1);
    let _ = std::fs::remove_file(f.log.with_extension("cx"));
}

fn a_stopped_build_that_crashes_is_not_resent() {
    let f = fake("ok,crash");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    f.client.cancel_build();
    loop {
        match f.event() {
            Event::Stopped { revision } => break assert_eq!(revision, 2),
            Event::WorkerRestarted { .. } => {}
            e => panic!("expected a stop, got {e:?}"),
        }
    }
    std::thread::sleep(Duration::from_millis(300));
    // The stop may land before the send, before the crash or during the restart, none of them sends it again.
    assert!(f.sent().len() <= 2, "a stopped build is not sent again after the crash");
    let _ = std::fs::remove_file(f.log.with_extension("cx"));
}

fn a_kernel_call_that_ignores_a_stop_costs_the_worker() {
    let f = fake("ok,deaf,ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    f.wait_sent(2);
    f.client.cancel_build();
    match f.event() {
        Event::Stopped { revision } => assert_eq!(revision, 2),
        e => panic!("expected a stop, got {e:?}"),
    }
    assert!(matches!(f.event(), Event::WorkerRestarted { .. }));
    assert_eq!(f.grow(), Some(3));
    assert_eq!(f.mesh().revision, 3);
    assert_eq!(f.sent().len(), 3, "the stopped build is not sent again");
}

fn an_edit_gets_past_a_kernel_call_that_ignores_its_cancel() {
    let f = fake("ok,deaf,ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    f.wait_sent(2);
    f.grow();
    assert_eq!(f.mesh().revision, 3);
    assert_eq!(f.sent()[2..], [(3, None, true, true)]);
}

fn a_request_behind_a_full_mesh_that_ignores_its_cancel_is_answered_by_the_next_worker() {
    let f = fake("draft,deaf,ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.wait_sent(2);
    f.client.request("export", Map::new()).unwrap();
    let _ = std::fs::remove_file(f.log.with_extension("cx"));
}

fn a_draft_is_meshed_in_full_once_the_edits_rest() {
    let f = fake("draft,ok,ok");
    f.client.load(doc("a")).unwrap();
    assert_eq!(f.mesh().revision, 1);
    assert_eq!(f.mesh().revision, 1, "the full mesh is of the same document");
    assert_eq!((f.sent()[1], f.drafts_sent()), ((1, Some(1), false, false), vec![true, false]));
    f.grow();
    assert_eq!(f.mesh().revision, 2);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(f.sent().len(), 3, "a reply that is no draft asks for nothing more");
}

fn a_drag_of_drafts_is_meshed_in_full_once_at_its_end() {
    let f = fake("draft,draft,draft,draft,draft,draft,ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    for _ in 0..5 {
        f.grow();
        f.mesh();
    }
    let last = f.mesh();
    assert_eq!(last.revision, 6);
    assert_eq!(f.drafts_sent(), [true, true, true, true, true, true, false]);
}

fn an_edit_or_a_request_goes_before_the_full_mesh() {
    let f = fake("draft,hold,draft,hold,ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.wait_sent(2);
    f.grow();
    assert_eq!(f.mesh().revision, 2, "the edit is shown, not the mesh it replaced");
    assert_eq!((cancels(&f).len(), f.sent()[2]), (1, (2, None, true, true)));
    f.wait_sent(4);
    f.client.request("export", Map::new()).unwrap();
    assert_eq!(cancels(&f).len(), 2);
    assert_eq!(f.mesh().revision, 2, "the full mesh comes after the request");
    assert_eq!(f.drafts_sent(), [true, false, true, false, false]);
    let _ = std::fs::remove_file(f.log.with_extension("cx"));
}

fn a_full_mesh_that_fails_leaves_the_draft_quietly() {
    for how in ["fail", "crash", "garbage"] {
        let f = fake(&format!("draft,{how},ok"));
        f.client.load(doc("a")).unwrap();
        f.mesh();
        f.wait_sent(2);
        if how == "crash" {
            assert!(matches!(f.event(), Event::WorkerRestarted { .. }));
        }
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(f.sent().len(), 2, "{how}: it is not tried again");
        f.grow();
        assert_eq!(f.mesh().revision, 2, "{how}");
    }
}

fn only_importing_frames_of_a_request_become_stages() {
    let f = fake("ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    let mut imp = Map::new();
    imp.insert("path".into(), json!("s.step"));
    f.client.request("import", imp).unwrap();
    let stages: Vec<(String, i64)> =
        f.rx.try_iter()
            .filter_map(|e| match e {
                Event::Stage { label, pct } => Some((label, pct)),
                _ => None,
            })
            .collect();
    assert_eq!(stages, [("Reading".to_owned(), 37), ("Healing".to_owned(), -1)]);
}

fn the_size_that_fits_comes_once_the_edits_rest() {
    let f = fake("ok,draft,ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.client.find_fit(1, doc("refused"), "f7");
    f.grow();
    f.client.find_fit(2, doc("newer"), "f8");
    assert_eq!(f.mesh().revision, 2);
    assert_eq!(f.mesh().revision, 2, "the full mesh goes before the search");
    match f.event() {
        Event::Fit { revision, refusal } => {
            assert_eq!((revision, &refusal["feature_id"]), (2, &json!("f8")));
            assert_eq!(refusal["message"], json!("\"newer\" fits"));
        }
        e => panic!("expected the size that fits, got {e:?}"),
    }
    std::thread::sleep(Duration::from_millis(400));
    assert!(f.rx.try_recv().is_err(), "the search an edit dropped never answers");
    assert_eq!((f.sent().len(), cancels(&f).len()), (3, 0));
}

fn a_build_that_runs_too_long_gives_way_to_a_newer_edit() {
    let f = fake("ok,ok,hold,ok,hold,ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    f.mesh();
    let mut revision = 2;
    for stopped in 1..=2 {
        f.grow();
        f.wait_sent(1 + 2 * stopped);
        let began = Instant::now();
        std::thread::sleep(Duration::from_millis(700 * (stopped as u64 - 1)));
        assert_eq!(cancels(&f).len(), stopped - 1, "nothing newer waits for it");
        f.grow();
        revision += 2;
        assert_eq!(f.mesh().revision, revision);
        let took = began.elapsed();
        assert!(took > Duration::from_millis(450) && took < Duration::from_millis(950), "{took:?}");
        assert_eq!(cancels(&f).len(), stopped);
    }
    let _ = std::fs::remove_file(f.log.with_extension("cx"));
}

fn a_drag_does_not_stop_the_build_sent_in_place() {
    // A busy machine can hold an edit back so long that the drag really rested, which rightly stops the build.
    let unbroken = (0..20).any(|_| drag_over_a_held_build());
    assert!(unbroken, "no drag went without a pause");
}

/// False when two edits came as far apart as a drag that rests.
fn drag_over_a_held_build() -> bool {
    const RESTS: Duration = Duration::from_millis(250);
    let f = fake("ok,hold,hold,ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    f.wait_sent(2);
    f.grow();
    f.wait_sent(3);
    let mut rested = false;
    let mut before = Instant::now();
    for _ in 0..30 {
        let asked = Instant::now();
        f.grow();
        rested |= before.elapsed() >= RESTS;
        before = asked;
        std::thread::sleep(Duration::from_millis(50));
    }
    let seen = (cancels(&f).len(), f.sent().len());
    rested |= before.elapsed() >= RESTS;
    if !rested {
        assert_eq!(seen, (1, 3), "it runs on while edits keep coming");
        assert_eq!(f.mesh().revision, 33, "once they rest the last one goes");
        assert_eq!((cancels(&f).len(), f.sent()[3]), (2, (33, None, true, true)));
    }
    let _ = std::fs::remove_file(f.log.with_extension("cx"));
    !rested
}

fn a_request_pauses_the_size_search_and_an_edit_drops_it() {
    let f = fake("ok,ok");
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.client.find_fit(1, doc("held"), "f7");
    std::thread::sleep(Duration::from_millis(400));
    f.client.request("export", Map::new()).unwrap();
    assert_eq!(cancels(&f), ["\"ft2\""], "a request does not wait for the search");
    std::thread::sleep(Duration::from_millis(400));
    f.grow();
    assert_eq!(f.mesh().revision, 2);
    assert_eq!(cancels(&f).len(), 2, "the search had started over, and the edit stopped it");
    std::thread::sleep(Duration::from_millis(400));
    assert!(f.rx.try_recv().is_err());
    let _ = std::fs::remove_file(f.log.with_extension("cx"));
}

fn an_insert_keeps_what_its_source_could_not_build() {
    use fundacad_client::transfer::{export::export_warnings, insert};
    let f = fake("ok");
    let baked = |step: &str| {
        let text = json!({"features": [{"id": "f1", "type": step}]}).to_string();
        let source = insert::Source { path: "C:/lid.funda", text: &text, stat: insert::LinkStat::Unknown };
        insert::bake(&f.client.of(Requests::default()), &source, "C:/out/lid.step", || false).unwrap()
    };
    assert_eq!(export_warnings(&baked("broken")), [(Some("f1".into()), "no such step".into())]);
    assert!(export_warnings(&baked("box")).is_empty());
}

fn a_document_over_the_frame_limit_fails_and_the_next_edit_builds() {
    let f = fake("ok,ok");
    let mut d = doc("a");
    d.insert("note".into(), json!("x".repeat(129 << 20)));
    f.client.load(d).unwrap();
    match f.event() {
        Event::Failed { revision, message, .. } => assert!(revision == 1 && message.contains("too large"), "{message}"),
        e => panic!("expected a failure, got {e:?}"),
    }
    f.client.edit(|d| Ok(drop(d.remove("note")))).unwrap();
    assert_eq!(f.mesh().revision, 2);
}

/// Runs `f` on a thread of its own, so a link that hangs fails the test instead of hanging it.
fn within(limit: Duration, f: impl FnOnce() + Send + 'static) {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        f();
        let _ = tx.send(());
    });
    rx.recv_timeout(limit).expect("the link goes on while its worker reads nothing");
}

/// More than a pipe holds.
fn big_request() -> Map<String, Value> {
    Map::from_iter([("path".to_owned(), json!("x".repeat(4 << 20)))])
}

fn a_worker_that_stops_reading_holds_up_neither_an_edit_nor_a_stop() {
    within(Duration::from_secs(40), || {
        let f = fake("deaf,deaf");
        f.client.load(doc("a")).unwrap();
        f.wait_sent(1);
        std::thread::scope(|s| {
            let asked = s.spawn(|| f.client.request("import", big_request()));
            std::thread::sleep(Duration::from_millis(300));
            let t = Instant::now();
            assert_eq!(f.grow(), Some(2));
            f.client.cancel_build();
            assert!(matches!(f.event(), Event::Stopped { revision: 2 }));
            assert!(t.elapsed() < Duration::from_secs(8), "{:?}", t.elapsed());
            f.client.shut_down();
            assert!(asked.join().unwrap().is_err());
        });
    });
}

fn a_worker_that_stops_reading_is_replaced() {
    within(Duration::from_secs(20), || {
        let options = Options { write_grace: Duration::from_secs(1), ..Options::default() };
        let f = fake_of(&std::env::current_exe().unwrap(), "deaf,ok", options);
        f.client.load(doc("a")).unwrap();
        f.wait_sent(1);
        assert!(f.client.request("import", big_request()).unwrap_err().message.contains("stopped"));
        assert!(matches!(f.event(), Event::WorkerRestarted { .. }));
        assert_eq!(f.mesh().revision, 1);
    });
}

fn an_engine_that_will_not_start_fails_the_build_until_it_is_back() {
    let dir = std::env::temp_dir().join(format!("fc-gone-{}-{}", std::process::id(), rand_tag()));
    std::fs::create_dir_all(&dir).unwrap();
    let (exe, away) = (dir.join("engine.exe"), dir.join("away.exe"));
    std::fs::copy(std::env::current_exe().unwrap(), &exe).unwrap();
    let f = fake_of(&exe, "ok,hold,ok", Options::default());
    f.client.load(doc("a")).unwrap();
    f.mesh();
    f.grow();
    f.wait_sent(2);
    std::fs::rename(&exe, &away).unwrap();
    f.client.kill_worker();
    let mut starts = 0;
    let failed = loop {
        match f.event() {
            Event::WorkerStartFailed(_) if starts < 8 => starts += 1,
            Event::WorkerRestarted { .. } => {}
            Event::Failed { revision, .. } => break revision,
            e => panic!("the build is never given up, got {e:?}"),
        }
    };
    assert_eq!(failed, 2);
    std::thread::sleep(Duration::from_secs(3));
    let after = f.rx.try_iter().filter(|e| matches!(e, Event::WorkerStartFailed(_))).count();
    assert!(after <= 1, "it is not tried again on its own");
    std::fs::rename(&away, &exe).unwrap();
    f.grow();
    assert_eq!(f.mesh().revision, 3);
    drop(f);
    let _ = std::fs::remove_dir_all(&dir);
}
