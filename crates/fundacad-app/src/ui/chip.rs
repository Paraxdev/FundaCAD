//! Small glass labels. [`Shape::Chip`] is FC1 `.section-chip` in _float.scss, [`Shape::Pill`] is `.rail-pill`, and
//! [`Shape::Badge`] is `.home-badge` in _home.scss, each under the _glass.scss finish. A [`Tone`] recolours the
//! text and edge for a status, as `.toast-error` and `.toast-warning` do.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::look::*;
use super::tokens::*;
use crate::theme::{ActiveTheme, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shape {
    #[default]
    Chip,
    Pill,
    Badge,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Accent,
    Ok,
    Warn,
    Error,
}

pub fn look(t: &Theme, shape: Shape, tone: Tone) -> Look {
    let mut l = Look::new(t);
    l.bg = t.float_bg;
    l.edge = t.float_line();
    l.edge_w = BORDER;
    l.squircle = true;
    l.shadow = glass_inset();
    l.shadow.extend(t.float_shadow.iter().cloned());
    l.weight = W_600;
    l.squircle = true;
    match shape {
        Shape::Chip => {
            l.pad = Pad(S_1, S_1, S_1, S_3);
            l.text = FS_12;
            l.radius = FLOAT_CHIP_RADIUS;
        }
        Shape::Pill => {
            l.pad = Pad::yx(RAIL_PILL_PAD.0, RAIL_PILL_PAD.1);
            l.min_h = Some(RAIL_PILL_MIN_H);
            l.text = FS_12_5;
            l.radius = FLOAT_CHIP_RADIUS;
        }
        Shape::Badge => {
            l.pad = Pad::yx(S_0, S_2);
            l.text = FS_10;
            l.radius = FLOAT_CHIP_RADIUS;
            l.shadow = glass_inset();
            l.shadow.extend(t.float_shadow.iter().cloned());
        }
    }
    let ink = match tone {
        Tone::Plain => None,
        Tone::Accent => Some(t.accent_hot),
        Tone::Ok => Some(t.ok),
        Tone::Warn => Some(t.warn),
        Tone::Error => Some(t.error),
    };
    if let Some(c) = ink {
        l.fg = c;
        l.edge = c.alpha(c.a * 0.55);
    }
    l
}

/// A glass label with an optional leading icon, drawn in the accent as `.section-chip svg` is.
#[derive(IntoElement)]
pub struct Chip {
    label: SharedString,
    shape: Shape,
    tone: Tone,
    icon: Option<SharedString>,
    children: Vec<AnyElement>,
}

impl Chip {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Chip { label: label.into(), shape: Shape::Chip, tone: Tone::Plain, icon: None, children: vec![] }
    }
    pub fn pill(label: impl Into<SharedString>) -> Self {
        Chip { shape: Shape::Pill, ..Chip::new(label) }
    }
    pub fn badge(label: impl Into<SharedString>) -> Self {
        Chip { shape: Shape::Badge, ..Chip::new(label) }
    }
    pub fn tone(mut self, tone: Tone) -> Self {
        self.tone = tone;
        self
    }
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(name.into());
        self
    }
}

/// Trailing parts, the `.section-chip-btn` buttons of a section chip.
impl ParentElement for Chip {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Chip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let l = look(&t, self.shape, self.tone);
        let icon_color = if self.tone == Tone::Plain { t.accent } else { l.fg };
        let frost = if self.shape == Shape::Badge { None } else { Some(super::frost(l.radius, BORDER)) };
        l.apply(div())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(S_2))
            .whitespace_nowrap()
            .when_some(self.icon, |d, i| d.child(super::icon(&i, S_4, icon_color)))
            .child(self.label)
            .children(self.children)
            .children(frost)
    }
}
