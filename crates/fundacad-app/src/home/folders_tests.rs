use std::path::{Path, PathBuf};

use super::folders::{
    added, folder_entries, folder_name, list_folder, list_folder_capped, readable, removed, HomeFolder, MAX,
};
use crate::files::recent::Recent;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fc2-home-folders-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_folder_is_added_once_and_up_to_the_limit() {
    let one = added(&[], Path::new("/work"), 1).unwrap();
    assert_eq!(one, [HomeFolder { path: "/work".into(), added_at: 1 }]);
    assert!(added(&one, Path::new("/work"), 2).is_none());
    let full: Vec<HomeFolder> = (0..MAX).map(|i| HomeFolder { path: format!("/f{i}").into(), added_at: 0 }).collect();
    assert!(added(&full, Path::new("/more"), 3).is_none());
    assert!(removed(&one, Path::new("/work")).is_empty());
    assert_eq!(removed(&one, Path::new("/other")), one);
}

#[test]
fn stored_folders_that_do_not_read_are_skipped() {
    let values = serde_json::json!([
        {"path": "/a", "addedAt": 1},
        {"path": "/a", "addedAt": 2},
        {"path": "", "addedAt": 3},
        {"path": "/b"},
        "junk",
        {"path": "/c", "addedAt": 4}
    ]);
    let list = readable(serde_json::from_value(values).unwrap());
    let paths: Vec<&Path> = list.iter().map(|f| f.path.as_path()).collect();
    assert_eq!(paths, [Path::new("/a"), Path::new("/c")]);
}

#[test]
fn a_folder_lists_its_documents_four_levels_down() {
    let dir = temp("list");
    let deep = dir.join("a/b/c/d");
    let deeper = deep.join("e");
    std::fs::create_dir_all(&deeper).unwrap();
    std::fs::create_dir_all(dir.join(".hidden")).unwrap();
    for f in [
        "top.funda",
        "skip.stl",
        "skip.json",
        "more.FUNDA.JSON",
        "a/b/c/d/four.FUNDA",
        "a/bin.fundab",
        "old.neocad",
        ".hidden/secret.funda",
    ] {
        std::fs::write(dir.join(f), "{}").unwrap();
    }
    std::fs::write(deeper.join("five.funda"), "{}").unwrap();
    let listing = list_folder(&dir).unwrap();
    let mut names: Vec<String> =
        listing.files.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    names.sort();
    assert_eq!(names, ["bin.fundab", "four.FUNDA", "more.FUNDA.JSON", "old.neocad", "top.funda"]);
    assert!(!listing.truncated);
    assert!(listing.files.iter().all(|(_, t)| t.is_some()));
    assert!(list_folder(&dir.join("gone")).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_folder_card_takes_the_open_time_of_a_recent_file() {
    let files = vec![(PathBuf::from("/w/a.funda"), Some(7)), (PathBuf::from("/w/b.funda"), None)];
    let recents = vec![Recent { path: "/w/b.funda".into(), opened_at: 9 }];
    let list = folder_entries(&files, &recents);
    assert_eq!((list[0].opened_at, list[0].edited_at), (None, Some(7)));
    assert_eq!(list[1].opened_at, Some(9));
    assert_eq!(list[1].name, "b");
}

#[test]
fn a_folder_is_named_by_its_last_part() {
    assert_eq!(folder_name(Path::new("/home/me/Brackets")), "Brackets");
    assert_eq!(folder_name(Path::new("/")), "/");
}

#[test]
fn a_cut_listing_keeps_the_shallow_documents_first() {
    let dir = temp("cap");
    std::fs::create_dir_all(dir.join("a/b")).unwrap();
    for f in ["a/b/deep.funda", "a/mid.funda", "z.funda", "b.funda"] {
        std::fs::write(dir.join(f), "{}").unwrap();
    }
    let listing = list_folder_capped(&dir, 3).unwrap();
    let names: Vec<String> =
        listing.files.iter().map(|(p, _)| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["b.funda", "z.funda", "mid.funda"]);
    assert!(listing.truncated);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn a_folder_differing_only_in_case_is_the_same_on_windows() {
    let one = added(&[], Path::new(r"C:\Work"), 1).unwrap();
    assert!(added(&one, Path::new(r"c:\work"), 2).is_none());
    assert!(removed(&one, Path::new(r"c:\WORK")).is_empty());
    let recents = vec![Recent { path: r"c:\work\a.funda".into(), opened_at: 9 }];
    let list = folder_entries(&[(PathBuf::from(r"C:\Work\a.funda"), None)], &recents);
    assert_eq!(list[0].opened_at, Some(9));
}
