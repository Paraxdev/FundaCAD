//! nodeTool.ts's input: what a press, a move and a release mean while the Node Body tool runs, and where a new node
//! lands. Pure, so the state machine is tested without a window; the view feeds it screen points and hits.

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;

use glam::{DVec3, Vec2};

/// How near a node's dot a press has to land, in pixels.
pub const HIT_PX: f32 = 12.;
/// How far a press travels before it is a drag rather than a click.
pub const DRAG_PX: f32 = 4.;

#[derive(Clone, Debug, PartialEq)]
pub enum Grab {
    /// Nothing under the press: a click places a node.
    Empty,
    /// A node's dot: a click picks it, a drag moves it in the plane facing the view.
    Node(String),
    /// Alt on a node's dot: a drag pulls out a linked copy.
    Pull(String),
    /// One of the picked node's gizmo arrows, 0 to 2: a drag slides it along that axis.
    Axis(usize),
    /// The ring about one of the picked node's own axes: a drag turns it about that axis.
    Ring(usize),
    /// The cube past one of the picked node's arrows: a drag stretches its radius along that axis.
    Cube(usize),
}

/// A handle of the picked node's gizmo under a press, by the node axis it acts along.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Handle {
    Arrow(usize),
    Ring(usize),
    Cube(usize),
}

#[derive(Clone, Debug, PartialEq)]
struct Press {
    at: Vec2,
    grab: Grab,
    shift: bool,
    dragging: bool,
    /// A press on empty space went past DRAG_PX, so its release places nothing.
    travelled: bool,
}

/// What a click asks of the feature.
#[derive(Clone, Debug, PartialEq)]
pub enum Click {
    Select(String),
    /// Link the picked node to this one, then pick it.
    Link(String, String),
    /// Place a node, sized like and linked from the picked one when there is one.
    Place {
        like: Option<String>,
        from: Option<String>,
    },
}

/// What a move asks of the feature.
#[derive(Clone, Debug, PartialEq)]
pub enum Drag {
    /// A drag just began on this grab.
    Begin(Grab),
    /// The drag went on to here.
    To(Vec2),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    pub selected: Option<String>,
    pub link_new: bool,
    press: Option<Press>,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    pub fn new() -> Self {
        Self { selected: None, link_new: true, press: None }
    }

    #[cfg(test)]
    pub fn dragging(&self) -> bool {
        self.press.as_ref().is_some_and(|p| p.dragging)
    }

    /// Where the button went down, while it is held.
    pub fn pressed_at(&self) -> Option<Vec2> {
        self.press.as_ref().map(|p| p.at)
    }

    /// `node` is the dot under the press, `handle` the gizmo handle under it.
    pub fn press(&mut self, at: Vec2, node: Option<String>, handle: Option<Handle>, shift: bool, alt: bool) {
        let grab = match (handle, node) {
            (_, Some(n)) if alt => Grab::Pull(n),
            (Some(Handle::Arrow(a)), None) => Grab::Axis(a),
            (Some(Handle::Ring(a)), None) => Grab::Ring(a),
            (Some(Handle::Cube(a)), None) => Grab::Cube(a),
            (_, Some(n)) => Grab::Node(n),
            (None, None) => Grab::Empty,
        };
        self.press = Some(Press { at, grab, shift, dragging: false, travelled: false });
    }

    pub fn moved(&mut self, at: Vec2) -> Option<Drag> {
        let p = self.press.as_mut()?;
        if p.dragging {
            return Some(Drag::To(at));
        }
        if at.distance(p.at) <= DRAG_PX {
            return None;
        }
        if p.grab == Grab::Empty {
            p.travelled = true;
            return None;
        }
        p.dragging = true;
        Some(Drag::Begin(p.grab.clone()))
    }

    /// Ends a press. A click when it never became a drag.
    pub fn release(&mut self) -> Option<Click> {
        let p = self.press.take()?;
        if p.dragging || p.travelled {
            return None;
        }
        Some(match p.grab {
            Grab::Node(n) | Grab::Pull(n) => match self.selected.clone() {
                Some(s) if p.shift && s != n => Click::Link(s, n),
                _ => Click::Select(n),
            },
            Grab::Axis(_) | Grab::Ring(_) | Grab::Cube(_) => return None,
            Grab::Empty => {
                let from = self.selected.clone().filter(|_| self.link_new);
                Click::Place { like: self.selected.clone(), from }
            }
        })
    }

    #[cfg(test)]
    pub fn cancel_press(&mut self) {
        self.press = None;
    }
}

/// The dot nearest `at` within reach, of `dots` as (id, screen point).
pub fn node_at(dots: &[(String, Vec2)], at: Vec2) -> Option<String> {
    dots.iter()
        .map(|(id, p)| (id, p.distance(at)))
        .filter(|(_, d)| *d <= HIT_PX)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(id, _)| id.clone())
}

/// Where a ray meets the plane through `p` with normal `n`, ahead of the eye.
pub fn plane_hit(origin: DVec3, dir: DVec3, n: DVec3, p: DVec3) -> Option<DVec3> {
    let d = dir.dot(n);
    if d.abs() < 1e-9 {
        return None;
    }
    let t = (p - origin).dot(n) / d;
    (t >= 0.).then(|| origin + dir * t)
}

/// How far along the line through `p` in direction `axis` the ray passes closest.
pub fn axis_param(origin: DVec3, dir: DVec3, p: DVec3, axis: DVec3) -> Option<f64> {
    let (a, b) = (axis.normalize_or_zero(), dir.normalize_or_zero());
    let w = p - origin;
    let ab = a.dot(b);
    let den = 1. - ab * ab;
    if den < 1e-9 {
        return None;
    }
    Some((ab * w.dot(b) - w.dot(a)) / den)
}

/// manipulator.ts axisDragDistance's limit: an axis nearer the line of sight than this has too little screen length
/// to aim along, its arrow and cube collapse onto the centre.
pub const FACING_DOT: f64 = 0.95;
/// ring_angle's limit: a ring seen nearer edge on than this turns by any angle a pixel.
pub const EDGE_ON_DOT: f64 = 0.05;

/// Which of the node's `axes` an arrow and a cube can be grabbed along, seen along `sight`: not those pointing at
/// the eye.
pub fn aimable(axes: [DVec3; 3], sight: DVec3) -> [bool; 3] {
    let s = sight.normalize_or_zero();
    axes.map(|a| a.normalize_or_zero().dot(s).abs() <= FACING_DOT)
}

/// Which of the rings about the node's `axes` can be grabbed, seen along `sight`: not those seen edge on.
pub fn turnable(axes: [DVec3; 3], sight: DVec3) -> [bool; 3] {
    let s = sight.normalize_or_zero();
    axes.map(|a| a.normalize_or_zero().dot(s).abs() >= EDGE_ON_DOT)
}

/// FC1's placeAt past a surface: the picked node's level when the view looks down on it at all, else the upright
/// plane facing the view through it; with none picked the ground when the view sees it, else the plane facing the
/// view through its target. As (normal, point).
pub fn place_plane(view: DVec3, picked: Option<DVec3>, target: DVec3) -> (DVec3, DVec3) {
    if let Some(c) = picked {
        let axis = if view.z.abs() > 0.35 {
            DVec3::Z
        } else if view.x.abs() > view.y.abs() {
            DVec3::X
        } else {
            DVec3::Y
        };
        return (axis, c);
    }
    if view.z.abs() > 0.15 {
        return (DVec3::Z, DVec3::ZERO);
    }
    (view, target)
}

/// How often a handle's drag rebuilds the body at most. FC1 waits 120 ms after the last change; a drag here
/// rebuilds while it goes on as well, at this pace, and once more on release.
pub const REBUILD_GAP_MS: u64 = 60;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flush {
    Now,
    /// Hold the change, and send it this many ms on unless another flush comes first.
    After(u64),
    /// Held already, a flush is on its way.
    Held,
}

/// A drag's rebuilds coalesced: the times, in ms, of the last change sent and of the flush waiting.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Throttle {
    sent: Option<u64>,
    due: Option<u64>,
}

impl Throttle {
    /// A change at `now`: send it, or hold it for the flush the gap allows.
    pub fn change(&mut self, now: u64) -> Flush {
        if self.due.is_some() {
            return Flush::Held;
        }
        match self.sent {
            Some(t) if now < t + REBUILD_GAP_MS => {
                let wait = t + REBUILD_GAP_MS - now;
                self.due = Some(now + wait);
                Flush::After(wait)
            }
            _ => {
                self.sent = Some(now);
                Flush::Now
            }
        }
    }

    /// The held change went out at `now`, by its timer or a release.
    pub fn flushed(&mut self, now: u64) {
        self.sent = Some(now);
        self.due = None;
    }

    #[cfg(test)]
    pub fn holding(&self) -> bool {
        self.due.is_some()
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}
