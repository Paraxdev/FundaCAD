//! The foot of the Material tab, one line that stays put: Apply, Clear and a menu of what acts on the material itself.

use gpui::*;

use super::{apply_picks, apply_reason, mat_library, mat_target, material, Tab, Targets};
use crate::i18n::{t as t_, t_with};
use crate::overlay::{self, MenuItem, MenuRow};
use crate::shell::render_dock::{hint, Shell};
use crate::theme::{Theme, S_1, S_3};
use crate::ui::button::{Button, Size};
use crate::ui::look::Control as _;

/// The bodies and faces of `(bodies, faces)` in words, None for neither.
pub(super) fn counts((bodies, faces): (usize, usize)) -> Option<String> {
    let mut out = Vec::new();
    if bodies > 0 {
        out.push(t_with("render.mat.usedBodies", &[("n", bodies.into())]));
    }
    if faces > 0 {
        out.push(t_with("render.mat.usedFaces", &[("n", faces.into())]));
    }
    (!out.is_empty()).then(|| out.join(", "))
}

impl Shell {
    pub(super) fn foot(&self, t: &Theme, tab: &Tab, cx: &App) -> AnyElement {
        let Targets { faces, bodies, what, n } = &tab.target;
        let line = mat_target::line(&self.viewport, self.viewport.read(cx), t, &tab.target);
        let (glyph, onto) = match *what {
            "face" => ("face", counts((0, *n))),
            "body" => ("body", counts((*n, 0))),
            _ => ("check", None),
        };
        let mut apply = Button::new("rd-mat-apply", t_("render.mat.apply"))
            .size(Size::Foot)
            .tab_stop()
            .primary()
            .full_width()
            .icon(glyph);
        if let Some(onto) = onto {
            apply = apply.sub(onto);
        }
        let (vp, to_bodies, to_faces, chosen) =
            (self.viewport.clone(), bodies.clone(), faces.clone(), tab.picked.clone());
        apply = if *n > 0 && chosen.is_some() {
            apply.on_click(move |_, _, cx| apply_picks(&vp, to_faces.clone(), to_bodies.clone(), chosen.clone(), cx))
        } else {
            apply.disabled(true)
        };

        let clearable = self.viewport.read(cx).doc().is_some_and(|d| {
            let worn = material::Worn::new(d);
            if faces.is_empty() {
                bodies.iter().any(|b| worn.body(b).is_some())
            } else {
                faces.iter().any(|(b, f)| worn.face(b, *f).is_some())
            }
        });
        let (vp, from_bodies, from_faces) = (self.viewport.clone(), bodies.clone(), faces.clone());
        let clear =
            Button::new("rd-mat-clear", t_("render.mat.clearSelection")).size(Size::Foot).tab_stop().icon("minus");
        let clear = if clearable {
            clear.on_click(move |_, _, cx| apply_picks(&vp, from_faces.clone(), from_bodies.clone(), None, cx))
        } else {
            clear.disabled(true)
        };

        let vp = self.viewport.clone();
        let ids = if tab.many() { tab.picks.keys.clone() } else { tab.picked.iter().cloned().collect() };
        let more =
            Button::new("rd-mat-more", "").size(Size::Foot).tab_stop().icon("more").on_click(move |e, window, cx| {
                overlay::open_menu(window, cx, e.position(), menu(&vp, &ids));
            });
        div()
            .debug_selector(|| "rd-apply".into())
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(S_1))
            .p(px(S_3))
            .border_t_1()
            .border_color(t.line)
            .children(line)
            .child(
                div()
                    .flex()
                    .gap(px(S_1))
                    .child(div().flex_1().min_w_0().flex().child(apply))
                    .child(div().flex_none().flex().child(clear))
                    .child(
                        div()
                            .id("rd-mat-more-tip")
                            .flex_none()
                            .flex()
                            .tooltip(crate::ui::tooltip::text(t_("items.more.tip")))
                            .child(more),
                    ),
            )
            .children(apply_reason(*n, tab.picked.is_some()).map(|key| hint(t, t_(key))))
            .into_any_element()
    }
}

fn menu(vp: &Entity<crate::viewport::Viewport>, ids: &[String]) -> Vec<MenuRow> {
    let sole = (ids.len() == 1).then(|| ids[0].clone());
    let (v, v_in, v_out, v_del, all) = (vp.clone(), vp.clone(), vp.clone(), vp.clone(), ids.to_vec());
    let duplicate = MenuItem::call(t_("render.mat.duplicate"), {
        let sole = sole.clone();
        move |_, cx| {
            if let Some(id) = &sole {
                mat_library::duplicate(&v, id, cx);
            }
        }
    });
    let delete =
        MenuItem::call(t_with("render.mat.deleteMenu", &[("n", ids.len().max(1).into())]), move |window, cx| {
            mat_library::delete(&v_del, all.clone(), window, cx)
        });
    vec![
        MenuRow::Item(duplicate.icon("copy").disabled(sole.is_none())),
        MenuRow::Separator,
        MenuRow::Item(
            MenuItem::call(t_("render.mat.import"), move |window, cx| mat_library::import(&v_in, window, cx))
                .icon("import"),
        ),
        MenuRow::Item(
            MenuItem::call(t_("render.mat.exportAll"), move |window, cx| mat_library::export(&v_out, None, window, cx))
                .icon("export"),
        ),
        MenuRow::Separator,
        MenuRow::Item(delete.icon("trash").danger().disabled(ids.is_empty())),
    ]
}
