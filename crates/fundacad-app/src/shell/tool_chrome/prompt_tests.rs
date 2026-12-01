use super::{is_key, Prompt, Segment};

fn text(w: &str) -> Segment {
    Segment::Text(w.to_owned().into())
}

fn key(k: &str) -> Segment {
    Segment::Key(k.to_owned().into())
}

#[test]
fn a_clause_that_is_only_a_key_becomes_a_cap() {
    let p = Prompt::parse("Click a profile · Ctrl-click adds areas · Enter");
    assert_eq!(
        p.segments,
        vec![text("Click a profile"), Segment::Sep, text("Ctrl-click adds areas"), Segment::Sep, key("Enter")]
    );
}

#[test]
fn runs_fold_the_words_and_separators_and_keep_the_caps() {
    let p = Prompt::parse("Drag an arrow · Enter · Esc");
    assert_eq!(p.runs(), vec![text("Drag an arrow · "), key("Enter"), text(" · "), key("Esc")]);
}

#[test]
fn the_builder_puts_the_separators_in() {
    let built = Prompt::default().text("Click an edge").key("Esc");
    assert_eq!(built, Prompt::parse("Click an edge · Esc"));
    assert_eq!(Prompt::default().key("Enter").key("Esc").runs(), vec![key("Enter"), text(" · "), key("Esc")]);
}

#[test]
fn words_that_name_a_key_inside_a_clause_stay_words() {
    let p = Prompt::parse("Step 5 · Shift for finer");
    assert_eq!(p.segments, vec![text("Step 5"), Segment::Sep, text("Shift for finer")]);
}

#[test]
fn keys_and_combos_are_recognised() {
    for k in ["Enter", "Esc", "Tab", "E", "Ctrl+Z", "Ctrl+Shift+Z", "F2", "Up"] {
        assert!(is_key(k), "{k}");
    }
    for w in ["", "Enter to commit", "F13", "click", "Ctrl+", "[ ]"] {
        assert!(!is_key(w), "{w}");
    }
}

#[test]
fn an_empty_line_is_an_empty_prompt() {
    assert!(Prompt::parse("").is_empty());
    assert!(Prompt::parse(" · ").is_empty());
}
