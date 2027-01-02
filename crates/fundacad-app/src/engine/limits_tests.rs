use super::*;
use crate::settings::use_dir;

fn dir(name: &str) -> std::path::PathBuf {
    let dir = crate::settings::tests::temp_dir(name);
    use_dir(&dir);
    dir
}

fn env() -> Vec<(String, String)> {
    let text = |s: &std::ffi::OsString| s.to_string_lossy().into_owned();
    worker(WorkerCommand::new("engine")).env.iter().map(|(k, v)| (text(k), text(v))).collect()
}

#[test]
fn a_typed_limit_is_a_whole_number_in_its_range() {
    for typed in ["250000", " 250,000 ", "250.000", "250 000", "250\u{202f}000", "250'000"] {
        assert_eq!(Limit::Triangles.parse(typed), Ok(250_000), "{typed:?}");
    }
    for bad in ["", "lots", "-5", "1e6", "2.5", "25,00", "1234,567", "999", "5000001", "99999999999999999999999"] {
        let why = Limit::Triangles.parse(bad).unwrap_err();
        assert!(why.contains("1000") && why.contains("5000000"), "{bad:?}: {why}");
    }
    assert_eq!(Limit::CacheSize.parse("auto"), Ok(0));
    assert_eq!(Limit::CacheSize.parse(""), Ok(0));
    assert_eq!(Limit::CacheSize.parse("20"), Ok(20));
}

#[test]
fn only_a_changed_limit_is_stored_and_reaches_the_engine() {
    dir("limits-store");
    let defaults = env();
    if cfg!(feature = "one-process") {
        assert_eq!(defaults.len(), 5);
        assert!(defaults.contains(&("FUNDACAD_IMPORT_TRIANGLES".into(), "150000".into())));
    } else {
        assert!(defaults.is_empty());
    }
    assert!(set(Limit::Triangles, 400_000));
    assert!(set(Limit::UndoSteps, 500));
    assert!(!set(Limit::UndoSteps, 500));
    assert_eq!(changed(), [Limit::Triangles, Limit::UndoSteps]);
    let raised = env();
    assert!(raised.contains(&("FUNDACAD_IMPORT_TRIANGLES".into(), "400000".into())));
    assert_eq!(raised.len(), defaults.len().max(1));
    set(Limit::Triangles, 150_000);
    set(Limit::UndoSteps, 200);
    assert!(!settings::is_set(KEY) && !settings::is_set(UNPROVEN));
    assert_eq!(env(), defaults);
}

#[test]
fn a_stored_value_out_of_range_is_the_default() {
    dir("limits-range");
    settings::write(KEY, &json!({"importFaces": 7, "undoSteps": "many", "rebuildSeconds": 300}));
    assert_eq!(changed(), [Limit::RebuildTime]);
}

#[test]
fn limits_are_taken_back_until_a_start_with_them_went_well() {
    let dir = dir("limits-back");
    settings::write("theme", &"fundacad");
    set(Limit::RebuildTime, 600);
    set(Limit::Faces, 200_000);
    assert_eq!(take_back(&dir), [Limit::Faces, Limit::RebuildTime]);
    use_dir(&dir);
    assert_eq!(changed(), []);
    assert_eq!(settings::read::<String>("theme").as_deref(), Some("fundacad"));

    set(Limit::Faces, 200_000);
    proven();
    assert_eq!(take_back(&dir), []);
    use_dir(&dir);
    assert_eq!(changed(), [Limit::Faces]);
}

#[cfg(windows)]
#[test]
fn the_defaults_are_the_engines_own() {
    use fundacad_engine::supervise::Clocks;
    assert_eq!(Limit::RebuildTime.default(), Clocks::default().stall.as_secs());
}
