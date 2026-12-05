use super::*;

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fc2-envlib-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn env(hash: &str) -> DocEnv {
    DocEnv { hash: hash.into(), name: "sky.hdr".into(), turn: 30.0, exposure: 0.5, saved: None }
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
