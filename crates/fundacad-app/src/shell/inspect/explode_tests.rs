use gpui::TestAppContext;

use super::explode;
use crate::overlay;
use crate::viewport::explode::tests::shown;
use crate::viewport::inspecting::Card;
use crate::viewport::section_tool::tests::mounted;

#[gpui::test]
fn explode_view_with_one_body_says_what_it_needs(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    cx.update(|_, cx| explode(&v, cx));
    assert_eq!(cx.update(|_, cx| overlay::toasts(cx)), ["Explode view needs at least two visible bodies"]);
}

#[gpui::test]
fn a_second_run_of_explode_view_puts_the_parts_back(app: &mut TestAppContext) {
    let (v, cx) = shown(app);
    cx.update(|_, cx| {
        explode(&v, cx);
        assert!(v.read(cx).exploded().is_some());
        assert_eq!(v.read(cx).inspecting().card, Some(Card::Explode));
        explode(&v, cx);
        assert!(v.read(cx).exploded().is_none() && v.read(cx).inspecting().card.is_none());
    });
}
