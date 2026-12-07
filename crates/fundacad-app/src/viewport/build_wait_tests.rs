use super::build_wait::{build_progress, BuildReport, BuildSeen, BuildWait, Waited};
use fundacad_client::build_phase as phase;

fn steps() -> Vec<String> {
    ["Sketch", "Extrude", "Fillet", "Hole", "Shell"].map(String::from).to_vec()
}

fn at(phase: i64, feature: i64, meshed: i64, mesh_total: i64) -> (String, u8) {
    build_progress(&BuildReport { phase, feature, meshed, mesh_total }, &steps())
}

#[test]
fn a_build_with_no_report_yet_is_indeterminate() {
    assert_eq!(build_progress(&BuildReport::default(), &steps()), ("building…".to_owned(), 0));
}

#[test]
fn the_phases_that_run_no_feature_say_what_they_do() {
    assert_eq!(at(phase::PREPARING, -1, -1, -1), ("preparing…".to_owned(), 0));
    assert_eq!(at(phase::SAVING, -1, -1, -1), ("saving a checkpoint…".to_owned(), 0));
    assert_eq!(at(phase::ASSEMBLING, -1, -1, -1), ("collecting the result…".to_owned(), 0));
    assert_eq!(at(phase::FEATURE, -1, -1, -1), ("building…".to_owned(), 0));
}

#[test]
fn a_feature_step_is_named_and_counted_from_one() {
    assert_eq!(at(phase::FEATURE, 2, -1, -1), ("Fillet 3/5".to_owned(), 60));
    assert_eq!(at(phase::FEATURE, 4, -1, -1), ("Shell 5/5".to_owned(), 100));
    assert_eq!(at(phase::FEATURE, 9, -1, -1), ("building 5/5".to_owned(), 100));
    let none = build_progress(&BuildReport { phase: phase::FEATURE, feature: 0, meshed: -1, mesh_total: -1 }, &[]);
    assert_eq!(none, ("building 0/0".to_owned(), 0));
}

#[test]
fn meshing_counts_the_parts_meshed_and_one_part_singly() {
    assert_eq!(at(phase::MESHING, -1, 3, 12), ("meshing 3/12 parts".to_owned(), 25));
    assert_eq!(at(phase::MESHING, -1, 13, 12), ("meshing 12/12 parts".to_owned(), 100));
    assert_eq!(at(phase::MESHING, -1, 0, 1), ("meshing 1 part".to_owned(), 0));
    assert_eq!(at(phase::MESHING, -1, 327, 655), ("meshing 327/655 parts".to_owned(), 50));
    assert_eq!(at(phase::MESHING, -1, -1, -1), ("meshing…".to_owned(), 0));
    assert_eq!(at(phase::MESHING, -1, 3, 0), ("meshing…".to_owned(), 0));
}

fn seen(opened: u64) -> BuildSeen {
    BuildSeen { opened, ..Default::default() }
}

const WAIT: BuildWait = BuildWait { opened: 3, revision: 17 };

// The fault: the import dialog closed when the features were added, the rebuild that meshes them ran with nothing
// on screen. The wait must hold until the mesh of the import's revision lands.
#[test]
fn an_older_mesh_does_not_end_the_wait_and_the_import_s_mesh_does() {
    let mut s = seen(3);
    assert_eq!(WAIT.state(&s), Waited::Building(BuildReport::default()));
    s.built = Some(16);
    assert_eq!(WAIT.state(&s), Waited::Building(BuildReport::default()));
    s.built = Some(17);
    assert_eq!(WAIT.state(&s), Waited::Built);
    s.built = Some(23);
    assert_eq!(WAIT.state(&s), Waited::Built);
}

#[test]
fn only_the_import_s_progress_is_shown() {
    let mut s = seen(3);
    let old = BuildReport { phase: phase::MESHING, feature: -1, meshed: 1, mesh_total: 4 };
    s.report = Some((16, old));
    assert_eq!(WAIT.state(&s), Waited::Building(BuildReport::default()));
    let ours = BuildReport { phase: phase::MESHING, feature: -1, meshed: 210, mesh_total: 655 };
    s.report = Some((17, ours));
    assert_eq!(WAIT.state(&s), Waited::Building(ours));
}

#[test]
fn a_failure_ends_the_wait_only_from_the_import_s_revision_on() {
    let mut s = seen(3);
    s.failed = Some((16, "older edit failed".into()));
    assert_eq!(WAIT.state(&s), Waited::Building(BuildReport::default()));
    s.failed = Some((17, "Import 2 has no solid".into()));
    assert_eq!(WAIT.state(&s), Waited::Failed("Import 2 has no solid".into()));
    s.built = Some(18);
    assert_eq!(WAIT.state(&s), Waited::Built);
}

#[test]
fn another_document_ends_the_wait_whatever_its_revisions_say() {
    let mut s = seen(4);
    assert_eq!(WAIT.state(&s), Waited::Gone);
    s.built = Some(40);
    assert_eq!(WAIT.state(&s), Waited::Gone);
    let first = BuildWait { opened: 4, revision: 41 };
    assert_eq!(first.state(&s), Waited::Building(BuildReport::default()));
}

// The fault: History's Cancel during an import's rebuild left the import busy for good, as no mesh came.
#[test]
fn a_stop_ends_the_wait_from_the_import_s_revision_on() {
    let mut s = seen(3);
    s.stopped = 16;
    assert_eq!(WAIT.state(&s), Waited::Building(BuildReport::default()));
    s.stopped = 17;
    assert_eq!(WAIT.state(&s), Waited::Stopped);
    s.built = Some(18);
    assert_eq!(WAIT.state(&s), Waited::Built);
}
