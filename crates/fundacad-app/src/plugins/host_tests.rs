use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::manifest::{self, Manifest};
use super::{
    discover, edits, roots_from, settle_disabled, shipped_beside, write_disabled, Found, Host, Root, DISABLED_FILE,
    NATIVES, RECORD_FILE,
};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("funda-plugins-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, folder: &str, manifest: serde_json::Value) -> PathBuf {
    let dir = root.join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    dir
}

fn plugin(id: &str) -> serde_json::Value {
    json!({"id": id, "name": id, "version": "1.0.0", "kind": "compute", "grants": ["geometry.build"],
           "featureTypes": ["knurl"], "geometryWasm": "geometry.wasm"})
}

#[gpui::test]
fn a_running_packages_steps_can_be_edited(cx: &mut gpui::TestAppContext) {
    let root = temp("edits");
    let dir = put(&root, "knurls", plugin("A.Knurl"));
    let ask = |cx: &mut gpui::TestAppContext, off: &[&str]| {
        let found = discover(&[Root { dir: root.clone(), records: false }], &[]);
        let off = off.iter().map(|o| (*o).to_owned()).collect();
        cx.update(|cx| {
            cx.set_global(Host { found, off, ..Default::default() });
            (edits(cx, "knurl"), edits(cx, "gone"))
        })
    };
    assert_eq!(ask(cx, &[]), (false, false), "its geometry is not there");
    std::fs::write(dir.join("geometry.wasm"), b"").unwrap();
    assert_eq!(ask(cx, &[]), (true, false));
    assert_eq!(ask(cx, &["A.Knurl"]), (false, false), "switched off");
    let _ = std::fs::remove_dir_all(&root);
}

#[gpui::test]
fn a_package_for_a_newer_host_says_so_and_keeps_its_geometry(cx: &mut gpui::TestAppContext) {
    let (major, minor) = super::package::HOST_API;
    let start = |api: String, cx: &mut gpui::TestAppContext| {
        let root = temp("newer-host");
        let dir = put(&root, "knurls", {
            let mut m = plugin("A.Knurl");
            m["format"] = 1.into();
            m["hostApi"] = api.into();
            m["logic"] = "logic.wasm".into();
            m
        });
        std::fs::write(dir.join("geometry.wasm"), b"").unwrap();
        std::fs::write(dir.join("logic.wasm"), super::logic::tests::probe()).unwrap();
        let mut found = discover(&[Root { dir: root.clone(), records: false }], &[]);
        let said = cx.update(|cx| {
            super::running::sync(&mut found, &Default::default(), cx);
            let (problem, runs) = (found[0].problem.clone(), super::running::running(cx, "A.Knurl").is_some());
            cx.set_global(Host { found, ..Default::default() });
            (problem, runs, edits(cx, "knurl"))
        });
        let _ = std::fs::remove_dir_all(&root);
        said
    };
    let (problem, runs, builds) = start(format!("{major}.99"), cx);
    assert!(problem.is_some_and(|p| p.contains("newer FundaCAD") && p.contains(&format!("{major}.99"))));
    assert_eq!((runs, builds), (false, true));
    assert_eq!(start(format!("{major}.{minor}"), cx), (None, true, true));
}

#[test]
fn a_release_build_bundles_only_the_core() {
    let ids: Vec<String> = NATIVES.iter().map(|n| Manifest::parse(n.manifest).unwrap().id).collect();
    if cfg!(feature = "dev-plugins") {
        assert!(ids.len() > 1);
    } else {
        assert_eq!(ids, ["FundaCAD.ExtraParameters"]);
    }
}

const SCREWS: &str = include_str!("../../../../plugins/FundaCAD.Screws/manifest.json");

#[test]
fn the_bundled_manifests_read() {
    for n in NATIVES {
        let m = Manifest::parse(n.manifest).unwrap();
        assert_eq!(m.kind, "builtin");
        assert!(m.enabled_by_default, "{}", m.id);
    }
    let screws = Manifest::parse(SCREWS).unwrap();
    assert_eq!(screws.shape_generators, ["fastener"]);
    assert_eq!(screws.name_in("de"), "Verbindungselemente");
    assert_eq!(screws.name_in("xx"), "Fasteners");
}

#[test]
fn a_manifest_is_refused_for_what_fundacad_1_refused() {
    assert!(Manifest::parse(r#"{"id":"A.B","name":"x","version":"1","kind":"panel","grants":[]}"#).is_ok());
    let printing = r#"{"id":"A.B","name":"x","version":"1","kind":"process",
        "grants":["network.local","process.spawn","network"],"hosts":["example.com"],
        "translations":{"de":{"name":"y"},"fr":{"name":3},"bad code":{"name":"z"}}}"#;
    let m = Manifest::parse(printing).unwrap();
    assert_eq!(m.translations.keys().collect::<Vec<_>>(), ["de"], "a bad translation is dropped, not fatal");
    for bad in [
        r#"{"id":"A.B","name":"x","version":"1","kind":"panel"}"#,
        r#"{"id":"A.B","name":"x","version":"1","kind":"panel","grants":["network"]}"#,
        r#"{"id":"A.B","name":"x","version":"1","kind":"panel","grants":[],"hosts":["example.com"]}"#,
        r#"{"id":"A.B","name":"x","version":"1","kind":"panel","grants":["network"],"hosts":["http://x.com"]}"#,
        r#"{"id":"A.B","name":"x","version":"1","kind":"panel","grants":["files.read","files.read"]}"#,
        r#"{"id":"A.B","name":"x","version":"1","kind":"panel","grants":[],"featureTypes":[""]}"#,
        r#"{"id":"A.B","name":"x","version":"1","kind":"panel","grants":[],"formerIds":["A.B"]}"#,
        r#"{"id":"..","name":"x","version":"1","kind":"panel"}"#,
        r#"{"id":"A.B.C","name":"x","version":"1","kind":"panel"}"#,
        r#"{"id":"A.B","name":"x","version":"1","kind":"daemon"}"#,
        r#"{"id":"A.B","name":"x","version":"1","kind":"panel","grants":["root"]}"#,
        r#"{"id":"A.B","name":"x","version":"1","kind":"panel","grants":[],"enabledByDefault":"yes"}"#,
        r#"{"id":"A.B","version":"1","kind":"panel","grants":[]}"#,
        "[]",
    ] {
        assert!(Manifest::parse(bad).is_err(), "{bad}");
    }
    assert!(manifest::same_id("Some.Tool", "some.tool"));
}

#[test]
fn discovery_needs_consent_in_a_recorded_root_and_the_first_id_wins() {
    let user = temp("user");
    let repo = temp("repo");
    let agreed = put(&user, "Acme.Knurl", plugin("Acme.Knurl"));
    std::fs::write(agreed.join(RECORD_FILE), json!({"consented": {"grants": ["geometry.build"]}}).to_string()).unwrap();
    put(&user, "Acme.Unasked", plugin("Acme.Unasked"));
    put(&user, ".staging-x", plugin("Acme.Staged"));
    put(&repo, "Acme.Knurl", plugin("acme.knurl"));
    put(&repo, "FundaCAD.Screws", plugin("FundaCAD.Screws"));
    std::fs::create_dir_all(repo.join("Broken")).unwrap();
    std::fs::write(repo.join("Broken/manifest.json"), "{").unwrap();
    let roots = [Root { dir: user.clone(), records: true }, Root { dir: repo.clone(), records: false }];
    let found = discover(&roots, &[SCREWS]);
    let ids: Vec<&str> = found.iter().map(|f| f.manifest.id.as_str()).collect();
    assert_eq!(ids, ["FundaCAD.Screws", "Acme.Knurl", "Broken"]);
    assert!(found[0].native && found[0].dir.as_deref() == Some(repo.join("FundaCAD.Screws").as_path()));
    assert_eq!(found[0].manifest.feature_types, ["knurl"], "a native takes its folder's engine part");
    assert_eq!(found[1].dir.as_deref(), Some(agreed.as_path()));
    assert!(found[1].problem.is_none() && found[2].problem.is_some());
    assert!(!found[1].shipped && found[2].shipped, "only a root without records is the app's own");
    assert_eq!(found[1].engine_part().as_deref(), Some("features knurl"));
    let _ = std::fs::remove_dir_all(user);
    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn off_by_default_switches_off_once_and_the_choice_then_holds() {
    let mut quiet = Manifest::parse(r#"{"id":"A.Pad","name":"Pad","version":"1","kind":"panel","grants":[]}"#).unwrap();
    quiet.enabled_by_default = false;
    let found = vec![Found { manifest: quiet, dir: None, native: false, problem: None, shipped: false }];
    let (off, seen) = settle_disabled(&found, &[], &[]);
    assert_eq!(off, BTreeSet::from(["A.Pad".to_owned()]));
    assert_eq!(seen, ["A.Pad"]);
    let (off, _) = settle_disabled(&found, &[], &seen);
    assert!(off.is_empty(), "switched on by the person, it stays on");
    let (off, _) = settle_disabled(&[], &["B.Gone".to_owned()], &[]);
    assert!(off.contains("B.Gone"), "a switch of a plugin not found now is kept");
}

#[test]
fn those_who_had_navigation_off_keep_the_right_button_and_no_ring_once() {
    use super::navigation::table::Preset;
    let off = vec!["FundaCAD.Navigation".to_owned()];
    assert_eq!(super::navigation_moved(&off, false), Some((Preset::Right, false)));
    assert_eq!(super::navigation_moved(&off, true), None);
    assert_eq!(super::navigation_moved(&[], false), None);
}

#[test]
fn the_engine_reads_the_switches_as_a_list() {
    let dir = temp("switches");
    write_disabled(&dir, &BTreeSet::from(["B.Two".to_owned(), "A.One".to_owned()])).unwrap();
    let text = std::fs::read_to_string(dir.join(DISABLED_FILE)).unwrap();
    assert_eq!(text, r#"["A.One","B.Two"]"#);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn only_a_plugins_build_reads_the_plugins_beside_its_exe() {
    let install = temp("shipped");
    let exe = install.join("fundacad-app.exe");
    assert_eq!(shipped_beside(&exe, true), None, "no folder, no root");
    std::fs::create_dir_all(install.join("plugins")).unwrap();
    assert_eq!(shipped_beside(&exe, true), Some(install.join("plugins")));
    assert_eq!(shipped_beside(&exe, false), None, "a build without the plugins ignores the folder");
    let _ = std::fs::remove_dir_all(install);
}

#[test]
fn the_shipped_root_needs_no_records_and_comes_after_the_user_root() {
    let user = temp("roots-user");
    let shipped = temp("roots-shipped");
    let roots = roots_from([user.clone()], Some(shipped.clone()), None);
    assert_eq!(roots, [Root { dir: user.clone(), records: true }, Root { dir: shipped.clone(), records: false }]);
    let once = roots_from([shipped.clone()], Some(shipped.clone()), None);
    assert_eq!(once, [Root { dir: shipped.clone(), records: true }], "a folder named twice is read once");
    assert_eq!(roots_from([user.clone()], None, None), [Root { dir: user.clone(), records: true }]);
    let _ = std::fs::remove_dir_all(user);
    let _ = std::fs::remove_dir_all(shipped);
}

#[test]
fn a_package_with_logic_runs_when_its_component_is_there() {
    let dir = temp("logic-runs");
    let m = Manifest {
        id: "Acme.Panel".into(),
        kind: "package".into(),
        logic: Some("logic.wasm".into()),
        ..Default::default()
    };
    let f = Found { manifest: m, dir: Some(dir.clone()), native: false, problem: None, shipped: false };
    assert!(!f.runs());
    std::fs::write(dir.join("logic.wasm"), b"x").unwrap();
    assert!(f.runs());
    let bare = Manifest { id: "Acme.Bare".into(), kind: "package".into(), ..Default::default() };
    assert!(!Found { manifest: bare, dir: Some(dir), native: false, problem: None, shipped: false }.runs());
}

#[test]
fn a_rail_alias_names_a_rail_tool_and_other_package_commands_keep_their_plugin_prefix() {
    for (plugin, cmd, rail) in super::RAIL_ALIASES {
        let on_print_tile = crate::shell::rail::model::PRINT_TOOLS.iter().any(|(id, _)| id == rail);
        let print = crate::ribbon::PRINT.iter().any(|t| t.action == *rail);
        assert!(on_print_tile || print || super::RAIL_TOOLS.contains(rail), "{rail} is a rail tool");
        assert!(on_print_tile || crate::shell::rail::model::ribbon_tool(rail).is_some(), "the rail draws {rail}");
        assert_eq!(super::command_id(plugin, cmd), *rail);
        assert_eq!(super::command_id(&plugin.to_lowercase(), cmd), *rail);
    }
    assert_eq!(super::command_id("FundaCAD.Texture", "other"), "FundaCAD.Texture.other");
    assert_eq!(super::command_id("Some.Plugin", "texture"), "Some.Plugin.texture");
}
