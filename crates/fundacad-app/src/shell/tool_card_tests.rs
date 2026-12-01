use gpui::KeyContext;

use super::typed_elsewhere;

#[test]
fn a_dialog_or_a_field_keeps_enter_and_tab_from_the_running_tool() {
    let ctx = |s: &str| KeyContext::parse(s).unwrap();
    assert!(!typed_elsewhere(&[ctx("Workspace"), ctx("Viewport")]));
    assert!(typed_elsewhere(&[ctx("Workspace"), ctx("Modal")]));
    assert!(typed_elsewhere(&[ctx("Palette"), ctx("Input")]));
}
