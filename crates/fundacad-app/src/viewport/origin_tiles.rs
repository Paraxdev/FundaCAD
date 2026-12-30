//! FC1's originTiles.ts and planeHit.ts: the origin planes as small squircle tiles beside the triad while Sketch
//! picks a plane, matched on screen so a tile seen edge on is still found by its pad or its name box.

#[cfg(test)]
#[path = "origin_tiles_tests.rs"]
mod tests;

use glam::{DVec2, DVec3};

use super::ground::{AXIS_COLOR, TRIAD_LENGTH_PX};

pub const NAMES: [&str; 3] = ["XY", "XZ", "YZ"];
pub const TILE_SIZE_PX: f64 = TRIAD_LENGTH_PX as f64;
pub const TILE_GAP_PX: f64 = 10.0;
pub const TILE_CORNER_RADIUS_PX: f64 = 27.0;
/// CSS `corner-shape: squircle`, superellipse exponent 4.
pub const SQUIRCLE_EXPONENT: f64 = 4.0;
pub const MIN_TILE_SCALE: f32 = 0.65;
pub const MIN_TRIAD_SCALE: f32 = 0.3;
pub const CORNER_SEGMENTS: usize = 24;
pub const PICK_SEGMENTS: usize = 4;
pub const RIM_PX: f64 = 1.5;
pub const RIM_INK_MIX: f64 = 0.4;
pub const GHOST_SHARE: f32 = 0.4;
pub const LABEL_FONT_PX: f32 = 15.0;
pub const LABEL_BOX_PX: DVec2 = DVec2::new(38.0, 22.0);
pub const LABEL_HOT_SCALE: f32 = 1.2;
pub const HIT_MIN_PX: f64 = 44.0;
pub const HIT_MIN_COARSE_PX: f64 = 48.0;
/// A view whose axis lies this close to an origin plane's normal sketches on that plane without a pick.
pub const SNAP_DEG: f64 = 0.5;
pub const NOIR_TEXT: u32 = 0xf6f0e4;
pub const NOIR_GROUND: u32 = 0x0b0912;

/// Index into `AXIS_COLOR` of each plane's normal axis, as the triad reads.
const NORMAL_AXIS: [usize; 3] = [2, 1, 0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileState {
    Idle,
    Dim,
    Hot,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub fill: f32,
    pub rim: f32,
    pub label: f32,
}

/// A name's box as the viewport label size has it.
pub fn label_box() -> DVec2 {
    LABEL_BOX_PX * f64::from(crate::prefs::label_size::scale())
}

impl TileState {
    pub fn look(self) -> Look {
        match self {
            TileState::Idle => Look { fill: 0.16, rim: 0.65, label: 0.8 },
            TileState::Dim => Look { fill: 0.12, rim: 0.45, label: 0.6 },
            TileState::Hot => Look { fill: 0.32, rim: 1.0, label: 1.0 },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TilePose {
    /// In tile pixels, scaled to world by the glyph scale.
    pub centre: DVec3,
    pub u: DVec3,
    pub v: DVec3,
    pub normal: DVec3,
}

pub fn tile_pose(plane: usize) -> TilePose {
    let (u, v) = [(DVec3::X, DVec3::Y), (DVec3::X, DVec3::Z), (DVec3::Y, DVec3::Z)][plane];
    let off = TILE_GAP_PX + TILE_SIZE_PX / 2.0;
    TilePose { centre: (u + v) * off, u, v, normal: u.cross(v) }
}

pub fn tile_states(hovered: Option<usize>) -> [TileState; 3] {
    [0, 1, 2].map(|k| match hovered {
        None => TileState::Idle,
        Some(h) if h == k => TileState::Hot,
        Some(_) => TileState::Dim,
    })
}

/// While the tiles show, the arrows share their floor, so a tile edge stays as long as an arrow at every zoom.
pub fn triad_min_scale(tiles_shown: bool) -> f32 {
    if tiles_shown {
        MIN_TILE_SCALE
    } else {
        MIN_TRIAD_SCALE
    }
}

pub fn tile_colour(plane: usize) -> u32 {
    AXIS_COLOR[NORMAL_AXIS[plane]]
}

// Points go at even polar angles from the centre, an even parameter would leave gaps at the ends.
fn superellipse_corner(p0: DVec2, vertex: DVec2, p2: DVec2, exponent: f64, segments: usize) -> Vec<DVec2> {
    let e = exponent.clamp(1.0, 32.0);
    let n = segments.max(1);
    let c = p0 + p2 - vertex;
    let mut out = vec![p0];
    for i in 1..n {
        let phi = i as f64 / n as f64 * std::f64::consts::FRAC_PI_2;
        let (sn, cs) = phi.sin_cos();
        let r = (cs.powf(e) + sn.powf(e)).powf(-1.0 / e);
        out.push(c + (p0 - c) * (r * cs) + (p2 - c) * (r * sn));
    }
    out.push(p2);
    out
}

/// cornerProfile.ts roundedSquare: centred on the origin, counter clockwise from its (+, -) corner, each corner cut
/// back `leg` along both sides and bridged by a superellipse.
pub fn rounded_square(size: f64, leg: f64, exponent: f64, segments: usize) -> Vec<DVec2> {
    let h = size / 2.0;
    let corners = [DVec2::new(h, -h), DVec2::new(h, h), DVec2::new(-h, h), DVec2::new(-h, -h)];
    let l = leg.clamp(0.0, h);
    let mut out: Vec<DVec2> = Vec::new();
    for (i, v) in corners.iter().enumerate() {
        let sign = |x: f64| if x == 0.0 { 0.0 } else { x.signum() };
        let toward = |to: DVec2| *v + DVec2::new(sign(to.x - v.x), sign(to.y - v.y)) * l;
        let arc = if l == 0.0 {
            vec![*v]
        } else {
            superellipse_corner(toward(corners[(i + 3) % 4]), *v, toward(corners[(i + 1) % 4]), exponent, segments)
        };
        // At a half size leg two neighbouring corners share their tangent point.
        let skip = usize::from(out.last() == Some(&arc[0]));
        out.extend_from_slice(&arc[skip..]);
    }
    if out.len() > 1 && out.first() == out.last() {
        out.remove(0);
    }
    out
}

pub fn tile_outline(segments: usize, inset: f64) -> Vec<DVec2> {
    rounded_square(TILE_SIZE_PX - 2.0 * inset, TILE_CORNER_RADIUS_PX - inset, SQUIRCLE_EXPONENT, segments)
}

pub fn mix_hex(a: u32, b: u32, t: f64) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 0xff) as f64, ((b >> s) & 0xff) as f64);
        ((x + (y - x) * t).round() as u32) << s
    };
    ch(16) | ch(8) | ch(0)
}

fn luminance(hex: u32) -> f64 {
    let lin = |c: u32| {
        let s = c as f64 / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin((hex >> 16) & 0xff) + 0.7152 * lin((hex >> 8) & 0xff) + 0.0722 * lin(hex & 0xff)
}

pub fn contrast(a: u32, b: u32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// The name takes whichever of the theme's text and viewport ground reads on the ground drawn.
pub fn label_ink(ground: u32, text: u32, viewport_bg: u32) -> u32 {
    if contrast(text, ground) >= contrast(viewport_bg, ground) {
        text
    } else {
        viewport_bg
    }
}

pub fn rim_colour(plane: usize, ink: u32) -> u32 {
    mix_hex(tile_colour(plane), ink, RIM_INK_MIX)
}

/// One tile as drawn, in screen pixels. `su` and `sv` run from the centre to the middle of two sides.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaneOnScreen {
    pub plane: usize,
    pub centre: DVec2,
    pub outline: Vec<DVec2>,
    pub su: DVec2,
    pub sv: DVec2,
    /// |normal . to eye|, 1 square on, 0 edge on.
    pub facing: f64,
    /// Seen from the side away from the other tiles, so it is drawn over them where they overlap.
    pub front: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitPart {
    Tile,
    Label,
    Pad,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneHit {
    pub plane: usize,
    pub distance: f64,
    pub part: HitPart,
}

pub struct Axes {
    pub long: DVec2,
    pub across: DVec2,
    pub half_long: f64,
    pub half_across: f64,
}

pub fn tile_axes(t: &PlaneOnScreen) -> Axes {
    let a = if t.su.length() >= t.sv.length() { t.su } else { t.sv };
    let long = if a.length() > 1e-9 { a / a.length() } else { DVec2::X };
    let across = DVec2::new(-long.y, long.x);
    let (mut half_long, mut half_across) = (0.0f64, 0.0f64);
    for p in &t.outline {
        let d = *p - t.centre;
        half_long = half_long.max(d.dot(long).abs());
        half_across = half_across.max(d.dot(across).abs());
    }
    Axes { long, across, half_long, half_across }
}

fn inside_polygon(p: DVec2, poly: &[DVec2]) -> bool {
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn segment_distance(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let l2 = ab.dot(ab);
    let t = if l2 > 0.0 { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) } else { 0.0 };
    p.distance(a + ab * t)
}

/// 0 inside, otherwise to the nearest edge, so an edge on tile drawn as a line still has a distance.
pub fn polygon_distance(p: DVec2, poly: &[DVec2]) -> f64 {
    if poly.is_empty() {
        return f64::INFINITY;
    }
    if poly.len() > 2 && inside_polygon(p, poly) {
        return 0.0;
    }
    let mut d = f64::INFINITY;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        d = d.min(segment_distance(p, poly[j], poly[i]));
        j = i;
    }
    d
}

fn rect_distance(p: DVec2, c: DVec2, size: DVec2) -> f64 {
    let d = ((p - c).abs() - size / 2.0).max(DVec2::ZERO);
    d.length()
}

/// +1 or -1 along `across` for the side of `t` away from the other tiles, 0 with none.
fn away_side(t: &PlaneOnScreen, planes: &[PlaneOnScreen], across: DVec2) -> f64 {
    let s: f64 = planes.iter().filter(|o| o.plane != t.plane).map(|o| (t.centre - o.centre).dot(across)).sum();
    if s.abs() < 1e-9 {
        0.0
    } else {
        s.signum()
    }
}

fn box_overlap(a: DVec2, b: DVec2, size: DVec2) -> f64 {
    (size.x - (a.x - b.x).abs()).max(0.0) * (size.y - (a.y - b.y).abs()).max(0.0)
}

const NAME_GAP_PX: f64 = 2.0;
const NAME_STEPS: usize = 15;
const NAME_REACH: f64 = 0.6;

fn name_round() -> Vec<DVec2> {
    let mut out: Vec<DVec2> =
        (-10..=10).flat_map(|i| (-10..=10).map(move |j| DVec2::new(6.0 * i as f64, 6.0 * j as f64))).collect();
    out.sort_by(|a, b| a.length().total_cmp(&b.length()));
    out
}

/// planeHit.ts placeLabels: each name at its tile's centre, beside the line of a tile too thin to hold it, walking
/// off another name or a tile drawn in front. Returned by plane index.
pub fn place_labels(planes: &[PlaneOnScreen], size: DVec2) -> [Option<DVec2>; 3] {
    let mut out = [None; 3];
    let target = size.max(DVec2::splat(HIT_MIN_COARSE_PX));
    let mut placed: Vec<DVec2> = Vec::new();
    let thin_for = |t: &PlaneOnScreen| 2.0 * tile_axes(t).half_across < size.y;
    let mut order: Vec<&PlaneOnScreen> = planes.iter().collect();
    order.sort_by(|a, b| b.front.cmp(&a.front).then(thin_for(b).cmp(&thin_for(a))).then(b.facing.total_cmp(&a.facing)));
    let round = name_round();
    for t in order {
        let Axes { across, half_across, .. } = tile_axes(t);
        let reach = across.x.abs() * size.x / 2.0 + across.y.abs() * size.y / 2.0;
        let thin = 2.0 * half_across < size.y;
        let shift = if thin { (reach + NAME_GAP_PX + half_across) * away_side(t, planes, across) } else { 0.0 };
        let start = t.centre + across * shift;
        let to_far = t.su + t.sv;
        let fronts: Vec<&PlaneOnScreen> =
            if t.front { Vec::new() } else { planes.iter().filter(|o| o.plane != t.plane && o.front).collect() };
        let score = |c: DVec2| -> f64 {
            let mut score = 0.0;
            for q in &placed {
                score += 1000.0 * box_overlap(c, *q, target);
            }
            if !thin && polygon_distance(c, &t.outline) > 0.0 {
                score += 10.0;
            }
            for f in &fronts {
                if polygon_distance(c, &f.outline) == 0.0 {
                    score += 10.0;
                }
                for dx in [-1.0, 0.0, 1.0] {
                    for dy in [-1.0, 0.0, 1.0] {
                        let q = c + DVec2::new(dx * size.x / 2.0, dy * size.y / 2.0);
                        if polygon_distance(q, &f.outline) == 0.0 {
                            score += 1.0;
                        }
                    }
                }
            }
            score
        };
        let (mut best, mut best_score) = (start, f64::INFINITY);
        let walk = (0..=NAME_STEPS).map(|i| start + to_far * (NAME_REACH * i as f64 / NAME_STEPS as f64));
        for c in walk {
            let s = score(c);
            if s < best_score {
                (best, best_score) = (c, s);
            }
            if s == 0.0 {
                break;
            }
        }
        if best_score >= 1000.0 {
            for o in &round {
                let s = score(start + *o);
                if s < best_score {
                    (best, best_score) = (start + *o, s);
                }
                if s == 0.0 {
                    break;
                }
            }
        }
        out[t.plane] = Some(best);
        placed.push(best);
    }
    out
}

/// planeHit.ts pickPlaneOnScreen: inside a drawn outline, a pad along the tile's own axes at least `min_px` wide
/// grown away from the other tiles, or a name box at least `min_px` square. A name and its box come first, then the
/// nearest drawn part, then the tile drawn in front, then the one facing the camera most.
pub fn pick_plane_on_screen(
    planes: &[PlaneOnScreen],
    labels: &[Option<DVec2>; 3],
    p: DVec2,
    min_px: f64,
    size: DVec2,
) -> Option<PlaneHit> {
    struct Best {
        hit: PlaneHit,
        facing: f64,
        front: bool,
        rank: u8,
        near: f64,
    }
    let mut best: Option<Best> = None;
    for t in planes {
        let Axes { long, across, half_long, half_across } = tile_axes(t);
        let d = p - t.centre;
        let tile_d = polygon_distance(p, &t.outline);
        let label = labels[t.plane];
        let label_d = label.map_or(f64::INFINITY, |l| rect_distance(p, l, size));
        // A band at a slant holds a screen square only when it is wider than the square.
        let wide = min_px * (long.x.abs() + long.y.abs());
        let side = if 2.0 * half_across < wide { away_side(t, planes, across) } else { 0.0 };
        let lo = if side > 0.0 {
            -half_across
        } else if side < 0.0 {
            half_across - wide
        } else {
            -half_across.max(wide / 2.0)
        };
        let a = d.dot(across);
        let in_pad =
            d.dot(long).abs() <= half_long.max(wide / 2.0) && a >= lo && a <= lo + (2.0 * half_across).max(wide);
        let in_label_pad = label.is_some_and(|l| {
            (p.x - l.x).abs() <= size.x.max(min_px) / 2.0 && (p.y - l.y).abs() <= size.y.max(min_px) / 2.0
        });
        if tile_d > 0.0 && !in_pad && !in_label_pad {
            continue;
        }
        let distance = tile_d.min(label_d);
        let part = if label_d == 0.0 {
            HitPart::Label
        } else if tile_d == 0.0 {
            HitPart::Tile
        } else {
            HitPart::Pad
        };
        // A tile in front can hide all but a sliver of another, so the box around a name is that plane's sure target.
        let rank = if label_d == 0.0 { 2 } else { u8::from(in_label_pad) };
        let near = if rank > 0 { label_d } else { distance };
        let take = match &best {
            None => true,
            Some(b) => {
                let tie = rank == b.rank && (near - b.near).abs() <= 1e-9;
                rank > b.rank
                    || (rank == b.rank && near < b.near - 1e-9)
                    || (tie && t.front && !b.front)
                    || (tie && t.front == b.front && t.facing > b.facing)
            }
        };
        if take {
            best = Some(Best {
                hit: PlaneHit { plane: t.plane, distance, part },
                facing: t.facing,
                front: t.front,
                rank,
                near,
            });
        }
    }
    best.map(|b| b.hit)
}

/// The origin plane a view looking along `-to_eye` sketches on without a pick: the axis within `SNAP_DEG` of the
/// view's, signed toward the eye.
pub fn snapped_normal(to_eye: DVec3) -> Option<DVec3> {
    let d = to_eye.try_normalize()?;
    // A hair past the limit, so a view exactly at it still snaps after rounding in the normalise.
    let cos = (SNAP_DEG + 1e-9).to_radians().cos();
    [DVec3::X, DVec3::Y, DVec3::Z].into_iter().find_map(|a| {
        let c = d.dot(a);
        (c.abs() >= cos).then(|| a * c.signum())
    })
}

/// A sketch plane spec for the origin plane with `normal` toward the eye, its X along the in plane axis nearest the
/// screen's right so the view is kept. The three named planes keep their names.
pub fn snapped_spec(normal: DVec3, right: DVec3) -> serde_json::Value {
    let named = NAMES.iter().zip(0..).find(|(_, k)| tile_pose(*k).normal == normal);
    if let Some((n, _)) = named {
        return serde_json::json!(n);
    }
    let u = [DVec3::X, DVec3::Y, DVec3::Z, -DVec3::X, -DVec3::Y, -DVec3::Z]
        .into_iter()
        .filter(|a| a.dot(normal) == 0.0)
        .max_by(|a, b| a.dot(right).total_cmp(&b.dot(right)))
        .unwrap_or(DVec3::X);
    serde_json::json!({"origin": [0.0, 0.0, 0.0], "normal": [normal.x, normal.y, normal.z], "xdir": [u.x, u.y, u.z]})
}

/// Each tile as drawn, `unit` world units per tile pixel, `project` world to screen. `eye` is the camera position,
/// or for a parallel view its direction toward the eye with `parallel` set.
pub fn tiles_on_screen(
    unit: f64,
    eye: DVec3,
    parallel: bool,
    project: impl Fn(DVec3) -> Option<DVec2>,
) -> Option<Vec<PlaneOnScreen>> {
    let h = TILE_SIZE_PX / 2.0;
    (0..3)
        .map(|plane| {
            let p = tile_pose(plane);
            let world = |x: f64, y: f64| (p.centre + p.u * x + p.v * y) * unit;
            let at = |x: f64, y: f64| project(world(x, y));
            let centre_w = world(0.0, 0.0);
            let centre = at(0.0, 0.0)?;
            let to_eye = if parallel { eye.normalize() } else { (eye - centre_w).normalize() };
            let outline = tile_outline(PICK_SEGMENTS, 0.0).iter().map(|q| at(q.x, q.y)).collect::<Option<Vec<_>>>()?;
            Some(PlaneOnScreen {
                plane,
                centre,
                outline,
                su: at(h, 0.0)? - centre,
                sv: at(0.0, h)? - centre,
                facing: to_eye.dot(p.normal).abs(),
                // Every tile lies in the positive quadrant, so the eye on the far side of one sees it on top.
                front: eye[NORMAL_AXIS[plane]] < -1e-9,
            })
        })
        .collect()
}
