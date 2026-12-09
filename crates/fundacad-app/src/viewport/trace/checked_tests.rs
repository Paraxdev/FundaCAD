use super::checked::{key_of, passed_in, remember_in};

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("fundacad-app-test-{}-checked-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn a_remembered_pass_holds_only_for_its_own_key() {
    let d = dir("own");
    let k = key_of("abc", "2.0.0", "100 5");
    assert!(!passed_in(&d, &k));
    remember_in(&d, &k).unwrap();
    assert!(passed_in(&d, &k));
    assert!(!passed_in(&d, &key_of("abd", "2.0.0", "100 5")), "another adapter, driver or kernel");
    assert!(!passed_in(&d, &key_of("abc", "2.0.1", "100 5")), "another version");
    assert!(!passed_in(&d, &key_of("abc", "2.0.0", "101 5")), "another build");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn only_the_latest_passes_are_kept() {
    let d = dir("keep");
    for i in 0..12 {
        remember_in(&d, &format!("k{i}")).unwrap();
    }
    remember_in(&d, "k5").unwrap();
    assert!(!passed_in(&d, "k0") && !passed_in(&d, "k3"));
    assert!(passed_in(&d, "k4") && passed_in(&d, "k5") && passed_in(&d, "k11"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_damaged_file_counts_as_no_pass_and_is_replaced() {
    let d = dir("damaged");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("tracer-check.json"), "{not json").unwrap();
    assert!(!passed_in(&d, "k"));
    remember_in(&d, "k").unwrap();
    assert!(passed_in(&d, "k"));
    let _ = std::fs::remove_dir_all(&d);
}
