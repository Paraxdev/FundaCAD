//! The viewport's side of FundaCAD 1's Fillet / Chamfer tool: Tab's flip of the treatment, the edge list card's
//! rows, remove and Add edge, and a click on the view toggling an edge in or out of the run.

use glam::{Vec2, Vec3};
use gpui::{point, px, Bounds, Context, Hsla, PathBuilder, Pixels, Window};
use serde_json::Value;

use super::resolve::{line_distance, resolve};
use super::scene::Scene;
use super::Viewport;
use crate::i18n::tr;
use crate::selection::{Pick, PickKind};
use crate::tools::{self, treatment, Target};

const EDGES: Target = Target { field: "edges", kind: PickKind::Edge, many: true };

/// blendPick.ts: a member's line takes a click this close, EDGE_GRAB_PX, unless a model edge is clearly nearer, by
/// MEMBER_PREFERENCE_PX, since the edges right beside a member are mostly the blend's own preview.
const MEMBER_REACH_PX: f32 = 13.0;
const MEMBER_PREFERENCE_PX: f32 = 6.0;
/// A saved edge's point lies on its edge to the selector's rounding, so a line this close is that edge.
const ON_EDGE: f32 = 1e-3;

/// The running blend's edges as the card lists them: its type, and per saved edge whether the build draws its body.
#[derive(Clone, Debug, PartialEq)]
pub struct Members {
    pub kind: String,
    pub resolved: Vec<bool>,
    /// Add edge armed, clicks on the model add or drop edges.
    pub adding: bool,
}

/// FundaCAD 1's ghost lines: each member's edge as a build without the blend drew it, by its saved entry. The
/// preview rounds a member away, so its line is kept from the last scene that still had it.
#[derive(Default)]
pub struct Ghosts(Vec<(Value, Vec<Vec3>)>);

impl Ghosts {
    fn line(&self, entry: &Value) -> Option<&[Vec3]> {
        self.0.iter().find(|(e, _)| e == entry).map(|(_, l)| l.as_slice())
    }

    /// Keeps a line for each of `entries`, the one `scene` has where it still holds the edge, else the one kept.
    fn rescan(&mut self, entries: &[Value], scene: &Scene, lines: &[Vec<Vec<Vec3>>]) {
        let kept = std::mem::take(&mut self.0);
        self.0 = entries
            .iter()
            .filter_map(|e| {
                let line = exact_line(scene, lines, e)
                    .or_else(|| kept.iter().find(|(k, _)| k == e).map(|(_, l)| l.clone()))?;
                Some((e.clone(), line))
            })
            .collect();
    }
}

fn entry_point(e: &Value) -> Option<(&str, Vec3)> {
    let at: Vec<f32> = e.get("point")?.as_array()?.iter().filter_map(Value::as_f64).map(|c| c as f32).collect();
    Some((e.get("body")?.as_str()?, Vec3::from_slice(at.get(..3)?)))
}

fn exact_line(scene: &Scene, lines: &[Vec<Vec<Vec3>>], e: &Value) -> Option<Vec<Vec3>> {
    let (_, at) = entry_point(e)?;
    let Pick::Edge { body, edge, .. } = resolve(scene, lines, e)? else { return None };
    let line = lines.get(scene.body_index(&body)?)?.get(edge as usize)?;
    (line_distance(line, at) < ON_EDGE).then(|| line.clone())
}

/// The screen distance from `cursor` to `line`, infinite with no point of it in front of the camera.
pub(super) fn screen_distance(line: &[Vec3], project: impl Fn(Vec3) -> Option<Vec2>, cursor: Vec2) -> f32 {
    let pts: Vec<Vec2> = line.iter().filter_map(|p| project(*p)).collect();
    if let [only] = pts.as_slice() {
        return only.distance(cursor);
    }
    pts.windows(2)
        .map(|s| {
            let d = s[1] - s[0];
            let t = match d.length_squared() > 0.0 {
                true => ((cursor - s[0]).dot(d) / d.length_squared()).clamp(0.0, 1.0),
                false => 0.0,
            };
            (s[0] + d * t).distance(cursor)
        })
        .fold(f32::INFINITY, f32::min)
}

/// What a click does to a running blend.
#[derive(Debug, PartialEq)]
pub(super) enum Toggle {
    /// Drops the member at this index.
    Drop(usize),
    Add(Value),
    /// A click on a face or empty space keeps the tool and its members.
    Keep,
}

/// The clicked edge, its line on the model and its screen distance from the cursor.
pub(super) struct Clicked<'a> {
    pub pick: &'a Pick,
    pub line: &'a [Vec3],
    pub px: f32,
}

/// The member whose rounding `line` is, an edge the preview made along its unrounded line, where every point of it
/// lies within `reach` of that line. Such an edge is not on the model the blend applies to, its selector would find
/// the member again.
pub(super) fn rounding_of(line: &[Vec3], ghosts: &[Option<&[Vec3]>], reach: f32) -> Option<usize> {
    ghosts.iter().position(|g| {
        g.filter(|g| g.len() >= 2)
            .is_some_and(|g| !line.is_empty() && line.iter().all(|p| line_distance(g, *p) <= reach))
    })
}

/// How far from its edge a blend's rounding reaches, twice its size, as a sharper corner sets the rounding back
/// further than the size.
fn rounding_reach(f: &Value) -> Option<f32> {
    let size = ["radius", "distance", "distance2"].iter().filter_map(|k| f.get(*k)?.as_f64()).fold(0.0, f64::max);
    (size > 0.0).then_some(size as f32 * 2.0)
}

/// edgeFeatureTool.ts onDown with blendPick.ts blendClickTarget: the nearest member line in reach drops, unless a
/// model edge is clearly nearer, then that edge drops when it is a member or the rounding of one, see `rounding_of`,
/// and joins when not. `member_px` is each entry's line distance from the cursor, None for one with no line.
pub(super) fn toggle(
    entries: &[Value],
    member_px: &[Option<f32>],
    edge: Option<Clicked>,
    rounding: Option<usize>,
) -> Toggle {
    let member = member_px
        .iter()
        .enumerate()
        .filter_map(|(i, d)| Some((i, (*d)?)))
        .filter(|(_, d)| *d <= MEMBER_REACH_PX)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((i, d)) = member {
        if edge.as_ref().is_none_or(|e| d <= e.px + MEMBER_PREFERENCE_PX) {
            return Toggle::Drop(i);
        }
    }
    let Some(edge) = edge else { return Toggle::Keep };
    let held = entries.iter().position(|e| {
        entry_point(e)
            .is_some_and(|(body, at)| Some(body) == edge.pick.body() && line_distance(edge.line, at) < ON_EDGE)
    });
    match (held.or(rounding), edge.pick.selector()) {
        (Some(i), _) => Toggle::Drop(i),
        (None, Some(v)) => Toggle::Add(v),
        (None, None) => Toggle::Keep,
    }
}

impl Viewport {
    pub fn blend_members(&self) -> Option<Members> {
        let (tool, doc) = (self.tool.as_ref()?, self.doc()?);
        let kind = tools::feature(doc, &tool.feature)?.get("type")?.as_str()?;
        if !treatment::is_blend(kind) {
            return None;
        }
        let entries = tools::entries(doc, &tool.feature, "edges");
        let resolved = entries.iter().map(|e| resolve(&self.scene, self.picking.lines(), e).is_some()).collect();
        Some(Members { kind: kind.into(), resolved, adding: tool.arm == Some(EDGES) })
    }

    /// Tab: the running blend becomes the other treatment, and the step OK records is named for it.
    pub fn flip_treatment(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        self.tool.as_ref().ok_or("no tool runs")?;
        self.run_edit(flip_run, cx).unwrap_or(Ok(()))
    }

    /// The card's remove button on edge `i`.
    pub fn drop_blend_edge(&mut self, i: usize, cx: &mut Context<Self>) {
        if let Some(Err(why)) = self.run_edit(|r, d| drop_edge(r, d, i), cx) {
            self.say(why, cx);
        }
    }

    /// Add edge, FC1's promptAddMember: a click on an edge already adds it, so this only says so.
    pub fn add_blend_edge(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.blend_members() else { return };
        self.say(tr!("fillet.addPrompt", kind = m.kind), cx);
    }

    /// The running blend's saved edges, None when no fillet or chamfer runs.
    fn blend_entries(&self) -> Option<Vec<Value>> {
        let (tool, doc) = (self.tool.as_ref()?, self.doc()?);
        let kind = tools::feature(doc, &tool.feature)?.get("type")?.as_str()?;
        treatment::is_blend(kind).then(|| tools::entries(doc, &tool.feature, "edges"))
    }

    fn blend_reach(&self) -> Option<f32> {
        rounding_reach(tools::feature(self.doc()?, &self.tool.as_ref()?.feature)?)
    }

    pub(super) fn blend_ghosts_rescan(&mut self) {
        let entries = self.blend_entries().unwrap_or_default();
        let mut ghosts = std::mem::take(&mut self.picking.ghosts);
        ghosts.rescan(&entries, &self.scene, self.picking.lines());
        self.picking.ghosts = ghosts;
    }

    /// A click on the view while a fillet or chamfer runs with no pick armed, see `toggle`. False with no blend, true
    /// when the click goes no further, as a miss neither selects nor commits.
    pub(super) fn blend_click(
        &mut self,
        position: gpui::Point<Pixels>,
        edge: Option<&(usize, usize, Pick)>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(entries) = self.blend_entries() else { return false };
        let cursor = self.local(position);
        let t = {
            let project = self.screen();
            let member_px: Vec<Option<f32>> = entries
                .iter()
                .map(|e| match self.picking.ghosts.line(e) {
                    Some(l) => Some(screen_distance(l, &project, cursor)),
                    // No scene has shown it unrounded, as a saved blend opened for edit, so its point stands in.
                    None => entry_point(e).map(|(_, at)| screen_distance(&[at], &project, cursor)),
                })
                .collect();
            let clicked = edge.and_then(|(bi, ei, pick)| {
                let line = self.picking.lines().get(*bi)?.get(*ei)?;
                Some(Clicked { pick, line, px: screen_distance(line, &project, cursor) })
            });
            let rounding = clicked.as_ref().zip(self.blend_reach()).and_then(|(c, reach)| {
                let ghosts: Vec<_> = entries.iter().map(|e| self.picking.ghosts.line(e)).collect();
                rounding_of(c.line, &ghosts, reach)
            });
            toggle(&entries, &member_px, clicked, rounding)
        };
        if t == Toggle::Keep {
            let kind = self.blend_members().map(|m| m.kind).unwrap_or_default();
            self.say(tr!("tool.fillet.miss", n = entries.len(), kind = kind), cx);
            return true;
        }
        self.drop_held(cx);
        if let Some(Err(why)) = self.run_edit(|r, d| apply(r, d, t), cx) {
            self.say(why, cx);
        }
        true
    }

    /// The members' lines over the model while no pick is armed, as FC1 draws its ghosts through the part. An armed
    /// pick's rolled back build lights them itself.
    pub(super) fn paint_blend_ghosts(&self, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
        if self.arm().is_some() || self.blend_entries().is_none() {
            return;
        }
        let project = self.screen();
        for (_, line) in &self.picking.ghosts.0 {
            let pts: Vec<_> = line
                .iter()
                .filter_map(|p| project(*p))
                .map(|s| point(bounds.origin.x + px(s.x), bounds.origin.y + px(s.y)))
                .collect();
            let Some((first, rest)) = pts.split_first().filter(|(_, r)| !r.is_empty()) else { continue };
            let mut path = PathBuilder::stroke(px(3.0));
            path.move_to(*first);
            for p in rest {
                path.line_to(*p);
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, color);
            }
        }
    }
}

fn apply(r: &mut tools::run::Run, d: &mut tools::Doc, t: Toggle) -> Result<(), String> {
    match t {
        Toggle::Drop(i) => drop_edge(r, d, i),
        Toggle::Add(v) => tools::set_target(d, &r.feature, "edges", v, true, false),
        Toggle::Keep => Ok(()),
    }
}

/// The run's blend as the other treatment. A new one's step is named for it, an existing one's keeps its edit label.
fn flip_run(r: &mut tools::run::Run, d: &mut tools::Doc) -> Result<(), String> {
    let f = tools::feature(d, &r.feature).ok_or("the tool's feature is gone")?;
    let (next, aside) = treatment::flip(f, r.aside.as_ref())?;
    tools::replace(d, &r.feature, next)?;
    r.aside = Some(aside);
    if tools::feature(&r.before, &r.feature).is_none() {
        r.label = tr!("step.label.add", step = crate::timeline::labels::name_of(d, &r.feature));
    }
    Ok(())
}

/// FC1's pick phase ends on the first edge: a blend armed for edges while it had none disarms once a pick gives it
/// one, so its preview and handle come back and further clicks toggle edges.
pub(super) fn first_edge_picked(r: &mut tools::run::Run, d: &mut tools::Doc, had_none: bool) {
    let blend = tools::feature(d, &r.feature).and_then(|f| f.get("type")?.as_str()).is_some_and(treatment::is_blend);
    if had_none && blend && r.arm == Some(EDGES) && !tools::entries(d, &r.feature, "edges").is_empty() {
        r.set_arm(d, None);
    }
}

/// Whether the run's feature holds no edges, for `first_edge_picked`.
pub(super) fn no_edges(r: &tools::run::Run, d: &tools::Doc) -> bool {
    tools::entries(d, &r.feature, "edges").is_empty()
}

/// Drops edge `i`. The last one gone, clicks on the model pick edges again, as FC1's tool with no members says
/// "Click an edge" and takes the next click, since the card that holds Add edge hides with no edges.
fn drop_edge(r: &mut tools::run::Run, d: &mut tools::Doc, i: usize) -> Result<(), String> {
    let Some(entry) = tools::entries(d, &r.feature, "edges").into_iter().nth(i) else { return Ok(()) };
    tools::set_target(d, &r.feature, "edges", entry, true, true)?;
    if tools::entries(d, &r.feature, "edges").is_empty() {
        r.set_arm(d, Some(EDGES));
    }
    Ok(())
}

#[cfg(test)]
#[path = "blend_tool_tests.rs"]
mod tests;
