//! A stored freeform feature and the cage the editor and the engine work on.

use fundacad_freeform::{Cage, P3};

use crate::schema::{Freeform, Real};

pub const MAX_FACES: usize = 4000;

/// Whether one body may have these faces. Sides count too, a face of many becomes many.
pub fn within_limit(faces: &[Vec<u32>]) -> bool {
    faces.len() <= MAX_FACES && faces.iter().map(Vec::len).sum::<usize>() <= 4 * MAX_FACES
}

/// How far the built faces may lie off the smooth surface, in millimeters.
pub const TOLERANCE: f64 = 0.01;

impl Freeform {
    pub fn center(&self) -> P3 {
        self.origin.as_ref().map_or([0.0; 3], |o| [o[0].get(), o[1].get(), o[2].get()])
    }

    pub fn set_center(&mut self, p: P3) {
        self.origin = Some(p.map(stored));
    }

    /// The cage measured from `center`.
    pub fn cage(&self) -> Cage {
        Cage {
            points: self.points.iter().map(|p| [p[0].get(), p[1].get(), p[2].get()]).collect(),
            faces: self.faces.clone(),
            creases: self.creases.clone().unwrap_or_default(),
        }
    }

    pub fn set_cage(&mut self, cage: &Cage) {
        self.points = cage.points.iter().map(|p| p.map(stored)).collect();
        self.faces.clone_from(&cage.faces);
        self.creases = (!cage.creases.is_empty()).then(|| cage.creases.clone());
    }

    pub fn keeps_open(&self) -> bool {
        self.result.as_deref() == Some("surface")
    }

    /// The directions named in `symmetry`, as axis numbers.
    pub fn mirrored(&self) -> Vec<usize> {
        let named = self.symmetry.iter().flatten();
        let mut out: Vec<usize> = named.filter_map(|s| ["x", "y", "z"].iter().position(|a| a == s)).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

/// A nanometer is plenty and keeps the document short.
fn stored(v: f64) -> Real {
    Real::from_f64((v * 1e6).round() / 1e6).unwrap_or(Real::from(0))
}

#[cfg(test)]
mod tests {
    use fundacad_freeform::{cuboid, Mirror};

    use crate::schema::Freeform;

    #[test]
    fn a_cage_comes_back_from_the_document_as_it_was() {
        let mut f: Freeform =
            serde_json::from_str(r#"{"id":"f1","points":[],"faces":[],"symmetry":["z","x","x","w"]}"#).unwrap();
        assert_eq!(f.mirrored(), [0, 2]);
        assert_eq!(f.center(), [0.0; 3]);
        let mut cage = cuboid([10.0, 20.0, 1.0 / 3.0], [2, 1, 1]);
        cage.set_creases(&[cage.edges()[0]], true, &Mirror::NONE).unwrap();
        f.set_cage(&cage);
        let text = serde_json::to_string(&f).unwrap();
        let back = serde_json::from_str::<Freeform>(&text).unwrap().cage();
        assert_eq!((&back.faces, &back.creases), (&cage.faces, &cage.creases));
        assert!(back.points.iter().flatten().zip(cage.points.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-6));
        assert!(!text.contains("0.33333333"), "{text}");
    }
}
