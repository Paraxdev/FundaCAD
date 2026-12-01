use super::{Prompt, Segment, ToolChrome};

#[test]
fn a_line_given_as_the_prompt_is_parsed() {
    let c = ToolChrome::new("Hole").key(Some("H")).prompt("Click a flat face where the hole goes · Esc");
    assert_eq!(c.key.as_deref(), Some("H"));
    assert_eq!(c.prompt, Prompt::default().text("Click a flat face where the hole goes").key("Esc"));
    assert_eq!(c.prompt.segments.last(), Some(&Segment::Key("Esc".into())));
}

#[test]
fn a_tool_without_a_start_key_has_none() {
    let none: Option<&str> = None;
    assert_eq!(ToolChrome::new("Loft").key(none).key, None);
}
