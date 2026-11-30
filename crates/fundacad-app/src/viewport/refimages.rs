//! The open document's reference images: which one the panel shows, their decoded pictures, the quads the renderer
//! draws, and the edits the panel and the Items rows make, each one undo step.

pub mod gpu;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::sync::Arc;

use gpui::*;
use serde_json::{Map, Value};

use super::Viewport;
use crate::i18n::t;
use crate::refimage::{self, decode::Rgba, Anchor, RefImage};
use gpu::RefQuad;

#[derive(Clone)]
enum Slot {
    Loading,
    Ready(Arc<Rgba>),
    Missing,
}

#[derive(Default)]
pub struct RefImages {
    /// The image the panel shows.
    selected: Option<String>,
    /// Decoded pictures by blob hash.
    pixels: HashMap<String, Slot>,
}

impl RefImages {
    /// Drops the decoded pictures no image names now, and the panel's image once an undo or a delete took it away.
    pub fn forget_gone(&mut self, list: &[RefImage]) {
        self.pixels.retain(|hash, _| list.iter().any(|r| &r.image == hash));
        if self.selected.as_ref().is_some_and(|id| list.iter().all(|r| &r.id != id)) {
            self.selected = None;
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
            self.undo.close();
            cx.notify();
        }
    }

    /// True when the image's picture is not in the blob store, a file saved without it.
    pub fn ref_missing(&self, hash: &str) -> bool {
        matches!(self.ref_images_state.pixels.get(hash), Some(Slot::Missing))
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
            self.ref_images_state.pixels.insert(hash.clone(), Slot::Ready(p));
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
        for r in list {
            if r.hidden || self.ref_images_state.pixels.contains_key(&r.image) {
                continue;
            }
            self.ref_images_state.pixels.insert(r.image.clone(), Slot::Loading);
            let path = refimage::blob_path(&dir, &r.image);
            let hash = r.image.clone();
            cx.spawn(async move |this, cx| {
                let decoded = cx
                    .background_spawn(async move {
                        std::fs::read(&path).ok().and_then(|b| refimage::decode::pixels(&b).ok())
                    })
                    .await;
                let _ = this.update(cx, |v, cx| {
                    let slot = decoded.map_or(Slot::Missing, |p| Slot::Ready(Arc::new(p)));
                    v.ref_images_state.pixels.insert(hash, slot);
                    cx.notify();
                });
            })
            .detach();
        }
    }

    /// The visible images as the renderer draws them.
    pub(super) fn ref_quads(&self) -> Vec<RefQuad> {
        let empty = Map::new();
        let result = self.datums.mesh.as_ref().map_or(&empty, |m| &m.result);
        self.ref_images()
            .into_iter()
            .filter(|r| !r.hidden)
            .map(|r| RefQuad {
                corners: refimage::world_corners(&r, result),
                opacity: r.opacity as f32,
                pixels: match self.ref_images_state.pixels.get(&r.image) {
                    Some(Slot::Ready(p)) => Some(p.clone()),
                    _ => None,
                },
                hash: r.image,
            })
            .collect()
    }
}
