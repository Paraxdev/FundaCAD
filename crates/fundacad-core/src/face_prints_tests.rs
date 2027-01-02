use super::*;

pub(super) struct Boxy {
    pub(super) id: String,
    etag: Option<String>,
    positions: Vec<f32>,
    indices: Vec<u32>,
    face_ids: Vec<u32>,
    faces: u64,
}

impl Boxy {
    pub(super) fn slide(&mut self, by: f32) {
        self.positions.chunks_exact_mut(3).for_each(|p| p[0] += by);
    }

    /// `other`'s faces after these, turned inside out when it is a hollow.
    pub(super) fn join(&mut self, other: &Boxy, hollow: bool) {
        let base = (self.positions.len() / 3) as u32;
        self.positions.extend(&other.positions);
        self.indices.extend(other.indices.chunks_exact(3).flat_map(|t| match hollow {
            true => [t[0] + base, t[2] + base, t[1] + base],
            false => [t[0] + base, t[1] + base, t[2] + base],
        }));
        self.face_ids.extend(other.face_ids.iter().map(|f| f + self.faces as u32));
        self.faces += other.faces;
    }
}

impl FaceMesh for Boxy {
    fn id(&self) -> &str {
        &self.id
    }
    fn etag(&self) -> Option<&str> {
        self.etag.as_deref()
    }
    fn positions(&self) -> &[f32] {
        &self.positions
    }
    fn indices(&self) -> &[u32] {
        &self.indices
    }
    fn face_ids(&self) -> &[u32] {
        &self.face_ids
    }
    fn face_count(&self) -> Option<u64> {
        Some(self.faces)
    }
}

/// A box from `lo` sized `size`, its sides in `order`, each side (axis, +1 or -1).
pub(super) fn boxy(etag: &str, lo: [f32; 3], size: [f32; 3], order: &[(usize, i8)]) -> Boxy {
    let mut b = Boxy {
        id: "body1".into(),
        etag: Some(etag.into()),
        positions: vec![],
        indices: vec![],
        face_ids: vec![],
        faces: order.len() as u64,
    };
    for (face, &(a, s)) in order.iter().enumerate() {
        let (u, v) = ((a + 1) % 3, (a + 2) % 3);
        let base = (b.positions.len() / 3) as u32;
        for (du, dv) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let mut p = lo;
            p[a] += if s > 0 { size[a] } else { 0.0 };
            p[u] += du * size[u];
            p[v] += dv * size[v];
            b.positions.extend_from_slice(&p);
        }
        let tris: [u32; 6] = if s > 0 { [0, 1, 2, 0, 2, 3] } else { [0, 2, 1, 0, 3, 2] };
        b.indices.extend(tris.iter().map(|t| base + t));
        b.face_ids.extend([face as u32, face as u32]);
    }
    b
}

pub(super) const ORDER: [(usize, i8); 6] = [(0, -1), (0, 1), (1, -1), (1, 1), (2, -1), (2, 1)];
const SHUFFLED: [(usize, i8); 6] = [(2, 1), (1, -1), (0, 1), (2, -1), (0, -1), (1, 1)];
pub(super) const LO: [f32; 3] = [12.0, -7.0, 3.0];
pub(super) const SIZE: [f32; 3] = [30.0, 20.0, 10.0];

fn side_of(order: &[(usize, i8)], face: u32) -> (usize, i8) {
    order[face as usize]
}

fn dressed(keys: &[(u32, &str)]) -> Map<String, Value> {
    keys.iter().map(|(f, m)| (format!("body1#{f}"), json!(m))).collect()
}

fn worn_sides(f: &Followed, order: &[(usize, i8)]) -> Vec<((usize, i8), String)> {
    let mut out: Vec<_> =
        f.worn().get("body1").into_iter().flatten().map(|(face, m)| (side_of(order, *face), m.to_string())).collect();
    out.sort();
    out
}

#[test]
fn a_rebuild_that_renumbers_the_faces_keeps_each_material_on_its_side() {
    let first = [boxy("a", LO, SIZE, &ORDER)];
    let start = follow(&dressed(&[(1, "red"), (4, "blue")]), &Map::new(), &first, None);
    assert_eq!(worn_sides(&start, &ORDER), vec![((0, 1), "red".into()), ((2, -1), "blue".into())]);
    assert_eq!(start.prints.len(), 2);

    let second = [boxy("b", LO, SIZE, &SHUFFLED)];
    let next = follow(&start.materials, &start.prints, &second, Some(&start.track));
    assert_eq!(worn_sides(&next, &SHUFFLED), vec![((0, 1), "red".into()), ((2, -1), "blue".into())]);
    assert!(next.materials.contains_key("body1#2") && next.materials.contains_key("body1#3"), "{:?}", next.materials);

    let cold = follow(&start.materials, &start.prints, &second, None);
    assert_eq!(worn_sides(&cold, &SHUFFLED), worn_sides(&next, &SHUFFLED), "a reopened file finds them by print");
}

#[test]
fn a_side_that_moves_and_renumbers_follows_through_the_track_only() {
    let first = [boxy("a", LO, SIZE, &ORDER)];
    let start = follow(&dressed(&[(5, "red")]), &Map::new(), &first, None);
    let taller = [boxy("b", LO, [30.0, 20.0, 14.0], &SHUFFLED)];
    let next = follow(&start.materials, &start.prints, &taller, Some(&start.track));
    assert_eq!(worn_sides(&next, &SHUFFLED), vec![((2, 1), "red".into())]);
    let cold = follow(&start.materials, &start.prints, &taller, None);
    assert_eq!(worn_sides(&cold, &SHUFFLED), vec![], "its old number now holds another side");
}

#[test]
fn a_side_that_goes_draws_nothing_and_stays_saved_where_it_was_last_seen() {
    let first = [boxy("a", LO, SIZE, &ORDER)];
    let start = follow(&dressed(&[(5, "red"), (0, "blue")]), &Map::new(), &first, None);
    let open: Vec<(usize, i8)> = ORDER[..5].to_vec();
    let topless = [boxy("b", LO, SIZE, &open)];
    let next = follow(&start.materials, &start.prints, &topless, Some(&start.track));
    assert_eq!(worn_sides(&next, &open), vec![((0, -1), "blue".into())]);
    assert_eq!(next.materials.get("body1#5"), Some(&json!("red")));
    assert_eq!(next.prints.get("body1#5"), start.prints.get("body1#5"));
    let back = follow(&next.materials, &next.prints, &first, Some(&next.track));
    assert_eq!(worn_sides(&back, &ORDER), vec![((0, -1), "blue".into()), ((2, 1), "red".into())], "an undo finds it");
}

#[test]
fn an_unchanged_etag_keeps_every_face_and_another_body_keeps_nothing() {
    let first = [boxy("a", LO, SIZE, &ORDER)];
    let start = follow(&dressed(&[(3, "red")]), &Map::new(), &first, None);
    let again = follow(&start.materials, &start.prints, &first, Some(&start.track));
    assert_eq!(again.materials, start.materials);
    assert_eq!(again.prints, start.prints);
    let mut other = boxy("a", LO, SIZE, &ORDER);
    other.id = "body2".into();
    let elsewhere = follow(&start.materials, &start.prints, &[other], Some(&start.track));
    assert!(elsewhere.worn().is_empty());
    assert_eq!(elsewhere.materials, start.materials, "a body not built keeps its keys");
}

#[test]
fn foreign_keys_ride_along() {
    let mut m = dressed(&[(0, "red")]);
    m.insert("body1#x".into(), json!("odd"));
    m.insert("body1#2".into(), json!(7));
    let f = follow(&m, &Map::new(), &[boxy("a", LO, SIZE, &ORDER)], None);
    assert_eq!(f.materials.get("body1#x"), Some(&json!("odd")));
    assert_eq!(f.materials.get("body1#2"), Some(&json!(7)));
}

#[test]
fn a_lost_side_whose_number_a_found_side_takes_is_held_and_comes_back() {
    let first = [boxy("a", LO, SIZE, &ORDER)];
    let start = follow(&dressed(&[(5, "red"), (0, "blue")]), &Map::new(), &first, None);
    let shuffled: [(usize, i8); 6] = [(0, 1), (1, -1), (1, 1), (2, -1), (2, -1), (0, -1)];
    let topless = [boxy("b", LO, SIZE, &shuffled)];
    let next = follow(&start.materials, &start.prints, &topless, Some(&start.track));
    assert_eq!(worn_sides(&next, &shuffled), vec![((0, -1), "blue".into())]);
    assert_eq!(next.materials.get("body1#5"), Some(&json!("blue")));
    assert_eq!(next.held.materials.get("body1#5"), Some(&json!("red")));
    assert_eq!(next.lost, vec![("body1#5".to_string(), json!("red"))]);

    let back = follow_held(&next.materials, &next.prints, &next.held, &first, Some(&next.track));
    assert_eq!(worn_sides(&back, &ORDER), vec![((0, -1), "blue".into()), ((2, 1), "red".into())]);
    assert!(back.held.is_empty() && back.lost.is_empty());

    let same = follow_held(&start.materials, &start.prints, &next.held, &first, None);
    assert_eq!(worn_sides(&same, &ORDER), worn_sides(&start, &ORDER), "a held key the document holds again is one");
}
