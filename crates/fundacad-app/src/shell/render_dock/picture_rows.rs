//! The Camera tab's rows for the shape and size of the picture, beside its frame in the view.

#[cfg(test)]
#[path = "picture_rows_tests.rs"]
mod tests;

use std::rc::Rc;

use gpui::*;

use super::{chip, chips, dock_state, hint, row, shot_size_text, value_field, DockState};
use crate::i18n::{t as t_, tr};
use crate::theme::{Theme, FS_SMALL, S_1};
use crate::ui::text;
use crate::viewport::picture_frame::{self, Size};
use crate::viewport::Viewport;

const BOX_W: f32 = 52.;

fn set(size: Option<Size>, cx: &mut App) {
    picture_frame::store(size);
    cx.refresh_windows();
}

fn side_box(
    t: &Theme,
    id: &'static str,
    label: String,
    now: u32,
    enabled: bool,
    put: fn(Size, u32) -> Size,
    cx: &App,
) -> AnyElement {
    let ring = t.accent;
    let field = value_field::field(t, 1., id, now.to_string(), (BOX_W, value_field::H), cx)
        .debug_selector(move || id.into())
        .aria_label(label);
    if !enabled {
        return div().opacity(0.5).child(div().occlude().child(field)).into_any_element();
    }
    let (lo, hi) = picture_frame::SIDE;
    field
        .tab_index(0)
        .focus_visible(move |s| s.border_color(ring))
        .on_click(move |_, _, cx| {
            if value_field::is_active(cx, id) {
                return;
            }
            let commit = Rc::new(move |v: f32, cx: &mut App| {
                if let Some(size) = picture_frame::wanted() {
                    set(Some(put(size, v.round() as u32)), cx);
                }
            });
            let entry = value_field::Entry::new(id, now.to_string(), (lo as f32, hi as f32), commit);
            value_field::begin(entry.tab_goes_on(), cx);
        })
        .into_any_element()
}

/// The rows, greyed with `idle` off while a picture is traced. `traced` is what Save picture will do.
pub(super) fn rows(t: &Theme, vp: &Entity<Viewport>, traced: bool, idle: bool, cx: &App) -> Vec<AnyElement> {
    let scale = cx.try_global::<DockState>().map_or_else(|| DockState::default().scale, |s| s.scale);
    let want = picture_frame::wanted();
    let shape = want.and_then(picture_frame::shape_of);
    let pick = |id: usize, label: String, on: bool, to: Option<Size>| {
        let c = chip(t, ("rd-shape", id), label, on, idle);
        if idle {
            c.on_click(move |_, _, cx| set(to.map(|s| picture_frame::shaped(s, picture_frame::wanted())), cx))
        } else {
            c
        }
    };
    let mut shapes = vec![pick(0, t_("render.tracer.view"), want.is_none(), None)];
    for (i, s) in picture_frame::SHAPES.into_iter().enumerate() {
        shapes.push(pick(i + 1, format!("{}:{}", s.0, s.1), shape == Some(s), Some(s)));
    }
    let size = match want {
        None => {
            let scales = [1u8, 2, 3, 4].map(|s| {
                let c = chip(t, ("rd-scale", s as usize), format!("{s}×"), s == scale, idle);
                if !idle {
                    return c;
                }
                c.on_click(move |_, _, cx| {
                    dock_state(cx).scale = s;
                    cx.refresh_windows();
                })
            });
            chips(scales).into_any_element()
        }
        Some((w, h)) => {
            let word = |s: &'static str| text(t, FS_SMALL).text_color(t.text_mute).child(s);
            div()
                .flex()
                .items_center()
                .gap(px(S_1))
                .child(side_box(t, "rd-picture-w", t_("refImage.width"), w, idle, picture_frame::widened, cx))
                .child(word("×"))
                .child(side_box(t, "rd-picture-h", t_("refImage.height"), h, idle, |s, h| (s.0, h), cx))
                .child(word("px"))
                .into_any_element()
        }
    };
    let made = vp.read(cx).picture_size(f32::from(scale), traced);
    let made = made.or_else(|| vp.read(cx).picture_size(f32::from(scale), false)).unwrap_or_default();
    let line = match want {
        None => Some(tr!("render.camera.pixels", size = shot_size_text(made))),
        Some(want) if made != want && made.0 > 0 => Some(tr!("render.camera.smaller", size = shot_size_text(made))),
        Some(_) => None,
    };
    let mut out =
        vec![row(t, t_("render.camera.shape"), chips(shapes), None), row(t, t_("render.camera.size"), size, None)];
    out.extend(line.map(|l| hint(t, l).into_any_element()));
    out
}
