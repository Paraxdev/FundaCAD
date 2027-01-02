//! Three processes, one document: a real engine, a real session file, a host loop doing what
//! `src/live/liveSession.ts` does, and `fundacad-mcp` over stdio, since the stubbed suites pass even if
//! the halves disagree on field names. Each case has a control, so none can pass vacuously.

mod common;

use common::{a_document, Host, Mcp, RealEngine, ToolReply};
use serde_json::{json, Value};

/// The call returns only once the app adopts the edit, which it does on its own loop, here a thread.
async fn while_pumping(
    mut mcp: Mcp,
    host: &mut Host,
    name: &'static str,
    args: Value,
    seconds: f64,
) -> (Mcp, ToolReply) {
    let handle = tokio::task::spawn_blocking(move || {
        let reply = mcp.call(name, args);
        (mcp, reply)
    });
    host.pump(seconds).await;
    handle.await.expect("the tool call thread")
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_reads_and_edits_the_document_the_app_has_open() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.tick().await;

    let mut mcp = Mcp::start(&engine.mcp_env("auto", true), &std::env::temp_dir());
    let read = mcp.call("doc_get", json!({}));
    assert!(!read.is_error, "{}", read.text);
    assert!(read.text.contains("from-the-app"), "the agent did not read the app's document: {:.200}", read.text);

    let (_mcp, out) = while_pumping(
        mcp,
        &mut host,
        "feature_add",
        json!({"feature": {"id": "hole1", "type": "cylinder", "radius": 3, "height": 40,
                           "operation": "cut", "name": "from-the-agent"}}),
        10.0,
    )
    .await;

    assert!(!out.is_error, "{}", out.text);
    assert!(out.text.contains("applied in FundaCAD"), "{}", out.text);
    let names = host.feature_names();
    assert!(names.iter().any(|n| n == "from-the-agent"), "the edit never reached the app: {names:?}");
    assert!(names.iter().any(|n| n == "from-the-app"), "the edit replaced the app's own work: {names:?}");
    assert_eq!(host.rev, 2, "the app did not raise the revision");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_against_a_stale_revision_is_refused() {
    // At the wire, not through a tool: the MCP path re-reads before every call and so can never be stale itself.
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.tick().await;
    host.doc = a_document(4, "the-user-moved-it");
    host.rev += 1;
    host.tick().await;

    let reply = host
        .call(
            "session_propose",
            json!({"document": a_document(9, "stale"), "baseRevision": 1,
                   "name": "a slow agent"}),
        )
        .await;
    let res = reply.get("result").cloned().unwrap_or_else(|| json!({}));
    assert_eq!(res["ok"], json!(false), "{res}");
    assert_eq!(res["reason"], json!("stale"), "{res}");
    assert!(res["message"].as_str().unwrap_or_default().contains(&host.rev.to_string()), "{res}");

    host.tick().await;
    let names = host.feature_names();
    assert!(!names.iter().any(|n| n == "stale"), "a stale edit was applied anyway: {names:?}");

    // The control: the SAME edit against the current revision goes through, or
    // "stale" would just be a word for "no".
    let ok = host
        .call(
            "session_propose",
            json!({"document": a_document(9, "fresh"), "baseRevision": host.rev,
                   "name": "a slow agent"}),
        )
        .await;
    assert_eq!(ok["result"]["ok"], json!(true), "{ok}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_read_only_window_refuses_by_name_rather_than_by_timeout() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.can_edit = false;
    host.tick().await;

    let mcp = Mcp::start(&engine.mcp_env("auto", true), &std::env::temp_dir());
    let (_mcp, out) = while_pumping(
        mcp,
        &mut host,
        "feature_add",
        json!({"feature": {"id": "s1", "type": "sphere", "radius": 4}}),
        5.0,
    )
    .await;
    assert!(out.is_error, "a read-only window accepted an edit: {}", out.text);
    assert!(out.text.to_lowercase().contains("read-only"), "{}", out.text);
    assert!(!out.text.contains("did not apply"), "refused as a timeout: {}", out.text);
    assert_eq!(host.doc["features"].as_array().map(Vec::len), Some(1), "{}", host.doc["features"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn with_no_app_advertised_the_agent_works_on_its_own_copy() {
    // The control for the whole file. Without it, every assertion above could
    // be satisfied by a server that ignored discovery entirely.
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.tick().await;

    let mut mcp = Mcp::start(&engine.mcp_env("auto", false), &std::env::temp_dir());
    let out = mcp.call("doc_get", json!({}));
    assert!(!out.is_error, "{}", out.text);
    assert!(!out.text.contains("from-the-app"), "it found a session it was not told about: {:.200}", out.text);
    let doc: Value = serde_json::from_str(&out.text).expect("doc_get is JSON");
    assert_eq!(doc["features"], json!([]), "{}", out.text);
}

#[test]
fn attach_mode_refuses_to_start_rather_than_working_on_a_copy() {
    // `attach` is for a host meant for the open document only, where a quiet fallback would look like ignored edits.
    let engine = RealEngine::start();
    let env = engine.mcp_env("attach", false);
    let mut cmd = std::process::Command::new(common::mcp_binary());
    for (k, v) in &env {
        cmd.env(k, v);
    }
    let out = cmd.stdin(std::process::Stdio::piped()).output().expect("the MCP binary is built");
    assert!(!out.status.success(), "attach mode started with no app to attach to");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("no FundaCAD window is running"), "{said}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_folder_of_the_file_the_app_has_open_is_one_the_agent_may_write() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    let own = tempfile::Builder::new().prefix("live-own-").tempdir().unwrap();
    let work = tempfile::Builder::new().prefix("live-work-").tempdir().unwrap();
    let parts = work.path().join("parts");
    let elsewhere = work.path().join("elsewhere");
    std::fs::create_dir_all(&parts).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    host.title = parts.join("part.funda").to_string_lossy().into_owned();
    host.tick().await;

    let mut env = engine.mcp_env("auto", true);
    let tmp = own.path().to_string_lossy().into_owned();
    for k in ["TMP", "TEMP", "TMPDIR"] {
        env.insert(k.into(), tmp.clone());
    }
    // By default every plain folder is reached; strict is where the open
    // document's folder matters.
    env.insert("FUNDACAD_MCP_STRICT".into(), "1".into());
    let mcp = Mcp::start(&env, own.path());
    let beside = parts.join("from-the-agent.funda");
    let (mcp, out) = while_pumping(mcp, &mut host, "doc_save", json!({"path": beside.to_string_lossy()}), 5.0).await;
    assert!(!out.is_error, "{}", out.text);
    assert!(beside.exists());
    let (_mcp, out) =
        while_pumping(mcp, &mut host, "doc_save", json!({"path": elsewhere.join("a.funda").to_string_lossy()}), 5.0)
            .await;
    assert!(out.is_error && out.text.contains("outside the folders"), "{}", out.text);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_document_is_refused_by_name_while_the_app_imports_and_an_edit_is_not() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.importing = true;
    host.tick().await;

    let mcp = Mcp::start(&engine.mcp_env("auto", true), &std::env::temp_dir());
    let (mcp, replaced) = while_pumping(mcp, &mut host, "doc_new", json!({}), 5.0).await;
    let kept = host.feature_names();
    let (mcp, edited) = while_pumping(
        mcp,
        &mut host,
        "feature_add",
        json!({"feature": {"id": "s1", "type": "sphere", "radius": 4, "name": "during-the-import"}}),
        5.0,
    )
    .await;
    let after_edit = host.feature_names();

    // The control: once the import has landed, the same doc_new goes through.
    host.importing = false;
    let (_mcp, later) = while_pumping(mcp, &mut host, "doc_new", json!({}), 5.0).await;

    assert!(replaced.is_error, "a new document replaced the one an import is read into: {}", replaced.text);
    assert!(replaced.text.contains("an import is still being read"), "{}", replaced.text);
    assert!(!replaced.text.contains("did not apply"), "refused as a timeout: {}", replaced.text);
    assert_eq!(kept, vec!["from-the-app".to_string()]);
    assert!(!edited.is_error, "{}", edited.text);
    assert_eq!(after_edit, vec!["from-the-app".to_string(), "during-the-import".to_string()]);
    assert!(!later.is_error, "{}", later.text);
    assert_eq!(host.feature_names(), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_the_app_applied_is_reported_applied_even_if_another_document_opens_right_after() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.session = Some("doc-a".into());
    host.opens_after_apply = Some("doc-b".into());
    host.tick().await;

    let mcp = Mcp::start(&engine.mcp_env("auto", true), &std::env::temp_dir());
    let (mcp, out) = while_pumping(
        mcp,
        &mut host,
        "feature_add",
        json!({"feature": {"id": "s1", "type": "sphere", "radius": 4.5, "name": "from-the-agent"}}),
        5.0,
    )
    .await;
    let applied = host.applied.clone();

    // The wire half: an edit the user's own change overtook before the next publish is refused by id, not applied.
    let stale = host
        .call(
            "session_propose",
            json!({"document": a_document(3, "overtaken"), "baseRevision": host.rev, "doc": "doc-b"}),
        )
        .await;
    host.doc = a_document(2, "the-user-moved-it");
    host.rev += 1;
    host.tick().await;
    let st = host.call("session_state", json!({})).await;
    drop(mcp);

    assert!(!out.is_error, "an applied edit was reported as not applied: {}", out.text);
    assert!(out.text.contains("applied in FundaCAD"), "{}", out.text);
    assert_eq!(applied.len(), 1);
    let id = stale["result"]["proposal"].clone();
    let refused: Vec<Value> = st["result"]["status"]["refused"].as_array().cloned().unwrap_or_default();
    assert_eq!(refused.iter().map(|r| r["id"].clone()).collect::<Vec<_>>(), vec![id], "{st}");
    assert!(refused[0]["message"].as_str().unwrap_or_default().contains("doc_get"), "{st}");
    assert_eq!(host.feature_names(), vec!["the-user-moved-it".to_string(), "the-user-moved-it".to_string()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_is_not_answered_from_ids_the_app_kept_from_before_sharing_was_turned_off_and_on() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.tick().await;
    let first =
        host.call("session_propose", json!({"document": a_document(2, "before"), "baseRevision": host.rev})).await;
    let old = first["result"]["proposal"].as_str().expect("a proposal id").to_string();
    // The app keeps its list through stop() and start(), and the first id after a release used to repeat this one.
    host.applied = vec!["p-stale".into(), old.clone()];
    assert_eq!(host.call("session_release", json!({})).await["result"]["ok"], true);
    host.tick().await;

    let mcp = Mcp::start(&engine.mcp_env("auto", true), &std::env::temp_dir());
    let (_mcp, out) = while_pumping(
        mcp,
        &mut host,
        "feature_add",
        json!({"feature": {"id": "s1", "type": "sphere", "radius": 4.5, "name": "from-the-agent"}}),
        6.0,
    )
    .await;

    assert!(!out.is_error, "a stale refusal answered the new edit: {}", out.text);
    assert!(out.text.contains("applied in FundaCAD"), "{}", out.text);
    assert_eq!(host.applied.len(), 3, "{:?}", host.applied);
    assert!(!host.applied[..2].contains(&host.applied[2]), "a new id repeated an old one: {:?}", host.applied);
    assert_eq!(host.feature_names(), vec!["from-the-app".to_string(), "from-the-agent".to_string()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_doc_open_the_app_refused_leaves_doc_save_on_the_file_it_saved_to_before() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.session = Some("doc-a".into());
    host.importing = true;
    host.tick().await;
    let dir = tempfile::Builder::new().prefix("live-refused-open-").tempdir().unwrap();
    let mine = dir.path().join("mine.funda");
    let theirs = dir.path().join("theirs.funda");
    let theirs_bytes = serde_json::to_vec(&a_document(3, "theirs")).unwrap();
    std::fs::write(&theirs, &theirs_bytes).unwrap();
    let env = engine.mcp_env("auto", true);
    let open = json!({"path": theirs.to_string_lossy()});

    // Never saved: the refused open leaves no path behind, so a bare save asks for one.
    let fresh = Mcp::start(&env, dir.path());
    let (fresh, opened) = while_pumping(fresh, &mut host, "doc_open", open.clone(), 5.0).await;
    let (_fresh, bare) = while_pumping(fresh, &mut host, "doc_save", json!({}), 5.0).await;
    assert!(opened.is_error, "{}", opened.text);
    assert!(bare.is_error && bare.text.contains("No path given"), "{}", bare.text);
    assert_eq!(std::fs::read(&theirs).unwrap(), theirs_bytes);

    // Saved once: the refused open keeps the earlier path.
    let mcp = Mcp::start(&env, dir.path());
    let (mcp, first) = while_pumping(mcp, &mut host, "doc_save", json!({"path": mine.to_string_lossy()}), 5.0).await;
    let (mcp, opened) = while_pumping(mcp, &mut host, "doc_open", open.clone(), 5.0).await;
    let (mcp, bare) = while_pumping(mcp, &mut host, "doc_save", json!({}), 5.0).await;
    assert!(!first.is_error, "{}", first.text);
    assert!(opened.is_error, "{}", opened.text);
    assert!(!bare.is_error && bare.text.contains("mine.funda"), "{}", bare.text);
    assert_eq!(std::fs::read(&theirs).unwrap(), theirs_bytes);

    // The control: an open the app adopts moves the save path to the opened file.
    host.importing = false;
    let (mcp, opened) = while_pumping(mcp, &mut host, "doc_open", open, 5.0).await;
    let (_mcp, bare) = while_pumping(mcp, &mut host, "doc_save", json!({}), 5.0).await;
    assert!(!opened.is_error, "{}", opened.text);
    assert_eq!(host.feature_names(), vec!["theirs".to_string(); 3]);
    assert!(!bare.is_error && bare.text.contains("theirs.funda"), "{}", bare.text);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_material_tool_reaches_the_app_as_an_edit_beside_the_document_it_falls_back_to() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.tick().await;

    let mcp = Mcp::start(&engine.mcp_env("auto", true), &std::env::temp_dir());
    let (mcp, made) = while_pumping(
        mcp,
        &mut host,
        "material_set",
        json!({"id": "m-brass", "name": "Brass", "color": "#b5a642", "metalness": 1}),
        4.0,
    )
    .await;
    assert!(!made.is_error && made.text.contains("applied in FundaCAD"), "{}", made.text);
    let (mcp, on_body) =
        while_pumping(mcp, &mut host, "material_assign", json!({"material": "m-brass", "bodies": ["body1"]}), 4.0)
            .await;
    assert!(!on_body.is_error, "{}", on_body.text);
    let (_mcp, on_face) = while_pumping(
        mcp,
        &mut host,
        "material_assign",
        json!({"material": "m-brass", "faces": [{"body": "body1", "face": 2}]}),
        4.0,
    )
    .await;
    assert!(!on_face.is_error, "{}", on_face.text);

    let [made, on_body, on_face] = &host.proposals[..] else {
        panic!("three proposals, got {:?}", host.proposals);
    };
    let brass = made["edit"]["library"].as_array().unwrap().iter().find(|m| m["id"] == "m-brass");
    assert_eq!(brass.map(|m| m["metalness"].clone()), Some(json!(1)));
    assert_eq!(made["edit"]["library"], made["document"]["materials"]);
    assert_eq!((made["edit"].get("bodies"), made["edit"].get("faces")), (None, None));

    assert_eq!(on_body["edit"], json!({"kind": "materials", "bodies": {"body1": "m-brass"}}));
    assert_eq!(on_body["document"]["bodyMaterial"], json!({"body1": "m-brass"}));

    assert_eq!(on_face["edit"]["faces"][0]["material"], "m-brass");
    assert_eq!(
        (on_face["edit"]["faces"][0]["body"].clone(), on_face["edit"]["faces"][0]["face"].clone()),
        (json!("body1"), json!(2))
    );
    assert_eq!(on_face["edit"]["faces"][0]["print"], on_face["document"]["facePrints"]["body1#2"]);
    assert!(on_face["edit"]["faces"][0]["print"].is_object(), "{}", on_face["edit"]);
    assert_eq!(on_face["document"]["faceMaterials"], json!({"body1#2": "m-brass"}));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_live_list_never_asks_for_a_build_to_move_face_numbers() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.tick().await;

    let mcp = Mcp::start(&engine.mcp_env("auto", true), &std::env::temp_dir());
    let (mcp, made) =
        while_pumping(mcp, &mut host, "material_set", json!({"id": "m-brass", "color": "#b5a642"}), 4.0).await;
    assert!(!made.is_error, "{}", made.text);
    let face = json!({"material": "m-brass", "faces": [{"body": "body1", "face": 2}]});
    let (mcp, on_face) = while_pumping(mcp, &mut host, "material_assign", face, 4.0).await;
    assert!(!on_face.is_error, "{}", on_face.text);
    let added = json!({"feature": {"id": "b2", "type": "box", "length": 5, "width": 5, "height": 5}});
    let (mcp, out) = while_pumping(mcp, &mut host, "feature_add", added, 4.0).await;
    assert!(!out.is_error, "{}", out.text);

    let (_mcp, list) = while_pumping(mcp, &mut host, "material_list", json!({}), 4.0).await;
    assert!(list.text.contains("body1 F2"), "{}", list.text);
    assert!(!list.text.contains("has not been built"), "{}", list.text);
}

#[tokio::test(flavor = "multi_thread")]
async fn only_a_material_tool_sends_an_edit() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.tick().await;

    let mcp = Mcp::start(&engine.mcp_env("auto", true), &std::env::temp_dir());
    let (_mcp, out) = while_pumping(
        mcp,
        &mut host,
        "feature_add",
        json!({"feature": {"id": "b2", "type": "box", "length": 5, "width": 5, "height": 5}}),
        4.0,
    )
    .await;
    assert!(!out.is_error, "{}", out.text);
    assert_eq!(host.proposals.len(), 1);
    assert_eq!(host.proposals[0].get("edit"), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bare_save_after_the_app_opened_another_document_leaves_the_first_file_alone() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.session = Some("doc-a".into());
    host.tick().await;
    let dir = tempfile::Builder::new().prefix("live-other-doc-").tempdir().unwrap();
    let mine = dir.path().join("mine.funda");

    let mcp = Mcp::start(&engine.mcp_env("auto", true), dir.path());
    let (mcp, first) = while_pumping(mcp, &mut host, "doc_save", json!({"path": mine.to_string_lossy()}), 3.0).await;
    assert!(!first.is_error, "{}", first.text);

    // The control: the same document, moved on by the user, still saves to its file.
    host.doc = a_document(2, "edited-in-the-app");
    host.rev += 1;
    host.tick().await;
    let (mcp, again) = while_pumping(mcp, &mut host, "doc_save", json!({}), 3.0).await;
    assert!(!again.is_error && again.text.contains("mine.funda"), "{}", again.text);
    let saved = std::fs::read(&mine).unwrap();
    let (doc, _) = fundacad_mcp::docfile::read_document(&mine).unwrap();
    assert_eq!(doc["features"], host.doc["features"]);

    host.session = Some("doc-b".into());
    host.doc = a_document(3, "another-document");
    host.rev += 1;
    host.tick().await;
    let (_mcp, bare) = while_pumping(mcp, &mut host, "doc_save", json!({}), 3.0).await;
    assert!(bare.is_error && bare.text.contains("No path given"), "{}", bare.text);
    assert_eq!(std::fs::read(&mine).unwrap(), saved, "another document was written over the saved file");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bare_save_after_the_user_undid_a_doc_open_leaves_the_opened_file_alone() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.session = Some("doc-a".into());
    host.tick().await;
    let mine = host.doc.clone();
    let dir = tempfile::Builder::new().prefix("live-undone-open-").tempdir().unwrap();
    let theirs = dir.path().join("theirs.funda");
    let bytes = serde_json::to_vec(&a_document(3, "theirs")).unwrap();
    std::fs::write(&theirs, &bytes).unwrap();

    let mcp = Mcp::start(&engine.mcp_env("auto", true), dir.path());
    let open = json!({"path": theirs.to_string_lossy()});
    let (mcp, opened) = while_pumping(mcp, &mut host, "doc_open", open, 3.0).await;
    assert!(!opened.is_error, "{}", opened.text);

    host.doc = mine;
    host.replacement = None;
    host.rev += 1;
    host.tick().await;
    let (_mcp, bare) = while_pumping(mcp, &mut host, "doc_save", json!({}), 3.0).await;
    assert!(bare.is_error && bare.text.contains("No path given"), "{}", bare.text);
    assert_eq!(std::fs::read(&theirs).unwrap(), bytes);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_undone_doc_open_is_told_from_an_edit_of_the_opened_document() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.session = Some("doc-a".into());
    host.tick().await;
    let mine = host.doc.clone();
    let dir = tempfile::Builder::new().prefix("live-edited-open-").tempdir().unwrap();
    let theirs = dir.path().join("theirs.funda");
    std::fs::write(&theirs, serde_json::to_vec(&a_document(3, "theirs")).unwrap()).unwrap();
    let draw = |doc: &mut Value, id: &str| {
        let more = json!({"id": id, "type": "box", "width": 7.0, "height": 3.0, "depth": 2.0});
        doc["features"].as_array_mut().unwrap().push(more);
    };

    let mcp = Mcp::start(&engine.mcp_env("auto", true), dir.path());
    let open = json!({"path": theirs.to_string_lossy()});
    let (mcp, opened) = while_pumping(mcp, &mut host, "doc_open", open, 3.0).await;
    assert!(!opened.is_error, "{}", opened.text);
    draw(&mut host.doc, "drawn");
    host.rev += 1;
    let (mcp, kept) = while_pumping(mcp, &mut host, "doc_save", json!({}), 3.0).await;
    assert!(!kept.is_error, "{}", kept.text);
    let bytes = std::fs::read(&theirs).unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("drawn"));

    host.doc = mine;
    host.replacement = None;
    draw(&mut host.doc, "other");
    host.rev += 1;
    let (_mcp, bare) = while_pumping(mcp, &mut host, "doc_save", json!({}), 3.0).await;
    assert!(bare.is_error && bare.text.contains("No path given"), "{}", bare.text);
    assert_eq!(std::fs::read(&theirs).unwrap(), bytes);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_undone_doc_open_of_a_document_that_differs_in_a_parameter_alone_leaves_the_file_alone() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.session = Some("doc-a".into());
    let sized = |doc: &mut Value, width: f64| {
        doc["parameters"] = json!({"width": width});
        doc["paramDefs"] = json!({"width": {"unit": "mm", "expr": width.to_string()}});
    };
    sized(&mut host.doc, 20.0);
    host.tick().await;
    let mine = host.doc.clone();
    let dir = tempfile::Builder::new().prefix("live-param-open-").tempdir().unwrap();
    let theirs = dir.path().join("theirs.funda");
    let mut other = mine.clone();
    sized(&mut other, 40.0);
    let bytes = serde_json::to_vec(&other).unwrap();
    std::fs::write(&theirs, &bytes).unwrap();

    let mcp = Mcp::start(&engine.mcp_env("auto", true), dir.path());
    let open = json!({"path": theirs.to_string_lossy()});
    let (mcp, opened) = while_pumping(mcp, &mut host, "doc_open", open, 3.0).await;
    assert!(!opened.is_error, "{}", opened.text);

    host.doc = mine;
    host.replacement = None;
    let more = json!({"id": "drawn", "type": "box", "width": 7.0, "height": 3.0, "depth": 2.0});
    host.doc["features"].as_array_mut().unwrap().push(more);
    host.rev += 1;
    let (_mcp, bare) = while_pumping(mcp, &mut host, "doc_save", json!({}), 3.0).await;
    assert!(bare.is_error && bare.text.contains("No path given"), "{}", bare.text);
    assert_eq!(std::fs::read(&theirs).unwrap(), bytes);
}

#[tokio::test(flavor = "multi_thread")]
async fn changing_an_unused_parameter_after_undoing_an_open_never_saves_over_the_opened_file() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.session = Some("doc-a".into());
    let dir = tempfile::Builder::new().prefix("live-unused-param-").tempdir().unwrap();
    let theirs = dir.path().join("theirs.funda");
    let bytes = serde_json::to_vec(&host.doc).unwrap();
    std::fs::write(&theirs, &bytes).unwrap();
    host.doc["parameters"] = json!({"unused": 12.5});
    host.doc["paramDefs"] = json!({"unused": {"unit": "mm", "expr": "12.5"}});
    let mine = host.doc.clone();
    host.tick().await;

    let mcp = Mcp::start(&engine.mcp_env("auto", true), dir.path());
    let open = json!({"path": theirs.to_string_lossy()});
    let (mcp, opened) = while_pumping(mcp, &mut host, "doc_open", open, 3.0).await;
    assert!(!opened.is_error, "{}", opened.text);
    assert!(host.replacement.is_some());
    host.doc = mine;
    host.replacement = None;
    host.doc["parameters"]["unused"] = json!(17.5);
    host.doc["paramDefs"]["unused"]["expr"] = json!("17.5");
    host.rev += 2;
    host.tick().await;

    let (mcp, bare) = while_pumping(mcp, &mut host, "doc_save", json!({}), 3.0).await;
    assert!(bare.is_error && bare.text.contains("provide the path"), "{}", bare.text);
    assert_eq!(std::fs::read(&theirs).unwrap(), bytes);
    let path = dir.path().join("mine.funda");
    let (_mcp, saved) = while_pumping(mcp, &mut host, "doc_save", json!({"path": path}), 3.0).await;
    assert!(!saved.is_error, "{}", saved.text);
    let (saved, _) = fundacad_mcp::docfile::read_document(&path).unwrap();
    assert_eq!(saved["parameters"]["unused"], 17.5);
}

#[tokio::test(flavor = "multi_thread")]
async fn opening_an_identical_file_without_a_replacement_cannot_redirect_a_save() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.session = Some("doc-a".into());
    host.doc["bodyIds"] = json!({});
    host.tick().await;
    let dir = tempfile::Builder::new().prefix("live-identical-open-").tempdir().unwrap();
    let path = dir.path().join("other.funda");
    let jpeg = [255, 216, 255, 224, 18];
    fundacad_format::json_doc::write_json_document(&path, &host.doc.to_string(), &Default::default(), Some(&jpeg))
        .unwrap();
    let bytes = std::fs::read(&path).unwrap();
    assert!(fundacad_mcp::docfile::read_document_full(&path).unwrap().2.picture.is_some());
    let mcp = Mcp::start(&engine.mcp_env("auto", true), dir.path());
    let (mcp, opened) = while_pumping(mcp, &mut host, "doc_open", json!({"path": path}), 3.0).await;
    assert!(!opened.is_error, "{}", opened.text);
    assert!(host.proposals.is_empty());
    let (mcp, bare) = while_pumping(mcp, &mut host, "doc_save", json!({}), 3.0).await;
    assert!(bare.is_error && bare.text.contains("provide the path"), "{}", bare.text);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
    let copy = dir.path().join("copy.funda");
    let (_, saved) = while_pumping(mcp, &mut host, "doc_save", json!({"path": copy}), 3.0).await;
    assert!(!saved.is_error, "{}", saved.text);
    assert!(fundacad_mcp::docfile::read_document_full(&copy).unwrap().2.picture.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_without_document_identity_needs_an_explicit_save_path() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.tick().await;
    let dir = tempfile::Builder::new().prefix("live-no-identity-").tempdir().unwrap();
    let path = dir.path().join("part.funda");
    let mcp = Mcp::start(&engine.mcp_env("auto", true), dir.path());
    let (mcp, saved) = while_pumping(mcp, &mut host, "doc_save", json!({"path": path}), 3.0).await;
    assert!(!saved.is_error, "{}", saved.text);
    let bytes = std::fs::read(&path).unwrap();
    host.doc = a_document(2, "another");
    host.rev += 1;
    host.tick().await;
    let (_mcp, bare) = while_pumping(mcp, &mut host, "doc_save", json!({}), 3.0).await;
    assert!(bare.is_error && bare.text.contains("provide the path"), "{}", bare.text);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_undone_open_that_changed_only_body_numbers_leaves_the_file_alone() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.session = Some("doc-a".into());
    host.doc["version"] = json!(10);
    host.doc["bodyIds"] = json!({"f0:0": "body1"});
    host.tick().await;
    let mine = host.doc.clone();
    let dir = tempfile::Builder::new().prefix("live-body-open-").tempdir().unwrap();
    let theirs = dir.path().join("theirs.funda");
    let mut other = mine.clone();
    other["bodyIds"] = json!({"f0:0": "body7"});
    let bytes = serde_json::to_vec(&other).unwrap();
    std::fs::write(&theirs, &bytes).unwrap();

    let mcp = Mcp::start(&engine.mcp_env("auto", true), dir.path());
    let open = json!({"path": theirs.to_string_lossy()});
    let (mcp, opened) = while_pumping(mcp, &mut host, "doc_open", open, 3.0).await;
    assert!(!opened.is_error, "{}", opened.text);
    assert_eq!(host.doc["bodyIds"], other["bodyIds"]);

    host.doc = mine;
    host.replacement = None;
    host.rev += 1;
    let (_mcp, bare) = while_pumping(mcp, &mut host, "doc_save", json!({}), 3.0).await;
    assert!(bare.is_error && bare.text.contains("No path given"), "{}", bare.text);
    assert_eq!(std::fs::read(&theirs).unwrap(), bytes);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_refused_private_edit_does_not_keep_the_assistant_from_the_app_that_opens_next() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.tick().await;
    engine.hide();
    let mut mcp = Mcp::start(&engine.mcp_env("auto", true), &std::env::temp_dir());
    let refused = mcp.call("feature_remove", json!({"id": "no-such-feature"}));
    assert!(refused.is_error, "{}", refused.text);

    engine.advertise();
    tokio::time::sleep(fundacad_mcp::server::REPROBE).await;
    let read = mcp.call("doc_get", json!({}));
    assert!(read.text.contains("from-the-app"), "{}", read.text);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_follows_the_app_to_the_engine_it_started_after_a_stall_but_not_to_another_document() {
    let dir = tempfile::Builder::new().prefix("live-restart-").tempdir().unwrap();
    let start = |session: &'static str| async {
        let mut engine = RealEngine::start();
        engine.session = dir.path().join("session.json");
        engine.advertise();
        let mut host = Host::new(engine.socket().await);
        host.session = Some(session.into());
        host.tick().await;
        (engine, host)
    };
    let (first, _host) = start("doc-a").await;
    let mut mcp = Mcp::start(&first.mcp_env("auto", true), dir.path());
    assert!(mcp.call("doc_get", json!({})).text.contains("from-the-app"));

    drop(first);
    let (second, mut host) = start("doc-a").await;
    let wall = json!({"name": "wall", "expr": 3});
    let (mcp, same) = while_pumping(mcp, &mut host, "param_set", wall, 5.0).await;
    assert!(same.text.contains("applied in FundaCAD"), "{}", same.text);
    assert_eq!(host.doc["parameters"]["wall"], json!(3.0));

    drop(second);
    let (_third, mut host) = start("doc-b").await;
    let (_mcp, other) = while_pumping(mcp, &mut host, "param_set", json!({"name": "wall", "expr": 4}), 5.0).await;
    assert!(other.is_error && other.text.contains("another document"), "{}", other.text);
    assert_eq!(host.proposals, Vec::<Value>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_edit_whose_build_took_the_engine_down_reaches_the_app_on_its_next_engine() {
    let dir = tempfile::Builder::new().prefix("live-build-lost-").tempdir().unwrap();
    let start = |env: &'static [(&str, &str)]| {
        let mut engine = RealEngine::start_with(env);
        engine.session = dir.path().join("session.json");
        engine
    };
    // The app outlives its engine, here this process.
    let advertise = |e: &RealEngine| {
        let app = json!({"port": e.port, "token": e.token, "pid": std::process::id()});
        std::fs::write(&e.session, app.to_string()).unwrap();
    };
    let first = start(&[("FUNDACAD_ENGINE_TEST_OPS", "1"), ("FUNDACAD_TEST_HOLD", "rebuild=20000")]);
    advertise(&first);
    let mut host = Host::new(first.socket().await);
    host.session = Some("doc-a".into());
    host.tick().await;

    let mut mcp = Mcp::start(&first.mcp_env("auto", true), dir.path());
    let added = json!({"id": "s1", "type": "sphere", "radius": 4, "name": "from-the-agent"});
    let call = tokio::task::spawn_blocking(move || {
        mcp.call("edit", json!({"ops": [{"op": "add", "feature": added}], "build": true}))
    });
    host.pump(2.0).await;
    first.hide();
    drop(first);
    // Windows alone takes about four seconds to refuse the dials to the old port.
    tokio::time::sleep(std::time::Duration::from_secs(6)).await;
    let second = start(&[]);
    let mut host = Host::new(second.socket().await);
    host.session = Some("doc-a".into());
    host.tick().await;
    advertise(&second);
    host.pump(6.0).await;
    let out = call.await.expect("the tool call thread");

    assert!(out.text.contains("applied in FundaCAD"), "{}", out.text);
    assert_eq!(host.feature_names(), ["from-the-app", "from-the-agent"]);
    assert_eq!(host.proposals.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tie_reaches_the_app_although_another_feature_does_not_build() {
    let line = |id: &str, x1: f64, y1: f64, x2: f64, y2: f64| json!({"type": "line", "id": id, "x1": x1, "y1": y1, "x2": x2, "y2": y2});
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.doc = json!({"version": 9, "parameters": {}, "features": [
        {"id": "b1", "type": "box", "length": 10, "width": 12, "height": 8},
        {"id": "bad", "type": "fillet", "edges": ["no-such-edge"], "radius": 1},
        {"id": "s1", "type": "sketch", "plane": "XY", "entities": [
            line("a", 3.0, 5.0, 13.0, 5.0),
            line("b", 13.0, 5.0, 13.0, 13.0),
            line("c", 13.0, 13.0, 3.0, 13.0),
            line("d", 3.0, 13.0, 3.0, 5.00004)
        ]}
    ]});
    host.tick().await;

    let mcp = Mcp::start(&engine.mcp_env("auto", true), &std::env::temp_dir());
    let tie = json!({"sketch": "s1", "tolerance": 0.1, "build": true});
    let (_mcp, out) = while_pumping(mcp, &mut host, "sketch_tie", tie, 8.0).await;
    assert!(out.is_error && out.text.contains("tied 4 loose ends in s1"), "{}", out.text);
    assert_eq!(host.proposals.len(), 1, "the tie never reached the app: {}", out.text);
    assert_eq!(host.doc["features"][2]["constraints"].as_array().map(Vec::len), Some(4), "{}", host.doc["features"][2]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_edit_lets_the_next_call_through_and_never_reaches_the_app() {
    let engine = RealEngine::start_with(&[("FUNDACAD_ENGINE_TEST_OPS", "1"), ("FUNDACAD_TEST_HOLD", "rebuild=20000")]);
    let mut host = Host::new(engine.socket().await);
    host.tick().await;

    let mut mcp = Mcp::start(&engine.mcp_env("auto", true), &std::env::temp_dir());
    let added = |id: &str| json!({"id": id, "type": "sphere", "radius": 4, "name": id});
    let slow = json!({"ops": [{"op": "add", "feature": added("stopped")}], "build": true});
    let after = json!({"feature": added("kept")});
    let calls = tokio::task::spawn_blocking(move || {
        mcp.ask("edit", slow);
        std::thread::sleep(std::time::Duration::from_secs(2));
        mcp.cancel();
        let asked = std::time::Instant::now();
        let read = mcp.call("doc_get", json!({}));
        let waited = asked.elapsed();
        (mcp.call("feature_add", after), read, waited)
    });
    host.pump(12.0).await;
    let (added, read, waited) = calls.await.expect("the tool call thread");

    assert!(!read.is_error && !read.text.contains("stopped"), "{}", read.text);
    assert!(waited < std::time::Duration::from_secs(5), "the next call waited {waited:?} for the stopped one");
    assert!(!added.is_error, "{}", added.text);
    assert_eq!(host.feature_names(), ["from-the-app", "kept"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_bare_save_cannot_replace_the_opened_files_versions_with_the_windows_history() {
    let engine = RealEngine::start();
    let mut host = Host::new(engine.socket().await);
    host.session = Some("doc-a".into());
    let history = |id: &str| {
        json!({
            "current": "main", "branches": {"main": id}, "objects": {"rest": "{}"},
            "versions": [{"id": id, "branch": "main", "time": 71, "tree": {"features": [], "rest": "rest"}}]
        })
    };
    host.doc["versions"] = history("plate");
    host.tick().await;
    let dir = tempfile::Builder::new().prefix("live-save-versions-").tempdir().unwrap();
    let path = dir.path().join("cap.funda");
    let mut cap = a_document(7, "cap");
    cap["versions"] = history("cap");
    std::fs::write(&path, serde_json::to_vec(&cap).unwrap()).unwrap();
    let mcp = Mcp::start(&engine.mcp_env("auto", true), dir.path());
    let (mcp, opened) = while_pumping(mcp, &mut host, "doc_open", json!({"path": path}), 3.0).await;
    assert!(!opened.is_error, "{}", opened.text);
    assert_eq!(host.doc["versions"], history("cap"));
    let (mcp, saved) = while_pumping(mcp, &mut host, "doc_save", json!({}), 3.0).await;
    assert!(!saved.is_error, "{}", saved.text);
    let bytes = std::fs::read(&path).unwrap();
    let text = fundacad_format::read_document(&path, dir.path()).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap()["versions"], history("cap"));

    // An older window can report its previous file's history even after accepting the open.
    host.doc["versions"] = history("plate");
    host.rev += 1;
    host.tick().await;
    let (_, bare) = while_pumping(mcp, &mut host, "doc_save", json!({}), 3.0).await;
    assert!(bare.is_error, "{}", bare.text);
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}
