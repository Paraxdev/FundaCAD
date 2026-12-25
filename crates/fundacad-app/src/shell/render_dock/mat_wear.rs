//! The Material tab's Wear section: edges worn down to what is underneath, and dirt in the inner corners.

#[cfg(test)]
#[path = "mat_wear_tests.rs"]
mod tests;

use std::rc::Rc;

use gpui::*;
use serde_json::Value;

use super::mat_fields::{grid, slide, static_id, swatch, value_box, Fold, Setter, BOX, VALUE_W};
use super::mat_state;
use crate::i18n::t as t_;
use crate::shell::render_dock::{slider_frac, slider_value, CONTROL_R};
use crate::theme::Theme;
use crate::ui::colour_picker::ColourPicker;
use crate::viewport::material::{self, Doc};
use crate::viewport::wear::{self, Slide, Tone, Wear};
use crate::viewport::Viewport;

const KEY: &str = "wear";

fn slide_name(s: Slide) -> &'static str {
    match s {
        Slide::Amount => "shader.in.t",
        Slide::Dirt => "render.wear.dirt",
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

pub(super) fn section(t: &Theme, vp: &Entity<Viewport>, m: &Value, cx: &App) -> Option<AnyElement> {
    let id = material::id_of(m)?;
    let w = Wear::of(m.as_object()?);
    let (worn, dirty) = (w.worn(), w.dirty());
    let summary = match (worn, dirty) {
        (true, _) => format!("{:.2}", Slide::Amount.of(&w)),
        (_, true) => t_(slide_name(Slide::Dirt)),
        _ => t_("ui.switch.off"),
    };
    let fold = Fold { key: KEY, title: t_("render.wear.title"), summary, live: worn || dirty };
    Some(fold.draw(t, cx, || {
        let slide = |s: Slide| slide_row(t, vp, id, s, s.of(&w), cx);
        let mut rows = vec![slide(Slide::Amount)];
        if worn {
            rows.push(tone_row(t, vp, id, Tone::Under, w.under));
            rows.extend([Slide::Metal, Slide::Roughness].map(slide));
        }
        rows.push(slide(Slide::Dirt));
        if dirty {
            rows.push(tone_row(t, vp, id, Tone::Dirt, w.dirt));
        }
        if worn || dirty {
            rows.extend([Slide::Width, Slide::Breakup].map(slide));
        }
        rows
    }))
}

fn slide_row(t: &Theme, vp: &Entity<Viewport>, id: &str, s: Slide, now: f32, cx: &App) -> AnyElement {
    let (lo, hi) = s.range();
    let step = format!("material:{id}:{}", s.key());
    let set: Setter = Rc::new({
        let (vp, id, step) = (vp.clone(), id.to_string(), step.clone());
        move |frac, cx| {
            let v = slider_value(lo, hi, 0.01, frac);
            if (v - now).abs() > 1e-4 {
                let id = id.clone();
                mat_state::hold_open(KEY, cx);
                write(&vp, step.clone(), false, move |d| wear::set(d, &id, s, v), cx);
            }
        }
    });
    let track = slide(t, vp, static_id(format!("rd-mat-{}", s.key())), slider_frac(lo, hi, now), set);
    let shown = if s == Slide::Width { format!("{now:.1} mm") } else { format!("{now:.2}") };
    let commit = Rc::new({
        let (vp, id) = (vp.clone(), id.to_string());
        move |v, cx: &mut App| {
            let id = id.clone();
            mat_state::hold_open(KEY, cx);
            vp.update(cx, |v, _| v.close_step());
            write(&vp, step.clone(), true, move |d| wear::set(d, &id, s, v), cx)
        }
    });
    let field = format!("rd-val-{}", s.key());
    let value = value_box(t, field.clone(), field, (lo, hi), now, shown, commit, cx);
    grid(t, s.key(), t_(slide_name(s)), 0., None, track, Some(value)).into_any_element()
}

fn tone_row(t: &Theme, vp: &Entity<Viewport>, id: &str, tone: Tone, now: u32) -> AnyElement {
    let (vp, mid) = (vp.clone(), id.to_string());
    let label = match tone {
        Tone::Under => "render.wear.under",
        Tone::Dirt => "render.mat.colour",
    };
    let picker = ColourPicker::new(SharedString::from(format!("rd-mat-{}-{id}", tone.key())), now)
        .swatch(VALUE_W, BOX, CONTROL_R)
        .on_change(move |rgb, done, cx| {
            let id = mid.clone();
            let step = format!("material:{id}:{}", tone.key());
            write(&vp, step, done, move |d| wear::set_tone(d, &id, tone, rgb), cx)
        });
    let picker = swatch(t, picker, now).into_any_element();
    grid(t, tone.key(), t_(label), 0., None, picker, None).into_any_element()
}
