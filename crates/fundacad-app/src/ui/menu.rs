//! FC1 `.context-menu`, `.ctx-item`, `.ctx-label`, `.ctx-key`, `.ctx-caret`, `.ctx-item.danger` and `.ctx-sep` in
//! _timeline.scss, with the _glass.scss finish on the menu and its rows.

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::key_chip::parts;
use super::look::*;
use super::tokens::*;
use crate::theme::{ActiveTheme, Rgb, Theme, FLOAT_TILE_RADIUS};

pub fn menu_look(t: &Theme) -> Look {
    let mut l = Look::new(t);
    l.bg = crate::motion::layer(glass_solid(t), t.panel);
    l.edge = t.float_line();
    l.edge_w = BORDER;
    l.radius = FLOAT_TILE_RADIUS;
    l.squircle = true;
    l.pad = Pad::yx(FLOAT_LIST_PAD, FLOAT_LIST_PAD);
    l.min_w = Some(MENU_MIN_W);
    l.shadow = glass_inset();
    l.shadow.extend(t.float_shadow.iter().cloned());
    l
}

pub fn item_look(t: &Theme, danger: bool, s: Status) -> Look {
    let mut l = Look::new(t);
    l.pad = Pad::yx(S_3, S_4);
    if super::compact::on() {
        l.h = Some(super::compact::TARGET);
    }
    l = item_tone(t, l, danger, s);
    l.focus_ring(t, s.focus)
}

/// A row at a fixed [`MENU_DENSE_ROW`] height, for a long list of tools.
pub fn dense_item_look(t: &Theme, danger: bool, s: Status) -> Look {
    let mut l = Look::new(t);
    l.pad = Pad::yx(0., S_3);
    l.h = Some(super::compact::press(MENU_DENSE_ROW));
    l = item_tone(t, l, danger, s);
    l.focus_ring(t, s.focus)
}

fn item_tone(t: &Theme, mut l: Look, danger: bool, s: Status) -> Look {
    l.radius = MENU_ITEM_RADIUS;
    l.squircle = true;
    l.text = FS_12_5;
    let hot = s.hot().max(s.on);
    if danger {
        l.fg = lerp(t.error, t.error.mix(0.7, Rgb::WHITE), hot);
        l.bg = lerp(Rgb::TRANSPARENT, t.error_tint, hot);
    } else {
        l.fg = lerp(t.text, t.accent_hot, hot);
        l.bg = lerp(lerp(Rgb::TRANSPARENT, t.accent_mix(0.16), hot), t.accent_mix(0.24), s.pressed());
    }
    if s.disabled {
        l.opacity = DISABLED;
    }
    l
}

/// One `.ctx-item`: an optional icon, the label, its shortcut, and a caret when it opens a submenu.
#[derive(IntoElement)]
pub struct MenuItem {
    ctl: Ctl,
    label: SharedString,
    icon: Option<SharedString>,
    keys: Option<SharedString>,
    submenu: bool,
    danger: bool,
    dense: bool,
}

impl MenuItem {
    pub fn new(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Self {
        MenuItem {
            ctl: Ctl::new(id),
            label: label.into(),
            icon: None,
            keys: None,
            submenu: false,
            danger: false,
            dense: false,
        }
    }
    pub fn icon(mut self, name: impl Into<SharedString>) -> Self {
        self.icon = Some(name.into());
        self
    }
    pub fn keys(mut self, k: impl Into<SharedString>) -> Self {
        self.keys = Some(k.into());
        self
    }
    pub fn submenu(mut self) -> Self {
        self.submenu = true;
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn dense(mut self) -> Self {
        self.dense = true;
        self
    }
}

impl Control for MenuItem {
    fn ctl(&mut self) -> &mut Ctl {
        &mut self.ctl
    }
}

impl RenderOnce for MenuItem {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let MenuItem { ctl, label, icon, keys, submenu, danger, dense } = self;
        let keys = keys.map(|k| SharedString::from(parts(&k).join("+")));
        let el = ctl.root().flex().items_center().gap(px(S_3));
        stateful(ctl.id.clone(), el, ctl.status, ctl.forced, move |d, s| {
            let l = if dense { dense_item_look(&t, danger, s) } else { item_look(&t, danger, s) };
            let small = |size: f32, text: SharedString| {
                div().flex_none().text_size(px(size)).line_height(line_normal(size)).text_color(t.text_dim).child(text)
            };
            l.apply(d)
                .when_some(icon.clone(), |d, i| d.child(super::icon(&i, ROW_ICON, l.fg)))
                .child(div().flex_1().whitespace_nowrap().child(label.clone()))
                .when_some(keys.clone(), |d, k| d.child(small(FS_11, k).pl(px(S_4))))
                .when(submenu, |d| d.child(super::icon("caretRight", FS_10, t.text_dim)))
        })
    }
}

/// `.ctx-sep`.
pub fn separator(t: &Theme) -> Div {
    div().h(px(BORDER)).my(px(S_1)).mx(px(S_2)).bg(t.line)
}

/// The `.context-menu` box. With `at` it floats there over everything, as ContextMenuHost places it.
#[derive(IntoElement)]
pub struct Menu {
    id: ElementId,
    at: Option<Point<Pixels>>,
    children: Vec<AnyElement>,
}

impl Menu {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Menu { id: id.into(), at: None, children: vec![] }
    }
    pub fn at(mut self, p: Point<Pixels>) -> Self {
        self.at = Some(p);
        self
    }
}

impl ParentElement for Menu {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Menu {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let card = menu_look(&t)
            .apply(div().id(self.id.clone()))
            .relative()
            .flex()
            .flex_col()
            .occlude()
            .children(self.children)
            .child(super::frost(FLOAT_TILE_RADIUS, BORDER))
            .children(crate::guide::spots::here(crate::guide::spots::MENU, None));
        let card = crate::motion::pop_in(self.id, card);
        match self.at {
            Some(p) => {
                deferred(anchored().position(p).snap_to_window_with_margin(super::compact::margin(S_2)).child(card))
                    .with_priority(Z_MENU)
                    .into_any_element()
            }
            None => card.into_any_element(),
        }
    }
}

#[cfg(test)]
#[path = "menu_tests.rs"]
mod tests;
