//! FundaCAD 1's FaceRefOverlay: face materials follow their faces through rebuilds that renumber them. The document
//! holds the saved form, each dressed face at its number in the build on screen with its print, and every build is
//! matched against the one before through the track.

#[cfg(test)]
#[path = "face_follow_tests.rs"]
mod tests;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use fundacad_core::face_prints::{Bodies, Followed, Follower, Held, Parted};
use serde_json::{Map, Value};

use super::material::{Doc, ASSIGN_KEY, FACE_KEY, PRINTS_KEY};
use super::paint::COLORS_KEY;
use super::scene::Body;

#[derive(Default)]
pub struct FaceFollow {
    follower: Follower,
    bodies: Bodies,
    /// The face keys as the last follow left them, so an edit since shows.
    saved: Option<(Option<Value>, Option<Value>)>,
    /// The document the track belongs to, by `Viewport::opened`.
    opened: u64,
    /// Counts the builds put on screen, for the drawn faces' cache.
    pub(super) builds: u64,
    drawn: RefCell<Option<(Stamp, Worn)>>,
    /// The drawn faces' finishes, read again only when the face keys, the library or the build change.
    pub(super) finishes: RefCell<Option<(Stamp, Option<Value>, u64, FaceFinishes)>>,
}

type Stamp = (Option<Value>, Option<Value>, u64, u64);
pub type Worn = HashMap<String, Vec<(u32, String)>>;
pub type FaceFinishes = Vec<Vec<(u32, super::material::Finish)>>;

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

/// Whether `stamp` was taken of `doc`'s face keys at `builds` of document `opened`, read without a copy.
fn stamped(stamp: &Stamp, doc: &Doc, builds: u64, opened: u64) -> bool {
    stamp.0.as_ref() == doc.get(FACE_KEY)
        && stamp.1.as_ref() == doc.get(PRINTS_KEY)
        && (stamp.2, stamp.3) == (builds, opened)
}

impl FaceFollow {
    /// Each body's found faces and their material ids, for the build on screen.
    pub fn worn(&self, doc: Option<&Doc>, built: &[Arc<Body>], opened: u64) -> Worn {
        let Some(doc) = doc.filter(|d| d.contains_key(FACE_KEY)) else { return Worn::new() };
        if let Some((_, worn)) = self.drawn.borrow().as_ref().filter(|(at, _)| stamped(at, doc, self.builds, opened)) {
            return worn.clone();
        }
        let (m, p) = keys(doc);
        let stamp = (m, p, self.builds, opened);
        let fresh = Follower::default();
        let follower = if self.opened == opened { &self.follower } else { &fresh };
        let worn: Worn = follower.look(doc, built).map(|f| f.worn_owned()).unwrap_or_default();
        *self.drawn.borrow_mut() = Some((stamp, worn.clone()));
        worn
    }
}

impl super::Viewport {
    /// Whether the document's face keys changed since the last follow of this document's builds.
    fn faces_edited(&self) -> bool {
        let Some(doc) = self.doc() else { return false };
        self.faces.opened == self.win.opened && self.faces.saved.as_ref() != Some(&keys(doc))
    }

    fn follow_opened(&mut self) {
        let opened = self.win.opened;
        if self.faces.opened != opened {
            self.faces = FaceFollow { opened, builds: self.faces.builds, ..Default::default() };
        }
    }

    /// The splits of the build now on screen, whose reply is `result`. None for the first build of a document.
    pub(super) fn parted(&mut self, result: &Map<String, Value>, failed: bool) -> Option<Parted> {
        self.follow_opened();
        let doc = self.session.as_ref().map(|s| &s.doc);
        let hidden = failed
            || doc.is_some_and(|d| {
                d.contains_key("rollback")
                    || d.get("suppressed").and_then(Value::as_array).is_some_and(|s| !s.is_empty())
            });
        let built = self.built.iter().map(|b| b.id.as_str());
        self.faces.bodies.built(doc, built, result.get("splitFrom"), hidden)
    }

    /// Follows the face keys from `old` onto the build on screen and saves the result in the document, outside any
    /// undo step. Returns how many dressed faces were lost, as [`Follower::follow`] counts them.
    pub(super) fn follow_faces(&mut self, old: &[Arc<Body>], parted: Option<Parted>, quiet: bool) -> usize {
        self.follow_opened();
        let Some(session) = self.session.as_mut() else { return 0 };
        let mut next = session.doc.clone();
        let lost = self.faces.follower.follow(&mut next, old, &self.built, parted.as_ref(), quiet);
        if next != session.doc {
            let written = [FACE_KEY, PRINTS_KEY, ASSIGN_KEY, COLORS_KEY].map(|key| (key, next.get(key).cloned()));
            // Held, so a tool's pending build is still sent with its next edit.
            let put = session.edit_as(
                move |d| {
                    for (key, v) in &written {
                        match v {
                            Some(v) => d.insert((*key).into(), v.clone()),
                            None => d.remove(*key),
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
        lost
    }

    /// The document is on disk now, which keeps no lost face a found one shadows.
    pub fn faces_saved(&mut self) {
        self.faces.follower.held = Held::default();
    }

    /// An edit or undo of face keys joins the track on the build it was made on, as a fresh face takes its print.
    pub(super) fn follow_edited_faces(&mut self) {
        if self.faces_edited() {
            self.follow_faces(&[], None, false);
        }
    }

    /// True when `doc` and `saved` differ only in face keys that land on the same faces of the build on screen, since
    /// the saved form moves with every rebuild that renumbers faces (FundaCAD 1's gotcha with its undo fingerprints).
    pub fn faces_moved_only(&self, doc: &Doc, saved: &Doc) -> bool {
        fn rest(d: &Doc) -> BTreeMap<&String, &Value> {
            d.iter().filter(|(k, _)| *k != FACE_KEY && *k != PRINTS_KEY && *k != "bodyIds").collect()
        }
        if rest(doc) != rest(saved) {
            return false;
        }
        // A lost face cannot be compared on screen, so any edit that involves one counts as a real change.
        let on = |d: &Doc| Follower::default().look(d, &self.built).filter(|f| !f.any_lost()).map(|f| f.worn_owned());
        matches!((on(doc), on(saved)), (Some(a), Some(b)) if a == b)
    }

    /// Each scene body's dressed faces and their finishes, as [`material::face_finishes`](super::material) reads them,
    /// cached by the face keys, the library and the scene.
    pub(super) fn face_finishes_cached(&self, read: impl FnOnce() -> FaceFinishes) -> FaceFinishes {
        let Some(doc) = self.doc() else { return read() };
        let library = doc.get(super::material::LIBRARY_KEY);
        // A picture that finished loading changes its materials' programs.
        let builds = self.faces.builds + super::pictures::revision();
        let (opened, scene) = (self.win.opened, self.win.scene_revision);
        let hit = |(at, lib, s, _): &&(Stamp, Option<Value>, u64, FaceFinishes)| {
            stamped(at, doc, builds, opened) && lib.as_ref() == library && *s == scene
        };
        if let Some((.., out)) = self.faces.finishes.borrow().as_ref().filter(hit) {
            return out.clone();
        }
        let out = read();
        let (m, p) = keys(doc);
        *self.faces.finishes.borrow_mut() = Some(((m, p, builds, opened), library.cloned(), scene, out.clone()));
        out
    }

    pub(super) fn worn_faces(&self) -> Worn {
        self.faces.worn(self.doc(), &self.built, self.win.opened)
    }
}
