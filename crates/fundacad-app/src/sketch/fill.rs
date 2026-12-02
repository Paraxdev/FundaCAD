//! Triangles that fill a sketch area, its holes left open, for the view's depth tested profile fills.

#[cfg(test)]
#[path = "fill_tests.rs"]
mod tests;

use glam::DVec2;

/// The triangles covering `outline` less `holes`, empty for a ring that cannot be cut.
pub fn triangulate(outline: &[DVec2], holes: &[Vec<DVec2>]) -> Vec<[DVec2; 3]> {
    let rings: Vec<&[DVec2]> = std::iter::once(outline).chain(holes.iter().map(Vec::as_slice)).collect();
    let mut points: Vec<DVec2> = Vec::new();
    let mut starts = Vec::new();
    for (i, ring) in rings.iter().enumerate() {
        let ring = open(ring);
        if ring.len() < 3 {
            if i == 0 {
                return Vec::new();
            }
            continue;
        }
        if i > 0 {
            starts.push(points.len());
        }
        points.extend_from_slice(ring);
    }
    let flat: Vec<f64> = points.iter().flat_map(|p| [p.x, p.y]).collect();
    let Ok(index) = earcutr::earcut(&flat, &starts, 2) else { return Vec::new() };
    index.chunks_exact(3).map(|t| [points[t[0]], points[t[1]], points[t[2]]]).collect()
}

/// The ring without a last point that repeats its first.
fn open(ring: &[DVec2]) -> &[DVec2] {
    match ring {
        [first, .., last] if first.distance_squared(*last) < 1e-18 => &ring[..ring.len() - 1],
        _ => ring,
    }
}
