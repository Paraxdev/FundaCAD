//! FC1 `.pref-card`, `.pref-head`, `.pref-head.pref-sub`, `.pref-title` and `.pref-hint` in _prefs.scss.

use gpui::*;

use super::look::*;
use super::tokens::*;
use crate::theme::{ActiveTheme, Theme};

/// `.pref-head { min-height: 30px }`, the control height it lines up with.
pub const HEAD_MIN_H: f32 = PREF_CONTROL;

pub fn look(t: &Theme, s: Status) -> Look {
    let mut l = Look::new(t);
    l.pad = Pad::yx(S_4, S_4);
    l.edge_w = BORDER;
    l.edge = lerp(t.line, t.line_strong, s.hot());
    l.radius = R_8;
    l.bg = t.panel_2;
    l
}

pub fn title_look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.text = FS_14;
    l.weight = W_600;
    l
}

pub fn hint_look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.text = FS_12_5;
    l.fg = t.text_dim;
    l
}

/// A preferences card: its title with the control beside it, a hint, then any further rows.
#[derive(IntoElement)]
pub struct PrefsCard {
    ctl: Ctl,
    title: SharedString,
    hint: Option<SharedString>,
    control: Option<AnyElement>,
    rows: Vec<AnyElement>,
}

impl PrefsCard {
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        PrefsCard { ctl: Ctl::new(id), title: title.into(), hint: None, control: None, rows: vec![] }
    }
    pub fn hint(mut self, h: impl Into<SharedString>) -> Self {
        self.hint = Some(h.into());
        self
    }
    pub fn control(mut self, c: impl IntoElement) -> Self {
        self.control = Some(c.into_any_element());
        self
    }
}

impl Control for PrefsCard {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl ParentElement for PrefsCard {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.rows.extend(elements);
    }
}

/// `.pref-head`, and with `sub` the `.pref-sub` rule above a second setting in one card.
pub fn head(t: &Theme, title: impl Into<SharedString>, sub: bool) -> Div {
    let d = div().flex().items_center().justify_between().gap(px(S_3)).min_h(px(HEAD_MIN_H));
    let d = if sub { d.mt(px(S_1)).pt(px(S_3)).border_t(px(BORDER)).border_color(t.line) } else { d };
    d.child(title_look(t).apply(div()).child(title.into()))
}

impl RenderOnce for PrefsCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let PrefsCard { ctl, title, hint, control, rows } = self;
        let head = head(&t, title, false).children(control);
        let hint = hint.map(|h| hint_look(&t).apply(div()).line_height(px((FS_12_5 * LH_1_5).round())).child(h));
        let body = div().flex().flex_col().gap(px(S_2)).child(head).children(hint).children(rows);
        // Only the edge eases, and the children are built once, so the card wraps the eased frame around them.
        let frame = {
            let t = t.clone();
            stateful(ctl.id.clone(), ctl.root().absolute().inset_0(), ctl.status, ctl.forced, move |d, s| {
                let l = look(&t, s);
                d.rounded(px(l.radius)).border(px(l.edge_w)).border_color(l.edge)
            })
        };
        let l = look(&t, ctl.now());
        Look { edge_w: 0., ..l }.apply(div()).relative().child(body).child(frame)
    }
}

#[cfg(test)]
#[path = "prefs_card_tests.rs"]
mod tests;
