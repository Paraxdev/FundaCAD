//! RenderMaterials.vue: the library's tiles, the picked material's fields and Apply for the selected bodies.

#[cfg(test)]
#[path = "materials_tests.rs"]
mod tests;

use std::rc::Rc;
use std::sync::Arc;

use fundacad_tracer::PageMaterial;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::Value;

use super::previews::{self, key::appearance_key, Scope, Shown};
use super::{chip, edit, head, hint, row, slider, slider_frac, slider_value, Shell, DISABLED};
use crate::i18n::{t as t_, t_with};
use crate::selection::Pick;
use crate::shell::view_controls::widgets;
use crate::theme::{
    Theme, FLOAT_CHIP_RADIUS, FLOAT_TILE_RADIUS, FS_MICRO, FS_SMALL, R_PILL, R_SM, S_0, S_1, S_2, S_4, S_6, S_7,
};
use crate::ui::colour_picker::ColourPicker;
use crate::ui::look::Control as _;
use crate::ui::{button::Button, icon, text};
use crate::viewport::material::{self, Colour, Field, Finish, TINT_DEPTH_RANGE};
use crate::viewport::material_drop::{self, MaterialCarried};
use crate::viewport::studio::{LAYER_HEIGHT_STEP, MAX_LAYER_HEIGHT, MIN_LAYER_HEIGHT};
use crate::viewport::trace::feed::page_material;
use crate::viewport::Viewport;
use gpui_kit::component::tooltip::Tooltip;

#[derive(Default)]
struct Picked(Option<String>);

impl Global for Picked {}

fn picked(cx: &App) -> Option<String> {
    cx.try_global::<Picked>().and_then(|p| p.0.clone())
}

/// The whole bodies the selection holds, as FundaCAD 1's browser.selectedBodyIds.
pub fn selected_bodies(picks: &[Pick]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in picks {
        if let Pick::Body { body } = p {
            if !out.contains(body) {
                out.push(body.clone());
            }
        }
    }
    out
}

/// The material every selected body wears, None when they differ or wear none.
pub fn worn_by(doc: Option<&material::Doc>, bodies: &[String]) -> Option<String> {
    let doc = doc?;
    let first = material::body_material(doc, bodies.first()?)?;
    bodies.iter().all(|b| material::body_material(doc, b).as_deref() == Some(first.as_str())).then_some(first)
}

pub fn finish_words(f: &Finish) -> String {
    let (gloss, kind) = material::finish_label(f);
    let gloss = t_(&format!("render.mat.finish.{gloss}"));
    match kind {
        Some(k) => t_with(
            "render.mat.finish.pair",
            &[("gloss", gloss.into()), ("kind", t_(&format!("render.mat.finish.{k}")).into())],
        ),
        None => gloss,
    }
}

fn apply(viewport: &Entity<Viewport>, bodies: Vec<String>, id: Option<String>, cx: &mut App) {
    if bodies.is_empty() {
        return;
    }
    viewport.update(cx, |v, cx| {
        let edited = v.edit_step(
            None,
            Some(t_("render.tab.material")),
            move |d| {
                material::assign(d, &bodies, id.as_deref());
                Ok(())
            },
            cx,
        );
        if let Err(e) = edited {
            log::warn!("material: not applied: {e}");
        }
    });
}

fn set_field(viewport: &Entity<Viewport>, id: String, field: Field, value: f32, cx: &mut App) {
    viewport.update(cx, |v, cx| {
        let key = format!("material:{id}:{}", field.key());
        let edited = v.edit_step(
            Some(key),
            Some(t_("render.tab.material")),
            move |d| material::set_field(d, &id, field, value),
            cx,
        );
        if let Err(e) = edited {
            log::warn!("material: {} not set: {e}", field.key());
        }
    });
}

fn set_radius(viewport: &Entity<Viewport>, id: String, channel: usize, value: f32, cx: &mut App) {
    viewport.update(cx, |v, cx| {
        let edited = v.edit_step(
            Some(format!("material:{id}:subsurfaceRadius")),
            Some(t_("render.tab.material")),
            move |d| material::set_subsurface_channel(d, &id, channel, value),
            cx,
        );
        if let Err(e) = edited {
            log::warn!("material: subsurfaceRadius not set: {e}");
        }
    });
}

/// A drag writes under one key so it folds into one undo step, closed when the pick is done so the next is its own.
fn set_colour(viewport: &Entity<Viewport>, id: String, which: Colour, rgb: Option<u32>, done: bool, cx: &mut App) {
    viewport.update(cx, |v, cx| {
        let edited = v.edit_step(
            Some(format!("material:{id}:{}", which.key())),
            Some(t_("render.tab.material")),
            move |d| material::set_colour(d, &id, which, rgb),
            cx,
        );
        if let Err(e) = edited {
            log::warn!("material: {} not set: {e}", which.key());
        }
        if done {
            v.close_step();
        }
    });
}

fn set_depth(viewport: &Entity<Viewport>, id: String, mm: f32, cx: &mut App) {
    viewport.update(cx, |v, cx| {
        let edited = v.edit_step(
            Some(format!("material:{id}:attenuationDistance")),
            Some(t_("render.tab.material")),
            move |d| material::set_tint_depth(d, &id, mm),
            cx,
        );
        if let Err(e) = edited {
            log::warn!("material: attenuationDistance not set: {e}");
        }
    });
}

/// The tint depth slider's write for a press at `frac`, None when it lands on the depth shown.
pub fn depth_write(stored: f32, frac: f32) -> Option<f32> {
    let (lo, hi) = TINT_DEPTH_RANGE;
    let v = slider_value(lo, hi, 1.0, frac);
    ((v - stored.clamp(lo, hi)).abs() > 1e-4).then_some(v)
}

const SCATTER_MIN: f32 = 0.01;

pub fn shows_scatter(f: &Finish) -> bool {
    f.subsurface_weight > 0.0
}

pub fn channel_frac(stored: f32) -> f32 {
    slider_frac(SCATTER_MIN, 1.0, stored)
}

/// Compared with the value the thumb shows, so a click on the thumb of a radius stored above the track keeps it.
pub fn channel_write(stored: f32, frac: f32) -> Option<f32> {
    let v = slider_value(SCATTER_MIN, 1.0, 0.01, frac);
    ((v - stored.clamp(SCATTER_MIN, 1.0)).abs() > 1e-4).then_some(v)
}

fn ball(color: u32, size: f32) -> Div {
    div().size(px(size)).flex_none().rounded(px(R_PILL)).bg(rgb(color))
}

fn preview(shown: Shown<Arc<RenderImage>>, color: u32, side: f32, dot: f32) -> Div {
    let frame = div().size(px(side)).flex_none().flex().items_center().justify_center();
    match shown {
        Shown::Image(i) | Shown::Held(i) => frame
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .overflow_hidden()
            .child(img(i).size_full().rounded(px(FLOAT_CHIP_RADIUS)).object_fit(ObjectFit::Cover)),
        Shown::Dot => frame.child(ball(color, dot)),
    }
}

/// As FC1's library tile, the preview fills the tile's width; without a render it is a flat colour square, not an
/// empty box that reads as a failed image.
fn tile_preview(shown: Shown<Arc<RenderImage>>, color: u32, t: &Theme) -> Div {
    let frame = div().w_full().aspect_square().flex_none().rounded(px(R_SM)).squircle().overflow_hidden();
    match shown {
        Shown::Image(i) | Shown::Held(i) => {
            frame.bg(rgb(BALL_BACKDROP)).child(img(i).size_full().rounded(px(R_SM)).object_fit(ObjectFit::Cover))
        }
        Shown::Dot => frame.border_1().border_color(t.line).bg(rgb(color)),
    }
}

const BALL_BACKDROP: u32 = 0x24272b;

impl Shell {
    pub(super) fn material_tab(&self, t: &Theme, cx: &App) -> Vec<AnyElement> {
        let v = self.viewport.read(cx);
        let doc = v.doc();
        let library = material::library(doc);
        let bodies = selected_bodies(&v.selection().picks);
        let worn = worn_by(doc, &bodies);
        let bloom_on = v.display().trace.bloom > 0.0;
        let picked = picked(cx)
            .filter(|id| library.iter().any(|m| material::id_of(m) == Some(id.as_str())))
            .or_else(|| worn.clone());
        let scope: Scope = (self.viewport.entity_id().as_u64(), v.opened());
        let looks: Vec<(String, String, PageMaterial)> = library
            .iter()
            .filter_map(|m| {
                let f = material::finish_of(m)?;
                let page = page_material(Some(&f));
                Some((material::id_of(m)?.to_string(), appearance_key(&page), page))
            })
            .collect();
        let picked_first = looks.iter().filter(|l| picked.as_deref() == Some(l.0.as_str()));
        let others = looks.iter().filter(|l| picked.as_deref() != Some(l.0.as_str()));
        previews::want(picked_first.chain(others).map(|l| (l.1.clone(), l.2.clone())).collect(), cx);

        let search = div()
            .flex()
            .items_center()
            .gap(px(S_1))
            .px(px(S_2))
            .py(px(S_1))
            .border_1()
            .border_color(t.line)
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .bg(t.panel_2)
            .opacity(DISABLED)
            .child(icon("search", S_4, t.text_mute))
            .child(text(t, FS_SMALL).text_color(t.text_mute).child(t_("render.mat.search")));

        let key_of = |id: &str| looks.iter().find(|l| l.0 == id).map(|l| l.1.as_str()).unwrap_or_default();
        let tiles = library.iter().filter_map(|m| {
            let id = material::id_of(m)?.to_string();
            let f = material::finish_of(m)?;
            let shown = previews::shown(scope, &id, key_of(&id), cx);
            let name = material::name_of(m).to_string();
            let words = finish_words(&f);
            let on = picked.as_deref() == Some(id.as_str());
            let is_worn = worn.as_deref() == Some(id.as_str());
            let (vp, apply_to) = (self.viewport.clone(), bodies.clone());
            let carried = MaterialCarried { id: id.clone(), name: name.clone().into(), color: f.base_color };
            Some(
                div()
                    .id(SharedString::from(format!("rd-mat-{id}")))
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(S_0))
                    .p(px(S_1))
                    .border_1()
                    .rounded(px(FLOAT_TILE_RADIUS))
                    .squircle()
                    .border_color(if on { t.accent } else { t.line })
                    .bg(if on { t.accent_tint_2 } else { t.panel_2 })
                    .cursor_pointer()
                    .child(tile_preview(shown, f.base_color, t))
                    .child(text(t, FS_MICRO).w_full().truncate().text_color(t.text_mute).child(words))
                    .child(text(t, FS_SMALL).w_full().truncate().child(name))
                    .when(is_worn, |d| {
                        d.child(div().absolute().top(px(S_2)).right(px(S_2)).child(icon(
                            "check",
                            S_2 + S_1,
                            t.accent_hot,
                        )))
                    })
                    .on_drag(carried, |c, _, _, cx| material_drop::ghost(c, cx))
                    .tooltip(|window, cx| Tooltip::new(t_("render.mat.tileDrag")).build(window, cx))
                    .on_click(move |e, _, cx| {
                        cx.set_global(Picked(Some(id.clone())));
                        if e.click_count() >= 2 {
                            apply(&vp, apply_to.clone(), Some(id.clone()), cx);
                        }
                        cx.refresh_windows();
                    }),
            )
        });
        let grid = div().grid().grid_cols(2).gap(px(S_2)).children(tiles);
        let lib_head = head(t, format!("{} {}", t_("render.mat.library"), library.len()));
        let mut out = vec![
            search.into_any_element(),
            div().flex().flex_col().child(lib_head).child(grid).into_any_element(),
            hint(t, t_("render.mat.howto")).into_any_element(),
        ];

        if let Some((m, f)) = picked.as_ref().and_then(|id| {
            let m = library.iter().find(|m| material::id_of(m) == Some(id.as_str()))?;
            Some((m, material::finish_of(m)?))
        }) {
            let id = material::id_of(m).unwrap_or_default();
            let shown = previews::shown(scope, id, key_of(id), cx);
            out.push(self.material_fields(t, m, &f, shown, bloom_on).into_any_element());
        }

        let n = bodies.len();
        let vp = self.viewport.clone();
        let target = picked.clone();
        let apply_to = bodies.clone();
        let mut apply_button =
            Button::new("rd-mat-apply", t_with("render.mat.applyTo", &[("what", "body".into()), ("n", n.into())]))
                .primary()
                .full_width();
        apply_button = if n > 0 && target.is_some() {
            apply_button.on_click(move |_, _, cx| apply(&vp, apply_to.clone(), target.clone(), cx))
        } else {
            apply_button.disabled(true)
        };
        let vp = self.viewport.clone();
        let clear_from = bodies.clone();
        let mut clear = Button::new("rd-mat-clear", t_("render.mat.clearSelection"));
        clear = if bodies.iter().any(|b| doc.is_some_and(|d| material::body_material(d, b).is_some())) {
            clear.on_click(move |_, _, cx| apply(&vp, clear_from.clone(), None, cx))
        } else {
            clear.disabled(true)
        };
        out.push(
            div()
                .flex()
                .flex_col()
                .gap(px(S_1))
                .child(div().flex().gap(px(S_1)).child(div().flex_1().child(apply_button)).child(clear))
                .when(n == 0, |d| d.child(hint(t, t_("render.mat.applyReason"))))
                .into_any_element(),
        );
        out.push(self.printed_section(t, cx));
        out
    }

    /// The Printed look: the switch and its layer height.
    fn printed_section(&self, t: &Theme, cx: &App) -> AnyElement {
        let studio = self.viewport.read(cx).display().studio;
        let vp = self.viewport.clone();
        let toggle = widgets::toggle(t, "rd-printed", t_("render.printed.toggle"), studio.printed, true)
            .mx(-px(S_2))
            .on_click(move |_, _, cx| edit(&vp, cx, |d| d.studio.printed = !d.studio.printed));
        let vp = self.viewport.clone();
        let set_height: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
            let h = slider_value(MIN_LAYER_HEIGHT, MAX_LAYER_HEIGHT, LAYER_HEIGHT_STEP, f);
            if (vp.read(cx).display().studio.layer_height - h).abs() > 1e-4 {
                edit(&vp, cx, |d| d.studio.layer_height = h);
            }
        });
        let frac = slider_frac(MIN_LAYER_HEIGHT, MAX_LAYER_HEIGHT, studio.layer_height);
        let height = row(
            t,
            t_("toolbox.field.layerHeight"),
            slider(t, "rd-layer-height", frac, studio.printed.then_some(set_height)),
            Some(format!("{:.2} mm", studio.layer_height)),
        );
        div()
            .flex()
            .flex_col()
            .child(head(t, t_("render.printed.title")))
            .child(toggle)
            .child(height)
            .child(hint(t, t_("render.printed.hint")))
            .into_any_element()
    }

    fn picker(&self, id: &str, which: Colour, value: u32) -> ColourPicker {
        let (vp, id) = (self.viewport.clone(), id.to_string());
        ColourPicker::new(SharedString::from(format!("rd-mat-{}-{id}", which.key())), value)
            .on_change(move |rgb, done, cx| set_colour(&vp, id.clone(), which, Some(rgb), done, cx))
    }

    fn material_fields(&self, t: &Theme, m: &Value, f: &Finish, shown: Shown<Arc<RenderImage>>, bloom_on: bool) -> Div {
        let id = material::id_of(m).unwrap_or_default().to_string();
        let colour = div()
            .flex()
            .items_center()
            .gap(px(S_2))
            .child(preview(shown, f.base_color, 2. * S_6, S_7 + S_2))
            .child(self.picker(&id, Colour::Base, f.base_color))
            .child(text(t, FS_MICRO).text_color(t.text_mute).child(format!("#{:06x}", f.base_color)));
        let tinted = material::has_tint(m);
        let tint = |d: Div| {
            let shown = if tinted { f.absorption_color } else { 0xffffff };
            let (vp, mid) = (self.viewport.clone(), id.clone());
            let clear = chip(t, "rd-mat-tint-clear", t_("render.mat.clearColour"), false, true)
                .on_click(move |_, _, cx| set_colour(&vp, mid.clone(), Colour::Tint, None, true, cx));
            let control = div()
                .flex()
                .items_center()
                .gap(px(S_2))
                .child(self.picker(&id, Colour::Tint, shown))
                .when(tinted, |d| d.child(text(t, FS_MICRO).text_color(t.text_mute).child(format!("#{shown:06x}"))))
                .when(tinted, |d| d.child(clear));
            let d = d.child(row(t, t_("render.mat.tint"), control, None));
            if !tinted {
                return d;
            }
            let (vp, mid) = (self.viewport.clone(), id.clone());
            let now = f.absorption_distance;
            let set: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |frac, cx| {
                if let Some(mm) = depth_write(now, frac) {
                    set_depth(&vp, mid.clone(), mm, cx);
                }
            });
            let (lo, hi) = TINT_DEPTH_RANGE;
            let label = t_with("render.mat.tintDepth", &[("mm", format!("{}", now.clamp(lo, hi).round()).into())]);
            d.child(row(t, label, slider(t, "rd-mat-tint-depth", slider_frac(lo, hi, now), Some(set)), None))
        };
        let field_row = |field: Field, label: &str, slider_id: &'static str| {
            let vp = self.viewport.clone();
            let id = id.clone();
            let now = field.of(f);
            let (lo, hi) = field.range();
            let set: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |frac, cx| {
                let v = ((lo + frac * (hi - lo)) * 100.).round() / 100.;
                if (v - now).abs() > 1e-4 {
                    set_field(&vp, id.clone(), field, v, cx);
                }
            });
            let frac = (now - lo) / (hi - lo);
            row(t, t_(label), slider(t, slider_id, frac, Some(set)), Some(format!("{now:.2}")))
        };
        let scatter = |d: Div| {
            let swatch = material::scatter_swatch(f.subsurface_radius);
            let colour = div()
                .flex()
                .items_center()
                .gap(px(S_2))
                .child(ball(swatch, S_4))
                .child(text(t, FS_MICRO).text_color(t.text_mute).child(format!("#{swatch:06x}")));
            let channels = [("R", "rd-mat-scatter-r"), ("G", "rd-mat-scatter-g"), ("B", "rd-mat-scatter-b")];
            let label = text(t, FS_SMALL).text_color(t.text_dim).child(t_("render.mat.subsurfaceColour"));
            d.child(div().flex().items_center().gap(px(S_2)).mb(px(S_1)).child(label).child(colour)).children(
                channels.into_iter().enumerate().map(|(channel, (label, slider_id))| {
                    let (vp, id) = (self.viewport.clone(), id.clone());
                    let now = f.subsurface_radius[channel];
                    let set: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |frac, cx| {
                        if let Some(v) = channel_write(now, frac) {
                            set_radius(&vp, id.clone(), channel, v, cx);
                        }
                    });
                    row(t, label.into(), slider(t, slider_id, channel_frac(now), Some(set)), Some(format!("{now:.2}")))
                }),
            )
        };
        div()
            .flex()
            .flex_col()
            .child(head(t, material::name_of(m).to_string()))
            .child(row(t, t_("render.mat.colour"), colour, None))
            .child(field_row(Field::Metallic, "render.mat.metalness", "rd-mat-metalness"))
            .child(field_row(Field::Roughness, "render.mat.roughness", "rd-mat-roughness"))
            .child(field_row(Field::Transmission, "render.mat.transmission", "rd-mat-transmission"))
            .when(f.transmission_weight > 0.0, |d| d.child(field_row(Field::Ior, "render.mat.iorLabel", "rd-mat-ior")))
            .when(f.transmission_weight > 0.0, tint)
            .child(field_row(Field::Subsurface, "render.mat.subsurface", "rd-mat-subsurface"))
            .when(shows_scatter(f), scatter)
            .child(field_row(Field::Emission, "render.mat.emission", "rd-mat-emission"))
            .when(f.emission_strength > 0.0 && !bloom_on, |d| d.child(hint(t, t_("render.mat.emissionBloom"))))
            .child(field_row(Field::Coat, "render.mat.clearcoat", "rd-mat-clearcoat"))
    }
}
