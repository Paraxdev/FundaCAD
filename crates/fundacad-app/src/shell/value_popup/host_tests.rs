use gpui::KeyContext;

use super::keys_reach;

fn stack(names: &[&str]) -> Vec<KeyContext> {
    names.iter().map(|n| KeyContext::parse(n).expect("a context")).collect()
}

#[test]
fn the_popup_takes_its_keys_from_the_view_and_from_its_own_field() {
    assert!(keys_reach(false, &stack(&["Shell", "Viewport"])));
    assert!(keys_reach(true, &stack(&["Shell", "Input"])));
}

#[test]
fn a_dialog_or_another_field_keeps_its_own_tab_enter_and_esc() {
    assert!(!keys_reach(false, &stack(&["Shell", crate::commands::MODAL])));
    assert!(!keys_reach(false, &stack(&["Shell", "Parameters", "Input"])));
}
