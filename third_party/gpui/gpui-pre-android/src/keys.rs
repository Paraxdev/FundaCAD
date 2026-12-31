// Modified by FundaCAD: adapted from pgpui-platform-android 0.3.0-pled.2 to NativeActivity and gpui-pre.
//! Keys of a keyboard with keys. What the on screen keyboard types comes through `java` and `text`.

use android_activity::AndroidApp;
use android_activity::input::{KeyAction, KeyEvent, KeyMapChar, Keycode, MetaState};
use gpui::{KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, PlatformInput};

use crate::names;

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
    let layout = |meta| layout_char(app, event, MetaState(meta));
    let (key, key_char) = names::key(u32::from(event.key_code()), event.meta_state().0, layout)?;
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
