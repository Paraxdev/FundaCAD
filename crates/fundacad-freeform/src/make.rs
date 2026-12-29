use crate::cage::Cage;
use crate::vec3::*;
use std::collections::HashMap;
use std::f64::consts::TAU;

/// A box round the origin whose smooth surface, not whose cage, has this size. `spans` are the faces along each side.
pub fn cuboid(size: P3, spans: [usize; 3]) -> Cage {
    let mut cage = grid_box(spans);
    let half = scale(size, 0.5);
    let _ = cage.fill(scale(half, -1.0), half);
    cage
}

/// The box from -1 to 1 with a grid of points over it.
fn grid_box(spans: [usize; 3]) -> Cage {
    let n = spans.map(|s| s.max(1));
    let mut cage = Cage::default();
    let mut ids: HashMap<[usize; 3], u32> = HashMap::new();
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for end in [0, n[axis]] {
            for j in 0..n[v] {
                for i in 0..n[u] {
                    let mut ring = [[0, 0], [1, 0], [1, 1], [0, 1]].map(|[di, dj]| {
                        let mut at = [0; 3];
                        at[axis] = end;
                        at[u] = i + di;
                        at[v] = j + dj;
                        *ids.entry(at).or_insert_with(|| {
                            cage.points.push(std::array::from_fn(|k| 2.0 * at[k] as f64 / n[k] as f64 - 1.0));
                            cage.points.len() as u32 - 1
                        })
                    });
                    if end == 0 {
                        ring.reverse();
                    }
                    cage.faces.push(ring.to_vec());
                }
            }
        }
    }
    cage
}

/// `spans` faces along each side of the box it is blown up from.
pub fn sphere(radius: f64, spans: usize) -> Cage {
    let mut cage = grid_box([spans.max(1); 3]);
    cage.map_points(|p| {
        // Even arcs, a plain push out from the middle would crowd the corners.
        let q = p.map(|x| (x * std::f64::consts::FRAC_PI_4).tan());
        scale(unit(q), radius)
    });
    let wanted: Vec<(u32, P3)> = (0..).zip(cage.points.iter().copied()).collect();
    let _ = cage.pass_through(&wanted);
    cage
}

pub fn cylinder(radius: f64, height: f64, sides: usize, spans: usize) -> Cage {
    let sides = sides.max(4) & !1;
    let spans = spans.max(1);
    let rings: Vec<Vec<P3>> = (0..=spans)
        .map(|j| {
            let z = height * (j as f64 / spans as f64 - 0.5);
            (0..sides)
                .map(|i| {
                    let a = TAU * i as f64 / sides as f64;
                    [radius * a.cos(), radius * a.sin(), z]
                })
                .collect()
        })
        .collect();
    let mut cage = sweep(&rings, false, true);
    let half = [radius, radius, height / 2.0];
    let _ = cage.fill(scale(half, -1.0), half);
    cage
}

/// `major` reaches from the middle to the middle of the ring, `minor` is the radius of the ring itself.
pub fn torus(major: f64, minor: f64, round: usize, across: usize) -> Cage {
    let across = across.max(3);
    let profile: Vec<P3> = (0..across)
        .map(|i| {
            let a = TAU * i as f64 / across as f64;
            [major + minor * a.cos(), 0.0, minor * a.sin()]
        })
        .collect();
    let mut cage = revolve(&profile, true, [0.0; 3], [0.0, 0.0, 1.0], TAU, round);
    let wanted: Vec<(u32, P3)> = (0..).zip(cage.points.iter().copied()).collect();
    let _ = cage.pass_through(&wanted);
    cage
}

/// An open sheet in the XY plane, facing up.
pub fn plane(size: [f64; 2], spans: [usize; 2]) -> Cage {
    let n = spans.map(|s| s.max(1));
    let mut cage = Cage::default();
    for j in 0..=n[1] {
        for i in 0..=n[0] {
            cage.points.push([size[0] * (i as f64 / n[0] as f64 - 0.5), size[1] * (j as f64 / n[1] as f64 - 0.5), 0.0]);
        }
    }
    let at = |i: usize, j: usize| (j * (n[0] + 1) + i) as u32;
    for j in 0..n[1] {
        for i in 0..n[0] {
            cage.faces.push(vec![at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    cage
}

/// Faces between closed rings of as many points each, one after the other. `around` joins the last to the first,
/// `closed` puts lids on both ends otherwise.
pub fn sweep(rings: &[Vec<P3>], around: bool, closed: bool) -> Cage {
    let mut cage = strips(rings, true, around);
    if closed && !around {
        if let (Some(first), Some(last)) = (rings.first(), rings.last()) {
            let n = first.len() as u32;
            let top = ((rings.len() - 1) * last.len()) as u32;
            cage.close_ring(&(0..n).rev().collect::<Vec<u32>>());
            cage.close_ring(&(top..top + n).collect::<Vec<u32>>());
            if cage.volume() < 0.0 {
                cage.flip();
            }
        }
    } else if around && cage.volume() < 0.0 {
        cage.flip();
    }
    cage
}

fn strips(rows: &[Vec<P3>], ring: bool, around: bool) -> Cage {
    let n = rows.first().map_or(0, Vec::len);
    let mut cage = Cage { points: rows.iter().flatten().copied().collect(), ..Cage::default() };
    let along = if around { rows.len() } else { rows.len().saturating_sub(1) };
    let across = if ring { n } else { n.saturating_sub(1) };
    for j in 0..along {
        let next = (j + 1) % rows.len();
        for i in 0..across {
            let at = |j: usize, i: usize| (j * n + i % n) as u32;
            cage.faces.push(vec![at(j, i), at(j, i + 1), at(next, i + 1), at(next, i)]);
        }
    }
    cage
}

/// Turns a row of points about an axis. A whole turn of a `closed` row is a ring, anything else stays open.
pub fn revolve(profile: &[P3], closed: bool, origin: P3, axis: P3, angle: f64, segments: usize) -> Cage {
    let axis = unit(axis);
    let whole = angle.abs() >= TAU - 1e-9;
    let segments = segments.max(if whole { 3 } else { 1 });
    let rows: Vec<Vec<P3>> = (0..segments + usize::from(!whole))
        .map(|j| {
            let a = angle.clamp(-TAU, TAU) * j as f64 / segments as f64;
            profile.iter().map(|&p| add(origin, turn(sub(p, origin), axis, a))).collect()
        })
        .collect();
    if closed {
        sweep(&rows, whole, false)
    } else {
        strips(&rows, false, whole)
    }
}

fn turn(p: P3, axis: P3, a: f64) -> P3 {
    add(add(scale(p, a.cos()), scale(cross(axis, p), a.sin())), scale(axis, dot(axis, p) * (1.0 - a.cos())))
}

/// A round pipe along a path. A path that ends where it starts makes a ring.
pub fn tube(path: &[P3], radius: f64, sides: usize, closed: bool) -> Cage {
    let sides = sides.max(3);
    let mut path = path.to_vec();
    path.dedup_by(|a, b| distance(*a, *b) < 1e-9);
    let around = path.len() > 3 && distance(path[0], path[path.len() - 1]) < 1e-9;
    if around {
        path.pop();
    }
    let n = path.len();
    if n < 2 {
        return Cage::default();
    }
    let ahead = |i: usize| {
        let (a, b) = if around {
            (path[(i + n - 1) % n], path[(i + 1) % n])
        } else {
            (path[i.saturating_sub(1)], path[(i + 1).min(n - 1)])
        };
        unit(sub(b, a))
    };
    let first = ahead(0);
    let side = if first[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let mut up = unit(cross(cross(first, side), first));
    let mut ups = Vec::with_capacity(n);
    for i in 0..n {
        let t = ahead(i);
        up = unit(sub(up, scale(t, dot(up, t))));
        ups.push(up);
    }
    // Carried once round a ring the frame may come back turned, the difference is spread over the way.
    let mut twist = 0.0;
    if around {
        let back = unit(sub(ups[n - 1], scale(first, dot(ups[n - 1], first))));
        twist = dot(cross(back, ups[0]), first).atan2(dot(back, ups[0]));
    }
    let rings: Vec<Vec<P3>> = (0..n)
        .map(|i| {
            let t = ahead(i);
            let u = turn(ups[i], t, twist * i as f64 / n as f64);
            let v = cross(t, u);
            (0..sides)
                .map(|j| {
                    let a = TAU * j as f64 / sides as f64;
                    add(path[i], add(scale(u, radius * a.cos()), scale(v, radius * a.sin())))
                })
                .collect()
        })
        .collect();
    let mut cage = sweep(&rings, around, closed);
    if n > 2 || around {
        let wanted: Vec<(u32, P3)> = (0..).zip(cage.points.iter().copied()).collect();
        let _ = cage.pass_through(&wanted);
    }
    cage
}
