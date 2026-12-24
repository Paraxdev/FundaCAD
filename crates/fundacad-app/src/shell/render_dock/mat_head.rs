//! The head of the picked material: a wide picture of it, its name and where it is used. It does not scroll, so what
//! the fields under it edit is always said.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::*;
use serde_json::Value;

use super::mat_foot::counts;
use super::mat_library;
use super::mat_tiles::{picture, BALL_BACKDROP};
use super::previews::{self, key::wide, Shown};
use super::{Finish, Tab};
use crate::i18n::{t as t_, t_with};
use crate::motion;
use crate::shell::render_dock::{head, shader_editor, Shell};
use crate::theme::{Theme, FS_MICRO, FS_SMALL, R_LG, R_MD, S_0, S_1, S_2, S_3};
use crate::timeline::rows::Rows;
use crate::ui::look::Control as _;
use crate::ui::{
    button::{Button, Size, Variant},
    text,
};
use gpui_kit::component::input::Input;

pub(super) const PICTURE_H: f32 = 120.;
const NAME_H: f32 = 32.;

impl Shell {
    pub(super) fn editor_head(&self, t: &Theme, tab: &Tab, id: &str, m: &Value, f: &Finish, cx: &App) -> AnyElement {
        let key = tab.key_of(id);
        let (big, small) =
            (previews::shown(tab.scope, &wide(id), &wide(key), cx), previews::shown(tab.scope, id, key, cx));
        let shown = match (big, small) {
            // Until the wide one is rendered the tile's square stands in its middle.
            (Shown::Dot, Shown::Image(i) | Shown::Held(i)) => square_in_wide(i),
            (Shown::Image(i) | Shown::Held(i), _) => picture(Shown::Image(i), f.base_color, R_LG, t).size_full(),
            (Shown::Dot, Shown::Dot) => picture(Shown::Dot, f.base_color, R_LG, t).size_full(),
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
            .rounded(px(R_LG - S_1))
            .squircle()
            .bg(t.float_bg_solid)
            .child(used);
        let look = div()
            .debug_selector(|| "rd-mat-look".into())
            .relative()
            .w_full()
            .h(px(PICTURE_H))
            .flex_none()
            .rounded(px(R_LG))
            .squircle()
            .overflow_hidden()
            .bg(rgb(BALL_BACKDROP))
            .child(shown)
            .child(used);
        let name = mat_library::name_input(id, cx).map(|input| {
            div()
                .debug_selector(|| "rd-mat-name".into())
                .flex_1()
                .min_w_0()
                .h(px(NAME_H))
                .flex()
                .items_center()
                .rounded(px(R_MD))
                .squircle()
                .bg(t.field_bg)
                .child(
                    Input::new(&input).appearance(false).bordered(false).focus_bordered(false).text_size(px(FS_SMALL)),
                )
        });
        let open = Button::new("rd-mat-edit-nodes", t_("render.mat.editNodes"))
            .size(Size::Row)
            .tab_stop()
            .icon("node-mix")
            .on_click({
                let id = material_id(m);
                move |_, _, cx| shader_editor::open(id.clone(), cx)
            });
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
        let mut off = Button::new("rd-mat-unassign", t_("render.mat.unassignPicked"));
        off = if worn.is_empty() {
            off.disabled(true)
        } else {
            off.on_click(move |_, _, cx| mat_library::unassign(&vp, worn.clone(), cx))
        };
        let vp = self.viewport.clone();
        let delete = Button::new("rd-mat-delete-picked", t_("render.mat.delete"))
            .variant(Variant::Danger)
            .on_click(move |_, window, cx| mat_library::delete(&vp, all.clone(), window, cx));
        let deselect = Button::new("rd-mat-deselect", t_("render.mat.deselect"))
            .on_click(|_, _, cx| mat_library::set_picks(Rows::default(), cx));
        div()
            .flex()
            .flex_col()
            .child(head(t, t_with("render.mat.picked", &[("n", ids.len().into())])))
            .child(div().flex().flex_wrap().gap(px(S_1)).child(off).child(delete).child(deselect))
    }
}

fn material_id(m: &Value) -> String {
    super::material::id_of(m).unwrap_or_default().to_string()
}

fn square_in_wide(image: Arc<RenderImage>) -> Div {
    div().size_full().flex().justify_center().child(img(image).h_full().object_fit(ObjectFit::Contain))
}
