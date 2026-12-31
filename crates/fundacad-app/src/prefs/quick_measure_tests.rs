use super::*;

#[gpui::test]
fn it_is_on_until_switched_off_and_stays_off(cx: &mut gpui::TestAppContext) {
    assert!(on());
    cx.update(|cx| set(false, cx));
    put(true);
    apply();
    assert!(!on(), "the stored choice is read back");
    cx.update(|cx| set(true, cx));
}
