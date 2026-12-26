use super::checked::{key_of, passed_in, remember_in, OWN_BVH, PASSED};

fn dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("fundacad-app-test-{}-checked-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

#[test]
fn a_remembered_pass_holds_only_for_its_own_key() {
    let d = dir("own");
    let k = key_of("abc", "2.0.0", "100 5");
    assert!(!passed_in(&d, &k, PASSED));
    remember_in(&d, &k, PASSED).unwrap();
    assert!(passed_in(&d, &k, PASSED));
    assert!(!passed_in(&d, &key_of("abd", "2.0.0", "100 5"), PASSED), "another adapter, driver or kernel");
    assert!(!passed_in(&d, &key_of("abc", "2.0.1", "100 5"), PASSED), "another version");
    assert!(!passed_in(&d, &key_of("abc", "2.0.0", "101 5"), PASSED), "another build");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn only_the_latest_passes_are_kept() {
    let d = dir("keep");
    for i in 0..12 {
        remember_in(&d, &format!("k{i}"), PASSED).unwrap();
    }
    remember_in(&d, "k5", PASSED).unwrap();
    assert!(!passed_in(&d, "k0", PASSED) && !passed_in(&d, "k3", PASSED));
    assert!(passed_in(&d, "k4", PASSED) && passed_in(&d, "k5", PASSED) && passed_in(&d, "k11", PASSED));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_damaged_file_counts_as_no_pass_and_is_replaced() {
    let d = dir("damaged");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("tracer-check.json"), "{not json").unwrap();
    assert!(!passed_in(&d, "k", PASSED));
    remember_in(&d, "k", PASSED).unwrap();
    assert!(passed_in(&d, "k", PASSED));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn the_cards_with_an_own_bvh_are_a_list_of_their_own_beside_an_older_file() {
    let d = dir("lists");
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("tracer-check.json"), r#"{"passed":["old"]}"#).unwrap();
    remember_in(&d, "card", OWN_BVH).unwrap();
    assert!(passed_in(&d, "old", PASSED) && passed_in(&d, "card", OWN_BVH));
    assert!(!passed_in(&d, "card", PASSED) && !passed_in(&d, "old", OWN_BVH));
    let _ = std::fs::remove_dir_all(&d);
}
