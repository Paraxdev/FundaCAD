//! A raised lip on one part's rim and the groove it slides into on the other's.

use crate::fit::{self, above_zero, mm, not_below_zero, Seat};
use crate::g::{self, V};
use crate::outline::{Frame, Loop, Unread};
use crate::{feature, kernel, Shape, F};

const LABEL: &str = "Lip and groove";
/// The thinnest wall left standing outside the groove, and the one a common nozzle prints as two lines.
const LEAST_WALL: f64 = 0.4;
const GOOD_WALL: f64 = 0.8;
const WIDEST_AUTO: f64 = 3.0;
/// What has to stay between the groove and the far side.
const LEAST_FLOOR: f64 = 0.8;
/// How far the groove runs past an inner wall it opens into.
const PAST: f64 = 0.5;

enum Inner {
    None,
    Curved,
    Loop(Loop),
}

/// The largest opening in the rim, the wall the lip stands along.
fn opening(s: &Seat, f: &Frame) -> Inner {
    let mut best: Option<Loop> = None;
    let mut curved = false;
    for w in s.face.inner_wires() {
        match Loop::read(&w, f) {
            Ok(l) if best.as_ref().is_none_or(|b| l.area() > b.area()) => best = Some(l),
            Ok(_) => {}
            Err(Unread::Curved) => curved = true,
            Err(Unread::Open) => {}
        }
    }
    let Some(l) = best else { return if curved { Inner::Curved } else { Inner::None } };
    // A screw hole in a flat face is no rim.
    if l.area() < 0.1 * (s.face.area() + l.area()) {
        return if curved { Inner::Curved } else { Inner::None };
    }
    Inner::Loop(l)
}

/// The least distance from the opening out to the edge of the face.
fn wall(s: &Seat, f: &Frame, guide: &Loop) -> f64 {
    let Some(outer) = s.face.outer_wire() else { return 0.0 };
    let here: Vec<_> = guide.samples();
    let mut least = f64::INFINITY;
    for p in outer.sample_edges(64) {
        least = least.min(guide.outside(f.flat(p)));
    }
    match Loop::read(&outer, f) {
        Ok(l) => here.iter().fold(least, |d, p| d.min(-l.outside(*p))),
        Err(_) => least,
    }
}

fn ring(f: &Frame, outer: &Loop, inner: &Loop, from: f64, to: f64) -> Result<Shape, String> {
    g::cut(&outer.solid(f, from, to)?, &[inner.solid(f, from, to)?], LABEL)
}

pub fn lip_and_groove(f: &F) -> Result<(), String> {
    let width = not_below_zero(LABEL, "lip width", f.num("width", 0.0)?)?;
    let height = above_zero(LABEL, "lip height", f.num("height", 2.0)?)?;
    let clearance = not_below_zero(LABEL, "clearance", f.num("clearance", 0.2)?)?;
    let gap = not_below_zero(LABEL, "end gap", f.num("endGap", 0.2)?)?;

    let mut picked = fit::seats(LABEL, "faces")?;
    if picked.len() == 1 && picked[0].len() > 1 {
        return Err(format!("{LABEL}: both faces are on {}, pick one rim on each of two bodies", picked[0][0].name));
    }
    if picked.len() != 2 || picked.iter().any(|p| p.len() != 1) {
        return Err(format!("{LABEL}: pick the rim that gets the lip, then the rim that gets the groove"));
    }
    let (Some(second), Some(first)) = (picked.pop().and_then(|mut p| p.pop()), picked.pop().and_then(|mut p| p.pop()))
    else {
        return Err(format!("{LABEL}: pick two rims"));
    };
    let turned = g::norm(g::add(first.n, second.n));
    if turned > 1.8e-4 {
        return Err(format!("{LABEL}: the two rims do not face each other, turn the parts so that they do"));
    }
    let apart = g::dot(g::sub(second.p, first.p), first.n);
    if apart.abs() > 0.01 {
        return Err(format!(
            "{LABEL}: the two rims are {} mm apart, move {} onto {} first",
            mm(apart.abs()),
            second.name,
            first.name
        ));
    }

    let frame = Frame::new(first.p, first.n);
    let (a, b) = (opening(&first, &frame), opening(&second, &frame));
    let guide = match (&a, &b) {
        (Inner::Curved, _) | (Inner::None, Inner::Curved) => {
            return Err(format!("{LABEL}: the rim must be made of straight lines and round arcs"))
        }
        (Inner::None, Inner::None) => {
            return Err(format!(
                "{LABEL}: the rim is not closed all the way round, add the lip before you cut openings into it"
            ))
        }
        (Inner::Loop(l), _) | (Inner::None, Inner::Loop(l)) => l.clone(),
    };

    let t = wall(&first, &frame, &guide).min(wall(&second, &frame, &guide));
    if t <= 0.0 {
        return Err(format!(
            "{LABEL}: the two rims do not lie on each other, move {} onto {}",
            second.name, first.name
        ));
    }
    let width = if width > 0.0 {
        width
    } else {
        ((((t - clearance) / 2.0).min(WIDEST_AUTO) * 20.0 + 1e-6).floor() / 20.0).max(0.0)
    };
    let outer_wall = t - width - clearance;
    if outer_wall < LEAST_WALL - 1e-9 || width < LEAST_WALL - 1e-9 {
        let lip = width.max(LEAST_WALL);
        return Err(format!(
            "{LABEL}: the wall is {} mm thick, a lip of {} mm with {} mm clearance needs {} mm",
            mm(t),
            mm(lip),
            mm(clearance),
            mm(lip + clearance + LEAST_WALL)
        ));
    }

    let narrower = || format!("{LABEL}: the lip cannot follow the rim here, make it narrower");
    let outside = guide.moved(width).ok_or_else(narrower)?;
    let groove_outside = guide.moved(width + clearance).ok_or_else(narrower)?;

    // Where the second part's own inner wall runs, against the guide.
    let own = match &b {
        Inner::Loop(l) => {
            let ds: Vec<f64> = l.samples().into_iter().map(|p| guide.outside(p)).collect();
            Some((ds.iter().copied().fold(f64::INFINITY, f64::min), ds.iter().copied().fold(f64::MIN, f64::max)))
        }
        _ => None,
    };
    if own.is_some_and(|(_, hi)| hi > width / 2.0) {
        return Err(format!(
            "{LABEL}: the inner walls of {} and {} do not line up, move one part or make the lip wider",
            first.name, second.name
        ));
    }
    let open = own.filter(|(lo, _)| *lo >= -(clearance + PAST));
    let groove_inside = guide
        .moved(open.map_or(-clearance, |(lo, _)| lo.min(-clearance) - PAST))
        .ok_or_else(|| format!("{LABEL}: the groove cannot follow the rim here, make the clearance smaller"))?;

    // Every check reads the bodies before the first one is changed.
    let root = ring(&frame, &outside, &guide, -0.2, 0.0)?;
    if !fit::full(&first.shape, &root) {
        return Err(format!("{LABEL}: a hole or a notch in {} lies where the lip has to stand", first.name));
    }
    let depth = height + gap;
    let within = guide.moved(own.map_or(0.0, |(_, hi)| hi.max(0.0))).ok_or_else(narrower)?;
    let bed = ring(&frame, &groove_outside, &within, 0.0, depth + LEAST_FLOOR)?;
    if !fit::full(&second.shape, &bed) {
        let thick = thickness(&second, &frame, &guide, (width + clearance) / 2.0, first.n);
        return Err(match thick {
            Some(t) if t < depth + LEAST_FLOOR - 1e-6 => format!(
                "{LABEL}: {} is {} mm thick, a lip of {} mm needs {} mm",
                second.name,
                mm(t),
                mm(height),
                mm(depth + LEAST_FLOOR)
            ),
            _ => format!("{LABEL}: a hole or a notch in {} lies where the groove has to run", second.name),
        });
    }

    let lip = ring(&frame, &outside, &guide, -0.01, height)?;
    let groove = ring(&frame, &groove_outside, &groove_inside, -1.0, depth)?;
    let with_lip = g::fuse(&first.shape, &[lip], LABEL)?;
    let added = (outside.area() - guide.area()) * height;
    if with_lip.solids().len() != first.shape.solids().len()
        || !fit::same(with_lip.volume() - first.shape.volume(), added)
    {
        return Err(format!("{LABEL}: something on {} already stands where the lip has to go", first.name));
    }
    let with_lip = kernel::unify(&with_lip);
    let with_groove = g::cut(&second.shape, &[groove], LABEL)?;
    if with_groove.solids().len() != second.shape.solids().len() {
        return Err(format!("{LABEL}: the groove would cut {} apart", second.name));
    }

    feature::set_body_shape(first.body, &with_lip)?;
    feature::set_body_shape(second.body, &with_groove)?;
    if outer_wall < GOOD_WALL - 1e-9 {
        fit::note(
            "thin-wall",
            format!(
                "{LABEL}: {} mm of wall is left outside the groove, {} mm or more prints well",
                mm(outer_wall),
                mm(GOOD_WALL)
            ),
        );
    }
    Ok(())
}

/// The least thickness of a part behind its rim, `out` from the opening.
fn thickness(s: &Seat, f: &Frame, guide: &Loop, out: f64, up: V) -> Option<f64> {
    let middle = guide.moved(out)?;
    let points = middle.samples();
    let step = (points.len() / 8).max(1);
    points
        .iter()
        .step_by(step)
        .filter_map(|p| fit::material_along(&s.shape, f.at(*p, 0.0), up, 200.0).first().copied())
        .filter(|(from, _)| *from < 0.05)
        .map(|(_, to)| to)
        .min_by(f64::total_cmp)
}
