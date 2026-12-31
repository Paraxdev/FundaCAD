//! The result in the view, from FundaCAD 1's panels.ts and StressResultsStep.vue: the stress colours on the body, the
//! legend, and the bent shape with its Exaggeration slider, Play and True size.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::{Map, Value};

use super::verdict::tidy_sig;
use super::StressPanel;
use crate::i18n::{t as tx, tr};
use crate::shell::inspect::{action, button, line};
use crate::shell::view_controls::units::display_round;
use crate::shell::view_controls::widgets;
use crate::theme::{Theme, FS_SMALL, R_PILL, R_XS, S_1, S_2};
use crate::ui::toggle::SwitchKind;
use crate::ui::{icon, icon_button, text, Choice, Control as _, Select, Switch};
use crate::viewport::stress_overlay::colouring::{Colouring, Ramp};
use crate::viewport::stress_overlay::pick::{corner, nearest_vertex, SurfacePoint};
use crate::viewport::stress_overlay::{auto_deform_scale, deform_label, deform_slider_max, StressMesh};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Colours {
    /// Nothing to draw, or the model changed since the Run and the drawing went with it.
    #[default]
    None,
    Hidden,
    Shown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Deform {
    pub scale: f64,
    pub max: f64,
}

/// What the last result draws in the view.
#[derive(Default)]
pub struct Drawn {
    pub colours: Colours,
    body: String,
    mesh: Option<Arc<StressMesh>>,
    /// MPa, the von Mises field's ends.
    pub legend: (f64, f64),
    pub deform: Option<Deform>,
    pub animate: bool,
    /// The corner nearest where the part gives first, pinned while the colours show.
    pub weak: Option<SurfacePoint>,
    /// Whether the viewport shows it now.
    up: bool,
}

/// Peak and minimum of the field, skipping what is not finite.
pub fn value_range(values: &[f64]) -> (f64, f64) {
    let finite = values.iter().copied().filter(|v| v.is_finite());
    let (min, max) = finite.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if min <= max {
        (min, max)
    } else {
        (0., 0.)
    }
}

/// The legend's labels at each quarter, MPa. A minimum under a thousandth of the peak is no colour of its own, so it
/// reads 0.
pub fn legend_marks((min, max): (f64, f64)) -> [String; 5] {
    let low = if min.abs() < max.abs() / 1000. { 0. } else { min };
    let between = |k: f64| tidy_sig(min + (max - min) * k / 4., 3);
    [low, between(1.), between(2.), between(3.), max].map(|v| format!("{}", display_round(v) + 0.))
}

fn numbers(v: Option<&Value>) -> Vec<f64> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default()
}

impl Drawn {
    /// The drawing of a stress reply: its surface coloured over its own range, bent at the automatic scale.
    pub fn from_reply(m: &Map<String, Value>) -> Self {
        let Some(s) = m.get("surface") else { return Self::default() };
        let body = m.get("body").and_then(Value::as_str).unwrap_or_default().to_string();
        let positions = numbers(s.get("positions"));
        let indices: Vec<u32> = numbers(s.get("indices")).into_iter().map(|i| i as u32).collect();
        let values = numbers(s.get("vonMises"));
        let displacement = numbers(s.get("displacement"));
        let face_ids: Vec<u32> = numbers(s.get("faceIds")).into_iter().map(|i| i as u32).collect();
        let legend = value_range(&values);
        let Some(mut mesh) = StressMesh::refined(&positions, &indices, &face_ids, &values, &displacement, legend)
        else {
            return Self::default();
        };
        mesh.paint(Colouring::saved());
        let at = |k: &str| m.get(k).and_then(|p| p.get("at")).map(|a| numbers(Some(a)));
        let peak = at("failure").or_else(|| at("maxVonMises"));
        let weak = peak
            .filter(|a| a.len() == 3)
            .and_then(|a| nearest_vertex(&mesh, [a[0], a[1], a[2]]))
            .and_then(|v| corner(&mesh, v));
        let deform = (displacement.len() == positions.len()).then(|| {
            let auto = auto_deform_scale(&positions, &displacement, 0.05);
            Deform { scale: auto, max: deform_slider_max(auto) }
        });
        Self {
            colours: Colours::Shown,
            body,
            mesh: Some(Arc::new(mesh)),
            legend,
            deform,
            animate: false,
            weak,
            up: false,
        }
    }

    pub fn mesh(&self) -> Option<&StressMesh> {
        self.mesh.as_deref()
    }
}

thread_local! {
    static DRAGGING: Cell<bool> = const { Cell::new(false) };
}

impl StressPanel {
    /// Puts the drawing in the view while the panel is open with the colours on, and takes it off otherwise. A model
    /// changed since the Run drops it for good.
    pub(super) fn sync_view(&mut self, cx: &mut Context<Self>) {
        if self.drawn.colours != Colours::None && self.stale(cx).0 {
            self.drawn = Drawn::default();
            self.drawn.up = self.viewport.read(cx).has_stress();
        }
        let d = &mut self.drawn;
        let want = self.open && d.colours == Colours::Shown && d.mesh.is_some();
        if want && !d.up {
            let shown = d.mesh.clone().map(|m| (d.body.clone(), m));
            let (scale, play) = (d.deform.map_or(0., |f| f.scale), d.animate);
            self.viewport.update(cx, |v, cx| {
                v.set_stress(shown, scale, cx);
                v.set_stress_playing(play, cx);
            });
        } else if !want && d.up {
            self.drawn.animate = false;
            self.viewport.update(cx, |v, cx| v.set_stress(None, 0., cx));
        }
        self.drawn.up = want;
        self.sync_marks(cx);
    }

    /// A new drawing in place of the last, taken off the view first so the sync puts the new one up.
    pub(super) fn replace_drawn(&mut self, drawn: Drawn, cx: &mut Context<Self>) {
        if self.drawn.up {
            self.viewport.update(cx, |v, cx| v.set_stress(None, 0., cx));
        }
        self.drawn = drawn;
        self.sync_view(cx);
    }

    pub(super) fn set_colours(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.drawn.colours == Colours::None {
            return;
        }
        self.drawn.colours = if on { Colours::Shown } else { Colours::Hidden };
        if !on {
            self.drawn.animate = false;
        }
        self.sync_view(cx);
        cx.notify();
    }

    pub(super) fn set_deformation(&mut self, scale: f64, cx: &mut Context<Self>) {
        let Some(def) = self.drawn.deform.as_mut() else { return };
        if !scale.is_finite() {
            return;
        }
        def.scale = scale.max(0.);
        def.max = def.max.max(def.scale);
        let s = def.scale;
        self.viewport.update(cx, |v, cx| v.set_stress_scale(s, cx));
        cx.notify();
    }

    pub(super) fn set_animate(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.drawn.deform.is_none() {
            return;
        }
        self.drawn.animate = on;
        if on && self.drawn.colours == Colours::Hidden {
            self.drawn.colours = Colours::Shown;
            self.sync_view(cx);
        }
        self.viewport.update(cx, |v, cx| v.set_stress_playing(on, cx));
        cx.notify();
    }

    pub(super) fn set_colouring(&mut self, look: Colouring, cx: &mut Context<Self>) {
        look.save();
        if let Some(mesh) = &self.drawn.mesh {
            let mut mesh = StressMesh::clone(mesh);
            mesh.paint(look);
            let mesh = Arc::new(mesh);
            self.drawn.mesh = Some(mesh.clone());
            if self.drawn.up {
                self.viewport.update(cx, |v, cx| v.repaint_stress(mesh, cx));
            }
        }
        cx.notify();
    }

    fn look_rows(&self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let look = Colouring::saved();
        let panel = cx.entity().downgrade();
        let maps = Ramp::ALL.map(|r| Choice::new(r.id(), tx(r.key()))).to_vec();
        let map = Select::new("stress-colour-map", maps, look.ramp.id()).on_change(move |id, _, cx| {
            let Some(ramp) = Ramp::parse(id) else { return };
            let _ = panel.update(cx, |p, cx| p.set_colouring(Colouring { ramp, ..Colouring::saved() }, cx));
        });
        let focus = self.bands_focus.clone();
        let ring = focus.is_focused(window) && window.last_input_was_keyboard();
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(S_2))
            .child(text(t, FS_SMALL).text_color(t.text_mute).child(tx("stress.legend.colourMap")))
            .child(div().flex_1().min_w_0().child(map))
            .child(
                div()
                    .id("stress-bands")
                    .debug_selector(|| "stress-bands".into())
                    .track_focus(&focus)
                    .flex()
                    .items_center()
                    .gap(px(S_1))
                    .cursor_pointer()
                    .tooltip(crate::ui::tooltip::text(tx("stress.legend.bandsTip")))
                    .child(Switch::new("stress-bands-switch", look.bands).kind(SwitchKind::Param).focused(ring))
                    .child(text(t, FS_SMALL).child(tx("stress.legend.bands")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let look = Colouring::saved();
                        this.set_colouring(Colouring { bands: !look.bands, ..look }, cx)
                    })),
            )
    }

    /// The Exaggeration rows and the Colours switch, left out once the model changed since the Run.
    pub(super) fn view_rows(&self, t: &Theme, model_changed: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let d = &self.drawn;
        let mut col = div().flex().flex_col().gap(px(S_2));
        if model_changed || d.colours == Colours::None {
            return col;
        }
        if let Some(def) = d.deform {
            col = col.child(line(t, tx("stress.results.exaggeration"), deform_label(def.scale)));
            let playing = d.animate;
            let (glyph, word) =
                if playing { ("pause", tx("stress.results.pause")) } else { ("play", tx("stress.results.play")) };
            let frac = if def.max > 0. { (def.scale / def.max).clamp(0., 1.) as f32 } else { 0. };
            let panel = cx.entity().downgrade();
            let max = def.max;
            let set: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
                let _ = panel.update(cx, |p, cx| p.set_deformation(f as f64 * max, cx));
            });
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(S_2))
                    .child(
                        button(t, "stress-animate", word, false)
                            .flex_row_reverse()
                            .min_w(px(76.))
                            .justify_center()
                            .gap(px(S_1))
                            .when(playing, |b| b.border_color(t.accent).bg(t.accent_wash))
                            .child(icon(glyph, 14., t.text))
                            .on_click(cx.listener(move |this, _, _, cx| this.set_animate(!playing, cx))),
                    )
                    .child(slider(t, frac, set))
                    .child(
                        action(t, "stress-true-scale", "scale", tx("stress.results.trueSize"), false)
                            .on_click(cx.listener(|this, _, _, cx| this.set_deformation(1., cx))),
                    ),
            );
        }
        let on = d.colours == Colours::Shown;
        let probing = self.probe;
        col = col.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(S_2))
                .child(
                    widgets::toggle(t, "stress-colours", tx("stress.results.colours"), on, true)
                        .flex_1()
                        .on_click(cx.listener(move |this, _, _, cx| this.set_colours(!on, cx))),
                )
                .child(
                    action(t, "stress-probe", "datumPoint", tx("stress.results.probe"), false)
                        .when(probing, |b| b.border_color(t.accent).bg(t.accent_wash))
                        .tooltip(crate::ui::tooltip::text(tx("stress.results.probeTip")))
                        .on_click(cx.listener(move |this, _, _, cx| this.set_probe(!probing, cx))),
                ),
        );
        for (i, p) in self.pins.iter().enumerate() {
            let id = p.id;
            col = col.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(S_2))
                    .child(text(t, FS_SMALL).text_color(t.text_mute).child(tr!("stress.results.point", i = i + 1)))
                    .child(text(t, FS_SMALL).flex_1().text_right().child(p.label.clone()))
                    .child(
                        icon_button(t, format!("stress-remove-pin-{id}"), "close", 22., 12., t.text_mute)
                            .on_click(cx.listener(move |this, _, _, cx| this.remove_pin(id, cx))),
                    ),
            );
        }
        if on {
            col = col.child(legend(t, d.legend, Colouring::saved())).child(self.look_rows(t, window, cx));
        }
        col
    }
}

/// `.stress-legend` and its labels: the ramp left (low) to right (high), MPa at the ends.
fn legend(t: &Theme, range: (f64, f64), look: Colouring) -> Div {
    let stop = |c: [f32; 3]| Hsla::from(Rgba { r: c[0], g: c[1], b: c[2], a: 1. });
    let legend = look.legend();
    let n = legend.len();
    let bands = legend.into_iter().enumerate().map(|(i, [a, b])| {
        let fill = linear_gradient(90., linear_color_stop(stop(a), 0.), linear_color_stop(stop(b), 1.));
        crate::ui::band_end(div().flex_1().h_full().bg(fill), i, n, R_XS)
    });
    let [marks @ .., hi] = legend_marks(range);
    let mark = |s: String| text(t, FS_SMALL).child(s);
    let mut row = div().flex();
    for (i, m) in marks.into_iter().enumerate() {
        let last = i == 3;
        row = row.child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .justify_between()
                .pl(px(S_1))
                .border_l_1()
                .border_color(t.control_edge)
                .when(last, |d| d.pr(px(S_1)).border_r_1())
                .child(mark(m))
                .when(last, |d| d.child(mark(hi.clone()))),
        );
    }
    div()
        .flex()
        .flex_col()
        .gap(px(S_1))
        .child(text(t, FS_SMALL).text_color(t.text_mute).child(format!("{}, MPa", tx("stress.frame.title"))))
        .child(
            div().id("stress-legend").h(px(10.)).flex().rounded(px(R_XS)).squircle().overflow_hidden().children(bands),
        )
        .child(row)
}

fn frac_at(b: Bounds<Pixels>, x: Pixels) -> Option<f32> {
    (b.size.width > px(0.)).then(|| ((x - b.origin.x) / b.size.width).clamp(0., 1.))
}

/// `.sm-slider`: a track filled to the value, set by a press on it and a drag that started there.
fn slider(t: &Theme, frac: f32, set: Rc<dyn Fn(f32, &mut App)>) -> Stateful<Div> {
    let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let follow = set.clone();
    let track = canvas(
        {
            let bounds = bounds.clone();
            move |b, _, _| bounds.set(b)
        },
        move |b, _, window, _| {
            let follow = follow.clone();
            window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                if phase != DispatchPhase::Bubble || !DRAGGING.get() {
                    return;
                }
                if e.pressed_button != Some(MouseButton::Left) {
                    DRAGGING.set(false);
                    return;
                }
                if let Some(f) = frac_at(b, e.position.x) {
                    follow(f, cx);
                }
            });
            window.on_mouse_event(|_: &MouseUpEvent, _, _, _| DRAGGING.set(false));
        },
    )
    .absolute()
    .size_full();
    div()
        .id("stress-deform")
        .relative()
        .flex_1()
        .min_w_0()
        .h(px(16.))
        .flex()
        .items_center()
        .cursor_pointer()
        .child(
            div()
                .h(px(4.))
                .w_full()
                .rounded(px(R_PILL))
                .bg(t.line)
                .child(div().h_full().w(relative(frac)).rounded(px(R_PILL)).bg(t.accent)),
        )
        .child(
            div()
                .absolute()
                .top(px(2.))
                .left(relative(frac))
                .ml(px(-6.))
                .size(px(12.))
                .rounded(px(R_PILL))
                .bg(t.accent)
                .border_2()
                .border_color(t.panel_2),
        )
        .child(track)
        .on_mouse_down(MouseButton::Left, move |e, _, cx| {
            cx.stop_propagation();
            if let Some(f) = frac_at(bounds.get(), e.position.x) {
                DRAGGING.set(true);
                set(f, cx);
            }
        })
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
