// Modified by FundaCAD: adapted from pgpui-platform-android 0.3.0-pled.2 to NativeActivity and gpui-pre.
//! Keys of a keyboard with keys. What the on screen keyboard types comes through `java` and `text`.

use android_activity::AndroidApp;
use android_activity::input::{KeyAction, KeyEvent, KeyMapChar, Keycode, MetaState};
use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, PlatformInput};

const KEYCODE_0: u32 = 7;
const KEYCODE_A: u32 = 29;
const KEYCODE_F1: u32 = 131;

/// The system's back key or gesture.
pub(crate) fn is_back(event: &KeyEvent<'_>) -> bool {
    event.key_code() == Keycode::Back
}

/// Translates a key event, or `None` for keys GPUI has no name for.
pub(crate) fn translate(app: &AndroidApp, event: &KeyEvent<'_>) -> Option<PlatformInput> {
    let mut modifiers = modifiers(event.meta_state());
    // AltGr counts as Alt here, but a key it gives a character of its own is typing.
    if event.meta_state().alt_right_on() && layout_char(app, event, event.meta_state()).is_some() {
        modifiers.alt = false;
        modifiers.control = false;
    }
    let (key, key_char) = key_name(app, event, modifiers.shift)?;
    let keystroke = Keystroke {
        modifiers,
        key,
        // A chord with control, alt or the platform key types nothing.
        key_char: (!modifiers.control && !modifiers.alt && !modifiers.platform).then_some(key_char).flatten(),
    };
    match event.action() {
        KeyAction::Down => Some(PlatformInput::KeyDown(KeyDownEvent {
            keystroke,
            is_held: event.repeat_count() > 0,
            prefer_character_input: false,
        })),
        KeyAction::Up => Some(PlatformInput::KeyUp(KeyUpEvent { keystroke })),
        _ => None,
    }
}

pub(crate) fn modifiers(meta: MetaState) -> Modifiers {
    Modifiers {
        control: meta.ctrl_on(),
        alt: meta.alt_on(),
        shift: meta.shift_on(),
        platform: meta.meta_on(),
        function: meta.function_on(),
    }
}

/// What the key types on the keyboard's own layout.
fn layout_char(app: &AndroidApp, event: &KeyEvent<'_>, meta: MetaState) -> Option<char> {
    let map = app.device_key_character_map(event.device_id()).ok()?;
    match map.get(event.key_code(), meta).ok()? {
        KeyMapChar::Unicode(c) if !c.is_control() => Some(c),
        _ => None,
    }
}

fn key_name(app: &AndroidApp, event: &KeyEvent<'_>, shift: bool) -> Option<(String, Option<String>)> {
    let named = |name: &str| Some((name.to_string(), None));
    let typed = |name: &str, text: &str| Some((name.to_string(), Some(text.to_string())));
    match event.key_code() {
        Keycode::Enter | Keycode::NumpadEnter => typed("enter", "\n"),
        Keycode::Tab => typed("tab", "\t"),
        Keycode::Space => typed("space", " "),
        Keycode::Del => named("backspace"),
        Keycode::ForwardDel => named("delete"),
        Keycode::Escape => named("escape"),
        Keycode::DpadUp => named("up"),
        Keycode::DpadDown => named("down"),
        Keycode::DpadLeft => named("left"),
        Keycode::DpadRight => named("right"),
        Keycode::MoveHome => named("home"),
        Keycode::MoveEnd => named("end"),
        Keycode::PageUp => named("pageup"),
        Keycode::PageDown => named("pagedown"),
        Keycode::Insert => named("insert"),
        other => {
            let raw = u32::from(other);
            if (KEYCODE_F1..KEYCODE_F1 + 12).contains(&raw) {
                return named(&format!("f{}", raw - KEYCODE_F1 + 1));
            }
            if let Some(plain) = layout_char(app, event, MetaState(0)) {
                let text = layout_char(app, event, event.meta_state()).unwrap_or(plain);
                return Some((plain.to_lowercase().collect(), Some(text.to_string())));
            }
            if (KEYCODE_A..KEYCODE_A + 26).contains(&raw) {
                let letter = char::from(b'a' + (raw - KEYCODE_A) as u8);
                let text = if shift { letter.to_ascii_uppercase() } else { letter };
                Some((letter.to_string(), Some(text.to_string())))
            } else if (KEYCODE_0..KEYCODE_0 + 10).contains(&raw) {
                let digit = char::from(b'0' + (raw - KEYCODE_0) as u8).to_string();
                Some((digit.clone(), Some(digit)))
            } else {
                None
            }
        }
    }
}
