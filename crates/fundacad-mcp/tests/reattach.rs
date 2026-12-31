//! The server re-probes for an app opened after start-up, since hosts launch servers with the HOST. Re-probing
//! REPLACES the document in hand, so the controls, the cases where it must not happen, matter most.

mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use common::FakeEngine;
use fundacad_mcp::server::FundaCad;
use serde_json::{json, Value};

/// `FUNDACAD_SESSION_FILE` and `FUNDACAD_MCP_MODE` are the process's, so these
/// run one at a time.
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|p| p.into_inner())
}

struct Session(PathBuf);

impl Session {
    /// Publish a session file naming `engine`, as the app does while it runs.
    fn published(engine: &FakeEngine) -> Session {
        let path =
            std::env::temp_dir().join(format!("fundacad-test-session-{}-{}.json", std::process::id(), engine.port));
        std::fs::write(&path, json!({"port": engine.port, "token": engine.token, "pid": 4242}).to_string())
            .expect("a temp file");
        std::env::set_var("FUNDACAD_SESSION_FILE", &path);
        Session(path)
    }

    /// No app has ever run on this machine, as far as discovery can tell.
    fn none() -> Session {
        let path = std::env::temp_dir().join("fundacad-test-no-session.json");
        let _ = std::fs::remove_file(&path);
        std::env::set_var("FUNDACAD_SESSION_FILE", &path);
        Session(path)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        std::env::remove_var("FUNDACAD_SESSION_FILE");
        std::env::remove_var("FUNDACAD_MCP_MODE");
    }
}

/// The document a window has open, as the engine reports it shared.
fn shared() -> Value {
    json!({
        "attached": true, "revision": 7, "title": "the user's part",
        "status": {"canEdit": true, "applied": []},
        "document": {"features": [{"id": "f1", "type": "sketch"}], "parameters": {}}})
}

fn sharing_engine() -> FakeEngine {
    FakeEngine::start(|op, _req| match op {
        "ping" => json!({"ok": true, "result": {"pong": true}}),
        "session_state" => json!({"ok": true, "result": shared()}),
        _ => json!({"ok": true, "result": {}}),
    })
}

/// An app whose window is still loading its page for the first `loading` state reads, then reads as `then`.
fn starting_engine(loading: usize, then: Value) -> FakeEngine {
    let reads = Arc::new(AtomicUsize::new(0));
    FakeEngine::start(move |op, _req| match op {
        "ping" => json!({"ok": true, "result": {"pong": true}}),
        "session_state" if reads.fetch_add(1, Ordering::SeqCst) < loading => {
            json!({"ok": true, "result": {"attached": false, "starting": true}})
        }
        "session_state" => json!({"ok": true, "result": then}),
        _ => json!({"ok": true, "result": {}}),
    })
}

fn state_reads(engine: &FakeEngine) -> usize {
    engine.ops().iter().filter(|o| *o == "session_state").count()
}

/// The app's engine, with live editing turned off in the window's settings.
fn silent_engine() -> FakeEngine {
    FakeEngine::start(|op, _req| match op {
        "ping" => json!({"ok": true, "result": {"pong": true}}),
        "session_state" => json!({"ok": true, "result": {"attached": false}}),
        _ => json!({"ok": true, "result": {}}),
    })
}

/// A server as it is a moment after start-up with no app open: private, and
/// nothing built in it yet.
fn fresh() -> (FundaCad, FakeEngine) {
    let private = FakeEngine::always(json!({"ok": true, "result": {}}));
    (FundaCad::with_link(private.link()), private)
}

fn pings(engine: &FakeEngine) -> usize {
    engine.ops().iter().filter(|o| *o == "ping").count()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_app_opening_later_is_noticed() {
    let _serial = serial();
    let app = sharing_engine();
    let _session = Session::published(&app);
    let (srv, _private) = fresh();
    srv.probe_for_the_app().await;
    assert!(srv.is_live().await, "still private after the app appeared");
    let doc = srv.document().await;
    assert_eq!(doc["features"][0]["id"], json!("f1"), "{doc:?}");
    assert_eq!(srv.engine_port().await, app.port);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_still_loading_its_window_is_waited_for_and_adopted() {
    // Staying private would put the first edit in a copy the window never sees, and that edit stops the re-probe.
    let _serial = serial();
    let app = starting_engine(3, shared());
    let _session = Session::published(&app);
    let (srv, _private) = fresh();
    srv.probe_for_the_app().await;
    assert!(srv.is_live().await, "stayed private while the window loaded");
    assert_eq!(srv.document().await["features"][0]["id"], json!("f1"));
    assert_eq!(state_reads(&app), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_app_that_finishes_starting_without_sharing_leaves_the_session_private() {
    let _serial = serial();
    let app = starting_engine(2, json!({"attached": false, "starting": false}));
    let _session = Session::published(&app);
    let (srv, private) = fresh();
    srv.probe_for_the_app().await;
    assert!(!srv.is_live().await, "adopted a window that shares nothing");
    assert_eq!(srv.engine_port().await, private.port);
    assert_eq!(state_reads(&app), 3, "{:?}", app.ops());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_private_engine_is_let_go_of() {
    // It holds a worker nothing will ask for again, and this process is the
    // only thing keeping it alive.
    let _serial = serial();
    let app = sharing_engine();
    let _session = Session::published(&app);
    let (srv, private) = fresh();
    let private_port = private.port;
    srv.probe_for_the_app().await;
    assert_ne!(srv.engine_port().await, private_port, "the private engine was kept");
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_happens_when_no_app_is_open() {
    // The control for everything above: the ordinary case is that the probe
    // finds nothing, and it must cost the caller nothing but a look.
    let _serial = serial();
    let _session = Session::none();
    let (srv, _private) = fresh();
    srv.probe_for_the_app().await;
    assert!(!srv.is_live().await);
    assert_eq!(srv.document().await["features"].as_array().map(Vec::len), Some(0));
}

#[tokio::test(flavor = "multi_thread")]
async fn work_already_done_here_is_not_thrown_away() {
    // THE control: adopting replaces the document, so a server that built something privately stays put;
    // opening the app to look at something else is no request to discard the agent's work.
    let _serial = serial();
    let app = sharing_engine();
    let _session = Session::published(&app);
    let (srv, _private) = fresh();
    srv.set_private_edits(true).await;
    srv.probe_for_the_app().await;
    assert!(!srv.is_live().await, "adopted over work already done");
    assert_eq!(pings(&app), 0, "probed at all, when the answer could not be acted on");
}

#[tokio::test(flavor = "multi_thread")]
async fn standalone_is_left_alone() {
    // Configured to stay private on purpose. Going looking would make the
    // setting mean nothing.
    let _serial = serial();
    let app = sharing_engine();
    let _session = Session::published(&app);
    std::env::set_var("FUNDACAD_MCP_MODE", "standalone");
    let (srv, _private) = fresh();
    srv.probe_for_the_app().await;
    std::env::remove_var("FUNDACAD_MCP_MODE");
    assert!(!srv.is_live().await);
    assert_eq!(pings(&app), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_that_is_not_sharing_leaves_a_working_session() {
    // Live editing is off in the app's settings: the server must end with neither a live session it cannot
    // pull from nor its private engine already stopped.
    let _serial = serial();
    let app = silent_engine();
    let _session = Session::published(&app);
    let (srv, private) = fresh();
    srv.probe_for_the_app().await;
    assert!(!srv.is_live().await, "kept a live session that cannot be read");
    assert_eq!(srv.engine_port().await, private.port, "swapped the link anyway");
    // and the private engine still answers, which is the half-switch bug
    let out = srv.t_schema(Default::default()).await;
    assert!(out.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_closed_app_is_not_re_probed_on_every_call() {
    // With a STALE session file a probe waits out a connect timeout; without this bound every tool call would pay it.
    let _serial = serial();
    let app = silent_engine();
    let _session = Session::published(&app);
    let (srv, _private) = fresh();
    for _ in 0..20 {
        srv.probe_for_the_app().await;
    }
    assert_eq!(pings(&app), 1, "{:?}", app.ops());
    srv.age_probe(fundacad_mcp::server::REPROBE + Duration::from_secs(1)).await; // time passes
    srv.probe_for_the_app().await;
    assert_eq!(pings(&app), 2, "{:?}", app.ops());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_attached_server_stops_asking() {
    let _serial = serial();
    let app = sharing_engine();
    let _session = Session::published(&app);
    let (srv, _private) = fresh();
    srv.probe_for_the_app().await;
    assert!(srv.is_live().await);
    let before = pings(&app);
    for _ in 0..5 {
        srv.age_probe(fundacad_mcp::server::REPROBE + Duration::from_secs(1)).await;
        srv.probe_for_the_app().await;
    }
    assert_eq!(pings(&app), before, "kept probing after it was already attached");
}

// These drive the real binary, since the fall-back to a private engine lives in `call_tool`.

fn attached_process(session: &std::path::Path) -> common::Mcp {
    let mut env = std::collections::BTreeMap::new();
    env.insert("FUNDACAD_SESSION_FILE".to_string(), session.to_string_lossy().into_owned());
    common::Mcp::start(&env, &std::env::temp_dir())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_closed_app_falls_back_to_a_private_engine() {
    // The window closed under a live session; calls must not keep failing until the host restarts this server.
    let _serial = serial();
    let app = sharing_engine();
    let session = Session::published(&app);
    let mut mcp = attached_process(&session.0);

    let live = mcp.call("doc_get", json!({}));
    assert!(live.text.contains("f1"), "did not read the app's document: {}", live.text);

    app.die();
    let _ = std::fs::remove_file(&session.0);
    let after = mcp.call("doc_get", json!({}));
    assert!(!after.is_error, "kept failing after the window closed: {}", after.text);
    assert!(mcp.log().contains("working on a private copy"), "never said it had lost the app: {}", mcp.log());
}

#[tokio::test(flavor = "multi_thread")]
async fn the_app_coming_back_is_found_again() {
    let _serial = serial();
    let app = sharing_engine();
    let session = Session::published(&app);
    let mut mcp = attached_process(&session.0);
    assert!(mcp.call("doc_get", json!({})).text.contains("f1"));

    app.die();
    let _ = std::fs::remove_file(&session.0);
    mcp.call("doc_get", json!({}));

    // A second window, on its own port, publishing the same session file.
    let again = sharing_engine();
    std::fs::write(&session.0, json!({"port": again.port, "token": again.token, "pid": 77}).to_string())
        .expect("a temp file");
    // The re-probe is rate limited, so give it the interval it asks for.
    std::thread::sleep(fundacad_mcp::server::REPROBE + Duration::from_millis(250));
    let back = mcp.call("doc_get", json!({}));
    assert!(back.text.contains("f1"), "did not re-attach once the app was back: {}", back.text);
    assert!(again.ops().iter().any(|o| o == "session_state"), "never reached the new window: {:?}", again.ops());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_private_engine_of_another_build_says_so() {
    // A private engine of another build than the app's can build a document differently, so it is said.
    // This app's engine is a build no checkout has.
    let _serial = serial();
    let app = FakeEngine::start(|op, _req| match op {
        "ping" => json!({"ok": true, "result": {"pong": true, "build": {
            "commit": "0123456789abcdef0123456789abcdef01234567", "commitDate": "2020-01-02"}}}),
        "session_state" => json!({"ok": true, "result": {
            "attached": true, "revision": 7, "title": "the user's part",
            "status": {"canEdit": true, "applied": []},
            "document": {"features": [], "parameters": {}}}}),
        _ => json!({"ok": true, "result": {}}),
    });
    let session = Session::published(&app);
    let mut mcp = attached_process(&session.0);
    assert!(!mcp.call("doc_get", json!({})).is_error);

    app.die();
    let _ = std::fs::remove_file(&session.0);
    let edited = mcp.call("param_set", json!({"name": "w", "expr": 10}));
    assert!(edited.text.contains("private copy"), "{}", edited.text);
    assert!(
        edited.text.contains("commit 0123456789ab of 2020-01-02"),
        "never said the private engine is not FundaCAD's build: {}",
        edited.text
    );
    let built = mcp.call("build", json!({}));
    assert!(
        built.text.contains("commit 0123456789ab of 2020-01-02"),
        "a build on the private engine did not say it: {}",
        built.text
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_of_another_build_that_is_not_sharing_is_named_on_a_build() {
    // The work stays on the engine this server started, and the person opens
    // the result in that window, so the two have to be the same build.
    let _serial = serial();
    let app = FakeEngine::start(|op, _req| match op {
        "ping" => json!({"ok": true, "result": {"pong": true, "build": {
            "commit": "0123456789abcdef0123456789abcdef01234567", "commitDate": "2020-01-02"}}}),
        "session_state" => json!({"ok": true, "result": {"attached": false}}),
        _ => json!({"ok": true, "result": {}}),
    });
    let _session = Session::published(&app);
    std::env::set_var("FUNDACAD_ENGINE_CMD", common::engine_binary());
    let srv = FundaCad::with_link(fundacad_mcp::link::EngineLink::private());
    srv.probe_for_the_app().await;
    assert!(!srv.is_live().await);
    let built = common::text_of(&srv.t_build(Default::default()).await.expect("a reply"));
    std::env::remove_var("FUNDACAD_ENGINE_CMD");
    srv.shutdown().await;
    assert!(
        built.contains("commit 0123456789ab of 2020-01-02"),
        "a build beside a window of another build did not say so: {built}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_not_sharing_is_not_mistaken_for_a_lost_engine() {
    // The control: a window sharing nothing is a setting the user can flip, and
    // it must keep saying so rather than silently going private.
    let _serial = serial();
    let app = silent_engine();
    let session = Session::published(&app);
    let mut mcp = attached_process(&session.0);
    let out = mcp.call("doc_get", json!({}));
    assert!(out.is_error, "{}", out.text);
    assert!(out.text.contains("sharing") || out.text.contains("live editing"), "{}", out.text);
    assert!(
        !mcp.log().contains("working on a private copy"),
        "went private over a setting the user can flip: {}",
        mcp.log()
    );
}

#[test]
fn the_session_file_is_read_and_a_broken_one_is_not_believed() {
    let _serial = serial();
    let path = std::env::temp_dir().join("fundacad-test-session-shapes.json");
    let cases: &[(&str, bool)] = &[
        (r#"{"port": 8765, "token": "t", "pid": 1}"#, true),
        (r#"{"port": 0, "token": "t"}"#, false),
        (r#"{"port": 8765, "token": ""}"#, false),
        (r#"{"port": "8765", "token": "t"}"#, false),
        ("not json at all", false),
    ];
    for (body, want) in cases {
        std::fs::write(&path, body).expect("a temp file");
        let read = fundacad_mcp::app_session::read_session_file(Some(&path));
        assert_eq!(read.is_some(), *want, "{body}");
    }
    let _ = std::fs::remove_file(&path);
    assert!(
        fundacad_mcp::app_session::read_session_file(Some(&path)).is_none(),
        "a file that is not there is not an app"
    );
}

#[test]
fn the_server_looks_where_the_app_writes_and_never_in_fundacad_1s_folder() {
    use fundacad_core::app_folder;
    use fundacad_mcp::app_session::{app_data_dir, session_file_path};
    let _serial = serial();
    let env = app_folder::process_env;
    let folder = app_folder::folder(app_folder::Os::HERE, &env).expect("the test account has a home folder");
    assert_eq!(app_data_dir(), folder);
    assert_eq!(Some(session_file_path(None)), app_folder::session_file(&env, Some(folder)));
    assert!(!session_file_path(None).to_string_lossy().contains("dev.fundacad.app"));
}

#[tokio::test(flavor = "multi_thread")]
async fn saved_private_work_does_not_keep_the_assistant_from_the_app_that_came_back() {
    let _serial = serial();
    let app = sharing_engine();
    let session = Session::published(&app);
    let mut mcp = attached_process(&session.0);
    assert!(mcp.call("doc_get", json!({})).text.contains("f1"));
    let dir = tempfile::Builder::new().prefix("reattach-").tempdir().unwrap();
    let file = dir.path().join("private.funda");

    app.die();
    let _ = std::fs::remove_file(&session.0);
    let edited = mcp.call("param_set", json!({"name": "w", "expr": 10}));
    assert!(edited.text.contains("private copy"), "{}", edited.text);

    let again = sharing_engine();
    std::fs::write(&session.0, json!({"port": again.port, "token": again.token, "pid": 77}).to_string())
        .expect("a temp file");
    std::thread::sleep(fundacad_mcp::server::REPROBE + Duration::from_millis(250));
    // The control: work that is nowhere else yet stays in hand, and each edit says where it went.
    let more = mcp.call("param_set", json!({"name": "h", "expr": 7}));
    assert!(more.text.contains("private copy"), "an edit the open window never sees did not say so: {}", more.text);
    assert!(mcp.call("doc_get", json!({})).text.contains("\"w\""), "unsaved work was dropped for the app's document");

    let saved = mcp.call("doc_save", json!({"path": file.to_string_lossy()}));
    assert!(!saved.is_error, "{}", saved.text);
    std::thread::sleep(fundacad_mcp::server::REPROBE + Duration::from_millis(250));
    let bytes = std::fs::read(&file).unwrap();

    // Asked for before the assistant knows whose document this now is, so it is not applied to the user's.
    let first = mcp.call("param_set", json!({"name": "d", "expr": 3}));
    assert!(first.is_error && first.text.contains("open again"), "{}", first.text);
    let back = mcp.call("doc_get", json!({}));
    assert!(back.text.contains("f1"), "did not go back to the app after the save: {}", back.text);
    let bare = mcp.call("doc_save", json!({}));
    assert!(bare.is_error && bare.text.contains("No path given"), "{}", bare.text);
    assert_eq!(std::fs::read(&file).unwrap(), bytes, "the app's document was written over the private file");
}

#[tokio::test(flavor = "multi_thread")]
async fn attach_mode_refuses_once_the_app_is_gone_instead_of_going_private() {
    let _serial = serial();
    let app = sharing_engine();
    let session = Session::published(&app);
    let env = common::env(&[("FUNDACAD_MCP_MODE", "attach"), ("FUNDACAD_SESSION_FILE", &session.0.to_string_lossy())]);
    let mut mcp = common::Mcp::start(&env, &std::env::temp_dir());
    assert!(mcp.call("doc_get", json!({})).text.contains("f1"));

    app.die();
    let _ = std::fs::remove_file(&session.0);
    for call in 0..2 {
        let out = mcp.call("param_set", json!({"name": "w", "expr": 10}));
        assert!(out.is_error && out.text.contains("attach"), "call {call} went to a private copy: {}", out.text);
    }
    assert!(!mcp.call("schema", json!({})).is_error);

    let again = sharing_engine();
    std::fs::write(&session.0, json!({"port": again.port, "token": again.token, "pid": 77}).to_string())
        .expect("a temp file");
    std::thread::sleep(fundacad_mcp::server::REPROBE + Duration::from_millis(250));
    let back = mcp.call("doc_get", json!({}));
    assert!(back.text.contains("f1"), "{}", back.text);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_private_engine_that_stalled_is_replaced_before_the_next_call() {
    let _serial = serial();
    let env = [("FUNDACAD_ENGINE_TEST_OPS", "1"), ("FUNDACAD_STALL_TIMEOUT", "2")];
    std::env::set_var("FUNDACAD_ENGINE_CMD", common::engine_binary());
    env.iter().for_each(|(k, v)| std::env::set_var(k, v));
    let link = fundacad_mcp::link::EngineLink::private();
    // Not resent on a lost connection, so it only answers when the link sees that the engine is gone.
    let quick = json!({"seconds": 0});
    let fine = link.call("testSleep", quick.clone()).await.expect("the engine answers");
    let first = link.engine_pid().await;
    let stalled = link.call("testSleep", json!({"seconds": 60, "deaf": true})).await.expect("the stall is answered");
    tokio::time::sleep(Duration::from_millis(500)).await;
    let next = link.call("testSleep", quick).await;
    let second = link.engine_pid().await;
    link.stop().await;
    env.iter().for_each(|(k, _)| std::env::remove_var(k));
    std::env::remove_var("FUNDACAD_ENGINE_CMD");

    assert_eq!(fine["ok"], json!(true), "{fine}");
    assert!(stalled["error"]["message"].as_str().unwrap_or_default().contains("was restarted"), "{stalled}");
    assert_eq!(next.expect("the call after a stall reaches an engine")["ok"], json!(true));
    assert!(first.is_some() && second.is_some() && first != second, "still engine {first:?} after a stall");
}
