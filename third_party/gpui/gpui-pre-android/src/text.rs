//! What the on screen keyboard does, as text for the focused field or as keys when no field has the focus.

#[cfg(test)]
#[path = "text_tests.rs"]
mod tests;

use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, PlatformInput};

use crate::names;

/// What `kind` of `GpuiActivity.onText` says, with a key's code and what is held with it in `before` and `after`.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn edit(kind: i32, text: String, before: i32, after: i32) -> Option<Edit> {
    let count = |n: i32| n.clamp(0, 1000) as usize;
    Some(match kind {
        0 => Edit::Commit(text),
        1 => Edit::Compose(text),
        2 => Edit::Settle,
        3 => Edit::Delete { before: count(before), after: count(after) },
        _ => Edit::Key { name: names::named(before as u32)?, modifiers: names::modifiers(after as u32) },
    })
}

/// One step of the keyboard, in the order it made them.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) enum Edit {
    Commit(String),
    Compose(String),
    Settle,
    Delete { before: usize, after: usize },
    Key { name: &'static str, modifiers: Modifiers },
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn key(name: &str, text: Option<&str>, modifiers: Modifiers) -> [PlatformInput; 2] {
    let keystroke = Keystroke { modifiers, key: name.into(), key_char: text.map(Into::into) };
    let down = KeyDownEvent { keystroke: keystroke.clone(), is_held: false, prefer_character_input: false };
    [PlatformInput::KeyDown(down), PlatformInput::KeyUp(KeyUpEvent { keystroke })]
}

/// The keys that would have typed `text` on a keyboard with keys.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) fn typed(text: &str) -> Vec<PlatformInput> {
    let plain = Modifiers::default();
    text.chars()
        .flat_map(|c| match c {
            '\n' => key("enter", Some("\n"), plain),
            '\t' => key("tab", Some("\t"), plain),
            ' ' => key("space", Some(" "), plain),
            c => {
                let lower: String = c.to_lowercase().collect();
                let shift = Modifiers { shift: c.is_uppercase(), ..plain };
                key(&lower, Some(c.encode_utf8(&mut [0; 4])), shift)
            }
        })
        .collect()
}
