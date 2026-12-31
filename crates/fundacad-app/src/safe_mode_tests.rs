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
    assert_eq!(decide(5, 5, true, Some("1")), Start::Safe(Reason::Flag));
    assert_eq!(decide(5, 5, false, Some("1")), Start::Safe(Reason::Env));
    assert_eq!(decide(5, 5, false, None), Start::Ask(Reason::Chosen(5)));
}

#[test]
fn starts_that_ended_badly_ask_and_ending_the_app_by_hand_does_not() {
    assert_eq!(decide(0, 0, false, None), Start::Normal);
    assert_eq!(decide(1, 0, false, None), Start::Normal);
    assert_eq!(decide(0, 1, false, None), Start::Normal);
    assert_eq!(decide(0, 2, false, None), Start::Normal);
    assert_eq!(decide(2, 0, false, None), Start::Ask(Reason::Chosen(2)));
    assert_eq!(decide(0, 3, false, None), Start::Ask(Reason::Crashes(3)));
    assert_eq!(decide(1, 2, false, None), Start::Ask(Reason::Crashes(3)));
}

#[test]
fn an_end_after_the_window_drew_counts_as_a_crash_until_a_start_goes_well() {
    let dir = temp_dir("safe-crash");
    for n in 1..=2 {
        let (_, mut p) = begin(&dir).unwrap();
        p.mount();
        assert_eq!(crashes(&dir), n - 1, "a running start is no crash");
        drop(p);
        assert_eq!((misses(&dir), crashes(&dir)), (0, n));
    }
    let (_, mut well) = begin(&dir).unwrap();
    well.mount();
    well.finish();
    cleared(&dir);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
}

#[test]
fn the_question_is_in_the_saved_language_and_its_answer_decides() {
    let dir = temp_dir("safe-ask");
    std::fs::write(dir.join("settings.json"), r#"{"language":"de"}"#).unwrap();
    let mut shown = String::new();
    let answer = ask::ask(&dir, Reason::Crashes(3), |body, labels| {
        shown = format!("{body} {}", labels.join("|"));
        Some(1)
    });
    assert!(shown.contains("3 Mal") && shown.contains("Normal starten|"), "{shown}");
    assert_eq!(answer, Some(ask::Answer::Reset));
    assert_eq!(ask::settle(Reason::Crashes(3), answer), (None, true));
    let safe = Some(ask::Answer::Safe);
    assert_eq!(ask::settle(Reason::Chosen(2), safe), (Some(Reason::Chosen(2)), false));
    assert_eq!(ask::settle(Reason::Chosen(2), Some(ask::Answer::Normal)), (None, false));
}

#[test]
fn no_answer_is_safe_after_failed_starts_and_a_question_that_ended_the_app_is_not_repeated() {
    let dir = temp_dir("safe-unanswered");
    assert_eq!(ask::ask(&dir, Reason::Chosen(2), |_, _| None), None);
    assert_eq!(ask::settle(Reason::Chosen(2), None), (Some(Reason::FailedStarts(2)), false));
    assert_eq!(ask::settle(Reason::Crashes(3), None), (None, false));
    std::fs::write(dir.join("launch-asking"), "").unwrap();
    assert_eq!(ask::ask(&dir, Reason::Chosen(2), |_, _| panic!("asked again")), None);
    assert_eq!(ask::ask(&dir, Reason::Chosen(2), |_, _| Some(0)), Some(ask::Answer::Normal));
}

#[test]
fn two_bad_starts_after_a_change_take_the_limits_back_once() {
    let dir = temp_dir("safe-limits");
    crate::settings::use_dir(&dir);
    limits::set(Limit::RebuildTime, 900);
    assert_eq!(take_limits_back(&dir, 1), []);
    assert_eq!(take_limits_back(&dir, 2), [Limit::RebuildTime]);
    assert_eq!(take_limits_back(&dir, 3), [], "the next bad start asks as before");
    crate::settings::use_dir(&dir);
    assert_eq!(limits::changed(), []);
}

#[test]
fn only_a_start_that_lasted_proves_a_changed_limit() {
    let dir = temp_dir("safe-proven");
    crate::settings::use_dir(&dir);
    limits::set(Limit::RebuildTime, 900);
    settle(&dir, begin(&dir).unwrap().1, false);
    assert_eq!(take_limits_back(&dir, 2), [Limit::RebuildTime], "a quit right after the change proves nothing");
    crate::settings::use_dir(&dir);
    limits::set(Limit::RebuildTime, 900);
    settle(&dir, begin(&dir).unwrap().1, true);
    assert_eq!(take_limits_back(&dir, 2), []);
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
    went_well(true);
    assert!(take_reset().is_none());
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
