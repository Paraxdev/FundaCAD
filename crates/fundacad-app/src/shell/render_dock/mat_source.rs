//! What feeds an input of the material: the socket button left of its control, and the settings of the node plugged
//! into it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::Value;

use super::mat_fields::{grid, icon_button, slide, static_id, Edited, Setter, BOX, VALUE_W};
use super::mat_state;
use crate::i18n::t as t_;
use crate::motion::{self, Paint};
use crate::shell::render_dock::source_picker::{self, For};
use crate::shell::render_dock::{
    curve_editor, hint, knob_moves, picture_node, ramp_editor, script_node, shader_editor, slider_frac, Shell,
    CONTROL_R,
};
use crate::theme::{Theme, DOCK_LABEL_W, FS_SMALL, S_1, S_2};
use crate::ui::colour_picker::ColourPicker;
use crate::ui::{compact, icon, text, tooltip, Choice, Select};
use crate::viewport::material::Finish;
use crate::viewport::shader_graph::{self, Edit, Node, Param};
use crate::viewport::{shader_guide, shader_program};

/// How far the settings of a plugged node sit in from the row they belong to.
const INDENT: f32 = S_2 + 1.;

/// A button as tall as a field with a short text in it, for a choice or the name of a source.
fn word_button(t: &Theme, id: &str, tip: Option<String>) -> Stateful<Div> {
    let name = id.to_string();
    text(t, FS_SMALL)
        .id(SharedString::from(id.to_string()))
        .debug_selector(move || name)
        .tab_index(0)
        .focus_visible({
            let ring = t.accent;
            move |s| s.border_color(ring)
        })
        .h(px(compact::press(BOX)))
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(S_1))
        .px(px(S_2 - 2.))
        .border_1()
        .rounded(px(CONTROL_R))
        .squircle()
        .cursor_pointer()
        .when_some(tip, |d, tip| d.tooltip(tooltip::text(tip)))
}

fn word_paint(t: &Theme, id: &str, el: Stateful<Div>) -> AnyElement {
    let (rest, lifted) = (Paint::new(t.panel_2, t.text_dim, t.line), Paint::new(t.raised, t.text, t.line_strong));
    motion::tinted(SharedString::from(format!("{id}-wash")), el, false, rest, lifted, lifted).into_any_element()
}

impl Shell {
    /// The socket of an input, filled while something is plugged into it. None for an input the renderers cannot draw
    /// a link into, the hint under the fields names those once linked.
    pub(super) fn socket(
        &self,
        t: &Theme,
        e: &Edited,
        input: &shader_graph::Input,
        plugged: bool,
    ) -> Option<AnyElement> {
        if !shader_program::drawn(input.key) {
            return None;
        }
        let (vp, material) = (self.viewport.clone(), e.id.clone());
        let what = For::Input { to: e.bsdf.clone(), input: input.key.into(), panel: true };
        let (glyph, tip) = if plugged { ("link", "shader.pick.change") } else { ("plus", "shader.plug") };
        let drawn = Rc::new(Cell::new(Bounds::default()));
        let at = drawn.clone();
        let place = canvas(move |b, _, _| at.set(b), |_, _, _, _| ()).absolute().inset_0();
        let el = icon_button(t, &format!("rd-plug-{}", input.key), glyph, plugged, t_(tip)).on_click(
            move |_, window, cx| {
                // Beside the row, its label and the dock's edge stay in sight.
                let at = drawn.get().origin - point(px(DOCK_LABEL_W + S_1), Pixels::ZERO);
                source_picker::open(&vp, &material, what.clone(), source_picker::beside(at), window, cx);
            },
        );
        Some(div().relative().flex_none().child(el).child(place).into_any_element())
    }

    /// An input fed by a node: its source in place of the control, folded by a click, over the source's settings.
    pub(super) fn linked_input(
        &self,
        t: &Theme,
        e: &Edited,
        input: &shader_graph::Input,
        label: String,
        src: &Node,
        cx: &App,
    ) -> AnyElement {
        let key = input.key;
        let fold_key = format!("{}:{key}", e.id);
        let open = !mat_state::source_folded(&fold_key, cx);
        let caret = if open { "caretDown" } else { "caretRight" };
        let id = format!("rd-sub-{key}");
        let name = shader_guide::name_of(&e.graph, &src.id, shader_editor::node_name);
        let source = word_button(t, &id, None)
            .child(icon(caret, 12., t.text_mute))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .on_click(move |_, _, cx| mat_state::fold_source(&fold_key, cx));
        let (vp, mid, to) = (self.viewport.clone(), e.id.clone(), e.bsdf.clone());
        let unplug = icon_button(t, &format!("rd-unplug-{key}"), "unlink", false, t_("shader.pick.disconnect"))
            .on_click(move |_, _, cx| {
                shader_editor::edit(&vp, &mid, Edit::Unlink { to: to.clone(), input: key.into() }, None, cx);
            });
        let row =
            grid(t, key, label, 0., self.socket(t, e, input, true), word_paint(t, &id, source), None).child(unplug);
        div()
            .flex()
            .flex_col()
            .child(row)
            .when(open, |d| d.child(self.source_settings(t, e, key, src, cx)))
            .into_any_element()
    }

    fn source_settings(&self, t: &Theme, e: &Edited, input: &str, src: &Node, cx: &App) -> Div {
        let finish = Finish::plain(0);
        let mut body = div().flex().flex_col().pl(px(S_2)).mb(px(S_1)).border_l_1().border_color(t.line_strong);
        for (key, param) in src.spec().map(|s| s.params).unwrap_or_default().iter().filter(|p| src.shows(p.0)) {
            let label = t_(&format!("shader.param.{key}"));
            let (vp, mid, nid) = (self.viewport.clone(), e.id.clone(), src.id.clone());
            let id = format!("rd-sub-{input}-{key}");
            let line = |control: AnyElement, value: Option<AnyElement>| {
                grid(t, &format!("{input}-{key}"), label.clone(), INDENT, None, control, value).into_any_element()
            };
            body = body.child(match *param {
                Param::Float { lo, hi, .. } | Param::Whole { lo, hi, .. } => {
                    let now = src.value(key, &finish);
                    let step = if src.whole(key) { 1. } else { 100. };
                    let set: Setter = Rc::new(move |frac, cx| {
                        let v = ((lo + frac * (hi - lo)) * step).round() / step;
                        if knob_moves(lo, hi, now, v) {
                            shader_editor::set_param(&vp, &mid, &nid, key, shader_graph::rounded(v), cx);
                        }
                    });
                    let text = shader_editor::shown(src, key, now);
                    let value = self.value_field(t, (&e.id, &src.id, key), (lo, hi), now, text, None, cx);
                    line(slide(t, &self.viewport, static_id(id), slider_frac(lo, hi, now), set), Some(value))
                }
                Param::Colour(default) => {
                    let now = shader_graph::colour_param(src, key, default);
                    let picker = ColourPicker::new(SharedString::from(id), now)
                        .swatch(VALUE_W, BOX, CONTROL_R)
                        .on_change(move |rgb, done, cx| {
                            shader_editor::set_param(&vp, &mid, &nid, key, shader_graph::hex(rgb), cx);
                            if done {
                                vp.update(cx, |v, _| v.close_step());
                            }
                        });
                    line(super::mat_fields::swatch(t, picker, now).into_any_element(), None)
                }
                Param::Choice(options) => {
                    let now = src.text(key).filter(|v| options.contains(v)).unwrap_or(options[0]).to_string();
                    let rows = options.iter().map(|o| Choice::new(*o, t_(&format!("shader.op.{o}")))).collect();
                    let pick = Select::new(SharedString::from(id), rows, now).on_change(move |to, _, cx| {
                        shader_editor::set_param(&vp, &mid, &nid, key, Value::from(to.as_ref()), cx);
                        vp.update(cx, |v, _| v.close_step());
                    });
                    line(div().flex().child(pick).into_any_element(), None)
                }
                Param::Picture | Param::Code => {
                    let code = matches!(param, Param::Code);
                    let (file, own) = match code {
                        true => (script_node::row(&e.graph, src), "code"),
                        false => (picture_node::file_row(src), "refImage"),
                    };
                    let (glyph, ink) = if file.warns { ("warning", t.warn) } else { (own, t.text_mute) };
                    let words = div().flex_1().min_w_0().truncate().when(file.warns, |d| d.text_color(t.warn));
                    let el = word_button(t, &id, file.note)
                        .child(icon(glyph, 12., ink))
                        .child(words.child(file.text))
                        .on_click(move |_, window, cx| match code {
                            true => script_node::open(&vp, &mid, &nid, window, cx),
                            false => picture_node::choose(&vp, &mid, &nid, window, cx),
                        });
                    line(word_paint(t, &id, el), None)
                }
                // No Library material node gives what an input here takes.
                Param::Material => div().into_any_element(),
                Param::Curve => {
                    let plot = curve_editor::plot(t, 1.0, &id, &self.viewport, &e.id, src, cx);
                    let point = curve_editor::point_row(t, 1.0, &id, &self.viewport, &e.id, src, cx);
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(S_1))
                        .mb(px(S_1))
                        .child(div().flex().child(plot))
                        .child(div().flex().child(point))
                        .into_any_element()
                }
                Param::Stops => {
                    let bar = ramp_editor::bar(t, 1.0, &id, &self.viewport, &e.id, src, cx);
                    let stop = ramp_editor::stop_row(t, 1.0, &id, &self.viewport, &e.id, src, cx);
                    div()
                        .flex()
                        .flex_col()
                        .mb(px(S_1))
                        .child(div().flex().child(bar))
                        .child(div().flex().child(stop))
                        .into_any_element()
                }
            });
        }
        for (k, from) in src.shown_links() {
            let Some(from) = e.graph.through(from).and_then(|from| e.graph.source_node(from)) else { continue };
            let line = format!(
                "{}: {}",
                shader_editor::label_on(src, k),
                shader_guide::name_of(&e.graph, &from.id, shader_editor::node_name)
            );
            body = body.child(hint(t, line));
        }
        body
    }
}
