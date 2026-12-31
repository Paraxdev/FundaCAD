use super::{key, modifiers, named};

const NUM_LOCK: u32 = 0x20_0000;
const SHIFT: u32 = 0x1;

fn typed(name: &str, text: &str) -> Option<(String, Option<String>)> {
    Some((name.to_owned(), Some(text.to_owned())))
}

#[test]
fn a_keypad_types_its_digits_under_num_lock() {
    let two = |meta: u32| (meta & NUM_LOCK != 0).then_some('2');
    assert_eq!(key(146, NUM_LOCK, two), typed("2", "2"));
    assert_eq!(key(146, 0, two), None, "the system turns it into an arrow");
    assert_eq!(key(157, NUM_LOCK, |_| Some('+')), typed("+", "+"));
}

#[test]
fn a_key_goes_by_its_plain_name_and_types_what_is_held_with_it() {
    let q = |meta: u32| Some(if meta & SHIFT != 0 { 'Q' } else { 'q' });
    assert_eq!(key(45, SHIFT, q), typed("q", "Q"));
    assert_eq!(key(45, NUM_LOCK, q), typed("q", "q"));
    assert_eq!(key(29, SHIFT, |_| None), typed("a", "A"));
    assert_eq!(key(9, 0, |_| None), typed("2", "2"));
    assert_eq!(key(66, 0, |_| None), typed("enter", "\n"));
    assert_eq!(key(142, 0, |_| None), Some(("f12".to_owned(), None)));
    assert_eq!(key(4, 0, |_| None), None);
}

#[test]
fn the_keys_an_on_screen_keyboard_sends_have_names() {
    let names: Vec<_> = [19, 20, 21, 22, 61, 92, 93, 111, 122, 123].into_iter().filter_map(named).collect();
    assert_eq!(names, ["up", "down", "left", "right", "tab", "pageup", "pagedown", "escape", "home", "end"]);
    assert!(modifiers(SHIFT).shift && !modifiers(NUM_LOCK).modified());
}
