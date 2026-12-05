use super::session_file::*;
use std::path::PathBuf;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-live-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("sub").join(FILE)
}

#[test]
fn the_file_sits_where_fundacad_mcp_looks_unless_the_env_names_one() {
    let data = PathBuf::from("data");
    assert_eq!(path_from(None, data.clone()), data.join("dev.fundacad.app").join("session.json"));
    assert_eq!(path_from(Some(PathBuf::from("x.json")), data), PathBuf::from("x.json"));
}

#[test]
fn it_carries_the_keys_fundacad_mcp_reads() {
    let path = temp("keys");
    write(&path, 4321, "abc").unwrap();
    let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(v["port"], 4321);
    assert_eq!(v["token"], "abc");
    assert_eq!(v["pid"], std::process::id());
    assert!(v.get("exportDir").is_none());
    assert!(!path.with_extension("json.tmp").exists());
    let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn only_the_window_that_wrote_it_removes_it() {
    let path = temp("remove");
    write(&path, 1, "theirs").unwrap();
    assert!(!remove(&path, "ours"));
    assert!(path.is_file());
    assert!(remove(&path, "theirs"));
    assert!(!path.exists());
    assert!(!remove(&path, "theirs"));
    let _ = std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn tokens_are_long_hex_and_never_repeat() {
    let (a, b) = (mint_token().unwrap(), mint_token().unwrap());
    assert_eq!(a.len(), 64);
    assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a, b);
    assert_eq!(socket_url(9, &a), format!("ws://127.0.0.1:9/?token={a}"));
}
