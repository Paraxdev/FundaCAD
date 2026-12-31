//! Face materials across a split, which hands some faces of a body to a body with an id of its own.

#[cfg(test)]
#[path = "parts_tests.rs"]
mod tests;

use super::*;

/// What a build changed about the bodies of a split.
pub struct Parting<'a, M> {
    /// The bodies of the build before.
    pub old: &'a [M],
    /// Each body a split made and the body it was part of, in this build or the one before.
    pub parts: &'a [(String, String)],
    /// Bodies that were only hidden in the build before, so they come back with what they wore.
    pub back: &'a HashSet<String>,
}

impl<M: FaceMesh> Parting<'_, M> {
    /// Every other body that came out of the same one as `id`.
    fn kin<'s>(&'s self, id: &'s str) -> Vec<&'s str> {
        let mut out = vec![id];
        let mut at = 0;
        while let Some(&body) = out.get(at) {
            for (a, b) in self.parts {
                let next = if a == body { b } else { a };
                if (a == body || b == body) && !out.contains(&next.as_str()) {
                    out.push(next);
                }
            }
            at += 1;
        }
        out.remove(0);
        out
    }

    /// The faces that are on another body than before, each with the material it wore there, and the keys of those
    /// that left theirs altogether.
    fn handed(
        &self,
        materials: &Map<String, Value>,
        held: &Held,
        mesh: &[impl FaceMesh],
        track: &FaceTrack,
    ) -> (Held, Vec<String>) {
        let mut worn: HashMap<(&str, usize), &Value> = HashMap::new();
        for (key, (material, _, faces)) in &track.refs {
            let Some((body, _)) = parse_face_key(key).filter(|_| materials.get(key) == Some(material)) else {
                continue;
            };
            worn.extend(faces.iter().map(|f| ((body, *f), material)));
        }
        let mut out = Held::default();
        let mut moved: HashSet<(&str, usize)> = HashSet::new();
        for body in mesh {
            let id = body.id();
            let kin = self.kin(id);
            if self.back.contains(id) || !worn.keys().any(|(b, _)| kin.contains(b)) {
                continue;
            }
            let own = self.old.iter().find(|b| b.id() == id);
            if own.is_some_and(|b| b.etag().is_some() && b.etag() == body.etag()) {
                continue;
            }
            let own = own.map(|b| measure(b));
            let from: Vec<(&str, BodyGeom)> =
                self.old.iter().filter(|b| kin.contains(&b.id())).map(|b| (b.id(), measure(b))).collect();
            for (n, face) in measure(body).faces.iter().enumerate() {
                let print = &face.print;
                let mine: usize = own.iter().flat_map(|g| stay_put(print, g)).map(|c| c.hits).sum();
                if covers(print, mine) {
                    continue;
                }
                let best = from.iter().flat_map(|(id, g)| stay_put(print, g).into_iter().map(move |c| (*id, c)));
                let Some((on, claim)) = best.max_by_key(|(_, c)| c.hits) else { continue };
                let Some(material) = worn.get(&(on, claim.face)) else { continue };
                moved.insert((on, claim.face));
                // Note: a number past the body's own faces, so no face of the document is written over.
                let mut at = (body.face_ids().len() + n) as u64;
                while materials.contains_key(&face_key(id, at)) || held.materials.contains_key(&face_key(id, at)) {
                    at += body.face_ids().len() as u64;
                }
                out.materials.insert(face_key(id, at), (*material).clone());
                out.prints.insert(face_key(id, at), print.to_value());
            }
        }
        let bodies: HashSet<&str> = moved.iter().map(|(b, _)| *b).collect();
        for id in bodies {
            let (Some(was), Some(is)) = (self.old.iter().find(|b| b.id() == id), mesh.iter().find(|b| b.id() == id))
            else {
                moved.retain(|(b, _)| *b != id);
                continue;
            };
            let was = measure(was);
            for face in &measure(is).faces {
                for c in stay_put(&face.print, &was).iter().filter(|c| covers(&face.print, c.hits)) {
                    moved.remove(&(id, c.face));
                }
            }
        }
        let left = |body: &str, faces: &[usize]| !faces.is_empty() && faces.iter().all(|f| moved.contains(&(body, *f)));
        let gone = track.refs.iter().filter(|(key, (material, _, faces))| {
            materials.get(*key) == Some(material) && parse_face_key(key).is_some_and(|(body, _)| left(body, faces))
        });
        (out, gone.map(|(key, _)| key.clone()).collect())
    }

    /// Forgets the lost faces another body of the split now has in the same material. One of a body that is gone from
    /// the build stays written for when it is back, and only goes into `elsewhere`.
    fn settle(&self, f: &mut Followed, handed: &Held, mesh: &[impl FaceMesh]) {
        let mut geoms: HashMap<&str, BodyGeom> = HashMap::new();
        for (key, material) in std::mem::take(&mut f.lost) {
            let (Some((body, _)), false) = (parse_face_key(&key), handed.materials.contains_key(&key)) else {
                drop_key(f, &key);
                continue;
            };
            let print = f.held.prints.get(&key).or_else(|| f.prints.get(&key)).and_then(Print::from_value);
            let kin = self.kin(body);
            let same = print.is_some_and(|print| {
                mesh.iter().filter(|m| kin.contains(&m.id())).any(|m| {
                    let on = stay_put(&print, geoms.entry(m.id()).or_insert_with(|| measure(m)));
                    let wears = |c: &Claim| f.track.refs.get(&face_key(m.id(), c.face as u64));
                    on.iter().any(|c| wears(c).is_some_and(|(worn, ..)| *worn == material))
                })
            });
            if same && mesh.iter().any(|m| m.id() == body) {
                drop_key(f, &key);
                continue;
            }
            if same {
                f.elsewhere.push(key.clone());
            }
            f.lost.push((key, material));
        }
    }
}

/// Whether `hits` points of a face lying on another make them the same one. Next to a round face the points of its
/// neighbor come near too.
fn covers(print: &Print, hits: usize) -> bool {
    hits > 0 && (print.plane || 9 * hits >= print.points.len())
}

/// Takes a lost face out of the saved form, whose key a found face may hold.
fn drop_key(f: &mut Followed, key: &str) {
    if f.held.materials.shift_remove(key).is_some() {
        f.held.prints.shift_remove(key);
    } else if !f.track.refs.contains_key(key) {
        f.materials.shift_remove(key);
        f.prints.shift_remove(key);
    }
}

/// `follow_held` for the build after `parting.old`, where a face a split moved to another body keeps its material.
pub fn follow_parted(
    materials: &Map<String, Value>,
    prints: &Map<String, Value>,
    held: &Held,
    mesh: &[impl FaceMesh],
    track: Option<&FaceTrack>,
    parting: &Parting<impl FaceMesh>,
) -> Followed {
    let Some(before) = track.filter(|_| !parting.parts.is_empty()) else {
        return follow_held(materials, prints, held, mesh, track);
    };
    let (handed, gone) = parting.handed(materials, held, mesh, before);
    let (mut materials, mut prints) = (materials.clone(), prints.clone());
    for key in &gone {
        materials.shift_remove(key);
        prints.shift_remove(key);
    }
    let mut all = held.clone();
    all.materials.extend(handed.materials.clone());
    all.prints.extend(handed.prints.clone());
    let mut f = follow_held(&materials, &prints, &all, mesh, track);
    parting.settle(&mut f, &handed, mesh);
    f
}
