//! The open document's reference images: which one the panel shows, their decoded pictures, the quads the renderer
//! draws, and the edits the panel and the Items rows make, each one undo step.

pub mod gpu;
#[cfg(test)]
#[path = "refimages_tests.rs"]
mod tests;

use std::collections::HashMap;
use std::sync::Arc;

use glam::DVec2;
use gpui::*;
use serde_json::{json, Map, Value};

use super::display::OverlayKind;
use super::Viewport;
use crate::i18n::t;
use crate::refimage::{self, decode::Rgba, Anchor, Picture, RefImage};
use crate::sketch::Plane;
use gpu::RefQuad;

#[derive(Clone)]
enum Slot {
    Loading,
    Ready(Arc<Rgba>),
    Missing,
}

/// Where a calibration is: the points clicked so far on the image's plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Calibrating {
    First,
    Second(DVec2),
    Distance(DVec2, DVec2),
}

/// A Shift drag of the selected image along its plane.
struct Drag {
    id: String,
    plane: Plane,
    from: DVec2,
    start: [f64; 2],
}

#[derive(Default)]
pub struct RefImages {
    /// The image the panel shows.
    selected: Option<String>,
    pixels: HashMap<Picture, Slot>,
    calibrating: Option<(String, Calibrating)>,
    drag: Option<Drag>,
}

impl RefImages {
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Drops the decoded pictures no image names now, and the panel's image once an undo or a delete took it away.
    pub fn forget_gone(&mut self, list: &[RefImage]) {
        self.pixels.retain(|key, _| list.iter().any(|r| &refimage::picture(r) == key));
        let gone = |id: &String| list.iter().all(|r| &r.id != id);
        if self.selected.as_ref().is_some_and(gone) {
            self.selected = None;
        }
        if self.calibrating.as_ref().is_some_and(|(id, _)| gone(id)) {
            self.calibrating = None;
        }
        if self.drag.as_ref().is_some_and(|d| gone(&d.id)) {
            self.drag = None;
        }
    }
}

impl Viewport {
    pub fn ref_images(&self) -> Vec<RefImage> {
        self.doc().map(refimage::list).unwrap_or_default()
    }

    /// The image the panel shows, while it is in the document.
    pub fn ref_selected(&self) -> Option<RefImage> {
        let id = self.ref_images_state.selected.as_deref()?;
        self.ref_images().into_iter().find(|r| r.id == id)
    }

    pub fn select_ref_image(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        if self.ref_images_state.selected != id {
            self.ref_images_state.selected = id;
            self.ref_images_state.calibrating = None;
            self.undo.close();
            cx.notify();
        }
    }

    /// True when the image's picture is not in the blob store, a file saved without it.
    pub fn ref_missing(&self, r: &RefImage) -> bool {
        matches!(self.ref_images_state.pixels.get(&refimage::picture(r)), Some(Slot::Missing))
    }

    /// Where an inserted image goes: the selected plane or flat face, else XY.
    pub fn ref_anchor(&self) -> Anchor {
        let empty = Map::new();
        let result = self.datums.mesh.as_ref().map_or(&empty, |m| &m.result);
        let datum = |id: &str| {
            super::datums::geom::marks(self.doc()?, result).into_iter().find_map(|m| match m {
                super::datums::geom::Mark::Plane { id: m, plane } if m == id => Some(plane),
                _ => None,
            })
        };
        let flat = |p: &crate::selection::Pick| match p {
            crate::selection::Pick::Face { body, face, normal, .. } => self
                .scene
                .bodies
                .iter()
                .find(|b| b.source.id == *body)
                .is_none_or(|b| super::drag::flat(b, *face, glam::Vec3::from(*normal))),
            _ => false,
        };
        refimage::anchor_of(&self.picking.selection.picks, datum, flat)
    }

    /// Adds an image whose bytes are in the blob store already, selected, as one undo step.
    pub fn add_ref_image(
        &mut self,
        name: String,
        hash: String,
        mime: &'static str,
        px: [u32; 2],
        anchor: Anchor,
        pixels: Option<Arc<Rgba>>,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let id = self.doc().map(refimage::fresh_id).ok_or_else(|| t("files.openDocumentFirst"))?;
        if let Some(p) = pixels {
            self.ref_images_state.pixels.insert((hash.clone(), true, px), Slot::Ready(p));
        }
        let entry = refimage::entry(&id, &name, &hash, mime, px, &anchor);
        self.edit_step(
            None,
            Some(t("refImage.undo.insert")),
            move |d| {
                refimage::insert(d, entry.clone());
                Ok(())
            },
            cx,
        )?;
        self.select_ref_image(Some(id.clone()), cx);
        Ok(id)
    }

    /// Sets fields of the image `id`. Changes under the same `key` fold into one undo step until `end_ref_gesture`.
    pub fn set_ref_image(
        &mut self,
        id: &str,
        change: Map<String, Value>,
        key: Option<String>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let id = id.to_string();
        let key = key.map(|k| format!("refImage:{id}:{k}"));
        self.edit_step(key, Some(t("refImage.undo.change")), move |d| refimage::patch(d, &id, &change), cx)?;
        Ok(())
    }

    pub fn end_ref_gesture(&mut self) {
        self.undo.close();
    }

    pub fn remove_ref_image(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let owned = id.to_string();
        self.edit_step(None, Some(t("refImage.undo.delete")), move |d| refimage::remove(d, &owned), cx)?;
        if self.ref_images_state.selected.as_deref() == Some(id) {
            self.ref_images_state.selected = None;
        }
        Ok(())
    }

    /// Starts decoding each shown picture not decoded yet, off the UI thread.
    pub(super) fn ref_load(&mut self, cx: &mut Context<Self>) {
        let list = self.ref_images();
        self.ref_images_state.forget_gone(&list);
        let Some(dir) = self.blob_dir().map(|d| d.to_path_buf()) else { return };
        let opened = self.win.opened;
        for r in list {
            let key = refimage::picture(&r);
            if r.hidden || self.ref_images_state.pixels.contains_key(&key) {
                continue;
            }
            self.ref_images_state.pixels.insert(key.clone(), Slot::Loading);
            let path = refimage::blob_path(&dir, &r.image);
            let (upright, px) = (key.1, key.2);
            cx.spawn(async move |this, cx| {
                let decoded = cx
                    .background_spawn(async move {
                        std::fs::read(&path).ok().and_then(|b| refimage::decode::photo(&b, upright, px).ok())
                    })
                    .await;
                Self::while_open(&this, opened, cx, |v, cx| {
                    let slot = decoded.map_or(Slot::Missing, |p| Slot::Ready(Arc::new(p)));
                    v.ref_images_state.pixels.insert(key, slot);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// The visible images as the renderer draws them.
    pub(super) fn ref_quads(&self, accent: u32) -> Vec<RefQuad> {
        if !self.win.display.shows(OverlayKind::References) {
            return Vec::new();
        }
        let empty = Map::new();
        let result = self.datums.mesh.as_ref().map_or(&empty, |m| &m.result);
        let lit = self.ref_images_state.selected.as_deref().filter(|_| self.win.display.shows(OverlayKind::Highlight));
        self.ref_images()
            .into_iter()
            .filter(|r| !r.hidden)
            .map(|r| RefQuad {
                corners: refimage::world_corners(&r, result),
                opacity: r.opacity as f32,
                highlight: (lit == Some(r.id.as_str())).then(|| super::look::linear(accent, 1.0)),
                pixels: match self.ref_images_state.pixels.get(&refimage::picture(&r)) {
                    Some(Slot::Ready(p)) => Some(p.clone()),
                    _ => None,
                },
                picture: refimage::picture(&r),
            })
            .collect()
    }

    /// The plane the image sits on now.
    fn ref_plane(&self, r: &RefImage) -> Plane {
        let empty = Map::new();
        let result = self.datums.mesh.as_ref().map_or(&empty, |m| &m.result);
        refimage::plane_of(r, result)
    }

    /// The cursor's point on the image's plane, when it lands on the image itself.
    fn ref_point(&self, r: &RefImage, position: Point<Pixels>) -> Option<DVec2> {
        let (o, d) = self.ray_at(position);
        refimage::ray_on_plane(&self.ref_plane(r), o, d).filter(|p| refimage::on_image(r, *p))
    }

    /// The image being calibrated and where the calibration is.
    pub fn ref_calibrating(&self) -> Option<(String, Calibrating)> {
        self.ref_images_state.calibrating.clone()
    }

    pub fn start_calibrate(&mut self, id: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let r = self.ref_images().into_iter().find(|r| r.id == id).ok_or_else(|| format!("no reference image {id}"))?;
        if r.locked {
            return Err(t("refImage.calibrate.locked"));
        }
        if self.tool.is_some() || self.sketch.is_some() {
            return Err(t("document.version.finishFirst"));
        }
        self.select_ref_image(Some(id.to_string()), cx);
        self.ref_images_state.calibrating = Some((id.to_string(), Calibrating::First));
        self.said = None;
        cx.notify();
        Ok(())
    }

    pub fn cancel_calibrate(&mut self, cx: &mut Context<Self>) {
        if self.ref_images_state.calibrating.take().is_some() {
            self.said = None;
            cx.notify();
        }
    }

    /// Applies the typed distance, in the unit shown unless the text names its own, as one undo step.
    pub fn finish_calibrate(&mut self, text: &str, cx: &mut Context<Self>) -> Result<(), String> {
        let Some((id, Calibrating::Distance(a, b))) = self.ref_images_state.calibrating.clone() else {
            return Ok(());
        };
        let r = self.ref_images().into_iter().find(|r| r.id == id).ok_or_else(|| format!("no reference image {id}"))?;
        let distance = crate::prefs::units::parse_length(text, crate::prefs::units::current());
        let (at, width) =
            distance.and_then(|d| refimage::calibrate(&r, a, b, d)).ok_or_else(|| t("refImage.calibrate.bad"))?;
        let mut change = Map::new();
        change.insert("at".into(), json!(at));
        change.insert("width".into(), json!(width));
        self.edit_step(None, Some(t("refImage.undo.calibrate")), move |d| refimage::patch(d, &id, &change), cx)?;
        self.ref_images_state.calibrating = None;
        Ok(())
    }

    /// A left press for a calibration's point, true when it took the press.
    pub(super) fn ref_calibrate_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if let Some((id, step)) = self.ref_images_state.calibrating.clone() {
            if matches!(step, Calibrating::Distance(..)) {
                return false;
            }
            let Some(r) = self.ref_images().into_iter().find(|r| r.id == id) else {
                self.ref_images_state.calibrating = None;
                return false;
            };
            match (self.ref_point(&r, position), step) {
                (None, _) => self.said = Some(t("refImage.calibrate.offImage")),
                (Some(a), Calibrating::First) => {
                    self.said = None;
                    self.ref_images_state.calibrating = Some((id, Calibrating::Second(a)));
                }
                (Some(b), Calibrating::Second(a)) => {
                    self.said = None;
                    self.ref_images_state.calibrating = Some((id, Calibrating::Distance(a, b)));
                }
                (Some(_), Calibrating::Distance(..)) => {}
            }
            cx.notify();
            return true;
        }
        false
    }

    /// A Shift press on the selected image starts a drag, true when it took the press. Asked after the sketch and the
    /// gizmo, and never while a tool runs, as FundaCAD 1's toolBusy.
    pub(super) fn ref_drag_press(&mut self, position: Point<Pixels>, shift: bool) -> bool {
        let busy = self.tool.is_some() || self.sketch.is_some() || self.sketch_ui.picking || self.section_aiming();
        if !shift || busy || !self.win.display.shows(OverlayKind::References) {
            return false;
        }
        let Some(r) = self.ref_selected().filter(|r| !r.locked && !r.hidden) else { return false };
        let Some(from) = self.ref_point(&r, position) else { return false };
        self.ref_images_state.drag = Some(Drag { plane: self.ref_plane(&r), id: r.id, from, start: r.at });
        self.undo.close();
        true
    }

    fn ref_move_to(&mut self, id: String, at: [f64; 2], cx: &mut Context<Self>) {
        let mut change = Map::new();
        change.insert("at".into(), json!(at));
        let key = move_key(&id);
        let moved =
            self.edit_step(Some(key), Some(t("refImage.undo.move")), move |doc| refimage::patch(doc, &id, &change), cx);
        if let Err(why) = moved {
            log::info!("the reference image did not move: {why}");
        }
    }

    /// Follows a Shift drag, true while one runs.
    pub(super) fn ref_drag_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(d) = &self.ref_images_state.drag else { return false };
        if e.pressed_button != Some(MouseButton::Left) {
            self.ref_release();
            return true;
        }
        let (o, dir) = self.ray_at(e.position);
        let Some(to) = refimage::ray_on_plane(&d.plane, o, dir) else { return true };
        let (id, at) = (d.id.clone(), refimage::dragged(d.start, d.from, to));
        self.ref_move_to(id, at, cx);
        true
    }

    /// Ends a Shift drag as one undo step, true when one ran.
    pub(super) fn ref_release(&mut self) -> bool {
        if self.ref_images_state.drag.take().is_none() {
            return false;
        }
        self.undo.close();
        true
    }

    /// Esc during a drag puts the image back, during a calibration ends it. True when it took the press.
    pub(super) fn ref_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if let Some(d) = self.ref_images_state.drag.take() {
            if let Some(before) = self.undo.take_open(&move_key(&d.id)) {
                self.ref_restore(before, cx);
            }
            self.undo.close();
            return true;
        }
        if self.ref_images_state.calibrating.is_some() {
            self.cancel_calibrate(cx);
            return true;
        }
        false
    }

    /// Puts back the document a cancelled drag started from, leaving no undo step.
    fn ref_restore(&mut self, before: fundacad_client::Doc, cx: &mut Context<Self>) {
        let Some(session) = self.session.as_mut() else { return };
        if let Err(why) = session.edit(move |d| {
            crate::home::versions::put_back(d, &before);
            Ok(())
        }) {
            log::info!("the reference image did not go back: {why}");
        }
        self.win.changes += 1;
        self.show_built();
        cx.notify();
    }

    /// The calibration's prompt for the status line.
    pub(super) fn ref_status(&self) -> Option<String> {
        let (_, step) = self.ref_images_state.calibrating.as_ref()?;
        Some(t(match step {
            Calibrating::First => "refImage.calibrate.first",
            Calibrating::Second(_) => "refImage.calibrate.second",
            Calibrating::Distance(..) => "refImage.calibrate.type",
        }))
    }
}

fn move_key(id: &str) -> String {
    format!("refImage:{id}:move")
}
