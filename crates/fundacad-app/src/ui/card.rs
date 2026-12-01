//! FC1 `.float-card`, `.float-card-head`, `.float-card-title`, `.float-card-body` and `.float-card-foot` in
//! _float.scss with the _glass.scss finish, and `.modal-panel` under the glass finish as [`Kind::Glass`].

use gpui::*;

use super::look::*;
use super::rail_button::glass_inset;
use super::tokens::*;
use crate::motion::layer;
use crate::theme::{ActiveTheme, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// `.float-card`, translucent glass with the view blurred behind.
    #[default]
    Float,
    /// `.float-card` on `--float-bg-solid`, for a card nothing needs to show through.
    Solid,
    /// `.modal-panel` under _glass.scss: a white wash on the panel, an accent edge, `--shadow-3`.
    Glass,
}

pub fn look(t: &Theme, kind: Kind) -> Look {
    let mut l = Look::new(t);
    l.edge_w = BORDER;
    l.squircle = true;
    l.shadow = glass_inset();
    match kind {
        Kind::Float | Kind::Solid => {
            l.bg = if kind == Kind::Float { t.float_bg } else { t.float_bg_solid };
            l.edge = t.float_line();
            l.radius = FLOAT_RADIUS;
            l.shadow.extend(t.float_shadow.iter().cloned());
        }
        Kind::Glass => {
            l.bg = layer(t.kbd_line(), t.panel);
            l.edge = t.accent_mix(0.45);
            l.radius = R_LG;
            l.squircle = false;
            l.shadow.extend(t.shadow_3.iter().cloned());
        }
    }
    l
}

/// `.float-card-title`.
pub fn title_look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.text = FS_13;
    l.weight = W_600;
    l
}

/// A card with an optional head, its scrolling body, and an optional foot.
#[derive(IntoElement)]
pub struct Card {
    id: ElementId,
    kind: Kind,
    title: Option<SharedString>,
    actions: Vec<AnyElement>,
    body: Vec<AnyElement>,
    foot: Vec<AnyElement>,
}

impl Card {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Card { id: id.into(), kind: Kind::Float, title: None, actions: vec![], body: vec![], foot: vec![] }
    }
    pub fn kind(mut self, k: Kind) -> Self {
        self.kind = k;
        self
    }
    pub fn title(mut self, s: impl Into<SharedString>) -> Self {
        self.title = Some(s.into());
        self
    }
    /// The close and more buttons at the end of the head.
    pub fn action(mut self, e: impl IntoElement) -> Self {
        self.actions.push(e.into_any_element());
        self
    }
    pub fn foot(mut self, e: impl IntoElement) -> Self {
        self.foot.push(e.into_any_element());
        self
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.body.extend(elements);
    }
}

impl RenderOnce for Card {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let l = look(&t, self.kind);
        let head = (self.title.is_some() || !self.actions.is_empty()).then(|| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .gap(px(S_2))
                .pt(px(S_2_5))
                .pr(px(S_2_5))
                .pb(px(S_1_5))
                .pl(px(CARD_HEAD_PAD_L))
                .child(title_look(&t).apply(div()).flex_1().children(self.title))
                .children(self.actions)
        });
        let body = div()
            .id(child_id(&self.id, 0))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(S_1))
            .px(px(S_2))
            .pb(px(S_2))
            .children(self.body);
        let foot = (!self.foot.is_empty()).then(|| {
            div()
                .flex_none()
                .flex()
                .items_center()
                .py(px(S_1))
                .px(px(S_1_5))
                .border_t(px(BORDER))
                .border_color(t.float_line())
                .children(self.foot)
        });
        let card = l.apply(div().id(self.id)).relative().flex().flex_col().min_h_0().overflow_hidden().occlude();
        let card = card.children(head).child(body).children(foot);
        if self.kind == Kind::Float {
            card.child(super::frost(l.radius, BORDER))
        } else {
            card
        }
    }
}
