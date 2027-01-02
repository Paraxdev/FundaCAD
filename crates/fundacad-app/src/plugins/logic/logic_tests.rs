use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use super::{
    asset_name_ok, check, command_id_ok, Broker, Event, Logic, NoDocument, Reply, Setup, UiEvent, EVENT_BUDGET,
    MAX_COMMANDS, MAX_INSERTS, MAX_NOTE_ARGS, MAX_OUT, MAX_OVERRUNS, MAX_TEXT, MAX_TIMERS,
};

/// Builds plugin-fixtures/logic-probe for wasm32-wasip2 once per test run.
pub(crate) fn probe() -> &'static [u8] {
    static WASM: OnceLock<Vec<u8>> = OnceLock::new();
    WASM.get_or_init(|| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("plugin-fixtures").join("logic-probe");
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.join("target"))
            .join("logic-probe");
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let status = std::process::Command::new(cargo)
            .args(["build", "--locked", "--release", "--target", "wasm32-wasip2", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", &target)
            .status()
            .expect("cargo runs");
        assert!(status.success(), "the logic probe builds (needs rustup target add wasm32-wasip2)");
        std::fs::read(target.join("wasm32-wasip2").join("release").join("logic_probe.wasm")).unwrap()
    })
}

struct Doc;

impl Broker for Doc {
    fn doc_read(&mut self) -> Result<String, String> {
        Ok(r#"{"features":[]}"#.into())
    }
    fn param_get(&mut self, name: &str) -> Result<String, String> {
        Ok(format!("{name}=10"))
    }
    fn selection_get(&mut self) -> Result<String, String> {
        Ok("[\"f1\"]".into())
    }
    fn doc_data(&mut self, id: &str) -> Result<Option<String>, String> {
        Ok((id == "Test.Probe").then(|| r#"{"mine":1}"#.into()))
    }
}

fn temp(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fc2-logic-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn setup(grants: &[&str]) -> Setup {
    Setup {
        id: "Test.Probe".into(),
        grants: grants.iter().map(|g| g.to_string()).collect::<BTreeSet<_>>(),
        assets: None,
        settings: None,
        broker: Box::new(Doc),
        generators: ["probe-gen".to_string()].into(),
        hosts: Vec::new(),
        ledger: Default::default(),
    }
}

fn started(s: Setup) -> Logic {
    let mut l = Logic::load(probe(), s).expect("the probe loads");
    l.activate("en").expect("the probe activates");
    l
}

fn cmd(l: &mut Logic, c: &str) -> String {
    l.on_event(&Event::Command(c.into())).unwrap();
    l.render("last").unwrap()
}

#[test]
fn activate_registers_its_commands_and_keeps_state() {
    let mut l = started(setup(&[]));
    assert_eq!(l.render("last").unwrap(), "activated en");
    assert_eq!(l.take_outbox().commands, vec![("probe.count".to_string(), "probe.count".to_string())]);
    l.on_event(&Event::Command("count".into())).unwrap();
    l.on_event(&Event::Command("count".into())).unwrap();
    assert_eq!(l.render("count").unwrap(), "2");
    assert!(l.take_outbox().invalidated.contains("panel"));
}

#[test]
fn an_activate_error_is_returned_and_the_instance_lives() {
    let mut l = Logic::load(probe(), setup(&[])).unwrap();
    assert_eq!(l.activate("fail"), Err("probe refuses".into()));
    assert!(l.dead().is_none());
    assert!(l.activate("de").is_ok());
}

#[test]
fn ui_events_reach_the_plugin() {
    let mut l = started(setup(&[]));
    let e = UiEvent { surface: "panel".into(), node: "inc".into(), action: "press".into(), value: "null".into() };
    l.on_event(&Event::Ui(e)).unwrap();
    assert_eq!(l.render("last").unwrap(), "ui panel inc press null");
    l.on_event(&Event::LocaleChanged("fr".into())).unwrap();
    assert_eq!(l.render("last").unwrap(), "locale fr");
}

#[test]
fn document_reads_need_document_read() {
    let mut l = started(setup(&[]));
    assert_eq!(cmd(&mut l, "doc"), "refused:document.read");
    assert_eq!(cmd(&mut l, "param:width"), "refused:document.read");
    assert_eq!(cmd(&mut l, "selection"), "refused:document.read");
    let mut l = started(setup(&["document.read"]));
    assert_eq!(cmd(&mut l, "doc"), r#"ok:{"features":[]}"#);
    assert_eq!(cmd(&mut l, "param:width"), "ok:width=10");
    assert_eq!(cmd(&mut l, "selection"), "ok:[\"f1\"]");
}

#[test]
fn a_broker_failure_is_a_failure_not_a_refusal() {
    let mut s = setup(&["document.read"]);
    s.broker = Box::new(NoDocument);
    let mut l = started(s);
    assert_eq!(cmd(&mut l, "doc"), "failed:no document is open");
}

#[test]
fn parameter_writes_need_document_write() {
    let mut l = started(setup(&["document.read"]));
    assert_eq!(cmd(&mut l, "param-set"), "refused:document.write");
    assert!(l.take_outbox().param_sets.is_empty());
    let mut l = started(setup(&["document.write"]));
    assert_eq!(cmd(&mut l, "param-set"), "ok:");
    assert_eq!(l.take_outbox().param_sets, vec![("width".to_string(), "5".to_string())]);
}

#[test]
fn a_call_that_never_returns_is_stopped_and_the_plugin_unloaded() {
    let mut l = started(setup(&[]));
    let t = Instant::now();
    let err = l.on_event(&Event::Command("spin".into())).unwrap_err();
    assert!(t.elapsed() < Duration::from_secs(5), "stopped in time, took {:?}", t.elapsed());
    assert!(err.contains("was stopped"), "{err}");
    assert!(l.dead().is_some());
    assert_eq!(l.render("last").unwrap_err(), err);
}

#[test]
fn an_overrun_warns_and_repeated_overruns_unload() {
    let mut l = started(setup(&[]));
    l.pretend(EVENT_BUDGET + Duration::from_millis(1));
    l.on_event(&Event::Command("count".into())).unwrap();
    assert_eq!(l.overruns(), 1);
    assert!(l.dead().is_none());
    l.pretend(EVENT_BUDGET);
    l.on_event(&Event::Command("count".into())).unwrap();
    assert_eq!(l.overruns(), 0, "a call within budget resets the count");
    l.pretend(EVENT_BUDGET * 2);
    for _ in 0..MAX_OVERRUNS {
        l.on_event(&Event::Command("count".into())).unwrap();
    }
    assert!(l.dead().unwrap().contains("time budget"));
}

#[test]
fn timers_that_keep_the_window_busy_unload_and_a_person_at_work_does_not() {
    let long = EVENT_BUDGET * 8;
    let rounds = |event: Event, calls: &[Duration]| {
        let mut l = started(setup(&[]));
        for ran in std::iter::repeat_n(calls, 10).flatten() {
            l.pretend(*ran);
            let _ = l.on_event(&event);
        }
        l.dead().map(str::to_owned)
    };
    let why = rounds(Event::Timer(1), &[long, long, Duration::from_millis(1)]).expect("it is unloaded");
    assert!(why.contains("time budget"), "{why}");
    assert!(rounds(Event::Timer(1), &[EVENT_BUDGET; 6]).is_some(), "each one within its budget");
    assert_eq!(rounds(Event::Timer(1), &[EVENT_BUDGET / 2; 9]), None, "less than half the time");
    assert_eq!(rounds(Event::Command("count".into()), &[EVENT_BUDGET; 9]), None);
}

#[test]
fn memory_past_the_cap_stops_the_plugin() {
    let mut l = started(setup(&[]));
    assert!(l.on_event(&Event::Command("grow".into())).is_err());
    assert!(l.dead().is_some());
}

#[test]
fn wasi_gives_no_files_and_no_environment() {
    std::env::set_var("FC2_LOGIC_PROBE_SECRET", "1");
    let mut l = started(setup(&["files.read"]));
    let here = std::env::current_exe().unwrap();
    assert_eq!(cmd(&mut l, &format!("file:{}", here.display())), "file err");
    assert_eq!(cmd(&mut l, "file:Cargo.toml"), "file err");
    assert_eq!(cmd(&mut l, "env"), "env 0");
}

#[test]
fn assets_are_read_by_plain_name_inside_the_package_only() {
    let root = temp("assets");
    std::fs::create_dir_all(root.join("assets/sub")).unwrap();
    std::fs::write(root.join("assets/sub/table.json"), b"[1,2]").unwrap();
    std::fs::write(root.join("secret.txt"), b"no").unwrap();
    let mut s = setup(&[]);
    s.assets = Some(root.join("assets"));
    let mut l = started(s);
    assert_eq!(cmd(&mut l, "asset:sub/table.json"), "ok:5");
    assert!(cmd(&mut l, "asset:../secret.txt").starts_with("failed:"));
    assert!(cmd(&mut l, "asset:sub").starts_with("failed:"), "a folder is not an asset");
    assert!(cmd(&mut l, "asset:missing.json").starts_with("failed:"));
    let mut l = started(setup(&[]));
    assert!(cmd(&mut l, "asset:sub/table.json").starts_with("failed:"), "no assets folder");
}

#[test]
fn asset_names_refuse_escapes() {
    for ok in ["a.json", "sub/b-1_c.png", "x"] {
        assert!(asset_name_ok(ok), "{ok}");
    }
    for bad in [
        "",
        "../a",
        "a/../b",
        "/abs",
        "C:/x",
        "a\\b",
        ".hidden",
        "a//b",
        "a/",
        "sp ace",
        "nul",
        "CON.txt",
        "sub/com1.png",
        "lpt9",
    ] {
        assert!(!asset_name_ok(bad), "{bad}");
    }
}

#[test]
fn settings_are_json_capped_and_kept_in_plugin_data() {
    let root = temp("settings");
    let file = root.join("plugin-data/Test.Probe/settings.json");
    let mut s = setup(&[]);
    s.settings = Some(file.clone());
    let mut l = started(s);
    assert_eq!(cmd(&mut l, "get:size"), "none");
    assert_eq!(cmd(&mut l, "set:size=12"), "ok:");
    assert_eq!(cmd(&mut l, "get:size"), "12");
    assert!(cmd(&mut l, "set:size=not json").starts_with("failed:"));
    assert!(cmd(&mut l, "big").starts_with("failed:"));
    assert!(std::fs::read_to_string(&file).unwrap().contains("\"size\""));
    let mut s = setup(&[]);
    s.settings = Some(file);
    let mut again = started(s);
    assert_eq!(cmd(&mut again, "get:size"), "12", "read back on the next load");
    assert!(cmd(&mut again, "many").starts_with("failed at 255"), "{}", cmd(&mut again, "get:k0"));
}

#[test]
fn command_ids_are_checked() {
    let mut l = started(setup(&[]));
    assert_eq!(cmd(&mut l, "register:probe.other"), "ok:");
    assert!(cmd(&mut l, "register:Bad Id").starts_with("failed:"));
    assert!(command_id_ok("a.b-c2"));
    for bad in ["", "A", "a b", "a/b", &"a".repeat(65)] {
        assert!(!command_id_ok(bad), "{bad}");
    }
}

#[test]
fn timers_are_clamped_to_a_frame() {
    let mut l = started(setup(&[]));
    assert_eq!(cmd(&mut l, "timer:1"), "1");
    assert_eq!(cmd(&mut l, "timer:500"), "2");
    assert_eq!(l.take_outbox().timers, vec![(1, 16), (2, 500)]);
    l.on_event(&Event::Timer(1)).unwrap();
    assert_eq!(l.render("last").unwrap(), "timer 1");
}

#[test]
fn check_accepts_the_probe_and_refuses_what_does_not_compile() {
    assert!(check(probe()).is_ok());
    assert!(check(b"not wasm").is_err());
    assert!(check(b"\0asm\x01\0\0\0").is_err(), "a core module is not a component");
}

#[test]
fn deactivate_runs_and_the_instance_stays_usable() {
    let mut l = started(setup(&[]));
    l.deactivate();
    assert_eq!(l.render("last").unwrap(), "deactivated");
}

#[test]
fn a_plugin_may_not_wait_in_a_host_call() {
    let mut l = started(setup(&[]));
    assert_eq!(cmd(&mut l, "now"), "now 0", "reading the clock is fine");
    let t = Instant::now();
    assert!(l.on_event(&Event::Command("sleep".into())).is_err());
    assert!(t.elapsed() < Duration::from_secs(5), "the sleep did not block the caller");
    assert!(l.dead().is_some());
}

#[test]
fn timers_and_commands_are_capped_over_the_plugin_life() {
    let mut l = started(setup(&[]));
    for i in 1..=MAX_TIMERS {
        assert_eq!(cmd(&mut l, "timer:100"), i.to_string());
    }
    assert_eq!(cmd(&mut l, "timer:100"), "0", "a timer past the cap in a later call");
    for i in 1..MAX_COMMANDS {
        assert_eq!(cmd(&mut l, &format!("register:c{i}")), "ok:");
    }
    assert!(cmd(&mut l, "register:one-more").starts_with("failed:"));
    assert_eq!(cmd(&mut l, "register:c1"), "ok:", "registering again is not counted");
}

#[test]
fn the_outbox_is_capped_and_a_render_leaves_nothing_in_it() {
    let mut l = started(setup(&["document.write"]));
    l.take_outbox();
    assert_eq!(cmd(&mut l, "notify:hi"), "notified");
    assert_eq!(l.render("noisy").unwrap(), "noisy");
    let out = l.take_outbox();
    let keys: Vec<&str> = out.notes.iter().map(|n| n.key.as_str()).collect();
    assert_eq!(keys, ["hi"], "the render's note is dropped, the event's kept");
    assert!(out.invalidated.is_empty());
    assert_eq!(cmd(&mut l, "flood"), "flooded");
    let out = l.take_outbox();
    assert_eq!(out.notes.len(), MAX_OUT);
    assert_eq!(out.logs.len(), MAX_OUT);
    assert!(out.notes.iter().map(|n| &n.key).chain(&out.logs).all(|s| s.len() <= MAX_TEXT));
    assert_eq!(cmd(&mut l, "notify-with:insert.done"), "notified");
    let note = &l.take_outbox().notes[0];
    assert!(note.error && note.key == "insert.done");
    assert_eq!(note.args.len(), MAX_NOTE_ARGS, "the arguments past the cap are dropped");
    assert!(note.args.iter().all(|(k, v)| k.starts_with('a') && v.len() <= MAX_TEXT));
    assert!(out.invalidated.is_empty(), "surface names that long are dropped");
    assert!(out.tools.is_empty(), "tool names that long are refused");
}

#[test]
fn settings_are_saved_whole_throttled_capped_and_a_bad_file_kept() {
    let root = temp("settings-save");
    let file = root.join("settings.json");
    std::fs::write(&file, "{ not json").unwrap();
    let mut s = setup(&[]);
    s.settings = Some(file.clone());
    let mut l = started(s);
    assert_eq!(cmd(&mut l, "get:a"), "none");
    assert_eq!(std::fs::read_to_string(root.join("settings.json.bad")).unwrap(), "{ not json");
    assert_eq!(cmd(&mut l, "set:a=1"), "ok:");
    assert!(std::fs::read_to_string(&file).unwrap().contains("\"a\""), "the first change is saved at once");
    assert_eq!(cmd(&mut l, "set:b=2"), "ok:");
    assert!(!std::fs::read_to_string(&file).unwrap().contains("\"b\""), "the next waits");
    assert!(cmd(&mut l, "fill").starts_with("failed at"), "1 MB in all");
    drop(l);
    let saved = std::fs::read_to_string(&file).unwrap();
    assert!(saved.contains("\"b\""), "saved when the plugin stops");
    assert!(serde_json::from_str::<serde_json::Value>(&saved).is_ok());
    assert!(!root.join("settings.json.tmp").exists());
}

#[test]
fn a_key_is_forgotten_only_by_a_call_that_returns() {
    crate::plugins::onshape::keystore::tests::in_memory();
    for (forget, kept) in [("key-forget", false), ("then-spin:key-forget", true)] {
        let s = setup(&["secrets"]);
        let ledger = s.ledger.clone();
        let key = super::ledger::Key { label: "Test".into(), origin: "https://example.com".into() };
        super::lock(&ledger).keep_key("token", Some(key));
        let mut l = started(s);
        l.render("noisy").unwrap();
        assert_eq!(cmd(&mut l, "key-has"), "true");
        let _ = l.on_event(&Event::Command(forget.into()));
        assert_eq!(super::lock(&ledger).key("token").is_some(), kept, "{forget}");
    }
}

#[test]
fn a_call_that_is_stopped_leaves_the_settings_as_they_were() {
    let root = temp("settings-trap");
    let file = root.join("settings.json");
    let mut s = setup(&[]);
    s.settings = Some(file.clone());
    let mut l = started(s);
    assert_eq!(cmd(&mut l, "set:a=1"), "ok:");
    assert_eq!(cmd(&mut l, "set:b=2"), "ok:");
    l.render("noisy").unwrap();
    assert_eq!(cmd(&mut l, "get:a"), "1");
    assert!(l.on_event(&Event::Command("then-spin:set:a=3".into())).is_err());
    drop(l);
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(saved, serde_json::json!({"a": "1", "b": "2"}));
}

#[test]
fn a_panel_opens_by_a_plain_surface_name_and_closes_only_itself() {
    let mut l = started(setup(&[]));
    l.take_outbox();
    assert_eq!(cmd(&mut l, "panel:library"), "ok:");
    assert_eq!(l.take_outbox().panel, Some(("library".into(), true)));
    for bad in ["settings", "", "Lib", "a/b", &"x".repeat(65)] {
        assert!(cmd(&mut l, &format!("panel:{bad}")).starts_with("failed:"), "{bad}");
    }
    assert_eq!(l.take_outbox().panel, None, "a refused surface opens nothing");
    assert_eq!(cmd(&mut l, "panel-close:library"), "closed");
    assert_eq!(l.take_outbox().panel, Some(("library".into(), false)));
    cmd(&mut l, "panel:library");
    cmd(&mut l, "panel-close:other");
    assert_eq!(l.take_outbox().panel, Some(("library".into(), true)), "closing another surface keeps this one open");
}

#[test]
fn shape_inserts_need_document_write_and_a_declared_generator() {
    let mut l = started(setup(&["document.read"]));
    assert_eq!(cmd(&mut l, "insert:ok"), "refused:document.write");
    assert!(l.take_outbox().inserts.is_empty());
    let mut l = started(setup(&["document.write"]));
    assert_eq!(cmd(&mut l, "insert:ok"), "ok:1");
    assert_eq!(cmd(&mut l, "insert:placed"), "ok:2");
    let out = l.take_outbox().inserts;
    assert_eq!(out.len(), 2);
    assert_eq!(
        (out[0].request, out[0].generator.as_str(), &out[0].params),
        (1, "probe-gen", &serde_json::json!({"size": 5}))
    );
    assert_eq!(out[0].placement, None);
    assert_eq!(out[1].placement, Some(serde_json::json!({"origin": [1, 2, 3], "zAxis": [0, 0, 1]})));
    assert_eq!(out[1].label, "probe.shape");
    let said = cmd(&mut l, "insert:undeclared");
    assert!(said.starts_with("failed:") && said.contains("shapeGenerators"), "{said}");
}

#[test]
fn shape_insert_params_placement_label_and_count_are_capped() {
    let mut l = started(setup(&["document.write"]));
    for (case, says) in [
        ("big", "longer than 64 KB"),
        ("array", "not a JSON object"),
        ("bad-json", "params:"),
        ("bad-place", "placement"),
        ("label", "label is longer"),
    ] {
        let said = cmd(&mut l, &format!("insert:{case}"));
        assert!(said.starts_with("failed:") && said.contains(says), "{case}: {said}");
    }
    assert!(l.take_outbox().inserts.is_empty());
    assert_eq!(
        cmd(&mut l, "insert:many"),
        format!("failed at {MAX_INSERTS}: a call inserts at most {MAX_INSERTS} shapes")
    );
    assert_eq!(l.take_outbox().inserts.len(), MAX_INSERTS);
    assert_eq!(
        cmd(&mut l, "insert:ok"),
        format!("ok:{}", MAX_INSERTS + 1),
        "the cap is per call, request ids keep counting"
    );
}

#[test]
fn a_reply_reaches_the_plugin_with_its_request() {
    let mut l = started(setup(&[]));
    l.on_event(&Event::Reply(Reply { request: 3, ok: true, body: "f7".into() })).unwrap();
    assert_eq!(l.render("last").unwrap(), "reply 3 true f7");
}

#[test]
fn a_body_menu_row_needs_document_read_a_plain_id_and_is_capped() {
    let mut l = started(setup(&[]));
    assert_eq!(cmd(&mut l, "menu:specs"), "refused:document.read");
    assert!(l.take_outbox().menus.is_empty());
    let mut l = started(setup(&["document.read"]));
    assert_eq!(cmd(&mut l, "menu:specs"), "ok:");
    assert_eq!(l.take_outbox().menus, [("specs".to_owned(), "probe.menu".to_owned())]);
    let said = cmd(&mut l, "menu:Not Plain");
    assert!(said.starts_with("failed:") && said.contains("menu id"), "{said}");
    assert_eq!(
        cmd(&mut l, "menu:many"),
        format!("failed at {}: a call registers at most {} menu rows", super::MAX_MENUS, super::MAX_MENUS)
    );
    assert_eq!(l.take_outbox().menus.len(), super::MAX_MENUS);
}

#[test]
fn moving_and_replacing_a_shape_need_document_write() {
    let mut l = started(setup(&["document.read"]));
    assert_eq!(cmd(&mut l, "mover"), "refused:document.write");
    assert_eq!(cmd(&mut l, "replace:ok"), "refused:document.write");
    let out = l.take_outbox();
    assert!(!out.mover && out.inserts.is_empty());
    let mut l = started(setup(&["document.write"]));
    assert_eq!(cmd(&mut l, "mover"), "ok:");
    assert!(l.take_outbox().mover);
    assert_eq!(cmd(&mut l, "replace:ok"), "ok:1");
    let said = cmd(&mut l, "replace:bad");
    assert!(said.starts_with("failed:") && said.contains("feature id"), "{said}");
    let out = l.take_outbox().inserts;
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].replaces.as_deref(), Some("f3"));
    assert_eq!(out[0].placement, Some(serde_json::json!({"origin": [1, 2, 3], "zAxis": [0, 0, 1]})));
    assert_eq!((out[0].params.clone(), out[0].label.as_str()), (serde_json::json!({"size": 6}), "probe.move"));
}

#[test]
fn handing_the_view_needs_document_read_and_editing_the_tool_needs_document_write() {
    let mut l = started(setup(&[]));
    assert_eq!(cmd(&mut l, "view:organic"), "refused:document.read");
    assert_eq!(cmd(&mut l, "tool-edit:{}"), "refused:document.write");
    let out = l.take_outbox();
    assert!(out.views.is_empty() && out.tool_edit.is_none());
    let mut l = started(setup(&["document.read", "document.write"]));
    assert_eq!(cmd(&mut l, "view:organic"), "ok:");
    assert_eq!(cmd(&mut l, "view:hovers"), "ok:");
    assert!(cmd(&mut l, "view:no.dots").starts_with("failed:"));
    assert_eq!(l.take_outbox().views, [("organic".to_owned(), false), ("hovers".to_owned(), true)]);
    assert_eq!(cmd(&mut l, r#"tool-edit:{"blend":2}"#), "ok:");
    assert_eq!(l.take_outbox().tool_edit, serde_json::json!({"blend": 2}).as_object().cloned());
    assert!(cmd(&mut l, "tool-edit:[1]").starts_with("failed:"));
}

#[test]
fn an_overlay_is_checked_before_the_host_keeps_it() {
    let mut l = started(setup(&[]));
    assert_eq!(cmd(&mut l, r#"overlay:{"points":[{"at":[1,2,3]}]}"#), "ok:");
    assert_eq!(l.take_outbox().overlay.map(|o| o.points.len()), Some(1));
    assert!(cmd(&mut l, r#"overlay:{"points":[{"at":[1,2]}]}"#).starts_with("failed:"));
    assert_eq!(l.take_outbox().overlay, None);
}

#[test]
fn a_view_event_runs_under_the_view_budget_and_may_claim_the_press() {
    let mut l = started(setup(&["document.read"]));
    let ui = |action: &str| {
        Event::Ui(UiEvent { surface: "view".into(), node: String::new(), action: action.into(), value: "{}".into() })
    };
    l.on_view(&ui("down")).unwrap();
    assert!(l.take_outbox().claim);
    l.on_view(&ui("hover")).unwrap();
    assert!(!l.take_outbox().claim);
    assert_eq!(l.render("last").unwrap(), "ui view  hover {}");
    assert!(super::VIEW_BUDGET < super::EVENT_BUDGET);
}

struct Tooling(std::sync::Arc<std::sync::Mutex<Option<String>>>);

impl Broker for Tooling {
    fn doc_read(&mut self) -> Result<String, String> {
        Ok(r#"{"features":[]}"#.into())
    }
    fn param_get(&mut self, _: &str) -> Result<String, String> {
        Err("none".into())
    }
    fn selection_get(&mut self) -> Result<String, String> {
        Ok("[]".into())
    }
    fn tool(&mut self) -> Option<Option<String>> {
        Some(self.0.lock().unwrap().clone())
    }
}

#[test]
fn a_tool_edit_or_popup_outside_a_view_event_needs_one_of_the_plugins_tools_running() {
    let tool = std::sync::Arc::new(std::sync::Mutex::new(None));
    let mut s = setup(&["document.read", "document.write"]);
    s.broker = Box::new(Tooling(tool.clone()));
    let mut l = started(s);
    assert_eq!(cmd(&mut l, "view:organic"), "ok:");
    assert!(cmd(&mut l, "tool-edit:{}").starts_with("failed:"));
    *tool.lock().unwrap() = Some("fillet".into());
    assert!(cmd(&mut l, "tool-edit:{}").starts_with("failed:"));
    *tool.lock().unwrap() = Some("organic".into());
    assert_eq!(cmd(&mut l, "tool-edit:{}"), "ok:");
}

#[test]
fn an_outline_needs_both_grants_and_asks_only_for_what_the_engine_draws() {
    for grants in [&["document.read"][..], &["geometry.build"]] {
        assert!(cmd(&mut started(setup(grants)), "outline:{}").starts_with("refused:"));
    }
    let mut l = started(setup(&["document.read", "geometry.build"]));
    assert!(cmd(&mut l, "outline:[]").starts_with("failed:"));
    assert_eq!(cmd(&mut l, r#"outline:{"views":[],"hidden":false,"document":{},"tolerance":1}"#), "ok:1");
    let out = l.take_outbox().outlines;
    assert_eq!(out.len(), 1);
    assert_eq!((out[0].0, serde_json::json!(out[0].1)), (1, serde_json::json!({"views": [], "hidden": false})));
}

#[test]
fn what_a_document_keeps_is_read_and_written_behind_the_grants() {
    let mut l = started(setup(&["document.read"]));
    assert_eq!(cmd(&mut l, "keeps"), r#"ok:{"mine":1}"#);
    assert_eq!(cmd(&mut l, "keep:{}"), "refused:document.write");
    let mut l = started(setup(&["document.write"]));
    assert_eq!(cmd(&mut l, "keeps"), "refused:document.read");
    for bad in ["keep:{", "keep:big"] {
        assert!(cmd(&mut l, bad).starts_with("failed:"), "{bad}");
    }
    assert_eq!(l.take_outbox().data, None);
    assert_eq!(cmd(&mut l, r#"keep:{"a":2}"#), "ok:");
    assert_eq!(l.take_outbox().data, Some((Some(serde_json::json!({"a": 2})), "probe.keep".into())));
    assert_eq!(cmd(&mut l, "keep:drop"), "ok:");
    assert_eq!(l.take_outbox().data, Some((None, "probe.keep".into())));
}

#[test]
fn a_sheet_opens_by_a_plain_surface_name_and_closes_only_itself() {
    let mut l = started(setup(&[]));
    assert!(cmd(&mut l, "sheet:A/b").starts_with("failed:"));
    assert_eq!(l.take_outbox().sheet, None);
    cmd(&mut l, "sheet:page");
    cmd(&mut l, "sheet-close:other");
    assert_eq!(l.take_outbox().sheet, Some(("page".into(), true)));
    cmd(&mut l, "sheet-close:page");
    assert_eq!(l.take_outbox().sheet, Some(("page".into(), false)));
}

#[test]
fn a_file_is_saved_behind_its_grant_under_a_plain_name() {
    assert_eq!(cmd(&mut started(setup(&[])), "save:a.pdf"), "refused:files.write");
    let mut l = started(setup(&["files.write"]));
    for bad in ["", "a", ".pdf", "a/b.pdf", "a\\b.pdf", "..", "C:a.pdf", "con.pdf", "a.pdf.", "a?.pdf"] {
        assert!(cmd(&mut l, &format!("save:{bad}")).starts_with("failed:"), "{bad}");
    }
    assert!(l.take_outbox().saves.is_empty());
    assert_eq!(cmd(&mut l, "save:Plate 1.2.pdf"), "ok:1");
    let saves = l.take_outbox().saves;
    assert_eq!((saves[0].name.as_str(), saves[0].bytes.as_slice()), ("Plate 1.2.pdf", &b"page"[..]));
}

#[test]
fn calls_that_leave_the_app_need_their_grant_and_a_named_host() {
    let hosts = vec!["api.example.com".to_owned()];
    let mut l = started(Setup { hosts: hosts.clone(), ..setup(&[]) });
    for (call, grant) in [
        ("http:https://api.example.com/", "network"),
        ("http:http://192.168.1.20/", "network.local"),
        ("key:http://192.168.1.20", "secrets"),
        ("programs", "process.spawn"),
        ("program-pick", "process.spawn"),
        ("start:0", "process.spawn"),
        ("info", "document.read"),
        ("export:{}", "document.read"),
    ] {
        assert_eq!(cmd(&mut l, call), format!("refused:{grant}"), "{call}");
    }
    assert_eq!(cmd(&mut started(setup(&["document.read"])), "export:{}"), "refused:files.write");
    assert_eq!(cmd(&mut started(setup(&["secrets"])), "key:http://192.168.1.20"), "refused:network.local");
    let mut l = started(Setup {
        hosts,
        ..setup(&["network", "network.local", "secrets", "process.spawn", "document.read", "files.write"])
    });
    assert!(cmd(&mut l, "http:https://example.com/").starts_with("failed:"));
    assert!(cmd(&mut l, "http-host:https://api.example.com/").starts_with("failed:"));
    assert!(cmd(&mut l, "http-key:https://api.example.com/").starts_with("failed:no key"));
    assert!(cmd(&mut l, "start:C:/Windows/System32/cmd.exe").starts_with("failed:"));
    assert!(cmd(&mut l, "export:{}").starts_with("failed:"));
    assert!(l.take_outbox().calls.is_empty());
    assert_eq!(cmd(&mut l, "http:https://api.example.com/v1"), "ok:1");
    assert_eq!(cmd(&mut l, "key:https://api.example.com"), "ok:2");
    assert_eq!(l.take_outbox().calls.len(), 2);
}

/// The probe as it was built for host API 1.7, plugin-fixtures/frozen/README.md says from what.
const BUILT_FOR_1_7: &[u8] = include_bytes!("../../../plugin-fixtures/frozen/logic-1.7.wasm");

#[test]
fn a_component_built_for_an_older_minor_still_runs() {
    let mut l = Logic::load(BUILT_FOR_1_7, setup(&["document.read"])).expect("the app's interface only ever grows");
    l.activate("en").unwrap();
    assert_eq!(l.take_outbox().commands.len(), 1);
    assert_eq!(cmd(&mut l, "doc"), r#"ok:{"features":[]}"#);
    l.on_event(&Event::Command("count".into())).unwrap();
    assert_eq!(l.render("count").unwrap(), "1");
    crate::plugins::ui_tree::parse(&l.render("panel").unwrap()).unwrap();
    l.on_event(&Event::Reply(Reply { request: 3, ok: true, body: "kept".into() })).unwrap();
    assert_eq!(l.render("last").unwrap(), "reply 3 true kept");
}

/// An engine component answers every export of its world, so one more there or one changed stops all that were built.
#[test]
fn the_engine_side_interface_is_the_one_plugins_were_built_for() {
    let lines = |s: &str| s.lines().map(|l| l.trim_end().to_owned()).collect::<Vec<_>>();
    let now = include_str!("../../../../fundacad-geom/wit/plugin.wit");
    let frozen = include_str!("../../../plugin-fixtures/frozen/plugin-0.1.0.wit");
    assert_eq!(lines(now), lines(frozen));
}
