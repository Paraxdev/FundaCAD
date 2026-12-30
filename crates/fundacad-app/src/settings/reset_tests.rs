use serde_json::json;

use super::super::tests::temp_dir;
use super::*;

#[test]
fn a_reset_backs_the_whole_file_up_and_keeps_what_is_no_setting() {
    let dir = temp_dir("reset");
    let old = json!({
        "theme": "dark", "keymap": [{"a": 1}], "fromNewer": 7, "language": "de",
        "recentFiles": [{"path": "D:/a.funda"}], "plugins": ["FundaCAD.Gears"], "spacemouse": {"speed": 3},
    });
    let text = format!("\u{feff}{old}");
    std::fs::write(dir.join(FILE), &text).unwrap();
    for own in ["languages/pl.json", "environments/a.hdr", "themes/b.json"] {
        std::fs::create_dir_all(dir.join(own).parent().unwrap()).unwrap();
        std::fs::write(dir.join(own), "mine").unwrap();
    }

    let backup = reset_in(&dir).unwrap();
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), text);
    assert_eq!(backup.parent(), Some(dir.join(BACKUPS).as_path()));
    let left: Value = serde_json::from_str(&std::fs::read_to_string(dir.join(FILE)).unwrap()).unwrap();
    let kept = json!({
        "language": "de", "recentFiles": [{"path": "D:/a.funda"}], "plugins": ["FundaCAD.Gears"],
        "spacemouse": {"speed": 3},
    });
    assert_eq!(left, kept);
    for own in ["languages/pl.json", "environments/a.hdr", "themes/b.json"] {
        assert_eq!(std::fs::read_to_string(dir.join(own)).unwrap(), "mine");
    }
}

#[test]
fn a_broken_file_is_backed_up_too() {
    let dir = temp_dir("reset-broken");
    std::fs::write(dir.join(FILE), b"{\"theme\": \xff").unwrap();
    let backup = reset_in(&dir).unwrap();
    assert_eq!(std::fs::read(backup).unwrap(), b"{\"theme\": \xff");
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), "{}");
}

#[test]
fn a_backup_that_cannot_be_written_changes_nothing() {
    let dir = temp_dir("reset-blocked");
    std::fs::write(dir.join(FILE), r#"{"theme": "dark"}"#).unwrap();
    std::fs::write(dir.join(BACKUPS), "a file where the folder goes").unwrap();
    assert!(reset_in(&dir).unwrap_err().contains(BACKUPS));
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), r#"{"theme": "dark"}"#);
}

#[test]
fn the_last_ten_backups_are_kept_and_other_files_are_left() {
    let dir = temp_dir("reset-prune");
    std::fs::write(dir.join("mine.json"), "").unwrap();
    for n in 0..12 {
        back_up(&dir, format!("{n}").as_bytes(), &format!("2026-12-29 18:42:{:02} UTC", n / 2)).unwrap();
    }
    let newest = back_up(&dir, b"new", "2026-12-30 01:00:00 UTC").unwrap();
    let mut held: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name() != "mine.json")
        .map(|e| std::fs::read_to_string(e.path()).unwrap())
        .collect();
    held.sort();
    assert_eq!(held, ["10", "11", "3", "4", "5", "6", "7", "8", "9", "new"]);
    assert!(newest.ends_with("settings 2026-12-30 01.00.00.json"));
    assert!(dir.join("mine.json").exists());
}
