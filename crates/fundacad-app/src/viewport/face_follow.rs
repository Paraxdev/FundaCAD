//! FundaCAD 1's FaceRefOverlay: face materials follow their faces through rebuilds that renumber them. The document
//! holds the saved form, each dressed face at its number in the build on screen with its print, and every build is
//! matched against the one before through the track.

#[cfg(test)]
#[path = "face_follow_tests.rs"]
mod tests;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use fundacad_core::face_prints::{follow_held, FaceTrack, Followed, Held};
use serde_json::{Map, Value};

use super::material::{Doc, FACE_KEY, PRINTS_KEY};
use super::scene::Body;

#[derive(Default)]
pub struct FaceFollow {
    track: Option<FaceTrack>,
    /// The face keys as the last follow left them, so an edit since shows.
    saved: Option<(Option<Value>, Option<Value>)>,
    /// The document the track belongs to, by `Viewport::opened`.
    opened: u64,
    /// Counts the builds put on screen, for the drawn faces' cache.
    pub(super) builds: u64,
    drawn: RefCell<Option<(Stamp, Worn)>>,
    /// Lost faces whose key a found face took, kept until the document is saved.
    held: Held,
    /// The lost faces of the last follow, so a rebuild can tell the ones it lost.
    lost: Vec<(String, Value)>,
}

type Stamp = (Option<Value>, Option<Value>, u64, u64);
pub type Worn = HashMap<String, Vec<(u32, String)>>;

trait Owned {
    fn worn_owned(&self) -> Worn;
}

impl Owned for Followed {
    fn worn_owned(&self) -> Worn {
        let own = |faces: Vec<(u32, &str)>| faces.into_iter().map(|(f, m)| (f, m.to_owned())).collect();
        self.worn().into_iter().map(|(b, faces)| (b.to_owned(), own(faces))).collect()
    }
}

fn keys(doc: &Doc) -> (Option<Value>, Option<Value>) {
    (doc.get(FACE_KEY).cloned(), doc.get(PRINTS_KEY).cloned())
}

fn object(v: Option<&Value>) -> Map<String, Value> {
    v.and_then(Value::as_object).cloned().unwrap_or_default()
}

/// The document's face keys followed onto `built`, None when it has none.
pub fn followed(doc: &Doc, built: &[Arc<Body>], track: Option<&FaceTrack>) -> Option<Followed> {
    followed_held(doc, &Held::default(), built, track)
}

pub fn followed_held(doc: &Doc, held: &Held, built: &[Arc<Body>], track: Option<&FaceTrack>) -> Option<Followed> {
    let materials = doc.get(FACE_KEY).and_then(Value::as_object)?;
    Some(follow_held(materials, &object(doc.get(PRINTS_KEY)), held, built, track))
}

/// `doc` with `f`'s saved form in place of its face keys.
pub fn write(doc: &mut Doc, f: &Followed) {
    for (key, map) in [(FACE_KEY, &f.materials), (PRINTS_KEY, &f.prints)] {
        if map.is_empty() {
            doc.remove(key);
        } else {
            doc.insert(key.into(), Value::Object(map.clone()));
        }
    }
}

impl FaceFollow {
    /// Each body's found faces and their material ids, for the build on screen.
    pub fn worn(&self, doc: Option<&Doc>, built: &[Arc<Body>], opened: u64) -> Worn {
        let Some(doc) = doc.filter(|d| d.contains_key(FACE_KEY)) else { return Worn::new() };
        let (m, p) = keys(doc);
        let stamp = (m, p, self.builds, opened);
        if let Some((_, worn)) = self.drawn.borrow().as_ref().filter(|(at, _)| *at == stamp) {
            return worn.clone();
        }
        let (track, held) = match self.opened == opened {
            true => (self.track.as_ref(), &self.held),
            false => (None, &Held::default()),
        };
        let worn: Worn = followed_held(doc, held, built, track).map(|f| f.worn_owned()).unwrap_or_default();
        *self.drawn.borrow_mut() = Some((stamp, worn.clone()));
        worn
    }
}

impl super::Viewport {
    /// Whether the document's face keys changed since the last follow of this document's builds.
    fn faces_edited(&self) -> bool {
        let Some(doc) = self.doc() else { return false };
        self.faces.opened == self.opened && self.faces.saved.as_ref() != Some(&keys(doc))
    }

    /// Follows the face keys onto the build on screen and saves the result in the document, outside any undo step.
    /// Returns how many dressed faces this follow lost that the one before still had.
    pub(super) fn follow_faces(&mut self) -> usize {
        let opened = self.opened;
        if self.faces.opened != opened {
            self.faces = FaceFollow { opened, builds: self.faces.builds, ..Default::default() };
        }
        let Some(session) = self.session.as_mut() else { return 0 };
        let track = self.faces.track.take();
        let held = std::mem::take(&mut self.faces.held);
        let Some(f) = followed_held(&session.doc, &held, &self.built, track.as_ref()) else {
            self.faces.saved = Some(keys(&session.doc));
            self.faces.lost.clear();
            return 0;
        };
        let mut next = session.doc.clone();
        write(&mut next, &f);
        if next != session.doc {
            let (m, p) = keys(&next);
            // Held, so a tool's pending build is still sent with its next edit.
            let put = session.edit_as(
                move |d| {
                    for (key, v) in [(FACE_KEY, &m), (PRINTS_KEY, &p)] {
                        match v {
                            Some(v) => d.insert(key.into(), v.clone()),
                            None => d.remove(key),
                        };
                    }
                    Ok(())
                },
                true,
            );
            if let Err(e) = put {
                log::warn!("material: face keys not followed: {e}");
            }
        }
        self.faces.saved = Some(keys(&session.doc));
        let newly = f.lost.iter().filter(|l| !self.faces.lost.contains(l)).count();
        self.faces.lost = f.lost;
        self.faces.held = f.held;
        self.faces.track = Some(f.track);
        newly
    }

    /// The document is on disk now, which keeps no lost face a found one shadows.
    pub fn faces_saved(&mut self) {
        self.faces.held = Held::default();
    }

    /// An edit or undo of face keys joins the track on the build it was made on, as a fresh face takes its print.
    pub(super) fn follow_edited_faces(&mut self) {
        if self.faces_edited() {
            self.follow_faces();
        }
    }

    /// True when `doc` and `saved` differ only in face keys that land on the same faces of the build on screen, since
    /// the saved form moves with every rebuild that renumbers faces (FundaCAD 1's gotcha with its undo fingerprints).
    pub fn faces_moved_only(&self, doc: &Doc, saved: &Doc) -> bool {
        fn rest(d: &Doc) -> BTreeMap<&String, &Value> {
            d.iter().filter(|(k, _)| *k != FACE_KEY && *k != PRINTS_KEY).collect()
        }
        if rest(doc) != rest(saved) {
            return false;
        }
        // A lost face cannot be compared on screen, so any edit that involves one counts as a real change.
        let on = |d: &Doc| followed(d, &self.built, None).filter(|f| !f.any_lost()).map(|f| f.worn_owned());
        matches!((on(doc), on(saved)), (Some(a), Some(b)) if a == b)
    }

    pub(super) fn worn_faces(&self) -> Worn {
        self.faces.worn(self.doc(), &self.built, self.opened)
    }
}
