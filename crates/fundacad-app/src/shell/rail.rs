use gpui::prelude::FluentBuilder as _;
use gpui::*;

use crate::motion::{self, mix};
use crate::theme::{line_of, Rgb, Theme, FLOAT_GAP, FS_BODY, FS_MICRO, MONO_FONT, RAIL_TILE, R_MD, W_SEMIBOLD};
use crate::ui::tokens::{RAIL_ICON, RAIL_ICON_COMPACT};
use crate::ui::{chip, icon, text, tile};

pub(crate) mod model;
mod sketch;

pub(super) const GAP: f32 = 6.;
pub(super) const SEP: f32 = 4.;
pub(super) const COMPACT_TILE: f32 = 32.;
pub(super) const COMPACT_GAP: f32 = 4.;
/// `.rail-list`'s room for the tile shadows, padded in and cancelled by a negative margin, as the list clips its box.
pub(super) const SHADOW_ROOM: f32 = 32.;

/// Smaller tiles once the full ones no longer fit the height, and a scrolling list once even the compact ones do not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fit {
    pub compact: bool,
    pub scrolls: bool,
}

/// The gap between two groups of tiles, over the list's own gap either side.
pub(super) const RAIL_GAP: f32 = 5.;
pub(super) const COMPACT_RAIL_GAP: f32 = 3.;

/// `rows` counts the list's buttons above the foot, `gaps` its group gaps, `foot` the foot's buttons.
pub(super) fn fit(height: f32, rows: usize, gaps: usize, foot: usize) -> Fit {
    let need = |tile: f32, gap: f32, split: f32| {
        let span = |n: usize| n as f32 * tile + n.saturating_sub(1) as f32 * gap;
        span(rows) + gaps as f32 * (split + gap) + gap + SEP + FLOAT_GAP + span(foot)
    };
    let compact = need(RAIL_TILE, GAP, RAIL_GAP) > height;
    Fit { compact, scrolls: compact && need(COMPACT_TILE, COMPACT_GAP, COMPACT_RAIL_GAP) > height }
}

/// A group gap: a short centred hairline in a little room of its own, upright between the tiles of a `flat` rail.
pub(super) fn gap(t: &Theme, compact: bool, flat: bool) -> Div {
    let (size, h) = if compact { (COMPACT_TILE, COMPACT_RAIL_GAP) } else { (RAIL_TILE, RAIL_GAP) };
    let turned = |d: Div, along: f32, across: f32| match flat {
        true => d.w(px(across)).h(px(along)),
        false => d.w(px(along)).h(px(across)),
    };
    let line = turned(div(), size * 0.4, 1.).rounded_full().bg(t.line);
    turned(div(), size, h).flex_none().flex().items_center().justify_center().child(line)
}

/// Whether a press lands on the rail or on a flyout tile, the gap between tiles counted in. The flyout's box is not
/// enough, a short column leaves empty space in it that must close the flyout.
pub(super) fn press_inside(
    rail: Option<Bounds<Pixels>>,
    tiles: impl IntoIterator<Item = Bounds<Pixels>>,
    at: Point<Pixels>,
) -> bool {
    rail.is_some_and(|b| b.contains(&at)) || tiles.into_iter().any(|b| b.dilate(px(GAP / 2.)).contains(&at))
}

/// The foot's labels stay English, inspect's foot_act matches on them.
pub(super) fn spoken(label: &str) -> SharedString {
    let key = match label {
        "Isolate" => "rail.isolate",
        "Section View" => "rail.sectionView",
        "Measure" => "tool.measure",
        "Construction" => "rail.construction",
        "Off" => "rail.off",
        "On" => "rail.on",
        other => return SharedString::from(other.to_owned()),
    };
    crate::i18n::t(key).into()
}

/// Whether the Isolate and Section View toggles are on.
#[derive(Clone, Copy, Default)]
pub(super) struct Foot {
    pub isolate: bool,
    pub section: bool,
}

impl Foot {
    /// A toggle's state by its label, None for an entry that is not a toggle.
    pub fn on(self, label: &str) -> Option<bool> {
        match label {
            "Isolate" => Some(self.isolate),
            "Section View" => Some(self.section),
            _ => None,
        }
    }
}

/// A glass tile and, while the rail is hovered, the pill with its name, keys and sub label.
pub(super) struct Button {
    pub id: SharedString,
    pub glyph: SharedString,
    pub label: SharedString,
    pub sub: Option<SharedString>,
    pub keys: Option<SharedString>,
    /// Active, holding, or its flyout is open.
    pub lit: bool,
    /// Has a flyout, marked by a corner triangle.
    pub menu: bool,
    /// No handler in this build yet.
    pub muted: bool,
    /// Keeps its pill and sub label at rest and on compact tiles, as the head's sketch name and selection count.
    pub keep_sub: bool,
}

pub(super) fn key_chips(t: &Theme, keys: &str) -> Div {
    let parts: Vec<String> = match keys {
        "+" => vec!["+".into()],
        k => k.split('+').filter(|p| !p.is_empty()).map(str::to_owned).collect(),
    };
    div().flex().gap(px(3.)).children(parts.into_iter().map(|k| {
        div()
            .h(px(16.))
            .px(px(4.))
            .rounded(px(R_MD))
            .squircle()
            .bg(t.field_bg)
            .font_family(MONO_FONT)
            .text_size(px(FS_MICRO))
            .line_height(px(16.))
            .font_weight(W_SEMIBOLD)
            .text_color(t.text_dim)
            .child(k)
    }))
}

impl Button {
    /// Its name, sub label and keys in one line, for where no pill has room.
    pub fn words(&self) -> String {
        let sub = self.sub.iter().map(|s| format!(", {s}"));
        let keys = self.keys.iter().map(|k| format!(" ({k})"));
        std::iter::once(self.label.to_string()).chain(sub).chain(keys).collect()
    }
}

/// `labels` shows the pill, a head button keeps it either way.
pub(super) fn button(t: &Theme, b: Button, compact: bool, labels: bool) -> Div {
    let size = if compact { COMPACT_TILE } else { RAIL_TILE };
    let corner = t.text_mute;
    let ink = match (b.lit, b.muted) {
        (true, _) => t.accent_hot,
        (false, true) => t.text_mute,
        _ => t.text,
    };
    let tile = tile(t, size)
        .relative()
        .child(icon(&b.glyph, if compact { RAIL_ICON_COMPACT } else { RAIL_ICON }, ink))
        .when(b.menu, |d| {
            d.child(
                canvas(
                    |_, _, _| {},
                    move |b, _, window, _| {
                        let (x, y) = (b.origin.x + b.size.width, b.origin.y + b.size.height);
                        let mut path = PathBuilder::fill();
                        path.move_to(point(x, y - px(5.)));
                        path.line_to(point(x, y));
                        path.line_to(point(x - px(5.), y));
                        path.close();
                        if let Ok(path) = path.build() {
                            window.paint_path(path, Hsla::from(corner));
                        }
                    },
                )
                .absolute()
                .right(px(3.))
                .bottom(px(3.))
                .size(px(5.)),
            )
        });
    let label_color = ink;
    // A fixed height keeps the column still while the hover labels come and go.
    let row = div().flex().items_center().gap(px(6.)).when(!b.keep_sub, |d| d.h(px(size))).child(rail_tile(
        t,
        b.id.clone(),
        b.lit,
        size,
        tile,
    ));
    if !labels && !b.keep_sub {
        return row;
    }
    let size = if compact { 12. } else { FS_BODY };
    let pill = chip(t)
        .min_h(px(if compact { 24. } else { 28. }))
        .px(px(if compact { 7. } else { 9. }))
        .py(px(if compact { 2. } else { 3. }))
        .flex()
        .flex_col()
        .justify_center()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(
                    text(t, size)
                        .font_weight(W_SEMIBOLD)
                        .line_height(line_of(size, 16. / size))
                        .whitespace_nowrap()
                        .text_color(label_color)
                        .child(b.label),
                )
                .when_some(b.keys.filter(|_| !crate::ui::compact::on()), |d, k| d.child(key_chips(t, &k))),
        )
        .when_some(b.sub, |d, sub| {
            d.child(
                text(t, FS_MICRO)
                    .line_height(line_of(FS_MICRO, 13. / FS_MICRO))
                    .whitespace_nowrap()
                    .text_color(t.text_mute)
                    .child(sub),
            )
        });
    let glide = ElementId::Name(format!("rail-label:{}", b.id).into());
    row.child(if b.keep_sub { pill.into_any_element() } else { motion::glass_in(glide, pill).into_any_element() })
}

/// `.rail-tile`'s transition: the hover wash and a 1px lift, the press shrinks it to 0.94, and the accent wash of an
/// open family or a toggle that is on.
fn rail_tile(t: &Theme, key: SharedString, lit: bool, full: f32, tile: Div) -> impl IntoElement {
    let (rest, accent, wash) = (t.float_tile_bg, t.accent_wash, t.hover_wash);
    let id = ElementId::Name(format!("rail-tile:{key}").into());
    motion::hover(id, tile, move |d, m| {
        let base = Rgb::from(mix(rest, accent, m.on));
        let size = full * (1. - 0.06 * m.press);
        d.bg(mix(base, motion::layer(wash, base), m.hover))
            .size(px(size))
            .m(px((full - size) / 2.))
            .top(px(-m.hover * (1. - m.press)))
    })
    .on(lit)
    .press()
}

#[cfg(test)]
mod sketch_tests;
#[cfg(test)]
#[path = "rail_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) fn glyphs() -> impl Iterator<Item = &'static str> {
    ["search", "close", "select-all", "offset", "isolate", "section", "measure", "printing/print", "sketch"]
        .into_iter()
        .chain(crate::ribbon::MODEL.iter().map(|g| g.glyph))
        .chain(sketch::tools().map(|t| t.glyph))
}
