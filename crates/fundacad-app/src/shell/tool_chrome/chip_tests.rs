use super::head;
use crate::shell::tool_chrome::ToolChrome;

#[test]
fn the_chip_shows_only_esc_as_fundacad_1s_running_tool_button() {
    let b = head(&ToolChrome::new("Fillet").key(Some("F")), "fillet");
    assert_eq!(
        (b.id.as_ref(), b.label.as_ref(), b.keys.as_deref(), b.lit),
        ("running-tool", "Fillet", Some("Esc"), true)
    );
}
