//! Where a part needs smaller elements than the rest of its mesh.

use super::tetmesh::{
    add, closest_on_triangle, cross, dot, norm, scale, sub, MeshError, Surface, FACING, TETS_PER_CELL, TICK_EVERY,
    WALL_SHARE,
};
use super::{Need, SurfaceMesh};

type V3 = [f64; 3];

/// The graded grid halves the lattice twice, so a wall thinner than a quarter of its size over `WALL_SHARE` is lost
/// whatever it asks.
const FINEST: f64 = 0.25;

/// A size for the lattice up to this share of the one asked for is fine when the walls then need larger cells.
const LEAST_SHARE: f64 = 0.75;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThinWalls {
    pub needs: Vec<Need>,
    /// About the elements the walls take alone, which tells a grid far too large before it is built.
    pub least: f64,
}

/// The lattice size, at most `h`, whose halves or quarters just carry a wall this thick. Cells come in halves only, so
/// a wall a little too thin for one would take eight times the elements it needs.
pub fn size_for(thickness: f64, h: f64) -> f64 {
    // When shrinking the grid, leave a full cell through the wall. A little more can open a round tube.
    let fits = [2.0, 4.0].map(|cells| cells * thickness);
    fits.into_iter().find(|size| (LEAST_SHARE * h..h).contains(size)).unwrap_or(h)
}

/// The walls too thin for elements of `h`, measured on patches of the surface, as one large triangle can run over a
/// rib.
pub fn thin_walls(surface: &SurfaceMesh, h: f64, tick: &mut dyn FnMut() -> bool) -> Result<ThinWalls, MeshError> {
    let surf = Surface::new(surface)?;
    let reach = h / WALL_SHARE;
    let mut walls = ThinWalls::default();
    let mut patches = 0;
    for tri in &surf.tris {
        for (v, c, radius) in patches_of(tri.v, 0.5 * h) {
            patches += 1;
            if patches % TICK_EVERY == 0 && !tick() {
                return Err(MeshError::Cancelled);
            }
            let behind = |slot: usize| {
                let o = &surf.tris[slot];
                dot(o.face, tri.face) < -FACING && {
                    let across = sub(closest_on_triangle(c, &o.v).0, c);
                    dot(across, tri.face) < 0.0 && dot(across, o.face) > 0.0
                }
            };
            let Some((_, q, _)) = surf.closest_where(c, reach * reach, &behind) else { continue };
            let thickness = norm(sub(q, c));
            let size = WALL_SHARE * thickness;
            if size >= FINEST * h {
                walls.needs.push(Need { at: scale(add(c, q), 0.5), reach: radius + 0.5 * thickness, size });
                let cell = if size < 0.5 * h { 0.25 * h } else { 0.5 * h };
                // The far side of the wall counts the other half.
                let area = 0.5 * norm(cross(sub(v[1], v[0]), sub(v[2], v[0])));
                walls.least += TETS_PER_CELL * 0.5 * area * thickness / cell.powi(3);
            }
        }
    }
    Ok(walls)
}

/// A held or loaded strip asks for two rows of nodes across its width, as a part can turn about a single row.
pub fn narrow_faces(
    surface: &SurfaceMesh,
    faces: impl IntoIterator<Item = u32>,
    h: f64,
    tick: &mut dyn FnMut() -> bool,
) -> Result<Vec<Need>, MeshError> {
    let mut selected: std::collections::BTreeMap<_, Vec<_>> = faces.into_iter().map(|id| (id, Vec::new())).collect();
    for (&id, &tri) in surface.face_ids.iter().zip(&surface.triangles) {
        if let Some(tris) = selected.get_mut(&id) {
            tris.push(tri);
        }
    }
    let corner = |i: u32| surface.positions[i as usize];
    let mut needs = Vec::new();
    for tris in selected.values() {
        let (mut area, mut edges) = (0.0, Vec::new());
        for t in tris {
            let [a, b, c] = t.map(corner);
            area += 0.5 * norm(cross(sub(b, a), sub(c, a)));
            edges.extend([0, 1, 2].map(|k| {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                (a.min(b), a.max(b))
            }));
        }
        edges.sort_unstable();
        let rim: f64 = edges
            .chunk_by(|a, b| a == b)
            .filter(|e| e.len() == 1)
            .map(|e| norm(sub(corner(e[0].1), corner(e[0].0))))
            .sum();
        // A strip's width is about twice its area divided by its perimeter.
        let size = area / rim;
        if !(FINEST * h..h).contains(&size) {
            continue;
        }
        // Keep the balls within half a fine cell of the face to avoid grading the material behind it.
        for (_, at, reach) in tris.iter().flat_map(|t| patches_of(t.map(corner), 0.5 * FINEST * h)) {
            if needs.len() % TICK_EVERY == 0 && !tick() {
                return Err(MeshError::Cancelled);
            }
            needs.push(Need { at, reach, size });
        }
    }
    Ok(needs)
}

/// Cut a triangle into patches of at most the given radius, each with its center and radius.
fn patches_of(v: [V3; 3], most: f64) -> impl Iterator<Item = ([V3; 3], V3, f64)> {
    let mut rest = vec![v];
    std::iter::from_fn(move || loop {
        let v = rest.pop()?;
        let c = scale(add(add(v[0], v[1]), v[2]), 1.0 / 3.0);
        let radius = v.iter().map(|&p| norm(sub(p, c))).fold(0.0, f64::max);
        if radius <= most {
            return Some((v, c, radius));
        }
        rest.extend(halves(v));
    })
}

/// A triangle cut in two at the middle of its longest edge.
fn halves(v: [V3; 3]) -> [[V3; 3]; 2] {
    let len2 = |i: usize| {
        let e = sub(v[(i + 1) % 3], v[i]);
        dot(e, e)
    };
    let i = (0..3).fold(0, |best, i| if len2(i) > len2(best) { i } else { best });
    let (a, b, c) = (v[i], v[(i + 1) % 3], v[(i + 2) % 3]);
    let m = scale(add(a, b), 0.5);
    [[a, m, c], [m, b, c]]
}
