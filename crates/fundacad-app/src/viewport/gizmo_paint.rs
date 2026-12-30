//! Drawing the gizmo: FundaCAD 1's handles (moveTool.ts, manipulator.ts) and the dial a held ring shows
//! (rotateDial.ts).

use glam::{Vec2, Vec3};
use gpui::{
    div, point, px, rgb, AnyElement, App, FontWeight, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Point,
    Styled, Window,
};

use super::{feel, parts, Handle};
use crate::viewport::Viewport;

const WHITE: u32 = 0xffffff;
const DIAL_STEPS: usize = 120;
const DISC_STEPS: usize = 20;

pub(in crate::viewport) fn shape(window: &mut Window, pts: &[Vec2], stroke: Option<(f32, f32)>, color: Hsla) {
    if pts.len() < 2 {
        return;
    }
    let mut b = match stroke {
        Some((w, dash)) if dash > 0.0 => PathBuilder::stroke(px(w)).dash_array(&[px(dash), px(dash * 0.75)]),
        Some((w, _)) => PathBuilder::stroke(px(w)),
        None => PathBuilder::fill(),
    };
    b.move_to(point(px(pts[0].x), px(pts[0].y)));
    for v in &pts[1..] {
        b.line_to(point(px(v.x), px(v.y)));
    }
    if stroke.is_none() {
        b.close();
    }
    if let Ok(p) = b.build() {
        window.paint_path(p, color);
    }
}

pub(super) fn disc(c: Vec2, r: f32) -> Vec<Vec2> {
    (0..DISC_STEPS).map(|i| c + Vec2::from_angle(i as f32 / DISC_STEPS as f32 * std::f32::consts::TAU) * r).collect()
}

/// The lathed push handle seen side on: `profile` laid along root to tip, its radius across, `scale` of full size.
fn lathe(profile: &[(f32, f32)], root: Vec2, tip: Vec2, scale: f32) -> Vec<Vec2> {
    let along = (tip - root) / feel::SHORT_ARROW;
    let side = along.try_normalize().map_or(Vec2::ZERO, |d| d.perp()) * scale;
    let right = profile.iter().map(|(r, y)| root + along * *y + side * *r);
    let left = profile.iter().rev().map(|(r, y)| root + along * *y - side * *r);
    right.chain(left).collect()
}

/// manipulator.ts createDragHandle seen side on from `root` to `tip` at `scale`, `color` over a `bg` outline.
pub(in crate::viewport) fn drag_handle(window: &mut Window, root: Vec2, tip: Vec2, scale: f32, color: Hsla, bg: Hsla) {
    if root.distance(tip) < 1.0 {
        shape(window, &disc(root, (4.5 + feel::PUSH_OUTLINE) * scale), None, bg);
        shape(window, &disc(root, 4.5 * scale), None, color);
    } else {
        let outline = feel::outset(&feel::PUSH_PROFILE, feel::PUSH_OUTLINE);
        shape(window, &lathe(&outline, root, tip, scale), None, bg);
        shape(window, &lathe(&feel::PUSH_PROFILE, root, tip, scale), None, color);
    }
}

/// manipulator.ts createRotationArc seen from the camera: its tube along `arc`, a cone at each end pointing on round
/// the sweep. A cone shortens with the arc's own foreshortening there, so an arc seen edge on keeps a dot of a head.
pub(in crate::viewport) fn taper_arc(window: &mut Window, arc: &[Vec2], color: Hsla) {
    shape(window, arc, Some((2.0 * feel::TAPER_TUBE, 0.0)), color);
    let seg = feel::TAPER_ARC_R * feel::TAPER_SWEEP / feel::TAPER_ARC_STEPS as f32;
    let n = arc.len();
    for (end, prev) in [(arc[0], arc[1]), (arc[n - 1], arc[n - 2])] {
        let step = end - prev;
        let k = (step.length() / seg).min(1.0);
        let dir = step.try_normalize().unwrap_or(Vec2::Y);
        let half = dir * feel::TAPER_HEAD_LEN * 0.5 * k;
        let side = dir.perp() * feel::TAPER_HEAD_R;
        if k < 0.3 {
            shape(window, &disc(end, feel::TAPER_HEAD_R), None, color);
        } else {
            shape(window, &[end + half, end - half + side, end - half - side], None, color);
        }
    }
}

/// rotateDial.ts frame, the same one a ring's reading is taken in.
fn dial_frame(n: Vec3) -> (Vec3, Vec3) {
    let r = if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Z };
    let u = (r - n * r.dot(n)).normalize();
    (u, n.cross(u))
}

impl Viewport {
    /// `idle` and `hot` colour the push handle along a normal, FundaCAD 1's accent handle, `cut` it while its value
    /// takes material away, `bg` its outline; the move and pattern handles keep their own colours.
    pub(in crate::viewport) fn paint_gizmo(&mut self, [idle, hot, cut, bg]: [Hsla; 4], window: &mut Window) {
        let Some((kind, f, at)) = self.shown_gizmo() else { return };
        let Some(mut shapes) = self.gizmo_shapes(kind, &f, at) else { return };
        let grabbed = self.gizmo.drag.as_ref().map(|d| d.handle);
        // The last grabbed handle belongs to a run that has ended once the gizmo is only on the selection.
        let last = self.tool.as_ref().and(self.gizmo.last);
        let lit = if grabbed.is_some() { grabbed } else { self.gizmo.hover.or(last) };
        let look = feel::arrow(kind);
        let order = |h: &Handle| match h {
            Handle::Ring(_) => 0,
            Handle::Arrow(_) => 1,
            Handle::Cube(_) => 2,
            Handle::Plane(_) => 3,
            Handle::Origin | Handle::Free => 4,
            Handle::Push(_) => 5,
            Handle::Taper => 6,
        };
        shapes.sort_by_key(|(h, _)| order(h));
        if kind == super::Kind::Datum && grabbed.is_none() {
            if let Some(c) = self.to_screen(at).map(|s| Vec2::new(s.x.as_f32(), s.y.as_f32())) {
                let rim: Vec<Vec2> = (0..=128)
                    .map(|i| c + Vec2::from_angle(i as f32 / 128.0 * std::f32::consts::TAU) * super::datum::RIM_PX)
                    .collect();
                shape(window, &rim, Some((1.0, 0.0)), Hsla::from(rgb(WHITE)).opacity(super::datum::RIM_OPACITY));
            }
        }
        if kind == super::Kind::Extrude {
            self.paint_taper_guide(&f, window);
        }
        let hidden = if kind == super::Kind::Extrude && self.hidden_by_model(at) {
            super::outline::HIDDEN_HANDLE_OPACITY
        } else {
            1.0
        };
        for (h, line) in &shapes {
            let on = lit == Some(*h);
            match (*h, line.as_slice()) {
                (Handle::Ring(k), _) => {
                    let r = feel::ring_look(*h, self.gizmo.hover, grabbed);
                    let color = if r.held { feel::hot() } else { feel::axis(k) };
                    shape(window, line, Some((r.width, 0.0)), color.opacity(r.opacity));
                }
                (Handle::Arrow(k), &[root, tip]) => {
                    let color = match parts::chosen(kind, &f, k) {
                        Some(true) => feel::hot(),
                        Some(false) => {
                            let c = if self.gizmo.hover == Some(*h) || grabbed == Some(*h) {
                                feel::hot()
                            } else {
                                feel::axis(k)
                            };
                            c.opacity(feel::UNCHOSEN_OPACITY)
                        }
                        None if on => feel::hot(),
                        None => feel::axis(k),
                    };
                    let dir = (tip - root).try_normalize().unwrap_or(Vec2::X);
                    // Seen end on, an arrow can be shorter on screen than its head.
                    let base = tip - dir * look.head.min(tip.distance(root));
                    shape(window, &[root, base], Some((look.shaft, 0.0)), color);
                    let side = dir.perp() * look.head_r;
                    shape(window, &[tip, base + side, base - side], None, color);
                }
                (Handle::Cube(k), hull) => {
                    shape(window, hull, None, if on { feel::hot() } else { feel::axis(k) });
                }
                (Handle::Plane(n), quad) if quad.len() >= 4 => {
                    let c = quad[..4].iter().copied().sum::<Vec2>() / 4.0;
                    let k = feel::PLANE_SIZE / feel::PLANE_HIT;
                    let small: Vec<Vec2> = quad[..4].iter().map(|p| c + (*p - c) * k).collect();
                    let opacity = if on { feel::PLANE_HOT_OPACITY } else { feel::PLANE_OPACITY };
                    shape(window, &small, None, feel::axis(n).opacity(opacity));
                }
                (Handle::Origin, &[c]) => {
                    let free = self.gizmo.drag.as_ref().filter(|d| d.handle == Handle::Free);
                    let color = match (on || free.is_some(), self.gizmo.snapped) {
                        _ if free.is_some_and(|d| d.snapped) => feel::SNAPPED,
                        (true, _) => feel::HOT,
                        (false, true) => feel::SNAPPED,
                        (false, false) => feel::ORIGIN_IDLE,
                    };
                    shape(window, &disc(c, feel::ORIGIN_R), None, rgb(color).into());
                }
                (Handle::Push(_), &[root, tip]) => {
                    let scale = self.world_per_px(at).map_or(1.0, |w| self.push_scale_at(kind, w));
                    let color = match (on, parts::push_tone(kind, &f).1) {
                        (true, _) => hot,
                        (false, true) => cut,
                        (false, false) => idle,
                    };
                    drag_handle(window, root, tip, scale, color.opacity(hidden), bg.opacity(hidden));
                }
                (Handle::Taper, arc) if arc.len() >= 2 => {
                    // Red once the walls undercut, a negative taper no mould can draw.
                    let undercut = f.get("taper").and_then(serde_json::Value::as_f64).is_some_and(|t| t < 0.0);
                    let color = match (on, undercut) {
                        (true, _) => hot,
                        (false, true) => cut,
                        (false, false) => idle,
                    };
                    taper_arc(window, arc, color.opacity(hidden));
                }
                _ => {}
            }
        }
        self.paint_dial(window);
    }

    /// extrudeTool.ts's dashed taper guide, from the straight wall to the leaning one, so the angle reads on the model.
    fn paint_taper_guide(&self, f: &serde_json::Value, window: &mut Window) {
        let g = &self.gizmo;
        let out = if parts::push_tone(super::Kind::Extrude, f).0 { -g.normal } else { g.normal };
        let Some(pts) = super::taper_guide(f, g.pivot, g.side, out, g.reach) else { return };
        let screen: Option<Vec<Vec2>> =
            pts.iter().map(|p| self.to_screen(*p).map(|s| Vec2::new(s.x.as_f32(), s.y.as_f32()))).collect();
        if let Some(line) = screen {
            let white = Hsla::from(rgb(WHITE)).opacity(feel::TAPER_GUIDE_OPACITY);
            shape(window, &line, Some((1.0, feel::TAPER_GUIDE_DASH)), white);
        }
    }

    /// The dial a held ring shows: a dashed circle with ticks, arms out to where the turn began and where it is now,
    /// and the swept wedge between them.
    fn paint_dial(&self, window: &mut Window) {
        let Some(d) = &self.gizmo.drag else { return };
        let Handle::Ring(k) = d.handle else { return };
        let Some(wpp) = self.world_per_px(d.at) else { return };
        let (u, v) = dial_frame(d.axis);
        let r = feel::DIAL_RADIUS * wpp;
        let at_deg = |deg: f64, out: f32| {
            let a = deg.to_radians() as f32;
            self.to_screen(d.at + (u * a.cos() + v * a.sin()) * out).map(|s| Vec2::new(s.x.as_f32(), s.y.as_f32()))
        };
        let Some(centre) = self.to_screen(d.at).map(|s| Vec2::new(s.x.as_f32(), s.y.as_f32())) else { return };
        let white = |o: f32| Hsla::from(rgb(WHITE)).opacity(o);
        let swept = d.turned.abs().min(360.0);
        if swept > 0.0 {
            let n = (swept.ceil() as usize).max(2);
            let mut fan = vec![centre];
            fan.extend((0..=n).filter_map(|i| at_deg(d.first + d.turned * i as f64 / n as f64, r)));
            shape(window, &fan, None, feel::axis(k).opacity(feel::DIAL_WEDGE_OPACITY));
        }
        let circle: Vec<Vec2> =
            (0..=DIAL_STEPS).filter_map(|i| at_deg(i as f64 * 360.0 / DIAL_STEPS as f64, r)).collect();
        shape(window, &circle, Some((1.0, 4.0)), white(feel::DIAL_CIRCLE_OPACITY));
        let every = if d.step.as_deref() == Some(&feel::format_turn(1.0)) { 5 } else { 15 };
        for deg in (0..360).step_by(every) {
            let len = if deg % 90 == 0 { feel::DIAL_MAJOR_TICK } else { feel::DIAL_TICK };
            if let (Some(a), Some(b)) = (at_deg(deg as f64, r), at_deg(deg as f64, r - len * wpp)) {
                shape(window, &[a, b], Some((1.0, 0.0)), white(feel::DIAL_CIRCLE_OPACITY));
            }
        }
        for deg in [d.first, d.first + d.turned] {
            if let Some(p) = at_deg(deg, r) {
                shape(window, &[centre, p], Some((1.0, 0.0)), white(feel::DIAL_ARM_OPACITY));
            }
        }
    }

    /// The held ring's readout, past the dial's leading edge.
    pub(in crate::viewport) fn gizmo_layer(&self, cx: &App) -> Option<AnyElement> {
        let d = self.gizmo.drag.as_ref()?;
        let Handle::Ring(_) = d.handle else { return None };
        let wpp = self.world_per_px(d.at)?;
        let (u, v) = dial_frame(d.axis);
        let a = (d.first + d.turned).to_radians() as f32;
        let p =
            self.to_screen(d.at + (u * a.cos() + v * a.sin()) * (feel::DIAL_RADIUS + feel::DIAL_LABEL_OUT) * wpp)?;
        Some(readout(p - self.win.bounds.origin, feel::format_turn(d.turned), cx))
    }
}

/// A gizmo drag's value in a pill centred on `at`, relative to the viewport.
pub(super) fn readout(at: Point<Pixels>, text: String, cx: &App) -> AnyElement {
    use crate::prefs::label_size;
    use crate::theme::{ActiveTheme, FS_MICRO};
    let t = cx.theme();
    let k = label_size::scale();
    let (w, h) = (96.0 * k, 24.0 * k);
    div()
        .absolute()
        .left(at.x - px(w / 2.0))
        .top(at.y - px(h / 2.0))
        .w(px(w))
        .h(px(h))
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .px(px(7.))
                .py(px(1.))
                .rounded_full()
                .bg(Hsla::from(t.panel))
                .border_1()
                .border_color(Hsla::from(t.accent))
                .text_size(label_size::font(FS_MICRO))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(Hsla::from(t.text))
                .child(text),
        )
        .into_any_element()
}
