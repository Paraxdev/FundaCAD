use gpui::PlatformInput;

use super::typed;

fn downs(text: &str) -> Vec<(String, Option<String>, bool)> {
    typed(text)
        .into_iter()
        .filter_map(|e| match e {
            PlatformInput::KeyDown(e) => Some((e.keystroke.key, e.keystroke.key_char, e.keystroke.modifiers.shift)),
            _ => None,
        })
        .collect()
}

#[test]
fn text_without_a_field_becomes_keys() {
    let own = |k: &str, t: &str, s| (k.to_owned(), Some(t.to_owned()), s);
    assert_eq!(
        downs("1.5\n"),
        [own("1", "1", false), own(".", ".", false), own("5", "5", false), own("enter", "\n", false)]
    );
    assert_eq!(downs("L "), [own("l", "L", true), own("space", " ", false)]);
}

#[test]
fn every_key_that_goes_down_comes_up() {
    let events = typed("ab");
    assert_eq!(events.len(), 4);
    assert!(matches!(events[1], PlatformInput::KeyUp(_)));
}
