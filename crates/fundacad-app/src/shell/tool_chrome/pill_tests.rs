use super::{entrance_id, prompt_clear, set_top};
use crate::shell::tool_chrome::ToolChrome;

#[test]
fn toasts_clear_the_pill_by_a_float_gap_and_drop_back_when_it_goes() {
    assert!(set_top(Some(800.)));
    assert!(!set_top(Some(800.)));
    assert_eq!(prompt_clear(900.), 112.);
    assert!(set_top(None));
    assert_eq!(prompt_clear(900.), 0.);
}

#[test]
fn the_pill_eases_in_again_on_a_new_tool_and_holds_still_while_its_line_changes() {
    let start = ToolChrome::new("Extrude").key(Some("E")).prompt("Click a profile · Enter");
    let step = ToolChrome::new("Extrude").key(Some("E")).prompt("Drag the distance · Enter");
    let other = ToolChrome::new("Revolve").key(Some("R")).prompt("Click a profile · Enter");
    let bare = ToolChrome::new("Extrude").key(Some("E"));
    assert_eq!(entrance_id(&step), entrance_id(&start));
    assert_eq!(entrance_id(&bare), entrance_id(&start));
    assert_ne!(entrance_id(&other), entrance_id(&start));
}
