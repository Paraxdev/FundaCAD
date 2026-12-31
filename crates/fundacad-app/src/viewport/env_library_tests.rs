use super::*;

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fc2-envlib-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn env(hash: &str) -> DocEnv {
    DocEnv { hash: hash.into(), name: "sky.hdr".into(), turn: 30.0, exposure: 0.5, saved: None, behind: None }
}

#[test]
fn a_name_already_taken_gets_a_number() {
    let s = |n: &str| Saved {
        name: n.into(),
        hash: "a".into(),
        file: "a.hdr".into(),
        turn: 0.0,
        exposure: 0.0,
        tint: (0, 0),
        was: Vec::new(),
    };
    let list = vec![s("Sky"), s("Sky 2")];
    assert_eq!(unique_name(&list, "sky"), "sky 3");
    assert_eq!(unique_name(&list, "Dune"), "Dune");
    assert_eq!(unique_name(&list, "  "), "Environment");
}

#[test]
fn saved_looks_round_trip_and_share_one_panorama() {
    let dir = scratch("save");
    let a = save(&dir, &env("0123456789abcdef0123456789abcdef"), b"#?RADIANCE", (1, 2)).unwrap();
    let b = save(&dir, &env("0123456789abcdef0123456789abcdef"), b"#?RADIANCE", (1, 2)).unwrap();
    assert_eq!((a.name.as_str(), b.name.as_str()), ("sky", "sky 2"));
    assert_eq!(read(&dir), vec![a.clone(), b.clone()]);
    assert!(a.is(&a.env()) && !b.is(&a.env()));
    assert_eq!(a.env().turn, 30.0);
    let file = file_of(&dir, &a.hash);
    remove(&dir, "sky").unwrap();
    assert!(file.is_file(), "sky 2 still uses the panorama");
    remove(&dir, "sky 2").unwrap();
    assert!(!file.is_file());
    assert!(read(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_damaged_list_is_moved_aside_and_its_panoramas_kept() {
    let dir = scratch("damaged");
    let a = save(&dir, &env("0123456789abcdef0123456789abcdef"), b"#?RADIANCE", (1, 2)).unwrap();
    std::fs::write(dir.join(LIST), b"{ not json").unwrap();
    assert!(read(&dir).is_empty());
    remove(&dir, "sky").unwrap();
    assert!(file_of(&dir, &a.hash).is_file());
    assert_eq!(std::fs::read(dir.join("library.json.bak")).unwrap(), b"{ not json");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_hash_that_is_not_one_never_names_a_file() {
    let dir = scratch("hash");
    assert!(save(&dir, &env("../../evil"), b"x", (0, 0)).is_err());
    let bad = Saved {
        name: "x".into(),
        hash: "../x".into(),
        file: "x".into(),
        turn: 0.0,
        exposure: 0.0,
        tint: (0, 0),
        was: Vec::new(),
    };
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(LIST), serde_json::to_vec(&vec![bad]).unwrap()).unwrap();
    assert!(read(&dir).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_renamed_look_keeps_its_place_and_the_documents_that_hold_its_old_name() {
    let dir = scratch("rename");
    let hash = "0123456789abcdef0123456789abcdef";
    let a = save(&dir, &env(hash), b"#?RADIANCE", (1, 2)).unwrap();
    let b = save(&dir, &env(hash), b"#?RADIANCE", (1, 2)).unwrap();
    assert_eq!(rename(&dir, "sky", " SKY 2 ").unwrap(), "SKY 2 2", "the other look has that name");
    assert_eq!(rename(&dir, "SKY 2 2", "Dawn").unwrap(), "Dawn");
    let list = read(&dir);
    assert_eq!(list.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Dawn", "sky 2"]);
    let from = |env: &DocEnv| of(&list, env).map(|s| s.name.clone());
    assert_eq!(from(&a.env()).as_deref(), Some("Dawn"));
    assert_eq!(from(&b.env()).as_deref(), Some("sky 2"));
    assert_eq!(from(&env(hash)), None);
    let again = save(&dir, &a.env(), b"#?RADIANCE", (1, 2)).unwrap();
    assert_eq!(of(&read(&dir), &a.env()), Some(&again), "a look that has the name now comes first");
    assert!(rename(&dir, "gone", "x").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}
