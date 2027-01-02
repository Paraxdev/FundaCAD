//! What stands round a flat face, which tells the cap of a boss from the floor of a pit that took its place.

use super::*;

/// Whether the faces next to a flat one rise over its plane and whether they fall from it. Neither for a curved face.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Rim {
    up: bool,
    down: bool,
}

/// The rim of each of `faces`, their prints read through `print`.
pub(super) fn rims<'a>(
    body: &dyn FaceMesh,
    print: impl Fn(usize) -> &'a Print,
    faces: &HashSet<usize>,
) -> HashMap<usize, Rim> {
    const STEP: f64 = 2e-3;
    let mut out: HashMap<usize, Rim> = faces.iter().map(|f| (*f, Rim::default())).collect();
    let flat: HashSet<usize> = faces.iter().copied().filter(|f| print(*f).plane).collect();
    if flat.is_empty() {
        return out;
    }
    let at = |t: usize, j: usize| -> Vec3 {
        let v = body.indices()[3 * t + j] as usize;
        [0, 1, 2].map(|a| f64::from(body.positions()[3 * v + a]))
    };
    let spot = |p: Vec3| p.map(|x| (x * 1e3).round() as i64);
    let mut touch: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (t, f) in body.face_ids().iter().enumerate().filter(|(_, f)| flat.contains(&(**f as usize))) {
        for j in 0..3 {
            let on = touch.entry(spot(at(t, j))).or_default();
            if !on.contains(&(*f as usize)) {
                on.push(*f as usize);
            }
        }
    }
    for (t, own) in body.face_ids().iter().enumerate() {
        let corners = [0, 1, 2].map(|j| at(t, j));
        let met = corners.map(|p| touch.get(&spot(p)).map_or(&[][..], Vec::as_slice));
        for j in 0..3 {
            for f in met[j].iter().filter(|f| **f != *own as usize && met[(j + 1) % 3].contains(f)) {
                let n = print(*f);
                let rise = dot(&n.normal, &sub(&corners[(j + 2) % 3], &n.centroid));
                let rim = out.entry(*f).or_default();
                rim.up |= rise > STEP;
                rim.down |= rise < -STEP;
            }
        }
    }
    out
}

/// Whether a face found only by its kind and place is another one than before: what fell from it all round now rises,
/// or its surroundings and its size both changed.
pub(super) fn turned((old, was): (&Print, Option<&Rim>), (new, is): (&Print, Option<&Rim>)) -> bool {
    let known = |r: Option<&Rim>| r.copied().filter(|r| r.up || r.down);
    let (Some(was), Some(is)) = (known(was), known(is)) else { return false };
    was.up != is.up && was.down != is.down
        || was != is && (new.area - old.area).abs() > AREA_REL * new.area.max(old.area)
}
