use super::{Prompt, Segment};

fn text(w: &str) -> Segment {
    Segment::Text(w.to_owned().into())
}

#[test]
fn every_clause_stays_words_as_fundacad_1_writes_the_line_plain() {
    let p = Prompt::parse("Click a profile · Ctrl-click adds areas · Enter · Esc");
    assert_eq!(
        p.segments,
        vec![
            text("Click a profile"),
            Segment::Sep,
            text("Ctrl-click adds areas"),
            Segment::Sep,
            text("Enter"),
            Segment::Sep,
            text("Esc")
        ]
    );
    assert_eq!(p.line(), "Click a profile · Ctrl-click adds areas · Enter · Esc");
}

#[test]
fn a_built_key_is_written_as_its_name() {
    let built = Prompt::default().text("Click an edge").key("Enter").key("Esc");
    assert_eq!(built.line(), "Click an edge · Enter · Esc");
    assert_eq!(built.line(), Prompt::parse("Click an edge · Enter · Esc").line());
}

#[test]
fn a_forced_separator_is_not_doubled() {
    let p = Prompt::default().text("Pick").sep().text("Esc");
    assert_eq!(p.line(), "Pick · Esc");
}

#[test]
fn an_empty_line_is_an_empty_prompt() {
    assert!(Prompt::parse("").is_empty());
    assert!(Prompt::parse(" · ").is_empty());
    assert_eq!(Prompt::default().line(), "");
}
