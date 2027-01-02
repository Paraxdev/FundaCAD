//! Rows. [`ListRow`] is FC1 `.choice-check` in _modals.scss, the list-row size it shares with `.palette-row`,
//! `.tree-folder` and `.home-nav-row`, picked as `.home-nav-row.active` is under _glass.scss. [`InspectorRow`] is
//! `.param-row`, `.param-row label`, `.param-value`, `.fx-row label::before` and `.param-note` in _inspector.scss.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::look::*;
use super::tokens::*;
use crate::theme::{line_of, ActiveTheme, Rgb, Theme};

pub fn list_look(t: &Theme, s: Status) -> Look {
    let mut l = Look::new(t);
    l.pad = Pad::yx(S_2, S_3);
    l.radius = FLOAT_CHIP_RADIUS;
    l.squircle = true;
    l.text = FS_12;
    l.bg = lerp(Rgb::TRANSPARENT, t.accent_tint, s.hot() * (1. - s.on));
    if s.on > 0. {
        // `.home-nav-row.active` keeps --text, the accent reads too faint on light themes.
        l.bg = lerp(l.bg, t.accent_mix(0.14), s.on);
        let mut edge = css_shadow(0., 0., 0., BORDER, t.accent_mix(0.26 * s.on));
        edge.inset = true;
        l.shadow.push(edge);
    }
    if s.disabled {
        l.opacity = DISABLED;
    }
    l.focus_ring(t, s.focus)
}

/// A row of a list: optional leading icon, the label, and a `<small>` at the end.
#[derive(IntoElement)]
pub struct ListRow {
    ctl: Ctl,
    label: SharedString,
    icon: Option<SharedString>,
    trailing: Option<SharedString>,
    lead: Option<AnyElement>,
}

impl ListRow {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        ListRow { ctl: Ctl::new(id), label: label.into(), icon: None, trailing: None, lead: None }
    }
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(name.into());
        self
    }
    /// `.choice-check small`, pushed to the end.
    pub fn trailing(mut self, s: impl Into<SharedString>) -> Self {
        self.trailing = Some(s.into());
        self
    }
}

impl Control for ListRow {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for ListRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let ListRow { ctl, label, icon, trailing, lead } = self;
        let el = ctl.root().flex().items_center().gap(px(S_3)).children(lead);
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let l = list_look(&t, s);
            l.apply(d)
                .when_some(icon.clone(), |d, i| d.child(super::icon(&i, S_4, l.fg)))
                .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().child(label.clone()))
                .when_some(trailing.clone(), |d, s| {
                    d.child(div().text_size(px(FS_10)).text_color(t.text_mute).child(s))
                })
        })
    }
}

/// `.param-row label`, and the `fx:` an expression-driven row puts before it.
pub fn label_look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.text = FS_12;
    l.fg = t.text_dim;
    l
}

/// A label and its value control, the value column capped at 120px.
#[derive(IntoElement)]
pub struct InspectorRow {
    label: SharedString,
    fx: bool,
    note: Option<SharedString>,
    value: Vec<AnyElement>,
}

impl InspectorRow {
    pub fn new(label: impl Into<SharedString>) -> Self {
        InspectorRow { label: label.into(), fx: false, note: None, value: vec![] }
    }
    /// `.fx-row`, the value comes from an expression.
    pub fn fx(mut self, v: bool) -> Self {
        self.fx = v;
        self
    }
    /// `.param-note`, a warning under the row.
    pub fn note(mut self, n: impl Into<SharedString>) -> Self {
        self.note = Some(n.into());
        self
    }
}

impl ParentElement for InspectorRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.value.extend(elements);
    }
}

impl RenderOnce for InspectorRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let fx = self.fx.then(|| div().flex_none().mr(px(S_1)).italic().text_color(t.accent).child("fx:"));
        let label = label_look(&t)
            .apply(div())
            .flex_1()
            .min_w_0()
            .flex()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .children(fx)
            .child(self.label);
        let value =
            div().flex_1().max_w(px(PARAM_VALUE_W)).min_w_0().flex().items_center().gap(px(S_1)).children(self.value);
        let note = self.note.map(|n| {
            div()
                .text_size(px(FS_11_5))
                .line_height(line_of(FS_11_5, LH_1_35))
                .text_color(t.warn)
                .pt(px(S_0))
                .pb(px(S_1_5))
                .child(n)
        });
        div()
            .flex()
            .flex_col()
            .child(div().flex().items_center().gap(px(S_3)).mb(px(S_2)).child(label).child(value))
            .children(note)
    }
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
