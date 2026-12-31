//! Where a save goes, with the save dialog scripted.

use std::path::PathBuf;

use gpui::TestAppContext;

use super::{dialog, save};
use crate::overlay::{asking, press};
use crate::shell::test_app::open;

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-target-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[gpui::test]
fn a_name_typed_without_its_extension_asks_before_it_replaces_a_file(app: &mut TestAppContext) {
    let dir = scratch("typed");
    let theirs = dir.join("lid.funda");
    std::fs::write(&theirs, "theirs").unwrap();
    let Some((files, _, cx)) = open(app, None) else { return };
    let picks = dialog::script_saves();
    for name in ["lid", "cup"] {
        picks.try_send(dir.join(name)).unwrap();
    }
    cx.update(|window, cx| save(files.clone(), false, window, cx));
    cx.run_until_parked();
    let asked = cx.update(|_, cx| asking(cx)).map(|(q, _)| q.to_string());
    assert!(asked.is_some_and(|q| q.contains("lid.funda")), "the dialog only knew the name without its extension");
    cx.update(|window, cx| press(window, cx, "escape"));
    cx.run_until_parked();
    assert_eq!(std::fs::read(&theirs).unwrap(), b"theirs");
    assert!(dir.join("cup.funda").is_file(), "the dialog came back for another name");
    std::fs::remove_dir_all(&dir).unwrap();
}
