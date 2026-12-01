use std::ffi::OsString;
use std::path::PathBuf;

use super::*;

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn os(args: &[&str]) -> Vec<OsString> {
    args.iter().map(OsString::from).collect()
}

#[test]
fn an_explicit_request_wins_over_the_count() {
    assert_eq!(decide(5, true, Some("1")), Some(Reason::Flag));
    assert_eq!(decide(5, false, Some("1")), Some(Reason::Env));
    assert_eq!(decide(5, false, None), Some(Reason::FailedStarts(5)));
}

#[test]
fn two_unfinished_starts_make_the_next_one_safe() {
    assert_eq!(decide(0, false, None), None);
    assert_eq!(decide(THRESHOLD - 1, false, None), None);
    assert_eq!(decide(THRESHOLD, false, None), Some(Reason::FailedStarts(THRESHOLD)));
}

#[test]
fn the_variable_reads_like_a_switch() {
    for on in ["1", "true", " YES ", "On"] {
        assert!(env_on(Some(on)), "{on}");
    }
    for off in ["", "0", "false", "no", "off", "safe"] {
        assert!(!env_on(Some(off)), "{off}");
    }
    assert!(!env_on(None));
}

#[test]
fn the_switch_is_found_after_the_program_only() {
    assert!(has_flag(os(&["fc2", "D:/a.funda", "--safe-mode"])));
    assert!(!has_flag(os(&["--safe-mode"])));
    assert!(!has_flag(os(&["fc2", "--safe-mode=1"])));
}

#[test]
fn a_restart_and_the_file_path_drop_the_switch() {
    let args = restart_args(os(&["fc2", "--safe-mode", "D:/a.funda"]));
    assert_eq!(args, os(&["fc2", "D:/a.funda"]));
    assert_eq!(args.into_iter().nth(1), Some(OsString::from("D:/a.funda")));
    assert_eq!(restart_args(os(&["fc2", "--safe-mode"])).into_iter().nth(1), None);
}

#[test]
fn a_start_that_died_counts_and_a_mount_clears_the_run() {
    let dir = temp_dir("safe-count");
    assert_eq!(misses(&dir), 0);
    let (prev, first) = begin(&dir).unwrap();
    assert_eq!(prev, 0);
    drop(first);
    let (prev, second) = begin(&dir).unwrap();
    assert_eq!(prev, 1);
    drop(second);
    assert_eq!(misses(&dir), 2);
    let (_, third) = begin(&dir).unwrap();
    third.finish();
    cleared(&dir);
    assert_eq!(misses(&dir), 0);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn a_start_still_running_is_not_a_miss() {
    let dir = temp_dir("safe-live");
    let (_, live) = begin(&dir).unwrap();
    let (prev, other) = begin(&dir).unwrap();
    assert_eq!(prev, 0);
    assert_eq!(misses(&dir), 0);
    cleared(&dir);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    live.finish();
    other.finish();
}

#[test]
fn other_files_in_the_folder_are_not_counted() {
    let dir = temp_dir("safe-other");
    std::fs::write(dir.join(MARKER), "3").unwrap();
    std::fs::write(dir.join("settings.json"), "{}").unwrap();
    std::fs::write(dir.join(format!("{HELD}-1-2")), "").unwrap();
    assert_eq!(misses(&dir), 0);
}

#[test]
fn begin_makes_the_folder() {
    let dir = temp_dir("safe-new").join("not yet");
    let (prev, p) = begin(&dir).unwrap();
    assert_eq!(prev, 0);
    drop(p);
    assert_eq!(misses(&dir), 1);
}

#[test]
fn no_session_means_not_safe_and_mounting_is_harmless() {
    assert_eq!(active(), None);
    mounted();
}

#[test]
fn the_reasons_say_what_the_person_can_undo() {
    assert_eq!(Reason::FailedStarts(3).describe(), "the last 3 starts did not finish");
    assert_eq!(Reason::Flag.describe(), "it was started with --safe-mode");
    assert_eq!(Reason::Env.describe(), "FUNDACAD_SAFE_MODE is set");
    assert_eq!(Reason::FailedStarts(2).leave_note(), None);
    assert!(Reason::Flag.leave_note().is_some_and(|n| n.contains("--safe-mode")));
    assert!(Reason::Env.leave_note().is_some_and(|n| n.contains("FUNDACAD_SAFE_MODE")));
    assert!(Reason::FailedStarts(2).why().contains('2'));
}
