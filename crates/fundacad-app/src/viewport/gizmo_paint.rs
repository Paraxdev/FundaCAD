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

pub(super) fn shape(window: &mut Window, pts: &[Vec2], stroke: Option<(f32, f32)>, color: Hsla) {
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
        let Some((kind, f, at)) = self.gizmo_target() else { return };
        let Some(mut shapes) = self.gizmo_shapes(kind, &f, at) else { return };
        let grabbed = self.gizmo.drag.as_ref().map(|d| d.handle);
        let lit = if grabbed.is_some() { grabbed } else { self.gizmo.hover.or(self.gizmo.last) };
        let look = feel::arrow(kind);
        let order = |h: &Handle| match h {
            Handle::Ring(_) => 0,
            Handle::Arrow(_) => 1,
            Handle::Cube(_) => 2,
            Handle::Plane(_) => 3,
            Handle::Origin => 4,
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
                    let color = match (on, self.gizmo.snapped) {
                        (true, _) => feel::HOT,
                        (false, true) => feel::SNAPPED,
                        (false, false) => feel::ORIGIN_IDLE,
                    };
                    shape(window, &disc(c, feel::ORIGIN_R), None, rgb(color).into());
                }
                (Handle::Push(_), &[root, tip]) => {
                    let scale = self.world_per_px(at).map_or(1.0, |w| self.push_scale_at(w));
                    let color = match (on, parts::push_tone(kind, &f).1) {
                        (true, _) => hot,
                        (false, true) => cut,
                        (false, false) => idle,
                    };
                    if root.distance(tip) < 1.0 {
                        shape(window, &disc(root, (4.5 + feel::PUSH_OUTLINE) * scale), None, bg);
                        shape(window, &disc(root, 4.5 * scale), None, color);
                    } else {
                        let outline = feel::outset(&feel::PUSH_PROFILE, feel::PUSH_OUTLINE);
                        shape(window, &lathe(&outline, root, tip, scale), None, bg);
                        shape(window, &lathe(&feel::PUSH_PROFILE, root, tip, scale), None, color);
                    }
                }
                (Handle::Taper, &[c]) => {
                    shape(window, &disc(c, feel::TAPER_R + feel::PUSH_OUTLINE), None, bg);
                    shape(window, &disc(c, feel::TAPER_R), None, if on { hot } else { idle });
                }
                _ => {}
            }
        }
        self.paint_dial(window);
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
        Some(readout(p - self.bounds.origin, feel::format_turn(d.turned), cx))
    }
}

/// A gizmo drag's value in a pill centred on `at`, relative to the viewport.
pub(super) fn readout(at: Point<Pixels>, text: String, cx: &App) -> AnyElement {
    use crate::theme::ActiveTheme;
    let t = cx.theme();
    let (w, h) = (96.0, 24.0);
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
                .text_size(px(11.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(Hsla::from(t.text))
                .child(text),
        )
        .into_any_element()
}
