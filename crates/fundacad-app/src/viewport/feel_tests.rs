use std::time::Instant;

use glam::{EulerRot, Quat, Vec2, Vec3};
use gpui::{point, px, Modifiers, MouseButton, MouseMoveEvent, Pixels, Point, TestAppContext};
use serde_json::{json, Value};

use super::{bench, facing, Bench};
use crate::edgedrag::{follow, Treatment};
use crate::plastic::Shape;
use crate::viewport::edge_sharp::DRAG_PX;

/// Off the origin and turned, so no axis of it lines up with the world.
pub(super) fn turned_box() -> Value {
    json!([
        {"id": "bx", "type": "box", "length": 30, "width": 24, "height": 14},
        {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 20, "ry": 15, "rz": 0}
    ])
}

pub(super) fn away(at: Point<Pixels>, by: Vec2) -> Point<Pixels> {
    at + point(px(by.x), px(by.y))
}

impl Bench<'_> {
    /// The middle of the visible straight edge nearest the middle of the view, and its direction on screen.
    pub(super) fn edge_spot(&mut self) -> (Point<Pixels>, Vec2) {
        self.edge_where(|_, _| true)
    }

    /// The lowest visible one, which a pull of the top leaves where it is.
    pub(super) fn low_edge_spot(&mut self) -> (Point<Pixels>, Vec2) {
        let low = self.act(|v, _| v.picking.lines()[0].iter().flatten().map(|p| p.z).fold(f32::INFINITY, f32::min));
        self.edge_where(move |a, b| a.z.min(b.z) < low + 6.0)
    }

    pub(super) fn edge_where(&mut self, take: impl Fn(Vec3, Vec3) -> bool) -> (Point<Pixels>, Vec2) {
        self.act(|v, _| {
            v.scene.bodies[0].warm_sharpness();
            let centre = v.win.bounds.center();
            let project = v.screen();
            let mut all: Vec<(f32, Point<Pixels>, Vec2)> = Vec::new();
            for l in v.picking.lines()[0].iter() {
                let mid = (l[0] + l[l.len() - 1]) * 0.5;
                let (Some(a), Some(b), Some(at)) = (project(l[0]), project(l[l.len() - 1]), v.to_screen(mid)) else {
                    continue;
                };
                if v.sees(mid) && take(l[0], l[l.len() - 1]) {
                    let d = at - centre;
                    all.push((d.x.as_f32().hypot(d.y.as_f32()), at, (b - a).normalize()));
                }
            }
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            (all[0].1, all[0].2)
        })
    }
}

#[gpui::test]
#[ignore = "prints the time one pointer event of a drag takes, with its frame"]
fn the_cost_of_a_pointer_event(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let top = b.find(|s| facing(Vec3::Z)(s) || s.normal.z > 0.8);
    let (edge, along) = b.edge_spot();
    for (name, at, way) in [("face", top.at, Vec2::new(0.0, -1.0)), ("edge", edge, along.perp())] {
        b.down(at);
        let mut steps = Vec::new();
        let mut took: Vec<f64> = (1..=300)
            .map(|i| {
                let to = MouseMoveEvent {
                    position: away(at, way * (6.0 + i as f32 * 0.4)),
                    pressed_button: Some(MouseButton::Left),
                    modifiers: Modifiers::none(),
                };
                let (ms, changed) = b.act(|v, cx| {
                    let (t, was) = (Instant::now(), v.win.changes);
                    v.mouse_move(&to, cx);
                    (t.elapsed().as_secs_f64() * 1e3, v.win.changes != was)
                });
                steps.extend(changed.then_some(ms));
                ms
            })
            .collect();
        assert!(b.act(|v, _| v.edits_held()), "{name} is held");
        b.cx.simulate_keystrokes("escape");
        b.drop_at(at);
        b.built();
        took.sort_by(f64::total_cmp);
        steps.sort_by(f64::total_cmp);
        println!("{name}: median {:.3} ms, p90 {:.3} ms", took[150], took[270]);
        println!("  {} changed the value, median {:.3} ms", steps.len(), steps[steps.len() / 2]);
    }
}

#[gpui::test]
fn a_bare_edge_drag_starts_past_four_px_and_at_zero(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let (edge, along) = b.edge_spot();
    for side in [1.0, -1.0] {
        let way = along.perp() * side;
        b.act(|v, _| v.scene.bodies[0].warm_sharpness());
        b.down(edge);
        let mut held = Vec::new();
        for px_off in [1.0, 2.5, 3.9, 4.2, 5.0] {
            b.to(away(edge, way * px_off));
            held.push(b.act(|v, _| v.blend.as_ref().map(|b| b.signed())));
        }
        assert_eq!(held, [None, None, None, Some(0.0), Some(0.0)]);
        b.drop_at(edge);
        assert!(b.act(|v, _| v.blend.is_none() && !v.blend_open()), "let go at 0 it leaves nothing");
        b.built();
        assert_eq!(b.doc()["features"].as_array().unwrap().len(), 2);
    }
}

/// Within what a target may pull and the number is rounded to.
fn near_px(value: f64, want: f64, per_px: f64, what: &str) {
    let off = 2.05 * per_px + follow::quantum(per_px, false);
    assert!((value - want).abs() <= off, "{what}: {value} for {want}, off by more than {off}");
}

/// The steps of a whole drag along the screen way `by`: small, large, back, and to 100 px exactly.
const STEPS: [f32; 12] = [5.0, 6.0, 7.0, 9.0, 14.0, 23.0, 41.0, 60.0, 59.0, 75.0, 90.0, 100.0];

#[gpui::test]
fn a_face_follows_every_pixel_of_a_whole_drag(app: &mut TestAppContext) {
    let extruded = json!([
        {"id": "sk", "type": "sketch", "plane": "XZ", "entities": [
            {"id": "r1", "type": "rectangle", "x": 9, "y": 6, "width": 20, "height": 12}]},
        {"id": "ex", "type": "extrude", "sketch": "sk", "distance": 14, "operation": "new"}
    ]);
    let plain = json!([
        {"id": "bx", "type": "box", "length": 30, "width": 24, "height": 14},
        {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 0, "ry": 0, "rz": 0}
    ]);
    let cases = [
        (plain, Some(Vec3::Z), "bx", "height"),
        (turned_box(), None, "pp1", "distance"),
        (extruded, Some(Vec3::NEG_Y), "ex", "distance"),
    ];
    for (features, way, id, field) in cases {
        let Some(mut b) = bench(app, features) else { return };
        let s = b.find(|s| match way {
            Some(n) => facing(n)(s),
            None => s.shape == Shape::Flat && s.normal.z > 0.8,
        });
        // Pressed off the middle of the face, a point of it stays under the pointer.
        let (dir, per_px) = b.act(|v, _| {
            let d = v.to_screen(s.point + s.normal).unwrap() - v.to_screen(s.point).unwrap();
            let d = Vec2::new(d.x.as_f32(), d.y.as_f32());
            (d.normalize(), f64::from(1.0 / d.length()))
        });
        b.down(s.at);
        let mut last = None;
        for px in STEPS {
            b.to(away(s.at, dir * px));
            let want = b.act(|v, _| {
                let (o, d) = v.ray_at(away(s.at, dir * px));
                f64::from(crate::viewport::drag::axis_travel(s.point, s.normal, o, d).unwrap())
            });
            let (now, start, rate) =
                b.act(|v, _| v.push.as_ref().map(|p| (p.value, p.grip.start, p.grip.rate)).unwrap());
            assert_eq!(b.feature(id)[field].as_f64(), Some(now), "what is shown is what is kept");
            near_px(now - start, want * rate, per_px * rate.abs(), &format!("{id} at {px}"));
            assert_ne!(last.replace(now), Some(now), "every step of a pixel moves it, {px}");
        }
        b.drop_at(s.at);
        b.built();
    }
}

#[gpui::test]
fn a_press_off_the_middle_does_not_move_the_value(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let top = b.find(|s| s.shape == Shape::Flat && s.normal.z > 0.8);
    b.down(top.at);
    b.to(away(top.at, Vec2::new(20.0, 0.0)));
    b.to(top.at);
    let still = b.act(|v, _| v.push.as_ref().map(|p| p.value == p.grip.start));
    assert_eq!(still, Some(true), "back where it was pressed the face stands where it stood");
    b.drop_at(top.at);
    b.built();

    let (edge, _) = b.edge_spot();
    b.cx.simulate_click(edge, Default::default());
    let (at, axis, anchor) = b.act(|v, _| {
        let t = v.blend_target().unwrap();
        let axis = v.handle_way(t.anchor, t.tangent).axis(Treatment::Fillet);
        (v.handle_px(t.anchor, axis).unwrap(), axis, t.anchor)
    });
    let off = (at.1 - at.0).normalize().perp() * 3.0;
    let knob = b.act(|v, _| v.win.bounds.origin) + point(px(at.1.x + off.x), px(at.1.y + off.y));
    b.down(knob);
    let dir = (at.1 - at.0).normalize();
    b.to(away(knob, dir * 5.0));
    let (held, want, per_px) = b.act(|v, _| {
        let per_px = radius_per_px(v, anchor, axis);
        (v.blend.as_ref().expect("the arrow is held").signed(), 5.0 * per_px, per_px)
    });
    near_px(held, want, per_px, &format!("the arrow along {axis}"));
    b.to(knob);
    assert_eq!(b.act(|v, _| v.blend.as_ref().map(|b| b.signed())), Some(0.0));
    b.cx.simulate_keystrokes("escape");
    b.drop_at(knob);
}

#[gpui::test]
fn an_edge_follows_every_pixel_of_a_whole_drag_at_three_angles(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    for eye in [Vec3::new(0.55, -0.65, 0.5), Vec3::new(-0.8, -0.3, 0.35), Vec3::new(0.2, -0.95, 0.75)] {
        b.look(eye);
        let (edge, along) = b.edge_spot();
        let grab = b.act(|v, _| v.edge_under(edge).unwrap());
        let (anchor, way, per_px, dir) = b.act(|v, _| {
            let (p, t, _) = v.edge_spot(grab.bi, grab.ei, v.local(edge)).unwrap();
            let way = v.handle_way(p, Some(t));
            let o = v.project(p).unwrap();
            let to = v.project(p + way.axis(Treatment::Fillet)).unwrap() - o;
            let across = along.perp() * along.perp().dot(to).signum();
            (p, way, v.mm_per_px(p), across)
        });
        for (side, rate) in [(1.0, way.rates(Treatment::Fillet)[0]), (-1.0, way.rates(Treatment::Fillet)[1])] {
            b.act(|v, _| v.scene.bodies[0].warm_sharpness());
            b.down(edge);
            for px in STEPS {
                b.to(away(edge, dir * side * px));
                let now = b.act(|v, _| {
                    let picks = &v.picking.selection.picks;
                    let Some(b) = v.blend.as_ref() else {
                        panic!("{eye} {side} {px}: {picks:?} {:?} {:?}", v.push.as_ref().map(|p| p.value), v.said)
                    };
                    b.signed()
                });
                let limit = b.act(|v, _| crate::edgedrag::drag_limit(Some(v.radius as f64 * 2.0)));
                let want = f64::from(px - DRAG_PX) * per_px * rate;
                near_px(now * f64::from(side), want.min(limit), per_px * rate, &format!("{eye} {side} at {anchor}"));
            }
            b.cx.simulate_keystrokes("escape");
            b.drop_at(edge);
            b.built();
        }
    }
}

fn turn() -> Quat {
    Quat::from_euler(EulerRot::XYZ, 20f32.to_radians(), 15f32.to_radians(), 0.0)
}

/// The radius a square corner of the turned box gains per pixel along the arrow's `axis`, its round's face 1:1 with
/// the pointer: the middle of the face moves (1/sin 45 - 1) mm per mm of radius, its rim on a face 1 mm.
fn radius_per_px(v: &crate::viewport::Viewport, anchor: Vec3, axis: Vec3) -> f64 {
    let on_face = [Vec3::X, Vec3::Y, Vec3::Z].iter().any(|a| (turn() * *a).dot(axis).abs() > 0.999);
    let rate = if on_face { 1.0 } else { 1.0 / (std::f64::consts::SQRT_2 - 1.0) };
    let px = (v.project(anchor + axis * 0.1).unwrap() - v.project(anchor).unwrap()).length() * 10.0;
    rate / f64::from(px)
}

/// The middle of the turned box's upright edge nearest the eye.
fn corner() -> Vec3 {
    turn() * Vec3::new(15.0, -12.0, 0.0) + Vec3::new(7.0, -4.0, 9.0)
}

fn rounded_box() -> Value {
    let mut f = turned_box();
    f.as_array_mut().unwrap().insert(
        1,
        json!(
        {"id": "f1", "type": "fillet", "radius": 3, "edges": [{"kind": "edge", "by": "nearest", "point": [15, -12, 0], "body": "body1"}]}),
    );
    f
}

#[gpui::test]
fn a_new_round_and_one_that_is_there_grow_the_same_way(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, rounded_box()) else { return };
    assert_eq!(b.errors(), Vec::<String>::new());
    let s = b.find(|s| matches!(s.shape, Shape::Round { .. }));
    let radius = |b: &mut Bench| b.feature("f1")["radius"].as_f64().unwrap();
    b.down(s.at);
    b.to(away(s.at, Vec2::new(5.0, 0.0)));
    let (axis, rate) = b.act(|v, _| v.push.as_ref().map(|p| (p.axis, p.grip.rate)).unwrap());
    let edge = corner();
    let into = s.point - edge;
    assert!(into.dot(axis) > 0.0, "it grows away from the edge, {axis} from {edge} to {s:?}");
    let (dir, per_px) = b.act(|v, _| {
        let d = v.to_screen(s.point + axis).unwrap() - v.to_screen(s.point).unwrap();
        let d = Vec2::new(d.x.as_f32(), d.y.as_f32());
        (d.normalize(), f64::from(1.0 / d.length()))
    });
    for px in STEPS.iter().map(|p| p * 0.2) {
        b.to(away(s.at, dir * px));
        let want = b.act(|v, _| {
            let (o, d) = v.ray_at(away(s.at, dir * px));
            f64::from(crate::viewport::drag::axis_travel(s.point, axis, o, d).unwrap())
        });
        let now = radius(&mut b);
        near_px(now - 3.0, want * rate, per_px * rate, "existing round");
        assert!(now > 3.0 - per_px * rate);
    }
    b.cx.simulate_keystrokes("escape");
    b.drop_at(s.at);
    b.built();

    // A sharp edge of the same box, from where the eye is, has the same rates for the same corner.
    let (edge, _) = b.edge_spot();
    let grab = b.act(|v, _| v.edge_under(edge).unwrap());
    let way = b.act(|v, _| {
        let (p, t, _) = v.edge_spot(grab.bi, grab.ei, v.local(edge)).unwrap();
        v.handle_way(p, Some(t))
    });
    let rates = [1.0, 1.0 / (std::f64::consts::SQRT_2 - 1.0)];
    assert!(rates.iter().any(|r| (r - rate).abs() < 0.03), "{rate}");
    assert!(way.rates(Treatment::Fillet)[0] >= 1.0 - 1e-3, "{way:?}");
}

#[gpui::test]
fn the_fillet_arrow_follows_every_pixel_of_a_whole_drag(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let round = json!({"id": "f1", "type": "fillet", "radius": 3, "edges": [
        {"kind": "edge", "by": "nearest", "point": corner().to_array(), "body": "body1"}]});
    b.act(|v, cx| {
        let add = move |d: &mut crate::tools::Doc| crate::tools::insert(d, round.clone());
        v.begin_tool("Fillet".into(), "Add Fillet".into(), "f1".into(), Vec::new(), add, cx).unwrap();
    });
    b.built();
    let (at, per_px) = b.act(|v, _| {
        let f = v.blend_handle_frame().expect("the arrow is up");
        (v.handle_px(f.anchor, f.axis()).unwrap(), radius_per_px(v, f.anchor, f.axis()))
    });
    let dir = (at.1 - at.0).normalize();
    // Off the arrow's middle, and nothing jumps.
    let grip = at.0.lerp(at.1, 0.8) + dir.perp() * 2.0;
    let from = b.act(|v, _| v.win.bounds.origin) + point(px(grip.x), px(grip.y));
    b.down(from);
    let read = |b: &mut Bench| b.feature("f1")["radius"].as_f64().unwrap_or(f64::NAN);
    b.to(from);
    assert_eq!(read(&mut b), 3.0);
    for px in STEPS.iter().map(|p| p * 0.2) {
        b.to(away(from, dir * px));
        near_px(read(&mut b) - 3.0, f64::from(px) * per_px, per_px, "arrow");
    }
    b.drop_at(from);
    b.built();
}
