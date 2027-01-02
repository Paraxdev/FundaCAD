//! Round screw posts on a flat floor, with the hole for an insert or a self tapping screw, up to a lid if one is
//! picked.

use std::f64::consts::FRAC_1_SQRT_2;

use serde_json::Value;

use crate::fit::{self, above_zero, mm, not_below_zero, Seat};
use crate::g::{self, py_g, V};
use crate::hole_standards::{clearance, counterbore, countersink, insert, tap_drill, INSERT_LEAD_IN};
use crate::outline::{Frame, Loop, Unread, P};
use crate::{feature, kernel, Shape, F};

const LABEL: &str = "Screw boss";
const LEAST_WALL: f64 = 0.4;
const MOST_POSTS: usize = 200;
const OVERCUT: f64 = 0.5;
/// What stays of the lid under a screw head.
const UNDER_CONE: f64 = 0.2;
const UNDER_HEAD: f64 = 1.0;

/// The wall an insert's maker asks for around it.
fn insert_wall(size: &str) -> f64 {
    match size {
        "M2" => 1.3,
        "M2.5" | "M3" => 1.6,
        "M4" => 2.1,
        _ => 2.6,
    }
}

struct Post {
    bore: f64,
    lead: f64,
    outer: f64,
    foot: f64,
    depth: f64,
}

/// Where a post stands and what is above it.
struct Place {
    at: V,
    height: f64,
    lid: Option<Lid>,
}

/// The stretch of lid right over a post.
struct Lid {
    thick: f64,
    /// The lid has more material further up, which the screw hole leaves shut.
    shut: bool,
}

fn half_up(v: f64) -> f64 {
    (v * 2.0 - 1e-9).ceil() / 2.0
}

fn turned(profile: &[Shape], base: V, n: V) -> Result<Shape, String> {
    let refs: Vec<&Shape> = profile.iter().collect();
    kernel::revolve(&kernel::face_from_wire(&kernel::wire_from_edges(&refs)?)?, base, n, 360.0)
}

fn post_solid(p: &Post, at: &Place, f: &Frame) -> Result<Shape, String> {
    let r = p.outer / 2.0;
    let pt = |x: f64, h: f64| g::lin(at.at, &[(x, f.x), (h, f.n)]);
    if p.foot <= 0.0 {
        return kernel::make_cylinder(at.at, f.n, r, at.height);
    }
    let bend = p.foot * (1.0 - FRAC_1_SQRT_2);
    let edges = [
        kernel::line_edge(pt(0.0, 0.0), pt(r + p.foot, 0.0))?,
        kernel::arc_edge(pt(r + p.foot, 0.0), pt(r + bend, bend), pt(r, p.foot))?,
        kernel::line_edge(pt(r, p.foot), pt(r, at.height))?,
        kernel::line_edge(pt(r, at.height), pt(0.0, at.height))?,
        kernel::line_edge(pt(0.0, at.height), pt(0.0, 0.0))?,
    ];
    turned(&edges, at.at, f.n)
}

fn hole_solid(p: &Post, at: &Place, f: &Frame) -> Result<Shape, String> {
    let r = p.bore / 2.0;
    let corners = [
        (0.0, at.height),
        (r + p.lead, at.height),
        (r, at.height - p.lead),
        (r, at.height - p.depth),
        (0.0, at.height - p.depth),
    ];
    let pts: Vec<V> = corners
        .iter()
        .enumerate()
        .filter(|(i, _)| p.lead > 0.0 || *i != 2)
        .map(|(_, (x, h))| g::lin(at.at, &[(*x, f.x), (*h, f.n)]))
        .collect();
    kernel::revolve(&kernel::polygon_face(&pts)?, at.at, f.n, 360.0)
}

/// The corners of the floor that point outward, `inset` from both walls. A rounded corner counts as the one it rounds.
fn corners(floor: &Seat, f: &Frame, inset: f64) -> Result<Vec<P>, String> {
    let none = || format!("{LABEL}: the floor has no corners to go by, place the posts yourself");
    let outer = floor.face.outer_wire().ok_or_else(none)?;
    let l = match Loop::read(&outer, f) {
        Ok(l) => l,
        Err(Unread::Curved | Unread::Open) => return Err(none()),
    };
    let lines = l.straight();
    let mut out: Vec<P> = Vec::new();
    for i in 0..lines.len() {
        let ((a, t), (b, u)) = (lines[i], lines[(i + 1) % lines.len()]);
        let turn = t.0 * u.1 - t.1 * u.0;
        if turn < 0.17 {
            continue;
        }
        // Both walls moved in by the inset, where they meet.
        let (p, q) = ((a.0 - t.1 * inset, a.1 + t.0 * inset), (b.0 - u.1 * inset, b.1 + u.0 * inset));
        let s = ((q.0 - p.0) * u.1 - (q.1 - p.1) * u.0) / turn;
        let c = (p.0 + t.0 * s, p.1 + t.1 * s);
        if l.outside(c) > -inset / 2.0 || l.from_straight(c) < inset - 1e-6 {
            return Err(format!(
                "{LABEL}: posts {} mm from the walls do not fit this floor, make the inset smaller",
                mm(inset)
            ));
        }
        out.push(c);
    }
    if out.is_empty() {
        return Err(none());
    }
    Ok(out)
}

fn typed(f: &F) -> Result<Vec<P>, String> {
    let list = f.list("points");
    if list.is_empty() {
        return Err(format!("{LABEL}: place at least one post"));
    }
    if list.len() > MOST_POSTS {
        return Err(format!("{LABEL}: at most {MOST_POSTS} posts in one step (got {})", list.len()));
    }
    let read = |v: &Value, key: &str| match v.get(key) {
        None | Some(Value::Null) => Ok(0.0),
        Some(x) => feature::number(&x.to_string()),
    };
    list.iter().map(|v| Ok((read(v, "x")?, read(v, "y")?))).collect()
}

fn disc(at: V, n: V, r: f64, from: f64, to: f64) -> Result<Shape, String> {
    kernel::make_cylinder(g::lin(at, &[(from, n)]), n, r, to - from)
}

/// The height of the lid's underside over a post, checked to be flat there, and the lid itself.
fn under_lid(lid: &Seat, at: V, n: V, outer: f64) -> Result<(f64, Lid), String> {
    let runs = fit::material_along(&lid.shape, g::lin(at, &[(0.05, n)]), n, 2000.0);
    let Some((lo, hi)) = runs.first().map(|(a, b)| (a + 0.05, b + 0.05)) else {
        return Err(format!("{LABEL}: {} does not reach over every post", lid.name));
    };
    let r = outer / 2.0;
    if !fit::full(&lid.shape, &disc(at, n, r, lo, lo + (hi - lo).min(0.2))?)
        || fit::shared_volume(&lid.shape, &disc(at, n, r, 0.05, lo - 1e-3)?) > 1e-4
    {
        return Err(format!("{LABEL}: the underside of {} is not flat above every post", lid.name));
    }
    let shut = runs.iter().skip(1).any(|(_, end)| end + 0.05 > hi + OVERCUT);
    Ok((lo, Lid { thick: hi - lo, shut }))
}

/// What the screw takes out of the lid over one post.
fn lid_hole(lid: &Seat, at: &Place, thick: f64, n: V, size: &str, head: &str) -> Result<Vec<Shape>, String> {
    let through = clearance(size).map_or(0.0, |c| c[1]);
    let top = at.height + thick;
    let mut cuts = vec![disc(at.at, n, through / 2.0, at.height - OVERCUT, top + OVERCUT)?];
    let (wide, deep, floor) = match head {
        "countersunk" => {
            let d = countersink(size).unwrap_or(through);
            (d, (d - through) / 2.0, UNDER_CONE)
        }
        "counterbore" => {
            let [d, h] = counterbore(size).unwrap_or([through, 0.0]);
            (d, h, UNDER_HEAD)
        }
        _ => return Ok(cuts),
    };
    if thick < deep + floor - 1e-6 {
        return Err(format!(
            "{LABEL}: {} is {} mm thick, the head of an {size} screw needs {} mm",
            lid.name,
            mm(thick),
            mm(deep + floor)
        ));
    }
    if !fit::full(&lid.shape, &disc(at.at, n, wide / 2.0, top - 0.1, top)?) {
        return Err(format!("{LABEL}: the top of {} is not flat where a screw head sits", lid.name));
    }
    cuts.push(if head == "countersunk" {
        let over = 0.01;
        let from = g::lin(at.at, &[(top - deep, n)]);
        kernel::make_cone(from, n, through / 2.0, wide / 2.0 + over, deep + over)?
    } else {
        disc(at.at, n, wide / 2.0, top - deep, top + 0.5)?
    });
    Ok(cuts)
}

pub fn screw_boss(f: &F) -> Result<(), String> {
    let size = f.text("size", "M3");
    let with_insert = match f.text("fastener", "insert") {
        "insert" => true,
        "selfTapping" => false,
        other => return Err(format!("{LABEL}: unknown fastener '{other}'")),
    };
    let head = f.text("head", "none");
    let (bore, usual) = if with_insert {
        insert(size).map(|[d, h]| (d, h)).ok_or_else(|| format!("{LABEL}: no insert of size {size} is known"))?
    } else {
        let d = tap_drill(size).ok_or_else(|| format!("{LABEL}: no screw of size {size} is known"))?;
        (d, 3.0 * nominal(size))
    };
    let typed_outer = not_below_zero(LABEL, "outer diameter", f.num("outerDiameter", 0.0)?)?;
    let typed_height = above_zero(LABEL, "height", f.num("height", 10.0)?)?;
    let typed_depth = not_below_zero(LABEL, "hole depth", f.num("holeDepth", 0.0)?)?;
    let foot = not_below_zero(LABEL, "foot radius", f.num("foot", 1.0)?)?;
    let good_wall = if with_insert { insert_wall(size) } else { nominal(size) / 2.0 };
    let outer = if typed_outer > 0.0 {
        typed_outer
    } else if with_insert {
        half_up((1.8 * bore).max(bore + 2.0 * good_wall))
    } else {
        half_up(2.2 * nominal(size))
    };
    let around = (outer - bore) / 2.0;
    if around < LEAST_WALL - 1e-9 {
        return Err(format!(
            "{LABEL}: a post {} mm across is too thin for a {} mm hole, make it at least {} mm",
            mm(outer),
            mm(bore),
            mm(bore + 2.0 * LEAST_WALL)
        ));
    }

    let mut picked = fit::seats(LABEL, "faces")?.into_iter();
    let (Some(mut floors), lids, None) = (picked.next(), picked.next(), picked.next()) else {
        return Err(format!("{LABEL}: pick one flat floor, and the lid if the posts go up to one"));
    };
    if floors.len() != 1 {
        return Err(format!("{LABEL}: pick one flat floor, not {}", floors.len()));
    }
    let Some(floor) = floors.pop() else { return Err(format!("{LABEL}: pick a flat floor")) };
    let lid = match lids {
        None => None,
        Some(mut l) if l.len() == 1 => l.pop(),
        Some(_) => return Err(format!("{LABEL}: pick one face of the lid")),
    };
    if let Some(l) = &lid {
        if g::norm(g::cross(l.n, floor.n)) > 1.8e-4 {
            return Err(format!("{LABEL}: the face picked on {} is not parallel to the floor", l.name));
        }
        if g::dot(g::sub(l.p, floor.p), floor.n) <= 0.0 {
            return Err(format!("{LABEL}: {} is not above the floor", l.name));
        }
    }

    // Typed places count from the point of the floor nearest the origin of the document.
    let n = floor.n;
    let frame = Frame::new(g::mul(n, g::dot(floor.p, n)), n);
    let spots = match f.text("place", "corners") {
        "corners" => corners(&floor, &frame, above_zero(LABEL, "inset", f.num("inset", 6.0)?)?)?,
        "points" => typed(f)?,
        other => return Err(format!("{LABEL}: unknown placement '{other}'")),
    };
    for (i, a) in spots.iter().enumerate() {
        for b in &spots[..i] {
            let d = (a.0 - b.0).hypot(a.1 - b.1);
            if d < outer - 1e-6 {
                return Err(format!(
                    "{LABEL}: two posts are {} mm apart, {} mm wide posts need more room",
                    mm(d),
                    mm(outer)
                ));
            }
        }
    }

    let mut places = Vec::with_capacity(spots.len());
    for s in &spots {
        let at = frame.at(*s, 0.0);
        let (height, lid) = match &lid {
            Some(l) => under_lid(l, at, n, outer).map(|(h, l)| (h, Some(l)))?,
            None => (typed_height, None),
        };
        places.push(Place { at, height, lid });
    }
    let shortest = places.iter().map(|p| p.height).fold(f64::INFINITY, f64::min);
    let depth = match (typed_depth > 0.0, with_insert) {
        (true, _) => typed_depth,
        (false, true) => usual,
        (false, false) => usual.min(shortest),
    };
    if depth > shortest + 1e-6 {
        return Err(format!(
            "{LABEL}: the post is {} mm high, the hole for {size} needs {} mm",
            mm(shortest),
            mm(depth)
        ));
    }
    if foot >= shortest {
        return Err(format!("{LABEL}: the foot radius must be smaller than the post is high, {} mm", mm(shortest)));
    }

    let lead = if with_insert { INSERT_LEAD_IN.min(around - 0.1).min(depth / 2.0).max(0.0) } else { 0.0 };
    let post = Post { bore, lead, outer, foot, depth };
    let (mut posts, mut holes, mut lid_cuts) = (Vec::new(), Vec::new(), Vec::new());
    for (i, p) in places.iter().enumerate() {
        if !fit::full(&floor.shape, &disc(p.at, n, outer / 2.0 + foot, -0.2, 0.0)?) {
            return Err(format!(
                "{LABEL}: post {} does not stand on {} with its whole foot, at {}, {}",
                i + 1,
                floor.name,
                py_g((spots[i].0 * 100.0).round() / 100.0),
                py_g((spots[i].1 * 100.0).round() / 100.0)
            ));
        }
        let over = disc(p.at, n, bore / 2.0 + lead, p.height + 1e-3, p.height + 1.0)?;
        if fit::shared_volume(&floor.shape, &over) > 1e-4 {
            return Err(format!("{LABEL}: something on {} is in the way above post {}", floor.name, i + 1));
        }
        posts.push(post_solid(&post, p, &frame)?);
        holes.push(hole_solid(&post, p, &frame)?);
        if let (Some(l), Some(over)) = (&lid, &p.lid) {
            lid_cuts.extend(lid_hole(l, p, over.thick, n, size, head)?);
        }
    }

    let done = g::cut(&g::fuse(&floor.shape, &posts, LABEL)?, &holes, LABEL)?;
    if done.solids().len() != floor.shape.solids().len() {
        return Err(format!("{LABEL}: the posts do not hold on to {}", floor.name));
    }
    let lid_done = match &lid {
        Some(l) => {
            let out = g::cut(&l.shape, &lid_cuts, LABEL)?;
            if out.solids().len() != l.shape.solids().len() {
                return Err(format!("{LABEL}: the screw holes would cut {} apart", l.name));
            }
            Some((l.body, out))
        }
        None => None,
    };

    feature::set_body_shape(floor.body, &done)?;
    if let Some((body, out)) = lid_done {
        feature::set_body_shape(body, &out)?;
    }
    if let Some(l) = lid.filter(|_| places.iter().any(|p| p.lid.as_ref().is_some_and(|l| l.shut))) {
        fit::note(
            "lid-shut",
            format!(
                "{LABEL}: {} has more material above a screw hole, the outer wall blocks the screw",
                l.name
            ),
        );
    }
    if around < good_wall - 1e-6 {
        fit::note(
            "thin-wall",
            format!(
                "{LABEL}: {} mm of wall is left around the hole, {size} holds well from {} mm",
                mm(around),
                mm(good_wall)
            ),
        );
    }
    Ok(())
}

fn nominal(size: &str) -> f64 {
    size.trim_start_matches('M').parse().unwrap_or(0.0)
}
