//! FundaCAD 1's carry on in the view: a press on an edge, a free profile or a face while an Extrude or Press/Pull
//! waits at its depth, or a tool command then, commits it through the popup and lands on the target after.

use glam::Vec3;
use gpui::{Context, Pixels, Point};
use serde_json::Value;

use super::popup_spot::PopupCommit;
use super::Viewport;
use crate::i18n::{self, tr};
use crate::selection::Pick;
use crate::tools::{self, carry, carry::Next};

/// Where the carry lands once the commit is in. A profile keeps its sketch and point; a face or edge is picked
/// again at the press, since the commit's build renumbers them.
#[derive(Clone, Debug, PartialEq)]
pub enum Land {
    Profile(Pick),
    At(Point<Pixels>, Next),
    Command,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CarryOn {
    pub tool: &'static str,
    pub land: Land,
}

impl Viewport {
    fn carry_type(&self) -> Option<&'static str> {
        let (run, doc) = (self.running()?, self.doc()?);
        let ty = tools::feature(doc, &run.feature)?.get("type").and_then(Value::as_str)?;
        let reopened = tools::feature(&run.before, &run.feature).is_some();
        let picking = run.arm.is_some() || run.missing(doc).is_some();
        let ty = match ty {
            "extrude" => "extrude",
            "press-pull" => "press-pull",
            _ => return None,
        };
        carry::offered(ty, reopened, picking).then_some(ty)
    }

    fn carry_blocked(&self, ty: &str) -> Option<String> {
        carry::blocked(ty, self.extrude_follow_key().is_none())
    }

    /// Whether the next pick carries on now, for the prompt's tail.
    pub fn carries_on(&self) -> bool {
        self.carry_type().is_some_and(|ty| self.carry_blocked(ty).is_none())
    }

    /// A click during the tool that lands on a carry target: stores it and asks the shell to commit, true when taken.
    pub(super) fn carry_click(
        &mut self,
        position: Point<Pixels>,
        face: Option<&Pick>,
        edge: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.carries_on() {
            return false;
        }
        let area = if edge { None } else { self.area_over_model(position) };
        let area = area.filter(|a| !self.holds_own_area(a));
        let own_face = face.map(|f| self.pushes_face(f));
        let Some(next) = carry::press_target(edge, area.is_some(), own_face) else { return false };
        let land = match (next, area) {
            (Next::Profile, Some(a)) => Land::Profile(a),
            (n, _) => Land::At(position, n),
        };
        self.carry_on = Some(CarryOn { tool: carry::tool_of(next), land });
        cx.emit(PopupCommit);
        true
    }

    /// FC1's carryCommand: a tool command during the tool commits it first, or says why it cannot. False leaves the
    /// command to start as usual.
    pub fn carry_command(&mut self, tool: &'static str, cx: &mut Context<Self>) -> bool {
        let Some(ty) = self.carry_type().filter(|_| carry::NEXT_TOOLS.contains(&tool)) else { return false };
        if let Some(why) = self.carry_blocked(ty) {
            self.say(why, cx);
            return true;
        }
        self.carry_on = Some(CarryOn { tool, land: Land::Command });
        cx.emit(PopupCommit);
        true
    }

    pub fn take_carry_on(&mut self) -> Option<CarryOn> {
        self.carry_on.take()
    }

    /// The commit a carry asks for: a depth of 0 makes nothing, so the tool is dropped and says so.
    pub fn finish_for_carry(&mut self, cx: &mut Context<Self>) {
        let distance = self
            .running()
            .and_then(|r| self.doc().and_then(|d| tools::feature(d, &r.feature)))
            .and_then(|f| f.get("distance"))
            .and_then(Value::as_f64);
        if carry::makes_nothing(distance) {
            self.keep_lent();
            self.finish(false, cx);
            self.say(i18n::t("carry.nothingMade"), cx);
        } else {
            self.finish(true, cx);
        }
    }

    /// Selects what the carry lands on in the committed model, false when it is no longer there.
    pub fn carry_land(&mut self, land: &Land, cx: &mut Context<Self>) -> bool {
        let pick = match land {
            Land::Command => return true,
            Land::Profile(p) => Some(p.clone()),
            Land::At(at, next) => {
                let (face, ranked) = self.picks_ranked(*at, super::select::EdgeReach::Tool);
                match next {
                    Next::Edge => ranked.map(|(_, _, p, _)| p),
                    _ => face,
                }
            }
        };
        let Some(pick) = pick else {
            let kind = match land {
                Land::At(_, Next::Face) => "face",
                _ => "edge",
            };
            self.say(tr!("carry.lost", kind = kind), cx);
            return false;
        };
        self.set_selection(vec![pick], cx);
        true
    }

    fn holds_own_area(&self, area: &Pick) -> bool {
        let (Some(run), Some(doc)) = (self.running(), self.doc()) else { return false };
        tools::entries(doc, &run.feature, "regions").iter().any(|e| self.holds_area(&run.feature, e, area))
    }

    /// Whether `face` lies on the plane of the pushed face the Press/Pull arrow stands on, where a press just commits.
    fn pushes_face(&self, face: &Pick) -> bool {
        let (Some(run), Some(doc), Pick::Face { point, .. }) = (self.running(), self.doc(), face) else { return false };
        let Some(f) =
            tools::feature(doc, &run.feature).filter(|f| f.get("type").and_then(Value::as_str) == Some("press-pull"))
        else {
            return false;
        };
        let Some((root, normal)) = self.gizmo.push_frame(&run.feature, f) else { return false };
        (Vec3::from(*point) - root).dot(normal).abs() < PLANE_TOL
    }
}

/// How far off the pushed face's plane a hit may lie and still be on it, in mm.
const PLANE_TOL: f32 = 0.01;
