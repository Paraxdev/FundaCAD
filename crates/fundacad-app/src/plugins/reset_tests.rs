use std::prelude::v1::test;

use gpui::TestAppContext;
use serde_json::json;

use super::{discover, logic, manager, reset_settings, running, Host, Root, RECORD_FILE};
use crate::overlay;

const ID: &str = "Test.Keeps";

/// One running package that kept a setting, from a folder of its own.
fn keeping(name: &str, cx: &mut gpui::App) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("funda-{name}-{}", std::process::id()));
    crate::settings::use_config_in(&root.join("config"));
    let dir = root.join("plugins/keeps");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(RECORD_FILE), "{}").unwrap();
    let manifest = json!({"id": ID, "name": ID, "version": "1.0.0", "format": 1, "grants": [], "logic": "logic.wasm"});
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
    std::fs::write(dir.join("logic.wasm"), logic::tests::probe()).unwrap();
    let mut found = discover(&[Root { dir: root.join("plugins"), records: false }], &[]);
    running::sync(&mut found, &Default::default(), cx);
    cx.set_global(Host { found, ..Default::default() });
    set(cx);
    root
}

fn command(cmd: &str, cx: &gpui::App) -> String {
    let r = running::running(cx, ID).expect("it runs");
    r.event(&logic::Event::Command(cmd.into())).unwrap().0.unwrap();
    let last = r.logic().as_mut().unwrap().render("last").unwrap();
    last
}

fn set(cx: &gpui::App) {
    command("set:size=12", cx);
    assert!(command("get:size", cx).contains("12"));
}

#[test]
fn a_reset_package_starts_again_without_its_settings() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = overlay::test_window(&mut app);
    cx.update(|_, cx| {
        let root = keeping("plugin-reset", cx);
        assert_eq!(reset_settings(cx, ID), Ok(()));
        assert!(!command("get:size", cx).contains("12"));
        assert!(!running::keeps_settings(ID));
        let _ = std::fs::remove_dir_all(root);
    });
}

#[test]
fn removing_a_package_asks_what_becomes_of_its_settings() {
    for (keys, there, kept) in [
        (&["right", "enter"][..], false, true),
        (&["right", "right", "enter"], false, false),
        (&["escape"], true, true),
    ] {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = overlay::test_window(&mut app);
        let root = cx.update(|window, cx| {
            let root = keeping("plugin-remove", cx);
            running::stop(ID, cx);
            assert!(running::keeps_settings(ID));
            manager::remove(root.join("plugins/keeps"), ID.into(), "Keeps".into(), window, cx);
            let (_, choices) = overlay::asking(cx).expect("it asks");
            assert_eq!(choices, ["Remove", "Remove and forget settings", "Cancel"]);
            root
        });
        cx.update(|window, cx| keys.iter().for_each(|k| overlay::press(window, cx, k)));
        cx.run_until_parked();
        assert_eq!((root.join("plugins/keeps").exists(), running::keeps_settings(ID)), (there, kept), "{keys:?}");
        let _ = std::fs::remove_dir_all(root);
    }
}
