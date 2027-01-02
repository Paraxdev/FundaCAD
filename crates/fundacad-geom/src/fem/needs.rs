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
/// Facets make a round wall measure a little thinner than it is, so a cell stays this much below its size.
const MARGIN: f64 = 0.95;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ThinWalls {
    pub needs: Vec<Need>,
    /// About the elements the walls take alone, which tells a grid far too large before it is built.
    pub least: f64,
}

/// The lattice size, at most `h`, whose halves or quarters just carry a wall this thick. Cells come in halves only, so
/// a wall a little too thin for one would take eight times the elements it needs.
pub fn size_for(thickness: f64, h: f64) -> f64 {
    let fits = [2.0, 4.0].map(|cells| MARGIN * cells * WALL_SHARE * thickness);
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
        let mut rest = vec![tri.v];
        while let Some(v) = rest.pop() {
            let c = scale(add(add(v[0], v[1]), v[2]), 1.0 / 3.0);
            let radius = v.iter().map(|&p| norm(sub(p, c))).fold(0.0, f64::max);
            if radius > 0.5 * h {
                rest.extend(halves(v));
                continue;
            }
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
