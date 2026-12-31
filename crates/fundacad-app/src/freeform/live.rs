//! The surface as a body for the view, drawn before the engine has built it.

use fundacad_client::{Body, Edges};
use fundacad_freeform::P3;

use super::Sculpt;

fn flat(of: &[P3], by: P3) -> Vec<f32> {
    of.iter().flat_map(|p| [0, 1, 2].map(|i| (p[i] + by[i]) as f32)).collect()
}

impl Sculpt {
    /// `like` lends its id, name and looks.
    pub fn body(&self, like: &Body, owner: &str, origin: P3) -> Body {
        let mut out =
            Body { id: like.id.clone(), name: like.name.clone(), fields: like.fields.clone(), ..Body::default() };
        // Colors by face are the built body's, whose faces are others.
        out.fields.remove("faceColors");
        out.positions = flat(&self.skin.positions, origin);
        out.normals = Some(flat(&self.skin.normals, [0.0; 3]));
        out.indices = self.skin.triangles.iter().flatten().copied().collect();
        out.face_ids.clone_from(&self.skin.faces);
        out.face_owners = vec![Some(owner.to_string()); self.cage().faces.len()];
        out.edges = Edges {
            points: self.curves.iter().flat_map(|c| flat(c, origin)).collect(),
            counts: self.curves.iter().map(|c| c.len() as u32).collect(),
            ..Edges::default()
        };
        out
    }
}
