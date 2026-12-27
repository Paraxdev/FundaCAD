//! FC1 components/ui/Popover.vue: `.float-popover` and `.float-popover.select-pop` in _float.scss with the
//! _glass.scss finish and its `glass-in` entrance.

use gpui::*;

use super::look::*;
use super::tokens::*;
use crate::theme::{ActiveTheme, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Plain,
    /// `.select-pop`, the list under a Select.
    Select,
}

pub fn look(t: &Theme, kind: Kind) -> Look {
    let mut l = Look::new(t);
    l.bg = glass_solid(t);
    l.edge = t.float_line();
    l.edge_w = BORDER;
    l.radius = FLOAT_RADIUS;
    l.squircle = true;
    l.shadow = glass_inset();
    l.shadow.extend(t.float_shadow.iter().cloned());
    match kind {
        Kind::Plain => {
            l.pad = Pad::yx(S_3, S_3);
            l.min_w = Some(POPOVER_MIN_W);
        }
        Kind::Select => {
            l.pad = Pad::yx(FLOAT_LIST_PAD, FLOAT_LIST_PAD);
            l.min_w = Some(SELECT_POP_MIN_W);
            // The list draws over cards and their text, which bled through the glass.
            l.bg = crate::motion::layer(l.bg, t.panel);
        }
    }
    l
}

/// `<Popover :anchor side align kind :min-width>`. With `at` it floats at that window point over everything,
/// without it draws in place.
#[derive(IntoElement)]
pub struct Popover {
    id: ElementId,
    kind: Kind,
    at: Option<Point<Pixels>>,
    min_w: Option<f32>,
    solid: bool,
    children: Vec<AnyElement>,
}

impl Popover {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Popover { id: id.into(), kind: Kind::Plain, at: None, min_w: None, solid: false, children: vec![] }
    }
    pub fn kind(mut self, k: Kind) -> Self {
        self.kind = k;
        self
    }
    pub fn at(mut self, p: Point<Pixels>) -> Self {
        self.at = Some(p);
        self
    }
    /// Fully opaque, for a form that has to hide the floating cards under it as FC1's fixed tool panels do.
    pub fn solid(mut self) -> Self {
        self.solid = true;
        self
    }
    /// `minWidth`, a Select passes its trigger's width.
    pub fn min_width(mut self, w: f32) -> Self {
        self.min_w = Some(w);
        self
    }
}

impl ParentElement for Popover {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Popover {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let mut l = look(&t, self.kind);
        if let Some(w) = self.min_w {
            l.min_w = Some(l.min_w.unwrap_or(0.).max(w));
        }
        if self.solid {
            l.bg = crate::motion::layer(l.bg, t.panel);
        }
        let mut card = l.apply(div().id(self.id.clone()));
        if self.kind == Kind::Select {
            card = card.max_h(px(SELECT_POP_MAX_H));
        }
        let card = card
            .relative()
            .flex()
            .flex_col()
            .occlude()
            .overflow_y_scroll()
            .children(self.children)
            .child(super::frost(FLOAT_RADIUS, BORDER));
        let card = crate::motion::glass_in(self.id, card);
        match self.at {
            Some(p) => {
                deferred(anchored().position(p).snap_to_window_with_margin(super::compact::margin(S_2)).child(card))
                    .with_priority(Z_POPOVER)
                    .into_any_element()
            }
            None => card.into_any_element(),
        }
    }
}
