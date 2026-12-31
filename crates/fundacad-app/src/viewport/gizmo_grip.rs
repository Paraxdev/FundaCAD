//! The handles a drag takes hold of, drawn in three tones lit from the upper left like the toolbar icons. The arrow
//! stands only for a pull along its own way, every other tool carries its own mark on a round knob.

use glam::Vec2;
use gpui::{Hsla, Window};

use super::feel;
use super::paint::{disc, shape};
use crate::edgedrag::Treatment;

#[cfg(test)]
#[path = "gizmo_grip_tests.rs"]
mod tests;

/// What the handle does, which is how it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HandleKind {
    /// Pulls a face, a profile or an axis along the arrow.
    Pull,
    /// Rounds or cuts an edge, None on the origin between the two.
    Blend(Option<Treatment>),
    /// Resizes a round face.
    Round,
    /// Slides a plane both ways along its normal.
    Slide,
    /// The end a typed length moves.
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tone {
    Rim,
    Base,
    Lit,
    Shade,
}

struct Piece {
    pts: Vec<Vec2>,
    stroke: Option<f32>,
    tone: Tone,
}

/// (radius, height) along the handle's 45 px, a shaft with one cone, stood off the face it pulls.
const ARROW: [(f32, f32); 8] =
    [(0.0, 5.0), (1.6, 5.3), (2.4, 6.6), (2.4, 28.4), (6.9, 28.4), (7.6, 29.8), (0.9, 44.4), (0.0, 45.0)];
const STEM: [(f32, f32); 6] = [(0.0, 1.0), (2.4, 2.0), (2.4, 4.6), (1.5, 6.0), (1.5, 30.0), (0.0, 30.0)];
const END: [(f32, f32); 5] = [(0.0, 7.0), (4.4, 7.0), (5.0, 8.2), (0.7, 21.4), (0.0, 22.0)];
const LIGHT: Vec2 = Vec2::new(-0.6, -0.8);
pub const KNOB_AT: f32 = 34.0;
pub const KNOB_R: f32 = 10.0;
const MARK: f32 = 1.9;
/// A handle this small on screen has no room for a mark.
const MARK_FROM: f32 = 0.6;

fn fill(pts: Vec<Vec2>, tone: Tone) -> Piece {
    Piece { pts, stroke: None, tone }
}

/// `profile` laid along root to tip between the fractions `from` and `to` of its radius, `scale` of full size.
fn lathe(profile: &[(f32, f32)], [root, tip]: [Vec2; 2], scale: f32, from: f32, to: f32) -> Vec<Vec2> {
    let along = (tip - root) / feel::SHORT_ARROW;
    let side = along.try_normalize().map_or(Vec2::ZERO, |d| d.perp()) * scale;
    let edge = |k: f32| move |(r, y): &(f32, f32)| root + along * *y + side * *r * k;
    profile.iter().map(edge(to)).chain(profile.iter().rev().map(edge(from))).collect()
}

fn turned(profile: &[(f32, f32)], line: [Vec2; 2], scale: f32) -> Vec<Piece> {
    let side = (line[1] - line[0]).try_normalize().map_or(Vec2::Y, |d| d.perp());
    let to_light = if side.dot(LIGHT) >= 0.0 { 1.0 } else { -1.0 };
    vec![
        fill(lathe(&feel::outset(profile, feel::PUSH_OUTLINE), line, scale, -1.0, 1.0), Tone::Rim),
        fill(lathe(profile, line, scale, -1.0, 1.0), Tone::Base),
        fill(lathe(profile, line, scale, 0.35 * to_light, to_light), Tone::Lit),
        fill(lathe(profile, line, scale, -0.4 * to_light, -to_light), Tone::Shade),
    ]
}

fn ball(c: Vec2, r: f32) -> Vec<Piece> {
    vec![
        fill(disc(c, r + feel::PUSH_OUTLINE), Tone::Rim),
        fill(disc(c, r), Tone::Shade),
        fill(disc(c + LIGHT * r * 0.1, r * 0.9), Tone::Base),
        fill(disc(c + LIGHT * r * 0.42, r * 0.42), Tone::Lit),
    ]
}

/// The corner of a part seen from the front: left sharp, rounded or cut.
fn corner(kind: Option<Treatment>) -> Vec<Vec2> {
    let (low, high) = (4.6, -4.2);
    let cut = 7.0;
    let mut pts = vec![Vec2::new(high, low)];
    match kind {
        None => pts.push(Vec2::new(high, high)),
        Some(Treatment::Chamfer) => pts.extend([Vec2::new(high, high + cut), Vec2::new(high + cut, high)]),
        Some(Treatment::Fillet) => pts.extend((0..=8).map(|i| {
            let a = std::f32::consts::PI + i as f32 / 8.0 * std::f32::consts::FRAC_PI_2;
            Vec2::new(high + cut, high + cut) + Vec2::from_angle(a) * cut
        })),
    }
    pts.push(Vec2::new(low, high));
    pts
}

fn chevron(at: Vec2, dir: Vec2, size: f32) -> Vec<Vec2> {
    let side = dir.perp() * size;
    vec![at - dir * size * 0.5 + side, at + dir * size * 0.5, at - dir * size * 0.5 - side]
}

fn mark(grip: HandleKind, c: Vec2, dir: Vec2, scale: f32) -> Vec<Piece> {
    let line = |pts: Vec<Vec2>| Piece {
        pts: pts.iter().map(|p| c + *p * scale).collect(),
        stroke: Some(MARK * scale),
        tone: Tone::Rim,
    };
    match grip {
        HandleKind::Blend(kind) => vec![line(corner(kind))],
        HandleKind::Round => {
            let mut ring = disc(Vec2::ZERO, 4.0);
            ring.push(ring[0]);
            vec![line(ring), line(vec![Vec2::new(-4.8, 4.8), Vec2::new(4.8, -4.8)])]
        }
        HandleKind::Slide => vec![line(chevron(dir * 4.0, dir, 3.4)), line(chevron(-dir * 4.0, -dir, 3.4))],
        HandleKind::Pull | HandleKind::End => Vec::new(),
    }
}

fn pieces(grip: HandleKind, root: Vec2, tip: Vec2, scale: f32) -> Vec<Piece> {
    let line = [root, tip];
    let profile = match grip {
        HandleKind::Pull => &ARROW[..],
        HandleKind::End => &END[..],
        HandleKind::Blend(_) | HandleKind::Round | HandleKind::Slide => {
            let c = root + (tip - root) * (KNOB_AT / feel::SHORT_ARROW);
            let dir = (tip - root).try_normalize().unwrap_or(Vec2::X);
            let mut out = if root.distance(tip) < 1.0 { Vec::new() } else { turned(&STEM, line, scale) };
            out.extend(ball(c, KNOB_R * scale));
            if scale >= MARK_FROM {
                out.extend(mark(grip, c, dir, scale));
            }
            return out;
        }
    };
    // Looked at along its own way an arrow is a dot.
    if root.distance(tip) < 1.0 {
        return ball(root, 5.0 * scale);
    }
    turned(profile, line, scale)
}

/// The handle from `root` to `tip` at `scale` of full size, shaded from `color` over a `bg` rim.
pub(in crate::viewport) fn drag_handle(
    window: &mut Window,
    grip: HandleKind,
    [root, tip]: [Vec2; 2],
    scale: f32,
    [color, bg]: [Hsla; 2],
) {
    for p in pieces(grip, root, tip, scale) {
        let ink = match p.tone {
            Tone::Rim => bg,
            Tone::Base => color,
            Tone::Lit => Hsla { l: color.l + (1.0 - color.l) * 0.38, ..color },
            Tone::Shade => Hsla { l: color.l * 0.74, ..color },
        };
        shape(window, &p.pts, p.stroke.map(|w| (w, 0.0)), ink);
    }
}
