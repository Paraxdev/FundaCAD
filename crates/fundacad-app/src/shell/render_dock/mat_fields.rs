//! The fields of the picked material, in the sections and the order its node shows them.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::Value;

use super::material::{self, Colour, Field, Finish, TINT_DEPTH_RANGE};
use super::{mat_library, mat_state, mat_wear, set_colour};
use crate::i18n::t as t_;
use crate::motion::{self, Paint, Transition};
use crate::shell::render_dock::custom_env::own_step;
use crate::shell::render_dock::{
    chips, glyph_chip, hint, material_parts, shader_editor, slider, slider_frac, slider_value, value_field, Shell,
    CONTROL_R,
};
use crate::theme::{Theme, DOCK_LABEL_W, FS_MICRO, FS_SMALL, S_1, S_2, W_SEMIBOLD};
use crate::ui::choice_list::Choice;
use crate::ui::colour_picker::ColourPicker;
use crate::ui::select::Select;
use crate::ui::toggle::{Switch, SwitchKind};
use crate::ui::tokens::focus_inset;
use crate::ui::{compact, icon, text, tooltip, Control as _};
use crate::viewport::shader_graph::{self, Graph, Input, Node, Section, Socket, Store};
use crate::viewport::{material_kinds, shader_guide, Viewport};

/// The height of every small control in a row, and the width of the square ones.
pub(super) const BOX: f32 = 26.;
pub(super) const VALUE_W: f32 = 54.;
const SUMMARY_W: f32 = 120.;
const ROW_H: f32 = 30.;
const HEAD_H: f32 = 32.;
/// Half the slider's knob, so at either end it stays inside its cell.
const KNOB: f32 = 6.;
/// The color a quick pick shows beside its name.
const DOT: f32 = 10.;

/// Sets a value from a slider's fraction.
pub(super) type Setter = Rc<dyn Fn(f32, &mut App)>;

/// The material the fields write to.
pub(super) struct Edited<'a> {
    pub id: String,
    /// The node that holds the material's inputs.
    pub bsdf: String,
    pub graph: Graph,
    m: &'a Value,
    f: &'a Finish,
}

/// The tint depth slider's write for a press at `frac`, None when it lands on the depth shown.
pub fn depth_write(stored: f32, frac: f32) -> Option<f32> {
    let (lo, hi) = TINT_DEPTH_RANGE;
    let v = slider_value(lo, hi, 1.0, frac);
    ((v - stored.clamp(lo, hi)).abs() > 1e-4).then_some(v)
}

/// A square button with a glyph in it, filled while `on`.
pub(in crate::shell::render_dock) fn icon_button(
    t: &Theme,
    id: &str,
    glyph: &'static str,
    on: bool,
    tip: String,
) -> Transition<Stateful<Div>> {
    let (rest, lifted) = if on {
        (Paint::new(t.accent_tint_2, t.accent_hot, t.accent), Paint::new(t.accent_tint, t.accent_hot, t.accent))
    } else {
        (Paint::new(t.panel_2, t.text_dim, t.line), Paint::new(t.raised, t.text, t.line_strong))
    };
    // The border of a lit one has the accent already, so the ring is wider than it.
    let (name, ring, wide) = (id.to_string(), t.accent, vec![focus_inset(t)]);
    let id = SharedString::from(id.to_string());
    let el = div()
        .id(id.clone())
        .debug_selector(move || name)
        .tab_index(0)
        .focus_visible(move |s| s.border_color(ring).shadow(wide))
        .size(px(BOX))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .rounded(px(CONTROL_R))
        .squircle()
        .cursor_pointer()
        .tooltip(tooltip::text(tip));
    motion::hover(id, el, move |d, m| {
        let p = rest.toward(lifted, m.hover);
        d.bg(p.bg).border_color(p.edge).child(icon(glyph, 14., p.fg))
    })
}

/// One row of the fields: label, socket, control and value stand in the same columns in every section.
pub(super) fn grid(
    t: &Theme,
    key: &str,
    label: impl IntoElement,
    indent: f32,
    socket: Option<AnyElement>,
    control: AnyElement,
    value: Option<AnyElement>,
) -> Div {
    let name = format!("rd-row-{key}");
    let socket = socket.unwrap_or_else(|| div().size(px(BOX)).flex_none().into_any_element());
    div()
        .debug_selector(move || name)
        .min_h(px(compact::press(ROW_H)))
        .flex()
        .items_center()
        .gap(px(S_1))
        .child(text(t, FS_SMALL).w(px(DOCK_LABEL_W - indent)).flex_none().text_color(t.text_dim).child(label))
        .child(socket)
        .child(div().flex_1().min_w_0().child(control))
        .children(value)
}

/// A slider each drag of which is an undo step of its own.
pub(super) fn slide(t: &Theme, vp: &Entity<Viewport>, id: &'static str, frac: f32, set: Setter) -> AnyElement {
    div().px(px(KNOB)).child(own_step(vp, slider(t, id, frac, Some(set)))).into_any_element()
}

/// A color's swatch with its hex beside it.
pub(super) fn swatch(t: &Theme, picker: ColourPicker, rgb: u32) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(S_2))
        .child(picker)
        .child(text(t, FS_MICRO).text_color(t.text_mute).child(format!("#{rgb:06x}")))
}

/// The title of a section, a click on which folds or opens the rows under it.
pub(super) struct Fold {
    pub key: &'static str,
    pub title: String,
    /// What it says of itself while folded.
    pub summary: String,
    /// It does something to the material.
    pub live: bool,
}

impl Fold {
    pub(super) fn draw(self, t: &Theme, cx: &App, rows: impl FnOnce() -> Vec<AnyElement>) -> AnyElement {
        let Fold { key, title, summary, live } = self;
        let open = mat_state::is_open(key, live, cx);
        let (name, ring) = (format!("rd-sec-{key}"), t.accent);
        let title_name = format!("{name}-title");
        let id = SharedString::from(name.clone());
        let head = text(t, FS_SMALL)
            .id(id.clone())
            .debug_selector(move || name)
            .tab_index(0)
            .border_1()
            .border_color(crate::theme::Rgb::TRANSPARENT)
            .focus_visible(move |s| s.border_color(ring))
            .h(px(compact::press(HEAD_H)))
            .mx(px(-S_1))
            .px(px(S_1))
            .flex()
            .items_center()
            .gap(px(S_1))
            .rounded(px(CONTROL_R))
            .squircle()
            .cursor_pointer()
            .child(icon(if open { "caretDown" } else { "caretRight" }, 12., t.text_mute))
            .child(
                div()
                    .debug_selector(move || title_name)
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .font_weight(W_SEMIBOLD)
                    .text_color(if live || open { t.text } else { t.text_dim })
                    .child(title),
            )
            .when(!open, |d| {
                let words = text(t, FS_MICRO).flex_none().max_w(px(SUMMARY_W)).truncate().text_color(t.text_mute);
                d.child(words.child(summary))
            })
            .on_click(move |_, _, cx| mat_state::set_open(key, !open, cx));
        let head = motion::hover_wash(id, head, motion::Wash::bg(t.hover_wash));
        let rows = open.then(|| div().flex().flex_col().pb(px(S_2)).children(rows()));
        div()
            .py(px(S_1 / 2.))
            .when(key != shader_graph::SECTIONS[0].key, |d| d.border_t_1().border_color(t.line))
            .child(head)
            .children(rows)
            .into_any_element()
    }
}

/// What a folded section says about itself.
fn summary(s: &Section, e: &Edited) -> String {
    let Some(lead) = s.head() else { return format!("#{:06x}", e.f.base_color) };
    if let Some(src) = e.graph.source_of(lead) {
        return shader_guide::name_of(&e.graph, &src.id, shader_editor::node_name);
    }
    match shader_graph::principled_value(lead, e.f) {
        v if v > 0. && s.key == "film" => format!("{v:.0} nm"),
        v if v > 0. => format!("{v:.2}"),
        _ => t_("ui.switch.off"),
    }
}

/// Whether a section does anything: its amount is up or, without one, a value is not as it starts, or something is
/// plugged into one of its inputs.
fn live(s: &Section, e: &Edited) -> bool {
    let moved = |i: &shader_graph::Input| match shader_graph::principled_store(i.key) {
        Some(Store::Colour(which)) => which.shown(e.m, e.f) != 0xffffff,
        Some(_) => (shader_graph::principled_value(i.key, e.f) - i.default).abs() > 1e-4,
        None => false,
    };
    let acts = match (s.lead(), s.head()) {
        (Some(k), _) => shader_graph::principled_value(k, e.f) > 0.,
        (None, Some(_)) => s.inputs.iter().any(moved),
        (None, None) => true,
    };
    acts || s.inputs.iter().any(|i| e.graph.source_of(i.key).is_some())
}

/// What the head of a section says.
pub(in crate::shell::render_dock) fn title_of(s: &Section) -> String {
    match s.head() {
        Some("film") => t_("render.mat.thinFilm"),
        Some(lead) => shader_editor::input_label(lead),
        None => t_(&format!("shader.group.{}", s.key)),
    }
}

impl Shell {
    /// `parts` are the rows of the materials it is made of, and the library those come from.
    pub(super) fn material_fields(
        &self,
        t: &Theme,
        m: &Value,
        f: &Finish,
        (parts, library): (Vec<AnyElement>, &[Value]),
        cx: &App,
    ) -> Div {
        let graph = Graph::of_material(m);
        let e = Edited {
            id: material::id_of(m).unwrap_or_default().to_string(),
            bsdf: graph.principled().map(|p| p.id.clone()).unwrap_or_default(),
            graph,
            m,
            f,
        };
        let amounts = self.amounts(t, &e, cx);
        let own = material_parts::uses_own(&e.graph);
        let kind = own.then(|| self.kind_row(t, &e));
        let sections = shader_graph::SECTIONS.iter().filter(|_| own).map(|s| self.section_of(t, s, &e, cx));
        div()
            .debug_selector(|| "rd-fields".into())
            .flex()
            .flex_col()
            .children(parts)
            .children(amounts)
            .children(kind)
            .children(sections)
            .children(mat_wear::section(t, &self.viewport, m, cx))
            .children(shader_editor::not_drawn(&e.id, &e.graph, f, library).map(|line| hint(t, line).mt(px(S_2))))
    }

    /// The kind of surface it is, a pick of which sets the inputs that make one.
    fn kind_row(&self, t: &Theme, e: &Edited) -> AnyElement {
        let options = material_kinds::KINDS.iter().map(|k| Choice::new(k.key, t_(&format!("render.kind.{}", k.key))));
        let (vp, id) = (self.viewport.clone(), e.id.clone());
        let pick = Select::new("rd-mat-kind", options.collect(), material_kinds::kind_of(e.f).key).on_change(
            move |key, _, cx| {
                let (Some(kind), id) = (material_kinds::by_key(key), id.clone()) else { return };
                let set = move |d: &mut material::Doc| material_kinds::set_kind(d, &id, kind);
                mat_library::edit(&vp, None, "render.mat.kind", set, cx);
            },
        );
        grid(t, "kind", t_("render.mat.kind"), 0., None, div().flex().child(pick).into_any_element(), None)
            .into_any_element()
    }

    /// How much of a mix's second material shows, or how much a layer covers and how far above the rest it lies.
    fn amounts(&self, t: &Theme, e: &Edited, cx: &App) -> Vec<AnyElement> {
        let Some(node) = material_parts::made_of(&e.graph) else { return vec![] };
        let inputs = node.spec().into_iter().flat_map(|s| s.inputs);
        inputs.filter(|i| matches!(i.key, "t" | "cover" | "depth")).map(|i| self.amount(t, e, node, i, cx)).collect()
    }

    fn amount(&self, t: &Theme, e: &Edited, node: &Node, input: &'static Input, cx: &App) -> AnyElement {
        let label = shader_editor::input_label(input.key);
        let at = Edited { id: e.id.clone(), bsdf: node.id.clone(), graph: e.graph.clone(), m: e.m, f: e.f };
        let from = node.links.get(input.key).and_then(|from| e.graph.through(from));
        let fed = from.and_then(|from| e.graph.source_node(from)).filter(|n| !n.muted);
        if let Some(src) = fed {
            return self.linked_input(t, &at, input, label, src, cx);
        }
        let now = node.number(input.key, input.default);
        let (vp, mid, nid, key, hi) = (self.viewport.clone(), e.id.clone(), node.id.clone(), input.key, input.hi);
        let set: Setter = Rc::new(move |frac, cx| {
            let v = (scaled_value(key, hi, frac) * 100.).round() / 100.;
            shader_editor::set_param(&vp, &mid, &nid, key, shader_graph::rounded(v), cx);
        });
        let shown = if key == "depth" { format!("{now:.2} mm") } else { format!("{now:.2}") };
        let value = self.value_field(t, (&e.id, &node.id, key), (0., hi), now, shown, None, cx);
        let (id, row) = match key {
            "cover" => ("rd-mat-cover", "layer-cover"),
            "depth" => ("rd-mat-depth", "layer-depth"),
            _ => ("rd-mat-mix-amount", "mix-amount"),
        };
        let bar = slide(t, &self.viewport, id, scaled_frac(key, hi, now), set);
        grid(t, row, label, 0., self.socket(t, &at, input, false), bar, Some(value)).into_any_element()
    }

    fn section_of(&self, t: &Theme, s: &'static Section, e: &Edited, cx: &App) -> AnyElement {
        let fold = Fold { key: s.key, title: title_of(s), summary: summary(s, e), live: live(s, e) };
        fold.draw(t, cx, || {
            let mut rows = vec![];
            if s.key == "subsurface" && e.graph.source_of("subsurface").is_none() {
                rows.push(self.soft_picks(t, e));
            }
            for i in s.inputs {
                rows.push(self.input_row(t, s, i, e, cx));
                if i.key == "ior" && e.graph.source_of(i.key).is_none() {
                    rows.push(self.clear_picks(t, s, e));
                }
                if i.key == Colour::Scatter.key() && e.graph.source_of(i.key).is_none() && reach_open(cx) {
                    rows.extend(shader_graph::REACH_INPUTS.iter().map(|i| {
                        let (control, value) = self.input_control(t, s, i, e, cx);
                        let label = div().pl(px(S_2)).child(shader_editor::input_label(i.key));
                        grid(t, i.key, label, 0., None, control, value).into_any_element()
                    }));
                }
            }
            rows
        })
    }

    /// Well known soft materials, each one undo step.
    fn soft_picks(&self, t: &Theme, e: &Edited) -> AnyElement {
        let pick = |soft: &'static material::Soft| {
            let (vp, id) = (self.viewport.clone(), e.id.clone());
            let fill = crate::theme::Rgb::hex(soft.color);
            let dot = div().size(px(DOT)).flex_none().rounded_full().border_1().border_color(t.line_strong).bg(fill);
            let name = SharedString::from(format!("rd-soft-{}", soft.key));
            let label = t_(&format!("render.soft.{}", soft.key));
            glyph_chip(t, name, Some(dot.into_any_element()), label, soft.is(e.f), true).on_click(move |_, _, cx| {
                mat_state::hold_open("subsurface", cx);
                apply_soft(&vp, id.clone(), soft, cx)
            })
        };
        chips(material::SOFT.iter().map(pick)).py(px(S_1)).into_any_element()
    }

    /// The index of refraction of well known clear materials, each one undo step.
    fn clear_picks(&self, t: &Theme, s: &'static Section, e: &Edited) -> AnyElement {
        let pick = |&(name, ior): &(&'static str, f32)| {
            let (vp, id) = (self.viewport.clone(), e.id.clone());
            let on = (e.f.ior - ior).abs() < 5e-3;
            let chip = SharedString::from(format!("rd-ior-{name}"));
            glyph_chip(t, chip, None, t_(&format!("render.mat.ior.{name}")), on, true).on_click(move |_, _, cx| {
                mat_state::hold_open(s.key, cx);
                shader_editor::close_step(&vp, cx);
                shader_editor::set_principled(&vp, &id, "ior", ior, cx);
                shader_editor::close_step(&vp, cx);
            })
        };
        chips(material::CLEAR.iter().map(pick)).py(px(S_1)).into_any_element()
    }

    fn input_row(
        &self,
        t: &Theme,
        s: &'static Section,
        input: &'static shader_graph::Input,
        e: &Edited,
        cx: &App,
    ) -> AnyElement {
        // A thickness keeps its name and unit, only a share from 0 to 1 is an amount.
        let label = if s.head() == Some(input.key) && input.hi <= 1. {
            t_("shader.in.t")
        } else {
            shader_editor::input_label(input.key)
        };
        if let Some(src) = e.graph.source_of(input.key) {
            return self.linked_input(t, e, input, label, src, cx);
        }
        let (control, value) = self.input_control(t, s, input, e, cx);
        let row = grid(t, input.key, label, 0., self.socket(t, e, input, false), control, value);
        let bloom_on = self.viewport.read(cx).display().trace.bloom > 0.;
        if input.key == "emission" && e.f.emission_strength > 0. && !bloom_on {
            return div().child(row).child(hint(t, t_("render.mat.emissionBloom"))).into_any_element();
        }
        row.into_any_element()
    }

    /// The control of an unlinked input, the same one its row on the node holds, and its value field.
    fn input_control(
        &self,
        t: &Theme,
        s: &'static Section,
        input: &'static shader_graph::Input,
        e: &Edited,
        cx: &App,
    ) -> (AnyElement, Option<AnyElement>) {
        let key = input.key;
        match (input.socket, shader_graph::principled_store(key)) {
            (Socket::Float, Some(store)) => {
                let (lo, hi) = (input.lo, input.hi);
                let now = shader_graph::principled_value(key, e.f);
                let held = (s.lead() == Some(key)).then_some(s.key);
                let (vp, mid) = (self.viewport.clone(), e.id.clone());
                let set: Setter = Rc::new(move |frac, cx| {
                    let v = match store {
                        Store::TintDepth => depth_write(now, frac),
                        Store::Field(Field::CoatThickness) => {
                            Some((scaled_value(key, hi, frac) * 100.).round() / 100.).filter(|v| (v - now).abs() > 1e-4)
                        }
                        _ => Some(slider_value(lo, hi, if hi > 100. { 1. } else { 0.01 }, frac))
                            .filter(|v| (v - now).abs() > 1e-4),
                    };
                    if let Some(v) = v {
                        if let Some(section) = held {
                            mat_state::hold_open(section, cx);
                        }
                        shader_editor::set_principled(&vp, &mid, key, v, cx);
                    }
                });
                let readout = match store {
                    Store::TintDepth => format!("{now:.0} mm"),
                    Store::Field(Field::SubsurfaceScale) if now < 10. => format!("{now:.2} mm"),
                    Store::Field(Field::SubsurfaceScale) => format!("{now:.1} mm"),
                    Store::Field(Field::CoatThickness) => format!("{now:.2} mm"),
                    Store::Field(Field::AnisotropyRotation) => format!("{now:.0}°"),
                    _ if hi > 100. => format!("{now:.0}"),
                    _ => format!("{now:.2}"),
                };
                let value = self.value_field(t, (&e.id, &e.bsdf, key), (lo, hi), now, readout, held, cx);
                (
                    slide(t, &self.viewport, static_id(format!("rd-mat-{key}")), frac_of(key, (lo, hi), now), set),
                    Some(value),
                )
            }
            (Socket::Color, Some(Store::Colour(which))) => {
                let now = which.shown(e.m, e.f);
                let (vp, id) = (self.viewport.clone(), e.id.clone());
                let picker = ColourPicker::new(SharedString::from(format!("rd-mat-{}-{id}", which.key())), now)
                    .swatch(VALUE_W, BOX, CONTROL_R)
                    .on_change(move |rgb, done, cx| set_colour(&vp, id.clone(), which, Some(rgb), done, cx));
                let aside = if which.held(e.m) {
                    let (vp, mid) = (self.viewport.clone(), e.id.clone());
                    let name = format!("rd-mat-{key}-clear");
                    let clear = icon_button(t, &name, "close", false, t_("render.mat.clearColour"));
                    Some(clear.on_click(move |_, _, cx| set_colour(&vp, mid.clone(), which, None, true, cx)))
                } else if which == Colour::Scatter {
                    let open = reach_open(cx);
                    let glyph = if open { "caretDown" } else { "caretRight" };
                    let fold = icon_button(t, "rd-mat-reach", glyph, open, t_("render.mat.reach"));
                    Some(fold.on_click(move |_, _, cx| mat_state::set_open(REACH, !open, cx)))
                } else {
                    None
                };
                (swatch(t, picker, now).into_any_element(), aside.map(IntoElement::into_any_element))
            }
            (Socket::Switch, Some(_)) => {
                let on = shader_graph::principled_value(key, e.f) > 0.5;
                let (vp, mid) = (self.viewport.clone(), e.id.clone());
                let flip = Switch::new(SharedString::from(format!("rd-mat-{key}")), on)
                    .kind(SwitchKind::Param)
                    .on_click(move |_, _, cx| {
                        shader_editor::close_step(&vp, cx);
                        shader_editor::set_principled(&vp, &mid, key, if on { 0. } else { 1. }, cx);
                        shader_editor::close_step(&vp, cx);
                    });
                (div().flex().child(flip).into_any_element(), None)
            }
            _ => {
                let empty = text(t, FS_MICRO).pl(px(KNOB)).text_color(t.text_mute).child(t_("shader.plug"));
                (empty.into_any_element(), None)
            }
        }
    }

    /// A row's value field, typing into it sets the node value as one undo step. `held` is the section it leads.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn value_field(
        &self,
        t: &Theme,
        (material, node, key): (&str, &str, &str),
        range: (f32, f32),
        now: f32,
        shown: String,
        held: Option<&'static str>,
        cx: &App,
    ) -> AnyElement {
        let (vp, mid, nid, k) = (self.viewport.clone(), material.to_string(), node.to_string(), key.to_string());
        let commit = Rc::new(move |v, cx: &mut App| {
            if let Some(section) = held {
                mat_state::hold_open(section, cx);
            }
            shader_editor::set_typed(&vp, &mid, &nid, &k, v, cx)
        });
        value_box(t, format!("rd-val-{node}-{key}"), format!("rd-val-{key}"), range, now, shown, commit, cx)
    }
}

/// What the fold of the three numbers behind the scatter color is kept under.
const REACH: &str = "reach";

fn reach_open(cx: &App) -> bool {
    mat_state::is_open(REACH, false, cx)
}

fn apply_soft(vp: &Entity<Viewport>, id: String, soft: &'static material::Soft, cx: &mut App) {
    vp.update(cx, |v, cx| {
        v.close_step();
        let edited = v.edit_step(None, Some(t_("render.tab.material")), move |d| material::set_soft(d, &id, soft), cx);
        if let Err(e) = edited {
            log::warn!("material: {} not set: {e}", soft.key);
        }
        v.close_step();
    });
}

/// Layers are mostly under a millimeter thick, so their sliders give the low end the most room.
fn is_depth(key: &str) -> bool {
    matches!(key, "depth" | "coatThickness")
}

fn scaled_value(key: &str, hi: f32, frac: f32) -> f32 {
    hi * if is_depth(key) { frac * frac * frac } else { frac }
}

fn scaled_frac(key: &str, hi: f32, now: f32) -> f32 {
    let frac = (now / hi).clamp(0., 1.);
    if is_depth(key) {
        frac.cbrt()
    } else {
        frac
    }
}

fn frac_of(key: &str, (lo, hi): (f32, f32), now: f32) -> f32 {
    if is_depth(key) {
        scaled_frac(key, hi, now)
    } else {
        slider_frac(lo, hi, now)
    }
}

type Commit = Rc<dyn Fn(f32, &mut App)>;

/// The field a value is typed into.
#[allow(clippy::too_many_arguments)]
pub(super) fn value_box(
    t: &Theme,
    id: String,
    name: String,
    range: (f32, f32),
    now: f32,
    shown: String,
    commit: Commit,
    cx: &App,
) -> AnyElement {
    let ring = t.accent;
    value_field::field(t, 1.0, &id, shown, (VALUE_W, BOX), cx)
        .debug_selector(move || name)
        .squircle()
        .tab_index(0)
        .focus_visible(move |s| s.border_color(ring))
        .on_click(move |_, _, cx| {
            if !value_field::is_active(cx, &id) {
                let entry = value_field::Entry::new(id.clone(), format!("{now:.2}"), range, commit.clone());
                value_field::begin(entry.tab_goes_on(), cx);
            }
        })
        .into_any_element()
}

/// Slider ids are static, these few (input times param) are made once.
pub(super) fn static_id(id: String) -> &'static str {
    thread_local! {
        static IDS: std::cell::RefCell<std::collections::HashSet<&'static str>> = Default::default();
    }
    IDS.with(|ids| {
        let mut ids = ids.borrow_mut();
        if let Some(found) = ids.get(id.as_str()) {
            return *found;
        }
        let leaked: &'static str = Box::leak(id.into_boxed_str());
        ids.insert(leaked);
        leaked
    })
}
