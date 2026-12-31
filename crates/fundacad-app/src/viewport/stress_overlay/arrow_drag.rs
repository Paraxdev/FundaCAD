//! A drag of a force's arrow, from FundaCAD 1's stressGlyphs.ts and stress.ts: a press on the ball at the arrow's
//! head and a drag in the plane through its root facing the camera sets the load's direction and size. The drag
//! snaps onto the load's own direction, into the face or an axis within SNAP_DEGREES on screen, else takes a custom
//! vector. The panel takes the drag as events, Esc puts the load back.

use glam::{DVec3, Vec2, Vec3};
use gpui::*;

use super::arrows::{force_to_arrow_px, ARROW_MAX_PX, ARROW_MIN_PX, ARROW_UNIT_PX};
use super::probe::pill;
use super::rim::GRAB_R;
use super::round_sig;
use crate::i18n::tr;
use crate::theme::Theme;
use crate::viewport::{OverlayKind, Viewport};

/// The largest force a drag sets, N; past it the field takes a typed value.
pub const FORCE_DRAG_MAX: f64 = 1e6;
pub const SNAP_DEGREES: f64 = 10.;
// stressGlyphs.ts: the grab ball sits half a head back from the tip.
const HEAD_LEN: f64 = 13.;
const DRAG_SLOP_PX: f32 = 3.;

/// A direction the drag may snap to, by its word in the study.
#[derive(Clone, Debug, PartialEq)]
pub struct Snap {
    pub word: &'static str,
    pub dir: [f64; 3],
}

/// What a force's arrow needs to be dragged: its load, its size, N, and its snaps, its own direction first.
#[derive(Clone, Debug, PartialEq)]
pub struct ArrowGrab {
    pub load: u32,
    pub force: f64,
    pub snaps: Vec<Snap>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snapped {
    /// The snap taken, None for a custom vector.
    pub snap: Option<usize>,
    pub dir: DVec3,
    /// World length along `dir`.
    pub length: f64,
}

/// stress.ts snapDrag: `v` is the tip's offset from the root in the plane facing `view`. A snap within `degrees` on
/// screen takes over and the length is measured along it, one facing the camera is skipped. None back on the root.
pub fn snap_drag(v: DVec3, view: DVec3, snaps: &[Snap], degrees: f64) -> Option<Snapped> {
    let vl = v.length();
    if !(vl > 1e-12) {
        return None;
    }
    let cos_max = degrees.to_radians().cos();
    let mut best: Option<(usize, f64, f64)> = None;
    for (i, s) in snaps.iter().enumerate() {
        let d = DVec3::from_array(s.dir);
        let cp = d - view * d.dot(view);
        let cl = cp.length();
        if cl < 0.3 {
            continue;
        }
        let cos = v.dot(cp) / (vl * cl);
        if cos < cos_max || best.is_some_and(|b| cos <= b.2) {
            continue;
        }
        best = Some((i, v.dot(cp) / (cl * cl), cos));
    }
    Some(match best {
        Some((i, length, _)) => Snapped { snap: Some(i), dir: DVec3::from_array(snaps[i].dir), length },
        None => Snapped { snap: None, dir: v / vl, length: vl },
    })
}

fn clamp_px(px: f64) -> f64 {
    px.clamp(ARROW_MIN_PX, ARROW_MAX_PX)
}

fn px_to_force(px: f64) -> f64 {
    (clamp_px(px) / ARROW_UNIT_PX).powi(3)
}

/// stress.ts ForceDragStart: a drag is measured from where it started, so a press and release changes nothing and an
/// arrow capped at its longest still grows and shrinks from the real force.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragStart {
    pub force: f64,
    pub px: f64,
    pub offset_px: f64,
}

/// The start of a drag of an arrow for `force`, pressed `press_px` along it from its root.
pub fn drag_start(force: f64, press_px: Option<f64>) -> DragStart {
    let f = force.abs();
    let px = force_to_arrow_px(f);
    let offset_px = press_px.filter(|p| p.is_finite()).map_or(0., |p| px - p);
    DragStart { force: if f > 0. && f.is_finite() { f } else { px_to_force(px) }, px, offset_px }
}

/// The force for a tip `px` from the root, the press offset added back: the start's force scaled as the arrow's
/// length is, to two significant figures.
pub fn drag_force(start: DragStart, px: f64) -> f64 {
    let ratio = px.max(ARROW_MIN_PX) / start.px;
    round_sig((start.force * ratio.powi(3)).min(FORCE_DRAG_MAX), 2)
}

/// What a drag sets on the load. The force is never negative, the direction carries the sign.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub load: u32,
    /// The snap's word, "custom" for a custom vector.
    pub word: &'static str,
    pub custom: Option<[f64; 3]>,
    pub force: f64,
}

fn round3(v: f64) -> f64 {
    (v * 1000.).round() / 1000. + 0.
}

/// stress.ts forceDragPatch, a custom direction rounded to three decimals, all a hand can aim. A snap onto a custom
/// own direction writes its vector too, as a negative force's arrow points against the load's.
pub fn drag_patch(grab: &ArrowGrab, snapped: &Snapped, world_per_px: f64, start: DragStart) -> Patch {
    let px = if world_per_px > 0. { snapped.length / world_per_px + start.offset_px } else { start.px };
    let word = snapped.snap.and_then(|i| grab.snaps.get(i)).map_or("custom", |s| s.word);
    let custom = (word == "custom").then(|| snapped.dir.to_array().map(round3));
    Patch { load: grab.load, word, custom, force: drag_force(start, px) }
}

/// The readout beside a dragged arrow: its force, and the direction it snapped to by name.
pub fn drag_label(patch: &Patch) -> String {
    let direction = match patch.word {
        "into" => "into",
        "-Z" => "down",
        "+Z" => "up",
        "+X" => "right",
        "-X" => "left",
        "+Y" => "back",
        "-Y" => "front",
        _ => "custom",
    };
    tr!("stress.drag.label", force = patch.force.to_string(), direction = direction)
}

#[derive(Clone, Debug, PartialEq)]
pub enum ArrowEvent {
    Force(Patch),
    /// The drag ended, `cancelled` by Esc when the load should go back.
    End {
        load: u32,
        cancelled: bool,
    },
}

struct Drag {
    grab: ArrowGrab,
    root: Vec3,
    start: DragStart,
    from: Vec2,
    moved: bool,
    label: Option<(Vec2, String)>,
}

#[derive(Default)]
pub struct ArrowDrags {
    hover: bool,
    drag: Option<Drag>,
    events: Vec<ArrowEvent>,
}

impl Viewport {
    fn view_dir(&self) -> Vec3 {
        (self.win.camera.target - self.win.camera.eye()).normalize_or_zero()
    }

    /// The force arrow whose grab ball is nearest `position`, within reach, and its root.
    fn arrow_under(&self, position: Point<Pixels>) -> Option<(usize, Vec3)> {
        let cursor = self.local(position);
        if !self.win.display.shows(OverlayKind::Stress) {
            return None;
        }
        let project = self.screen();
        self.stress
            .arrows
            .iter()
            .enumerate()
            .filter(|(_, a)| a.grab.is_some() && !a.tip_at_root)
            .filter_map(|(i, a)| {
                let root = Vec3::from_array(a.at.map(|c| c as f32));
                let dir = Vec3::from_array(a.dir.map(|c| c as f32)).normalize_or_zero();
                let k = self.stress_world_per_px(root)?;
                let ball = root + dir * ((a.px - HEAD_LEN / 2.) as f32 * k);
                Some((i, root, project(ball)?.distance(cursor)))
            })
            .filter(|(.., d)| *d <= GRAB_R)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(i, root, _)| (i, root))
    }

    /// Where the ray through `position` meets the plane through `root` facing the camera, snapped.
    fn arrow_drag_at(&self, position: Point<Pixels>, root: Vec3, snaps: &[Snap]) -> Option<Snapped> {
        let view = self.view_dir();
        let (origin, dir) = self.ray_at(position);
        let denom = dir.dot(view);
        if denom.abs() < 1e-9 {
            return None;
        }
        let p = origin + dir * ((root - origin).dot(view) / denom);
        snap_drag((p - root).as_dvec3(), view.as_dvec3(), snaps, SNAP_DEGREES)
    }

    /// A press on a force arrow's head starts its drag. True when it took the press.
    pub(in crate::viewport) fn arrow_press(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        let Some((i, root)) = self.arrow_under(position) else { return false };
        let Some(grab) = self.stress.arrows[i].grab.clone() else { return false };
        let k = self.stress_world_per_px(root);
        let press = self.arrow_drag_at(position, root, &grab.snaps).zip(k).map(|(s, k)| s.length / f64::from(k));
        let start = drag_start(grab.force, press);
        let from = self.local(position);
        self.stress.drags.drag = Some(Drag { grab, root, start, from, moved: false, label: None });
        self.hover = None;
        cx.notify();
        true
    }

    /// Moves a drag, or marks the arrow under the cursor. True when the move was the arrow's.
    pub(in crate::viewport) fn arrow_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if self.stress.drags.drag.is_some() {
            self.arrow_drag_to(e, true, cx);
            return true;
        }
        if e.pressed_button.is_some() || self.nav.is_some() {
            return false;
        }
        let hover = self.arrow_under(e.position).is_some();
        if hover != self.stress.drags.hover {
            self.stress.drags.hover = hover;
            cx.notify();
        }
        if hover {
            self.hover = None;
        }
        hover
    }

    /// The drag follows the pointer, with its readout only while the pointer is `inside` the view.
    pub(in crate::viewport) fn arrow_drag_to(&mut self, e: &MouseMoveEvent, inside: bool, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.arrow_end(false, cx);
            return;
        }
        let cursor = self.local(e.position);
        let Some(d) = self.stress.drags.drag.as_ref() else { return };
        if !d.moved && cursor.distance(d.from) <= DRAG_SLOP_PX {
            return;
        }
        let (root, snaps) = (d.root, d.grab.snaps.clone());
        let snapped = self.arrow_drag_at(e.position, root, &snaps).filter(|s| s.length > 0.);
        let k = self.stress_world_per_px(root);
        let Some(d) = self.stress.drags.drag.as_mut() else { return };
        d.moved = true;
        let (Some(snapped), Some(k)) = (snapped, k) else { return };
        let patch = drag_patch(&d.grab, &snapped, f64::from(k), d.start);
        d.label = inside.then(|| (cursor, drag_label(&patch)));
        self.stress.drags.events.push(ArrowEvent::Force(patch));
        cx.notify();
    }

    /// Ends a drag where it is. True when there was one.
    pub(in crate::viewport) fn arrow_release(&mut self, cx: &mut Context<Self>) -> bool {
        self.arrow_end(false, cx)
    }

    fn arrow_end(&mut self, cancelled: bool, cx: &mut Context<Self>) -> bool {
        let Some(d) = self.stress.drags.drag.take() else { return false };
        self.stress.drags.events.push(ArrowEvent::End { load: d.grab.load, cancelled });
        cx.notify();
        true
    }

    pub fn stress_arrow_dragging(&self) -> bool {
        self.stress.drags.drag.is_some()
    }

    /// Esc in a drag: the load goes back to what it was.
    pub fn stress_arrow_cancel(&mut self, cx: &mut Context<Self>) {
        self.arrow_end(true, cx);
    }

    pub fn take_stress_arrow_events(&mut self) -> Vec<ArrowEvent> {
        std::mem::take(&mut self.stress.drags.events)
    }

    /// The arrows were handed again: a drag whose load lost its arrow ends there.
    pub(in crate::viewport) fn drags_follow_arrows(&mut self) {
        let drags = &mut self.stress.drags;
        let arrows = &self.stress.arrows;
        if let Some(d) =
            drags.drag.take_if(|d| !arrows.iter().any(|a| a.grab.as_ref().is_some_and(|g| g.load == d.grab.load)))
        {
            drags.events.push(ArrowEvent::End { load: d.grab.load, cancelled: false });
        }
        if drags.hover && !arrows.iter().any(|a| a.grab.is_some()) {
            drags.hover = false;
        }
    }

    pub(in crate::viewport) fn arrow_left(&mut self) -> bool {
        let drags = &mut self.stress.drags;
        std::mem::take(&mut drags.hover) | drags.drag.as_mut().is_some_and(|d| d.label.take().is_some())
    }

    /// FundaCAD 1's grab over an arrow's head, grabbing through its drag.
    pub(in crate::viewport) fn stress_arrow_cursor(&self) -> Option<CursorStyle> {
        if self.stress.drags.drag.is_some() {
            Some(CursorStyle::ClosedHand)
        } else {
            self.stress.drags.hover.then_some(CursorStyle::OpenHand)
        }
    }

    /// The force beside the cursor through a drag.
    pub(in crate::viewport) fn stress_arrow_layer(&self, t: &Theme) -> Option<AnyElement> {
        let (c, text) = self.stress.drags.drag.as_ref()?.label.as_ref()?;
        let label = pill(t, text.clone()).left(px(c.x + 14.)).top(px(c.y + 14.));
        Some(div().absolute().top_0().left_0().size_full().child(label).into_any_element())
    }
}

#[cfg(test)]
#[path = "arrow_drag_tests.rs"]
mod tests;
