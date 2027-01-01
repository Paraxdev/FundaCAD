//! The Environment tab's rows for where the shadow catcher lies.

#[cfg(test)]
#[path = "catcher_rows_tests.rs"]
mod tests;

use std::rc::Rc;

use gpui::*;

use super::{chip, chips, hint, row, value_field};
use crate::i18n::t as t_;
use crate::theme::{Theme, FS_SMALL, S_1};
use crate::ui::text;
use crate::viewport::catcher::{Catcher, FAR, SIDE};
use crate::viewport::Viewport;

const BOX_W: f32 = 64.;

fn number(
    t: &Theme,
    vp: &Entity<Viewport>,
    (id, label): (&'static str, String),
    now: f64,
    (lo, hi): (f64, f64),
    put: fn(&mut Catcher, f64),
    cx: &App,
) -> AnyElement {
    let (ring, vp) = (t.accent, vp.clone());
    let shown = crate::shell::history::format_value(now);
    let field = value_field::field(t, 1., id, shown.clone(), (BOX_W, value_field::H), cx)
        .debug_selector(move || id.into())
        .aria_label(label.clone())
        .tab_index(0)
        .focus_visible(move |s| s.border_color(ring))
        .on_click(move |_, _, cx| {
            if value_field::is_active(cx, id) {
                return;
            }
            let vp = vp.clone();
            let commit = Rc::new(move |v: f32, cx: &mut App| {
                // The shortest decimal of the typed f32, so 0.1 is kept as 0.1.
                let v = v.to_string().parse().unwrap_or(f64::from(v));
                vp.update(cx, |vp, cx| {
                    if let Some(mut c) = vp.catcher() {
                        put(&mut c, v);
                        vp.set_catcher(Some(c), cx);
                    }
                });
            });
            let entry = value_field::Entry::new(id, shown.clone(), (lo as f32, hi as f32), commit);
            value_field::begin(entry.tab_goes_on(), cx);
        });
    div()
        .flex()
        .items_center()
        .gap(px(S_1))
        .child(text(t, FS_SMALL).text_color(t.text_dim).child(label))
        .child(field)
        .into_any_element()
}

pub(super) fn rows(t: &Theme, vp: &Entity<Viewport>, cx: &App) -> Vec<AnyElement> {
    let placed = vp.read(cx).catcher();
    let (under, there) = (vp.clone(), vp.clone());
    let where_ = [
        chip(t, "rd-catcher-under", t_("render.catcher.under"), placed.is_none(), true)
            .debug_selector(|| "rd-catcher-under".into())
            .on_click(move |_, _, cx| under.update(cx, |v, cx| v.set_catcher(None, cx))),
        chip(t, "rd-catcher-placed", t_("render.catcher.placed"), placed.is_some(), true)
            .debug_selector(|| "rd-catcher-placed".into())
            .on_click(move |_, _, cx| {
                there.update(cx, |v, cx| {
                    if v.catcher().is_none() {
                        v.set_catcher(Some(v.catcher_under_model()), cx)
                    }
                })
            }),
    ];
    let mut out = vec![row(t, t_("field.position"), chips(where_), None)];
    if let Some(c) = placed {
        let far = (-FAR, FAR);
        let axis = |id, name: &str, k: usize, put, cx| number(t, vp, (id, name.into()), c.position[k], far, put, cx);
        let boxes = [
            axis("rd-catcher-x", "X", 0, |c: &mut Catcher, v| c.position[0] = v, cx),
            axis("rd-catcher-y", "Y", 1, |c: &mut Catcher, v| c.position[1] = v, cx),
            axis("rd-catcher-z", "Z", 2, |c: &mut Catcher, v| c.position[2] = v, cx),
            number(t, vp, ("rd-catcher-size", t_("field.size")), c.size, SIDE, |c, v| c.size = v, cx),
        ];
        out.push(row(t, String::new(), chips(boxes), None));
        out.push(hint(t, t_("render.catcher.hint")).into_any_element());
    }
    out
}
