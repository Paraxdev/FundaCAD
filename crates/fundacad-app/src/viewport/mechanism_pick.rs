//! Making a mechanism, FundaCAD 1's startMechanism: clicks give the ground and each joint's two sides, the card or the
//! keys give the kinds and the drive.

use gpui::{Context, EventEmitter, MouseButton, MouseMoveEvent, Pixels, Point};

use super::blend::point_of;
use super::Viewport;
use crate::i18n::{self, tr};
use crate::items;
use crate::selection::Pick;
use crate::tools::mechanism::{Choice, Draft, JointLine, Step};

/// The step the last choice added, for the shell to select in History.
pub struct MechanismMade(pub String);

impl EventEmitter<MechanismMade> for Viewport {}

#[derive(Clone, Debug, Default)]
pub(super) struct MechanismPick {
    draft: Draft,
    down: Option<Point<Pixels>>,
}

/// What the card shows, bodies by their names in Items.
pub struct MechanismView {
    pub step: Step,
    pub ground: Option<String>,
    pub joints: Vec<JointLine>,
    pub choices: Vec<Choice>,
    pub at: usize,
}

impl Viewport {
    pub fn mechanism_picking(&self) -> bool {
        self.mechanism.is_some()
    }

    pub fn start_mechanism(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        if self.tool.is_some() {
            return Err(i18n::t("ctx.busy"));
        }
        if self.push.is_some() {
            return Err(i18n::t("viewport.pushing"));
        }
        self.blend_before_step(cx);
        self.finish_key_aim(cx);
        self.end_plane_pick();
        self.end_pick_run();
        self.clear_selection(cx);
        self.select_light(None, cx);
        self.hover = None;
        self.picking.hover_edge = None;
        self.set_highlight(None, cx);
        self.mechanism = Some(MechanismPick::default());
        cx.notify();
        Ok(())
    }

    /// Drops a running point pick or mechanism, as another tool starts.
    pub(super) fn end_pick_run(&mut self) {
        self.point_pick = None;
        self.lay_down();
        if self.mechanism.take().is_some() {
            self.picking.lit_edge = None;
            self.picking.revision += 1;
        }
    }

    /// Esc at any step drops all of it.
    pub fn mechanism_cancel(&mut self, cx: &mut Context<Self>) -> bool {
        if self.mechanism.is_none() {
            return false;
        }
        self.light(None, cx);
        self.end_pick_run();
        self.say(i18n::t("tool.mechanism.cancelled"), cx);
        cx.notify();
        true
    }

    pub fn mechanism_view(&self) -> Option<MechanismView> {
        let (d, doc) = (&self.mechanism.as_ref()?.draft, self.doc()?);
        let refs: Vec<items::BodyRef> = self.built.iter().map(|b| items::BodyRef::of(b)).collect();
        let names = items::body_labels(&refs, |id| items::user_body_name(doc, id));
        let name = |id: &str| names.get(id).cloned().unwrap_or_else(|| id.to_string());
        let named = |j: JointLine| JointLine { a: name(&j.a), b: j.b.as_deref().map(name), ..j };
        Some(MechanismView {
            step: d.step(),
            ground: d.ground().map(name),
            joints: d.lines().into_iter().map(named).collect(),
            choices: d.choices(),
            at: d.at,
        })
    }

    pub(super) fn mechanism_prompt(&self) -> Option<String> {
        Some(self.mechanism.as_ref()?.draft.prompt())
    }

    fn mechanism_changed(&mut self, cx: &mut Context<Self>) {
        self.light(None, cx);
        self.said = None;
        self.picking.revision += 1;
        cx.notify();
    }

    pub fn mechanism_back(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.mechanism.as_mut() else { return };
        m.draft.back();
        self.mechanism_changed(cx);
    }

    /// The remove button of the last joint on the card.
    pub fn mechanism_drop_joint(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.mechanism.as_mut() else { return };
        m.draft.drop_joint();
        self.mechanism_changed(cx);
    }

    pub fn mechanism_choose(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(m) = self.mechanism.as_mut() else { return };
        let made = m.draft.choose(i);
        self.mechanism_changed(cx);
        if let Some(feature) = made {
            self.mechanism_make(feature, cx);
        }
    }

    fn mechanism_make(&mut self, feature: serde_json::Value, cx: &mut Context<Self>) {
        let Some(doc) = self.doc() else { return };
        let (id, start) = crate::tools::stamped(doc, crate::tools::Start { feature, need: Vec::new() });
        let mut shown = doc.clone();
        let _ = crate::tools::insert(&mut shown, start.feature.clone());
        let label = tr!("step.label.add", step = crate::timeline::labels::name_of(&shown, &id));
        self.end_pick_run();
        match self.edit_step(None, Some(label), move |d| crate::tools::insert(d, start.feature.clone()), cx) {
            Ok(_) => cx.emit(MechanismMade(id)),
            Err(why) => self.say(why, cx),
        }
    }

    /// The keys of a running mechanism: up and down with Enter or a number for a choice, Backspace takes back.
    pub fn mechanism_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(m) = self.mechanism.as_mut() else { return false };
        let at = m.draft.at;
        match key {
            "up" | "down" => {
                m.draft.walk(key == "down");
                cx.notify();
            }
            "enter" => self.mechanism_choose(at, cx),
            "backspace" | "delete" => self.mechanism_back(cx),
            _ => match key.parse::<usize>() {
                Ok(n @ 1..=9) => self.mechanism_choose(n - 1, cx),
                _ => return false,
            },
        }
        true
    }

    /// The edge under the cursor, else the face. One on the part already picked gives way to the other.
    fn mechanism_at(&self, position: Point<Pixels>) -> Option<Pick> {
        let draft = &self.mechanism.as_ref()?.draft;
        let (face, edge) = self.picks_at(position, self.edge_reach());
        let edge = edge.map(|(_, _, p)| p);
        match draft.step() {
            Step::Ground => Some(Pick::Body { body: face.or(edge)?.body()?.into() }),
            Step::Moves | Step::Joins => {
                let free = |p: &Pick| p.body().is_some() && p.body() != draft.excluded();
                edge.clone().filter(free).or_else(|| face.clone().filter(free)).or(edge).or(face)
            }
            Step::Kind | Step::Drive => None,
        }
    }

    pub(super) fn mechanism_take(&mut self, pick: &Pick, cx: &mut Context<Self>) {
        let Some(m) = self.mechanism.as_mut() else { return };
        let took = match (m.draft.step(), pick.body(), pick.selector()) {
            (Step::Ground, Some(body), _) => {
                m.draft.take_ground(body);
                Ok(())
            }
            (Step::Moves | Step::Joins, Some(body), Some(axis)) if point_of(&axis).is_some() => {
                m.draft.take_side(body, axis)
            }
            (Step::Moves | Step::Joins, ..) => {
                let kind = if matches!(pick, Pick::Edge { .. }) { "edge" } else { "face" };
                Err(tr!("tool.mechanism.noPart", kind = kind))
            }
            _ => return,
        };
        match took {
            Ok(()) => self.mechanism_changed(cx),
            Err(why) => self.say(why, cx),
        }
    }

    /// An Items row clicked while a mechanism is made: a body's gives the ground, no other changes what is picked.
    pub fn mechanism_take_row(&mut self, pick: Option<&Pick>, cx: &mut Context<Self>) -> bool {
        let Some(m) = self.mechanism.as_ref() else { return false };
        if let Some(pick @ Pick::Body { .. }) = pick.filter(|_| m.draft.step() == Step::Ground) {
            self.mechanism_take(pick, cx);
        }
        true
    }

    pub(super) fn mechanism_press(&mut self, position: Point<Pixels>) -> bool {
        let Some(m) = self.mechanism.as_mut() else { return false };
        m.down = Some(position);
        true
    }

    pub(super) fn mechanism_release(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some(down) = self.mechanism.as_mut().and_then(|m| m.down.take()) else { return false };
        if !Self::dragged(down, position) {
            if let Some(pick) = self.mechanism_at(position) {
                self.mechanism_take(&pick, cx);
            }
        }
        true
    }

    pub(super) fn mechanism_up_out(&mut self) {
        if let Some(m) = self.mechanism.as_mut() {
            m.down = None;
        }
    }

    /// False while the view is turned or panned, so navigation keeps its own handling.
    pub(super) fn mechanism_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(m) = self.mechanism.as_ref() else { return false };
        let navigating = self.nav.is_some() || e.pressed_button.is_some_and(|b| b != MouseButton::Left);
        let excluded = m.draft.excluded();
        let live = self.mechanism_at(e.position).filter(|p| !navigating && p.body() != excluded);
        self.light(live, cx);
        !navigating
    }

    pub(super) fn mechanism_left(&mut self, cx: &mut Context<Self>) {
        if self.mechanism.is_some() {
            self.light(None, cx);
        }
    }

    /// The axes picked so far, to light on the model.
    pub(super) fn mechanism_picks(&self) -> Vec<Pick> {
        let axes = self.mechanism.iter().flat_map(|m| m.draft.axes());
        axes.filter_map(|a| super::resolve::resolve(&self.scene, self.picking.lines(), a)).collect()
    }

    /// Ends the run once a build no longer has a body it names, as after a delete.
    pub(super) fn mechanism_built(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.mechanism.as_ref() else { return };
        if m.draft.bodies().any(|id| !self.built.iter().any(|b| b.id == id)) {
            self.mechanism_cancel(cx);
        }
    }
}

#[cfg(test)]
#[path = "mechanism_pick_tests.rs"]
mod tests;
