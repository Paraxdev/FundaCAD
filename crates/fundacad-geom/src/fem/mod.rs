//! Finite element analysis: the tetrahedral mesher, the TET10 solver and their shared types.

pub mod adapt;
mod background;
pub mod elastic;
pub mod needs;
pub mod refine;
pub mod solve;
pub mod tetmesh;

/// A closed, welded, outward-wound triangle mesh of one solid, each triangle tagged with its B-rep face index.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SurfaceMesh {
    pub positions: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub face_ids: Vec<u32>,
}

/// Target element size (lattice spacing, mm) and the most tetrahedra the caller accepts
/// (0 means no limit).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshOptions {
    pub size: f64,
    pub max_tets: usize,
}

/// Elements no larger than `size` wherever the ball of radius `reach` around `at` touches the part.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Need {
    pub at: [f64; 3],
    pub reach: f64,
    pub size: f64,
}

/// Linear tetrahedra, positively oriented (det > 0), plus the boundary triangles (outward) with the face index each lies on.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TetMesh {
    pub nodes: Vec<[f64; 3]>,
    pub tets: Vec<[u32; 4]>,
    pub boundary: Vec<[u32; 3]>,
    pub boundary_face: Vec<u32>,
    /// Every face each boundary node lies on, as (node, face index) sorted by node then face, an edge node on both
    /// sides. A triangle's tag names one face, and where the mesh rounds an edge its corners can sit on the next face,
    /// so supports hold these nodes. Empty for a hand built mesh, whose nodes lie on their triangles' faces.
    pub node_faces: Vec<(u32, u32)>,
}

/// Quality of a mesh. `size` is the element size actually used, larger than the requested
/// one when the mesh had to be coarsened to stay within `max_tets`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MeshStats {
    pub min_dihedral_deg: f64,
    pub max_dihedral_deg: f64,
    pub volume: f64,
    pub size: f64,
}
