use std::path::PathBuf;

use gpui::TestAppContext;

use super::{accept, cancel, describe, open_packages, Page};
use crate::overlay;
use crate::plugins::browse;
use crate::plugins::logic::{tests::probe, Event};
use crate::plugins::manifest::Manifest;
use crate::plugins::package::tests::{manifest, zip_of, WASM};
use crate::plugins::package::{installed_dir, Candidate};
use crate::plugins::running;

#[test]
fn several_packages_are_asked_about_one_after_the_other() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = overlay::test_window(&mut app);
    let root = std::env::temp_dir().join(format!("funda-several-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    crate::settings::use_config_in(&root.join("config"));
    let file = |name: &str, bytes: &[u8]| -> PathBuf {
        std::fs::write(root.join(name), bytes).unwrap();
        root.join(name)
    };
    let package = |id: &str| zip_of(&[("manifest.json", manifest(id, "1.0.0").as_bytes()), ("geometry.wasm", WASM)]);
    let files = vec![
        file("one.fplugin", &package("Acme.One")),
        file("torn.fplugin", b"not a package"),
        file("two.fplugin", &package("Acme.Two")),
        file("three.fplugin", &package("Acme.Three")),
    ];
    let shown = |cx: &mut gpui::VisualTestContext| {
        cx.run_until_parked();
        cx.update(|_, cx| {
            let page = cx.default_global::<Page>();
            (page.candidate.as_ref().map(|c: &Candidate| c.file_name.clone()), page.waiting.len())
        })
    };

    cx.update(|window, cx| {
        open_packages(files[..3].to_vec(), window, cx);
        open_packages(files[2..].to_vec(), window, cx);
    });
    assert_eq!(shown(cx), (Some("one.fplugin".into()), 3));
    cx.update(|window, cx| open_packages(files[..1].to_vec(), window, cx));
    assert_eq!(shown(cx), (Some("one.fplugin".into()), 3), "the one asked about is not asked about again");
    cx.update(|_, cx| cancel(cx));
    assert_eq!(shown(cx), (Some("two.fplugin".into()), 1));
    let (said, _) = cx.update(|_, cx| overlay::notice(cx)).expect("the torn one is told of");
    assert!(said.contains("torn.fplugin"), "{said}");
    cx.update(|_, cx| accept(cx));
    assert_eq!(shown(cx), (Some("three.fplugin".into()), 0));
    cx.update(|_, cx| accept(cx));
    assert_eq!(shown(cx), (None, 0));
    let there = |id: &str| installed_dir(&crate::plugins::user_root().unwrap(), id).is_some();
    assert_eq!(["Acme.One", "Acme.Two", "Acme.Three"].map(there), [false, true, true]);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_update_runs_at_once_with_the_grants_it_asks_for() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = overlay::test_window(&mut app);
    let root = std::env::temp_dir().join(format!("funda-update-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    crate::settings::use_config_in(&root.join("config"));
    let installs = |version: &str, grants: &[&str], cx: &mut gpui::VisualTestContext| {
        let m = serde_json::json!({"format": 1, "hostApi": "1.0", "id": "Acme.Probe", "name": "Probe",
                                   "version": version, "grants": grants, "logic": "logic.wasm"});
        let file = root.join(format!("{version}.fplugin"));
        std::fs::write(&file, zip_of(&[("manifest.json", m.to_string().as_bytes()), ("logic.wasm", probe())])).unwrap();
        cx.update(|window, cx| open_packages(vec![file], window, cx));
        cx.run_until_parked();
        cx.update(|_, cx| accept(cx));
    };
    let reads = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            let r = running::running(cx, "Acme.Probe").expect("it runs");
            r.event(&Event::Command("doc".into())).unwrap().0.unwrap();
            let said = r.logic().as_mut().unwrap().render("last").unwrap();
            said
        })
    };
    installs("1.0.0", &["document.read"], cx);
    assert!(reads(cx).contains("no document is open"));
    installs("1.1.0", &[], cx);
    assert!(reads(cx).contains("refused:document.read"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_package_with_geometry_says_that_it_reads_any_file() {
    let said = |geometry: &str| {
        let m = format!(r#"{{"id":"A.B","name":"x","version":"1","kind":"panel","grants":["files.read"]{geometry}}}"#);
        describe(&Manifest::parse(&m).unwrap()).0
    };
    let [any, picked] = ["any", "can"].map(|w| crate::i18n::t(&format!("plugins.grant.files.read.{w}")));
    assert_eq!(said(r#","geometryWasm":"geometry.wasm""#), [any.clone()]);
    assert_eq!(said(""), [picked]);
    assert_eq!(browse::intent("files.read"), any, "the list does not say whether there is geometry");
}
