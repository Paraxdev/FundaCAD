use std::path::{Path, PathBuf};

use gpui::{App, TestAppContext};
use serde_json::{json, Value};

use super::{published, read, tools_for, Shows};
use crate::commands::{self, Group};
use crate::plugins::{command_id, discover, logic, manifest::Manifest, running, set_enabled, Found, Host, Root};
use crate::selection::PickKind;

/// What the rail offered while these tools were written into the app.
const FACE: [&str; 10] = [
    "print-teardrop",
    "print-roof-bridge",
    "print-counterbore-bridge",
    "print-sacrificial-layer",
    "print-thread-ribs",
    "print-zip-tie-channel",
    "print-lip-groove",
    "print-screw-boss",
    "print-snap-hook",
    "texture",
];
const BODY: [&str; 3] = ["print-elephant-foot-chamfer", "print-vertical-fillet", "texture"];

fn shipped(id: &str) -> (PathBuf, Value) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins").join(id);
    let text = std::fs::read_to_string(dir.join("manifest.json")).unwrap();
    (dir, serde_json::from_str(&text).unwrap())
}

fn found(dir: PathBuf, manifest: &Value) -> Found {
    let manifest = Manifest::parse(&manifest.to_string()).unwrap();
    assert_eq!(manifest.faults, Vec::<String>::new());
    Found { manifest, dir: Some(dir), native: false, problem: None, shipped: true }
}

fn ids(cx: &App, kind: PickKind, n: usize) -> Vec<&'static str> {
    tools_for(cx, &commands::available(cx), kind, n).into_iter().map(|o| o.id).collect()
}

#[gpui::test]
fn the_shipped_tools_stay_offered_with_and_without_their_manifest_listing_them(cx: &mut TestAppContext) {
    for listed in [true, false] {
        let all: Vec<Found> = ["FundaCAD.PrintToolbox", "FundaCAD.Texture"]
            .iter()
            .map(|id| {
                let (dir, mut m) = shipped(id);
                let had = m.as_object_mut().unwrap().remove("contributes");
                if listed {
                    m["contributes"] = had.expect("the manifest lists its tools");
                }
                found(dir, &m)
            })
            .collect();
        // Off, so their forms are read and no logic starts.
        let off = all.iter().map(|f| f.manifest.id.clone()).collect();
        cx.update(|cx| {
            running::sync(&mut all.clone(), &off, cx);
            if listed {
                assert_eq!(ids(cx, PickKind::Face, 1), Vec::<&str>::new(), "not one runs");
            }
            for f in &all {
                for t in published(&f.manifest.id) {
                    let id = running::interned(command_id(&f.manifest.id, &t.command));
                    commands::register(cx, id, id, Group::Tools, |_, _| {});
                }
            }
            assert_eq!(ids(cx, PickKind::Face, 1), FACE);
            assert_eq!(ids(cx, PickKind::Face, 3), FACE);
            assert_eq!(ids(cx, PickKind::Body, 1), BODY);
            assert_eq!(ids(cx, PickKind::Body, 2), BODY);
            assert_eq!(ids(cx, PickKind::Edge, 1), Vec::<&str>::new());
            assert_eq!(ids(cx, PickKind::Body, 0), Vec::<&str>::new());
        });
    }
}

fn probe(tools: Value) -> Value {
    json!({"format": 1, "hostApi": "1.7", "id": "A.Probe", "name": "Probe", "version": "1.0.0", "grants": [],
           "featureTypes": ["knurl"], "logic": "logic.wasm", "contributes": { "tools": tools }})
}

#[gpui::test]
fn a_running_package_offers_a_command_for_the_picks_it_takes(cx: &mut TestAppContext) {
    let root = std::env::temp_dir().join(format!("funda-offers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dir = root.join("A.Probe");
    std::fs::create_dir_all(dir.join("icons")).unwrap();
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M2 2h20v20z"/></svg>"#;
    std::fs::write(dir.join("icons/label.svg"), svg).unwrap();
    std::fs::write(dir.join("logic.wasm"), logic::tests::probe()).unwrap();
    let tools = json!([
        {"command": "gone", "feature": "no-such-type"},
        {"command": "probe.count", "icon": "label",
         "fits": [{"pick": "faces", "min": 2, "max": 3}, {"pick": "bodies"}]},
        {"command": "never-registered", "fits": [{"pick": "faces"}]},
    ]);
    std::fs::write(dir.join("manifest.json"), probe(tools).to_string()).unwrap();
    let mut found = discover(&[Root { dir: root.clone(), records: false }], &[]);
    assert_eq!((found[0].problem.clone(), found[0].manifest.faults.len()), (None, 1), "one bad entry costs itself");
    cx.update(|cx| {
        running::sync(&mut found, &Default::default(), cx);
        cx.set_global(Host { found, ..Default::default() });
        let takes = |cx: &App, kind, n| !ids(cx, kind, n).is_empty();
        assert_eq!([1, 2, 3, 4].map(|n| takes(cx, PickKind::Face, n)), [false, true, true, false]);
        assert!(takes(cx, PickKind::Body, 9) && !takes(cx, PickKind::Edge, 2) && !takes(cx, PickKind::Body, 0));

        let offer = |cx: &App| tools_for(cx, &commands::available(cx), PickKind::Body, 1);
        let before = offer(cx);
        assert_eq!(before.len(), 1, "a command it never registered is not offered");
        assert!(before[0].glyph.starts_with("pkg-") && before[0].glyph.ends_with("/label"), "{}", before[0].glyph);
        commands::relabel(cx, before[0].id, "Zählen".into());
        assert_eq!(offer(cx)[0].label, "Zählen");

        set_enabled(cx, "A.Probe", false);
        assert_eq!(offer(cx), []);
    });
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_bad_entry_says_why_and_the_good_ones_stay() {
    let types = ["knurl".to_owned()];
    let entry = |v: Value| read(&json!({"contributes": {"tools": [v, {"command": "ok", "feature": "knurl"}]}}), &types);
    for (bad, says) in [
        (json!({"command": "a"}), "a"),
        (json!({"command": "a", "feature": "knurl", "fits": [{"pick": "faces"}]}), "a"),
        (json!({"command": "a", "feature": "gear"}), "gear"),
        (json!({"feature": "knurl"}), "contributes.tools[0].command"),
        (json!({"command": "a", "fits": []}), "a"),
        (json!({"command": "a", "fits": [{"pick": "meshes"}]}), "a"),
        (json!({"command": "a", "fits": [{"pick": "faces", "min": 3, "max": 2}]}), "a"),
        (json!({"command": "a", "fits": [{"pick": "faces", "min": 0}]}), "a"),
        (json!({"command": "a", "icon": 3, "fits": [{"pick": "faces"}]}), "contributes.tools[0].icon"),
        (json!({"command": "ok", "fits": [{"pick": "faces"}]}), "ok"),
    ] {
        let (tools, faults) = entry(bad.clone());
        assert_eq!((tools.unwrap().len(), faults.len()), (1, 1), "{bad}");
        assert!(faults[0].contains(says), "{bad}: {}", faults[0]);
    }
    let (tools, faults) = entry(json!({"command": "a", "fits": [{"pick": "edges"}], "later": true}));
    assert_eq!((tools.unwrap().len(), faults.len()), (2, 0), "a key of a later FundaCAD is passed over");
    assert_eq!(read(&json!({}), &types), (None, vec![]));
    let many: Vec<Value> = (0..65).map(|n| json!({"command": format!("c{n}"), "feature": "knurl"})).collect();
    let (tools, faults) = read(&json!({"contributes": {"tools": many}}), &types);
    assert_eq!((tools.unwrap().len(), faults.len()), (64, 1));
    assert!(matches!(published("fundacad.texture")[0].shows, Shows::Feature(_)));
}

#[test]
fn a_package_with_a_bad_entry_is_refused_at_its_install() {
    let check = |tools: Value| {
        let files = [
            ("manifest.json".to_owned(), probe(tools).to_string().into_bytes()),
            ("logic.wasm".to_owned(), logic::tests::probe().to_vec()),
        ];
        crate::plugins::package::check_manifest(&files.into())
    };
    let why = check(json!([{"command": "a", "feature": "knurl", "fits": [{"pick": "faces"}]}])).unwrap_err();
    assert!(why.contains("fits"), "{why}");
    assert!(check(json!([{"command": "a", "feature": "knurl"}])).is_ok());
}
