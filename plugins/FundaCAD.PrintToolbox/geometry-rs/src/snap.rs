//! A bending hook on one part and the pocket in the other's wall it catches in.

use std::f64::consts::FRAC_1_SQRT_2;

use crate::fit::{self, above_zero, mm, not_below_zero, Seat};
use crate::g::{self, py_g, V};
use crate::{feature, kernel, Shape, F};

const LABEL: &str = "Snap hook";
const LEAST_BEHIND: f64 = 0.4;
/// The straight tip between the catching side and the lead in.
const TIP: f64 = 0.4;
const LEAD_IN_DEG: f64 = 30.0;

/// Percent of strain a printed arm bears over and over (lyramaker.com/guides/snap-fits, the column for snaps that are
/// opened often).
const STRAIN: [(&str, f64); 4] = [("PLA", 1.2), ("ABS and ASA", 1.8), ("PETG", 2.2), ("nylon", 4.0)];

struct Hook {
    length: f64,
    thick: f64,
    width: f64,
    catch: f64,
    clear: f64,
    opens: bool,
}

/// `o` on the arm's face in the plane of the wall, `n` along the arm, `w` out of the wall, `u` along it.
#[derive(Clone, Copy)]
struct Seated {
    o: V,
    n: V,
    w: V,
    u: V,
}

impl Seated {
    /// `x` into the wall, `z` along the arm, `s` along the wall.
    fn at(&self, x: f64, z: f64, s: f64) -> V {
        g::lin(self.o, &[(-x, self.w), (z, self.n), (s, self.u)])
    }

    fn block(&self, x: [f64; 2], z: [f64; 2], half: f64) -> Result<Shape, String> {
        let c = [(x[0], z[0]), (x[1], z[0]), (x[1], z[1]), (x[0], z[1])].map(|(x, z)| self.at(x, z, -half));
        g::prism(&c, g::mul(self.u, 2.0 * half))
    }
}

impl Hook {
    fn reach(&self) -> f64 {
        self.clear + self.catch
    }

    fn end(&self) -> f64 {
        self.length + TIP + self.reach() / LEAD_IN_DEG.to_radians().tan()
    }

    fn solid(&self, s: &Seated) -> Result<Shape, String> {
        let half = self.width / 2.0;
        let p = |x: f64, z: f64| s.at(x, z, -half);
        let (front, back, r) = (-self.clear, -self.clear - self.thick, self.thick / 2.0);
        let bend = r * (1.0 - FRAC_1_SQRT_2);
        let slope = if self.opens { self.reach() } else { 0.0 };
        let corners = [
            p(back, r),
            p(back, self.end()),
            p(front, self.end()),
            p(self.catch, self.length + TIP),
            p(self.catch, self.length),
            p(front, self.length - slope),
            p(front, 0.0),
            p(back - r, 0.0),
        ];
        let mut edges = Vec::new();
        for k in corners.windows(2) {
            edges.push(kernel::line_edge(k[0], k[1])?);
        }
        edges.push(kernel::arc_edge(corners[7], p(back - bend, bend), corners[0])?);
        let refs: Vec<&Shape> = edges.iter().collect();
        let face = kernel::face_from_wire(&kernel::wire_from_edges(&refs)?)?;
        kernel::prism(&face, g::mul(s.u, self.width))
    }

    /// Where the pocket starts and ends along the arm.
    fn pocket(&self) -> [f64; 2] {
        let first = if self.opens { self.length - self.catch } else { self.length };
        [first - self.clear, self.length + TIP + self.catch / LEAD_IN_DEG.to_radians().tan() + self.clear]
    }

    fn strain(&self) -> f64 {
        150.0 * self.thick * self.catch / (self.length * self.length)
    }
}

/// The middle of a face along `u`, as a distance from `o`.
fn middle(face: &Shape, o: V, u: V) -> f64 {
    let ts: Vec<f64> = face.sample_edges(16).into_iter().map(|p| g::dot(g::sub(p, o), u)).collect();
    let lo = ts.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = ts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (lo + hi) / 2.0
}

pub fn snap_hook(f: &F) -> Result<(), String> {
    let hook = Hook {
        length: above_zero(LABEL, "arm length", f.num("armLength", 12.0)?)?,
        thick: above_zero(LABEL, "arm thickness", f.num("armThickness", 1.5)?)?,
        width: above_zero(LABEL, "arm width", f.num("armWidth", 8.0)?)?,
        catch: above_zero(LABEL, "catch depth", f.num("catchDepth", 0.6)?)?,
        clear: not_below_zero(LABEL, "clearance", f.num("clearance", 0.2)?)?,
        opens: f.text("release", "opens") != "stays",
    };
    let offset = f.num("offset", 0.0)?;
    let through = f.flag("throughWall");
    let least = 2.0 * (hook.reach() + hook.thick);
    if hook.length < least {
        return Err(format!(
            "{LABEL}: an arm {} mm long is too short to bend, make it at least {} mm",
            mm(hook.length),
            mm(least)
        ));
    }

    let mut picked = fit::seats(LABEL, "faces")?;
    if picked.len() == 1 && picked[0].len() > 1 {
        return Err(format!(
            "{LABEL}: both faces are on {}, the hook and its pocket go on two bodies",
            picked[0][0].name
        ));
    }
    if picked.len() != 2 {
        return Err(format!("{LABEL}: pick the face the arm stands on, then the wall of the other part it catches in"));
    }
    let (Some(walls), Some(mut arm)) = (picked.pop(), picked.pop()) else {
        return Err(format!("{LABEL}: pick two faces"));
    };
    if arm.len() != 1 {
        return Err(format!("{LABEL}: pick one face for the arm on {}, not {}", arm[0].name, arm.len()));
    }
    let Some(arm) = arm.pop() else { return Err(format!("{LABEL}: pick the face the arm stands on")) };

    let (mut hooks, mut pockets, mut seated) = (Vec::new(), Vec::new(), Vec::new());
    for wall in &walls {
        let (s, pocket) = seat(&hook, &arm, wall, offset, through)?;
        hooks.push(hook.solid(&s)?);
        pockets.push(pocket);
        seated.push(s);
    }
    let other = &walls[0];
    for (i, a) in hooks.iter().enumerate() {
        if hooks[..i].iter().any(|b| fit::shared_volume(a, b) > 1e-4) {
            return Err(format!("{LABEL}: two hooks would run into each other, move them or make them narrower"));
        }
    }
    let added: f64 = hooks.iter().map(Shape::volume).sum();
    let with_hooks = g::fuse(&arm.shape, &hooks, LABEL)?;
    if with_hooks.solids().len() != arm.shape.solids().len()
        || !fit::same(with_hooks.volume() - arm.shape.volume(), added)
    {
        return Err(format!("{LABEL}: something on {} is in the way of the arm", arm.name));
    }
    let with_pockets = g::cut(&other.shape, &pockets, LABEL)?;
    if with_pockets.solids().len() != other.shape.solids().len() {
        return Err(format!("{LABEL}: the pocket would cut {} apart", other.name));
    }
    for (h, s) in hooks.iter().zip(&seated) {
        if fit::shared_volume(&with_pockets, h) > 1e-3 {
            return Err(format!("{LABEL}: the arm would run into {}, make it shorter or move it", other.name));
        }
        let bent = kernel::translate(h, g::mul(s.w, hook.catch))?;
        if fit::shared_volume(&with_pockets, &bent) > 1e-3 {
            return Err(format!("{LABEL}: {} leaves the arm no room to bend {} mm", other.name, mm(hook.catch)));
        }
    }

    let first = hook.pocket()[0];
    let thin = seated.iter().any(|s| {
        s.block([0.0, hook.catch], [first - LEAST_BEHIND, first], hook.width / 2.0)
            .is_ok_and(|shoulder| !fit::full(&with_pockets, &shoulder))
    });

    feature::set_body_shape(arm.body, &with_hooks)?;
    feature::set_body_shape(other.body, &with_pockets)?;
    let strain = hook.strain();
    let over: Vec<String> =
        STRAIN.iter().filter(|(_, most)| strain > *most).map(|(m, most)| format!("{m} ({} %)", py_g(*most))).collect();
    if !over.is_empty() {
        fit::note(
            "snap-strain",
            format!(
                "{LABEL}: closing it bends the arm to {} % strain, more than {} should bear again and again. A longer or thinner arm or a smaller catch lowers it",
                mm(strain),
                over.join(", ")
            ),
        );
    }
    if thin {
        fit::note(
            "snap-shoulder",
            format!(
                "{LABEL}: less than {} mm of the wall is left beside the pocket for the hook to hold on to, a longer arm puts the pocket deeper",
                mm(LEAST_BEHIND)
            ),
        );
    }
    Ok(())
}

fn seat(hook: &Hook, arm: &Seat, wall: &Seat, offset: f64, through: bool) -> Result<(Seated, Shape), String> {
    if g::dot(arm.n, wall.n).abs() > 1.8e-4 {
        return Err(format!("{LABEL}: the wall picked on {} is not square to the face the arm stands on", wall.name));
    }
    let (n, w) = (arm.n, wall.n);
    let u = g::cross(n, w);
    // The arm's plane and the wall's meet in a line along u.
    let line = g::lin(arm.p, &[(g::dot(g::sub(wall.p, arm.p), w), w)]);
    let o = g::lin(line, &[(middle(&wall.face, line, u) + offset, u)]);
    let s = Seated { o, n, w, u };
    let half = hook.width / 2.0;

    let foot = s.block([-hook.clear - hook.thick * 1.5, -hook.clear], [-0.2, 0.0], half)?;
    if !fit::full(&arm.shape, &foot) {
        return Err(format!(
            "{LABEL}: the face picked on {} does not reach under the whole arm at this wall",
            arm.name
        ));
    }

    let along = hook.pocket();
    let wide = half + hook.clear;
    let deep = hook.catch + hook.clear;
    let mid = s.at(-0.01, (along[0] + along[1]) / 2.0, 0.0);
    let stands = fit::material_along(&wall.shape, mid, g::mul(w, -1.0), 500.0)
        .first()
        .filter(|(from, _)| *from < 0.05)
        .map(|(_, to)| to - 0.01);
    let Some(thick) = stands else {
        return Err(format!(
            "{LABEL}: the wall of {} does not reach the hook {} mm down the arm",
            wall.name,
            mm(hook.length)
        ));
    };
    let into = if through {
        if thick < hook.catch {
            return Err(format!(
                "{LABEL}: the wall is {} mm thick, less than the catch of {} mm",
                mm(thick),
                mm(hook.catch)
            ));
        }
        thick
    } else {
        if thick < deep + LEAST_BEHIND - 1e-6 {
            return Err(format!(
                "{LABEL}: the wall is {} mm thick, a pocket for a catch of {} mm needs {} mm",
                mm(thick),
                mm(hook.catch),
                mm(deep + LEAST_BEHIND)
            ));
        }
        deep + LEAST_BEHIND
    };
    if !fit::full(&wall.shape, &s.block([0.0, into], along, wide)?) {
        return Err(format!(
            "{LABEL}: the pocket does not fit into the wall of {} here, move it or make it smaller",
            wall.name
        ));
    }
    let end = if through { thick + 0.5 } else { deep };
    Ok((s, s.block([-0.5, end], along, wide)?))
}
