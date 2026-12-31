//! The closed areas of finished sketches as the view draws them and a click finds them, FundaCAD 1's regionUnder.

#[cfg(test)]
#[path = "areas_tests.rs"]
mod tests;

use std::collections::HashMap;

use glam::{DVec2, DVec3, Vec3};
use serde_json::{Map, Value};

use fundacad_sketch::Entity;

use super::{regions, Editor, Plane};

#[derive(Clone, Debug, PartialEq)]
pub struct Area {
    pub sketch: String,
    pub plane: Plane,
    pub outline: Vec<DVec2>,
    pub holes: Vec<Vec<DVec2>>,
    /// The world point a feature stores for it, inside it and clear of its holes.
    pub point: [f64; 3],
}

impl Area {
    pub fn contains(&self, p: DVec2) -> bool {
        regions::contains(&self.outline, p) && !self.holes.iter().any(|h| regions::contains(h, p))
    }

    /// Whether the world point `p` of `sketch` lies in this area.
    pub fn holds(&self, sketch: &str, p: [f64; 3]) -> bool {
        let w = DVec3::from(p);
        sketch == self.sketch
            && (w - self.plane.origin).dot(self.plane.n).abs() < 1e-3
            && self.contains(self.plane.to_2d(w))
    }
}

/// A finished sketch as the view shows it: its strokes and its areas.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub sketch: String,
    pub plane: Plane,
    pub lines: Vec<(Vec<DVec2>, Ink)>,
    /// Point entities and the centres of circles and arcs, overlay.ts pointMarker.
    pub marks: Vec<(DVec2, Ink)>,
    pub areas: Vec<Area>,
}

/// How overlay.ts curveObjects draws an entity of a finished sketch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Plain,
    Construction,
    Projected,
    Stale,
}

fn centre(x: &Entity) -> Option<DVec2> {
    use fundacad_sketch::geom::{circumcenter, V};
    use fundacad_sketch::model::Curve;
    let arc = |x1: f64, y1: f64, x2: f64, y2: f64, mx: f64, my: f64| {
        circumcenter(V { x: x1, y: y1 }, V { x: mx, y: my }, V { x: x2, y: y2 }).map(|c| DVec2::new(c.x, c.y))
    };
    match x {
        Entity::Circle { x, y, .. }
        | Entity::Ellipse { x, y, .. }
        | Entity::Projected { curve: Curve::Circle { x, y, .. }, .. } => Some(DVec2::new(*x, *y)),
        Entity::Arc { x1, y1, x2, y2, mx, my, .. }
        | Entity::Projected { curve: Curve::Arc { x1, y1, x2, y2, mx, my }, .. } => arc(*x1, *y1, *x2, *y2, *mx, *my),
        _ => None,
    }
}

fn area(o: &[DVec2]) -> f64 {
    (0..o.len()).map(|i| o[(i + o.len() - 1) % o.len()].perp_dot(o[i])).sum::<f64>().abs() / 2.
}

/// Each outline nested in an even number of others is an area, the outlines directly inside it its holes.
pub fn of_outlines(sketch: &str, plane: Plane, outlines: &[Vec<DVec2>]) -> Vec<Area> {
    // From a point inside, not the vertices: cells of an arrangement share edges, whose points read either way.
    let inner: Vec<Option<DVec2>> = outlines.iter().map(|o| super::arrange::material_point(o, &[])).collect();
    let sizes: Vec<f64> = outlines.iter().map(|o| area(o)).collect();
    let within =
        |a: usize, b: usize| sizes[a] < sizes[b] && inner[a].is_some_and(|p| regions::contains(&outlines[b], p));
    let all = 0..outlines.len();
    let depths: Vec<usize> = all.clone().map(|a| all.clone().filter(|b| within(a, *b)).count()).collect();
    let mut out = Vec::new();
    for (i, o) in outlines.iter().enumerate() {
        let d = depths[i];
        if d % 2 == 1 {
            continue;
        }
        let holes: Vec<Vec<DVec2>> =
            all.clone().filter(|k| depths[*k] == d + 1 && within(*k, i)).map(|k| outlines[k].clone()).collect();
        let refs: Vec<&Vec<DVec2>> = holes.iter().collect();
        let Some(inner) = regions::inside(o, &refs) else { continue };
        let w = plane.to_3d(inner);
        let point = [w.x, w.y, w.z].map(|c| (c * 1e4).round() / 1e4 + 0.0);
        out.push(Area { sketch: sketch.to_string(), plane, outline: o.clone(), holes, point });
    }
    out
}

/// The sketches before the rollback marker and not suppressed, the hidden ones too when `all`, `open` left out, opened.
pub fn shown_editors<'a>(
    doc: &'a Map<String, Value>,
    all: bool,
    open: Option<&'a str>,
) -> impl Iterator<Item = Editor> + 'a {
    let features = doc.get("features").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let end = doc.get("rollback").and_then(Value::as_u64).map_or(features.len(), |r| (r as usize).min(features.len()));
    features[..end]
        .iter()
        .filter(|f| f.get("type").and_then(Value::as_str) == Some("sketch"))
        .filter_map(|f| f.get("id").and_then(Value::as_str))
        .filter(move |id| Some(*id) != open && !crate::items::suppressed(doc, id))
        .filter(move |id| all || crate::items::sketch_visible(doc, id))
        .filter_map(|id| Editor::open(doc, id))
}

/// The finished sketches `shown_editors` gives, as the view draws them.
pub fn shown(doc: &Map<String, Value>, all: bool, open: Option<&str>) -> Vec<Shown> {
    shown_cut(doc, all, open, &HashMap::new())
}

/// As `shown`, each sketch's areas cut again along the lines in `cuts` where the model under it ends.
pub fn shown_cut(
    doc: &Map<String, Value>,
    all: bool,
    open: Option<&str>,
    cuts: &HashMap<String, Vec<Vec<DVec2>>>,
) -> Vec<Shown> {
    shown_editors(doc, all, open)
        .map(|e| {
            let ink = |id: &str, projected: bool| match (projected, e.is_construction(id)) {
                (true, _) if e.is_stale(id) => Ink::Stale,
                (true, _) => Ink::Projected,
                (false, true) => Ink::Construction,
                (false, false) => Ink::Plain,
            };
            let mut lines = Vec::new();
            let mut marks = Vec::new();
            for x in &e.solved.entities {
                let ink = ink(x.id(), matches!(x, Entity::Projected { .. }));
                if let Some(pts) = super::loose::polyline(x).or_else(|| super::curves::pick_path(x)) {
                    lines.push((pts, ink));
                }
                if let Entity::Point { x, y, .. } = x {
                    marks.push((DVec2::new(*x, *y), ink));
                }
                marks.extend(centre(x).map(|c| (c, ink)));
            }
            for (id, mut p) in e.polygons() {
                p.extend(p.first().copied());
                lines.push((p, ink(&id, false)));
            }
            let arrangement = e.arrangement();
            let copies = &arrangement.copies;
            let copy_ink = |id: &str| if copies.construction.contains(id) { Ink::Construction } else { Ink::Plain };
            for x in &copies.entities {
                let ink = copy_ink(x.id());
                if let Some(pts) = super::loose::polyline(x).or_else(|| super::curves::pick_path(x)) {
                    lines.push((pts, ink));
                }
                if let Entity::Point { x, y, .. } = x {
                    marks.push((DVec2::new(*x, *y), ink));
                }
                marks.extend(centre(x).map(|c| (c, ink)));
            }
            for (id, p) in &copies.polygons {
                let mut p = p.clone();
                p.extend(p.first().copied());
                lines.push((p, copy_ink(id)));
            }
            let cut = cuts.get(&e.feature).map_or(&[][..], Vec::as_slice);
            let areas = of_outlines(&e.feature, e.plane, &e.regions_on(cut));
            Shown { sketch: e.feature.clone(), plane: e.plane, lines, marks, areas }
        })
        .collect()
}

/// The area a ray from `origin` along `dir` meets first.
pub fn under<'a>(areas: impl IntoIterator<Item = &'a Area>, origin: Vec3, dir: Vec3) -> Option<&'a Area> {
    areas
        .into_iter()
        .filter_map(|a| {
            let q = a.plane.hit(origin, dir)?;
            a.contains(q).then(|| ((a.plane.to_3d(q) - origin.as_dvec3()).length(), a))
        })
        .min_by(|x, y| x.0.total_cmp(&y.0))
        .map(|(_, a)| a)
}
