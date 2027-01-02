//! FundaCAD 1's StressPanel.vue: the floating Stress panel with its Set up and Results steps, run by the engine's
//! `stress` op on the document as built. The study is the document's `stress` key, read when the panel opens and saved
//! as it is edited, see save.rs.

mod arrows;
mod drag;
mod lit;
#[cfg(test)]
#[path = "stress_look_tests.rs"]
mod look_tests;
mod model;
mod pins;
mod probe;
mod refusals;
mod results;
mod rim;
mod save;
mod setup;
#[cfg(test)]
#[path = "stress_panel_tests.rs"]
mod tests;
mod verdict;
mod view;

use std::collections::HashMap;
use std::sync::Arc;

use fundacad_client::{Answer, Body, Doc, Requests};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use serde_json::{json, Value};

use super::inspect::{action, button};
use super::layout::{self, Edge, Part};
use crate::commands::{register, Group};
use crate::i18n::{self, Label};
use crate::motion::glass_in;
use crate::overlay::{self, Toast};
use crate::selection::{Pick, PickKind};
use crate::theme::{ActiveTheme as _, Theme, FLOAT_GAP, FS_BODY, FS_SMALL, R_LG, R_PILL, S_1, S_2, S_4, W_SEMIBOLD};
use crate::ui::field::{self, Check};
use crate::ui::{compact, icon_button, solid_card, text};
use crate::viewport::Viewport;
use model::{Detail, FaceSet, Setup};
use refusals::refusal;
use verdict::{format_result, own_loads, sentence, ResultView};

/// _stress.scss `.stress-panel` width.
pub(super) const PANEL_W: f32 = 340.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    #[default]
    Setup,
    Results,
}

/// A support or a load, by its row id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Support(u32),
    Load(u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Force(u32),
    Pressure(u32),
    Custom(u32, usize),
    /// A spot's radius, by its place in its row.
    Radius(Target, usize),
    E,
    Nu,
    Yield,
    Density,
    Elongation,
    Size,
}

struct Field {
    input: Entity<InputState>,
    _events: Subscription,
}

/// What the last Run sent: its setup and the model it ran on, to tell when either has changed since.
struct Ran {
    setup: Setup,
    model: Value,
}

pub struct StressPanel {
    viewport: Entity<Viewport>,
    pub(super) open: bool,
    step: Step,
    setup: Option<Setup>,
    /// The document's `stress` value the setup was last read from or saved as.
    loaded: Option<Value>,
    /// The viewport's count of documents opened when the setup was read.
    opened: u64,
    /// The mesh the loads' facings were last read from.
    faced: Option<Arc<Body>>,
    fields: HashMap<Key, Field>,
    more_open: bool,
    details_open: bool,
    running: bool,
    ticket: u64,
    /// The run's own requests at the engine, which Cancel stops.
    asked: Requests,
    task: Option<Task<()>>,
    error: Option<String>,
    /// About how long a run with finer detail takes, seconds, when that is the way past `error`.
    finer: Option<f64>,
    result: Option<ResultView>,
    ran: Option<Ran>,
    drawn: view::Drawn,
    /// "Read a point": hover the coloured body to read it, click to pin.
    probe: bool,
    pins: Vec<probe::Pin>,
    /// The row a click on the body places a spot for.
    placing: Option<Target>,
    /// The row under the pointer, whose places light up in the view.
    lit: Option<Target>,
    /// Edited since the setup was read or saved, and the save waiting for the edits to stop.
    dirty: bool,
    save_task: Option<Task<()>>,
    /// The view refused the last save as a drag held its edits, to be tried again once it is over.
    save_refused: bool,
    rim: Option<rim::Held>,
    /// The load an arrow drag is on as it was before it.
    arrow: Option<model::Load>,
    /// The setup and the body the load arrows were last worked out for, and the arrows.
    glyphs_for: Option<(Setup, Arc<Body>, probe::Glyphs)>,
    bands_focus: FocusHandle,
    _escape: Subscription,
}

struct Panel(Entity<StressPanel>);

impl Global for Panel {}

/// The parts of the document a result depends on, the study itself left out.
fn model_of(doc: Option<&Doc>) -> Value {
    let get = |k: &str| doc.and_then(|d| d.get(k)).cloned().unwrap_or(Value::Null);
    json!([get("features"), get("parameters"), get("rollback"), get("suppressed")])
}

fn shown_num(v: f64, mark: char) -> String {
    if v.is_finite() {
        i18n::show_stored(&format!("{v}"), mark)
    } else {
        String::new()
    }
}

/// A typed number in a language that writes `mark`, NaN when it does not read as one.
fn typed_num(s: &str, mark: char) -> f64 {
    i18n::read_typed(s.trim(), mark)
        .ok()
        .and_then(|t| t.parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .unwrap_or(f64::NAN)
}

fn field_live(key: &Key, s: &Setup) -> bool {
    match key {
        Key::Force(id) | Key::Pressure(id) | Key::Custom(id, _) => s.loads.iter().any(|l| l.id == *id),
        Key::Radius(Target::Support(id), i) => s.supports.iter().any(|x| x.id == *id && *i < x.spots.len()),
        Key::Radius(Target::Load(id), i) => s.loads.iter().any(|l| l.id == *id && *i < l.spots.len()),
        _ => true,
    }
}

/// By Debug text, so a blank field the Run did not need (NaN) reads as unchanged. How the faces lie is the model's.
fn same_setup(a: &Setup, b: &Setup) -> bool {
    let own = |s: &Setup| {
        let mut s = s.clone();
        s.loads.iter_mut().for_each(|l| l.faces.facings.clear());
        s
    };
    let (a, b) = (own(a), own(b));
    a == b || format!("{a:?}") == format!("{b:?}")
}

fn with_panel(cx: &mut App, f: impl FnOnce(&mut StressPanel, &mut Context<StressPanel>)) {
    if let Some(p) = cx.try_global::<Panel>().map(|p| p.0.clone()) {
        p.update(cx, f);
    }
}

/// Writes an edit of the study that still waits to the document, before that is saved or left.
pub fn settle(cx: &mut App) {
    with_panel(cx, |p, cx| p.save_now(false, cx));
}

pub(super) fn install(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    let v = viewport.clone();
    let panel = cx.new(|cx| StressPanel::new(v, window, cx));
    cx.set_global(Panel(panel));
    register(cx, "stress", Label::Key("tool.stress"), Group::Tools, |_, cx| with_panel(cx, |p, cx| p.toggle(cx)));
    register(cx, "stress.setup", Label::Key("stress.command.setup"), Group::Tools, |_, cx| {
        with_panel(cx, |p, cx| p.show_step(Step::Setup, cx))
    });
    register(cx, "stress.results", Label::Key("stress.command.results"), Group::Tools, |_, cx| {
        with_panel(cx, |p, cx| p.show_step(Step::Results, cx))
    });
    register(cx, "stress.run", Label::Key("stress.command.run"), Group::Tools, |_, cx| {
        with_panel(cx, |p, cx| {
            if p.open {
                p.run(cx)
            }
        })
    });
    register(cx, "stress.colours", Label::Key("stress.command.colours"), Group::Tools, |_, cx| {
        with_panel(cx, |p, cx| p.set_colours(p.drawn.colours != view::Colours::Shown, cx))
    });
    register(cx, "stress.animate", Label::Key("stress.command.animate"), Group::Tools, |_, cx| {
        with_panel(cx, |p, cx| p.set_animate(!p.drawn.animate, cx))
    });
    register(cx, "stress.probe", Label::Key("stress.command.probe"), Group::Tools, |_, cx| {
        with_panel(cx, |p, cx| p.set_probe(!p.probe, cx))
    });
    register(cx, "stress.place", Label::Key("stress.command.placeSupport"), Group::Tools, |_, cx| {
        with_panel(cx, |p, cx| {
            if let Some(id) = p.setup.as_ref().and_then(|s| s.supports.first()).map(|x| x.id) {
                p.place(Target::Support(id), cx)
            }
        })
    });
    register(cx, "stress.placeLoad", Label::Key("stress.command.placeLoad"), Group::Tools, |_, cx| {
        with_panel(cx, |p, cx| {
            if let Some(id) = p.setup.as_ref().and_then(|s| s.loads.first()).map(|l| l.id) {
                p.place(Target::Load(id), cx)
            }
        })
    });
    register(cx, "stress.trueSize", Label::Key("stress.command.trueSize"), Group::Tools, |_, cx| {
        with_panel(cx, |p, cx| p.set_deformation(1., cx))
    });
}

pub(super) fn is_open(cx: &App) -> bool {
    cx.try_global::<Panel>().is_some_and(|p| p.0.read(cx).open)
}

pub(super) fn view(cx: &App) -> Option<AnyView> {
    cx.try_global::<Panel>().map(|p| p.0.clone().into())
}

impl StressPanel {
    fn new(viewport: Entity<Viewport>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe_in(&viewport, window, |this, _, _, cx| {
            this.take_events(cx);
            this.take_rim_events(cx);
            this.take_arrow_events(cx);
            this.retry_save(cx);
            if this.open {
                this.load(cx);
                this.face_loads(cx);
                this.sync_view(cx);
                cx.notify();
            } else if this.setup.is_some() && this.viewport.read(cx).opened() != this.opened {
                this.setup = None;
                this.forget_results();
            }
        })
        .detach();
        let panel = cx.entity().downgrade();
        let escape = cx.intercept_keystrokes(move |e, _, cx| {
            if e.keystroke.key == "escape"
                && !e.keystroke.modifiers.modified()
                && !super::panel_keys::key_kept()
                && !crate::ui::select::is_open(cx)
            {
                let _ = panel.update(cx, |p, cx| {
                    if p.viewport.read(cx).stress_rim_dragging() {
                        p.viewport.update(cx, |v, cx| v.stress_rim_cancel(cx));
                    } else if p.viewport.read(cx).stress_arrow_dragging() {
                        p.viewport.update(cx, |v, cx| v.stress_arrow_cancel(cx));
                    } else if p.probe {
                        p.set_probe(false, cx);
                    } else if p.placing.is_some() {
                        p.stop_placing(cx);
                    } else if p.open {
                        p.close(cx);
                    }
                });
            }
        });
        Self {
            viewport,
            open: false,
            step: Step::Setup,
            setup: None,
            loaded: None,
            opened: 0,
            faced: None,
            fields: HashMap::new(),
            more_open: false,
            details_open: false,
            running: false,
            ticket: 0,
            asked: Requests::default(),
            task: None,
            error: None,
            finer: None,
            result: None,
            ran: None,
            drawn: Default::default(),
            probe: false,
            pins: Vec::new(),
            glyphs_for: None,
            placing: None,
            lit: None,
            dirty: false,
            save_task: None,
            save_refused: false,
            rim: None,
            arrow: None,
            bands_focus: cx.focus_handle().tab_stop(true),
            _escape: escape,
        }
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.open {
            return self.close(cx);
        }
        if self.viewport.read(cx).doc().is_none() {
            return overlay::toast(cx, Toast::info(i18n::t("tool.openDocumentFirst")));
        }
        self.open = true;
        self.step = Step::Setup;
        self.load(cx);
        self.face_loads(cx);
        self.sync_view(cx);
        self.viewport.update(cx, |v, cx| v.open_card(None, cx));
        cx.notify();
    }

    /// The setup, the last result and its pins stay for the next opening.
    fn close(&mut self, cx: &mut Context<Self>) {
        self.rim = None;
        self.arrow = None;
        self.save_now(false, cx);
        self.open = false;
        self.probe = false;
        self.placing = None;
        self.lit = None;
        self.sync_lit(cx);
        self.sync_view(cx);
        cx.notify();
    }

    fn show_step(&mut self, step: Step, cx: &mut Context<Self>) {
        if step == Step::Results && self.result.is_none() {
            return;
        }
        if step == Step::Setup && self.drawn.animate {
            self.set_animate(false, cx);
        }
        self.step = step;
        self.lit = None;
        self.sync_lit(cx);
        cx.notify();
    }

    /// Reads the study again when the document's saved one is not the one the panel holds, or another document opened.
    fn load(&mut self, cx: &mut Context<Self>) {
        let v = self.viewport.read(cx);
        let saved = v.doc().and_then(|d| d.get("stress")).filter(|s| Setup::readable(s)).cloned();
        let opened = v.opened();
        let other_doc = opened != self.opened;
        if self.setup.is_some() && !other_doc && saved == self.loaded {
            return;
        }
        let first = v.bodies().first().map(|b| b.id.clone());
        self.setup = Some(match &saved {
            Some(s) => Setup::from_study(s),
            None => Setup::new(first),
        });
        self.more_open = self.setup.as_ref().is_some_and(|s| s.size.is_some() || s.detail != Detail::Standard);
        self.dirty = false;
        self.save_task = None;
        self.save_refused = false;
        self.rim = None;
        self.arrow = None;
        self.placing = None;
        if other_doc {
            self.lit = None;
            self.forget_results();
        }
        self.loaded = saved;
        self.opened = opened;
        self.faced = None;
        self.fields.clear();
        self.sync_lit(cx);
    }

    /// Reads how the loads' faces lie off the body as it is built now. A face not found keeps what it had.
    fn face_loads(&mut self, cx: &App) {
        let Some(s) = self.setup.as_mut() else { return };
        let bodies = self.viewport.read(cx).bodies();
        let Some(b) = bodies.iter().find(|b| Some(&b.id) == s.body.as_ref()) else { return };
        if self.faced.as_ref().is_some_and(|f| Arc::ptr_eq(f, b)) {
            return;
        }
        let shapes = arrows::face_shapes(b);
        for l in &mut s.loads {
            for (sel, facing) in l.faces.selectors.iter().zip(&mut l.faces.facings) {
                let faces = arrows::faces_of(b, &shapes, sel);
                let shapes = || faces.iter().filter_map(|f| shapes.get(f));
                let area: f64 = shapes().map(|f| f.area).sum();
                if area > 0. {
                    *facing = Some((shapes().map(|f| f.normal).sum::<glam::DVec3>().to_array(), area));
                }
            }
        }
        self.faced = Some(b.clone());
    }

    /// What a run of the last document left, which holds its model.
    fn forget_results(&mut self) {
        self.pins.clear();
        self.probe = false;
        self.ticket += 1;
        self.running = false;
        self.task = None;
        self.result = None;
        self.ran = None;
        self.drawn = Default::default();
        self.glyphs_for = None;
        self.error = None;
        self.finer = None;
        self.step = Step::Setup;
    }

    fn edit(&mut self, f: impl FnOnce(&mut Setup), cx: &mut Context<Self>) {
        if let Some(s) = self.setup.as_mut() {
            f(s);
            if self.placing.is_some_and(|t| probe::row_spots(s, t).is_none()) {
                self.placing = None;
            }
            // A removed row's id comes back on the next row added, which must not inherit its typed text.
            self.fields.retain(|k, _| field_live(k, s));
            self.error = None;
            self.finer = None;
            self.schedule_save(cx);
            self.sync_marks(cx);
            self.sync_lit(cx);
            cx.notify();
        }
    }

    fn run(&mut self, cx: &mut Context<Self>) {
        self.run_with(false, cx)
    }

    /// Runs again with Fine picked under Mesh detail, where it stays.
    fn run_fine(&mut self, cx: &mut Context<Self>) {
        self.edit(|s| s.detail = Detail::Fine, cx);
        self.more_open = true;
        self.run(cx)
    }

    /// `finer` splits the part past the usual limit for this run, which the engine offered.
    fn run_with(&mut self, finer: bool, cx: &mut Context<Self>) {
        let Some(setup) = self.setup.clone() else { return };
        if self.running {
            return;
        }
        let mut fields = match setup.request() {
            Ok(f) => f,
            Err(why) => {
                self.error = Some(sentence(&why));
                self.show_step(Step::Setup, cx);
                return cx.notify();
            }
        };
        let Some(client) = self.viewport.read(cx).session_link(None).map(|l| l.client) else {
            self.error = Some(i18n::t("tool.openDocumentFirst"));
            return cx.notify();
        };
        if finer {
            fields.insert("finer".into(), json!(true));
        }
        self.save_now(true, cx);
        let model = model_of(self.viewport.read(cx).doc());
        let kinds: Vec<_> = setup.supports.iter().map(|s| s.kind).collect();
        self.ticket += 1;
        let (ticket, asked) = (self.ticket, self.asked);
        self.running = true;
        self.error = None;
        self.finer = None;
        self.task = Some(cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { client.of(asked).request_built("stress", fields) }).await;
            let _ = this.update(cx, |p, cx| {
                if p.ticket == ticket {
                    p.answered(answer, Ran { setup, model }, &kinds, cx);
                }
            });
        }));
        cx.notify();
    }

    fn answered(&mut self, answer: Answer, ran: Ran, kinds: &[model::SupportKind], cx: &mut Context<Self>) {
        self.running = false;
        self.task = None;
        let rows = ran.setup.sent_loads();
        let refusal = |message: &str, finer: bool| Some(refusal(&own_loads(message, &rows), finer));
        match answer {
            Ok(mut m) => match m.get("error") {
                Some(e) => {
                    let msg = e.get("message").and_then(Value::as_str).map_or(e.to_string(), str::to_string);
                    self.finer = e.pointer("/finer/seconds").and_then(Value::as_f64);
                    self.error = refusal(&msg, self.finer.is_some());
                    self.show_step(Step::Setup, cx);
                }
                None => {
                    for w in m.get_mut("warnings").and_then(Value::as_array_mut).into_iter().flatten() {
                        *w = w.as_str().map(|w| own_loads(w, &rows).into()).unwrap_or_default();
                    }
                    self.result = Some(format_result(&m, super::view_controls::units::unit(), kinds));
                    self.ran = Some(ran);
                    self.details_open = false;
                    self.step = Step::Results;
                    self.pins.clear();
                    self.probe = false;
                    self.replace_drawn(view::Drawn::from_reply(&m), cx);
                }
            },
            Err(r) if r.cancelled => {}
            Err(r) => {
                self.error = refusal(&r.message, false);
                self.show_step(Step::Setup, cx);
            }
        }
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(link) = self.viewport.read(cx).session_link(None) {
            link.client.of(self.asked).cancel();
        }
        self.ticket += 1;
        self.running = false;
        self.task = None;
        cx.notify();
    }

    /// (model changed, setup changed) since the last Run.
    fn stale(&self, cx: &App) -> (bool, bool) {
        let Some(ran) = &self.ran else { return (false, false) };
        let model = model_of(self.viewport.read(cx).doc()) != ran.model;
        (model, !model && !self.setup.as_ref().is_some_and(|s| same_setup(s, &ran.setup)))
    }

    /// The faces selected in the view, on the study's body, as the row's faces.
    fn use_selected(&mut self, target: Target, cx: &mut Context<Self>) {
        let v = self.viewport.read(cx);
        let picks: Vec<Pick> = v.selection().of(PickKind::Face).into_iter().cloned().collect();
        let Some(setup) = self.setup.as_ref() else { return };
        let Some(first) = picks.first() else {
            self.error = Some(i18n::t("stress.status.useSelectedFirst"));
            return cx.notify();
        };
        let body = setup.body.clone().or_else(|| first.body().map(str::to_string));
        let on: Vec<&Pick> = picks.iter().filter(|p| p.body() == body.as_deref()).collect();
        if on.is_empty() {
            self.error = Some(i18n::t("stress.status.selectedNotOnBody"));
            return cx.notify();
        }
        let mesh = |id: &str| v.bodies().iter().find(|b| b.id == id).cloned();
        let mut faces = FaceSet::default();
        for p in on {
            let (Some(sel), Pick::Face { body, face, .. }) = (p.selector(), p) else { continue };
            faces.selectors.push(sel);
            faces
                .facings
                .push(mesh(body).and_then(|b| model::mesh_facing(&b.positions, &b.indices, &b.face_ids, *face)));
        }
        self.edit(
            move |s| {
                s.set_body(body);
                match target {
                    Target::Support(id) => {
                        s.supports.iter_mut().filter(|x| x.id == id).for_each(|x| x.faces = faces.clone())
                    }
                    Target::Load(id) => s.loads.iter_mut().filter(|l| l.id == id).for_each(|l| l.faces = faces.clone()),
                }
            },
            cx,
        );
    }

    fn key_text(&self, key: &Key) -> String {
        let Some(s) = &self.setup else { return String::new() };
        let load = |id: u32| s.loads.iter().find(|l| l.id == id);
        let mark = i18n::decimal_mark();
        let shown_num = |v: f64| shown_num(v, mark);
        match key {
            Key::Force(id) => load(*id).map_or(String::new(), |l| shown_num(l.force)),
            Key::Pressure(id) => load(*id).map_or(String::new(), |l| shown_num(l.pressure)),
            Key::Custom(id, k) => load(*id).map_or(String::new(), |l| shown_num(l.custom[*k])),
            Key::Radius(target, i) => {
                let mut s = s.clone();
                probe::row_spots(&mut s, *target)
                    .and_then(|v| v.get(*i))
                    .and_then(|v| v.get("radius"))
                    .and_then(Value::as_f64)
                    .map_or(String::new(), shown_num)
            }
            Key::E => shown_num(s.custom.e),
            Key::Nu => shown_num(s.custom.nu),
            Key::Yield => shown_num(s.custom.yield_),
            Key::Density => shown_num(s.custom.density),
            Key::Elongation => s.custom.elongation.map_or(String::new(), shown_num),
            Key::Size => s.size.map_or(String::new(), shown_num),
        }
    }

    fn typed(&mut self, key: &Key, cx: &mut Context<Self>) {
        let Some(text) = self.fields.get(key).map(|f| f.input.read(cx).value().to_string()) else { return };
        let v = typed_num(&text, i18n::decimal_mark());
        let key = key.clone();
        self.edit(
            move |s| {
                let mut load = |id: u32, f: &mut dyn FnMut(&mut model::Load)| {
                    s.loads.iter_mut().filter(|l| l.id == id).for_each(|l| f(l))
                };
                match key {
                    Key::Force(id) => load(id, &mut |l| l.force = v),
                    Key::Pressure(id) => load(id, &mut |l| l.pressure = v),
                    Key::Custom(id, k) => load(id, &mut |l| l.custom[k] = v),
                    // A radius that does not read stays as it was, as a spot without one is dropped on save.
                    Key::Radius(target, i) => {
                        let spot = probe::row_spots(s, target).and_then(|spots| spots.get_mut(i));
                        if let Some(m) = spot.and_then(Value::as_object_mut).filter(|_| v > 0.) {
                            m.insert("radius".into(), json!(v));
                        }
                    }
                    Key::E => s.custom.e = v,
                    Key::Nu => s.custom.nu = v,
                    Key::Yield => s.custom.yield_ = v,
                    Key::Density => s.custom.density = v,
                    Key::Elongation => s.custom.elongation = (!text.trim().is_empty()).then_some(v),
                    Key::Size => s.size = (!text.trim().is_empty()).then_some(v),
                }
            },
            cx,
        );
    }

    /// A number box, made on first draw from the setup's value.
    fn field(
        &mut self,
        t: &Theme,
        key: Key,
        unit: Option<&str>,
        w: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if !self.fields.contains_key(&key) {
            let shown = self.key_text(&key);
            let placeholder = if key == Key::Size { "auto" } else { "" };
            let input = cx.new(|cx| InputState::new(window, cx).default_value(shown).placeholder(placeholder));
            let owner = key.clone();
            let events = cx.subscribe_in(&input, window, move |this, _, e: &InputEvent, _, cx| {
                if let InputEvent::Change = e {
                    this.typed(&owner, cx);
                }
            });
            self.fields.insert(key.clone(), Field { input, _events: events });
        }
        let input = self.fields[&key].input.clone();
        let bad = self.key_text(&key).is_empty() && !input.read(cx).value().trim().is_empty();
        let (fill, edge) = field::well(t, if bad { Check::Error } else { Check::Fine }, 0.);
        div()
            .flex()
            .items_center()
            .gap(px(S_1))
            .child(
                super::numpad::bind(div(), &input, super::numpad::kind(unit.unwrap_or_default()))
                    .w(px(w))
                    .h(px(compact::press(26.)))
                    .px(px(S_2))
                    .flex()
                    .items_center()
                    .rounded(px(R_LG))
                    .squircle()
                    .bg(fill)
                    .border_1()
                    .border_color(edge)
                    .child(
                        Input::new(&input)
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false)
                            .text_size(px(FS_SMALL))
                            .p_0(),
                    ),
            )
            .children(unit.map(|u| text(t, FS_SMALL).text_color(t.text_mute).child(u.to_string())))
    }

    /// What stands in the way of a Run, else what to do next.
    fn hint(&self) -> String {
        let setting_up = !self.probe && self.placing.is_none() && self.step == Step::Setup;
        if let Some(Err(why)) = self.setup.as_ref().filter(|_| setting_up).map(Setup::request) {
            return sentence(&why);
        }
        i18n::t(if self.probe {
            "stress.frame.hintProbe"
        } else if self.placing.is_some() {
            "stress.frame.hintSpot"
        } else {
            match self.step {
                Step::Results if self.result.is_some() => "stress.frame.hintResults",
                _ => "stress.frame.hintReady",
            }
        })
    }
}

/// The time is rough, so steps of 5 seconds, then whole minutes.
fn finer_label(seconds: f64) -> String {
    if seconds < 90. {
        return crate::i18n::tr!("stress.finer.seconds", s = ((seconds / 5.).round() as u64 * 5).max(10));
    }
    crate::i18n::tr!("stress.finer.minutes", m = (seconds / 60.).round() as u64)
}

/// FundaCAD 1's `.float-tab`: plain text, the open one underlined in the accent.
fn float_tab(t: &Theme, id: &'static str, label: String, on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .px(px(S_2))
        .pt(px(S_1))
        .pb(px(6.))
        .cursor_pointer()
        .child(text(t, 12.5).font_weight(W_SEMIBOLD).text_color(if on { t.text } else { t.text_dim }).child(label))
        .when(on, |d| {
            d.child(
                div()
                    .absolute()
                    .bottom_0()
                    .left(relative(0.25))
                    .right(relative(0.25))
                    .h(px(2.))
                    .rounded(px(R_PILL))
                    .bg(t.accent),
            )
        })
}

/// A caption over a list, with its count.
fn caption(t: &Theme, label: &str, count: Option<usize>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(S_2))
        .pt(px(S_2))
        .child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).text_color(t.text_dim).child(label.to_string()))
        .children(count.map(|n| text(t, FS_SMALL).text_color(t.text_mute).child(n.to_string())))
}

impl Render for StressPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open || self.setup.is_none() {
            return div().into_any_element();
        }
        let t = cx.theme().clone();
        let t = &t;
        let hosted = layout::hosted(Part::Stress);
        let (right, width, most) = match hosted {
            true => (0., layout::width(Part::Stress), 0.),
            false => layout::beside(Part::Stress, super::stage_w(window)),
        };
        // Placed in the window's pixels, drawn in its own.
        let z = window.area_zoom();
        // Below the view cube, as FundaCAD 1's panel sits under its cube.
        let top = super::view_cube::MARGIN + super::view_cube::size() + FLOAT_GAP;
        let above = super::titlebar::HEIGHT + layout::bar() + top + FLOAT_GAP;
        let room = (window.viewport_size().height * z - super::status::reach()).as_f32() - above;
        let (top, room) = (top / z, room / z);

        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                text(t, FS_BODY).font_weight(W_SEMIBOLD).text_color(t.accent_hot).child(i18n::t("stress.frame.title")),
            )
            .child(
                icon_button(t, "stress-close", "close", 24., 14., t.text_mute)
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
            );
        let has_result = self.result.is_some();
        let tabs = div()
            .flex()
            .gap(px(S_4))
            .px(px(S_1))
            .child(
                float_tab(t, "stress-tab-setup", i18n::t("stress.frame.tabSetup"), self.step == Step::Setup)
                    .on_click(cx.listener(|this, _, _, cx| this.show_step(Step::Setup, cx))),
            )
            .child(
                float_tab(t, "stress-tab-results", i18n::t("stress.frame.tabResults"), self.step == Step::Results)
                    .when(!has_result, |d| d.opacity(0.45).cursor_default())
                    .when(has_result, |d| d.on_click(cx.listener(|this, _, _, cx| this.show_step(Step::Results, cx)))),
            );
        let body = match self.step {
            Step::Results if has_result => self.results(t, window, cx).into_any_element(),
            _ => self.setup_step(t, window, cx).into_any_element(),
        };
        let foot = (self.step == Step::Setup).then(|| {
            let row = div().flex().items_center().gap(px(S_2)).pt(px(S_2)).border_t_1().border_color(t.line);
            if self.running {
                row.child(text(t, FS_SMALL).flex_1().text_color(t.text_dim).child(i18n::t("stress.frame.busy"))).child(
                    button(t, "stress-cancel", i18n::t("stress.frame.cancel"), false)
                        .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                )
            } else {
                row.child(
                    action(t, "stress-run", "play", i18n::t("stress.frame.run"), true)
                        .debug_selector(|| "stress-run".into())
                        .flex_1()
                        .justify_center()
                        .h(px(compact::press(32.)))
                        .on_click(cx.listener(|this, _, _, cx| this.run(cx))),
                )
            }
        });
        let finer = self.finer.filter(|_| self.step == Step::Setup && self.error.is_some() && !self.running).map(|s| {
            div().flex().child(
                action(t, "stress-finer", "sync", finer_label(s), false)
                    .on_click(cx.listener(|this, _, _, cx| this.run_with(true, cx))),
            )
        });
        let card = solid_card(t)
            .debug_selector(|| "stress-panel".into())
            .bg(t.float_bg_solid)
            .map(|d| match compact::on() {
                true => d.w_full().max_h(px(super::sheets::stand_h())),
                false if hosted => layout::fitted(Part::Stress, d.w(px(width))),
                false => d.w(px(width)).max_h(px(room.max(160.))),
            })
            .p(px(S_4))
            .gap(px(S_2))
            .child(layout::handle(Part::Stress, head))
            .child(tabs)
            .child(div().id("stress-body").flex().flex_col().min_h_0().overflow_y_scroll().child(body))
            .child(match self.error.as_ref().filter(|_| self.step == Step::Setup) {
                Some(e) => text(t, FS_SMALL).text_color(t.error.mix(0.6, t.text)).child(e.clone()),
                None => text(t, FS_SMALL).text_color(t.text_mute).child(self.hint()),
            })
            .children(finer)
            .children(foot);
        let region = super::regions::Region::Panel(super::regions::Panel::Stress);
        let card = super::regions::around(region, glass_in("stress-in", card).into_any_element(), window, cx);
        match compact::on() {
            true => super::sheets::stand(div()).child(card).into_any_element(),
            false if hosted => layout::frame(Part::Stress, card).into_any_element(),
            false => card
                .child(layout::edge(Part::Stress, Edge::Left, width, most, cx))
                .absolute()
                .top(px(top))
                .right(px(right))
                .into_any_element(),
        }
    }
}
