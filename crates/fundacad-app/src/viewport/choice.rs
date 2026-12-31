//! FundaCAD 1's ambiguous edge menu (viewport/edgeTies.ts, ui/edgeChoice.ts): edges tied under a click, as two
//! touching bodies each keep their own edge on the same pixels, turn the pick into a menu of which one was meant.
//! Select Other offers what it finds under the cursor through the same menu.

#[cfg(test)]
#[path = "edge_choice_tests.rs"]
mod tests;

use std::collections::HashMap;

use gpui::*;

use super::{edges, Viewport};
use crate::items;
use crate::selection::{Mods, Pick};

/// Not a grab radius: the distance below which the cursor cannot express a preference, about a mouse's jitter.
pub const TIE_BAND: f32 = 3.0;
/// The menu opens down and right of the click by this much, so it does not cover the clicked edges.
pub const MENU_OFFSET: f32 = 16.0;

/// The picks a menu offers, held while it is open.
#[derive(Clone, Debug, PartialEq)]
pub struct PickChoice {
    pub at: Point<Pixels>,
    pub rows: Vec<(String, Pick)>,
    pub mods: Mods,
}

impl EventEmitter<PickChoice> for Viewport {}

/// The tied candidates nearest first, the nearest of each label only, or empty when the click is not a question.
pub fn ties<T>(mut cands: Vec<(String, f32, T)>, band: f32) -> Vec<(String, T)> {
    cands.retain(|c| c.1.is_finite());
    cands.sort_by(|a, b| a.1.total_cmp(&b.1));
    let Some(best) = cands.first().map(|c| c.1) else { return Vec::new() };
    let mut out: Vec<(String, T)> = Vec::new();
    for (label, d, c) in cands {
        if d > best + band {
            break;
        }
        if !out.iter().any(|(l, _)| *l == label) {
            out.push((label, c));
        }
    }
    if out.len() > 1 {
        out
    } else {
        Vec::new()
    }
}

/// The feature owning most of a body's faces, ties to the smaller id so the label holds still as the mouse moves.
pub fn dominant_owner(owners: &[Option<String>]) -> Option<&str> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for o in owners.iter().flatten() {
        *counts.entry(o).or_default() += 1;
    }
    counts.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0))).map(|(id, _)| id)
}

/// General to specific, like the browser: "Edge · Box 2 · Extrude 1". A feature named as the body is dropped.
pub fn label(what: String, body: Option<&str>, feature: Option<&str>, body_name: Option<&str>) -> String {
    let feature = feature.filter(|f| Some(*f) != body_name);
    let mut parts = vec![what];
    parts.extend(body.map(str::to_string));
    parts.extend(feature.map(str::to_string));
    parts.join(" · ")
}

/// Numbers labels that read alike, so two edges of one body can still be offered.
pub fn distinguish(labels: &[String]) -> Vec<String> {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    labels
        .iter()
        .map(|l| {
            if labels.iter().filter(|m| *m == l).count() < 2 {
                return l.clone();
            }
            let n = seen.entry(l).or_default();
            *n += 1;
            format!("{l} ({n})")
        })
        .collect()
}

impl Viewport {
    /// The edges tied under `position`, labelled, or None when the click is not ambiguous.
    pub(super) fn edge_ties(&self, position: Point<Pixels>) -> Option<Vec<(String, Pick)>> {
        let local = position - self.win.bounds.origin;
        let cursor = glam::Vec2::new(local.x.as_f32(), local.y.as_f32());
        let project = self.screen();
        let mut near: Vec<(usize, edges::Near)> = Vec::new();
        for (bi, lines) in self.picking.lines().iter().enumerate() {
            let found = edges::within(lines, &project, cursor, super::select::EDGE_REACH);
            near.extend(found.into_iter().filter(|n| self.in_sight(n.point, &project)).map(|n| (bi, n)));
        }
        if near.len() < 2 {
            return None;
        }
        let ranks: Vec<f32> =
            near.iter().map(|(bi, n)| edges::rank(n, &self.scene.bodies[*bi].source.edges.smooth)).collect();
        let picks: Option<Vec<(usize, Pick)>> =
            near.iter().map(|(bi, n)| Some((*bi, self.edge_pick(*bi, n.edge)?))).collect();
        let picks = picks?;
        let cands = self.pick_labels(&picks).into_iter().zip(ranks).zip(picks).map(|((l, d), (_, p))| (l, d, p));
        let rows = ties(cands.collect(), TIE_BAND);
        (rows.len() > 1).then_some(rows)
    }

    /// What the menu calls each of `picks`, given with its scene body.
    pub(super) fn pick_labels(&self, picks: &[(usize, Pick)]) -> Vec<String> {
        let refs: Vec<items::BodyRef> = match self.built.is_empty() {
            true => self.scene.bodies.iter().map(|b| items::BodyRef::of(&b.source)).collect(),
            false => self.built.iter().map(|b| items::BodyRef::of(b)).collect(),
        };
        let doc = self.doc();
        let names = items::body_labels(&refs, |id| doc.and_then(|d| items::user_body_name(d, id)));
        let labels: Vec<String> = picks
            .iter()
            .map(|(bi, pick)| {
                let body = &self.scene.bodies[*bi].source;
                let name = doc.and_then(|d| items::user_body_name(d, &body.id)).unwrap_or_else(|| body.name.clone());
                let (what, owner) = match pick {
                    Pick::Edge { .. } => ("viewport.edgeFallback", dominant_owner(&body.face_owners)),
                    Pick::Face { face, .. } => ("tool.target.face", self.scene.bodies[*bi].owner(*face)),
                    _ => ("geometry.list.body", None),
                };
                let feature = owner.and_then(|id| doc.map(|d| crate::timeline::labels::name_of(d, id)));
                let of = names.get(&body.id).map(String::as_str);
                label(crate::i18n::t(what), of, feature.as_deref(), Some(&name))
            })
            .collect();
        distinguish(&labels)
    }

    /// Asked along the sight line to the edge's own point, not under the cursor: beside a silhouette the ray under
    /// the cursor misses everything, and a back edge drawn on the same pixels would pass.
    fn in_sight(&self, p: glam::Vec3, project: &impl Fn(glam::Vec3) -> Option<glam::Vec2>) -> bool {
        if self.clipped(p) {
            return false;
        }
        project(p).is_some() && self.sees(p)
    }

    /// Opens the menu for a click that hit tied edges, true when it did and the click is spent on it.
    pub(super) fn offer_edge_choice(&mut self, position: Point<Pixels>, mods: Mods, cx: &mut Context<Self>) -> bool {
        let Some(rows) = self.edge_ties(position) else { return false };
        self.offer(position, rows, mods, cx);
        true
    }

    pub(super) fn offer(
        &mut self,
        position: Point<Pixels>,
        rows: Vec<(String, Pick)>,
        mods: Mods,
        cx: &mut Context<Self>,
    ) {
        let at = position + point(px(MENU_OFFSET), px(MENU_OFFSET));
        let choice = PickChoice { at, rows, mods };
        self.picking.choice = Some(choice.clone());
        cx.emit(choice);
    }

    pub fn pick_choice(&self) -> Option<&PickChoice> {
        self.picking.choice.as_ref()
    }

    /// A row of the menu under the pointer or the keys, lit over everything; None clears it.
    pub fn light_choice(&mut self, row: Option<usize>, cx: &mut Context<Self>) {
        let pick = row.and_then(|i| self.picking.choice.as_ref()?.rows.get(i)).map(|(_, p)| p.clone());
        self.picking.lit_through = pick.as_ref().map(|p| self.outline_of(p)).unwrap_or_default();
        cx.notify();
        self.light(pick, cx);
    }

    /// Applies the menu's row `i` as a click on it alone would, `add` with Shift held, and closes the choice. A choice
    /// dropped by a rebuild does nothing, its edges may have been renumbered.
    pub fn choose(&mut self, i: usize, add: bool, cx: &mut Context<Self>) {
        let Some(choice) = self.picking.choice.take() else { return };
        self.picking.lit_through = Vec::new();
        self.light(None, cx);
        let Some((_, pick)) = choice.rows.into_iter().nth(i) else { return };
        if self.waits_for_pick() || self.takes_more() {
            return self.take_step(pick, add, cx);
        }
        if self.inspect_takes_click() {
            let edge = match &pick {
                Pick::Edge { body, edge, .. } => self.scene.body_index(body).map(|b| (b, *edge as usize, pick.clone())),
                _ => None,
            };
            let face = edge.is_none().then_some(pick);
            return self.inspect_click(face, edge, cx);
        }
        let before = self.picking.selection.clone();
        self.len_spot(&pick, choice.at - point(px(MENU_OFFSET), px(MENU_OFFSET)));
        let mods = Mods { shift: choice.mods.shift || add, ..choice.mods };
        let mut held = std::mem::take(&mut self.picking.selection);
        held.click_by(Some(pick), mods, |a, b| self.same_face(a, b));
        self.picking.selection = held;
        if before != self.picking.selection {
            self.picking.revision += 1;
        }
        cx.notify();
    }
}
