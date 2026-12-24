//! The Material tab's Wear section: edges worn down to what is underneath, and dirt in the inner corners.

#[cfg(test)]
#[path = "mat_wear_tests.rs"]
mod tests;

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::Value;

use super::super::custom_env::own_step;
use super::{field_row, head, row, slider, slider_frac, slider_value, static_id, value_field};
use crate::i18n::t as t_;
use crate::theme::{Theme, FS_MICRO, S_1, S_2, S_3, S_4};
use crate::ui::colour_picker::ColourPicker;
use crate::ui::{icon, text};
use crate::viewport::material::{self, Doc};
use crate::viewport::wear::{self, Slide, Tone, Wear};
use crate::viewport::Viewport;

fn slide_name(s: Slide) -> &'static str {
    match s {
        Slide::Amount | Slide::Dirt => "shader.in.t",
        Slide::Width => "render.wear.width",
        Slide::Breakup => "render.wear.breakup",
        Slide::Metal => "render.mat.metalness",
        Slide::Roughness => "render.mat.roughness",
    }
}

fn write(
    vp: &Entity<Viewport>,
    step: String,
    done: bool,
    f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
    cx: &mut App,
) {
    vp.update(cx, |v, cx| {
        if let Err(e) = v.edit_step(Some(step), Some(t_("render.tab.material")), f, cx) {
            log::warn!("wear: {e}");
        }
        if done {
            v.close_step();
        }
    });
}

pub(super) fn section(t: &Theme, vp: &Entity<Viewport>, m: &Value, cx: &App) -> Option<Div> {
    let id = material::id_of(m)?;
    let w = Wear::of(m.as_object()?);
    let slide = |s: Slide| slide_row(t, vp, id, s, s.of(&w), cx);
    let tone = |tone: Tone, label: &str, now: u32| tone_row(t, vp, id, tone, t_(label), now);
    let title = |name: &'static str, label: &str| {
        div()
            .flex()
            .items_start()
            .gap(px(S_1))
            .mt(px(S_3))
            .child(icon(name, S_4, t.text_mute))
            .child(head(t, t_(label)))
    };
    Some(
        div()
            .debug_selector(|| "rd-wear".into())
            .flex()
            .flex_col()
            .child(title("edge", "render.wear.title"))
            .child(slide(Slide::Amount))
            .when(w.worn() || w.dirty(), |d| d.child(slide(Slide::Width)).child(slide(Slide::Breakup)))
            .when(w.worn(), |d| {
                d.child(tone(Tone::Under, "render.wear.under", w.under))
                    .child(slide(Slide::Metal))
                    .child(slide(Slide::Roughness))
            })
            .child(title("angle", "render.wear.dirt"))
            .child(slide(Slide::Dirt))
            .when(w.dirty(), |d| d.child(tone(Tone::Dirt, "render.mat.colour", w.dirt))),
    )
}

fn slide_row(t: &Theme, vp: &Entity<Viewport>, id: &str, s: Slide, now: f32, cx: &App) -> AnyElement {
    let (lo, hi) = s.range();
    let step = format!("material:{id}:{}", s.key());
    let set = Rc::new({
        let (vp, id, step) = (vp.clone(), id.to_string(), step.clone());
        move |frac: f32, cx: &mut App| {
            let v = slider_value(lo, hi, 0.01, frac);
            if (v - now).abs() > 1e-4 {
                let id = id.clone();
                write(&vp, step.clone(), false, move |d| wear::set(d, &id, s, v), cx);
            }
        }
    });
    let field_id = format!("rd-val-wear-{}", s.key());
    let shown = if s == Slide::Width { format!("{now:.1} mm") } else { format!("{now:.2}") };
    let track = slider(t, static_id(format!("rd-mat-{}", s.key())), slider_frac(lo, hi, now), Some(set));
    let track = own_step(vp, track);
    let (vp, id) = (vp.clone(), id.to_string());
    let value = value_field::field(t, 1.0, &field_id, shown, (value_field::W, value_field::H), cx)
        .debug_selector({
            let name = field_id.clone();
            move || name
        })
        .on_click(move |_, _, cx| {
            if value_field::is_active(cx, &field_id) {
                return;
            }
            let (vp, id, step) = (vp.clone(), id.clone(), step.clone());
            let commit = Rc::new(move |v, cx: &mut App| {
                let id = id.clone();
                vp.update(cx, |v, _| v.close_step());
                write(&vp, step.clone(), true, move |d| wear::set(d, &id, s, v), cx)
            });
            value_field::begin(value_field::Entry::new(field_id.clone(), format!("{now:.2}"), (lo, hi), commit), cx);
        });
    field_row(t, t_(slide_name(s)), track, value)
}

fn tone_row(t: &Theme, vp: &Entity<Viewport>, id: &str, tone: Tone, label: String, now: u32) -> AnyElement {
    let (vp, mid) = (vp.clone(), id.to_string());
    let picker = ColourPicker::new(SharedString::from(format!("rd-mat-{}-{id}", tone.key())), now).on_change(
        move |rgb, done, cx| {
            let id = mid.clone();
            let step = format!("material:{id}:{}", tone.key());
            write(&vp, step, done, move |d| wear::set_tone(d, &id, tone, rgb), cx)
        },
    );
    let code = text(t, FS_MICRO).text_color(t.text_mute).child(format!("#{now:06x}"));
    row(t, label, div().flex().items_center().gap(px(S_2)).child(picker).child(code), None)
}
