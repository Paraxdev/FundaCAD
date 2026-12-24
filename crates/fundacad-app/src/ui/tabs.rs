//! FC1 components/ui/Tabs.vue: `.float-tabs`, `.float-tab` and its `.active::after` bar in _float.scss.

use std::rc::Rc;

use gpui::*;

use super::look::*;
use super::reach::Row;
use super::tokens::*;
use crate::theme::{ActiveTheme, Theme};

pub fn tab_look(t: &Theme, s: Status) -> Look {
    let mut l = Look::new(t);
    l.pad = Pad(S_1, S_2, S_1_5, S_2);
    l.text = FS_12_5;
    l.weight = W_600;
    l.fg = lerp(lerp(t.text_dim, t.text, s.hot()), t.text, s.on);
    if s.focus {
        l.radius = FLOAT_CHIP_RADIUS;
        l.squircle = true;
        l.shadow.push(focus_inset(t));
    }
    if s.disabled {
        l.opacity = DISABLED;
    }
    l
}

/// The `::after` bar under the picked tab, shown by `on`.
pub fn bar(t: &Theme, on: f32) -> Div {
    div()
        .absolute()
        .left(relative(0.25))
        .right(relative(0.25))
        .bottom_0()
        .h(px(BAR))
        .rounded(px(R_PILL))
        .bg(t.accent)
        .opacity(on)
        .shadow(vec![css_shadow(0., 0., 8., 0., t.accent_glow())])
}

/// One `.float-tab`.
#[derive(IntoElement)]
pub struct Tab {
    ctl: Ctl,
    label: SharedString,
}

impl Tab {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        Tab { ctl: Ctl::new(id), label: label.into() }
    }
}

impl Control for Tab {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for Tab {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let Tab { mut ctl, label } = self;
        // `margin: 0 calc(-1 * var(--s-2))` takes the side padding back, so the row gap falls between the labels.
        let el = ctl.stop(window, cx).relative().mx(px(-S_2));
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            tab_look(&t, s).apply(d).child(label.clone()).child(bar(&t, s.on))
        })
    }
}

type Pick = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

/// `<Tabs :tabs v-model />`.
#[derive(IntoElement)]
pub struct Tabs {
    id: ElementId,
    tabs: Vec<(SharedString, SharedString, bool)>,
    value: SharedString,
    pick: Option<Pick>,
}

impl Tabs {
    pub fn new(id: impl Into<ElementId>, value: impl Into<SharedString>) -> Self {
        Tabs { id: id.into(), tabs: vec![], value: value.into(), pick: None }
    }
    pub fn tab(mut self, value: impl Into<SharedString>, label: impl Into<SharedString>, disabled: bool) -> Self {
        self.tabs.push((value.into(), label.into(), disabled));
        self
    }
    pub fn on_change(mut self, f: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.pick = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for Tabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Tabs { id, tabs, value, pick } = self;
        let off: Vec<bool> = tabs.iter().map(|t| t.2).collect();
        let values: Vec<SharedString> = tabs.iter().map(|t| t.0.clone()).collect();
        let chosen = values.iter().position(|v| *v == value);
        let row = Row::new(&id, chosen, &off, false, window, cx);
        let keys = pick.clone();
        let tabs = tabs.into_iter().enumerate().map(|(i, (v, label, disabled))| {
            let mut tab = Tab::new(child_id(&id, i), label).selected(v == value).disabled(disabled);
            tab.ctl.stop = Row::part(row.as_ref(), i);
            if let Some(p) = pick.clone() {
                tab = tab.on_click(move |_, w, cx| p(&v, w, cx));
            }
            tab
        });
        let el = div().id(id.clone()).flex().gap(px(S_4)).mx(px(S_1)).mb(px(S_2)).children(tabs);
        match (row, keys) {
            (Some(row), Some(p)) => row.keys(el, off, move |i, w, cx| p(&values[i], w, cx)),
            _ => el,
        }
    }
}

#[cfg(test)]
#[path = "tabs_tests.rs"]
mod tests;
