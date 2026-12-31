//! What GPUI calls Android's key codes and what they type.

#[cfg(test)]
#[path = "names_tests.rs"]
mod tests;

const KEYCODE_0: u32 = 7;
const KEYCODE_A: u32 = 29;
const KEYCODE_F1: u32 = 131;

const SHIFT: u32 = 0x1;
const ALT: u32 = 0x2;
const CTRL: u32 = 0x1000;

/// The keys that move, close or remove and type nothing.
pub(crate) fn named(code: u32) -> Option<&'static str> {
    Some(match code {
        19 => "up",
        20 => "down",
        21 => "left",
        22 => "right",
        61 => "tab",
        67 => "backspace",
        92 => "pageup",
        93 => "pagedown",
        111 => "escape",
        112 => "delete",
        122 => "home",
        123 => "end",
        124 => "insert",
        _ => return None,
    })
}

pub(crate) fn modifiers(meta: u32) -> gpui::Modifiers {
    gpui::Modifiers { shift: meta & SHIFT != 0, alt: meta & ALT != 0, control: meta & CTRL != 0, ..Default::default() }
}

/// The name of a key and what it types while `meta` is held. `layout` is what the keyboard's own layout has on it with
/// the given keys held.
pub(crate) fn key(code: u32, meta: u32, layout: impl Fn(u32) -> Option<char>) -> Option<(String, Option<String>)> {
    match code {
        66 | 160 => return Some(("enter".into(), Some("\n".into()))),
        61 => return Some(("tab".into(), Some("\t".into()))),
        62 => return Some(("space".into(), Some(" ".into()))),
        _ => {}
    }
    if let Some(name) = named(code) {
        return Some((name.into(), None));
    }
    if (KEYCODE_F1..KEYCODE_F1 + 12).contains(&code) {
        return Some((format!("f{}", code - KEYCODE_F1 + 1), None));
    }
    let typed = layout(meta);
    // The digits of a keypad are on it only under num lock. Without it the system sends the arrows instead.
    if let Some(plain) = layout(0).or(typed) {
        return Some((plain.to_lowercase().collect(), Some(typed.unwrap_or(plain).to_string())));
    }
    if (KEYCODE_A..KEYCODE_A + 26).contains(&code) {
        let letter = char::from(b'a' + (code - KEYCODE_A) as u8);
        let text = if meta & SHIFT != 0 { letter.to_ascii_uppercase() } else { letter };
        return Some((letter.to_string(), Some(text.to_string())));
    }
    (KEYCODE_0..KEYCODE_0 + 10).contains(&code).then(|| {
        let digit = char::from(b'0' + (code - KEYCODE_0) as u8).to_string();
        (digit.clone(), Some(digit))
    })
}
