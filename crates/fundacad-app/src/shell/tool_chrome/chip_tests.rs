use super::{head, keys};
use crate::shell::tool_chrome::ToolChrome;

#[test]
fn the_chip_shows_the_start_key_then_esc() {
    let c = ToolChrome::new("Extrude").key(Some("E"));
    assert_eq!(keys(&c), "E Esc");
    assert_eq!(keys(&ToolChrome::new("Loft")), "Esc");
}

#[test]
fn the_head_is_the_lit_running_tool_button() {
    let b = head(&ToolChrome::new("Fillet").key(Some("F")), "fillet");
    assert_eq!(
        (b.id.as_ref(), b.label.as_ref(), b.keys.as_deref(), b.lit),
        ("running-tool", "Fillet", Some("F Esc"), true)
    );
}
