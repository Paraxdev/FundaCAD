use super::{prompt_clear, set_top};

#[test]
fn toasts_clear_the_pill_by_a_float_gap_and_drop_back_when_it_goes() {
    assert!(set_top(Some(800.)));
    assert!(!set_top(Some(800.)));
    assert_eq!(prompt_clear(900.), 112.);
    assert!(set_top(None));
    assert_eq!(prompt_clear(900.), 0.);
}
