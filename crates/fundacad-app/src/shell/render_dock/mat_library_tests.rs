use super::{export_name, import_said, next_picks, only, problem_text, worn_among, Problem, Rows};
use std::collections::HashMap;
use std::path::Path;

fn order() -> Vec<String> {
    ["a", "b", "c", "d"].map(String::from).to_vec()
}

#[test]
fn a_plain_click_picks_one_and_a_second_puts_it_down() {
    let one = next_picks(&Rows::default(), &order(), "b", false, false);
    assert_eq!(one, only("b"));
    assert_eq!(next_picks(&one, &order(), "b", false, false), Rows::default());
    assert_eq!(next_picks(&one, &order(), "c", false, false), only("c"));
}

#[test]
fn ctrl_adds_and_drops_and_shift_takes_the_run_from_the_anchor() {
    let one = only("b");
    let two = next_picks(&one, &order(), "d", true, false);
    assert_eq!(two.keys, ["b", "d"]);
    assert_eq!(next_picks(&two, &order(), "d", true, false).keys, ["b"]);
    let run = next_picks(&one, &order(), "d", false, true);
    assert_eq!(run.keys, ["b", "c", "d"]);
    assert_eq!(run.anchor.as_deref(), Some("b"));
}

#[test]
fn only_the_worn_ones_are_asked_about_and_taken_off() {
    let usage: HashMap<String, (usize, usize)> = [("a".to_string(), (2, 0)), ("c".to_string(), (0, 1))].into();
    assert_eq!(worn_among(&usage, &order()), ["a", "c"]);
    assert!(worn_among(&usage, &["b".to_string()]).is_empty());
}

#[test]
fn the_file_is_offered_under_the_documents_name() {
    assert_eq!(export_name(Some(Path::new("C:/parts/Bracket.funda")), "Material library"), "Bracket.fcmat.json");
    assert_eq!(export_name(None, "Material library"), "Material library.fcmat.json");
}

#[test]
fn an_import_says_what_it_added_and_why_it_skipped() {
    let (said, failed) = import_said(2, 1, None);
    assert!(!failed);
    assert!(said.contains('2') && said.contains('1'), "{said}");
    let skipped = Problem::Skipped { dropped: 1, total: 4 };
    let (said, _) = import_said(3, 0, Some(&skipped));
    assert!(said.contains(&problem_text(&skipped)), "{said}");
    let (said, failed) = import_said(0, 0, Some(&Problem::NotJson));
    assert!(failed);
    assert!(said.contains(&problem_text(&Problem::NotJson)), "{said}");
    assert!(problem_text(&Problem::NoList).contains("{\"materials\": [...]}"));
}
