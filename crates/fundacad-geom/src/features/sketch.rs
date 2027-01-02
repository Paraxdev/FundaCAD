//! Sketches turned into located profiles and region cells, `_build_sketch` and the `_region_*` helpers of
//! sketch_build.py with `split_profile_cells` of face_footprint.py.

use std::collections::HashMap;
use std::f64::consts::PI;

use fundacad_core::schema::{FillRule, Num, ProjectedCurve, Real, SketchEntity, SketchFeature, SketchPattern, Text};
use opencascade::primitives::Shape;

use super::face_anchor::{face_anchor_plane, Placement};
use super::thin::{Curve, Piece};
use crate::builder::plane::{plane_of, PlaneRecord, PlaneRef};
use crate::builder::{py_g, Ctx, FResult, Fail, SketchEntry};
use crate::kernel::{self, BoolKind, Frame, Kind};

/// A sketch entity with its numbers resolved.
#[derive(Debug, Clone)]
enum Ent {
    Rect { w: f64, h: f64, x: f64, y: f64, angle: f64 },
    Circle { r: f64, x: f64, y: f64 },
    Ellipse { rx: f64, ry: f64, x: f64, y: f64, angle: f64 },
    Line { a: [f64; 2], b: [f64; 2] },
    Arc { a: [f64; 2], b: [f64; 2], m: [f64; 2] },
    Spline(Vec<[f64; 2]>),
    Bspline { poles: Vec<[f64; 2]>, degree: Option<f64>, closed: bool, knots: Option<Vec<f64>> },
    Point { x: f64, y: f64 },
    Polygon { x: f64, y: f64, r: f64, sides: f64, angle: f64 },
    Slot { a: [f64; 2], b: [f64; 2], w: f64 },
    Projected(ProjectedCurve),
    Text(Box<Text>),
    Other,
}

struct Item {
    id: Option<String>,
    construction: bool,
    ent: Ent,
}

fn resolve(ctx: &Ctx, e: &SketchEntity) -> FResult<Item> {
    let v = |n: &Num| ctx.val(n);
    let o = |n: &Option<Num>| ctx.val_or(n.as_ref(), 0.0);
    let (construction, ent) = match e {
        SketchEntity::Rectangle(r) => (
            r.construction,
            Ent::Rect { w: v(&r.width)?, h: v(&r.height)?, x: o(&r.x)?, y: o(&r.y)?, angle: o(&r.angle)? },
        ),
        SketchEntity::Circle(c) => (c.construction, Ent::Circle { r: v(&c.radius)?, x: o(&c.x)?, y: o(&c.y)? }),
        SketchEntity::Ellipse(c) => (
            c.construction,
            Ent::Ellipse { rx: v(&c.rx)?, ry: v(&c.ry)?, x: o(&c.x)?, y: o(&c.y)?, angle: o(&c.angle)? },
        ),
        SketchEntity::Line(l) => (l.construction, Ent::Line { a: [v(&l.x1)?, v(&l.y1)?], b: [v(&l.x2)?, v(&l.y2)?] }),
        SketchEntity::Arc(a) => (
            a.construction,
            Ent::Arc { a: [v(&a.x1)?, v(&a.y1)?], b: [v(&a.x2)?, v(&a.y2)?], m: [v(&a.mx)?, v(&a.my)?] },
        ),
        SketchEntity::Spline(s) => {
            let mut pts = Vec::with_capacity(s.points.len());
            for p in &s.points {
                pts.push([v(&p.x)?, v(&p.y)?]);
            }
            (s.construction, Ent::Spline(pts))
        }
        SketchEntity::Bspline(b) => {
            let mut poles = Vec::with_capacity(b.poles.len());
            for p in &b.poles {
                poles.push([v(&p.x)?, v(&p.y)?]);
            }
            (
                b.construction,
                Ent::Bspline {
                    poles,
                    degree: b.degree.as_ref().map(|d| d.get()),
                    closed: b.closed.unwrap_or(false),
                    knots: b.knots.as_ref().map(|k| k.iter().map(|x| x.get()).collect()),
                },
            )
        }
        SketchEntity::Point(p) => (p.construction, Ent::Point { x: v(&p.x)?, y: v(&p.y)? }),
        SketchEntity::Polygon(p) => (
            p.construction,
            Ent::Polygon { x: v(&p.x)?, y: v(&p.y)?, r: v(&p.radius)?, sides: v(&p.sides)?, angle: v(&p.angle)? },
        ),
        SketchEntity::Slot(s) => {
            (s.construction, Ent::Slot { a: [v(&s.x1)?, v(&s.y1)?], b: [v(&s.x2)?, v(&s.y2)?], w: v(&s.width)? })
        }
        SketchEntity::Projected(p) => (p.construction, Ent::Projected(p.curve.clone())),
        SketchEntity::Text(t) => (t.construction, Ent::Text(Box::new(t.clone()))),
        SketchEntity::Unknown(_) => (None, Ent::Other),
        SketchEntity::Invalid(inv) => {
            let raw_construction = inv.raw.get("construction").and_then(serde_json::Value::as_bool);
            if raw_construction == Some(true) {
                (Some(true), Ent::Other)
            } else if let Some(rest) = inv.error.strip_prefix("missing field `") {
                return Err(Fail::Missing(rest.split('`').next().unwrap_or("").to_owned()));
            } else {
                return Err(Fail::Internal("TypeError".into()));
            }
        }
    };
    Ok(Item { id: e.id().map(str::to_owned), construction: construction.unwrap_or(false), ent })
}

/// Python's `round()` to an integer: ties to even.
fn py_round(v: f64) -> i64 {
    #[allow(clippy::cast_possible_truncation)]
    let r = v.round_ties_even() as i64;
    r
}

/// `_rect_corners`: bl, br, tr, tl about the rectangle's own centre.
fn rect_corners(w: f64, h: f64, x: f64, y: f64, angle: f64) -> [[f64; 2]; 4] {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let local = [[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]];
    let a = angle.to_radians();
    if a == 0.0 {
        return local.map(|[lx, ly]| [x + lx, y + ly]);
    }
    let (c, s) = (a.cos(), a.sin());
    local.map(|[lx, ly]| [x + lx * c - ly * s, y + lx * s + ly * c])
}

/// `translated` in src/sketch/pattern.ts.
fn translate(ctx: &Ctx, e: &Item, dx: f64, dy: f64, id: String) -> FResult<Item> {
    let ent = match &e.ent {
        Ent::Text(t) => {
            let o = |v: &Option<Num>| ctx.val_or(v.as_ref(), 0.0);
            Ent::Text(Box::new(fundacad_core::schema::Text {
                x: Some(Num::from(o(&t.x)? + dx)),
                y: Some(Num::from(o(&t.y)? + dy)),
                ..(**t).clone()
            }))
        }
        Ent::Line { a, b } => Ent::Line { a: [a[0] + dx, a[1] + dy], b: [b[0] + dx, b[1] + dy] },
        Ent::Rect { w, h, x, y, angle } => Ent::Rect { w: *w, h: *h, x: x + dx, y: y + dy, angle: *angle },
        Ent::Circle { r, x, y } => Ent::Circle { r: *r, x: x + dx, y: y + dy },
        Ent::Ellipse { rx, ry, x, y, angle } => Ent::Ellipse { rx: *rx, ry: *ry, x: x + dx, y: y + dy, angle: *angle },
        Ent::Arc { a, b, m } => {
            Ent::Arc { a: [a[0] + dx, a[1] + dy], b: [b[0] + dx, b[1] + dy], m: [m[0] + dx, m[1] + dy] }
        }
        Ent::Spline(p) => Ent::Spline(p.iter().map(|q| [q[0] + dx, q[1] + dy]).collect()),
        Ent::Bspline { poles, degree, closed, knots } => Ent::Bspline {
            poles: poles.iter().map(|q| [q[0] + dx, q[1] + dy]).collect(),
            degree: *degree,
            closed: *closed,
            knots: knots.clone(),
        },
        Ent::Point { x, y } => Ent::Point { x: x + dx, y: y + dy },
        Ent::Polygon { x, y, r, sides, angle } => {
            Ent::Polygon { x: x + dx, y: y + dy, r: *r, sides: *sides, angle: *angle }
        }
        Ent::Slot { a, b, w } => Ent::Slot { a: [a[0] + dx, a[1] + dy], b: [b[0] + dx, b[1] + dy], w: *w },
        _ => return Err(Fail::Missing("x".into())),
    };
    Ok(Item { id: Some(id), construction: e.construction, ent })
}

/// `rotated` in src/sketch/pattern.ts, a rectangle becomes four lines.
fn rotate(ctx: &Ctx, e: &Item, cx: f64, cy: f64, ang: f64, id: &str) -> FResult<Vec<Item>> {
    let (co, si) = (ang.cos(), ang.sin());
    let rot = |x: f64, y: f64| {
        let (ddx, ddy) = (x - cx, y - cy);
        [cx + ddx * co - ddy * si, cy + ddx * si + ddy * co]
    };
    let one = |ent: Ent| Ok(vec![Item { id: Some(id.to_owned()), construction: e.construction, ent }]);
    match &e.ent {
        Ent::Circle { r, x, y } => {
            let p = rot(*x, *y);
            one(Ent::Circle { r: *r, x: p[0], y: p[1] })
        }
        Ent::Ellipse { rx, ry, x, y, angle } => {
            let p = rot(*x, *y);
            one(Ent::Ellipse { rx: *rx, ry: *ry, x: p[0], y: p[1], angle: angle + ang.to_degrees() })
        }
        Ent::Point { x, y } => {
            let p = rot(*x, *y);
            one(Ent::Point { x: p[0], y: p[1] })
        }
        Ent::Polygon { x, y, r, sides, angle } => {
            let p = rot(*x, *y);
            one(Ent::Polygon { x: p[0], y: p[1], r: *r, sides: *sides, angle: angle + ang.to_degrees() })
        }
        Ent::Slot { a, b, w } => one(Ent::Slot { a: rot(a[0], a[1]), b: rot(b[0], b[1]), w: *w }),
        Ent::Text(t) => {
            let o = |v: &Option<Num>| ctx.val_or(v.as_ref(), 0.0);
            let p = rot(o(&t.x)?, o(&t.y)?);
            one(Ent::Text(Box::new(fundacad_core::schema::Text {
                x: Some(Num::from(p[0])),
                y: Some(Num::from(p[1])),
                angle: Some(Num::from(o(&t.angle)? + ang.to_degrees())),
                ..(**t).clone()
            })))
        }
        Ent::Line { a, b } => one(Ent::Line { a: rot(a[0], a[1]), b: rot(b[0], b[1]) }),
        Ent::Arc { a, b, m } => one(Ent::Arc { a: rot(a[0], a[1]), b: rot(b[0], b[1]), m: rot(m[0], m[1]) }),
        Ent::Spline(p) => one(Ent::Spline(p.iter().map(|q| rot(q[0], q[1])).collect())),
        Ent::Bspline { poles, degree, closed, knots } => one(Ent::Bspline {
            poles: poles.iter().map(|q| rot(q[0], q[1])).collect(),
            degree: *degree,
            closed: *closed,
            knots: knots.clone(),
        }),
        Ent::Rect { w, h, x, y, angle } => {
            let c = rect_corners(*w, *h, *x, *y, *angle).map(|p| rot(p[0], p[1]));
            Ok((0..4)
                .map(|i| Item {
                    id: Some(format!("{id}.{i}")),
                    construction: e.construction,
                    ent: Ent::Line { a: c[i], b: c[(i + 1) % 4] },
                })
                .collect())
        }
        _ => Err(Fail::Missing("width".into())),
    }
}

fn hexagon_lines(cx: f64, cy: f64, r: f64, id: &str) -> Vec<Item> {
    let v: Vec<[f64; 2]> = (0..6)
        .map(|k| {
            let a = PI / 6.0 + f64::from(k) * PI / 3.0;
            [cx + r * a.cos(), cy + r * a.sin()]
        })
        .collect();
    (0..6)
        .map(|k| Item {
            id: Some(format!("{id}.{k}")),
            construction: false,
            ent: Ent::Line { a: v[k], b: v[(k + 1) % 6] },
        })
        .collect()
}

/// More copies than this are refused, a mistyped count would hold the build until the memory runs out.
const MOST_COPIES: f64 = 100_000.0;

fn refuse_too_many(copies: f64) -> FResult<()> {
    if copies > MOST_COPIES {
        return Err(Fail::msg(format!(
            "the pattern would make {copies:.0} copies, it takes at most {MOST_COPIES:.0}: lower its count"
        )));
    }
    Ok(())
}

/// The steps of a ring's copies, the other side after when `symmetric`, none on a turn already taken. The app's
/// ring_steps matches.
#[allow(clippy::cast_precision_loss, clippy::cast_sign_loss, clippy::cast_possible_truncation)]
fn ring_steps(count: i64, deg: f64, symmetric: bool) -> Vec<i64> {
    let on = |d: i64| {
        let d = (d as f64 * deg).rem_euclid(360.0);
        d < 1e-6 || d > 360.0 - 1e-6
    };
    let turns: Vec<i64> = (1..2 * count).filter(|d| on(*d)).collect();
    let mut kept = vec![false; 2 * count.max(0) as usize];
    let mut steps: Vec<i64> = Vec::new();
    for k in (1..count).chain(if symmetric { 1 - count..0 } else { 0..0 }.rev()) {
        let taken = if turns.len() < steps.len() {
            turns.iter().flat_map(|d| [k - d, k + d]).any(|j| j.abs() < count && kept[(j + count) as usize])
        } else {
            steps.iter().any(|&j| on(k - j))
        };
        if !on(k) && !taken {
            kept[(k + count) as usize] = true;
            steps.push(k);
        }
    }
    steps
}

/// `_expand_pattern`: derived entities with ids `<pattern id>#<n>`.
#[allow(clippy::cast_precision_loss)]
fn expand_pattern(
    ctx: &Ctx,
    pat: &SketchPattern,
    by_id: &HashMap<String, usize>,
    items: &[Item],
) -> FResult<Vec<Item>> {
    let mut out = Vec::new();
    let mut counter = 0usize;
    let pid = pat.raw().and_then(|r| r.get("id")).and_then(serde_json::Value::as_str).map(str::to_owned);
    let mut did = |base: &str| {
        counter += 1;
        format!("{base}#{}", counter - 1)
    };
    let v = |n: &Num| ctx.val(n);
    let sources = |ids: &[String]| -> Vec<&Item> {
        ids.iter()
            .filter_map(|s| by_id.get(s).map(|&i| &items[i]))
            .filter(|it| !matches!(it.ent, Ent::Projected(_)))
            .collect()
    };
    match pat {
        SketchPattern::PatternRect(p) => {
            let (cx, cy) = (py_round(v(&p.count_x)?).max(1), py_round(v(&p.count_y)?).max(1));
            let (sx, sy) = (v(&p.spacing_x)?, v(&p.spacing_y)?);
            let ang = ctx.val_or(p.angle.as_ref(), 0.0)?.to_radians();
            let (co, si) = (ang.cos(), ang.sin());
            let srcs = sources(&p.sources);
            // Symmetric repeats the copies on the other side of the sources too.
            let sides = if p.symmetric == Some(true) { 2.0 } else { 1.0 };
            refuse_too_many(sides * cx as f64 * sides * cy as f64 * srcs.len().max(1) as f64)?;
            let back = |n: i64| if p.symmetric == Some(true) { 1 - n } else { 0 };
            for i in back(cx)..cx {
                for j in back(cy)..cy {
                    if i == 0 && j == 0 {
                        continue;
                    }
                    #[allow(clippy::cast_precision_loss)]
                    let (mut dx, mut dy) = (i as f64 * sx, j as f64 * sy);
                    if ang != 0.0 {
                        (dx, dy) = (dx * co - dy * si, dx * si + dy * co);
                    }
                    for s in &srcs {
                        let id = did(&p.id);
                        out.push(translate(ctx, s, dx, dy, id)?);
                    }
                }
            }
        }
        SketchPattern::PatternCircular(p) => {
            let count = py_round(v(&p.count)?).max(1);
            let total = v(&p.angle)?;
            let full = total != 0.0 && (total.abs() - 360.0).abs() < 1e-6;
            #[allow(clippy::cast_precision_loss)]
            let step = if full { total / count as f64 } else { total / (count - 1).max(1) as f64 }.to_radians();
            let (cx, cy) = (v(&p.cx)?, v(&p.cy)?);
            let srcs = sources(&p.sources);
            let symmetric = p.symmetric == Some(true) && !full;
            refuse_too_many(if symmetric { 2.0 } else { 1.0 } * count as f64 * srcs.len().max(1) as f64)?;
            for k in ring_steps(count, step.to_degrees(), symmetric) {
                for s in &srcs {
                    let id = did(&p.id);
                    #[allow(clippy::cast_precision_loss)]
                    out.extend(rotate(ctx, s, cx, cy, k as f64 * step, &id)?);
                }
            }
        }
        SketchPattern::BoltCircle(p) => {
            let count = py_round(v(&p.count)?).max(1);
            refuse_too_many(count as f64)?;
            let (r, rad) = (v(&p.bcd)? / 2.0, v(&p.diameter)? / 2.0);
            let (cx, cy) = (v(&p.cx)?, v(&p.cy)?);
            for k in 0..count {
                #[allow(clippy::cast_precision_loss)]
                let a = (k as f64 / count as f64) * 2.0 * PI;
                let id = did(&p.id);
                out.push(Item {
                    id: Some(id),
                    construction: false,
                    ent: Ent::Circle { r: rad, x: cx + r * a.cos(), y: cy + r * a.sin() },
                });
            }
        }
        SketchPattern::GridHoles(p) => {
            let (nx, ny) = (py_round(v(&p.count_x)?).max(1), py_round(v(&p.count_y)?).max(1));
            refuse_too_many(nx as f64 * ny as f64)?;
            let (sx, sy, rad) = (v(&p.spacing_x)?, v(&p.spacing_y)?, v(&p.diameter)? / 2.0);
            let (cx, cy) = (v(&p.cx)?, v(&p.cy)?);
            for i in 0..nx {
                for j in 0..ny {
                    let id = did(&p.id);
                    #[allow(clippy::cast_precision_loss)]
                    let (x, y) =
                        (cx + (i as f64 - (nx - 1) as f64 / 2.0) * sx, cy + (j as f64 - (ny - 1) as f64 / 2.0) * sy);
                    out.push(Item { id: Some(id), construction: false, ent: Ent::Circle { r: rad, x, y } });
                }
            }
        }
        SketchPattern::HexHoles(p) | SketchPattern::Honeycomb(p) => {
            let honeycomb = matches!(pat, SketchPattern::Honeycomb(_));
            let rings = py_round(v(&p.rings)?).max(0);
            refuse_too_many(3.0 * rings as f64 * (rings as f64 + 1.0) + 1.0)?;
            let (s, rad) = (v(&p.spacing)?, v(&p.diameter)? / 2.0);
            let (cx, cy) = (v(&p.cx)?, v(&p.cy)?);
            let h = s * 3f64.sqrt() / 2.0;
            for q in -rings..=rings {
                for rr in (-rings).max(-q - rings)..=rings.min(-q + rings) {
                    let id = did(&p.id);
                    #[allow(clippy::cast_precision_loss)]
                    let (x, y) = (cx + s * (q as f64 + rr as f64 / 2.0), cy + h * rr as f64);
                    if honeycomb {
                        out.extend(hexagon_lines(x, y, rad, &id));
                    } else {
                        out.push(Item { id: Some(id), construction: false, ent: Ent::Circle { r: rad, x, y } });
                    }
                }
            }
        }
        SketchPattern::Unknown(_) | SketchPattern::Invalid(_) => {
            let _ = pid;
        }
    }
    Ok(out)
}

/// `_entity_edges`: the entity's boundary, local to the sketch's XY.
fn entity_edges(e: &Ent) -> FResult<Vec<Shape>> {
    Ok(match e {
        Ent::Line { a, b } => vec![kernel::edge_line(*a, *b)?],
        Ent::Arc { a, b, m } => vec![kernel::edge_arc3(*a, *m, *b)?],
        Ent::Circle { r, x, y } => vec![kernel::edge_circle([*x, *y], *r)?],
        Ent::Ellipse { rx, ry, x, y, angle } => vec![kernel::edge_ellipse([*x, *y], *rx, *ry, *angle)?],
        Ent::Spline(pts) => {
            if pts.len() >= 2 {
                vec![kernel::edge_spline(pts)?]
            } else {
                Vec::new()
            }
        }
        Ent::Bspline { poles, degree, closed, knots } => {
            if poles.len() >= if *closed { 3 } else { 2 } {
                vec![kernel::edge_bspline(poles, *degree, *closed, knots.as_deref())?]
            } else {
                Vec::new()
            }
        }
        Ent::Rect { w, h, x, y, angle } => {
            let c = rect_corners(*w, *h, *x, *y, *angle);
            (0..4).map(|k| kernel::edge_line(c[k], c[(k + 1) % 4])).collect::<Result<_, _>>()?
        }
        Ent::Polygon { x, y, r, sides, angle } => {
            let n = py_round(*sides).max(3);
            let ang = angle.to_radians();
            #[allow(clippy::cast_precision_loss)]
            let pts: Vec<[f64; 2]> = (0..n)
                .map(|i| {
                    let t = ang + i as f64 / n as f64 * 2.0 * PI;
                    [x + t.cos() * r, y + t.sin() * r]
                })
                .collect();
            let n = pts.len();
            (0..n).map(|i| kernel::edge_line(pts[i], pts[(i + 1) % n])).collect::<Result<_, _>>()?
        }
        Ent::Slot { a, b, w } => {
            let (ax, ay, bx, by) = (a[0], a[1], b[0], b[1]);
            let w = w / 2.0;
            let (mut dx, mut dy) = (bx - ax, by - ay);
            let mut l = dx.hypot(dy);
            if l == 0.0 {
                l = 1.0;
            }
            dx /= l;
            dy /= l;
            let (nx, ny) = (-dy * w, dx * w);
            let (a1, a2) = ([ax + nx, ay + ny], [ax - nx, ay - ny]);
            let (b1, b2) = ([bx + nx, by + ny], [bx - nx, by - ny]);
            let a_tip = [ax - dx * w, ay - dy * w];
            let b_tip = [bx + dx * w, by + dy * w];
            vec![
                kernel::edge_line(a1, b1)?,
                kernel::edge_arc3(b1, b_tip, b2)?,
                kernel::edge_line(b2, a2)?,
                kernel::edge_arc3(a2, a_tip, a1)?,
            ]
        }
        Ent::Projected(cv) => match cv {
            ProjectedCurve::Line(l) => {
                let (x1, y1, x2, y2) = (l.x1.get(), l.y1.get(), l.x2.get(), l.y2.get());
                if (x2 - x1).hypot(y2 - y1) <= 1e-9 {
                    Vec::new()
                } else {
                    vec![kernel::edge_line([x1, y1], [x2, y2])?]
                }
            }
            ProjectedCurve::Circle(c) => {
                vec![kernel::edge_circle([c.x.get(), c.y.get()], c.r.get())?]
            }
            ProjectedCurve::Arc(a) => {
                vec![kernel::edge_arc3([a.x1.get(), a.y1.get()], [a.mx.get(), a.my.get()], [a.x2.get(), a.y2.get()])?]
            }
            ProjectedCurve::Poly(p) => {
                let pts: Vec<[f64; 2]> = p.pts.iter().map(|q| [q[0].get(), q[1].get()]).collect();
                let mut dedup: Vec<[f64; 2]> = Vec::new();
                for (i, q) in pts.iter().enumerate() {
                    if i == 0 || (q[0] - pts[i - 1][0]).hypot(q[1] - pts[i - 1][1]) > 1e-9 {
                        dedup.push(*q);
                    }
                }
                if dedup.len() < 2 {
                    Vec::new()
                } else {
                    dedup.windows(2).map(|w| kernel::edge_line(w[0], w[1])).collect::<Result<_, _>>()?
                }
            }
            _ => Vec::new(),
        },
        Ent::Point { .. } | Ent::Text(_) | Ent::Other => Vec::new(),
    })
}

fn polygon_points(x: f64, y: f64, r: f64, sides: f64, angle: f64) -> Vec<[f64; 2]> {
    let n = py_round(sides).max(3);
    let ang = angle.to_radians();
    #[allow(clippy::cast_precision_loss)]
    (0..n)
        .map(|i| {
            let t = ang + i as f64 / n as f64 * 2.0 * PI;
            [x + t.cos() * r, y + t.sin() * r]
        })
        .collect()
}

/// The stretches a thin wall follows along a curve, None for what is no curve.
fn thin_pieces(e: &Ent) -> Option<Result<Vec<Piece>, &'static str>> {
    let closed = |pts: &[[f64; 2]]| -> Vec<Piece> {
        (0..pts.len()).map(|k| Piece::Seg { a: pts[k], b: pts[(k + 1) % pts.len()] }).collect()
    };
    Some(Ok(match e {
        Ent::Line { a, b } => vec![Piece::Seg { a: *a, b: *b }],
        Ent::Arc { a, b, m } => vec![Piece::Arc { a: *a, m: *m, b: *b }],
        Ent::Circle { r, x, y } => vec![Piece::Circle { c: [*x, *y], r: *r }],
        Ent::Rect { w, h, x, y, angle } => closed(&rect_corners(*w, *h, *x, *y, *angle)),
        Ent::Polygon { x, y, r, sides, angle } => closed(&polygon_points(*x, *y, *r, *sides, *angle)),
        Ent::Slot { a, b, w } => {
            let w = w / 2.0;
            let (mut dx, mut dy) = (b[0] - a[0], b[1] - a[1]);
            let l = dx.hypot(dy);
            let l = if l == 0.0 { 1.0 } else { l };
            dx /= l;
            dy /= l;
            let (nx, ny) = (-dy * w, dx * w);
            let (a1, a2) = ([a[0] + nx, a[1] + ny], [a[0] - nx, a[1] - ny]);
            let (b1, b2) = ([b[0] + nx, b[1] + ny], [b[0] - nx, b[1] - ny]);
            vec![
                Piece::Seg { a: a1, b: b1 },
                Piece::Arc { a: b1, m: [b[0] + dx * w, b[1] + dy * w], b: b2 },
                Piece::Seg { a: b2, b: a2 },
                Piece::Arc { a: a2, m: [a[0] - dx * w, a[1] - dy * w], b: a1 },
            ]
        }
        Ent::Projected(ProjectedCurve::Line(l)) => {
            vec![Piece::Seg { a: [l.x1.get(), l.y1.get()], b: [l.x2.get(), l.y2.get()] }]
        }
        Ent::Projected(ProjectedCurve::Circle(c)) => vec![Piece::Circle { c: [c.x.get(), c.y.get()], r: c.r.get() }],
        Ent::Projected(ProjectedCurve::Arc(a)) => {
            vec![Piece::Arc { a: [a.x1.get(), a.y1.get()], m: [a.mx.get(), a.my.get()], b: [a.x2.get(), a.y2.get()] }]
        }
        Ent::Projected(ProjectedCurve::Poly(p)) => p
            .pts
            .windows(2)
            .map(|w| Piece::Seg { a: [w[0][0].get(), w[0][1].get()], b: [w[1][0].get(), w[1][1].get()] })
            .collect(),
        Ent::Projected(_) => return Some(Err("projected curve")),
        Ent::Ellipse { .. } => return Some(Err("ellipse")),
        Ent::Spline(_) | Ent::Bspline { .. } => return Some(Err("spline")),
        Ent::Point { .. } | Ent::Text(_) | Ent::Other => return None,
    }))
}

/// `_entity_edge`: the one edge of a line, arc, circle or spline a text follows.
fn path_edge(e: &Ent) -> Option<Shape> {
    match e {
        Ent::Line { .. } | Ent::Arc { .. } | Ent::Circle { .. } | Ent::Spline(_) | Ent::Bspline { .. } => {
            entity_edges(e).ok()?.into_iter().next()
        }
        _ => None,
    }
}

/// `_entity_edge` over an entity the frontend already resolved to numbers.
pub fn path_edge_json(e: &serde_json::Value) -> Option<Shape> {
    let n = |k: &str| e.get(k).map(|v| crate::text::num_or_zero(Some(v)));
    let o = |k: &str| crate::text::num_or_zero(e.get(k));
    let ent = match e.get("type").and_then(serde_json::Value::as_str)? {
        "line" => Ent::Line { a: [n("x1")?, n("y1")?], b: [n("x2")?, n("y2")?] },
        "arc" => Ent::Arc { a: [n("x1")?, n("y1")?], b: [n("x2")?, n("y2")?], m: [n("mx")?, n("my")?] },
        "circle" => Ent::Circle { r: n("radius")?, x: o("x"), y: o("y") },
        "spline" => Ent::Spline(
            e.get("points")
                .and_then(serde_json::Value::as_array)
                .map(|pts| {
                    pts.iter()
                        .map(|p| {
                            Some([
                                p.get("x").map(|v| crate::text::num_or_zero(Some(v)))?,
                                p.get("y").map(|v| crate::text::num_or_zero(Some(v)))?,
                            ])
                        })
                        .collect::<Option<Vec<_>>>()
                })
                .unwrap_or(Some(Vec::new()))?,
        ),
        "bspline" => Ent::Bspline {
            poles: e
                .get("poles")
                .and_then(serde_json::Value::as_array)
                .map(|pts| {
                    pts.iter()
                        .map(|p| Some([crate::text::num_or_zero(p.get("x")), crate::text::num_or_zero(p.get("y"))]))
                        .collect::<Option<Vec<_>>>()
                })
                .unwrap_or(Some(Vec::new()))?,
            degree: e.get("degree").and_then(serde_json::Value::as_f64),
            closed: e.get("closed").and_then(serde_json::Value::as_bool).unwrap_or(false),
            knots: e
                .get("knots")
                .and_then(serde_json::Value::as_array)
                .map(|k| k.iter().filter_map(serde_json::Value::as_f64).collect()),
        },
        _ => return None,
    };
    path_edge(&ent)
}

/// `_text_faces`: best effort, a text that cannot be drawn gives no faces.
fn text_faces(ctx: &Ctx, t: &fundacad_core::schema::Text, path: Option<&Shape>) -> Vec<Shape> {
    let spec = || -> FResult<crate::text::TextSpec> {
        let o = |n: &Option<Num>| ctx.val_or(n.as_ref(), 0.0);
        Ok(crate::text::TextSpec {
            text: t.text.clone(),
            size: ctx.val(&t.height)?,
            font: t.font.clone().filter(|f| !f.is_empty()),
            aspect: crate::text::fonts::Aspect::from_style(t.style.as_ref().map_or("regular", |s| s.as_str())),
            align: match t.align.as_ref().map(|a| a.as_str()) {
                Some("center") => crate::text::HAlign::Center,
                Some("right") => crate::text::HAlign::Right,
                _ => crate::text::HAlign::Left,
            },
            rotation: o(&t.angle)?,
            x: o(&t.x)?,
            y: o(&t.y)?,
            position_on_path: o(&t.position_on_path)?,
            box_width: t.box_width.as_ref().map(|b| ctx.val(b)).transpose()?,
        })
    };
    if t.text.trim().is_empty() {
        return Vec::new();
    }
    let Ok(spec) = spec() else {
        return Vec::new();
    };
    let placed = crate::text::glyphs(&spec, path.map(|edge| crate::text::TextPath { edge }).as_ref());
    crate::text::build_faces(&placed)
}

/// A face bounded by one closed edge, build123d `Face(Wire.make_circle(r))`.
fn face_of_loop(edge: &Shape) -> FResult<Shape> {
    let wire = kernel::wire_from_edge(edge)?;
    Ok(kernel::face_from_wire(&wire)?)
}

/// `_faces_from_edges`: closed loops as faces turned to face +Z, and the edges that join into none.
fn faces_from_edges(edges: &[Shape]) -> (Vec<Shape>, Vec<Shape>) {
    let Ok(wires) = kernel::wires_from_edges(edges, 1e-9) else {
        return (Vec::new(), edges.to_vec());
    };
    let (mut out, mut open) = (Vec::new(), Vec::new());
    for w in wires {
        let face = if kernel::wire_closed(&w) { kernel::face_from_wire(&w).ok() } else { None };
        let Some(face) = face else {
            open.extend(kernel::subshapes(&w, Kind::Edge));
            continue;
        };
        let up = match kernel::face_normal_mid(&face) {
            Some(n) if n[2] < 0.0 => kernel::reversed(&face),
            _ => face,
        };
        out.push(up);
    }
    (out, open)
}

/// The arrangement cells whose count of outlines around them passes `keep`.
fn cells_by_depth(cells: &[Shape], outlines: &[Shape], edges: &[Shape], keep: fn(usize) -> bool) -> Vec<Shape> {
    let boxes: Vec<Option<[f64; 6]>> = outlines.iter().map(kernel::bbox).collect();
    let margin = 1e-6 * kernel::bbox_diagonal(&kernel::compound(edges)).max(1.0);
    let mut kept = Vec::new();
    for cell in cells.iter().flat_map(|c| kernel::subshapes(c, Kind::Face)) {
        // No edge enters a cell, so the nearest one to a point inside it is on its own boundary.
        let rim = kernel::compound(&kernel::subshapes(&cell, Kind::Edge));
        let clear = |x: f64, y: f64| kernel::distance_to_point(&rim, [x, y, 0.0]).is_some_and(|d| d > margin);
        let good = |x: f64, y: f64| kernel::face_contains(&cell, [x, y, 0.0], 1e-7);
        let found = [(3, 32), (7, 100), (15, 400)]
            .into_iter()
            .find_map(|(lines, steps)| inside_point_grid(&cell, good, &clear, lines, steps));
        let Some([x, y]) = found else {
            continue;
        };
        let depth = outlines
            .iter()
            .zip(&boxes)
            .filter(|(o, b)| {
                b.is_some_and(|b| x >= b[0] - 1e-7 && x <= b[3] + 1e-7 && y >= b[1] - 1e-7 && y <= b[4] + 1e-7)
                    && kernel::face_contains(o, [x, y, 0.0], 1e-7)
            })
            .count();
        if keep(depth) {
            kept.push(cell);
        }
    }
    kept
}

fn fuse_all(faces: &[Shape]) -> FResult<Shape> {
    match faces {
        [] => Err(Fail::Internal("ValueError".into())),
        [one] => Ok(one.clone()),
        [first, rest @ ..] => {
            let tools: Vec<&Shape> = rest.iter().collect();
            Ok(kernel::boolean_op(first, &tools, BoolKind::Fuse)?)
        }
    }
}

/// `_build_sketch`.
struct Parts {
    items: Vec<Item>,
    faces: Vec<Shape>,
    edges: Vec<Shape>,
    all_edges: Vec<Shape>,
    edge_of: Vec<Option<String>>,
    text_local: Vec<Shape>,
    curves: Vec<Curve>,
}

/// The sketch's resolved curves in its own XY, patterns expanded and construction left out.
fn parts(ctx: &Ctx, f: &SketchFeature) -> FResult<Parts> {
    let mut items: Vec<Item> = Vec::with_capacity(f.entities.len());
    for e in &f.entities {
        items.push(resolve(ctx, e)?);
    }
    if let Some(patterns) = &f.patterns {
        let by_id: HashMap<String, usize> = items
            .iter()
            .enumerate()
            .filter_map(|(i, it)| it.id.clone().filter(|s| !s.is_empty()).map(|id| (id, i)))
            .collect();
        let mut derived = Vec::new();
        for pat in patterns {
            derived.extend(expand_pattern(ctx, pat, &by_id, &items)?);
        }
        items.extend(derived);
    }

    let mut faces: Vec<Shape> = Vec::new();
    let mut edges: Vec<Shape> = Vec::new();
    let mut all_edges: Vec<Shape> = Vec::new();
    let mut edge_of: Vec<Option<String>> = Vec::new();
    let mut text_local: Vec<Shape> = Vec::new();
    let mut curves: Vec<Curve> = Vec::new();
    for it in &items {
        if let Some(pieces) = thin_pieces(&it.ent) {
            curves.push(Curve { id: it.id.clone().filter(|s| !s.is_empty()), construction: it.construction, pieces });
        }
        if it.construction {
            continue;
        }
        match &it.ent {
            Ent::Circle { r, .. } if !(*r > 0.0) => {
                return Err(Fail::msg(format!(
                    "a circle in this sketch has a radius of {}, give it a radius greater than 0, or delete it",
                    py_g(*r)
                )));
            }
            Ent::Ellipse { rx, ry, .. } if !(*rx > 0.0 && *ry > 0.0) => {
                return Err(Fail::msg(
                    "an ellipse in this sketch has a zero rx or ry, give it two radii greater than 0, or delete it",
                ));
            }
            Ent::Rect { w, h, .. } if !(*w > 0.0 && *h > 0.0) => {
                return Err(Fail::msg(
                    "a rectangle in this sketch has a zero width or height, give it a size, or delete it",
                ));
            }
            _ => {}
        }
        match &it.ent {
            Ent::Rect { w, h, x, y, angle } => {
                faces.push(kernel::face_rect(*x, *y, *w, *h, *angle)?);
                all_edges.extend(entity_edges(&it.ent)?);
            }
            Ent::Circle { .. } | Ent::Ellipse { .. } => {
                let loop_edges = entity_edges(&it.ent)?;
                if let Some(e) = loop_edges.first() {
                    faces.push(face_of_loop(e)?);
                }
                all_edges.extend(loop_edges);
            }
            Ent::Line { .. }
            | Ent::Arc { .. }
            | Ent::Spline(_)
            | Ent::Bspline { .. }
            | Ent::Polygon { .. }
            | Ent::Slot { .. } => {
                for e in entity_edges(&it.ent)? {
                    edges.push(e.clone());
                    all_edges.push(e);
                }
            }
            Ent::Projected(ProjectedCurve::Circle(_)) => {
                let loop_edges = entity_edges(&it.ent)?;
                if let Some(e) = loop_edges.first() {
                    faces.push(face_of_loop(e)?);
                }
                all_edges.extend(loop_edges);
            }
            Ent::Projected(_) => {
                for e in entity_edges(&it.ent)? {
                    edges.push(e.clone());
                    all_edges.push(e);
                }
            }
            Ent::Text(t) => {
                let path = t
                    .path_ref
                    .as_ref()
                    .and_then(|r| items.iter().rev().find(|i| i.id.as_ref() == Some(r)))
                    .and_then(|i| path_edge(&i.ent));
                text_local.extend(text_faces(ctx, t, path.as_ref()));
            }
            Ent::Point { .. } | Ent::Other => {}
        }
        edge_of.resize(all_edges.len(), it.id.clone());
    }

    Ok(Parts { items, faces, edges, all_edges, edge_of, text_local, curves })
}

/// The curves a sketch draws, and its text as faces, in the sketch's own XY.
pub fn local_curves(ctx: &Ctx, f: &SketchFeature) -> FResult<(Vec<Shape>, Vec<Shape>)> {
    let p = parts(ctx, f)?;
    Ok((p.all_edges, p.text_local))
}

pub fn build(ctx: &Ctx, f: &SketchFeature, followed: Option<Placement>) -> FResult<SketchEntry> {
    let plane_ref = match (&f.plane_id, followed) {
        (_, Some(p)) => PlaneRef::Record(p.record()),
        (Some(id), None) if !id.is_empty() => PlaneRef::Name(id),
        _ => PlaneRef::from(&f.plane),
    };
    let plane = plane_of(plane_ref, &ctx.datums)?;

    let Parts { items, mut faces, edges, all_edges, edge_of, text_local, curves } = parts(ctx, f)?;

    let mut open = Vec::new();
    if !edges.is_empty() {
        let (closed, rest) = faces_from_edges(&edges);
        faces.extend(closed);
        open = rest;
    }
    let cells = if all_edges.is_empty() { Vec::new() } else { kernel::subdivide(&all_edges) };
    // Lines that cross without sharing their ends enclose an area too, and it counts where no closed shape
    // lies. A sketch of nothing but lines takes every cell further down.
    let mut crossed = Vec::new();
    let closed = !faces.is_empty() || !text_local.is_empty();
    if closed && !open.is_empty() {
        let areas = kernel::subdivide(&open);
        if !areas.is_empty() {
            let inside = cells_by_depth(&cells, &areas, &all_edges, |n| n > 0);
            crossed = cells_by_depth(&inside, &faces, &all_edges, |n| n == 0);
        }
    }
    if matches!(f.fill_rule, Some(FillRule::EvenOdd)) && !faces.is_empty() {
        faces = cells_by_depth(&cells, &faces, &all_edges, |n| n % 2 == 1);
    }
    faces.extend(crossed);
    faces.extend(text_local.iter().cloned());

    let mut located: Vec<Shape> = Vec::new();
    for cell in &cells {
        let placed = plane.locate(cell)?;
        located.extend(kernel::subshapes(&placed, Kind::Face));
    }
    for tf in &text_local {
        located.extend(kernel::subshapes(&plane.locate(tf)?, Kind::Face));
    }

    let sketch = if !faces.is_empty() {
        let sk = fuse_all(&faces)?;
        let sk = plane.locate(&sk)?;
        if located.is_empty() {
            for fc in &faces {
                let placed = plane.locate(fc)?;
                located.extend(kernel::subshapes(&placed, Kind::Face));
            }
        }
        Some(sk)
    } else if !located.is_empty() {
        Some(fuse_all(&located)?)
    } else {
        None
    };
    let tool_edges = all_edges.iter().map(|e| plane.locate(e)).collect::<Result<Vec<_>, _>>()?;
    Ok(SketchEntry {
        sketch,
        faces: located,
        points: hole_points(&items, &plane),
        spots: spots(&items, &plane),
        wire: path_wire(&edges, &plane),
        plane,
        edges: tool_edges,
        edge_of,
        face: f.face.clone(),
        curves,
    })
}

/// Where a Hole drills: the sketch's points, else its circles' centres.
fn hole_points(items: &[Item], plane: &Frame) -> Vec<[f64; 3]> {
    let points: Vec<[f64; 2]> = items
        .iter()
        .filter_map(|it| match it.ent {
            Ent::Point { x, y } => Some([x, y]),
            _ => None,
        })
        .collect();
    let marks = if points.is_empty() {
        items
            .iter()
            .filter_map(|it| match it.ent {
                Ent::Circle { x, y, .. } if !it.construction => Some([x, y]),
                _ => None,
            })
            .collect()
    } else {
        points
    };
    marks.into_iter().map(|p| in_space(p, plane)).collect()
}

fn in_space([x, y]: [f64; 2], plane: &Frame) -> [f64; 3] {
    std::array::from_fn(|k| plane.origin[k] + x * plane.x[k] + y * plane.y[k])
}

/// The points a reference can name on each entity, in the order `dim_ref_points` of fundacad-sketch counts them.
fn spots(items: &[Item], plane: &Frame) -> HashMap<String, Vec<[f64; 3]>> {
    let of = |e: &Ent| -> Vec<[f64; 2]> {
        let arc = |a: [f64; 2], m: [f64; 2], b: [f64; 2]| {
            let mut out = vec![a, b];
            out.extend(arc_center(a, m, b));
            out
        };
        match e {
            Ent::Line { a, b } | Ent::Slot { a, b, .. } => vec![*a, *b],
            Ent::Arc { a, b, m } => arc(*a, *m, *b),
            Ent::Circle { x, y, .. } | Ent::Ellipse { x, y, .. } | Ent::Point { x, y } | Ent::Polygon { x, y, .. } => {
                vec![[*x, *y]]
            }
            Ent::Rect { w, h, x, y, angle } => {
                let mut out = rect_corners(*w, *h, *x, *y, *angle).to_vec();
                out.push([*x, *y]);
                out
            }
            Ent::Spline(p) => p.first().into_iter().chain(p.last()).copied().collect(),
            Ent::Bspline { poles: p, .. } => {
                let inner = p.get(1..p.len().saturating_sub(1)).unwrap_or_default();
                p.first().into_iter().chain(p.last()).chain(inner).copied().collect()
            }
            Ent::Projected(ProjectedCurve::Line(l)) => {
                vec![[l.x1.get(), l.y1.get()], [l.x2.get(), l.y2.get()]]
            }
            Ent::Projected(ProjectedCurve::Circle(c)) => vec![[c.x.get(), c.y.get()]],
            Ent::Projected(ProjectedCurve::Arc(a)) => {
                arc([a.x1.get(), a.y1.get()], [a.mx.get(), a.my.get()], [a.x2.get(), a.y2.get()])
            }
            Ent::Projected(ProjectedCurve::Poly(p)) => {
                let at = |q: &[Real; 2]| [q[0].get(), q[1].get()];
                p.pts.first().into_iter().chain(p.pts.last()).map(at).collect()
            }
            _ => Vec::new(),
        }
    };
    items
        .iter()
        .filter_map(|it| {
            let at: Vec<_> = of(&it.ent).into_iter().map(|p| in_space(p, plane)).collect();
            (!at.is_empty()).then_some((it.id.clone()?, at))
        })
        .collect()
}

fn arc_center(a: [f64; 2], m: [f64; 2], b: [f64; 2]) -> Option<[f64; 2]> {
    let (p, q) = ([m[0] - a[0], m[1] - a[1]], [b[0] - a[0], b[1] - a[1]]);
    let d = 2.0 * (p[0] * q[1] - p[1] * q[0]);
    if d.abs() < 1e-12 {
        return None;
    }
    let (pp, qq) = (p[0] * p[0] + p[1] * p[1], q[0] * q[0] + q[1] * q[1]);
    Some([a[0] + (q[1] * pp - p[1] * qq) / d, a[1] + (p[0] * qq - q[0] * pp) / d])
}

/// Stitches fragments parted by less than a printed layer so the whole path
/// is followed, keeping the longest when the paths are genuinely separate.
pub(super) const PATH_STITCH_TOL: f64 = 1e-3;

/// `_path_wire`: the free edges as one located wire, for a sweep path.
fn path_wire(edges: &[Shape], plane: &Frame) -> Option<Shape> {
    plane.locate(&path_chains(edges).ok()?.into_iter().next()?).ok()
}

/// Edges joined end to end into wires, the longest first.
pub(super) fn path_chains(edges: &[Shape]) -> FResult<Vec<Shape>> {
    if edges.is_empty() {
        return Ok(Vec::new());
    }
    let mut wires: Vec<(f64, Shape)> =
        kernel::wires_from_edges(edges, PATH_STITCH_TOL)?.into_iter().map(|w| (kernel::length(&w), w)).collect();
    wires.sort_by(|a, b| b.0.total_cmp(&a.0));
    Ok(wires.into_iter().map(|(_, w)| w).collect())
}

fn drawn_texts(f: &SketchFeature) -> impl Iterator<Item = &Text> {
    f.entities.iter().filter_map(|e| match e {
        SketchEntity::Text(t) if t.construction != Some(true) && !t.text.trim().is_empty() => Some(t),
        _ => None,
    })
}

fn draws_text(f: &SketchFeature) -> bool {
    drawn_texts(f).next().is_some()
}

fn fonts_of(f: &SketchFeature) -> impl Iterator<Item = &str> {
    drawn_texts(f).filter_map(|t| t.font.as_deref())
}

pub fn handle(ctx: &mut Ctx, f: &SketchFeature) -> FResult {
    let followed = face_anchor_plane(ctx, &f.id, f.face.as_ref(), f.at.as_ref(), &f.plane, "Sketch");
    if let Some(p) = followed {
        ctx.sketch_planes.insert(f.id.clone(), p.wire());
    }
    let entry = build(ctx, f, followed)?;
    if draws_text(f) && crate::text::fonts::library().is_empty() {
        const NO_FONT: &str = "no font was found on this device, so the text of this sketch cannot be drawn";
        if entry.sketch.is_none() && entry.edges.is_empty() {
            return Err(Fail::msg(NO_FONT));
        }
        ctx.advise(&f.id, "textNoFont", NO_FONT.to_string());
    } else if let Some((code, line)) = crate::text::fonts::library().missing(fonts_of(f)) {
        ctx.advise(&f.id, code, line);
    }
    ctx.sketches.insert(f.id.clone(), entry);
    Ok(())
}

/// The sketch of a step that ran before this rebuild took over. The bodies have moved on since, so a face it
/// follows is not looked up again, the plane it was found on then is the right one.
pub fn restore(ctx: &mut Ctx, f: &SketchFeature) {
    let found: Option<PlaneRecord> = ctx.sketch_planes.get(&f.id).and_then(|p| serde_json::from_value(p.clone()).ok());
    let followed = found.map(|p| Placement { origin: p.origin, normal: p.normal, xdir: p.xdir });
    if let Ok(entry) = build(ctx, f, followed) {
        ctx.sketches.insert(f.id.clone(), entry);
    }
}

/// `_require_sketch`.
pub fn require<'a>(ctx: &'a Ctx, sid: &str, op: &str) -> FResult<&'a SketchEntry> {
    ctx.sketches.get(sid).ok_or_else(|| {
        crate::builder::missing_reference(format!(
            "the sketch this {op} depends on ({sid}) did not build, fix that sketch first"
        ))
    })
}

struct Cell {
    face: Shape,
    bbox: Option<[f64; 6]>,
    area: f64,
}

/// The shapes a profile on a plane can be cut by (box meets the plane and `reach`), with the model's diagonal the
/// cut tolerance scales by. Coarse boxes give the same answer, an exact box of an unmeshed big import takes seconds.
fn cut_candidates<'a>(
    shapes: &[&'a Shape],
    origin: [f64; 3],
    normal: [f64; 3],
    reach: Option<[f64; 6]>,
) -> (Vec<&'a Shape>, f64) {
    let work = crate::par::Shared(shapes);
    let boxes: Vec<Option<[f64; 6]>> =
        crate::par::map_indexed(shapes.len(), move |i| kernel::coarse_bbox(work.get()[i]));
    let mut all: Option<[f64; 6]> = None;
    for b in boxes.iter().flatten() {
        all = Some(match all {
            None => *b,
            Some(a) => std::array::from_fn(|k| if k < 3 { a[k].min(b[k]) } else { a[k].max(b[k]) }),
        });
    }
    let scale = match all {
        Some(b) => {
            let d = ((b[3] - b[0]).powi(2) + (b[4] - b[1]).powi(2) + (b[5] - b[2]).powi(2)).sqrt();
            if d == 0.0 {
                1.0
            } else {
                d
            }
        }
        None => 1.0,
    };
    // Looser than the kernel's own tolerance so no face it would keep is lost.
    let slack = 16.0 * (scale * 1e-4).max(1e-5);
    let meets = |b: &[f64; 6]| {
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for c in 0..8 {
            let p = [
                b[if c & 1 == 0 { 0 } else { 3 }],
                b[if c & 2 == 0 { 1 } else { 4 }],
                b[if c & 4 == 0 { 2 } else { 5 }],
            ];
            let d = (0..3).map(|k| (p[k] - origin[k]) * normal[k]).sum::<f64>();
            lo = lo.min(d);
            hi = hi.max(d);
        }
        lo <= slack
            && hi >= -slack
            && reach.map_or(true, |r| (0..3).all(|k| b[k] <= r[k + 3] + slack && b[k + 3] >= r[k] - slack))
    };
    let kept =
        shapes.iter().zip(&boxes).filter(|(_, b)| b.as_ref().map_or(true, |b| meets(b))).map(|(s, _)| *s).collect();
    (kept, scale)
}

/// `_region_cells`: the sketch's cells cut where the model under them ends.
fn region_cells(ctx: &Ctx, entry: &SketchEntry) -> Vec<Cell> {
    let mut faces = entry.faces.clone();
    let shapes = ctx.shapes();
    if !shapes.is_empty() && !faces.is_empty() {
        let (near, scale) = cut_candidates(&shapes, entry.plane.origin, entry.plane.z, None);
        if !near.is_empty() {
            faces = kernel::split_profile_cells(&faces, entry.plane.origin, entry.plane.z, &near, scale);
        }
    }
    faces.into_iter().map(|face| Cell { bbox: kernel::bbox(&face), area: kernel::area(&face), face }).collect()
}

/// The `profileCuts` op: the lines the built model cuts a profile along on one plane, the ones `region_cells`
/// uses, so the sketch overlay offers exactly the areas a feature will build.
pub fn profile_cuts_result(req: &serde_json::Map<String, serde_json::Value>) -> fundacad_protocol::JobResult {
    use serde_json::json;
    let vec3 = |k: &str| -> Option<[f64; 3]> {
        let a = req.get(k)?.as_array()?;
        Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
    };
    let (Some(origin), Some(normal)) = (vec3("origin"), vec3("normal")) else {
        return fundacad_engine::error_result("'origin' and 'normal'");
    };
    let len = (normal[0].powi(2) + normal[1].powi(2) + normal[2].powi(2)).sqrt();
    if len < 1e-12 {
        return fundacad_engine::error_result("'normal' has no direction");
    }
    let normal = normal.map(|v| v / len);
    let reach: Vec<[f64; 3]> = req
        .get("reach")
        .and_then(|r| r.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|p| {
                    let p = p.as_array()?;
                    Some([p.first()?.as_f64()?, p.get(1)?.as_f64()?, p.get(2)?.as_f64()?])
                })
                .collect()
        })
        .unwrap_or_default();
    // Only what a build in this process already left: a replay or a disk read
    // of a big import is seconds on the one job thread, ahead of real work.
    let held = match req.get("document") {
        Some(doc) => crate::cache::global().lock().unwrap_or_else(|p| p.into_inner()).held(doc),
        None => return fundacad_engine::error_result("'document'"),
    };
    let Some(bodies) = held else {
        return fundacad_protocol::JobResult::Json(
            json!({"cuts": null, "ready": false}).as_object().cloned().unwrap_or_default(),
        );
    };
    let shapes: Vec<&Shape> = bodies.iter().map(|b| b.shape()).collect();
    let bound = (!reach.is_empty()).then(|| {
        let mut b =
            [f64::INFINITY, f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
        for p in &reach {
            for k in 0..3 {
                b[k] = b[k].min(p[k]);
                b[k + 3] = b[k + 3].max(p[k]);
            }
        }
        b
    });
    let (near, scale) = cut_candidates(&shapes, origin, normal, bound);
    let cuts = if near.is_empty() {
        Vec::new()
    } else {
        kernel::profile_cuts(&near, origin, normal, scale, (scale * 2e-4).max(1e-3), &reach).unwrap_or_default()
    };
    let reply = json!({"cuts": cuts});
    fundacad_protocol::JobResult::Json(reply.as_object().cloned().unwrap_or_default())
}

fn containing_face(cells: &[Cell], p: [f64; 3]) -> Option<Shape> {
    let mut best: Option<&Cell> = None;
    for c in cells {
        let Some(bb) = c.bbox else { continue };
        let inside = (0..3).all(|k| bb[k] - 1e-6 <= p[k] && p[k] <= bb[k + 3] + 1e-6);
        if !inside || !kernel::face_contains(&c.face, p, 1e-6) {
            continue;
        }
        if best.map_or(true, |b| c.area < b.area) {
            best = Some(c);
        }
    }
    best.map(|b| b.face.clone())
}

/// A missing sweep profile must not switch to a neighboring area. The point is where the area was when it was picked,
/// so it moves onto a plane that has moved since, and the only area of a sketch needs no point at all.
pub(super) fn sweep_region(ctx: &Ctx, entry: &SketchEntry, p: [f64; 3]) -> Option<Shape> {
    let cells = region_cells(ctx, entry);
    if let [only] = &cells[..] {
        return Some(only.face.clone());
    }
    let point = glam::DVec3::from(p);
    let normal = glam::DVec3::from(entry.plane.z);
    let height = (point - glam::DVec3::from(entry.plane.origin)).dot(normal);
    containing_face(&cells, (point - normal * height).to_array())
}

/// `_region_face_at`: the smallest cell containing the point, else the nearest.
fn region_face_at(cells: &[Cell], p: [f64; 3]) -> Option<Shape> {
    if let Some(face) = containing_face(cells, p) {
        return Some(face);
    }
    let dist = |c: &Cell| {
        kernel::face_area_centre(&c.face)
            .map_or(f64::INFINITY, |a| ((a[1] - p[0]).powi(2) + (a[2] - p[1]).powi(2) + (a[3] - p[2]).powi(2)).sqrt())
    };
    cells.iter().min_by(|a, b| dist(a).total_cmp(&dist(b))).map(|c| c.face.clone())
}

/// `_region_face_at` over `_region_cells`, for one picked point.
pub fn region_face(ctx: &Ctx, entry: &SketchEntry, p: [f64; 3]) -> Option<Shape> {
    region_face_at(&region_cells(ctx, entry), p)
}

/// `_region_target`: the selected areas united, or `None` for no selection.
pub fn region_target(ctx: &Ctx, pts: &[[f64; 3]], entry: &SketchEntry) -> FResult<Option<Shape>> {
    if pts.is_empty() {
        return Ok(None);
    }
    let cells = region_cells(ctx, entry);
    let sel: Vec<Shape> = pts.iter().filter_map(|p| region_face_at(&cells, *p)).collect();
    let Some((first, rest)) = sel.split_first() else {
        return Err(Fail::msg("no profile found under the selected area"));
    };
    let mut target = first.clone();
    for s in rest {
        target = kernel::boolean_op(&target, &[s], BoolKind::Fuse)?;
    }
    Ok(Some(target))
}

/// `_entity_edges` of one entity, local to its sketch's XY, for projection.
pub fn entity_curve_edges(ctx: &Ctx, e: &SketchEntity) -> FResult<Vec<Shape>> {
    entity_edges(&resolve(ctx, e)?.ent)
}

/// A frame whose z is `normal`, for handlers that only need the direction.
pub fn frame_for_normal(origin: [f64; 3], normal: [f64; 3]) -> Frame {
    let hint = if normal[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    Frame::new(origin, hint, normal)
}

/// The `sketchOutline` op for MCP `sketch_merge`: the union of some closed shapes as bounding lines, arcs and
/// circles. Each face comes back with its loops, outer first, and a world point inside it for an extrude's `regions`.
pub fn sketch_outline_result(
    req: &serde_json::Map<String, serde_json::Value>,
    watch: &dyn crate::builder::Watch,
) -> fundacad_protocol::JobResult {
    use serde_json::Value;
    let Some(raw) = req.get("document") else {
        return fundacad_engine::error_result("'document'");
    };
    let Some(sid) = req.get("sketch").and_then(Value::as_str) else {
        return fundacad_engine::error_result("'sketch'");
    };
    let ids: Vec<&str> = req
        .get("entities")
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let doc: fundacad_core::CadDocument = match fundacad_core::CadDocument::from_value_lenient(raw) {
        Ok(d) => d,
        Err(e) => return fundacad_engine::error_result(&format!("the document does not parse: {e}")),
    };
    let Some(fundacad_core::schema::Feature::Sketch(f)) = doc.feature(sid) else {
        return fundacad_engine::error_result(&format!("no sketch '{sid}' in the document"));
    };
    let ctx = Ctx::with_params(&doc);
    let reply = outline(&ctx, f, &ids).and_then(|faces| {
        let frame = outline_frame(req, f, watch);
        let faces: Vec<Value> = faces
            .into_iter()
            .map(|o| {
                let seed = frame.as_ref().zip(o.inside).map(|(p, [u, v])| {
                    let w: [f64; 3] = std::array::from_fn(|k| {
                        crate::select::entity::py_round(p.origin[k] + u * p.x[k] + v * p.y[k], 6) + 0.0
                    });
                    serde_json::json!(w)
                });
                serde_json::json!({
                    "area": crate::select::entity::py_round(o.area, 6),
                    "inside": o.inside,
                    "seed": seed,
                    "loops": o.loops,
                })
            })
            .collect();
        Ok(serde_json::json!({"faces": faces}))
    });
    match reply {
        Ok(v) => fundacad_protocol::JobResult::Json(v.as_object().cloned().unwrap_or_default()),
        Err(fail) => fundacad_engine::error_result(&match fail {
            Fail::Value { message, .. } => message,
            Fail::Missing(k) => format!("a merged entity is missing '{k}'"),
            Fail::Internal(n) => format!("the merge failed in the kernel ({n})"),
        }),
    }
}

/// One face of a merged outline, in the sketch's own coordinates.
struct OutlineFace {
    area: f64,
    /// `None` when no point of it lies clear of the sketch's other shapes.
    inside: Option<[f64; 2]>,
    loops: Vec<Vec<serde_json::Value>>,
}

/// The plane the sketch builds on, as `build` picks it: the followed face, its datum, else its plane. Only the
/// first two need the model rebuilt, `None` when that fails.
fn outline_frame(
    req: &serde_json::Map<String, serde_json::Value>,
    f: &SketchFeature,
    watch: &dyn crate::builder::Watch,
) -> Option<Frame> {
    let datum = f.plane_id.as_deref().filter(|s| !s.is_empty());
    if f.face.is_none() && datum.is_none() {
        return plane_of(PlaneRef::from(&f.plane), &indexmap::IndexMap::new()).ok();
    }
    let (_, built) = crate::inspect::rebuild_request(req, watch).ok()?;
    if let Some(p) = built.sketch_planes.get(&f.id) {
        let v3 = |k: &str| -> Option<[f64; 3]> {
            let a = p.get(k)?.as_array()?;
            Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
        };
        let rec = PlaneRecord { origin: v3("origin")?, xdir: v3("xdir")?, normal: v3("normal")? };
        return plane_of(PlaneRef::Record(rec), &built.datum_planes).ok();
    }
    match datum {
        Some(id) => plane_of(PlaneRef::Name(id), &built.datum_planes).ok(),
        None => plane_of(PlaneRef::from(&f.plane), &built.datum_planes).ok(),
    }
}

/// `p`'s twin within `tol` already in `reps`, else `p` itself, added.
fn weld(reps: &mut Vec<[f64; 2]>, p: [f64; 2], tol: f64) -> [f64; 2] {
    if let Some(q) = reps.iter().find(|q| (q[0] - p[0]).hypot(q[1] - p[1]) <= tol) {
        return *q;
    }
    reps.push(p);
    p
}

/// A point well inside `face` and outside every shape of `avoid`, which an extrude's `regions` would pick instead:
/// the centroid if it qualifies, else the middle of the widest qualifying run on a few scan lines, rechecked.
fn inside_point(face: &Shape, avoid: &[Shape]) -> Option<[f64; 2]> {
    let good = |x: f64, y: f64| {
        kernel::face_contains(face, [x, y, 0.0], 1e-7)
            && !avoid.iter().any(|a| kernel::face_contains(a, [x, y, 0.0], 1e-7))
    };
    inside_point_by(face, good, |_, _| true)
}

fn inside_point_by(
    face: &Shape,
    good: impl Fn(f64, f64) -> bool,
    strict: impl Fn(f64, f64) -> bool,
) -> Option<[f64; 2]> {
    inside_point_grid(face, good, strict, 15, 400)
}

/// `good` is tested on every scan sample, `strict` only on the candidates.
fn inside_point_grid(
    face: &Shape,
    good: impl Fn(f64, f64) -> bool,
    strict: impl Fn(f64, f64) -> bool,
    lines: usize,
    steps: usize,
) -> Option<[f64; 2]> {
    let c = kernel::face_area_centre(face)?;
    if good(c[1], c[2]) && strict(c[1], c[2]) {
        return Some([c[1], c[2]]);
    }
    let b = kernel::bbox(face)?;
    let (w, h) = (b[3] - b[0], b[4] - b[1]);
    let mut runs: Vec<(f64, [f64; 2])> = Vec::new();
    for k in 0..lines {
        #[allow(clippy::cast_precision_loss)]
        let y = b[1] + h * (k as f64 + 0.5) / lines as f64;
        // The first and last qualifying sample of each run.
        let mut run: Option<(f64, f64)> = None;
        for i in 0..=steps + 1 {
            #[allow(clippy::cast_precision_loss)]
            let x = b[0] + w * i as f64 / steps as f64;
            if i <= steps && good(x, y) {
                run = Some(run.map_or((x, x), |(x0, _)| (x0, x)));
            } else if let Some((x0, x1)) = run.take() {
                runs.push((x1 - x0, [(x0 + x1) / 2.0, y]));
            }
        }
    }
    runs.sort_by(|a, b| b.0.total_cmp(&a.0));
    runs.into_iter().map(|(_, p)| p).find(|p| good(p[0], p[1]) && strict(p[0], p[1]))
}

/// The areas closed shapes bound: a rectangle, circle or ellipse each its own, and lines, arcs, polygons and slots
/// by the cells their edges cut the plane into, so loops sharing an edge or branching at a corner are all found.
fn areas(items: &[&Item]) -> FResult<Vec<Shape>> {
    let mut faces = Vec::new();
    let mut edges = Vec::new();
    for it in items {
        match &it.ent {
            Ent::Rect { w, h, x, y, angle } if *w > 0.0 && *h > 0.0 => {
                faces.push(kernel::face_rect(*x, *y, *w, *h, *angle)?)
            }
            Ent::Circle { r, .. } if *r > 0.0 => {
                if let Some(e) = entity_edges(&it.ent)?.first() {
                    faces.push(face_of_loop(e)?);
                }
            }
            Ent::Ellipse { rx, ry, .. } if *rx > 0.0 && *ry > 0.0 => {
                if let Some(e) = entity_edges(&it.ent)?.first() {
                    faces.push(face_of_loop(e)?);
                }
            }
            Ent::Rect { .. } | Ent::Circle { .. } | Ent::Ellipse { .. } | Ent::Text(_) => {}
            _ => edges.extend(entity_edges(&it.ent)?),
        }
    }
    if !edges.is_empty() {
        for cell in kernel::subdivide(&edges) {
            faces.extend(kernel::subshapes(&cell, Kind::Face));
        }
    }
    Ok(faces)
}

fn outline(ctx: &Ctx, f: &SketchFeature, ids: &[&str]) -> FResult<Vec<OutlineFace>> {
    use serde_json::json;
    let mut merged: Vec<Item> = Vec::new();
    // Ends of the lines and arcs, to name one that closes nothing.
    let mut ends: Vec<(String, [f64; 2], [f64; 2])> = Vec::new();
    for id in ids {
        let Some(e) = f.entities.iter().find(|e| e.id() == Some(*id)) else {
            return Err(Fail::msg(format!("no entity '{id}' in sketch {}", f.id)));
        };
        let it = resolve(ctx, e)?;
        if it.construction {
            return Err(Fail::msg(format!("{id} is construction geometry, which bounds no area")));
        }
        match &it.ent {
            Ent::Rect { w, h, .. } if *w > 0.0 && *h > 0.0 => {}
            Ent::Circle { r, .. } if *r > 0.0 => {}
            Ent::Line { a, b } | Ent::Arc { a, b, .. } => ends.push(((*id).to_string(), *a, *b)),
            Ent::Polygon { .. } | Ent::Slot { .. } => {}
            Ent::Rect { .. } | Ent::Circle { .. } => {
                return Err(Fail::msg(format!("{id} has no area, give it a size first")));
            }
            _ => {
                return Err(Fail::msg(format!(
                    "{id} is {}, and only lines, arcs, rectangles, circles, polygons and slots merge",
                    match e {
                        SketchEntity::Ellipse(_) => "an ellipse",
                        SketchEntity::Spline(_) => "a spline",
                        SketchEntity::Bspline(_) => "a B-spline",
                        SketchEntity::Point(_) => "a point",
                        SketchEntity::Text(_) => "text",
                        SketchEntity::Projected(_) => "projected geometry",
                        _ => "not a closed shape",
                    }
                )));
            }
        }
        merged.push(it);
    }
    // A line or arc end that meets no other: the build joins ends at 1e-9.
    let mut open: Vec<&str> = Vec::new();
    for (id, a, b) in &ends {
        let meets = |p: &[f64; 2], own: &str| {
            ends.iter().any(|(o, c, d)| {
                (o != own || c != a || d != b) && [c, d].iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) <= 1e-9)
            })
        };
        if (!meets(a, id) || !meets(b, id)) && !open.contains(&id.as_str()) {
            open.push(id);
        }
    }
    if !open.is_empty() {
        return Err(Fail::msg(format!(
            "{} {} not part of a closed loop, so {} no area to merge. Close the outline, or leave {} out",
            open.join(", "),
            if open.len() == 1 { "is" } else { "are" },
            if open.len() == 1 { "it bounds" } else { "they bound" },
            if open.len() == 1 { "it" } else { "them" }
        )));
    }
    let faces = areas(&merged.iter().collect::<Vec<_>>())?;
    if faces.is_empty() {
        return Err(Fail::msg("the entities given bound no closed area"));
    }
    // What stays in the sketch: a seed inside one of its shapes would pick
    // that shape, not the merged area.
    let mut rest = Vec::new();
    for e in f.entities.iter().filter(|e| !e.id().is_some_and(|id| ids.contains(&id))) {
        if let Ok(it) = resolve(ctx, e) {
            if !it.construction {
                rest.push(it);
            }
        }
    }
    let avoid = areas(&rest.iter().collect::<Vec<_>>()).unwrap_or_default();
    let fused = kernel::clean(&fuse_all(&faces)?)?;
    let tol = kernel::sketch_fuzz(kernel::extent(&fused));
    let xy = Frame { origin: [0.0; 3], x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0] };
    let mut reps: Vec<[f64; 2]> = Vec::new();
    let mut out = Vec::new();
    for face in kernel::subshapes(&fused, Kind::Face) {
        let mut loops = Vec::new();
        let mut seen: Vec<serde_json::Value> = Vec::new();
        for wire in kernel::face_wire_list(&face)? {
            let mut curves = Vec::new();
            for edge in kernel::subshapes(&wire, Kind::Edge) {
                let c = crate::projection::project_edge(&edge, &xy)?;
                let num = |k: &str| c.get(k).and_then(serde_json::Value::as_f64).unwrap_or(0.0);
                let ent = match c.get("kind").and_then(serde_json::Value::as_str) {
                    Some("line") => {
                        let a = weld(&mut reps, [num("x1"), num("y1")], tol);
                        let b = weld(&mut reps, [num("x2"), num("y2")], tol);
                        if a == b {
                            continue;
                        }
                        json!({"type": "line", "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]})
                    }
                    Some("arc") => {
                        let a = weld(&mut reps, [num("x1"), num("y1")], tol);
                        let b = weld(&mut reps, [num("x2"), num("y2")], tol);
                        json!({"type": "arc", "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1], "mx": num("mx"), "my": num("my")})
                    }
                    Some("circle") => json!({"type": "circle", "radius": num("r"), "x": num("x"), "y": num("y")}),
                    _ => {
                        // A sliver the union left: shorter than the weld, gone.
                        if crate::kernel::length(&edge) <= tol {
                            continue;
                        }
                        return Err(Fail::msg(
                            "the merged outline has a curve that is not a line, arc or circle, so it was left as it was",
                        ));
                    }
                };
                // An edge twice is an outline folded over itself.
                let back = match ent["type"].as_str() {
                    Some("line") => {
                        json!({"type": "line", "x1": ent["x2"], "y1": ent["y2"], "x2": ent["x1"], "y2": ent["y1"]})
                    }
                    _ => ent.clone(),
                };
                if seen.contains(&ent) || seen.contains(&back) {
                    return Err(Fail::msg("the merged outline came out folded over itself, so nothing was merged"));
                }
                seen.push(ent.clone());
                curves.push(ent);
            }
            if !curves.is_empty() {
                loops.push(curves);
            }
        }
        let r6 = |v: f64| crate::select::entity::py_round(v, 6) + 0.0;
        out.push(OutlineFace {
            area: kernel::area(&face),
            inside: inside_point(&face, &avoid).map(|p| [r6(p[0]), r6(p[1])]),
            loops,
        });
    }
    Ok(out)
}
