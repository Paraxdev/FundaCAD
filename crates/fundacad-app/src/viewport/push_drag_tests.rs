use std::time::{Duration, Instant};

use fundacad_client::transfer::import::{import_features, import_fields};
use fundacad_client::Doc;
use glam::Vec3;
use gpui::{point, px, Context, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use crate::plastic::Shape;
use crate::prefs::direct_edit::DirectEdit;
use crate::viewport::drag;
use crate::viewport::section_tool::tests::mounted;
use crate::viewport::{ToolRun, Viewport};

#[path = "edge_len_run_tests.rs"]
mod edge_len;
#[path = "feel_tests.rs"]
mod feel;
#[path = "next_pull_tests.rs"]
mod next_pull;
#[path = "round_now_tests.rs"]
mod round_now;

struct Bench<'a> {
    v: Entity<Viewport>,
    cx: &'a mut VisualTestContext,
}

/// A face on screen: where it is taken, the point and outward normal there, and its shape.
#[derive(Clone, Copy, Debug)]
struct Spot {
    at: Point<Pixels>,
    point: Vec3,
    normal: Vec3,
    shape: Shape,
}

fn bench(app: &mut TestAppContext, features: Value) -> Option<Bench<'_>> {
    if fundacad_client::WorkerCommand::locate().is_err() {
        eprintln!("skipped: no fundacad-engine");
        return None;
    }
    app.executor().allow_parking();
    DirectEdit { face_drag: true, ..DirectEdit::default() }.put();
    let (v, cx) = mounted(app);
    let mut b = Bench { v, cx };
    let doc = json!({"parameters": {}, "features": features}).as_object().unwrap().clone();
    b.act(|v, cx| {
        v.open_doc(doc, cx).unwrap();
        v.ignore_builds();
    });
    b.built();
    b.look(Vec3::new(0.55, -0.65, 0.5));
    Some(b)
}

/// A STEP file as the import adds it, in an empty document.
fn imported<'a>(app: &'a mut TestAppContext, file: &str) -> Option<Bench<'a>> {
    let mut b = bench(app, json!([]))?;
    let path = format!("{}/../../tests/fixtures/{file}", env!("CARGO_MANIFEST_DIR"));
    b.act(|v, cx| {
        let reply = v.session.as_ref().unwrap().client.request("import", import_fields(&path, "step", None)).unwrap();
        let added = import_features(&reply, "step", &path, &[]);
        v.edit(
            move |d| {
                d.insert("features".into(), json!(added));
                Ok(())
            },
            cx,
        )
        .unwrap();
    });
    b.built();
    b.look(Vec3::new(0.55, -0.65, 0.5));
    Some(b)
}

impl Bench<'_> {
    fn act<R>(&mut self, f: impl FnOnce(&mut Viewport, &mut Context<Viewport>) -> R) -> R {
        let r = self.cx.update(|_, cx| self.v.update(cx, f));
        self.cx.run_until_parked();
        r
    }

    fn doc(&mut self) -> Doc {
        self.act(|v, _| v.doc().unwrap().clone())
    }

    fn feature(&mut self, id: &str) -> Value {
        let doc = self.doc();
        doc["features"].as_array().unwrap().iter().find(|f| f["id"] == id).cloned().unwrap_or(Value::Null)
    }

    /// Waits until the last edit is built and on screen.
    fn built(&mut self) {
        let end = Instant::now() + Duration::from_secs(60);
        loop {
            let done = self.act(|v, cx| {
                v.drain(cx);
                let sent = v.session.as_ref().unwrap().sent;
                let failed = v.build_seen.failed.as_ref().map(|f| f.0);
                v.build_seen.built.max(failed) >= Some(sent)
            });
            if done {
                return;
            }
            assert!(Instant::now() < end, "the engine did not answer");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Puts the eye that way from the middle of the bodies.
    fn look(&mut self, dir: Vec3) {
        self.act(|v, cx| {
            v.look_along(dir, cx);
            if let Some(to) = v.win.motion.heading().cloned() {
                v.win.camera = to;
            }
            v.win.motion = Default::default();
            if let Some((middle, radius)) = v.scene.bounds() {
                v.win.camera.fit(middle, radius);
            }
            cx.notify();
        });
    }

    /// The middle one of the places on screen whose face `take` agrees with.
    fn find(&mut self, take: impl Fn(&Spot) -> bool) -> Spot {
        self.act(|v, _| {
            let b = v.win.bounds;
            let mut all = Vec::new();
            for i in 0..90 * 90 {
                let part = |n: i32| (n as f32 + 0.5) / 90.0;
                let at = b.origin + point(b.size.width * part(i % 90), b.size.height * part(i / 90));
                let (o, d) = v.ray_at(at);
                let Some(hit) = v.pick_ray(o, d) else { continue };
                let shape = drag::shape(&v.scene.bodies[hit.body], hit.face, hit.normal, hit.point);
                let spot = Spot { at, point: hit.point, normal: hit.normal, shape };
                if take(&spot) {
                    all.push(spot);
                }
            }
            assert!(!all.is_empty(), "no such face on screen");
            all[all.len() / 2]
        })
    }

    fn down(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, None, Modifiers::none());
        self.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    }

    fn to(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
    }

    /// Takes the face at `s` and carries it `by` along its normal, or up the screen when it is seen straight on.
    fn hold(&mut self, s: &Spot, by: f32) -> Point<Pixels> {
        let to = self.act(|v, _| v.to_screen(s.point + s.normal * by).unwrap());
        self.down(s.at);
        self.to(s.at + (to - s.at) * 0.5);
        self.to(to);
        to
    }

    fn drop_at(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
    }

    fn drag(&mut self, s: &Spot, by: f32) {
        let at = self.hold(s, by);
        self.drop_at(at);
        self.built();
        self.act(|v, _| assert!(v.push.is_none(), "the drag ended"));
    }

    fn errors(&mut self) -> Vec<String> {
        self.act(|v, _| v.issues.iter().filter(|i| !i.warning).map(|i| i.message.clone()).collect())
    }

    /// Drags the face at `s` out and back in, each of which adds the press-pull `pp1` that builds and that one undo
    /// takes out again. The pushed values.
    fn adds_a_press_pull(&mut self, s: &Spot, by: f32) -> [f64; 2] {
        let before = self.doc();
        [by, -by].map(|by| {
            self.drag(s, by);
            assert_eq!(self.errors(), Vec::<String>::new(), "{s:?} by {by}");
            let pp = self.feature("pp1");
            let said = self.act(|v, _| v.said.clone());
            assert_eq!(pp["type"], "press-pull", "{s:?} by {by}, {said:?}");
            let value = pp["distance"].as_f64().unwrap();
            assert!((value - by as f64).abs() < 0.3 * by.abs() as f64, "{value} for {by}");
            self.act(|v, cx| v.undo(cx));
            self.built();
            assert_eq!(self.doc(), before, "one undo takes it all back");
            value
        })
    }
}

fn round_of(r: f32, hollow: bool) -> impl Fn(&Spot) -> bool {
    move |s| matches!(s.shape, Shape::Round { radius, convex, .. } if (radius - r).abs() < 0.05 * r && convex != hollow)
}

fn facing(n: Vec3) -> impl Fn(&Spot) -> bool {
    move |s| s.shape == Shape::Flat && s.normal.dot(n.normalize()) > 0.999
}

/// A block with a bore, off the origin and turned, made by a boolean.
fn bored() -> Value {
    json!([
        {"id": "bx", "type": "box", "length": 30, "width": 24, "height": 14},
        {"id": "cy", "type": "cylinder", "radius": 6, "height": 40},
        {"id": "bo", "type": "boolean", "operation": "subtract", "target": "body1", "tools": ["body2"]},
        {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 20, "ry": 15, "rz": 0}
    ])
}

#[gpui::test]
fn the_faces_a_boolean_left_drag_flat_and_round(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, bored()) else { return };
    let top = b.find(|s| s.shape == Shape::Flat && s.normal.z > 0.8);
    assert!(top.normal.z < 0.99, "it is slanted, {top:?}");
    b.adds_a_press_pull(&top, 3.0);
    let bore = b.find(round_of(6.0, true));
    b.adds_a_press_pull(&bore, 2.0);
}

#[gpui::test]
fn a_cone_shaped_pit_drags_as_an_offset(app: &mut TestAppContext) {
    let Some(mut b) = bench(
        app,
        json!([
            {"id": "bx", "type": "box", "length": 30, "width": 24, "height": 14},
            {"id": "cn", "type": "cone", "bottomRadius": 3, "topRadius": 9, "height": 14},
            {"id": "bo", "type": "boolean", "operation": "subtract", "target": "body1", "tools": ["body2"]},
            {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 20, "ry": 15, "rz": 0}
        ]),
    ) else {
        return;
    };
    let pit = b.find(|s| matches!(s.shape, Shape::Curved { .. }));
    b.adds_a_press_pull(&pit, 1.5);
}

#[gpui::test]
fn the_copies_of_a_pattern_drag(app: &mut TestAppContext) {
    let mut features = bored();
    let copies = json!({"id": "pl", "type": "patternLinear", "count": 3, "spacing": 24, "axis": "X"});
    features.as_array_mut().unwrap().push(copies);
    let Some(mut b) = bench(app, features) else { return };
    let bore = b.find(|s| s.point.x > 45.0 && round_of(6.0, true)(s));
    b.adds_a_press_pull(&bore, 1.5);
}

/// Bodies of a pattern that do not touch are one body of three pieces.
fn apart() -> Value {
    json!([
        {"id": "cy", "type": "cylinder", "radius": 6, "height": 12},
        {"id": "mv", "type": "move", "dx": 3, "dy": -4, "dz": 9, "rx": 0, "ry": 0, "rz": 0},
        {"id": "pl", "type": "patternLinear", "count": 3, "spacing": 20, "axis": "X"}
    ])
}

#[gpui::test]
fn the_copies_of_a_pattern_that_stand_apart_drag(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, apart()) else { return };
    let wall = b.find(|s| s.point.x > 34.0 && round_of(6.0, false)(s));
    b.adds_a_press_pull(&wall, 1.0);
    b.adds_a_press_pull(&wall, 3.0);
    let top = b.find(|s| s.point.x > 34.0 && facing(Vec3::Z)(s));
    b.drag(&top, 3.0);
    assert_eq!(b.errors(), Vec::<String>::new());
    assert!(b.feature("cy")["height"].as_f64().unwrap() > 14.0, "a flat copy still drives the height");
}

/// A block whose round end runs into its flat sides, which cannot follow it in, so the engine will not shrink it.
fn blunt() -> Value {
    json!([
        {"id": "bx", "type": "box", "length": 20, "width": 12, "height": 10},
        {"id": "cy", "type": "cylinder", "radius": 6, "height": 10},
        {"id": "mc", "type": "move", "dx": 10, "dy": 0, "dz": 0, "rx": 0, "ry": 0, "rz": 0, "bodies": ["body2"]},
        {"id": "bo", "type": "boolean", "operation": "union", "target": "body1", "tools": ["body2"]},
        {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 20, "ry": 15, "rz": 0}
    ])
}

fn set_qa(v: &mut Viewport, cx: &mut Context<Viewport>) {
    v.edit(
        |d| {
            d["parameters"]["qa"] = json!(5);
            Ok(())
        },
        cx,
    )
    .unwrap();
}

#[gpui::test]
fn only_a_round_face_others_run_into_offers_the_follow_switch(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, blunt()) else { return };
    let end = b.find(round_of(6.0, false));
    b.hold(&end, 1.0);
    assert_eq!(b.feature("pp1")["followTangent"], json!(true));
    b.cx.simulate_keystrokes("escape");
    b.drop_at(end.at);

    let doc = json!({"parameters": {}, "features": bored()}).as_object().unwrap().clone();
    b.act(|v, cx| v.open_doc(doc, cx).unwrap());
    b.built();
    b.look(Vec3::new(0.55, -0.65, 0.5));
    let bore = b.find(round_of(6.0, true));
    b.hold(&bore, 1.0);
    assert_eq!(b.feature("pp1")["type"], "press-pull");
    assert_eq!(b.feature("pp1")["followTangent"], Value::Null);
}

#[gpui::test]
fn a_refused_drag_goes_back_also_after_another_edit(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, blunt()) else { return };
    let before = b.doc();
    let end = b.find(round_of(6.0, false));
    let to = b.act(|v, _| v.to_screen(end.point - end.normal * 2.0).unwrap());
    b.down(end.at);
    for at in [end.at + (to - end.at) * 0.5, to] {
        b.cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
    }
    b.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    b.cx.update(|_, cx| {
        b.v.update(cx, |v, cx| {
            assert!(v.push.is_some(), "the drag still waits for its build");
            set_qa(v, cx);
        })
    });
    b.built();
    let mut edited = before.clone();
    edited["parameters"]["qa"] = json!(5);
    assert_eq!(b.doc(), edited, "only the later edit stays");
    let said = b.act(|v, _| v.said.clone()).unwrap_or_default();
    assert!(said.starts_with("The face stayed where it was: "), "{said}");
    assert_eq!(b.errors(), Vec::<String>::new());
    b.act(|v, cx| v.undo(cx));
    assert_eq!(b.doc(), before);
    assert!(!b.act(|v, _| v.can_undo()));
}

#[gpui::test]
fn a_refused_drag_keeps_the_redo(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, blunt()) else { return };
    b.act(set_qa);
    let edited = b.doc();
    b.act(|v, cx| v.undo(cx));
    b.built();
    let end = b.find(round_of(6.0, false));
    b.drag(&end, -2.0);
    b.act(|v, _| assert!(v.can_redo() && !v.can_undo()));
    b.act(|v, cx| v.redo(cx));
    assert_eq!(b.doc(), edited);
}

#[gpui::test]
fn the_faces_of_a_step_file_drag(app: &mut TestAppContext) {
    let Some(mut b) = imported(app, "asm_flat.step") else { return };
    let top = b.find(facing(Vec3::Z));
    b.adds_a_press_pull(&top, 1.0);
    let pin = b.find(round_of(2.0, false));
    b.adds_a_press_pull(&pin, 0.8);
}

#[gpui::test]
fn a_fillet_keeps_driving_its_radius(app: &mut TestAppContext) {
    let Some(mut b) = bench(
        app,
        json!([
            {"id": "bx", "type": "box", "length": 30, "width": 24, "height": 14},
            {"id": "fi", "type": "fillet", "edges": {"kind": "edge", "by": "axis", "axis": "Z", "body": "body1"}, "radius": 4},
            {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 20, "ry": 15, "rz": 0}
        ]),
    ) else {
        return;
    };
    let round = b.find(round_of(4.0, false));
    b.drag(&round, -1.0);
    assert_eq!(b.errors(), Vec::<String>::new());
    assert!(b.feature("fi")["radius"].as_f64().unwrap() > 4.5, "{:?}", b.feature("fi"));
    assert_eq!(b.feature("pp1"), Value::Null);
}

#[gpui::test]
fn a_second_drag_of_a_bore_goes_on_with_the_same_press_pull(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, bored()) else { return };
    let before = b.doc();
    let bore = b.find(round_of(6.0, true));
    b.drag(&bore, -2.0);
    let first = b.feature("pp1")["distance"].as_f64().unwrap();
    let wider = b.find(round_of((6.0 - first) as f32, true));
    b.drag(&wider, 1.0);
    let second = b.feature("pp1")["distance"].as_f64().unwrap();
    assert!((second - first - 1.0).abs() < 0.3, "{first} then {second}");
    assert_eq!(b.feature("pp2"), Value::Null);
    b.find(round_of((6.0 - second) as f32, true));
    while b.act(|v, _| v.can_undo()) {
        b.act(|v, cx| v.undo(cx));
    }
    assert_eq!(b.doc(), before);
}

#[gpui::test]
fn a_face_seen_straight_on_follows_the_cursor_up_and_down(app: &mut TestAppContext) {
    let Some(mut b) = bench(
        app,
        json!([
            {"id": "bx", "type": "box", "length": 30, "width": 24, "height": 14},
            {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 0, "ry": 0, "rz": 0}
        ]),
    ) else {
        return;
    };
    b.look(Vec3::Z);
    let top = b.find(facing(Vec3::Z));
    for up in [60.0, -60.0] {
        let before = b.doc();
        b.down(top.at);
        let to = top.at - point(px(0.0), px(up));
        b.to(to);
        let value = b.act(|v, _| v.push.as_ref().map(|p| (p.value - p.grip.start) as f32));
        assert!(value.is_some_and(|v| v * up > 0.0), "{up} moved it {value:?}");
        b.drop_at(to);
        b.built();
        assert_ne!(b.doc(), before);
        b.act(|v, cx| v.undo(cx));
        b.built();
        assert_eq!(b.doc(), before);
    }
}

#[gpui::test]
fn esc_midway_brings_the_exact_document_back(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, bored()) else { return };
    let before = b.doc();
    let bore = b.find(round_of(6.0, true));
    let flat = b.find(|s| s.shape == Shape::Flat && s.normal.z > 0.8);
    for s in [bore, flat] {
        b.hold(&s, 2.0);
        assert_eq!(b.feature("pp1")["type"], "press-pull");
        b.cx.simulate_keystrokes("escape");
        assert_eq!(b.doc(), before);
        assert!(!b.act(|v, _| v.can_undo() || v.push.is_some()));
        b.drop_at(s.at);
        b.built();
        assert_eq!(b.doc(), before);
        b.find(round_of(6.0, true));
    }
}

#[gpui::test]
fn a_face_the_engine_refuses_stays_put_and_says_why(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, blunt()) else { return };
    let before = b.doc();
    let end = b.find(round_of(6.0, false));
    let to = b.hold(&end, -2.0);
    b.built();
    let line = b.act(|v, _| super::readout(v.push.as_ref().unwrap(), v.doc()));
    assert!(line.contains("on its own it goes up to"), "the readout says it while it is held, {line}");
    b.drop_at(to);
    b.built();
    let said = b.act(|v, _| v.said.clone()).unwrap_or_default();
    assert!(said.starts_with("The face stayed where it was: ") && said.contains("on its own it goes up to"), "{said}");
    assert_eq!(b.doc(), before);
    assert_eq!(b.errors(), Vec::<String>::new());
    assert!(!b.act(|v, _| v.can_undo() || v.push.is_some() || v.chip.is_some()));
}

#[gpui::test]
fn a_drag_past_what_builds_goes_back_to_the_last_size_that_did(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, bored()) else { return };
    let before = b.doc();
    let bore = b.find(round_of(6.0, true));
    b.hold(&bore, -4.0);
    b.built();
    let good = b.feature("pp1")["distance"].as_f64().unwrap();
    let far = b.act(|v, _| v.to_screen(bore.point - bore.normal * 9.0).unwrap());
    b.to(far);
    b.drop_at(far);
    b.built();
    let said = b.act(|v, _| v.said.clone()).unwrap_or_default();
    assert!(
        said.starts_with("The face went back to where it last built: ") && said.contains("the body falls apart"),
        "{said}"
    );
    assert_eq!(b.feature("pp1")["distance"].as_f64(), Some(good));
    assert_eq!(b.act(|v, _| v.chip.as_ref().map(|c| c.value)), Some(good));
    assert_eq!(b.errors(), Vec::<String>::new());
    let kept = b.doc();

    let wider = b.find(round_of((6.0 - good) as f32, true));
    b.drag(&wider, -7.0);
    assert_eq!(b.doc(), kept, "a refused second drag leaves the first as it was");
    b.act(|v, cx| v.undo(cx));
    assert_eq!(b.doc(), before);
    assert!(!b.act(|v, _| v.can_undo()));
}

#[gpui::test]
fn a_cancelled_build_ends_the_pull_that_waited_for_it(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, bored()) else { return };
    let before = b.doc();
    let top = b.find(|s| s.shape == Shape::Flat && s.normal.z > 0.8);
    let (tx, rx) = std::sync::mpsc::channel();
    let sent = b.act(|v, _| std::mem::replace(&mut v.session.as_mut().unwrap().events, rx));
    drop(sent);
    let at = b.hold(&top, 3.0);
    b.drop_at(at);
    let last = b.act(|v, _| v.session.as_ref().unwrap().sent);
    assert!(b.act(|v, _| v.push.is_some()), "it waits for its build");
    tx.send(fundacad_client::Event::Stopped { revision: last - 1 }).unwrap();
    b.act(|v, cx| v.drain(cx));
    assert!(b.act(|v, _| v.push.is_some()), "the last build still runs");
    tx.send(fundacad_client::Event::Stopped { revision: last }).unwrap();
    b.act(|v, cx| v.drain(cx));
    assert!(b.act(|v, _| v.push.is_none() && v.hover.is_none()));
    assert_ne!(b.doc(), before, "the step stays, only its build was stopped");
    b.act(|v, cx| v.undo(cx));
    assert_eq!(b.doc(), before);
}

#[gpui::test]
fn a_face_let_go_beside_the_view_ends_its_pull(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, bored()) else { return };
    let before = b.doc();
    let top = b.find(|s| s.shape == Shape::Flat && s.normal.z > 0.8);
    b.hold(&top, 3.0);
    let beside = b.act(|v, _| v.win.bounds.origin) - point(px(4.), px(4.));
    b.drop_at(beside);
    b.built();
    assert!(b.act(|v, _| v.push.is_none() && v.picking.pressed.is_none()));
    assert_ne!(b.doc(), before);
    b.act(|v, cx| v.undo(cx));
    assert_eq!(b.doc(), before);
}

#[gpui::test]
fn the_face_opposite_a_pulled_one_stays_on_a_fresh_box(app: &mut TestAppContext) {
    let fresh = json!([{"id": "bx", "type": "box", "length": 30, "width": 24, "height": 14}]);
    let Some(mut b) = bench(app, fresh) else { return };
    let before = b.doc();
    for (n, field, size) in [(Vec3::Z, "height", 14.0), (Vec3::X, "length", 30.0), (Vec3::NEG_Y, "width", 24.0)] {
        for by in [5.0, -4.0] {
            let was = ends(&mut b, n);
            let face = b.find(facing(n));
            b.drag(&face, by);
            assert_eq!(b.errors(), Vec::<String>::new());
            let now = ends(&mut b, n);
            let grown = b.feature("bx")[field].as_f64().unwrap() as f32 - size;
            assert!(grown * by > 0.0, "{field} by {by}: {grown}");
            assert!((now.0 - was.0).abs() < 1e-3, "{field} by {by}: the opposite face went {was:?} to {now:?}");
            assert!((now.1 - was.1 - grown).abs() < 1e-3, "{field} by {by}: {was:?} to {now:?}");
            b.act(|v, cx| v.undo(cx));
            b.built();
            assert_eq!(b.doc(), before, "one undo takes it all back");
        }
    }
}

/// How far the first body reaches against and along `n`, as the engine built it.
fn ends(b: &mut Bench, n: Vec3) -> (f32, f32) {
    b.act(|v, _| {
        let on = v.scene.bodies[0].vertices.iter().map(|p| p.position().dot(n));
        on.fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
    })
}

/// The same with the stretch the view draws between two builds.
fn drawn(b: &mut Bench, n: Vec3) -> (f32, f32) {
    let (lo, hi) = ends(b, n);
    b.act(|v, _| {
        let Some(p) = v.push.as_ref().filter(|p| !p.lost) else { return (lo, hi) };
        let by = p.axis * (p.target_plane() - p.mesh_plane);
        let verts = v.scene.bodies[p.mask_body].vertices.iter().zip(&p.mask);
        let on = verts.map(|(p, m)| (p.position() + by * *m).dot(n));
        on.fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
    })
}

#[gpui::test]
fn only_the_pulled_end_of_any_starter_shape_moves(app: &mut TestAppContext) {
    let param = |v: f64| json!({"expr": format!("{v}"), "value": v, "unit": "mm"});
    let shapes = [
        json!([{"id": "s", "type": "box", "length": "wide", "width": 24, "height": "tall"}]),
        json!([{"id": "s", "type": "cylinder", "radius": "wide", "height": "tall"}]),
        json!([{"id": "s", "type": "cone", "bottomRadius": "wide", "topRadius": 4, "height": "tall"}]),
        json!([
            {"id": "a", "type": "box", "length": 60, "width": 60, "height": 4},
            {"id": "s", "type": "cylinder", "radius": 8, "height": 14, "operation": "join"}
        ]),
        json!([
            {"id": "a", "type": "box", "length": 60, "width": 60, "height": 4},
            {"id": "s", "type": "cylinder", "radius": 8, "height": 14, "operation": "join"},
            {"id": "mv", "type": "move", "bodies": ["body1"], "dx": 3, "dy": 1, "dz": -5, "rx": 0, "ry": 0, "rz": 0}
        ]),
    ];
    let Some(mut b) = bench(app, json!([])) else { return };
    for features in shapes {
        let mut doc = json!({"parameters": {"wide": 12.0, "tall": 14.0}, "features": features});
        doc["paramDefs"] = json!({"wide": param(12.0), "tall": param(14.0)});
        b.act(|v, cx| {
            v.open_doc(doc.as_object().unwrap().clone(), cx).unwrap();
            v.ignore_builds();
        });
        b.built();
        for (n, by) in [(Vec3::Z, 5.0), (Vec3::Z, -3.0), (Vec3::NEG_Z, 4.0)] {
            b.look(Vec3::new(0.55, -0.65, 0.5 * n.z));
            let (before, was) = (b.doc(), ends(&mut b, n));
            let face = b.find(|s| facing(n)(s) && (s.point.dot(n) - was.1).abs() < 1e-3);
            let at = b.hold(&face, by);
            let held = drawn(&mut b, n);
            assert!((held.0 - was.0).abs() < 1e-3, "{features} held {n} by {by}: {was:?} to {held:?}");
            assert!((held.1 - was.1 - by).abs() < 0.3 * by.abs(), "{features} held {n} by {by}: {was:?} to {held:?}");
            b.drop_at(at);
            b.built();
            assert_eq!(b.errors(), Vec::<String>::new());
            let now = ends(&mut b, n);
            assert!((now.1 - held.1).abs() < 1e-3, "{features} released {n} by {by}: {held:?} to {now:?}");
            if let Some(place) = features.as_array().unwrap().iter().find(|f| f["id"] == "mv") {
                assert_eq!(&b.feature("mv"), place);
            }
            assert!((now.0 - was.0).abs() < 1e-3, "{features} {n} by {by}: {was:?} to {now:?}");
            assert!((now.1 - was.1 - by).abs() < 0.3 * by.abs(), "{features} {n} by {by}: {was:?} to {now:?}");
            b.act(|v, cx| v.undo(cx));
            b.built();
            assert_eq!(b.doc(), before, "one undo takes it all back");
        }
    }
}

#[gpui::test]
fn a_round_push_opened_again_reads_the_radius_the_face_has_by_then(app: &mut TestAppContext) {
    let features = json!([
        {"id": "cy", "type": "cylinder", "radius": 6, "height": 12},
        {"id": "pp1", "type": "press-pull", "distance": 1, "body": "body1",
            "face": {"kind": "face", "by": "nearest", "point": [6, 0, 0], "body": "body1"}}
    ]);
    let Some(mut b) = bench(app, features) else { return };
    let base = |b: &mut Bench| {
        b.act(|v, _| {
            v.tool = Some(ToolRun::new(Default::default(), "Push".into(), "Push".into(), "pp1".into(), vec![]));
            let size = v.radial_size().expect("a round face");
            v.tool = None;
            assert_eq!(v.radial_size(), None);
            size.base
        })
    };
    assert_eq!(base(&mut b), 6.0);
    b.act(|v, cx| {
        v.edit(
            |d| {
                d["features"][0]["radius"] = json!(6.3);
                Ok(())
            },
            cx,
        )
        .unwrap()
    });
    b.built();
    assert_eq!(base(&mut b), 6.3);
}

/// The size of the round that the press-pull `pp1`, opened again, would read and take.
fn reopened(b: &mut Bench) -> Option<f64> {
    b.act(|v, _| {
        let before = v.doc().unwrap().clone();
        v.tool = Some(ToolRun::new(before, "Push".into(), "Push".into(), "pp1".into(), vec![]));
        let size = v.radial_size();
        v.tool = None;
        v.radial_frame();
        size.map(|s| s.base)
    })
}

fn pushed_and(more: Value) -> Value {
    let mut f = json!([
        {"id": "cy", "type": "cylinder", "radius": 6, "height": 12},
        {"id": "pp1", "type": "press-pull", "distance": 1, "body": "body1",
            "face": {"kind": "face", "by": "nearest", "point": [6, 0, 0], "body": "body1"}}
    ]);
    f.as_array_mut().unwrap().push(more);
    f
}

#[gpui::test]
fn a_round_push_scaled_later_offers_no_diameter_to_type(app: &mut TestAppContext) {
    let scale = json!({"id": "sc", "type": "scale", "factor": 1.05, "about": [0, 0, 0], "bodies": ["body1"]});
    let Some(mut b) = bench(app, pushed_and(scale)) else { return };
    assert_eq!(reopened(&mut b), None, "the face shown is no longer the one the step made");
    b.act(|v, cx| {
        let off = |d: &mut Doc| {
            d.insert("suppressed".into(), json!(["sc"]));
            Ok::<_, String>(())
        };
        v.edit(off, cx).unwrap()
    });
    b.built();
    assert_eq!(reopened(&mut b), Some(6.0));
}

#[gpui::test]
fn a_round_push_whose_axis_left_offers_no_diameter_to_type(app: &mut TestAppContext) {
    let off = json!({"id": "mv", "type": "move", "bodies": ["body1"], "dx": 3, "dy": 2});
    let Some(mut b) = bench(app, pushed_and(off)) else { return };
    assert_eq!(reopened(&mut b), None, "the radius before the step cannot be read there");
}
