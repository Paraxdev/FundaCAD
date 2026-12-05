use std::ffi::OsString;
use std::path::PathBuf;

use serde_json::json;

use super::{dir_from, plain_language, Store, FILE};

pub(crate) fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fundacad-app-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_env_folder_is_preferred_over_the_os_one() {
    let os = Some(PathBuf::from("C:/os/config"));
    assert_eq!(
        dir_from(Some(OsString::from("D:/elsewhere")), false, None, os.clone()),
        Some(PathBuf::from("D:/elsewhere"))
    );
    assert_eq!(dir_from(None, false, None, os.clone()), Some(PathBuf::from("C:/os/config/FundaCAD 2")));
    assert_eq!(dir_from(Some(OsString::new()), false, None, os), Some(PathBuf::from("C:/os/config/FundaCAD 2")));
    assert_eq!(dir_from(None, false, None, None), None);
}

#[test]
fn a_portable_folder_beats_the_os_one_and_loses_to_the_env() {
    let os = Some(PathBuf::from("C:/os/config"));
    let portable = Some(PathBuf::from("D:/usb/FundaCAD/data/config"));
    assert_eq!(dir_from(None, false, portable.clone(), os.clone()), portable);
    let env = Some(OsString::from("D:/elsewhere"));
    assert_eq!(dir_from(env, false, portable, os), Some(PathBuf::from("D:/elsewhere")));
}

#[test]
fn a_shot_run_never_reaches_the_os_folder() {
    let os = Some(PathBuf::from("E:/roaming/cfg"));
    let throwaway = std::env::temp_dir().join(format!("fundacad-shot-{}", std::process::id()));
    assert_eq!(dir_from(None, true, None, os.clone()), Some(throwaway.clone()));
    assert_eq!(dir_from(Some(OsString::new()), true, None, os.clone()), Some(throwaway.clone()));
    assert_eq!(dir_from(None, true, None, None), Some(throwaway));
    assert_eq!(dir_from(Some(OsString::from("F:/agent/cfg")), true, None, os), Some(PathBuf::from("F:/agent/cfg")));
}

#[test]
fn values_survive_a_reload_and_unknown_keys_are_kept() {
    let dir = temp_dir("roundtrip");
    std::fs::write(dir.join(FILE), r#"{"fromNewer": {"a": 7}}"#).unwrap();
    let mut store = Store::load(Some(&dir));
    store.set("recent", &vec!["D:/a.funda".to_string(), "E:/b.funda".to_string()]).unwrap();
    store.set("count", &-3.25).unwrap();

    let again = Store::load(Some(&dir));
    assert_eq!(again.get::<Vec<String>>("recent"), Some(vec!["D:/a.funda".into(), "E:/b.funda".into()]));
    assert_eq!(again.get::<f64>("count"), Some(-3.25));
    assert_eq!(again.get::<serde_json::Value>("fromNewer"), Some(json!({"a": 7})));
    assert_eq!(again.get::<String>("count"), None);
    assert_eq!(again.get::<f64>("missing"), None);
    assert!(!dir.join("settings.json.tmp").exists());
}

#[test]
fn a_missing_file_is_empty_and_a_bad_one_is_moved_aside() {
    let dir = temp_dir("bad");
    assert_eq!(Store::load(Some(&dir)).values.len(), 0);

    std::fs::write(dir.join(FILE), "[1, 2").unwrap();
    let mut store = Store::load(Some(&dir));
    assert_eq!(store.values.len(), 0);
    assert_eq!(std::fs::read_to_string(dir.join("settings.json.bad")).unwrap(), "[1, 2");
    store.set("k", &1).unwrap();
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), "{\n  \"k\": 1\n}");
}

#[test]
fn a_store_without_a_folder_keeps_values_in_memory() {
    let mut store = Store::load(None);
    store.set("k", &"v").unwrap();
    assert_eq!(store.get::<String>("k"), Some("v".into()));
}

#[test]
fn a_file_with_a_byte_order_mark_still_reads() {
    let dir = temp_dir("bom");
    std::fs::write(dir.join(FILE), "\u{feff}{\"zoom\": 1.75, \"name\": \"Lid\"}").unwrap();
    let store = Store::load(Some(&dir));
    assert_eq!((store.get::<f64>("zoom"), store.get::<String>("name")), (Some(1.75), Some("Lid".into())));
    assert!(!dir.join("settings.json.bad").exists());
}

#[test]
fn a_file_that_cannot_be_read_is_never_written_over() {
    let dir = temp_dir("unreadable");
    let utf16: Vec<u8> = [0xff, 0xfe, b'{', 0, b'}', 0].to_vec();
    std::fs::write(dir.join(FILE), &utf16).unwrap();
    let mut store = Store::load(Some(&dir));
    assert_eq!((store.path.clone(), store.values.len()), (None, 0));
    store.set("recentFiles", &vec!["D:/a.funda"]).unwrap();
    assert_eq!(std::fs::read(dir.join(FILE)).unwrap(), utf16);
    assert!(!dir.join("settings.json.bad").exists());
}

#[test]
fn safe_mode_keeps_only_a_plain_language_and_never_writes() {
    let dir = temp_dir("safe");
    let text = r#"{"language": "de", "recent": ["D:/a.funda"], "theme": "x"}"#;
    std::fs::write(dir.join(FILE), text).unwrap();
    let mut store = Store::safe(Some(&dir));
    assert_eq!(store.get::<String>("language").as_deref(), Some("de"));
    assert_eq!(store.get::<Vec<String>>("recent"), None);
    store.set("language", &"fr").unwrap();
    assert_eq!(store.get::<String>("language").as_deref(), Some("fr"));
    assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), text);
}

#[test]
fn safe_mode_drops_an_own_file_language_and_leaves_a_bad_file_alone() {
    let dir = temp_dir("safe-own");
    std::fs::write(dir.join(FILE), r#"{"language": "own:../x"}"#).unwrap();
    assert_eq!(Store::safe(Some(&dir)).get::<String>("language"), None);
    std::fs::write(dir.join(FILE), "not json").unwrap();
    assert_eq!(Store::safe(Some(&dir)).get::<String>("language"), None);
    assert!(dir.join(FILE).exists());
    assert!(!dir.join(format!("{FILE}.bad")).exists());
    assert_eq!(Store::safe(None).get::<String>("language"), None);
}

#[test]
fn a_plain_language_is_system_or_a_code() {
    for ok in ["system", "de", "fil", "zh-CN", "es-419"] {
        assert!(plain_language(ok), "{ok}");
    }
    for bad in ["", "pseudo", "DE", "de-cn", "de-CN-x", "de_CN", "es-41", "../de"] {
        assert!(!plain_language(bad), "{bad}");
    }
}
