//! The looks of a document from build to build, the same in the app and the MCP server.

#[cfg(test)]
#[path = "follower_tests.rs"]
mod tests;

use super::*;

const FACES: &str = "faceMaterials";
const PRINTS: &str = "facePrints";
/// What a body wears under its id.
const WORN: [&str; 2] = ["bodyMaterial", "bodyColors"];

type Doc = Map<String, Value>;

/// The bodies of the build on screen, so the next one knows the parts a split has just made.
#[derive(Debug, Clone, Default)]
pub struct Bodies {
    /// Each body a split made in the build on screen and the body it was part of.
    parts: Vec<(String, String)>,
    /// The bodies of the build on screen, and those a rollback or a failed step only hides. None before a first build.
    known: Option<HashSet<String>>,
}

/// What passes between bodies in a build with splits.
#[derive(Debug, Clone)]
pub struct Parted {
    parts: Vec<(String, String)>,
    known: HashSet<String>,
}

fn object(v: Option<&Value>) -> Map<String, Value> {
    v.and_then(Value::as_object).cloned().unwrap_or_default()
}

impl Bodies {
    /// Takes in a build of `built`, whose reply names its splits in `split_from`. `hidden` when a rollback or a failed
    /// step leaves bodies out. None for the first build of a document, whose bodies keep the look it was saved with.
    pub fn built<'a>(
        &mut self,
        doc: Option<&Doc>,
        built: impl Iterator<Item = &'a str>,
        split_from: Option<&Value>,
        hidden: bool,
    ) -> Option<Parted> {
        let named = |m: Option<&Value>| -> Vec<(String, String)> {
            let pairs = m.and_then(Value::as_object).into_iter().flatten();
            pairs.filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect()
        };
        let now = named(split_from);
        let mut parts = now.clone();
        let again: HashSet<&(String, String)> = now.iter().collect();
        parts.extend(self.parts.iter().filter(|p| !again.contains(p)).cloned());
        let mut known: HashSet<String> = built.map(str::to_owned).collect();
        let before = self.known.take();
        match &before {
            Some(k) if hidden => known.extend(k.iter().cloned()),
            Some(_) => {}
            None => known.extend(named(doc.and_then(|d| d.get("bodyIds"))).into_iter().map(|(_, id)| id)),
        }
        self.known = Some(known);
        self.parts = if hidden { parts.clone() } else { now };
        let known = before.filter(|_| !parts.is_empty())?;
        Some(Parted { parts, known })
    }
}

impl Parted {
    /// Dresses each body a split has just made in the material and filament color of the body it was part of.
    pub fn dress(&self, doc: &mut Doc) {
        for (part, from) in self.parts.iter().filter(|(part, _)| !self.known.contains(part)) {
            for key in WORN {
                let Some(map) = doc.get_mut(key).and_then(Value::as_object_mut) else { continue };
                if let Some(worn) = map.get(from).filter(|_| !map.contains_key(part)).cloned() {
                    map.insert(part.clone(), worn);
                }
            }
        }
    }
}

/// Where the face materials of one document are, from build to build.
#[derive(Debug, Clone, Default)]
pub struct Follower {
    pub track: Option<FaceTrack>,
    /// Lost faces whose key a found face took, kept until the document is saved.
    pub held: Held,
    /// The lost faces of the last follow, so a rebuild can tell the ones it lost.
    lost: Vec<(String, Value)>,
}

impl Follower {
    /// The document's face keys on `built` without taking a step, None when it has none.
    pub fn look(&self, doc: &Doc, built: &[impl FaceMesh]) -> Option<Followed> {
        let materials = doc.get(FACES).and_then(Value::as_object)?;
        Some(follow_held(materials, &object(doc.get(PRINTS)), &self.held, built, self.track.as_ref()))
    }

    /// Follows the looks in `doc` onto `built`, after `old`, and writes them where they are now. Returns how many
    /// dressed faces this follow lost that the one before still had. The first follow of a document only takes note
    /// of the faces its saved keys already lost, and a `quiet` one, of an empty or failed build, keeps the lost faces
    /// of the follow before, so neither tells of a loss.
    pub fn follow<M: FaceMesh>(
        &mut self,
        doc: &mut Doc,
        old: &[M],
        built: &[M],
        parted: Option<&Parted>,
        quiet: bool,
    ) -> usize {
        if let Some(p) = parted {
            p.dress(doc);
        }
        let f = match (parted, doc.get(FACES).and_then(Value::as_object)) {
            (Some(p), Some(materials)) => {
                let was: HashSet<&str> = old.iter().map(FaceMesh::id).collect();
                let back = p.known.iter().filter(|id| !was.contains(id.as_str())).cloned().collect();
                let parting = Parting { old, parts: &p.parts, back: &back };
                let prints = object(doc.get(PRINTS));
                Some(follow_parted(materials, &prints, &self.held, built, self.track.as_ref(), &parting))
            }
            _ => self.look(doc, built),
        };
        let first = self.track.is_none();
        let Some(f) = f else {
            *self = Self::default();
            return 0;
        };
        for (key, map) in [(FACES, &f.materials), (PRINTS, &f.prints)] {
            if map.is_empty() {
                doc.shift_remove(key);
            } else {
                doc.insert(key.into(), Value::Object(map.clone()));
            }
        }
        let newly = f.lost.iter().filter(|l| !self.lost.contains(l) && !f.elsewhere.contains(&l.0)).count();
        if first || !quiet {
            self.lost = f.lost;
        }
        self.held = f.held;
        self.track = Some(f.track);
        if first || quiet {
            0
        } else {
            newly
        }
    }
}
