//! The Shapes and Dimensions lists of the Sketch Palette, FundaCAD 1's SketchShapesList.vue and
//! SketchDimensionsList.vue. Only the rows in view are built, a traced drawing has thousands.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::Shell;
use crate::i18n::{self, tr};
use crate::motion::hover_bg;
use crate::sketch::lists::{DimRow, ShapeRow};
use crate::sketch::relations::State;
use crate::theme::{
    line_of, ActiveTheme as _, Rgb, Theme, FLOAT_CHIP_RADIUS, FS_BODY, FS_MICRO, FS_SMALL, R_LG, S_1, S_2, S_3, S_4,
};
use crate::ui::field::Check;
use crate::ui::{compact, icon, text, tooltip};
use crate::viewport::{LitBy, Viewport};

const FIELD: &str = "dim:";
const SHAPE_H: f32 = 28.;
const DIM_H: f32 = 40.;
const FIELD_W: f32 = 84.;
const LIST_H: f32 = 216.;
const LIST_H_COMPACT: f32 = 320.;

#[derive(Default)]
pub(super) struct Lists {
    shapes: UniformListScrollHandle,
    dims: UniformListScrollHandle,
    pub(super) relations: UniformListScrollHandle,
    /// The selection the Shapes list last went to.
    seen: Vec<String>,
    /// What the sketch last gave each number field, so typed text stays until its own number changes.
    given: HashMap<String, String>,
    /// The number field that has the focus.
    focus: Option<String>,
}

pub(super) fn is_dim(key: &str) -> bool {
    key.starts_with(FIELD)
}

pub(super) fn field_key(row: &DimRow) -> String {
    format!("{FIELD}{}", row.slot)
}

/// A list as tall as its rows up to a bound, where it scrolls. The card around it scrolls once the list is at its end.
pub(super) fn bounded(list: UniformList, handle: &UniformListScrollHandle) -> UniformList {
    let state = handle.0.clone();
    list.with_sizing_behavior(ListSizingBehavior::Infer)
        .on_scroll(move |ev, window, cx| {
            let state = state.borrow();
            let (now, room) = (state.base_handle.offset().y, state.base_handle.max_offset().y);
            let was = now - ev.delta.pixel_delta(window.line_height()).y;
            if now.clamp(-room, Pixels::ZERO) != was {
                cx.stop_propagation();
            }
        })
        .mx(px(-S_3))
        .max_h(px(if compact::on() { LIST_H_COMPACT } else { LIST_H }))
        .track_scroll(handle)
}

impl Shell {
    /// Both sections, or none while nothing asks for them.
    pub(super) fn sketch_lists(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let v = self.viewport.read(cx);
        let palette = v.sketch_palette();
        let Some(e) = v.sketch_editor() else {
            self.follow_dims(&[], window, cx);
            return Vec::new();
        };
        let shapes = e.shape_rows();
        let dims = palette.dimensions.then(|| e.dim_rows());
        let mut out =
            vec![self.list_head(t, true, tr!("sketchPalette.shapes", n = shapes.len()), palette.shapes_open, cx)];
        if palette.shapes_open {
            out.push(self.shape_list(t, shapes));
        }
        let open = palette.dims_open && dims.is_some();
        self.follow_dims(dims.as_deref().filter(|_| open).unwrap_or_default(), window, cx);
        if let Some(dims) = dims {
            let words = tr!("sketchPalette.dimensionsCount", n = dims.len());
            out.push(self.list_head(t, false, words, open, cx));
            if open {
                out.extend(self.dim_list(t, dims, cx));
            }
        }
        out
    }

    fn list_head(&self, t: &Theme, shapes: bool, words: String, open: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = if shapes { "palette-shapes" } else { "palette-dimensions" };
        let head = div()
            .id(id)
            .debug_selector(move || id.into())
            .flex()
            .items_center()
            .gap(px(S_1))
            .mt(px(if shapes { S_4 } else { S_2 }))
            .mx(px(-S_3))
            .px(px(S_3))
            .py(px(S_2))
            .min_h(px(compact::press(0.)))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .cursor_pointer()
            .text_size(px(FS_MICRO))
            .font_weight(crate::theme::W_SEMIBOLD)
            .text_color(t.text_mute)
            .child(div().flex_1().min_w_0().truncate().child(words.to_uppercase()))
            .child(icon(if open { "caretDown" } else { "caretRight" }, S_3, t.text_mute))
            .when(shapes, |d| d.tooltip(tooltip::text(i18n::t("sketchPalette.shapesTip"))))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.commit_typed_dim(window, cx);
                this.viewport.update(cx, |v, cx| v.set_sketch_list(shapes, !open, cx));
            }));
        hover_bg(SharedString::from(format!("{id}-bg")), head, Rgb::TRANSPARENT, t.raised).into_any_element()
    }

    fn shape_list(&mut self, t: &Theme, rows: Vec<ShapeRow>) -> AnyElement {
        if rows.is_empty() {
            return none(t, "sketchPalette.shapesEmpty");
        }
        let picked: Vec<String> = rows.iter().filter(|r| r.selected).map(|r| r.id.clone()).collect();
        if self.lists.seen != picked {
            if let Some(i) = rows.iter().position(|r| r.selected && !self.lists.seen.contains(&r.id)) {
                self.lists.shapes.scroll_to_item(i, ScrollStrategy::Nearest);
            }
            self.lists.seen = picked;
        }
        let viewport = self.viewport.clone();
        let list = uniform_list("palette-shape-rows", rows.len(), move |range, _, cx| {
            let t = cx.theme().clone();
            range.map(|i| shape_row(&t, &rows[i], &viewport)).collect()
        });
        bounded(list, &self.lists.shapes).into_any_element()
    }

    /// Puts what the sketch says now into the number fields, and drops the ones whose dimension is gone.
    fn follow_dims(&mut self, rows: &[DimRow], window: &mut Window, cx: &mut Context<Self>) {
        let held: Vec<String> = self.fields.keys().filter(|k| is_dim(k)).cloned().collect();
        if held.is_empty() && self.lists.focus.is_none() {
            return;
        }
        let by_key: HashMap<String, usize> = rows.iter().enumerate().map(|(i, r)| (field_key(r), i)).collect();
        let mut focus = None;
        for key in held {
            let Some(row) = by_key.get(&key).map(|i| &rows[*i]).filter(|r| !r.dim.driven) else {
                self.fields.remove(&key);
                self.forget_problem(&key);
                self.lists.given.remove(&key);
                continue;
            };
            let input = self.fields[&key].input.clone();
            let focused = input.focus_handle(cx).is_focused(window);
            let now = self.viewport.read(cx).sketch_dim_text(&row.dim);
            let was = self.lists.given.insert(key.clone(), now.clone());
            if was.as_ref() != Some(&now) && !(focused && was.is_some_and(|w| input.read(cx).value() != w)) {
                self.forget_problem(&key);
                input.update(cx, |i, cx| {
                    i.set_value(now, window, cx);
                    if focused {
                        i.select_all(window, cx);
                    }
                });
            }
            if focused {
                focus = Some(key);
            }
        }
        if self.lists.focus != focus {
            let row = focus.as_ref().and_then(|k| by_key.get(k)).copied();
            let from = self.lists.focus.as_ref().and_then(|k| by_key.get(k)).copied();
            if let Some((i, from)) = row.zip(from) {
                // One row past the field, only a drawn row is there for the next Tab.
                let next = if i > from { (i + 1).min(rows.len() - 1) } else { i.saturating_sub(1) };
                self.lists.dims.scroll_to_item(next, ScrollStrategy::Nearest);
            }
            let lit = row.map(|i| rows[i].dim.key.clone());
            let shapes = row.map(|i| rows[i].shapes.clone());
            self.lists.focus = focus;
            // Note: this runs while the shell draws, where the viewport's own observer cannot take a change.
            let v = self.viewport.clone();
            cx.defer(move |cx| {
                v.update(cx, |v, cx| {
                    v.light_sketch_dim(lit, cx);
                    v.light_sketch_shapes(LitBy::Field, shapes, cx);
                })
            });
        }
    }

    fn dim_list(&mut self, t: &Theme, rows: Vec<DimRow>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if rows.is_empty() {
            return vec![none(t, "sketchPalette.dim.empty")];
        }
        let why = rows.iter().find_map(|r| self.inspector_problem(&field_key(r)));
        let rows = Rc::new(rows);
        let n = rows.len();
        let list = uniform_list(
            "palette-dim-rows",
            n,
            cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                let t = cx.theme().clone();
                range.map(|i| this.dim_row(&t, &rows[i], window, cx)).collect::<Vec<_>>()
            }),
        );
        let mut out = vec![bounded(list, &self.lists.dims).into_any_element()];
        out.extend(why.map(|why| {
            text(t, FS_SMALL)
                .debug_selector(|| "palette-dim-problem".into())
                .pt(px(S_1))
                .text_color(t.error)
                .child(why)
                .into_any_element()
        }));
        out
    }

    fn dim_row(&mut self, t: &Theme, r: &DimRow, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id = |part: &str| SharedString::from(format!("{part}:{}", r.slot));
        let ink = match r.state {
            Some(State::Conflict) => t.error,
            Some(State::Over) => t.warn,
            None => t.text,
        };
        let selector = format!("dim-name-{}", r.slot);
        let name = div()
            .id(id("dim-name"))
            .debug_selector(move || selector)
            .flex_1()
            .min_w_0()
            .child(
                text(t, FS_SMALL)
                    .line_height(line_of(FS_SMALL, 1.2))
                    .line_clamp(2)
                    .text_color(ink)
                    .child(r.dim.label.clone()),
            )
            .tooltip(tooltip::text(match r.state {
                Some(State::Conflict) => i18n::t("sketchPalette.rel.conflict"),
                Some(State::Over) => i18n::t("sketchPalette.rel.over"),
                None if r.dim.driven => i18n::t("sketchPalette.dim.referenceTip"),
                None => r.dim.label.clone(),
            }));
        let words = self.viewport.read(cx).sketch_dim_text(&r.dim);
        let unit = if r.dim.angle { "°" } else { crate::prefs::units::current().id() };
        let field = crate::ui::Field::number(id("dim-field")).unit(unit);
        let field = if r.dim.driven {
            use crate::ui::Control as _;
            field.value(words).disabled(true)
        } else {
            let key = field_key(r);
            if !self.fields.contains_key(&key) {
                self.lists.given.insert(key.clone(), words.clone());
            }
            let bad = self.inspector_problem(&key).is_some();
            field.input(self.field(&key, &words, window, cx)).check(if bad { Check::Error } else { Check::Fine })
        };
        let selector = format!("dim-box-{}", r.slot);
        let boxed = div()
            .debug_selector(move || selector)
            .w(px(FIELD_W))
            .flex_none()
            .flex()
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.commit_typed_dim(window, cx)));
        let group = id("dim-row");
        let actions = r.dim.constraint.map(|c| self.dim_actions(t, r, c, &group, cx));
        let slot = r.slot.clone();
        let (light, pick, lit, shapes) =
            (self.viewport.clone(), self.viewport.clone(), r.shapes.clone(), r.shapes.clone());
        let row = div()
            .id(group.clone())
            .group(group.clone())
            .h(px(compact::press(DIM_H)))
            .w_full()
            .flex()
            .items_center()
            .gap(px(S_2))
            .px(px(S_3))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .cursor_pointer()
            .child(div().relative().flex_1().min_w_0().flex().items_center().child(name).children(actions))
            .child(boxed.child(field))
            .on_hover(move |on, _, cx| {
                let ids = on.then(|| lit.clone());
                light.update(cx, |v, cx| v.light_sketch_shapes(LitBy::Dimension(slot.clone()), ids, cx));
            })
            .on_click(move |_, _, cx| pick.update(cx, |v, cx| v.select_sketch_shapes(shapes.clone(), cx)));
        hover_bg(id("dim-bg"), row, Rgb::TRANSPARENT, t.raised).into_any_element()
    }

    /// Whether the dimension drives, and its delete. They lie over the name's end, a finger sees them beside it.
    fn dim_actions(&self, t: &Theme, r: &DimRow, c: usize, group: &SharedString, cx: &mut Context<Self>) -> Div {
        let v = self.viewport.read(cx);
        let (toggle, remove) = (self.viewport.clone(), self.viewport.clone());
        let tip = if r.dim.driven { "sketchPalette.shape.driving" } else { "sketchPalette.shape.driven" };
        let sign = if r.dim.driven { "fix" } else { "measure" };
        let bound = v.sketch_dim_bound(&r.dim);
        let button = |part: &str, sign: &'static str| {
            let id = SharedString::from(format!("{part}:{}", r.slot));
            let selector = id.to_string();
            row_button(t, id, sign).debug_selector(move || selector)
        };
        div()
            .flex()
            .flex_none()
            .when(!compact::on(), |d| over_row(t, d, group).right_0())
            .when(!bound, |d| {
                d.child(button("dim-driven", sign).tooltip(tooltip::text(i18n::t(tip))).on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    toggle.update(cx, |v, cx| v.toggle_sketch_driven(c, cx));
                }))
            })
            .child(
                button("dim-del", "close")
                    .tooltip(tooltip::text(tr!("sketchPalette.rel.delete", name = r.dim.label.clone())))
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        remove.update(cx, |v, cx| v.delete_sketch_constraint(c, cx));
                    }),
            )
    }

    /// A press beside a number typed in the list sets it before the press does its own work, as Finish would drop it.
    fn commit_typed_dim(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.fields.iter().find(|(k, f)| is_dim(k) && f.input.focus_handle(cx).is_focused(window));
        if let Some(key) = typed.map(|(k, _)| k.clone()) {
            self.dim_commit(&key, cx);
        }
    }

    /// Sets what was typed in a dimension's row, or keeps it with the reason it was refused.
    pub(super) fn dim_commit(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if !is_dim(key) {
            return false;
        }
        let Some(field) = self.fields.get(key) else { return true };
        let typed = field.input.read(cx).value().to_string();
        let rows = self.viewport.read(cx).sketch_editor().map(|e| e.dim_rows()).unwrap_or_default();
        let Some(row) = rows.into_iter().find(|r| field_key(r) == key) else { return true };
        match self.viewport.update(cx, |v, cx| v.set_sketch_dim(row.dim.key, typed, cx)) {
            Ok(()) => {
                self.forget_problem(key);
                // The next draw writes it as the sketch spells it.
                self.lists.given.remove(key);
            }
            Err(why) => self.set_problem(key, why),
        }
        cx.notify();
        true
    }
}

fn none(t: &Theme, key: &str) -> AnyElement {
    text(t, FS_SMALL).pb(px(S_1)).text_color(t.text_mute).child(i18n::t(key)).into_any_element()
}

/// Shown over the words of a hovered row, so they have its whole width until then.
fn over_row<E: InteractiveElement + Styled>(t: &Theme, el: E, group: &SharedString) -> E {
    el.absolute().rounded(px(R_LG)).squircle().bg(t.raised).opacity(0.).group_hover(group.clone(), |s| s.opacity(1.))
}

fn row_button(t: &Theme, id: SharedString, sign: &'static str) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(t.hit(S_4 + S_1)))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(icon(sign, S_3, t.text_mute))
}

fn shape_row(t: &Theme, r: &ShapeRow, viewport: &Entity<Viewport>) -> AnyElement {
    let (light, pick, remove) = (viewport.clone(), viewport.clone(), viewport.clone());
    let row_id = r.id.clone();
    let (lit, id, gone) = (vec![r.id.clone()], r.id.clone(), r.id.clone());
    let part = |p: &str| SharedString::from(format!("{p}:{}", r.id));
    let (group, name) = (part("shape-row"), r.name());
    let (sel, del) = (group.to_string(), part("shape-del").to_string());
    let hint = r.hint();
    let row = div()
        .id(group.clone())
        .debug_selector(move || sel)
        .group(group.clone())
        .relative()
        .h(px(compact::press(SHAPE_H)))
        .w_full()
        .flex()
        .items_center()
        .gap(px(S_2))
        .px(px(S_3))
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .cursor_pointer()
        .child(icon(r.icon(), S_4 - 2., if r.selected { t.accent } else { t.text_dim }))
        .child(text(t, FS_BODY).flex_none().text_color(t.text).child(name.clone()))
        .child(text(t, FS_SMALL).flex_1().min_w_0().truncate().text_right().text_color(t.text_mute).child(hint))
        .child(
            row_button(t, part("shape-del"), "close")
                .debug_selector(move || del)
                .when(!compact::on(), |d| over_row(t, d, &group).right(px(S_2)))
                .tooltip(tooltip::text(tr!("sketchPalette.rel.delete", name = name)))
                .on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    remove.update(cx, |v, cx| v.delete_sketch_shape(&gone, cx));
                }),
        )
        .on_hover(move |on, _, cx| {
            let ids = on.then(|| lit.clone());
            light.update(cx, |v, cx| v.light_sketch_shapes(LitBy::Shape(row_id.clone()), ids, cx));
        })
        .on_click(move |ev, _, cx| {
            let m = ev.modifiers();
            pick.update(cx, |v, cx| v.pick_sketch_shape(&id, m.shift || m.control || m.platform, cx));
        });
    let (rest, hover) = if r.selected { (t.accent_wash, t.accent.alpha(0.24)) } else { (Rgb::TRANSPARENT, t.raised) };
    hover_bg(part("shape-bg"), row, rest, hover).into_any_element()
}

#[cfg(test)]
#[path = "sketch_lists_tests.rs"]
mod tests;
