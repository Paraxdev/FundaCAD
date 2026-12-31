//! The head of the picked material: a wide picture of it, its name and where it is used. It does not scroll, so what
//! the fields under it edit is always said.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::*;
use serde_json::Value;

use super::mat_foot::counts;
use super::mat_groups;
use super::mat_library;
use super::mat_tiles::{picture, BALL_BACKDROP};
use super::previews::{self, key::wide, Shown};
use super::{material, Finish, Tab};
use crate::i18n::{t as t_, t_with};
use crate::motion;
use crate::shell::render_dock::{head, material_parts, shader_editor, Shell, CONTROL_R, TILE_R};
use crate::theme::{inner_radius, Theme, FS_MICRO, FS_SMALL, S_0, S_1, S_2, S_3};
use crate::timeline::rows::Rows;
use crate::ui::look::Control as _;
use crate::ui::{
    button::{Button, Size, Variant},
    text,
};
use gpui_kit::component::input::{Escape, Input};

pub(super) const PICTURE_H: f32 = 120.;
const NAME_H: f32 = 32.;
/// The kit input's own side padding.
pub(in crate::shell::render_dock) const INPUT_PAD: f32 = 10.;

impl Shell {
    pub(super) fn editor_head(&self, t: &Theme, tab: &Tab, id: &str, m: &Value, f: &Finish, cx: &App) -> AnyElement {
        let key = tab.key_of(id);
        let (big, small) = (
            previews::shown(tab.scope, &wide(id), &wide(tab.trial.as_deref().unwrap_or(key)), cx),
            previews::shown(tab.scope, id, key, cx),
        );
        let shown = match (big, small) {
            // Until the wide one is rendered the tile's square stands in its middle.
            (Shown::Dot, Shown::Image(i) | Shown::Held(i)) => square_in_wide(i),
            (Shown::Image(i) | Shown::Held(i), _) => picture(Shown::Image(i), f.base_color, TILE_R, t).size_full(),
            (Shown::Dot, Shown::Dot) => picture(Shown::Dot, f.base_color, TILE_R, t).size_full(),
        };
        let used = tab.usage.get(id).and_then(|n| counts(*n));
        let used = match used {
            Some(what) => t_with("render.mat.usedOn", &[("what", what.into())]),
            None => t_("render.mat.notUsed"),
        };
        let used = text(t, FS_MICRO)
            .debug_selector(|| "rd-mat-used".into())
            .absolute()
            .left(px(S_1))
            .bottom(px(S_1))
            .max_w(relative(0.94))
            .truncate()
            .px(px(S_2))
            .py(px(S_0))
            .rounded(px(inner_radius(TILE_R, S_1)))
            .squircle()
            .bg(t.float_bg_solid)
            .child(used);
        let look = div()
            .debug_selector(|| "rd-mat-look".into())
            .relative()
            .w_full()
            .h(px(PICTURE_H))
            .flex_none()
            .rounded(px(TILE_R))
            .squircle()
            .overflow_hidden()
            .bg(rgb(BALL_BACKDROP))
            .child(shown)
            .child(used)
            .child(
                div()
                    .absolute()
                    .top(px(S_1))
                    .right(px(S_1))
                    .flex()
                    .gap(px(S_1))
                    .child(material_parts::layer_chip(t, &self.viewport, id))
                    .child(material_parts::mix_chip(t, &self.viewport, id)),
            );
        let away = self.focus.clone();
        let leaving = self.viewport.clone();
        let name = mat_library::name_input(id, cx).map(|input| {
            div()
                .id("rd-mat-name")
                .debug_selector(|| "rd-mat-name".into())
                .relative()
                .tooltip(crate::ui::tooltip::text(material::name_of(m).to_string()))
                .capture_action(move |_: &Escape, window, cx| {
                    mat_library::drop_name(window, cx);
                    window.focus(&away, cx);
                    cx.stop_propagation();
                })
                .on_mouse_down_out(move |_, window, cx| mat_library::commit_name(&leaving, window, cx))
                .flex_1()
                .min_w_0()
                .h(px(NAME_H))
                .flex()
                .items_center()
                .rounded(px(CONTROL_R))
                .squircle()
                .bg(t.field_bg)
                .child(
                    Input::new(&input).appearance(false).bordered(false).focus_bordered(false).text_size(px(FS_SMALL)),
                )
                // The input cuts a long name inside a letter, so this covers it until it is typed in.
                .children((!mat_library::typing_name(cx)).then(|| {
                    div()
                        .debug_selector(|| "rd-mat-name-shown".into())
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .px(px(INPUT_PAD))
                        .rounded(px(CONTROL_R))
                        .squircle()
                        .bg(t.field_bg)
                        .child(text(t, FS_SMALL).w_full().truncate().child(material::name_of(m).to_string()))
                }))
        });
        let open = Button::new("rd-mat-edit-nodes", t_("render.mat.nodes"))
            .size(Size::Row)
            .tab_stop()
            .icon("node-mix")
            .on_click({
                let id = material_id(m);
                move |_, _, cx| shader_editor::open(id.clone(), cx)
            });
        let open = div()
            .id("rd-mat-edit-nodes-tip")
            .flex_none()
            .tooltip(crate::ui::tooltip::text(t_("render.mat.editNodes")))
            .child(open);
        let body = div()
            .debug_selector(|| "rd-mat-head".into())
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(S_2))
            .px(px(S_3))
            .pb(px(S_2))
            .child(look)
            .child(div().flex().items_center().gap(px(S_1)).children(name).child(open));
        motion::tip_in(SharedString::from(format!("rd-mat-head-{id}")), body).into_any_element()
    }

    /// RenderMaterials.vue's "N materials picked": what can be done to several at once.
    pub(super) fn picked_section(&self, ids: &[String], usage: &HashMap<String, (usize, usize)>, t: &Theme) -> Div {
        let worn = mat_library::worn_among(usage, ids);
        let (vp, all) = (self.viewport.clone(), ids.to_vec());
        let mut off = Button::new("rd-mat-unassign", t_("render.mat.unassignPicked")).icon("unlink");
        off = if worn.is_empty() {
            off.disabled(true)
        } else {
            off.on_click(move |_, _, cx| mat_library::unassign(&vp, worn.clone(), cx))
        };
        let vp = self.viewport.clone();
        let delete = Button::new("rd-mat-delete-picked", t_("render.mat.delete"))
            .icon("trash")
            .variant(Variant::Danger)
            .on_click(move |_, window, cx| mat_library::delete(&vp, all.clone(), window, cx));
        let (vp, all) = (self.viewport.clone(), ids.to_vec());
        let group = Button::new("rd-mat-group", t_("render.mat.group.newAsk"))
            .icon("group")
            .on_click(move |_, window, cx| mat_groups::make(&vp, all.clone(), window, cx));
        let deselect = Button::new("rd-mat-deselect", t_("render.mat.deselect"))
            .icon("close")
            .on_click(|_, _, cx| mat_library::set_picks(Rows::default(), cx));
        div()
            .flex()
            .flex_col()
            .child(head(t, t_with("render.mat.picked", &[("n", ids.len().into())])))
            .child(div().flex().flex_wrap().gap(px(S_1)).child(group).child(off).child(delete).child(deselect))
    }
}

fn material_id(m: &Value) -> String {
    material::id_of(m).unwrap_or_default().to_string()
}

fn square_in_wide(image: Arc<RenderImage>) -> Div {
    div().size_full().flex().justify_center().child(img(image).h_full().object_fit(ObjectFit::Contain))
}
