//! FundaCAD 1's FaceRefOverlay: face materials follow their faces through rebuilds that renumber them. The document
//! holds the saved form, each dressed face at its number in the build on screen with its print, and every build is
//! matched against the one before through the track.

#[cfg(test)]
#[path = "face_follow_tests.rs"]
mod tests;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use fundacad_core::face_prints::{follow_held, follow_parted, FaceTrack, Followed, Held, Parting};
use serde_json::{Map, Value};

use super::material::{Doc, ASSIGN_KEY, FACE_KEY, PRINTS_KEY};
use super::paint::COLORS_KEY;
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
    /// The drawn faces' finishes, read again only when the face keys, the library or the build change.
    pub(super) finishes: RefCell<Option<(Stamp, Option<Value>, u64, FaceFinishes)>>,
    /// Lost faces whose key a found face took, kept until the document is saved.
    held: Held,
    /// The lost faces of the last follow, so a rebuild can tell the ones it lost.
    lost: Vec<(String, Value)>,
    /// Each body a split made in the build on screen and the body it was part of.
    parts: Vec<(String, String)>,
    /// The bodies of the build on screen, and those a rollback or a failed step only hides. None before a first build.
    known: Option<HashSet<String>>,
}

/// What passes between bodies in a build with splits.
pub(super) struct Parted {
    old: Vec<Arc<Body>>,
    parts: Vec<(String, String)>,
    known: HashSet<String>,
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

fn followed_parted(
    doc: &Doc,
    held: &Held,
    built: &[Arc<Body>],
    track: Option<&FaceTrack>,
    p: &Parted,
) -> Option<Followed> {
    let materials = doc.get(FACE_KEY).and_then(Value::as_object)?;
    let was: HashSet<&String> = p.old.iter().map(|b| &b.id).collect();
    let back = p.known.iter().filter(|id| !was.contains(id)).cloned().collect();
    let parting = Parting { old: &p.old, parts: &p.parts, back: &back };
    Some(follow_parted(materials, &object(doc.get(PRINTS_KEY)), held, built, track, &parting))
}

/// Dresses each body a split has just made in the material and filament color of the body it was part of.
fn dress_parts(doc: &mut Doc, parts: &[(String, String)], known: &HashSet<String>) {
    for (part, from) in parts.iter().filter(|(part, _)| !known.contains(part)) {
        for key in [ASSIGN_KEY, COLORS_KEY] {
            let Some(map) = doc.get_mut(key).and_then(Value::as_object_mut) else { continue };
            if let Some(worn) = map.get(from).filter(|_| !map.contains_key(part)).cloned() {
                map.insert(part.clone(), worn);
            }
        }
    }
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
        if let Some((_, worn)) = self.drawn.borrow().as_ref().filter(|(at, _)| stamped(at, doc, self.builds, opened)) {
            return worn.clone();
        }
        let (m, p) = keys(doc);
        let stamp = (m, p, self.builds, opened);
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
        self.faces.opened == self.win.opened && self.faces.saved.as_ref() != Some(&keys(doc))
    }

    fn follow_opened(&mut self) {
        let opened = self.win.opened;
        if self.faces.opened != opened {
            self.faces = FaceFollow { opened, builds: self.faces.builds, ..Default::default() };
        }
    }

    /// The splits of the build now on screen, whose reply is `result`, after `old`. None for the first build of a
    /// document, whose bodies keep the look it was saved with.
    pub(super) fn parted(&mut self, old: &[Arc<Body>], result: &Map<String, Value>, failed: bool) -> Option<Parted> {
        self.follow_opened();
        let named = |m: Option<&Value>| -> Vec<(String, String)> {
            let pairs = m.and_then(Value::as_object).into_iter().flatten();
            pairs.filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect()
        };
        let now = named(result.get("splitFrom"));
        let mut parts = now.clone();
        let again: HashSet<&(String, String)> = now.iter().collect();
        parts.extend(self.faces.parts.iter().filter(|p| !again.contains(p)).cloned());
        let doc = self.doc();
        let hidden = failed || doc.is_some_and(|d| d.contains_key("rollback"));
        let ids = named(doc.and_then(|d| d.get("bodyIds")));
        let mut known: HashSet<String> = self.built.iter().map(|b| b.id.clone()).collect();
        let before = self.faces.known.take();
        match &before {
            Some(k) if hidden => known.extend(k.iter().cloned()),
            Some(_) => {}
            None => known.extend(ids.into_iter().map(|(_, id)| id)),
        }
        self.faces.known = Some(known);
        self.faces.parts = if hidden { parts.clone() } else { now };
        let known = before.filter(|_| !parts.is_empty())?;
        Some(Parted { old: old.to_vec(), parts, known })
    }

    /// Follows the face keys onto the build on screen and saves the result in the document, outside any undo step.
    /// Returns how many dressed faces this follow lost that the one before still had. The first follow of a
    /// document only takes note of the faces its saved keys already lost, and a `quiet` one, of an empty or failed
    /// build, keeps the lost faces of the follow before, so neither tells of a loss.
    pub(super) fn follow_faces(&mut self, quiet: bool, parted: Option<Parted>) -> usize {
        self.follow_opened();
        let Some(session) = self.session.as_mut() else { return 0 };
        let track = self.faces.track.take();
        let first = track.is_none();
        let held = std::mem::take(&mut self.faces.held);
        let mut next = session.doc.clone();
        let f = match &parted {
            Some(p) => {
                dress_parts(&mut next, &p.parts, &p.known);
                followed_parted(&next, &held, &self.built, track.as_ref(), p)
            }
            None => followed_held(&next, &held, &self.built, track.as_ref()),
        };
        if let Some(f) = &f {
            write(&mut next, f);
        }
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
        let Some(f) = f else {
            self.faces.lost.clear();
            return 0;
        };
        let newly = f.lost.iter().filter(|l| !self.faces.lost.contains(l) && !f.elsewhere.contains(&l.0)).count();
        if first || !quiet {
            self.faces.lost = f.lost;
        }
        self.faces.held = f.held;
        self.faces.track = Some(f.track);
        if first || quiet {
            0
        } else {
            newly
        }
    }

    /// The document is on disk now, which keeps no lost face a found one shadows.
    pub fn faces_saved(&mut self) {
        self.faces.held = Held::default();
    }

    /// An edit or undo of face keys joins the track on the build it was made on, as a fresh face takes its print.
    pub(super) fn follow_edited_faces(&mut self) {
        if self.faces_edited() {
            self.follow_faces(false, None);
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
        let on = |d: &Doc| followed(d, &self.built, None).filter(|f| !f.any_lost()).map(|f| f.worn_owned());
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
