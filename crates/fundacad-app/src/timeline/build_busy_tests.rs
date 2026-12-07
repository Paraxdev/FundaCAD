use std::time::{Duration, Instant};

use fundacad_client::build_phase as phase;

use super::{elapsed_text, not_built, BuildClock, DELAY};
use crate::viewport::build_wait::BuildReport;

fn ids() -> Vec<String> {
    ["s1", "e1", "f1", "h1"].map(String::from).to_vec()
}

fn report(phase: i64, feature: i64) -> BuildReport {
    BuildReport { phase, feature, ..Default::default() }
}

#[test]
fn the_chip_waits_out_the_delay_so_a_quick_build_does_not_flicker() {
    let t0 = Instant::now();
    let mut c = BuildClock::default();
    assert!(c.observe(Some(1), t0));
    assert_eq!(c.shown(t0 + DELAY / 2), None);
    assert_eq!(c.shown(t0 + DELAY), Some(DELAY));
    assert!(!c.observe(None, t0 + DELAY / 2));
    assert_eq!(c.shown(t0 + DELAY * 4), None);
}

#[test]
fn progress_frames_do_not_restart_the_clock() {
    let t0 = Instant::now();
    let mut c = BuildClock::default();
    c.observe(Some(1), t0);
    assert!(!c.observe(Some(1), t0 + Duration::from_secs(3)));
    assert_eq!(c.shown(t0 + Duration::from_secs(5)), Some(Duration::from_secs(5)));
    c.observe(None, t0 + Duration::from_secs(6));
    assert_eq!(c.shown(t0 + Duration::from_secs(6)), None);
    assert!(c.observe(Some(1), t0 + Duration::from_secs(7)));
    assert_eq!(c.shown(t0 + Duration::from_secs(7)), None);
}

#[test]
fn elapsed_reads_seconds_then_minutes() {
    assert_eq!(elapsed_text(Duration::from_millis(12_900)), "12 s");
    assert_eq!(elapsed_text(Duration::from_secs(125)), "2 min 05 s");
}

#[test]
fn a_stop_mid_build_leaves_the_running_step_and_later_ones_unbuilt() {
    assert_eq!(not_built(Some(&report(phase::FEATURE, 2)), &ids()), ["f1", "h1"]);
    assert_eq!(not_built(Some(&report(phase::FEATURE, 0)), &ids()), ids());
}

#[test]
fn a_stop_before_the_first_step_builds_none() {
    assert_eq!(not_built(None, &ids()), ids());
    assert_eq!(not_built(Some(&report(phase::PREPARING, -1)), &ids()), ids());
    assert_eq!(not_built(Some(&report(phase::FEATURE, -1)), &ids()), ids());
}

#[test]
fn a_stop_past_the_steps_leaves_none_unbuilt() {
    assert!(not_built(Some(&report(phase::MESHING, -1)), &ids()).is_empty());
    assert!(not_built(Some(&report(phase::ASSEMBLING, -1)), &ids()).is_empty());
}

#[test]
fn opening_another_document_restarts_the_clock() {
    let t0 = Instant::now();
    let mut c = BuildClock::default();
    c.observe(Some(1), t0);
    assert!(c.observe(Some(2), t0 + Duration::from_secs(4)));
    assert_eq!(c.shown(t0 + Duration::from_secs(4)), None);
}
