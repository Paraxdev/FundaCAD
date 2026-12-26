//! What the on screen keyboard does, as text for the focused field or as keys when no field has the focus.

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;

use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, PlatformInput};

/// One step of the keyboard, in the order it made them.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) enum Edit {
    Commit(String),
    Compose(String),
    Settle,
    Delete { before: usize, after: usize },
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn key(name: &str, text: Option<&str>, shift: bool) -> [PlatformInput; 2] {
    let keystroke = Keystroke {
        modifiers: Modifiers { shift, ..Default::default() },
        key: name.into(),
        key_char: text.map(Into::into),
    };
    let down = KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false };
    [PlatformInput::KeyDown(down), PlatformInput::KeyUp(KeyUpEvent { keystroke })]
}

/// The keys that would have typed `text` on a keyboard with keys.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn typed(text: &str) -> Vec<PlatformInput> {
    text.chars()
        .flat_map(|c| match c {
            '\n' => key("enter", Some("\n"), false),
            '\t' => key("tab", Some("\t"), false),
            ' ' => key("space", Some(" "), false),
            c => {
                let lower: String = c.to_lowercase().collect();
                key(&lower, Some(c.encode_utf8(&mut [0; 4])), c.is_uppercase())
            }
        })
        .collect()
}
