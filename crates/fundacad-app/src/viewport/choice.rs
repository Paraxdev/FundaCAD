//! FundaCAD 1's ambiguous edge menu (viewport/edgeTies.ts, ui/edgeChoice.ts): edges tied under a click, as two
//! touching bodies each keep their own edge on the same pixels, turn the pick into a menu of which one was meant.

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

/// The edges a click could not tell apart, held while their menu is open.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeChoice {
    pub at: Point<Pixels>,
    pub rows: Vec<(String, Pick)>,
    pub mods: Mods,
}

impl EventEmitter<EdgeChoice> for Viewport {}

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
pub fn label(body: Option<&str>, feature: Option<&str>, body_name: Option<&str>) -> String {
    let feature = feature.filter(|f| Some(*f) != body_name);
    let mut parts = vec![crate::i18n::t("viewport.edgeFallback")];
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
        let local = position - self.bounds.origin;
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
        let refs: Vec<items::BodyRef> = match self.built.is_empty() {
            true => self.scene.bodies.iter().map(|b| items::BodyRef::of(&b.source)).collect(),
            false => self.built.iter().map(|b| items::BodyRef::of(b)).collect(),
        };
        let doc = self.doc();
        let names = items::body_labels(&refs, |id| doc.and_then(|d| items::user_body_name(d, id)));
        let labels: Vec<String> = near
            .iter()
            .map(|(bi, _)| {
                let body = &self.scene.bodies[*bi].source;
                let name = doc.and_then(|d| items::user_body_name(d, &body.id)).unwrap_or_else(|| body.name.clone());
                let feature = dominant_owner(&body.face_owners)
                    .and_then(|id| doc.map(|d| crate::timeline::labels::name_of(d, id)));
                label(names.get(&body.id).map(String::as_str), feature.as_deref(), Some(&name))
            })
            .collect();
        let cands = distinguish(&labels)
            .into_iter()
            .zip(near)
            .map(|(l, (bi, n))| (l, edges::rank(&n, &self.scene.bodies[bi].source.edges.smooth), (bi, n.edge)))
            .collect();
        let rows: Vec<(String, Pick)> =
            ties(cands, TIE_BAND).into_iter().filter_map(|(l, (bi, ei))| Some((l, self.edge_pick(bi, ei)?))).collect();
        (rows.len() > 1).then_some(rows)
    }

    /// Asked along the sight line to the edge's own point, not under the cursor: beside a silhouette the ray under
    /// the cursor misses everything, and a back edge drawn on the same pixels would pass.
    fn in_sight(&self, p: glam::Vec3, project: &impl Fn(glam::Vec3) -> Option<glam::Vec2>) -> bool {
        if self.clipped(p) {
            return false;
        }
        let Some(s) = project(p) else { return false };
        let (origin, dir) = self.ray_at(self.bounds.origin + point(px(s.x), px(s.y)));
        let edge = (p - origin).dot(dir);
        self.pick_ray(origin, dir).is_none_or(|h| edge <= (h.point - origin).dot(dir) + self.radius * 0.02)
    }

    /// Opens the menu for a click that hit tied edges, true when it did and the click is spent on it.
    pub(super) fn offer_edge_choice(&mut self, position: Point<Pixels>, mods: Mods, cx: &mut Context<Self>) -> bool {
        let Some(rows) = self.edge_ties(position) else { return false };
        let at = position + point(px(MENU_OFFSET), px(MENU_OFFSET));
        let choice = EdgeChoice { at, rows, mods };
        self.picking.choice = Some(choice.clone());
        cx.emit(choice);
        true
    }

    pub fn edge_choice(&self) -> Option<&EdgeChoice> {
        self.picking.choice.as_ref()
    }

    /// A row of the edge menu under the pointer or the keys, lit over everything; None clears it.
    pub fn light_edge_choice(&mut self, row: Option<usize>, cx: &mut Context<Self>) {
        let pick = row.and_then(|i| self.picking.choice.as_ref()?.rows.get(i)).map(|(_, p)| p.clone());
        self.light(pick, cx);
    }

    /// Applies the edge menu's row `i` as the click would have, and closes the choice. A choice dropped by a rebuild
    /// does nothing, its edges may have been renumbered.
    pub fn choose_edge(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(choice) = self.picking.choice.take() else { return };
        self.light(None, cx);
        let Some((_, pick)) = choice.rows.into_iter().nth(i) else { return };
        let before = self.picking.selection.clone();
        self.picking.selection.click(Some(pick), choice.mods);
        if before != self.picking.selection {
            self.picking.revision += 1;
        }
        cx.notify();
    }
}
