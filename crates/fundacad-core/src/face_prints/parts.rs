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
    /// A number per body of a split, the same for all that came out of one body.
    fn kin(&self) -> HashMap<&str, usize> {
        let mut next: HashMap<&str, Vec<&str>> = HashMap::new();
        for (a, b) in self.parts {
            next.entry(a).or_default().push(b);
            next.entry(b).or_default().push(a);
        }
        let mut out = HashMap::new();
        for start in next.keys() {
            let n = out.len();
            let mut open = if out.contains_key(start) { vec![] } else { vec![*start] };
            while let Some(body) = open.pop() {
                if out.insert(body, n).is_none() {
                    open.extend(&next[body]);
                }
            }
        }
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
        let kin = self.kin();
        let mut wearing: HashMap<usize, HashSet<&str>> = HashMap::new();
        for (body, _) in worn.keys() {
            if let Some(n) = kin.get(body) {
                wearing.entry(*n).or_default().insert(body);
            }
        }
        let mut before: HashMap<usize, Vec<(&str, BodyGeom)>> = HashMap::new();
        let mut out = Held::default();
        let mut moved: HashSet<(&str, usize)> = HashSet::new();
        for body in mesh {
            let id = body.id();
            let Some(n) = kin.get(id).filter(|n| wearing.get(n).is_some_and(|w| w.iter().any(|b| *b != id))) else {
                continue;
            };
            if self.back.contains(id) {
                continue;
            }
            let own = self.old.iter().find(|b| b.id() == id);
            if own.is_some_and(|b| b.etag().is_some() && b.etag() == body.etag()) {
                continue;
            }
            let from = before.entry(*n).or_insert_with(|| {
                self.old.iter().filter(|b| kin.get(b.id()) == Some(n)).map(|b| (b.id(), measure(b))).collect()
            });
            let is = measure(body);
            let (own, from): (Vec<_>, Vec<_>) =
                from.iter().filter(|(_, g)| g.meets(&is)).partition(|(body, _)| *body == id);
            for (n, face) in is.faces.iter().enumerate() {
                let print = &face.print;
                let mine: usize = own.iter().flat_map(|(_, g)| stay_put(print, g)).map(|c| c.hits).sum();
                if covers(print, mine) {
                    continue;
                }
                let best = from.iter().flat_map(|(on, g)| stay_put(print, g).into_iter().map(move |c| (*on, c)));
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
        let kin = self.kin();
        let mut geoms: HashMap<&str, BodyGeom> = HashMap::new();
        for (key, material) in std::mem::take(&mut f.lost) {
            let (Some((body, _)), false) = (parse_face_key(&key), handed.materials.contains_key(&key)) else {
                drop_key(f, &key);
                continue;
            };
            let print = f.held.prints.get(&key).or_else(|| f.prints.get(&key)).and_then(Print::from_value);
            let same = print.is_some_and(|print| {
                mesh.iter()
                    .filter(|m| m.id() != body && kin.contains_key(body) && kin.get(m.id()) == kin.get(body))
                    .any(|m| {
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
