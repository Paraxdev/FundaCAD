//! FC1 components/ui/ChoiceList.vue: `.opt-list`, `.opt-row` and `.opt-hint` in _float.scss with the _glass.scss
//! finish, where a picked row takes the accent wash in place of the `::before` bar.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::look::*;
use super::tokens::*;
use crate::theme::{ActiveTheme, Rgb, Theme};

pub fn row_look(t: &Theme, s: Status) -> Look {
    let mut l = Look::new(t);
    l.pad = Pad::yx(OPT_ROW_PAD_Y, S_3);
    l.radius = FLOAT_CHIP_RADIUS;
    l.squircle = true;
    l.text = FS_12_5;
    l.weight = W_500;
    l.bg = lerp(Rgb::TRANSPARENT, t.row_hover(), s.hot() * (1. - s.on));
    if s.on > 0. {
        l.bg = lerp(l.bg, t.accent_mix(0.14), s.on);
        l.fg = lerp(l.fg, t.accent_hot, s.on);
        let mut edge = css_shadow(0., 0., 0., BORDER, t.accent_mix(0.26 * s.on));
        edge.inset = true;
        l.shadow.push(edge);
    }
    if s.disabled {
        l.bg = Rgb::TRANSPARENT;
        l.opacity = DISABLED;
    }
    l.focus_ring(t, s.focus)
}

/// One `.opt-row`, a label and an optional hint under it.
#[derive(IntoElement)]
pub struct OptRow {
    ctl: Ctl,
    label: SharedString,
    hint: Option<SharedString>,
    icon: Option<SharedString>,
    keyed: bool,
}

impl OptRow {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        OptRow { ctl: Ctl::new(id), label: label.into(), hint: None, icon: None, keyed: false }
    }
    /// `.select-pop .opt-row.is-active`, the row the keyboard is on.
    pub fn keyed(mut self, on: bool) -> Self {
        self.keyed = on;
        self
    }
    pub fn hint(mut self, h: impl Into<SharedString>) -> Self {
        self.hint = Some(h.into());
        self
    }
    /// `.opt-row.opt-row-icon`, a leading icon in a row.
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(name.into());
        self
    }
}

impl Control for OptRow {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for OptRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let OptRow { ctl, label, hint, icon, keyed } = self;
        let mut el = ctl.root().w_full().flex();
        el = if icon.is_some() { el.flex_row().items_center().gap(px(S_2_5)) } else { el.flex_col().items_start() };
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let mut l = row_look(&t, s);
            if keyed && !s.disabled {
                l.bg = if s.on > 0. { t.accent_mix(0.2) } else { t.row_hover() };
            }
            l.apply(d)
                .when_some(icon.clone(), |d, i| d.child(super::icon(&i, S_4, lerp(t.text_dim, t.accent_hot, s.hot()))))
                .child(label.clone())
                .when_some(hint.clone(), |d, h| {
                    d.child(div().text_size(px(FS_11)).line_height(line_normal(FS_11)).text_color(t.text_mute).child(h))
                })
        })
    }
}

#[derive(Clone)]
pub struct Choice {
    pub value: SharedString,
    pub label: SharedString,
    pub hint: Option<SharedString>,
    pub disabled: bool,
}

impl Choice {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Choice { value: value.into(), label: label.into(), hint: None, disabled: false }
    }
    pub fn hint(mut self, h: impl Into<SharedString>) -> Self {
        self.hint = Some(h.into());
        self
    }
    pub fn disabled(mut self, v: bool) -> Self {
        self.disabled = v;
        self
    }
}

type Pick = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// `<ChoiceList :options v-model />`, a radio group of rows.
#[derive(IntoElement)]
pub struct ChoiceList {
    id: ElementId,
    options: Vec<Choice>,
    value: SharedString,
    pick: Option<Pick>,
    active: Option<usize>,
}

impl ChoiceList {
    pub fn new(id: impl Into<ElementId>, options: Vec<Choice>, value: impl Into<SharedString>) -> Self {
        ChoiceList { id: id.into(), options, value: value.into(), pick: None, active: None }
    }
    /// `:active`, the row the keyboard is on while focus stays on a Select's trigger.
    pub fn active(mut self, i: Option<usize>) -> Self {
        self.active = i;
        self
    }
    /// `@update:modelValue`.
    pub fn on_change(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.pick = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ChoiceList {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let ChoiceList { id, options, value, pick, active } = self;
        div().id(id.clone()).flex().flex_col().gap(px(S_0)).children(options.into_iter().enumerate().map(|(i, o)| {
            let mut row = OptRow::new(child_id(&id, i), o.label)
                .selected(o.value == value)
                .disabled(o.disabled)
                .keyed(active == Some(i));
            if let Some(h) = o.hint {
                row = row.hint(h);
            }
            if let Some(p) = pick.clone() {
                let v = o.value.clone();
                row = row.on_click(move |_, w, cx| p(&v, w, cx));
            }
            row
        }))
    }
}

#[cfg(test)]
#[path = "choice_list_tests.rs"]
mod tests;
