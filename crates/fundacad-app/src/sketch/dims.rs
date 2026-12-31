//! The numbers a sketch shows and edits: entity dimensions (a rectangle's width and height, a circle's diameter) and
//! dimension constraints, each addressed by a path into the feature the inspector's number rows also use.

use std::collections::{HashMap, HashSet};

use fundacad_sketch::geom::rect_corners;
use fundacad_sketch::Entity;
use glam::DVec2;
use serde_json::{Map, Value};

use super::place::{self, PlaceAt};
use crate::i18n::{t, tr};

#[derive(Clone, Debug, PartialEq)]
pub struct Dim {
    /// `entities.<id>.width` or `constraints.<id>.value`, relative to the feature.
    pub key: String,
    pub label: String,
    pub value: f64,
    pub angle: bool,
    pub diameter: bool,
    /// A parameter name the entity field holds, the engine resolves it.
    pub expr: Option<String>,
    /// The constraint's index, for conflict colours.
    pub constraint: Option<usize>,
    pub driven: bool,
    /// The measured span and where the label sits, in sketch mm. A radius runs from the centre to the rim.
    pub from: DVec2,
    pub to: DVec2,
    pub anchor: DVec2,
    pub look: Look,
    /// The label's stored offset from its natural spot, sketch mm, and where the document keeps it.
    pub place: Option<DVec2>,
    pub place_at: Option<PlaceAt>,
}

/// How a dimension is drawn, FundaCAD 1's entityDims.ts shapes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    /// Witness lines out to a dimension line `normal` of the span.
    Linear {
        normal: DVec2,
    },
    /// A chord through the centre with the label above it.
    Diameter,
    Radius,
    /// A polygon's radius: a line from the centre out to a vertex, no arrowhead, the label on it.
    Spoke,
    /// An arc between the two lines round their crossing, `rays` picking the wedge as FundaCAD 1's angleWedge.ts.
    Angle {
        s1: [DVec2; 2],
        s2: [DVec2; 2],
        rays: Option<[i8; 2]>,
    },
}

fn d2(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// The shapes counted by type in drawing order, as FundaCAD 1's entityLabeller names them.
pub struct Names<'a>(HashMap<&'a str, (&'a str, usize)>);

impl<'a> Names<'a> {
    pub fn of(entities: &'a [Value]) -> Self {
        let mut counts: HashMap<&str, usize> = HashMap::new();
        let mut by_id = HashMap::with_capacity(entities.len());
        for e in entities {
            let ty = e.get("type").and_then(Value::as_str).unwrap_or_default();
            let n = counts.entry(ty).or_default();
            *n += 1;
            if let Some(id) = e.get("id").and_then(Value::as_str) {
                by_id.entry(id).or_insert((ty, *n));
            }
        }
        Names(by_id)
    }

    /// "Line 2", or the id where no shape has it.
    pub fn shape(&self, id: &str) -> String {
        self.0.get(id).map_or_else(|| id.to_string(), |(ty, n)| nth_name(ty, *n))
    }

    /// "Line 2", or "Rectangle 1 edge 3" for a rectangle edge operand, None for an id nothing answers to.
    pub fn label(&self, id: &str) -> Option<String> {
        let (base, k) = id.split_once('~').map_or((id, None), |(b, k)| (b, k.parse::<usize>().ok()));
        let name = self.0.contains_key(base).then(|| self.shape(base))?;
        Some(match k {
            Some(k) => tr!("sketch.name.edge", name = name, n = k + 1),
            None => name,
        })
    }

    fn line(&self, id: &str) -> String {
        match edge(id) {
            Some((r, k)) => tr!("sketch.name.edge", name = self.shape(r), n = k + 1),
            None => self.shape(id),
        }
    }
}

/// "Line 2" for the second shape of type `line`.
pub fn nth_name(ty: &str, n: usize) -> String {
    let mut kind = ty.chars();
    let name: String = kind.next().map_or(String::new(), |c| c.to_uppercase().chain(kind).collect());
    tr!("sketch.name.entity", kind = ty.to_string(), name = name, n = n)
}

pub fn shape_name(entities: &[Value], id: &str) -> String {
    Names::of(entities).shape(id)
}

fn of(label: &str, subject: String) -> String {
    tr!("sketch.name.of", label = t(label), subject = subject)
}

/// The base of a rectangle edge id, `r1~0` is edge 0 of `r1`.
pub(super) fn edge(id: &str) -> Option<(&str, usize)> {
    let (r, k) = id.split_once('~')?;
    Some((r, k.parse().ok()?))
}

pub(super) fn span_of(solved: &[Entity], line: &str) -> Option<(DVec2, DVec2)> {
    if let Some((r, k)) = edge(line) {
        let Entity::Rectangle { x, y, width, height, angle, .. } = solved.iter().find(|e| e.id() == r)? else {
            return None;
        };
        let c = rect_corners(*x, *y, *width, *height, *angle);
        let (a, b) = (c[k % 4], c[(k + 1) % 4]);
        return Some((d2(a.x, a.y), d2(b.x, b.y)));
    }
    let (a, b) = solved.iter().find(|e| e.id() == line)?.as_line_seg()?;
    Some((d2(a.x, a.y), d2(b.x, b.y)))
}

fn left_of(a: DVec2, b: DVec2) -> DVec2 {
    (b - a).normalize_or_zero().perp()
}

/// A rectangle side's normal, pointing away from the rectangle's centre.
fn outward(a: DVec2, b: DVec2, centre: DVec2) -> DVec2 {
    let n = left_of(a, b);
    if n.dot((a + b) / 2.0 - centre) < 0.0 {
        -n
    } else {
        n
    }
}

/// The label's spot `gap` mm off what it measures, before `annot::place` moves it clear of the badges.
pub fn anchor_of(look: Look, from: DVec2, to: DVec2, gap: f64) -> DVec2 {
    match look {
        Look::Linear { normal } => (from + to) / 2.0 + normal * (gap + rise(normal, from, to)),
        Look::Diameter => (from + to) / 2.0 + DVec2::Y * gap,
        Look::Radius | Look::Spoke => from + (to - from) * 0.6,
        Look::Angle { s1, s2, .. } => ((s1[0] + s1[1]) / 2.0 + (s2[0] + s2[1]) / 2.0) / 2.0,
    }
}

/// How far the ends of a horizontal or vertical distance lie off the middle across it, 0 for one along its span.
pub fn rise(normal: DVec2, from: DVec2, to: DVec2) -> f64 {
    (to - from).dot(normal).abs() / 2.0
}

/// What the drawing measures now, for a reference dimension whose stored number nothing holds.
fn measured(look: Look, from: DVec2, to: DVec2) -> f64 {
    match look {
        Look::Angle { s1, s2, rays } => super::annot::wedge_rays(s1, s2, rays).1.abs().to_degrees(),
        Look::Linear { normal } => (from - to).dot(normal.perp()),
        _ => from.distance(to),
    }
}

/// The two shapes a distance between shapes names and the span it measures.
fn pair_span<'a>(solved: &[Entity], c: &'a Value) -> Option<(&'a str, &'a str, DVec2, DVec2)> {
    let s = |k: &str| c.get(k).and_then(Value::as_str);
    let entity = |k: &str| solved.iter().find(|e| Some(e.id()) == s(k));
    let point = |k: &str, p: &str| {
        let q = entity(k)?.ref_point(c.get(p).and_then(Value::as_i64).unwrap_or(0))?;
        Some(d2(q.x, q.y))
    };
    let round = |k: &str| entity(k)?.as_round().map(|(q, r)| (d2(q.x, q.y), r));
    let foot = |p: DVec2| {
        let (a, b) = span_of(solved, s("line")?)?;
        let dir = (b - a).try_normalize()?;
        Some(a + dir * (p - a).dot(dir))
    };
    let toward = |a: DVec2, b: DVec2| (b - a).try_normalize().unwrap_or(DVec2::X);
    let (a, b, from, to) = match c.get("type").and_then(Value::as_str)? {
        "p2pDistance" | "hDistance" | "vDistance" => ("e1", "e2", point("e1", "p1")?, point("e2", "p2")?),
        "p2lDistance" => {
            let p = point("e", "p")?;
            ("e", "line", p, foot(p)?)
        }
        "c2lDistance" => {
            let (q, r) = round("circle")?;
            let f = foot(q)?;
            ("circle", "line", q + toward(q, f) * r, f)
        }
        "p2cDistance" => {
            let (p, (q, r)) = (point("e", "p")?, round("circle")?);
            ("e", "circle", p, q + toward(q, p) * r)
        }
        "c2cDistance" => {
            let ((p, r1), (q, r2)) = (round("c1")?, round("c2")?);
            let dir = toward(p, q);
            // One inside the other is measured where the rims come closest, past the inner one's centre.
            let (from, to) = if p.distance(q) >= (r1 - r2).abs() {
                (p + dir * r1, q - dir * r2)
            } else if r1 < r2 {
                (p - dir * r1, q - dir * r2)
            } else {
                (p + dir * r1, q + dir * r2)
            };
            ("c1", "c2", from, to)
        }
        "radialGap" => {
            let ((p, r1), (q, r2)) = (round("inner")?, round("outer")?);
            ("inner", "outer", p + DVec2::X * r1, q + DVec2::X * r2)
        }
        _ => return None,
    };
    Some((s(a)?, s(b)?, from, to))
}

const DIAGONAL: DVec2 = DVec2::new(std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2);

pub(super) fn line_name(entities: &[Value], line: &str) -> String {
    match edge(line) {
        Some((r, k)) => tr!("sketch.name.edge", name = shape_name(entities, r), n = k + 1),
        None => shape_name(entities, line),
    }
}

pub fn dims(
    entities: &[Value],
    constraints: &[Value],
    solved: &[Entity],
    params: &std::collections::HashMap<String, f64>,
    gap: f64,
) -> Vec<Dim> {
    let mut out = Vec::new();
    let s = |c: &Value, k: &str| c.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    let names = Names::of(entities);
    let mut covered: HashSet<String> = HashSet::new();
    let mut held: HashSet<String> = HashSet::new();
    for (i, c) in constraints.iter().enumerate() {
        let (Some(id), Some(value)) = (c.get("id").and_then(Value::as_str), c.get("value").and_then(Value::as_f64))
        else {
            continue;
        };
        let driven = c.get("driven").and_then(Value::as_bool).unwrap_or(false);
        let ty = s(c, "type");
        let mut place_at = None;
        let found = match ty.as_str() {
            "distance" => {
                let line = s(c, "line");
                let at = match edge(&line) {
                    Some((r, k)) => {
                        PlaceAt::Entity { id: r.into(), field: if k % 2 == 0 { "width" } else { "height" } }
                    }
                    None => PlaceAt::Entity { id: line.clone(), field: "length" },
                };
                if let PlaceAt::Entity { id, field } = &at {
                    covered.insert(format!("{id}.{field}"));
                }
                place_at = Some(at);
                span_of(solved, &line).map(|(a, b)| {
                    let look = Look::Linear { normal: left_of(a, b) };
                    (of("sketch.dim.length", names.line(&line)), a, b, look)
                })
            }
            // A radius stands beside the circle's own diameter, as FundaCAD 1 shows both, the diameter then driven.
            "diameter" | "radius" => {
                let e = if ty == "diameter" { s(c, "circle") } else { s(c, "e") };
                place_at = Some(match ty.as_str() {
                    "diameter" => PlaceAt::Entity { id: e.clone(), field: "diameter" },
                    _ => PlaceAt::Constraint { id: id.into() },
                });
                let word = if ty == "diameter" {
                    covered.insert(format!("{e}.diameter"));
                    "sketch.dim.diameter"
                } else {
                    if !driven {
                        held.insert(format!("{e}.diameter"));
                    }
                    "sketch.dim.radius"
                };
                solved.iter().find(|x| x.id() == e).and_then(Entity::as_round).map(|(c, r)| {
                    let c = d2(c.x, c.y);
                    let name = of(word, names.shape(&e));
                    match ty.as_str() {
                        "diameter" => (name, c - DVec2::X * r, c + DVec2::X * r, Look::Diameter),
                        _ => (name, c, c + DIAGONAL * r, Look::Radius),
                    }
                })
            }
            "angle" => {
                place_at = Some(PlaceAt::Constraint { id: id.into() });
                let (l1, l2) = (s(c, "l1"), s(c, "l2"));
                let rays = c.get("rays").and_then(Value::as_array).and_then(|r| {
                    let k = |i: usize| r.get(i).and_then(Value::as_i64).map(|v| if v < 0 { -1 } else { 1 });
                    Some([k(0)?, k(1)?])
                });
                span_of(solved, &l1).zip(span_of(solved, &l2)).map(|((a, a2), (b, b2))| {
                    (
                        tr!(
                            "sketch.name.between",
                            label = t("sketch.dim.angle"),
                            subjects = tr!("interference.pair", a = names.line(&l1), b = names.line(&l2))
                        ),
                        a,
                        b,
                        Look::Angle { s1: [a, a2], s2: [b, b2], rays },
                    )
                })
            }
            _ => pair_span(solved, c).map(|(a, b, from, to)| {
                place_at = Some(PlaceAt::Constraint { id: id.into() });
                let subjects = tr!("interference.pair", a = names.line(a), b = names.line(b));
                let (word, normal) = match ty.as_str() {
                    "hDistance" => ("sketch.constraint.hDistance", DVec2::Y),
                    "vDistance" => ("sketch.constraint.vDistance", DVec2::NEG_X),
                    _ => ("sketch.dim.distance", left_of(from, to)),
                };
                let label = tr!("sketch.name.between", label = t(word), subjects = subjects);
                (label, from, to, Look::Linear { normal })
            }),
        };
        if let Some((label, from, to, look)) = found {
            let angle = matches!(look, Look::Angle { .. });
            let value = if driven { measured(look, from, to) } else { value };
            let anchor = anchor_of(look, from, to, gap);
            let key = format!("constraints.{id}.value");
            let diameter = ty == "diameter";
            let place = place_at.as_ref().and_then(|at| place::read(entities, constraints, at));
            out.push(Dim {
                key,
                label,
                value,
                angle,
                diameter,
                expr: None,
                constraint: Some(i),
                driven,
                from,
                to,
                anchor,
                look,
                place,
                place_at,
            });
        }
    }
    let by_id: HashMap<&str, &Entity> = solved.iter().map(|x| (x.id(), x)).collect();
    for e in entities {
        let Some(id) = e.get("id").and_then(Value::as_str) else { continue };
        let r = by_id.get(id).copied();
        let mut push = |field: &'static str, label: String, value: f64, from: DVec2, to: DVec2, look: Look| {
            if covered.contains(&format!("{id}.{field}")) {
                return;
            }
            let stored = if field == "diameter" { "radius" } else { field };
            let expr = e.get(stored).and_then(Value::as_str).map(str::to_string);
            let key = format!("entities.{id}.{field}");
            let anchor = anchor_of(look, from, to, gap);
            let diameter = field == "diameter";
            let angle = matches!(look, Look::Angle { .. });
            let driven = held.contains(&format!("{id}.{field}"));
            let place_at = PlaceAt::Entity { id: id.into(), field };
            let place = place::on_entity(e, field);
            out.push(Dim {
                key,
                label,
                value,
                angle,
                diameter,
                expr,
                constraint: None,
                driven,
                from,
                to,
                anchor,
                look,
                place,
                place_at: Some(place_at),
            });
        };
        let num = |k: &str| super::field(e, k, params);
        let ty = e.get("type").and_then(Value::as_str);
        let other = Entity::Other { id: id.into() };
        let r = r.unwrap_or(&other);
        match r {
            // Polygons and slots never reach the solver, their numbers are read from the file, parameters resolved.
            Entity::Other { .. } if ty == Some("polygon") => {
                let (Some(x), Some(y), Some(rr)) = (num("x"), num("y"), num("radius")) else { continue };
                let c = d2(x, y);
                let tip = c + DVec2::from_angle(num("angle").unwrap_or(0.).to_radians()) * rr;
                push("radius", of("sketch.dim.radius", names.shape(id)), rr, c, tip, Look::Spoke);
            }
            Entity::Other { .. } if ty == Some("slot") => {
                let ([Some(x1), Some(y1), Some(x2), Some(y2)], Some(w)) =
                    (["x1", "y1", "x2", "y2"].map(num), num("width"))
                else {
                    continue;
                };
                let (a, b) = (d2(x1, y1), d2(x2, y2));
                let dir = (b - a).try_normalize().unwrap_or(DVec2::X);
                let perp = dir.perp();
                let name = names.shape(id);
                let along = Look::Linear { normal: perp };
                push("length", of("sketch.dim.length", name.clone()), a.distance(b), a, b, along);
                let (wa, wb) = (a + perp * w / 2., a - perp * w / 2.);
                push("width", of("sketch.dim.width", name), w, wa, wb, Look::Linear { normal: -dir });
            }
            Entity::Rectangle { x, y, width, height, angle, .. } => {
                let c = rect_corners(*x, *y, *width, *height, *angle).map(|p| d2(p.x, p.y));
                let (centre, name) = (d2(*x, *y), names.shape(id));
                let side = |a: DVec2, b: DVec2| Look::Linear { normal: outward(a, b, centre) };
                push("width", of("sketch.dim.width", name.clone()), *width, c[0], c[1], side(c[0], c[1]));
                push("height", of("sketch.dim.height", name), *height, c[0], c[3], side(c[0], c[3]));
            }
            Entity::Circle { x, y, radius, .. } => {
                let (a, b) = (d2(x - radius, *y), d2(x + radius, *y));
                let label = of("sketch.dim.diameter", names.shape(id));
                push("diameter", label, radius * 2.0, a, b, Look::Diameter);
            }
            Entity::Ellipse { rx, ry, angle, .. } => {
                let Some(o) = super::oval::Oval::of(r) else { continue };
                let (name, [first, second, ..]) = (names.shape(id), o.quadrants());
                push("rx", of("sketch.dim.firstRadius", name.clone()), *rx, o.c, first, Look::Spoke);
                push("ry", of("sketch.dim.secondRadius", name.clone()), *ry, o.c, second, Look::Spoke);
                if *angle != 0. {
                    let level = o.c + DVec2::X * *rx;
                    let look = Look::Angle { s1: [o.c, level], s2: [o.c, first], rays: Some([1, 1]) };
                    push("angle", of("sketch.dim.angle", name), *angle, level, first, look);
                }
            }
            Entity::Line { x1, y1, x2, y2, .. } if !is_construction(e) => {
                let (a, b) = (d2(*x1, *y1), d2(*x2, *y2));
                let label = of("sketch.dim.length", names.shape(id));
                push("length", label, a.distance(b), a, b, Look::Linear { normal: left_of(a, b) });
            }
            _ => {}
        }
    }
    out
}

fn is_construction(e: &Value) -> bool {
    e.get("construction").and_then(Value::as_bool) == Some(true)
}

/// The dimensions of a sketch feature as the document holds them, for the inspector's rows. A line's length is the
/// canvas's alone, the file keeps the line's ends, and a circle's diameter beside its radius constraint is too.
pub fn feature_dims(f: &Map<String, Value>, params: &std::collections::HashMap<String, f64>) -> Vec<Dim> {
    let list = |k: &str| f.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let (es, cs) = (list("entities"), list("constraints"));
    let solved = super::solve::resolve(&es, params);
    let radius_held = |key: &str| {
        let e = key.strip_prefix("entities.").and_then(|k| k.strip_suffix(".diameter"));
        e.is_some_and(|e| {
            cs.iter().any(|c| {
                c.get("type").and_then(Value::as_str) == Some("radius")
                    && c.get("e").and_then(Value::as_str) == Some(e)
                    && c.get("value").and_then(Value::as_f64).is_some()
            })
        })
    };
    dims(&es, &cs, &solved, params, 0.0)
        .into_iter()
        .filter(|d| !is_line_length(&d.key) && !radius_held(&d.key))
        .collect()
}

pub fn is_line_length(key: &str) -> bool {
    key.starts_with("entities.") && key.ends_with(".length")
}

/// A circle's `diameter`, which FC1 shows and edits while the file keeps `radius`: the stored radius, a number or a
/// parameter name, and the factor the row shows it by. None for a stored field.
pub fn virtual_field<'a>(f: &'a Map<String, Value>, key: &str) -> Option<(&'a Value, f64)> {
    let id = key.strip_prefix("entities.")?.strip_suffix(".diameter")?;
    let es = f.get("entities")?.as_array()?;
    let e = es.iter().find(|e| e.get("id").and_then(Value::as_str) == Some(id))?;
    Some((e.get("radius")?, 2.0))
}

/// Folds a written `diameter` back into the circle's `radius`.
pub fn fold_diameters(entities: &mut [Value]) {
    for e in entities {
        if let Some(d) = e.as_object_mut().and_then(|o| o.remove("diameter")) {
            if let Some(d) = d.as_f64() {
                e["radius"] = serde_json::json!(d / 2.0);
            }
        }
    }
}
