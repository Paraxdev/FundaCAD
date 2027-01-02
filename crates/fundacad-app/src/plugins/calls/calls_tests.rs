use std::prelude::v1::test;

use gpui::{TestAppContext, VisualTestContext};
use serde_json::Value;

use super::net::tests::RULE;
use super::*;
use crate::plugins::printing::net::tests::mock;
use crate::plugins::{discover, logic, Host, Root, RECORD_FILE};

const ID: &str = "Test.Calls";

/// The probe running as a package with the grants of the calls, in a folder of its own.
fn calling(name: &str, cx: &mut VisualTestContext) -> PathBuf {
    let root = std::env::temp_dir().join(format!("funda-calls-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    crate::settings::use_config_in(&root.join("config"));
    RULE.set(Some(|ip| ip.is_loopback()));
    let dir = root.join("plugins/calls");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(RECORD_FILE), "{}").unwrap();
    let grants = ["document.read", "files.write", "network.local", "process.spawn", "secrets"];
    let manifest =
        json!({"id": ID, "name": "Caller", "version": "1.0.0", "format": 1, "grants": grants, "logic": "logic.wasm"});
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    std::fs::write(dir.join("logic.wasm"), logic::tests::probe()).unwrap();
    cx.update(|_, cx| {
        let mut found = discover(&[Root { dir: root.join("plugins"), records: false }], &[]);
        assert_eq!(found[0].problem, None);
        running::sync(&mut found, &Default::default(), cx);
        cx.set_global(Host { found, ..Default::default() });
    });
    root
}

fn the(cx: &App) -> Rc<Running> {
    running::running(cx, ID).expect("it runs")
}

fn last(cx: &mut VisualTestContext) -> String {
    cx.run_until_parked();
    cx.update(|_, cx| {
        let r = the(cx);
        let last = r.logic().as_mut().unwrap().render("last").unwrap();
        last
    })
}

/// What the call itself said, before anything it waits for is answered.
fn say(c: &str, cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| {
        let r = the(cx);
        running::send(&r, Event::Command(c.into()), cx);
        let last = r.logic().as_mut().unwrap().render("last").unwrap();
        last
    })
}

fn question(cx: &mut VisualTestContext) -> Option<String> {
    cx.run_until_parked();
    cx.update(|_, cx| overlay::asking(cx).map(|(q, _)| q.to_string()))
}

fn press(keys: &[&str], cx: &mut VisualTestContext) {
    cx.update(|window, cx| keys.iter().for_each(|k| overlay::press(window, cx, k)));
    cx.run_until_parked();
}

const ALLOW: &[&str] = &["left", "enter"];

fn record(cx: &mut VisualTestContext) -> Vec<(String, bool, u32)> {
    cx.update(|_, cx| {
        let r = the(cx);
        let l = lock(r.ledger());
        l.record().iter().map(|d| (d.what.clone(), d.ok, d.times)).collect()
    })
}

#[test]
fn a_request_waits_for_the_persons_word_which_then_holds_for_that_host() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = overlay::test_window(&mut app);
    let root = calling("ask", cx);
    let (port, seen) = mock(vec![(200, "text/plain", "one"), (200, "text/plain", "two"), (500, "text/plain", "")]);
    let http = format!("http:http://127.0.0.1:{port}/a");
    assert_eq!(say(&http, cx), "ok:1");
    assert_eq!(say(&http, cx), "ok:2");
    let asked = question(cx).expect("it asks");
    assert!(asked.contains("Caller") && asked.contains(&format!("127.0.0.1:{port}")), "{asked}");
    assert!(seen.try_recv().is_err(), "nothing is sent before the answer");
    press(ALLOW, cx);
    assert_eq!(question(cx), None, "one question answers both");
    assert!(last(cx).contains(" true {"), "{}", last(cx));
    let mut got = [say("bytes:1", cx), say("bytes:2", cx)];
    got.sort();
    assert_eq!(got, ["bytes:one", "bytes:two"], "the two run at once, in either order");
    assert_eq!(say("bytes:1", cx), "bytes none");
    say(&http, cx);
    assert_eq!(question(cx), None);
    let said: Value = serde_json::from_str(last(cx).strip_prefix("reply 3 true ").unwrap()).unwrap();
    assert_eq!((&said["status"], &said["size"]), (&json!(500), &json!(0)));
    assert_eq!(
        record(cx),
        [("allow".into(), true, 1), ("request".into(), true, 2), ("request".into(), false, 1)],
        "what it did is kept"
    );
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_refusal_leaves_the_plugin_running_and_stands_until_it_is_changed() {
    for (keys, kept) in [(&["enter"][..], true), (&["escape"], false)] {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = overlay::test_window(&mut app);
        let root = calling("refuse", cx);
        let (port, seen) = mock(vec![(200, "text/plain", "one")]);
        let http = format!("http:http://127.0.0.1:{port}/a");
        say(&http, cx);
        assert!(question(cx).is_some());
        press(keys, cx);
        assert_eq!(last(cx), "reply 1 false refused");
        say(&http, cx);
        assert_eq!(question(cx), None, "it is not asked twice");
        assert!(last(cx).contains("refused"));
        assert!(seen.try_recv().is_err());
        cx.update(|_, cx| {
            let r = the(cx);
            let items = lock(r.ledger()).items(LOCAL);
            assert_eq!(items.len(), kept as usize);
            lock(r.ledger()).set(LOCAL, &format!("127.0.0.1:{port}"), true);
        });
        say(&http, cx);
        assert!(last(cx).contains(" true "), "{}", last(cx));
        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn a_cancelled_call_answers_once_and_never_runs() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = overlay::test_window(&mut app);
    let root = calling("cancel", cx);
    let (port, seen) = mock(vec![(200, "text/plain", "one")]);
    say(&format!("http:http://127.0.0.1:{port}/a"), cx);
    assert!(question(cx).is_some());
    say("cancel:1", cx);
    assert_eq!(last(cx), "reply 1 false cancelled");
    press(ALLOW, cx);
    assert_eq!(last(cx), "reply 1 false cancelled");
    assert!(seen.try_recv().is_err());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_plugin_runs_only_so_many_calls_at_a_time() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = overlay::test_window(&mut app);
    let root = calling("many", cx);
    for i in 1..=MAX_JOBS + 1 {
        say(&format!("http:http://127.0.0.1:{i}/"), cx);
    }
    assert!(last(cx).starts_with(&format!("reply {} false at most", MAX_JOBS + 1)), "{}", last(cx));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn a_key_goes_to_its_own_address_and_never_to_the_plugin() {
    crate::plugins::onshape::keystore::tests::in_memory();
    let mut app = TestAppContext::single();
    let (cx, _overlay) = overlay::test_window(&mut app);
    let root = calling("key", cx);
    let (port, seen) = mock(vec![(200, "text/plain", "one")]);
    let (other, others) = mock(vec![(200, "text/plain", "two")]);
    let origin = format!("http://127.0.0.1:{port}");
    assert!(say(&format!("http-key:{origin}/"), cx).starts_with("failed:no key"));
    say(&format!("key:{origin}"), cx);
    assert!(question(cx).unwrap().contains(&origin));
    press(&["enter"], cx);
    assert!(question(cx).is_some(), "an empty key is not kept");
    cx.update(|window, cx| overlay::fill(window, cx, " s3cret "));
    press(&["enter"], cx);
    assert_eq!(last(cx), "reply 1 true kept");
    assert_eq!(say("key-has", cx), "true");

    let r = cx.update(|_, cx| the(cx));
    for p in [port, other] {
        lock(r.ledger()).set(LOCAL, &format!("127.0.0.1:{p}"), true);
    }
    say(&format!("http-key:http://127.0.0.1:{other}/"), cx);
    assert!(last(cx).contains("false no key token is kept for"), "{}", last(cx));
    assert!(others.try_recv().is_err());
    say(&format!("http-key:{origin}/"), cx);
    assert!(last(cx).contains(" true "), "{}", last(cx));
    assert_eq!(seen.recv().unwrap().header("authorization").as_deref(), Some("Bearer s3cret"));
    let told = std::fs::read_to_string(lock(r.ledger()).dir().unwrap().join("access.json")).unwrap();
    assert!(told.contains(&origin) && !told.contains("s3cret"));

    cx.update(|_, cx| show::forget_key(ID.into(), "token".into(), cx));
    cx.run_until_parked();
    assert_eq!(say("key-has", cx), "false");
    assert_eq!(keystore::read(ID, "token"), Ok(None));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn what_a_plugin_had_under_way_ends_when_it_is_stopped_for_a_trap() {
    for render in [false, true] {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = overlay::test_window(&mut app);
        let root = calling("trap", cx);
        let r = cx.update(|_, cx| the(cx));
        let silent = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = silent.local_addr().unwrap().port();
        lock(r.ledger()).set(LOCAL, &format!("127.0.0.1:{port}"), true);
        assert_eq!(say(&format!("http:http://127.0.0.1:{port}/"), cx), "ok:1");
        let stop = r.calls.jobs.borrow()[0].stop.clone();
        if render {
            assert!(r.tree("spin").is_none());
        } else {
            cx.update(|_, cx| running::send(&r, Event::Command("spin".into()), cx));
        }
        assert!(r.stopped());
        assert!(r.calls.jobs.borrow().is_empty(), "nothing is left that could be cancelled only in name");
        assert!(stop.load(Ordering::Relaxed));
        let _ = std::fs::remove_dir_all(root);
    }
}

#[test]
fn a_program_the_person_picked_is_started_with_the_exported_file() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = overlay::test_window(&mut app);
    let root = calling("program", cx);
    let exe = programs::tests::stand_in(&root.join("tools"), "slicer");
    let r = cx.update(|_, cx| the(cx));
    let pick = |request: u64, cx: &mut VisualTestContext| {
        cx.update(|_, cx| picked(&Rc::downgrade(&r), request, &exe, cx));
        question(cx).expect("it asks")
    };
    let asked = pick(1, cx);
    assert!(asked.contains(&*exe.to_string_lossy()), "{asked}");
    press(&["enter"], cx);
    assert_eq!(last(cx), "reply 1 false refused");
    let id = programs::id_of(&exe);
    assert!(say(&format!("start:{id}"), cx).starts_with("failed:"), "a refused program is not even named");

    pick(2, cx);
    press(ALLOW, cx);
    let entry = json!({"id": id, "label": "slicer", "kind": "program", "allowed": true});
    assert_eq!(last(cx), format!("reply 2 true {entry}"));
    assert!(!exe.with_extension("args").exists());

    let file = root.join("Plate 1.3mf");
    std::fs::write(&file, "x").unwrap();
    say(&format!("start:{id}|@Plate 1.3mf"), cx);
    assert!(last(cx).contains("no exported file"));
    r.calls.exports.borrow_mut().insert("Plate 1.3mf".into(), file.clone());
    say(&format!("start:{id}|--open|@Plate 1.3mf"), cx);
    assert!(last(cx).contains(r#"true {"started":true,"focused":false}"#), "{}", last(cx));
    assert_eq!(programs::tests::started_with(&exe), ["--open".to_owned(), file.to_string_lossy().into_owned()]);
    assert_eq!(record(cx).last().unwrap().0, "start");
    let _ = std::fs::remove_dir_all(root);
}

#[gpui::test]
fn an_incomplete_export_waits_before_replacing_the_slicers_file(app: &mut TestAppContext) {
    use crate::shell::test_app::{open, wait};
    let Some((_, vp, cx)) = open(app, None) else { return };
    let root = calling("partial", cx);
    let r = cx.update(|_, cx| {
        vp.update(cx, |v, cx| {
            v.edit(
                |d| {
                    d.insert(
                        "features".into(),
                        json!([
                            {"id":"f1","type":"box","length":31,"width":17,"height":9},
                            {"id":"f2","type":"extrude","sketch":"f7","distance":3,"operation":"new"}
                        ]),
                    );
                    Ok(())
                },
                cx,
            )
        })
        .unwrap();
        the(cx)
    });
    wait("the surviving box", cx, |cx| !vp.read(cx).building() && vp.read(cx).body_count() == 1);
    for send in [false, true] {
        say(r#"export:{"format":"3mf","name":"Lid"}"#, cx);
        wait("a question or an answer", cx, |cx| overlay::asking(cx).is_some() || r.calls.busy() == 0);
        assert!(question(cx).is_some(), "{}", last(cx));
        assert!(r.calls.exports.borrow().is_empty());
        press(if send { &["right", "enter"] } else { &["escape"] }, cx);
        wait("the export reply", cx, |_| r.calls.busy() == 0);
        assert_eq!(r.calls.exports.borrow().get("Lid.3mf").is_some_and(|p| p.is_file()), send, "{}", last(cx));
    }
    let _ = std::fs::remove_dir_all(root);
}
