use std::path::{Path, PathBuf};

use super::list::{display_name, filter, fold, folder_label, matches_query, recent_entries, sort, Entry, Sort};
use crate::files::recent::Recent;

fn entry(name: &str, opened: Option<u64>, edited: Option<u64>) -> Entry {
    Entry {
        path: PathBuf::from(format!("/work/{name}.funda")),
        name: name.into(),
        folder: "work".into(),
        opened_at: opened,
        edited_at: edited,
        missing: false,
    }
}

fn names(list: &[Entry]) -> Vec<&str> {
    list.iter().map(|e| e.name.as_str()).collect()
}

#[test]
fn a_card_names_the_file_and_its_last_two_folders() {
    let p = Path::new("/home/me/work/brackets/wall.funda");
    assert_eq!(display_name(p), "wall");
    assert_eq!(folder_label(p), "work/brackets");
    assert_eq!(folder_label(Path::new("/top/lone.funda")), "top");
    assert_eq!(folder_label(Path::new("lone.funda")), "");
    let iphone = Path::new("/var/mobile/Data/Application/C56F1C1E-A3D7-47A4-B37E-302A12345678");
    assert_eq!(folder_label(&iphone.join("Documents/wall.funda")), "Documents");
    assert_eq!(folder_label(&iphone.join("Documents/work/brackets/wall.funda")), "work/brackets");
    assert_eq!(display_name(Path::new("archive.v2.funda")), "archive.v2");
}

#[test]
fn the_query_matches_every_word_ignoring_case_and_accents() {
    assert!(matches_query("Équerre murale", "equerre"));
    assert!(matches_query("Wall bracket work", "BRACKET wall"));
    assert!(!matches_query("Wall bracket", "wall lid"));
    assert!(matches_query("anything", "   "));
    assert_eq!(fold("Ångström"), "angstrom");
    assert!(matches_query("Équerre", "e\u{301}querre"));
    assert!(matches_query("E\u{301}querre", "équerre"));
}

#[test]
fn the_filter_looks_at_the_name_and_the_folder() {
    let list = vec![entry("plate", None, None), entry("lid", None, None)];
    assert_eq!(names(&filter(list.clone(), "work lid")), ["lid"]);
    assert_eq!(names(&filter(list, "work")), ["plate", "lid"]);
}

#[test]
fn each_sort_orders_the_cards() {
    let list = vec![entry("b", Some(10), Some(30)), entry("a", Some(20), None), entry("C", Some(5), Some(40))];
    assert_eq!(names(&sort(list.clone(), Sort::Opened)), ["a", "b", "C"]);
    // An entry never edited falls back to its open time.
    assert_eq!(names(&sort(list.clone(), Sort::Edited)), ["C", "b", "a"]);
    assert_eq!(names(&sort(list, Sort::Name)), ["a", "b", "C"]);
}

#[test]
fn equal_times_fall_back_to_the_name() {
    let list = vec![entry("z", Some(1), None), entry("m", Some(1), None)];
    assert_eq!(names(&sort(list, Sort::Opened)), ["m", "z"]);
}

#[test]
fn the_sort_reads_back_from_its_id() {
    for s in Sort::ALL {
        assert_eq!(Sort::parse(Some(s.id())), s);
    }
    assert_eq!(Sort::parse(Some("size")), Sort::Opened);
    assert_eq!(Sort::parse(None), Sort::Opened);
    assert_eq!(Sort::Opened.in_folder(), Sort::Edited);
    assert_eq!(Sort::Name.in_folder(), Sort::Name);
}

#[test]
fn a_recent_file_that_does_not_stat_is_missing() {
    let recents = vec![
        Recent { path: PathBuf::from("/a/here.funda"), opened_at: 5 },
        Recent { path: PathBuf::from("/a/gone.funda"), opened_at: 9 },
    ];
    let list = recent_entries(&recents, |p| p.ends_with("here.funda").then_some(7));
    assert_eq!((list[0].edited_at, list[0].missing), (Some(7), false));
    assert_eq!((list[1].edited_at, list[1].missing), (None, true));
    assert_eq!(list[1].opened_at, Some(9));
}
