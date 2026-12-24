//! Mouse and keys, core input: which mouse button orbits and pans, and the radial menu. Its settings sit on
//! Preferences, Navigation.

pub mod table;

#[cfg(test)]
#[path = "table_tests.rs"]
mod table_tests;

use gpui::*;

use crate::i18n::{t, tr};
use crate::prefs::radial::{self, Drag};
use crate::theme::{Theme, FS_MICRO, FS_SMALL, S_1, S_2, W_SEMIBOLD};
use crate::ui::text;
use table::{Button, Does, Mods, Preset, Taken};

const PRESET_KEY: &str = "navigationPreset";

pub fn preset() -> Preset {
    Preset::parse(crate::settings::read::<String>(PRESET_KEY).as_deref())
}

/// Writes the preset and the radial switch without a window, for the move off the Navigation plugin.
pub fn keep_behaviour(p: Preset, radial_on: bool) {
    crate::settings::write(PRESET_KEY, &p.id());
    radial::write_on(radial_on);
}

fn set_preset(p: Preset, cx: &mut App) {
    crate::settings::write(PRESET_KEY, &p.id());
    cx.refresh_windows();
}

/// The mouse table in use, the preset with the radial trigger when that is on.
pub fn binds() -> Vec<table::Bind> {
    table::table_for(preset(), radial::on(), radial::drag()).0
}

/// What a press of `button` with these modifiers does in the view.
pub fn press(button: MouseButton, m: &Modifiers) -> Option<Does> {
    let button = match button {
        MouseButton::Left => Button::Left,
        MouseButton::Right => Button::Right,
        MouseButton::Middle => Button::Middle,
        _ => return None,
    };
    table::lookup(&binds(), button, Mods { shift: m.shift, ctrl: m.control || m.platform, alt: m.alt })
}

fn taken_text(k: Taken) -> String {
    let gesture = tr!("navigation.binding.gesture", button = k.button, kind = "drag");
    tr!("navigation.radial.taken", gesture = gesture, action = k.action)
}

fn caption(t_: &Theme, s: String) -> AnyElement {
    text(t_, FS_MICRO).text_color(t_.text_mute).child(s).into_any_element()
}

fn group(t_: &Theme, title: String, body: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(S_1))
        .child(text(t_, FS_SMALL).font_weight(W_SEMIBOLD).child(title))
        .children(body)
        .into_any_element()
}

/// The button preset and the radial menu, on Preferences, Navigation.
pub fn section(t_: &Theme) -> AnyElement {
    let now = preset();
    let presets = Preset::ALL.map(|p| {
        crate::prefs::chip(t_, ("nav-preset", p as usize), t(p.label()), p == now)
            .on_click(move |_, _, cx| set_preset(p, cx))
            .into_any_element()
    });
    let mut body = vec![group(
        t_,
        t("navigation.setting.preset"),
        vec![crate::prefs::row(presets), caption(t_, t("navigation.setting.presetHint"))],
    )];
    let on = radial::on();
    let mut ring = vec![
        crate::prefs::checkbox(t_, "nav-radial", t("navigation.setting.radial"), on)
            .on_click(move |_, _, cx| radial::set_on(!on, cx))
            .into_any_element(),
        caption(t_, tr!("navigation.setting.radialHint", key = "W")),
    ];
    if on {
        let drag = radial::drag();
        let chips = Drag::ALL.map(|d| {
            crate::prefs::chip(t_, ("nav-radial-drag", d as usize), t(d.label()), d == drag)
                .on_click(move |_, _, cx| radial::set_drag(d, cx))
                .into_any_element()
        });
        ring.push(text(t_, FS_SMALL).child(t("navigation.setting.radialDrag")).into_any_element());
        ring.push(crate::prefs::row(chips));
        if let (_, Some(k)) = table::table_for(now, true, drag) {
            ring.push(text(t_, FS_MICRO).text_color(t_.warn).child(taken_text(k)).into_any_element());
        }
    }
    body.push(group(t_, t("navigation.group.radial"), ring));
    div().flex().flex_col().gap(px(S_2 * 2.)).children(body).into_any_element()
}
