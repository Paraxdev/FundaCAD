//! The box a typed digit opens on a selected edge: its length, or a circle's diameter, written without opening the
//! sketch. The same box takes the size of a face that is held or was just let go.

#[cfg(test)]
#[path = "edge_len_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "edge_len_shell_tests.rs"]
mod shell_tests;

use fundacad_client::Doc;
use fundacad_core::params::{eval_node, parse_expr, refs_of, Expr};
use glam::{Vec2, Vec3};
use gpui::*;

use super::bare_lengths;
use super::drag_chip::DragChip;
use super::edge_ends::{self, Circle, Found, Why};
use super::edge_follow::Drift;
use super::edge_plan::{self, Stop};
use super::gizmo::{drag_handle, feel};
use super::push_drag::FreeChoice;
use super::section_tool::Readout;
use super::{edges, Viewport};
use crate::i18n::{self, tr};
use crate::inspect::spell_to;
use crate::inspector::{parse_in, Kind};
use crate::plastic::{Driver, Grip, Motion};
use crate::prefs::units;
use crate::selection::Pick;

/// The built edge may differ from the number typed by this many mm.
const EXACT: f64 = 1e-3;

#[derive(Default)]
pub(super) struct EdgeLen {
    open: Option<Open>,
    /// Where the click that selected an edge met it.
    spot: Option<(Pick, Vec3)>,
    /// The selection's revision when the last face drag was let go, digits are its size until another pick.
    dragged: Option<u64>,
    check: Option<Check>,
    /// What the sizes typed since the model on screen was built did.
    drift: Drift,
    steps: u64,
}

struct Open {
    target: Target,
    /// `selection_revision` the box was opened at, any other closes it.
    at: u64,
    /// None while the box still shows the size as it is.
    typed: Option<String>,
    problem: Option<String>,
    /// The drag that ended while its size was being typed, so the number still has a face to go to.
    ended: Option<DragChip>,
    /// Enter came before the model was built, or while the menu asks which parameter to change.
    waits: Option<Waits>,
}

#[derive(Clone, Copy, PartialEq)]
enum Waits {
    Build,
    Choice,
}

enum Target {
    Edge(Box<Held>),
    /// The face being dragged, or the one just let go.
    Face,
}

struct Held {
    pick: Pick,
    found: Found,
    end: usize,
    /// Which ends the number moves, the other one too where the feature grows both ways.
    moves: [bool; 2],
    /// The body's edges when this one was read.
    lines: edges::Lines,
}

/// Both sizes with as many decimals as it takes to tell them apart.
fn told_apart(got: f64, wanted: f64) -> [String; 2] {
    let unit = units::current();
    let spelled = |places| [got, wanted].map(|v| format!("{} {}", spell_to(unit.length(v), places), unit.id()));
    (3..6).map(spelled).find(|[a, b]| a != b).unwrap_or_else(|| spelled(6))
}

/// What the build of a typed size has to show.
struct Check {
    revision: u64,
    /// `selection_revision` at Enter. Whoever selects something else since keeps it.
    selected: u64,
    key: String,
    feature: String,
    /// The features that already failed before.
    failing: Vec<String>,
    edge: Option<Expected>,
    /// For a face's size, the document and value to go back to, inside the drag's own undo step.
    face: Option<(Box<Doc>, f64)>,
}

struct Expected {
    body: String,
    shape: Shape,
    wanted: f64,
}

enum Shape {
    /// The moving end first.
    Line([Vec3; 2]),
    Round(Circle),
}

fn typable(c: char, begun: bool) -> bool {
    c.is_ascii_digit() || ".,=".contains(c) || (begun && (c.is_alphanumeric() || " _+-*/^()'\"°".contains(c)))
}

/// The number in `typed`, in mm or degrees. Arithmetic and parameter names work too, with or without a leading "=".
fn value_of(typed: &str, kind: Kind, doc: Option<&Doc>) -> Result<f64, String> {
    let text = typed.trim().trim_start_matches('=').trim();
    let bare = if kind == Kind::Length { units::current().to_mm(1.) } else { 1. };
    let why = match parse_in(kind, text, bare) {
        Ok(v) => return finite(v),
        Err(why) => why,
    };
    let Ok(plain) = i18n::read_typed(text, i18n::decimal_mark()) else { return Err(why) };
    let params = doc.map(crate::sketch::solve::params).unwrap_or_default();
    let named: Vec<(&str, f64)> = params.iter().map(|(k, v)| (k.as_str(), *v)).collect();
    let mut parsed = parse_expr(&plain).map_err(|_| why.clone())?;
    if kind == Kind::Length {
        let unit = |name: &str| doc?.get("paramDefs")?.get(name)?.get("unit")?.as_str();
        let dim = |name: &str| match unit(name) {
            _ if !params.contains_key(name) => bare_lengths::PLAIN,
            None | Some("mm") => bare_lengths::LENGTH,
            Some("deg") => bare_lengths::ANGLE,
            Some(_) => bare_lengths::PLAIN,
        };
        let value = |e: &Expr| eval_node(e, &named[..]).ok();
        // A parameter without a definition may be a count or an angle, in mm nothing depends on which.
        let loose = bare == 1. && refs_of(&parsed).iter().any(|n| params.contains_key(n) && unit(n).is_none());
        if !loose {
            let whole = bare_lengths::Reader { bare, dim: &dim, value: &value }.in_mm(parsed);
            parsed = whole.ok_or_else(|| i18n::t("viewport.edgeLen.notLength"))?;
        }
    }
    eval_node(&parsed, &named[..]).map_err(|_| why).and_then(finite)
}

fn finite(v: f64) -> Result<f64, String> {
    v.is_finite().then_some(v).ok_or_else(|| i18n::t("field.problem.notFinite"))
}

fn why_not(why: Why) -> String {
    i18n::t(match why {
        Why::Freeform => "viewport.edgeLen.freeform",
        Why::Seam => "viewport.edgeLen.seam",
        Why::Ends => "viewport.edgeLen.ends",
    })
}

/// The sign that turns a grip's value into the size shown, an extrude down has a negative distance.
fn sign(g: &Grip) -> f64 {
    if g.press_pull.is_none() && g.start < 0.0 {
        -1.0
    } else {
        1.0
    }
}

fn vec2(p: Point<Pixels>) -> Vec2 {
    Vec2::new(p.x.as_f32(), p.y.as_f32())
}

#[cfg(test)]
impl EdgeLen {
    pub(super) fn use_some(&mut self) {
        self.dragged = Some(4);
        self.steps = 2;
    }

    pub(super) fn expect_more(&mut self, mm: f64) {
        self.check.as_mut().and_then(|c| c.edge.as_mut()).unwrap().wanted += mm;
    }

    pub(super) fn used(&self) -> bool {
        self.open.is_some() || self.spot.is_some() || self.dragged.is_some() || self.check.is_some() || self.steps > 0
    }
}

impl Viewport {
    pub fn len_open(&self) -> bool {
        self.edge_len.open.as_ref().is_some_and(|o| self.len_kept(o))
    }

    /// Whether the selection is still the one the box was opened on.
    fn len_kept(&self, open: &Open) -> bool {
        self.push.is_some() || open.at == self.selection_revision()
    }

    fn len_free(&self) -> bool {
        self.tool.is_none()
            && self.sketch.is_none()
            && !self.sketch_ui.picking
            && self.blend.as_ref().is_none_or(|b| b.is_released())
            && self.point_pick.is_none()
            && self.key_aim.is_none()
            && self.cube_pick.is_none()
            && !self.mechanism_picking()
            && !self.section_editing()
            && !self.section_aiming()
            && !self.typing()
            && self.inspect.card != Some(super::inspecting::Card::Measure)
            && self.session.is_some()
    }

    /// The selected edge when it is the whole selection, or how many edges are.
    fn len_edges(&self) -> Result<Pick, usize> {
        let picks = &self.picking.selection.picks;
        let edges = picks.iter().filter(|p| matches!(p, Pick::Edge { .. })).count();
        match &picks[..] {
            [one] if edges == 1 => Ok(one.clone()),
            _ if edges == picks.len() => Err(edges),
            _ => Err(0),
        }
    }

    pub(super) fn len_status(&self) -> Option<String> {
        if !self.len_free() || self.push.is_some() {
            return None;
        }
        match self.edge_len.open.as_ref().filter(|o| self.len_kept(o)).map(|o| &o.target) {
            Some(Target::Edge(held)) => {
                let both = matches!(&held.found, Found::Line { ends, .. } if ends.iter().all(|e| e.wall.is_some()));
                both.then(|| i18n::t("viewport.edgeLen.tab"))
            }
            Some(Target::Face) => None,
            None => self.len_edges().ok().map(|_| i18n::t("viewport.edgeLen.hint")),
        }
    }

    /// Notes where a click met the edge it picks, its nearer end is the one that moves.
    pub(super) fn len_spot(&mut self, pick: &Pick, position: Point<Pixels>) {
        let Pick::Edge { body, edge, .. } = pick else { return };
        let Some(bi) = self.scene.body_index(body) else { return };
        let Some((spot, ..)) = self.edge_spot(bi, *edge as usize, self.local(position)) else { return };
        self.edge_len.spot = Some((pick.clone(), spot));
    }

    /// The held face was let go, its size can still be typed.
    pub(super) fn len_let_go(&mut self, run: &DragChip) {
        self.edge_len.dragged = Some(self.picking.revision);
        let at = self.selection_revision();
        if let Some(open) = self.edge_len.open.as_mut().filter(|o| matches!(o.target, Target::Face)) {
            (open.ended, open.at) = (Some(run.clone()), at);
        }
    }

    pub fn len_escape(&mut self, cx: &mut Context<Self>) -> bool {
        let open = self.len_open();
        self.len_close();
        if open {
            cx.notify();
        }
        open
    }

    /// The last drag, live or ended with nothing changed while its number was typed.
    fn len_chip(&self) -> Option<&DragChip> {
        let ended = || self.edge_len.open.as_ref()?.ended.as_ref().filter(|c| self.doc() == Some(&c.before));
        self.live_chip().or_else(|| ended().filter(|_| self.push.is_none()))
    }

    /// The edge Measure's only probe came from, when its length or diameter can be typed, and that row's name.
    pub fn len_measured(&self) -> Option<(Pick, String)> {
        let [crate::inspect::measure::Probe::Edge { .. }] = &self.inspecting().probes[..] else { return None };
        let pick = self.edge_len.spot.as_ref()?.0.clone();
        match self.len_read(&pick).ok()? {
            Found::Line { .. } => Some((pick, i18n::t("field.length"))),
            Found::Round(c) => c.closed.then(|| (pick, i18n::t("field.diameter"))),
        }
    }

    pub(super) fn len_close(&mut self) {
        self.edge_len.open = None;
    }

    /// Whether typed digits hold the size of the face being dragged, so the pointer no longer does.
    pub(super) fn len_holds_push(&self) -> bool {
        self.edge_len.open.as_ref().is_some_and(|o| matches!(o.target, Target::Face) && o.typed.is_some())
    }

    /// A key for the box, or one that opens it. True when used.
    pub fn len_key(&mut self, key: &str, text: Option<&str>, cx: &mut Context<Self>) -> bool {
        if self.edge_len.open.is_some() && !(self.len_free() && self.len_open()) {
            self.len_close();
        }
        let c = text.and_then(|t| t.chars().next());
        let Some(open) = self.edge_len.open.as_mut() else {
            return c.is_some_and(|c| typable(c, false)) && self.len_free() && self.len_begin(c, cx);
        };
        match key {
            "enter" => {
                self.len_enter(cx);
                return true;
            }
            "escape" => self.len_close(),
            "tab" => self.len_swap(cx),
            "backspace" => {
                let mut left = open.typed.take().unwrap_or_default();
                left.pop();
                (open.typed, open.problem) = (Some(left), None);
            }
            "delete" => (open.typed, open.problem) = (Some(String::new()), None),
            _ => {
                let Some(c) = c.filter(|c| typable(*c, true)) else { return false };
                open.typed.get_or_insert_default().push(c);
                open.problem = None;
            }
        }
        cx.notify();
        true
    }

    fn len_begin(&mut self, c: Option<char>, cx: &mut Context<Self>) -> bool {
        let face =
            self.push.is_some() || (self.edge_len.dragged == Some(self.picking.revision) && self.live_chip().is_some());
        let target = match (face, self.len_edges()) {
            (true, _) => Ok(Target::Face),
            (false, Ok(pick)) => self.len_hold(pick).map(|h| Target::Edge(Box::new(h))),
            (false, Err(0)) => return false,
            (false, Err(_)) => Err(i18n::t("viewport.edgeLen.several")),
        };
        match target {
            Ok(target) => {
                let typed = c.map(String::from);
                let at = self.selection_revision();
                self.edge_len.open = Some(Open { target, at, typed, problem: None, ended: None, waits: None });
            }
            Err(why) => self.say(why, cx),
        }
        cx.notify();
        true
    }

    /// Opens the box on `pick`, for the length in the Measure card.
    pub fn len_edit(&mut self, pick: Pick, cx: &mut Context<Self>) {
        self.open_card(None, cx);
        self.set_selection(vec![pick], cx);
        if self.len_free() {
            self.len_begin(None, cx);
        }
    }

    pub(super) fn len_read(&self, pick: &Pick) -> Result<Found, String> {
        let Pick::Edge { body, edge, .. } = pick else { return Err(why_not(Why::Freeform)) };
        let ei = *edge as usize;
        let body = self.scene.body_index(body).map(|bi| (bi, &self.scene.bodies[bi]));
        let found = body.and_then(|(bi, b)| Some((b, self.picking.lines().get(bi)?.get(ei)?)));
        let (body, line) = found.ok_or_else(|| why_not(Why::Seam))?;
        let doc = self.doc();
        let blend = |face: u32| {
            let f = body.owner(face).zip(doc).and_then(|(id, d)| crate::tools::feature(d, id)?.get("type")?.as_str());
            matches!(f, Some("fillet" | "chamfer"))
        };
        edge_ends::read(body, line, ei, &blend).map_err(why_not)
    }

    fn len_hold(&self, pick: Pick) -> Result<Held, String> {
        let found = self.len_read(&pick)?;
        let mut end = 1;
        if let Found::Line { ends, .. } = &found {
            if let Some((_, spot)) = self.edge_len.spot.as_ref().filter(|(p, _)| *p == pick) {
                end = usize::from(spot.distance(ends[1].at) <= spot.distance(ends[0].at));
            }
            if ends[end].wall.is_none() {
                end = 1 - end;
            }
        }
        let lines = self.len_lines(&pick).cloned().ok_or_else(|| why_not(Why::Seam))?;
        let mut held = Held { pick, found, end, moves: [true; 2], lines };
        held.moves = self.len_moves(&held);
        Ok(held)
    }

    fn len_lines(&self, pick: &Pick) -> Option<&edges::Lines> {
        self.picking.lines().get(self.scene.body_index(pick.body()?)?)
    }

    /// The edge as the build on screen has it, None when it cannot be told for certain.
    fn len_again(&self, held: &Held) -> Option<(Pick, Found)> {
        let Pick::Edge { body, edge, .. } = &held.pick else { return None };
        let tol = (self.radius * 1e-5).max(EXACT as f32);
        let ei = self.edge_len.drift.find(&held.lines, *edge as usize, self.len_lines(&held.pick)?, tol)?;
        let pick = self.edge_pick(self.scene.body_index(body)?, ei)?;
        let found = self.len_read(&pick).ok()?;
        Some((pick, found))
    }

    fn len_plan(&self, held: &Held, wanted: f64) -> Result<edge_plan::Plan, Stop> {
        let gone = || Stop::Why(why_not(Why::Seam));
        let doc = self.doc().ok_or_else(gone)?;
        let body = held.pick.body().and_then(|b| self.scene.body_index(b)).ok_or_else(gone)?;
        edge_plan::plan(doc, &self.free_picks, &self.scene.bodies[body], &held.found, held.end, wanted)
    }

    /// Which ends a longer edge moves, found by planning one.
    fn len_moves(&self, held: &Held) -> [bool; 2] {
        let mut own = [false; 2];
        own[held.end] = true;
        match self.len_plan(held, held.found.size() as f64 + 1.0) {
            Ok(p) if p.moves != [false; 2] => p.moves,
            _ => own,
        }
    }

    fn len_swap(&mut self, cx: &mut Context<Self>) {
        let Some(Open { target: Target::Edge(held), .. }) = self.edge_len.open.as_ref() else { return };
        let Found::Line { ends, .. } = &held.found else { return };
        let end = 1 - held.end;
        if ends[end].wall.is_none() {
            return self.say(i18n::t("viewport.edgeLen.end"), cx);
        }
        let mut next = Held { pick: held.pick.clone(), end, lines: held.lines.clone(), ..**held };
        next.moves = self.len_moves(&next);
        if next.moves == held.moves && !held.moves[end] {
            self.say(i18n::t("viewport.edgeLen.oneEnd"), cx);
        }
        if let Some(open) = self.edge_len.open.as_mut() {
            (open.target, open.problem) = (Target::Edge(Box::new(next)), None);
        }
    }

    /// The grip whose size the box shows while a face is held or was just let go, with that size.
    fn len_grip(&self) -> Option<(&Grip, f64)> {
        if let Some(p) = &self.push {
            return Some((&p.grip, p.value));
        }
        let c = self.len_chip()?;
        match c.alt.as_ref().filter(|_| c.flipped) {
            Some(alt) => Some((alt, alt.value(c.first.travel(c.value)))),
            None => Some((&c.first, c.value)),
        }
    }

    fn len_refuse(&mut self, why: String, cx: &mut Context<Self>) {
        if let Some(open) = self.edge_len.open.as_mut() {
            (open.problem, open.waits) = (Some(why), None);
        }
        cx.notify();
    }

    fn len_unbuilt(&self) -> bool {
        let answered = self.build_seen.failed.as_ref().map(|f| f.0).max(self.build_seen.built);
        let sent = self.session.as_ref().map(|s| s.sent);
        answered.max(Some(self.build_seen.stopped)) < sent || self.stream.is_some()
    }

    /// Enter, or the box's tick: applies the number, and closes the box where nothing was typed.
    pub fn len_enter(&mut self, cx: &mut Context<Self>) {
        let kept = self.len_open();
        let face = match self.edge_len.open.as_ref() {
            None => return,
            Some(o) if o.typed.is_none() || !kept => {
                self.len_close();
                return cx.notify();
            }
            Some(o) => matches!(o.target, Target::Face),
        };
        let turn = face && self.len_grip().is_some_and(|(g, _)| g.motion == Motion::Turn);
        let kind = if turn { Kind::Angle } else { Kind::Length };
        let typed = self.edge_len.open.as_ref().and_then(|o| o.typed.clone()).unwrap_or_default();
        let value = match value_of(&typed, kind, self.doc()) {
            Ok(v) => v,
            Err(why) => return self.len_refuse(why, cx),
        };
        // The mesh on screen is older than the document, its edges and faces are not the ones to change.
        let settling = self.push.as_ref().is_some_and(|p| p.released) || (self.push.is_none() && self.len_unbuilt());
        if settling {
            if let Some(o) = self.edge_len.open.as_mut() {
                o.waits = Some(Waits::Build);
            }
            return;
        }
        match face {
            true => self.len_face(value, cx),
            false => self.len_apply(value, cx),
        }
    }

    fn len_apply(&mut self, wanted: f64, cx: &mut Context<Self>) {
        let Some(Open { target: Target::Edge(held), .. }) = self.edge_len.open.as_ref() else { return };
        if wanted <= 0.0 {
            return self.len_refuse(tr!("field.problem.positive", label = self.len_label()), cx);
        }
        let plan = match self.len_plan(held, wanted) {
            Ok(plan) => plan,
            Err(Stop::Why(why)) => return self.len_refuse(why, cx),
            Err(Stop::Ask { target, names }) => {
                let at = self.len_readout().map(|r| r.at).unwrap_or_default();
                if let Some(o) = self.edge_len.open.as_mut() {
                    o.waits = Some(Waits::Choice);
                }
                return cx.emit(FreeChoice { at, target, names });
            }
        };
        if self.doc() == Some(&plan.doc) {
            self.len_close();
            return cx.notify();
        }
        let mut drift = self.edge_len.drift.clone();
        let shape = match held.found {
            Found::Round(c) => {
                drift.grew(if c.closed { wanted as f32 / 2.0 } else { wanted as f32 } - c.radius);
                Shape::Round(c)
            }
            Found::Line { ends, length } => {
                let grown = (wanted - length as f64) as f32;
                let each = if plan.moves == [true; 2] { grown * 0.5 } else { grown };
                let at = |i: usize| ends[i].at + ends[i].out * if plan.moves[i] { each } else { 0.0 };
                drift.moved([0, 1].map(|i| at(i) - ends[i].at));
                Shape::Line([at(held.end), at(1 - held.end)])
            }
        };
        let edge = held.pick.body().map(|b| Expected { body: b.to_string(), shape, wanted });
        self.edge_len.steps += 1;
        let key = format!("edge length {}", self.edge_len.steps);
        let failing = self.len_failing();
        self.undo.close();
        let doc = plan.doc;
        let write = move |d: &mut Doc| {
            d.clone_from(&doc);
            Ok(())
        };
        match self.edit_step(Some(key.clone()), None, write, cx) {
            Ok(Some(revision)) => {
                let (feature, selected) = (plan.feature, self.selection_revision());
                self.edge_len.check = Some(Check { revision, selected, key, feature, failing, edge, face: None });
                self.edge_len.drift = drift;
                self.len_close();
            }
            Ok(None) => self.len_close(),
            Err(why) => self.len_refuse(why, cx),
        }
    }

    fn len_face(&mut self, value: f64, cx: &mut Context<Self>) {
        let Some((grip, _)) = self.len_grip() else { return self.len_close() };
        let value = value * sign(grip);
        if grip.clamp(value, value) != value {
            return self.len_refuse(i18n::t("viewport.edgeLen.tooFar"), cx);
        }
        if self.push.is_some() {
            self.len_close();
            self.set_value(value, cx);
            self.release(cx);
            return self.hurry_build();
        }
        let Some((c, now)) = self.len_chip().zip(self.doc()) else { return self.len_close() };
        let (grip, first) = match c.alt.as_ref().filter(|_| c.flipped) {
            Some(alt) => (alt, c.first.raw(alt.travel(value))),
            None => (&c.first, value),
        };
        let mut doc = c.before.clone();
        if let Err(why) = grip.apply(&mut doc, value) {
            return self.len_refuse(why, cx);
        }
        let mut chip = c.clone();
        chip.value = first;
        let (key, feature, face) = (c.key.clone(), grip.feature.clone(), Some((Box::new(now.clone()), c.value)));
        let failing = self.len_failing();
        let write = move |d: &mut Doc| {
            d.clone_from(&doc);
            Ok(())
        };
        match self.edit_step(Some(key.clone()), None, write, cx) {
            Ok(edited) => {
                self.chip = Some(chip);
                let selected = self.selection_revision();
                self.edge_len.check =
                    edited.map(|revision| Check { revision, selected, key, feature, failing, edge: None, face });
                self.len_close();
            }
            Err(why) => self.len_refuse(why, cx),
        }
    }

    fn len_failing(&self) -> Vec<String> {
        self.issues.iter().filter(|i| !i.warning && !i.note).map(|i| i.feature_id.clone()).collect()
    }

    /// After `choose_free`: a box that asked goes on with the parameter. True when one did.
    pub(super) fn len_chosen(&mut self, cx: &mut Context<Self>) -> bool {
        let asked = self.edge_len.open.as_mut().filter(|o| o.waits == Some(Waits::Choice));
        let Some(open) = asked else { return false };
        open.waits = None;
        self.len_enter(cx);
        true
    }

    /// Reads the edge again once a build is on screen, and applies a number whose Enter waited for it.
    pub(super) fn len_tick(&mut self, cx: &mut Context<Self>) {
        if self.push.is_some() || self.len_unbuilt() {
            return;
        }
        let Some(open) = self.edge_len.open.as_ref() else {
            self.edge_len.drift = Drift::default();
            return;
        };
        let waits = open.waits == Some(Waits::Build);
        if !self.len_open() {
            return self.len_close();
        }
        if let Target::Edge(held) = &open.target {
            let Some((pick, found)) = self.len_again(held) else {
                self.len_close();
                // The rest of the digits would open a new box on whatever is selected now.
                self.set_selection(vec![], cx);
                return self.say(i18n::t("viewport.edgeLen.lost"), cx);
            };
            self.len_carry(pick, found, cx);
            self.edge_len.drift = Drift::default();
        }
        if waits {
            if let Some(o) = self.edge_len.open.as_mut() {
                o.waits = None;
            }
            self.len_enter(cx);
        }
    }

    /// The open box goes on with its edge as a rebuild left it.
    fn len_carry(&mut self, pick: Pick, found: Found, cx: &mut Context<Self>) {
        self.set_selection(vec![pick.clone()], cx);
        let at = self.selection_revision();
        let Some(lines) = self.len_lines(&pick).cloned() else { return self.len_close() };
        if let Some(Open { target: Target::Edge(held), at: opened, .. }) = self.edge_len.open.as_mut() {
            if let (Found::Line { ends: was, .. }, Found::Line { ends: now, .. }) = (&held.found, &found) {
                if was[held.end].out.dot(now[held.end].out) < 0.0 {
                    held.end = 1 - held.end;
                }
            }
            (held.pick, held.found, held.lines, *opened) = (pick, found, lines, at);
        }
    }

    /// Holds the build of a typed size against the number, and takes the step back when it is not that.
    pub(super) fn len_built(&mut self, revision: u64, cx: &mut Context<Self>) {
        let Some(check) = self.edge_len.check.take_if(|c| revision >= c.revision) else { return };
        let failed = self.issues.iter().filter(|i| !i.warning && !i.note);
        let failed: Vec<_> = failed.filter(|i| !check.failing.contains(&i.feature_id)).collect();
        let own = failed.iter().find(|i| i.feature_id == check.feature).map(|i| i.message.clone());
        let first = failed.first().map(|i| i.message.clone());
        let Some(edge) = check.edge.as_ref() else {
            if let Some(why) = own {
                self.len_take_back(check, why, cx);
            }
            return;
        };
        // Mesh points are f32, a part meters wide has coarser steps than EXACT.
        let exact = EXACT.max(self.radius as f64 * 5e-7);
        let near = self.len_find(edge);
        match near {
            Some((pick, size, spot)) if own.is_none() && (size - edge.wanted).abs() <= exact => {
                // An open box looks for its own edge.
                if self.len_open() || self.selection_revision() != check.selected {
                    return;
                }
                self.set_selection(vec![pick.clone()], cx);
                self.edge_len.spot = Some((pick, spot));
            }
            Some((_, size, _)) if own.is_none() && first.is_none() => {
                let [got, wanted] = told_apart(size, edge.wanted);
                let why = tr!("viewport.edgeLen.off", got = got, wanted = wanted);
                self.len_take_back(check, why, cx);
            }
            _ => {
                let why = own.or(first).unwrap_or_else(|| i18n::t("viewport.edgeLen.gone"));
                self.len_take_back(check, why, cx);
            }
        }
    }

    pub(super) fn len_failed(&mut self, revision: u64, why: &str, cx: &mut Context<Self>) {
        if let Some(check) = self.edge_len.check.take_if(|c| revision >= c.revision) {
            self.len_take_back(check, why.to_string(), cx);
        }
    }

    pub(super) fn len_stopped(&mut self, revision: u64) {
        self.edge_len.check.take_if(|c| revision >= c.revision);
    }

    /// The built edge nearest the one expected, its size and the point of its moving end.
    fn len_find(&self, want: &Expected) -> Option<(Pick, f64, Vec3)> {
        let bi = self.scene.body_index(&want.body)?;
        let tol = self.radius * 1e-5 + 1e-6;
        let lines = self.picking.lines().get(bi)?.iter().enumerate();
        let (ei, _, size, spot) = lines
            .filter_map(|(ei, line)| match &want.shape {
                Shape::Line([end, other]) => {
                    let dir = edges::straight(line)?;
                    let (a, b) = (*line.first()?, *line.last()?);
                    if dir.dot((*end - *other).try_normalize()?).abs() < 0.9999 {
                        return None;
                    }
                    let off = |a: Vec3, b: Vec3| a.distance(*end) + b.distance(*other);
                    let (off, spot) = if off(a, b) < off(b, a) { (off(a, b), a) } else { (off(b, a), b) };
                    Some((ei, off as f64, a.distance(b) as f64, spot))
                }
                Shape::Round(old) => {
                    let c = edge_ends::circle(line, tol).filter(|c| c.closed == old.closed)?;
                    if c.axis.dot(old.axis).abs() < 0.9999 {
                        return None;
                    }
                    let size = Found::Round(c).size() as f64;
                    // An arc's center moves with its size where the arc rounds a corner.
                    let slack = if c.closed { 1.0 } else { 0.1 };
                    let off = c.center.distance(old.center) as f64 * slack + (size - want.wanted).abs();
                    Some((ei, off, size, c.spot))
                }
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        Some((self.edge_pick(bi, ei)?, size, spot))
    }

    fn len_take_back(&mut self, check: Check, why: String, cx: &mut Context<Self>) {
        // An edit made since holds a document of its own, only the message is left to give.
        if self.undo.open_key() != Some(check.key.as_str()) {
            return self.say(why, cx);
        }
        let before = match check.face {
            Some((doc, value)) => {
                if let Some(c) = self.chip.as_mut() {
                    c.value = value;
                }
                if self.chip.as_ref().is_some_and(|c| c.before == *doc) {
                    self.chip = None;
                    self.undo.take_open(&check.key);
                }
                Some(*doc)
            }
            None => self.undo.take_open(&check.key),
        };
        let (Some(before), Some(session)) = (before, self.session.as_mut()) else { return };
        if let Err(e) = session.edit(move |d| {
            d.clone_from(&before);
            Ok(())
        }) {
            return self.refuse(e, cx);
        }
        self.win.changes += 1;
        self.hover = None;
        self.say(tr!("viewport.edgeLen.wentBack", why = why), cx);
        cx.notify();
    }

    pub fn len_label(&self) -> String {
        let key = match self.edge_len.open.as_ref().map(|o| &o.target) {
            Some(Target::Edge(held)) => match held.found {
                Found::Round(c) if c.closed => "field.diameter",
                Found::Round(_) => "field.radius",
                Found::Line { .. } => "field.length",
            },
            Some(Target::Face) => return self.len_grip().map(|(g, _)| self.len_named(g)).unwrap_or_default(),
            _ => "field.length",
        };
        i18n::t(key)
    }

    fn len_named(&self, g: &Grip) -> String {
        let Driver::Field { feature, field } = &g.driver else { return g.label() };
        let kind = self.doc().and_then(|d| crate::tools::feature(d, feature)?.get("type")?.as_str());
        match (kind, field.as_str()) {
            (Some("extrude"), "distance") => i18n::t("field.depth"),
            (_, "length" | "width" | "height" | "depth" | "distance" | "radius" | "diameter" | "angle") => {
                i18n::t(&format!("field.{field}"))
            }
            _ => g.label(),
        }
    }

    pub fn len_problem(&self) -> Option<String> {
        self.edge_len.open.as_ref()?.problem.clone()
    }

    pub fn len_unit(&self) -> &'static str {
        let turn = matches!(self.edge_len.open.as_ref().map(|o| &o.target), Some(Target::Face))
            && self.len_grip().is_some_and(|(g, _)| g.motion == Motion::Turn);
        if turn {
            "°"
        } else {
            units::current().id()
        }
    }

    /// The arrows at the ends the number moves, root and tip on screen.
    pub(super) fn len_arrows(&self) -> Vec<(Vec2, Vec2)> {
        let Some(Open { target: Target::Edge(held), .. }) = self.edge_len.open.as_ref() else { return Vec::new() };
        let spots: Vec<(Vec3, Vec3)> = match &held.found {
            Found::Line { ends, .. } => (0..2).filter(|i| held.moves[*i]).map(|i| (ends[i].at, ends[i].out)).collect(),
            Found::Round(c) => vec![(c.spot, (c.spot - c.center).normalize_or_zero())],
        };
        let arrow = |(at, out): (Vec3, Vec3)| {
            let tip = at + out * feel::SHORT_ARROW * self.world_per_px(at)?;
            Some((vec2(self.to_screen(at)?), vec2(self.to_screen(tip)?)))
        };
        spots.into_iter().filter_map(arrow).collect()
    }

    pub fn len_readout(&self) -> Option<Readout> {
        let open = self.edge_len.open.as_ref().filter(|o| self.len_free() && self.len_kept(o))?;
        let (shown, spots) = match &open.target {
            Target::Edge(held) => (held.found.size() as f64, self.len_arrows()),
            Target::Face => {
                let (g, v) = self.len_grip()?;
                let at = match &self.push {
                    Some(p) => p.anchor + p.axis * p.grip.travel(p.value),
                    None => self.len_chip()?.at,
                };
                let at = vec2(self.to_screen(at)?);
                (v * sign(g), vec![(at, at)])
            }
        };
        let angle = self.len_unit() == "°";
        let (text, held) = match &open.typed {
            Some(t) => {
                let kind = if angle { Kind::Angle } else { Kind::Length };
                (format!("{t}|"), value_of(t, kind, self.doc()).is_ok())
            }
            None => {
                let v = if angle { shown } else { units::current().length(shown) };
                (i18n::show_stored(&(units::display_round(v) + 0.).to_string(), i18n::decimal_mark()), true)
            }
        };
        let gap = super::popup_spot::CURSOR;
        let x = spots.iter().map(|(a, b)| a.x.max(b.x)).fold(f32::MIN, f32::max);
        let y = spots.first()?.0.y;
        let at = point(px(x + gap), px(y + gap));
        Some(Readout { text, held, at, beside: (x, gap, self.win.bounds.origin.x.as_f32()) })
    }

    pub(super) fn paint_len(&self, [color, _, bg]: [Hsla; 3], window: &mut Window) {
        if !(self.len_free() && self.len_open()) {
            return;
        }
        for (root, tip) in self.len_arrows() {
            drag_handle(window, root, tip, 1.0, color, bg);
        }
    }
}
