use super::{Prompt, ToolChrome};

#[test]
fn a_line_given_as_the_prompt_is_parsed() {
    let c = ToolChrome::new("Hole").key(Some("H")).prompt("Click a flat face where the hole goes · Esc");
    assert_eq!(c.key.as_deref(), Some("H"));
    assert_eq!(c.prompt, Prompt::parse("Click a flat face where the hole goes · Esc"));
    assert_eq!(c.prompt.line(), "Click a flat face where the hole goes · Esc");
}

#[test]
fn a_tool_without_a_start_key_has_none() {
    let none: Option<&str> = None;
    assert_eq!(ToolChrome::new("Loft").key(none).key, None);
}

#[test]
fn a_shown_chrome_stays_until_cleared() {
    let cx = gpui::TestAppContext::single();
    cx.update(|cx| {
        super::show(cx, ToolChrome::new("Line").key(Some("L")).prompt("Click the start point · Esc"));
        assert_eq!(super::shown(cx).map(|c| c.name.as_ref()), Some("Line"));
        super::clear(cx);
        assert_eq!(super::shown(cx), None);
    });
}
