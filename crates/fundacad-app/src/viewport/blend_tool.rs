//! The viewport's side of FundaCAD 1's Fillet / Chamfer tool: Tab's flip of the treatment, the edge list card's
//! rows, remove and Add edge, and a click on the view toggling an edge in or out of the run.

use glam::{Vec2, Vec3};
use gpui::{point, px, Bounds, Context, Hsla, PathBuilder, Pixels, Window};
use serde_json::Value;

use super::blend_chain::{join_tol, tangent_chain, Chains};
use super::resolve::{line_distance, resolve};
use super::scene::Scene;
use super::{PopupPicked, Viewport};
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

/// The edges one gesture added, a row of the card and what its remove button drops.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MemberRow {
    /// The first of them in the feature's list.
    pub at: usize,
    pub edges: usize,
    /// How many of them the build no longer draws.
    pub lost: usize,
    /// Under the pointer, in the view or on the card.
    pub lit: bool,
}

/// The running blend's edges as the card lists them.
#[derive(Clone, Debug, PartialEq)]
pub struct Members {
    pub kind: String,
    pub rows: Vec<MemberRow>,
    /// Add edge armed, clicks on the model add or drop edges.
    pub adding: bool,
}

/// FundaCAD 1's ghost lines: each member's edge as a build without the blend drew it, by its saved entry. The
/// preview rounds a member away, so its line is kept from the last scene that still had it.
#[derive(Default)]
pub struct Ghosts {
    /// Each member's line, and whether the scene shown has rounded it away.
    lines: Vec<(Value, Vec<Vec3>, bool)>,
    pub chains: Chains,
    /// The members a click would drop, drawn in the hover colour.
    hover: Vec<Value>,
    /// The card's row that lit them, by its first edge.
    row: Option<usize>,
}

impl Ghosts {
    pub(super) fn line(&self, entry: &Value) -> Option<&[Vec3]> {
        self.line_vec(entry).map(Vec::as_slice)
    }

    pub(super) fn line_vec(&self, entry: &Value) -> Option<&Vec<Vec3>> {
        self.lines.iter().find(|(e, ..)| e == entry).map(|(_, l, _)| l)
    }

    /// Each of `entries`' lines where the scene shown has rounded it away, the only members a model edge can be the
    /// rounding of, see `rounding_of`.
    fn rounded(&self, entries: &[Value]) -> Vec<Option<&[Vec3]>> {
        entries
            .iter()
            .map(|e| self.lines.iter().find(|(k, _, gone)| *gone && k == e).map(|(_, l, _)| l.as_slice()))
            .collect()
    }

    /// Keeps a line for each of `entries`, the one `scene` has where it still holds the edge, else the one kept.
    fn rescan(&mut self, entries: &[Value], scene: &Scene, lines: &[super::edges::Lines]) {
        let kept = std::mem::take(&mut self.lines);
        self.lines = entries
            .iter()
            .filter_map(|e| {
                if let Some(line) = exact_line(scene, lines, e) {
                    return Some((e.clone(), line, false));
                }
                let line = kept.iter().find(|(k, ..)| k == e).map(|(_, l, _)| l.clone())?;
                Some((e.clone(), line, true))
            })
            .collect();
    }
}

fn entry_point(e: &Value) -> Option<(&str, Vec3)> {
    let at: Vec<f32> = e.get("point")?.as_array()?.iter().filter_map(Value::as_f64).map(|c| c as f32).collect();
    Some((e.get("body")?.as_str()?, Vec3::from_slice(at.get(..3)?)))
}

pub(super) fn exact_line(scene: &Scene, lines: &[super::edges::Lines], e: &Value) -> Option<Vec<Vec3>> {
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

/// The clicked edge, its line on the model and its rank, its screen distance from the cursor pushed back for a smooth
/// edge as `picks_ranked` orders edges.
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
        let ghosts = &self.picking.ghosts;
        let lost = |i: &&usize| resolve(&self.scene, self.picking.lines(), &entries[**i]).is_none();
        let row = |run: Vec<usize>| MemberRow {
            at: run[0],
            edges: run.len(),
            lost: run.iter().filter(lost).count(),
            lit: run.iter().any(|i| ghosts.hover.contains(&entries[*i])),
        };
        let rows = ghosts.chains.runs(&entries).into_iter().map(row).collect();
        Some(Members { kind: kind.into(), rows, adding: tool.arm == Some(EDGES) })
    }

    /// The pointer came over the card's row of edge `i` or left it, which lights what its remove button drops.
    pub fn blend_row_hover(&mut self, i: usize, over: bool, cx: &mut Context<Self>) {
        let entries = self.blend_entries().unwrap_or_default();
        let ghosts = &mut self.picking.ghosts;
        if over {
            (ghosts.hover, ghosts.row) = (ghosts.chains.mates(&entries, i), Some(i));
        } else if ghosts.row == Some(i) {
            (ghosts.hover, ghosts.row) = (Vec::new(), None);
        } else {
            return;
        }
        cx.notify();
    }

    /// Tab: the running blend becomes the other treatment, and the step OK records is named for it.
    pub fn flip_treatment(&mut self, cx: &mut Context<Self>) -> Result<(), String> {
        self.tool.as_ref().ok_or("no tool runs")?;
        self.run_edit(flip_run, cx).unwrap_or(Ok(()))?;
        self.blend_handle_flipped();
        Ok(())
    }

    /// The card's remove button on edge `i`, which takes its tangent chain along as a click does.
    pub fn drop_blend_edge(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(entries) = self.blend_entries() else { return };
        let chain = self.picking.ghosts.chains.mates(&entries, i);
        self.blend_row_hover(i, false, cx);
        if let Some(Err(why)) = self.run_edit(|r, d| drop_entries(r, d, &chain), cx) {
            self.say(why, cx);
        }
    }

    /// Add edge, FC1's promptAddMember: a click on an edge already adds it, so this only says so.
    pub fn add_blend_edge(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.blend_members() else { return };
        let prompt = if crate::ui::touch_prompt() {
            crate::i18n::t("tool.fillet.tapEdge")
        } else {
            tr!("fillet.addPrompt", kind = m.kind)
        };
        self.hint(prompt, cx);
    }

    /// The running blend's saved edges, None when no fillet or chamfer runs.
    pub(super) fn blend_entries(&self) -> Option<Vec<Value>> {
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

    /// Edge `ei` of scene body `bi` and, unless `single` or zoomed in on it, its tangent chain, as selectors. Edges
    /// that are a member's rounding are left out, their selectors would find the member again.
    fn chain_selectors(&self, bi: usize, ei: usize, single: bool) -> Vec<Value> {
        let Some(lines) = self.picking.lines().get(bi) else { return Vec::new() };
        let picked = match single || self.zoomed_on_edge(bi, ei) {
            true => vec![ei],
            false => {
                let smooth = self.scene.bodies.get(bi).map_or(&[][..], |b| &b.source.edges.smooth[..]);
                tangent_chain(lines, ei, join_tol(self.scene.aabb()), smooth)
            }
        };
        let entries = self.blend_entries().unwrap_or_default();
        let ghosts = self.picking.ghosts.rounded(&entries);
        let reach = self.blend_reach();
        picked
            .into_iter()
            .filter(|&e| e == ei || reach.is_none_or(|r| rounding_of(&lines[e], &ghosts, r).is_none()))
            .filter_map(|e| self.edge_pick(bi, e)?.selector())
            .collect()
    }

    /// FC1's beginDrag with its chainSource: `edges` with each one's tangent chain, unless `single` or zoomed in on
    /// it, for a blend the edge handle starts.
    pub(super) fn with_chains(&self, edges: &[Value], single: bool) -> Vec<Value> {
        let mut out: Vec<Value> = Vec::new();
        for e in edges {
            let found = match resolve(&self.scene, self.picking.lines(), e) {
                Some(Pick::Edge { body, edge, .. }) => self
                    .scene
                    .body_index(&body)
                    .map(|bi| self.chain_selectors(bi, edge as usize, single))
                    .unwrap_or_default(),
                _ => Vec::new(),
            };
            for v in std::iter::once(e.clone()).chain(found) {
                if !out.contains(&v) {
                    out.push(v);
                }
            }
        }
        out
    }

    /// The cursor left the view, the members it lit go back to their own colour.
    pub(super) fn blend_left(&mut self, cx: &mut Context<Self>) {
        // The view hears of the leave after the row that lit them, so the row's own leave puts them out.
        if !self.picking.ghosts.hover.is_empty() && self.picking.ghosts.row.is_none() {
            self.picking.ghosts.hover.clear();
            cx.notify();
        }
    }

    /// FC1's beginDrag: a new blend started on selected edges takes each one's tangent chain along, the edge and its
    /// mates one chain. A saved blend opened for edit keeps the edges it has.
    pub(super) fn blend_seed_chains(&mut self, cx: &mut Context<Self>) {
        let Some(entries) = self.blend_entries() else { return };
        let Some(tool) = self.tool.as_ref() else { return };
        if tools::feature(&tool.before, &tool.feature).is_some() {
            return;
        }
        let mut chains: Vec<Vec<Value>> = Vec::new();
        for e in &entries {
            if chains.iter().any(|c| c.contains(e)) {
                continue;
            }
            let Some(Pick::Edge { body, edge, .. }) = resolve(&self.scene, self.picking.lines(), e) else { continue };
            let Some(bi) = self.scene.body_index(&body) else { continue };
            let found = self.chain_selectors(bi, edge as usize, false);
            if let Some(chain) = seed_chain(e, found, &chains) {
                chains.push(chain);
            }
        }
        let added: Vec<Value> = chains.iter().flatten().filter(|v| !entries.contains(v)).cloned().collect();
        if chains.is_empty() {
            return;
        }
        if let Some(Ok(())) = self.run_edit(|r, d| Change::Add(added).apply(r, d), cx) {
            for c in &chains {
                self.picking.ghosts.chains.join(c);
            }
        }
    }

    /// What an armed edge pick into the running blend takes along beside the picked edge: on adding, its tangent
    /// chain unless `single`, on dropping the held entry's chain mates. None while no blend runs.
    pub(super) fn blend_pick_chain(&self, pick: &Pick, had: Option<&Value>, single: bool) -> Option<Change> {
        let entries = self.blend_entries()?;
        if self.tool.as_ref()?.arm != Some(EDGES) {
            return None;
        }
        if let Some(had) = had {
            let i = entries.iter().position(|e| e == had)?;
            return Some(Change::Drop(self.picking.ghosts.chains.mates(&entries, i)));
        }
        let Pick::Edge { body, edge, .. } = pick else { return None };
        let bi = self.scene.body_index(body)?;
        let fresh = self.chain_selectors(bi, *edge as usize, single).into_iter().filter(|v| !entries.contains(v));
        Some(Change::Add(fresh.collect()))
    }

    /// See `toggle`, with the entries it ran on. None while no blend runs or a pick is armed.
    fn blend_toggle(&self, position: gpui::Point<Pixels>, edge: Option<&EdgeHit>) -> Option<(Vec<Value>, Toggle)> {
        if self.arm().is_some() {
            return None;
        }
        let entries = self.blend_entries()?;
        let cursor = self.local(position);
        let project = self.screen();
        let member_px: Vec<Option<f32>> = entries
            .iter()
            .map(|e| match self.picking.ghosts.line(e) {
                Some(l) => Some(screen_distance(l, &project, cursor)),
                // No scene has shown it unrounded, as a saved blend opened for edit, so its point stands in.
                None => entry_point(e).map(|(_, at)| screen_distance(&[at], &project, cursor)),
            })
            .collect();
        let clicked = edge.and_then(|(bi, ei, pick, rank)| {
            let line = self.picking.lines().get(*bi)?.get(*ei)?;
            Some(Clicked { pick, line, px: *rank })
        });
        let rounding = clicked
            .as_ref()
            .zip(self.blend_reach())
            .and_then(|(c, reach)| rounding_of(c.line, &self.picking.ghosts.rounded(&entries), reach));
        let t = toggle(&entries, &member_px, clicked, rounding);
        Some((entries, t))
    }

    /// A click on the view while a fillet or chamfer runs with no pick armed, see `toggle`. A member drops with its
    /// tangent chain, an edge joins with its own unless `single`. A miss on the part changes nothing, one beside it
    /// confirms. False with no blend, true when the click goes no further.
    pub(super) fn blend_click(
        &mut self,
        position: gpui::Point<Pixels>,
        edge: Option<&EdgeHit>,
        on_model: bool,
        single: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((entries, t)) = self.blend_toggle(position, edge) else { return false };
        if t == Toggle::Keep && !on_model && self.popup_click(false, cx) {
            return true;
        }
        self.blend_change(&entries, t, edge.map(|(bi, ei, ..)| (*bi, *ei)), single, cx);
        true
    }

    /// A lit row taken by key: a member or an edge of its rounding drops, any other edge joins without its chain, as
    /// the first one taken by key does.
    pub(super) fn blend_take(&mut self, pick: &Pick, cx: &mut Context<Self>) {
        let Some(entries) = self.blend_entries() else { return };
        let at = match pick {
            Pick::Edge { body, edge, .. } => self.scene.body_index(body).map(|bi| (bi, *edge as usize)),
            _ => None,
        };
        let line = at.and_then(|(bi, ei)| self.picking.lines().get(bi)?.get(ei));
        let clicked = line.map(|line| Clicked { pick, line, px: 0.0 });
        let rounding = line
            .zip(self.blend_reach())
            .and_then(|(line, reach)| rounding_of(line, &self.picking.ghosts.rounded(&entries), reach));
        let t = toggle(&entries, &[], clicked, rounding);
        self.blend_change(&entries, t, at, true, cx);
    }

    fn blend_change(
        &mut self,
        entries: &[Value],
        t: Toggle,
        edge: Option<(usize, usize)>,
        single: bool,
        cx: &mut Context<Self>,
    ) {
        cx.emit(PopupPicked);
        let change = match t {
            Toggle::Keep => {
                let kind = self.blend_members().map(|m| m.kind).unwrap_or_default();
                return self.hint(tr!("tool.fillet.miss", n = entries.len(), kind = kind), cx);
            }
            Toggle::Drop(i) => Change::Drop(self.picking.ghosts.chains.mates(entries, i)),
            Toggle::Add(v) => {
                let chain = edge.map(|(bi, ei)| self.chain_selectors(bi, ei, single)).unwrap_or_default();
                Change::Add(joined(v, chain, entries))
            }
        };
        self.drop_held(cx);
        match self.run_edit(|r, d| change.apply(r, d), cx) {
            Some(Err(why)) => self.say(why, cx),
            Some(Ok(())) => self.picking.ghosts.note(&change),
            None => {}
        }
    }

    /// FC1's hoverGhost: the members a click would drop take the hover colour, and then the model edge under them is
    /// not lit. True while members are lit so.
    pub(super) fn blend_hover(
        &mut self,
        position: gpui::Point<Pixels>,
        edge: Option<&EdgeHit>,
        cx: &mut Context<Self>,
    ) -> bool {
        let hover = match self.blend_toggle(position, edge) {
            Some((entries, Toggle::Drop(i))) => self.picking.ghosts.chains.mates(&entries, i),
            _ => Vec::new(),
        };
        let lit = !hover.is_empty();
        if hover != self.picking.ghosts.hover {
            self.picking.ghosts.hover = hover;
            self.picking.ghosts.row = None;
            cx.notify();
        }
        lit
    }

    /// The members' lines over the model while no pick is armed, as FC1 draws its ghosts through the part. An armed
    /// pick's rolled back build lights them itself, all but the hovered ones.
    pub(super) fn paint_blend_ghosts(&self, bounds: Bounds<Pixels>, color: Hsla, hover: Hsla, window: &mut Window) {
        if self.blend_entries().is_none() {
            return;
        }
        let armed = self.arm().is_some();
        let project = self.screen();
        let ghosts = &self.picking.ghosts;
        for (_, at) in ghosts.hover.iter().filter(|e| ghosts.line(e).is_none()).filter_map(entry_point) {
            if let Some(s) = project(at) {
                let at = Vec2::new(bounds.origin.x.as_f32() + s.x, bounds.origin.y.as_f32() + s.y);
                super::point_pick::dot(window, at, 4.5, hover);
            }
        }
        for (entry, line, _) in &ghosts.lines {
            let lit = ghosts.hover.contains(entry);
            if armed && !lit {
                continue;
            }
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
                window.paint_path(path, if lit { hover } else { color });
            }
        }
    }
}

/// The scene body and edge a pick took, the pick, and its rank, see `Clicked`.
pub(super) type EdgeHit = (usize, usize, Pick, f32);

/// Seed `e` with the selected edges and new edges of its tangent chain `found` no earlier seed's chain took, None when
/// it runs on into nothing new.
fn seed_chain(e: &Value, found: Vec<Value>, earlier: &[Vec<Value>]) -> Option<Vec<Value>> {
    let mut chain = vec![e.clone()];
    for v in found {
        if !chain.contains(&v) && !earlier.iter().any(|c| c.contains(&v)) {
            chain.push(v);
        }
    }
    (chain.len() > 1).then_some(chain)
}

/// `first` and then the members of its `chain` the blend does not hold yet.
fn joined(first: Value, chain: Vec<Value>, entries: &[Value]) -> Vec<Value> {
    let mut add = vec![first];
    for c in chain {
        if !add.contains(&c) && !entries.contains(&c) {
            add.push(c);
        }
    }
    add
}

/// What a toggle or an armed pick does to the members once their tangent chains are taken along.
#[derive(Debug, PartialEq)]
pub(super) enum Change {
    Drop(Vec<Value>),
    Add(Vec<Value>),
}

impl Change {
    pub(super) fn apply(&self, r: &mut tools::run::Run, d: &mut tools::Doc) -> Result<(), String> {
        match self {
            Change::Drop(gone) => drop_entries(r, d, gone),
            Change::Add(new) => {
                new.iter().try_for_each(|v| tools::set_target(d, &r.feature, "edges", v.clone(), true, false))
            }
        }
    }
}

impl Ghosts {
    /// A gesture's added members become one chain.
    pub(super) fn note(&mut self, change: &Change) {
        if let Change::Add(new) = change {
            self.chains.join(new);
        }
    }
}

/// The run's blend as the other treatment. A new one's step is named for it, an existing one's keeps its edit label.
pub(super) fn flip_run(r: &mut tools::run::Run, d: &mut tools::Doc) -> Result<(), String> {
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

/// Drops the entries `gone`. The last one gone, clicks on the model pick edges again, as FC1's tool with no members
/// says "Click an edge" and takes the next click, since the card that holds Add edge hides with no edges.
fn drop_entries(r: &mut tools::run::Run, d: &mut tools::Doc, gone: &[Value]) -> Result<(), String> {
    if gone.is_empty() {
        return Ok(());
    }
    for entry in gone {
        tools::set_target(d, &r.feature, "edges", entry.clone(), true, true)?;
    }
    if tools::entries(d, &r.feature, "edges").is_empty() {
        r.set_arm(d, Some(EDGES));
    }
    Ok(())
}

#[cfg(test)]
#[path = "blend_tool_tests.rs"]
mod tests;
