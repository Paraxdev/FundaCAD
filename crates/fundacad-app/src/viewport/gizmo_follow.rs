//! A new extrude's or Press/Pull's depth following the cursor from where it took over, along the normal, until a value
//! is typed or the taper is grabbed. Inward past zero reads as a cut.

use glam::{Vec2, Vec3};
use gpui::{Context, Pixels, Point};
use serde_json::{json, Value};

use super::{kind, Kind};
use crate::tools;
use crate::viewport::Viewport;

/// Rays closer to the axis than this cosine read the cursor off the screen instead of off the axis.
pub const DOWN_AXIS: f32 = 0.95;

const AXIS_SAMPLE: f32 = 40.;

/// Project a fixed screen length. Looking down a face normal, up moves toward the viewer.
pub(super) fn screen_axis(along: Vec2, toward: bool) -> Vec2 {
    if along.length_squared() > 36. {
        along
    } else if toward {
        Vec2::NEG_Y * AXIS_SAMPLE
    } else {
        Vec2::Y * AXIS_SAMPLE
    }
}

/// manipulator.ts axisDragDistance: where the cursor's ray passes the line `anchor + axis * t`. Looking nearly down
/// the axis it measures the cursor along the axis's screen projection instead, and with no screen extent at all the
/// vertical motion drives it, up toward the viewer.
pub fn axis_drag_distance(
    anchor: Vec3,
    axis: Vec3,
    (o, d): (Vec3, Vec3),
    cursor: Vec2,
    screen: impl Fn(Vec3) -> Option<Vec2>,
    world_per_px: f32,
) -> Option<f32> {
    if d.dot(axis).abs() < DOWN_AXIS {
        return super::super::drag::axis_travel(anchor, axis, o, d);
    }
    let step = world_per_px * AXIS_SAMPLE;
    let p0 = screen(anchor)?;
    let along = screen_axis(screen(anchor + axis * step)? - p0, axis.dot(d) < 0.);
    Some((cursor - p0).dot(along) * step / along.length_squared())
}

/// The extrude at the depth `reach`, kept to a thousandth as buildFeature writes it. Its sign is the cut's.
pub fn followed(f: &Value, reach: f32) -> Value {
    let mut out = f.clone();
    out["distance"] = json!((f64::from(reach) * 1000.0).round() / 1000.0 + 0.0);
    out
}

/// The kinds whose new depth follows the cursor: an extrude, and a Press/Pull on its face arrow.
pub fn follows(f: &Value) -> bool {
    match kind(f) {
        Some(Kind::Extrude) => true,
        Some(Kind::OffsetFace) => f.get("type").and_then(Value::as_str) == Some("press-pull"),
        _ => false,
    }
}

/// The depth at the cursor's `reach`, and the reach it counts from: the first reach taken stands for `depth`, so the
/// follow carries on from the value as it was and not from the arrow's root.
pub fn follow_depth(from: Option<f32>, depth: f32, reach: f32) -> (f32, f32) {
    let from = from.unwrap_or(reach - depth);
    (from, reach - from)
}

impl Viewport {
    /// The running extrude's depth field while it still follows the cursor: a new extrude, not one reopened, past
    /// its profile pick, with nothing typed and the taper not taken.
    pub fn extrude_follow_key(&self) -> Option<String> {
        let tool = self.tool.as_ref().filter(|t| t.arm.is_none() && !self.gizmo.held)?;
        let f = tools::feature(self.doc()?, &tool.feature)?;
        let fresh = tools::feature(&tool.before, &tool.feature).is_none();
        (fresh && follows(f) && !self.round_push()).then(|| format!("f:{}:distance", tool.feature))
    }

    /// A value typed into the field `key` stops the depth following the cursor when it is the extrude's depth.
    pub fn field_typed(&mut self, key: &str) {
        if self.extrude_follow_key().as_deref() == Some(key) {
            self.gizmo.held = true;
        }
    }

    pub(in crate::viewport) fn follow_held(&self) -> bool {
        self.gizmo.held
    }

    /// Back to picking the extrude's profiles lets the next depth follow again, as dim.show starts its fields afresh.
    pub(in crate::viewport) fn set_follow_held(&mut self, held: bool) {
        self.gizmo.held = held;
        self.gizmo.follow_from = None;
    }

    /// gizmoMoveStep at the extrude's arrow, what Up and Down step its depth field by.
    pub fn extrude_depth_step(&self, fine: bool) -> Option<f64> {
        self.world_per_px(self.gizmo.pivot).map(|w| super::feel::move_step(w, fine))
    }

    /// Use the same vertical fallback as axis_drag_distance when looking straight at the face.
    /// Keep a full screen-space handle even if the projected normal is very short.
    pub(in crate::viewport) fn face_handle_px(&self, anchor: Vec3, axis: Vec3) -> Option<(Vec2, Vec2)> {
        let root = self.project(anchor)?;
        let step = self.world_per_px(anchor)? * AXIS_SAMPLE;
        let along = self.project(anchor + axis * step)? - root;
        let toward = self.ray_at(self.to_screen(anchor)?).1.dot(axis) < 0.;
        let dir = screen_axis(along, toward).normalize();
        Some((root, root + dir * super::feel::SHORT_ARROW * self.handle_scale(anchor)))
    }

    /// The depth arrow's reading, axisDragDistance as extrudeTool.ts drags it, so it still slides looking down the
    /// normal.
    pub(super) fn extrude_reading(&self, at: Vec3, position: Point<Pixels>) -> Option<f64> {
        let wpp = self.world_per_px(at)?;
        let screen = |w: Vec3| self.to_screen(w).map(|p| Vec2::new(p.x.as_f32(), p.y.as_f32()));
        let cursor = Vec2::new(position.x.as_f32(), position.y.as_f32());
        let reach = axis_drag_distance(at, self.gizmo.normal, self.ray_at(position), cursor, screen, wpp)?;
        reach.is_finite().then_some(f64::from(reach))
    }

    pub(super) fn extrude_follow(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.extrude_follow_key().is_none() {
            return;
        }
        let Some((kind, f, _)) = self.gizmo_target() else { return };
        let (pivot, normal) = (self.gizmo.pivot, self.gizmo.normal);
        let Some(wpp) = self.world_per_px(pivot) else { return };
        let screen = |w: Vec3| self.to_screen(w).map(|p| Vec2::new(p.x.as_f32(), p.y.as_f32()));
        let cursor = Vec2::new(position.x.as_f32(), position.y.as_f32());
        let Some(reach) = axis_drag_distance(pivot, normal, self.ray_at(position), cursor, screen, wpp) else { return };
        if !reach.is_finite() {
            return;
        }
        let depth = f.get("distance").and_then(Value::as_f64).unwrap_or(0.0) as f32;
        let (from, mut depth) = follow_depth(self.gizmo.follow_from, depth, reach);
        self.gizmo.follow_from = Some(from);
        if kind == Kind::OffsetFace {
            depth = crate::edgedrag::follow::follow(f64::from(depth), f64::NAN, f64::from(wpp), false) as f32;
        }
        let next = followed(&f, depth);
        let revision = self.gizmo_apply(&next, cx);
        if super::super::reach::stretches(&f) {
            self.reach_step(&f, &next, revision, [pivot, normal]);
        }
    }
}
