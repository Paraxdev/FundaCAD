//! The person's own accent and selection color over the theme's, each as a card of swatches with a picker beside them.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::view::{checkbox, wide};
use crate::i18n::t;
use crate::motion;
use crate::settings;
use crate::theme::{self, Rgb, Theme};
use crate::ui::colour::{parse_hex, to_hex};
use crate::ui::colour_picker::ColourPicker;
use crate::ui::reach::reached;
use crate::ui::tokens::*;
use crate::ui::{compact, icon, prefs_card, tooltip, PrefsCard};

#[cfg(test)]
#[path = "own_color_tests.rs"]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Own {
    Accent,
    Select,
}

const SWATCHES: [(&str, u32); 9] = [
    ("items.importColors.red", 0xff4d6d),
    ("items.importColors.orange", 0xff8a3d),
    ("items.importColors.yellow", 0xf4c542),
    ("items.importColors.green", 0x17c99a),
    ("items.importColors.cyan", 0x5cd6ff),
    ("items.importColors.blue", 0x3fa9f5),
    ("prefs.color.lavender", 0x9a9ff0),
    ("items.importColors.purple", 0x9b6cff),
    ("items.importColors.pink", 0xff8fc8),
];
const SWATCH: f32 = 28.;

impl Own {
    pub fn key(self) -> &'static str {
        match self {
            Own::Accent => "accentColor",
            Own::Select => "selectionColor",
        }
    }

    pub fn stored(self) -> Option<u32> {
        parse_hex(&settings::read::<String>(self.key())?)
    }

    pub fn store(self, color: Option<u32>) {
        match color {
            Some(c) => settings::write(self.key(), &to_hex(c)),
            None => settings::remove(&[self.key()]),
        }
    }

    /// Shows `color`, None for the theme's, and stores it once `done`.
    pub fn set(self, color: Option<u32>, done: bool, cx: &mut App) {
        theme::update(cx, |s, _| match self {
            Own::Accent => s.accent = color,
            Own::Select => s.select = color,
        });
        if done {
            self.store(color);
        }
    }

    fn chosen(self, cx: &App) -> Option<u32> {
        let s = theme::state(cx).settings();
        match self {
            Own::Accent => s.accent,
            Own::Select => s.select,
        }
    }

    fn of_theme(self, cx: &App) -> u32 {
        let p = theme::state(cx).plain();
        match self {
            Own::Accent => p.accent.number(),
            Own::Select => p.select.map_or(crate::viewport::USUAL_SELECT, Rgb::number),
        }
    }

    fn id(self, part: &str) -> SharedString {
        format!("prefs-{}-{part}", if self == Own::Accent { "accent" } else { "selection" }).into()
    }
}

pub fn card(own: Own, t_: &Theme, cx: &App) -> AnyElement {
    let (title, hint) = match own {
        Own::Accent => ("prefs.accent.title", "prefs.accent.hint"),
        Own::Select => ("prefs.selection.title", "prefs.selection.hint"),
    };
    let (chosen, of_theme) = (own.chosen(cx), own.of_theme(cx));
    let follow = checkbox(t_, own.id("follow"), t("prefs.color.follow"), chosen.is_none())
        .on_click(move |_, _, cx| own.set(if chosen.is_none() { Some(of_theme) } else { None }, true, cx));
    let follow = named(own.id("follow"), follow);
    let shown = chosen.unwrap_or(of_theme);
    let picker = ColourPicker::new(own.id("custom"), shown)
        .swatch(SWATCH, SWATCH, R_SM)
        .on_change(move |rgb, done, cx| own.set(Some(rgb), done, cx));
    let row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(if compact::on() { compact::TARGET - SWATCH } else { S_2 }))
        .children(SWATCHES.map(|(name, color)| swatch(t_, own, name, color, chosen == Some(color))))
        .child(named(own.id("custom"), picker).ml(px(S_2)))
        .child(prefs_card::readout(t_, to_hex(shown)));
    wide(PrefsCard::new(own.id("card"), t(title)).control(follow).hint(t(hint)).child(row))
}

fn named(id: SharedString, el: impl IntoElement) -> Div {
    div().debug_selector(move || id.to_string()).child(el)
}

fn swatch(t_: &Theme, own: Own, name: &'static str, color: u32, on: bool) -> impl IntoElement {
    let id = own.id(name.rsplit('.').next().unwrap_or(name));
    let fill = Rgb::hex(color);
    let ink = if Rgb::BLACK.contrast(fill) > Rgb::WHITE.contrast(fill) { Rgb::BLACK } else { Rgb::WHITE };
    let (ring, hot) = (t_.text, t_.line_strong);
    let el = div()
        .id(id.clone())
        .size(px(SWATCH))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(R_PILL))
        .border_2()
        .cursor_pointer()
        .active(|s| s.opacity(0.8))
        .tooltip(tooltip::text(t(name)));
    let el = motion::hover(id.clone(), el, move |d, m| {
        let edge = if on { Hsla::from(ring) } else { motion::mix(Rgb::TRANSPARENT, hot, m.hover) };
        d.border_color(edge).child(
            div()
                .size(px(SWATCH - S_2))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(R_PILL))
                .bg(fill)
                .when(on, |d| d.child(icon("check", S_3, ink))),
        )
    });
    named(id.clone(), reached(id, el).on_click(move |_, _, cx| own.set(Some(color), true, cx)))
}
