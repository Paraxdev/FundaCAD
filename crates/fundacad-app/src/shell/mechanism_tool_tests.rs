use glam::{EulerRot, Quat, Vec2, Vec3};
use gpui::{
    px, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, TestAppContext, VisualTestContext,
};
use serde_json::{json, Value};

use super::super::test_app::{open_shell, wait};
use super::super::Shell;
use crate::i18n::{self, tr};
use crate::viewport::contact_stop::End;
use crate::viewport::Viewport;

/// Links lie in a plane that is turned and moved whole, so no axis of theirs is a world one.
const TURN: [f32; 3] = [12.0, -17.0, 28.0];
const SHIFT: Vec3 = Vec3::new(-13.0, 9.0, 6.0);
const WIDE: f32 = 4.0;
const HIGH: f32 = 3.0;

fn turn() -> Quat {
    let [x, y, z] = TURN.map(f32::to_radians);
    Quat::from_euler(EulerRot::XYZ, x, y, z)
}

fn world(p: Vec3) -> Vec3 {
    turn() * p + SHIFT
}

/// One link: a box whose lower long edge runs from `from` to `to`, at the height `z` over the ground's.
#[derive(Clone, Copy)]
struct Link {
    from: Vec2,
    to: Vec2,
    z: f32,
}

impl Link {
    fn center(&self) -> Vec2 {
        let d = (self.to - self.from).normalize();
        (self.from + self.to) / 2.0 + d.perp() * WIDE / 2.0
    }
    /// The upright edge at `p`, one of its two ends.
    fn upright(&self, p: Vec2) -> (Vec3, Vec3) {
        (world(p.extend(self.z - HIGH / 2.0)), world(p.extend(self.z + HIGH / 2.0)))
    }
    fn rail(&self) -> (Vec3, Vec3) {
        let z = self.z + HIGH / 2.0;
        (world(self.from.extend(z)), world(self.to.extend(z)))
    }
}

fn features(links: &[Link]) -> Value {
    let mut out = Vec::new();
    for (i, l) in links.iter().enumerate() {
        let (d, at) = (l.to - l.from, l.center());
        let body = format!("body{}", i + 1);
        out.push(json!({"id": format!("f{}", 3 * i + 1), "type": "box", "length": d.length(), "width": WIDE, "height": HIGH}));
        out.push(json!({"id": format!("f{}", 3 * i + 2), "type": "move", "bodies": [body],
            "rz": d.y.atan2(d.x).to_degrees(), "dx": at.x, "dy": at.y, "dz": l.z}));
        out.push(json!({"id": format!("f{}", 3 * i + 3), "type": "move", "bodies": [body],
            "rx": TURN[0], "ry": TURN[1], "rz": TURN[2], "dx": SHIFT.x, "dy": SHIFT.y, "dz": SHIFT.z}));
    }
    json!(out)
}

/// Where circles about `p` and `q` meet on the left of the line from `p` to `q`.
fn meet(p: Vec2, rp: f32, q: Vec2, rq: f32) -> Vec2 {
    let v = q - p;
    let along = (rp * rp - rq * rq + v.length_squared()) / (2.0 * v.length());
    p + v.normalize() * along + v.normalize().perp() * (rp * rp - along * along).sqrt()
}

fn polar(r: f32, deg: f32) -> Vec2 {
    Vec2::from_angle(deg.to_radians()) * r
}

const GROUND: f32 = 40.0;
const CRANK: f32 = 14.0;
const COUPLER: f32 = 36.0;
const ROCKER: f32 = 30.0;

/// Ground, crank, coupler and rocker with the crank at `deg`.
fn four_bar(deg: f32) -> [Link; 4] {
    let (o4, a) = (Vec2::new(GROUND, 0.0), polar(CRANK, deg));
    let b = meet(a, COUPLER, o4, ROCKER);
    let link = |from, to, z| Link { from, to, z };
    [link(Vec2::ZERO, o4, 0.0), link(Vec2::ZERO, a, 5.0), link(a, b, 10.0), link(b, o4, 15.0)]
}

const AS_MADE: f32 = 50.0;
const ROD: f32 = 32.0;
const RAIL: f32 = 60.0;
const BLOCK: f32 = 9.0;

fn slider_x(deg: f32) -> f32 {
    let a = polar(CRANK, deg);
    a.x + (ROD * ROD - a.y * a.y).sqrt()
}

/// Ground, crank, rod and a block on the ground's long edge, with the crank at `deg`.
fn slider_crank(deg: f32) -> [Link; 4] {
    let (a, x) = (polar(CRANK, deg), slider_x(deg));
    let link = |from, to, z| Link { from, to, z };
    let p = Vec2::new(x, 0.0);
    [
        link(Vec2::ZERO, Vec2::new(RAIL, 0.0), 0.0),
        link(Vec2::ZERO, a, 5.0),
        link(a, p, 10.0),
        link(p, p + Vec2::X * BLOCK, 15.0),
    ]
}

/// How far the block's edge stands along the ground's, middle to middle.
fn slid(deg: f32) -> f32 {
    slider_x(deg) + BLOCK / 2.0 - RAIL / 2.0
}

fn side(body: usize, (a, b): (Vec3, Vec3)) -> Value {
    let p = (a + b) / 2.0;
    let body = format!("body{body}");
    json!({"body": body, "axis": {"kind": "edge", "by": "nearest", "body": body, "point": [p.x, p.y, p.z]}})
}

fn pin(id: &str, links: &[Link], (a, b): (usize, usize), at: Vec2) -> Value {
    json!({"id": id, "mode": "revolute", "a": side(a, links[a - 1].upright(at)), "b": side(b, links[b - 1].upright(at))})
}

fn four_bar_step(links: &[Link], extra: Value) -> Value {
    let joints = json!([
        pin("pin1", links, (2, 1), links[1].from),
        pin("pin2", links, (3, 2), links[2].from),
        pin("pin3", links, (4, 3), links[3].from),
        pin("pin4", links, (4, 1), links[3].to)
    ]);
    step(joints, extra)
}

fn slider_step(links: &[Link], extra: Value) -> Value {
    let slide = json!({"id": "slide1", "mode": "slider", "a": side(4, links[3].rail()), "b": side(1, links[0].rail())});
    let joints = json!([
        pin("pin1", links, (2, 1), links[1].from),
        pin("pin2", links, (3, 2), links[2].from),
        pin("pin3", links, (4, 3), links[3].from),
        slide
    ]);
    step(joints, extra)
}

fn step(joints: Value, extra: Value) -> Value {
    let mut f = json!({"id": "f13", "type": "mechanism", "ground": "body1", "joints": joints});
    f.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    f
}

fn with(links: &[Link], steps: &[Value]) -> Value {
    let mut f = features(links);
    f.as_array_mut().unwrap().extend(steps.iter().cloned());
    f
}

/// Equal but for the last digits of the picked points.
fn alike(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => (a.as_f64().unwrap() - b.as_f64().unwrap()).abs() < 2e-3,
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| alike(a, b)),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, a)| b.get(k).is_some_and(|b| alike(a, b)))
        }
        _ => a == b,
    }
}

struct Rig<'a> {
    v: Entity<Viewport>,
    s: Entity<Shell>,
    cx: &'a mut VisualTestContext,
}

fn rig(app: &mut TestAppContext, features: Value, defs: Value) -> Option<Rig<'_>> {
    let (_files, v, s, cx) = open_shell(app, None)?;
    cx.simulate_resize(gpui::size(px(1600.), px(1100.)));
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), features);
    doc.insert("bodyIds".into(), json!({"f1:0": "body1", "f4:0": "body2", "f7:0": "body3", "f10:0": "body4"}));
    let params = defs.as_object().unwrap().iter().map(|(k, d)| (k.clone(), d["value"].clone())).collect();
    doc.insert("parameters".into(), Value::Object(params));
    doc.insert("paramDefs".into(), defs);
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    let mut r = Rig { v, s, cx };
    r.built(|v| v.bodies().len() >= 4);
    Some(r)
}

impl Rig<'_> {
    fn redraw(&mut self) {
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
    }
    fn built(&mut self, mut done: impl FnMut(&Viewport) -> bool) {
        let v = self.v.clone();
        wait("the build", self.cx, |cx| v.read(cx).shows_model() && done(v.read(cx)));
        self.redraw();
    }
    fn click(&mut self, at: Point<Pixels>, count: usize) {
        let (button, modifiers) = (MouseButton::Left, Modifiers::none());
        self.cx.simulate_mouse_move(at, None, modifiers);
        self.cx.simulate_event(MouseDownEvent {
            position: at,
            button,
            modifiers,
            click_count: count,
            first_mouse: false,
        });
        self.cx.simulate_event(MouseUpEvent { position: at, button, modifiers, click_count: count });
        self.redraw();
    }
    fn row(&mut self, selector: &'static str) {
        let at = self.cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
        self.click(at, 1);
    }
    fn double(&mut self, selector: &'static str) {
        let at = self.cx.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} drawn")).center();
        self.click(at, 1);
        self.click(at, 2);
    }
    fn drag(&mut self, from: Point<Pixels>, through: &[Point<Pixels>]) {
        let held = Modifiers::none();
        self.cx.simulate_mouse_move(from, None, held);
        self.cx.simulate_mouse_down(from, MouseButton::Left, held);
        for at in through {
            self.cx.simulate_mouse_move(*at, Some(MouseButton::Left), held);
        }
        self.redraw();
    }
    fn drop_at(&mut self, at: Point<Pixels>) {
        self.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        self.redraw();
    }
    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.redraw();
    }
    fn tool(&mut self, id: &str) {
        let tool = crate::tools::tool(id).unwrap();
        let v = self.v.clone();
        self.cx.update(|_, cx| super::super::tool_card::start(&v, tool, cx));
        self.redraw();
    }
    fn undo(&mut self) {
        self.cx.update(|_, cx| self.v.update(cx, |v, cx| v.undo(cx)));
        self.redraw();
    }
    fn read<T>(&mut self, f: impl FnOnce(&Viewport) -> T) -> T {
        self.cx.update(|_, cx| f(self.v.read(cx)))
    }
    fn steps(&mut self) -> Value {
        self.read(|v| v.doc().unwrap()["features"].clone())
    }
    fn made(&mut self) -> Value {
        self.steps()[12].clone()
    }
    fn running(&mut self) -> Option<String> {
        self.read(|v| v.running().map(|r| r.feature.clone()))
    }
    fn said(&mut self) -> Option<String> {
        self.read(|v| v.joint_said())
    }
    fn prompt(&mut self) -> Option<String> {
        self.read(|v| v.mechanism_prompted())
    }
    fn card(&mut self) -> bool {
        self.cx.debug_bounds("mechanism-card").is_some()
    }
    fn rows(&mut self) -> Vec<String> {
        self.cx.update(|_, cx| self.s.read(cx).timeline.rows.keys.clone())
    }
    /// Clicks the edge `ends` of body `n`.
    fn edge(&mut self, n: usize, ends: (Vec3, Vec3)) {
        let body = format!("body{n}");
        let at = self.cx.update(|_, cx| self.v.update(cx, |v, _| v.mechanism_spot(&body, ends.0, ends.1)));
        self.redraw();
        self.click(at, 1);
    }
    fn pin(&mut self, links: &[Link], (a, b): (usize, usize), at: Vec2) {
        self.row("mechanism-choice-1");
        self.edge(a, links[a - 1].upright(at));
        self.edge(b, links[b - 1].upright(at));
    }
    /// The links' middles in the plane they were drawn in.
    fn stands(&mut self) -> Vec<Vec3> {
        self.read(|v| {
            (1..=4)
                .map(|n| {
                    let ends = v.mechanism_ends(&format!("body{n}"));
                    let mid = ends.iter().sum::<Vec3>() / ends.len() as f32;
                    turn().inverse() * (mid - SHIFT)
                })
                .collect()
        })
    }
    /// Waits until the shown links stand as `links` do, each kept at its own height.
    fn pose(&mut self, links: &[Link]) {
        let want: Vec<Vec3> = links.iter().map(|l| l.center().extend(l.z)).collect();
        for _ in 0..80 {
            let got = self.stands();
            if got.iter().zip(&want).all(|(g, w)| g.distance(*w) < 1e-2) {
                return;
            }
            self.cx.executor().advance_clock(std::time::Duration::from_millis(120));
            self.redraw();
            std::thread::sleep(std::time::Duration::from_millis(60));
        }
        panic!("the links stand at {:?}, not {want:?}", self.stands());
    }
    fn handle(&mut self) {
        self.built(|v| v.joint_shown().is_some());
    }
}

/// `v` typed into the box that has the keys.
fn typed(v: &str) -> String {
    let keys: Vec<String> = v.chars().map(String::from).collect();
    format!("ctrl-a {}", keys.join(" "))
}

#[gpui::test]
fn a_four_bar_linkage_is_made_and_its_crank_turns_it(app: &mut TestAppContext) {
    let links = four_bar(AS_MADE);
    let Some(mut r) = rig(app, features(&links), json!({})) else { return };
    r.tool("mechanism");
    assert_eq!((r.prompt(), r.card()), (Some(i18n::t("tool.mechanism.pickGround")), true));
    r.edge(1, links[0].rail());
    assert_eq!(r.prompt(), Some(i18n::t("tool.mechanism.firstKind")));
    assert!(r.cx.debug_bounds("mechanism-choice-4").is_none(), "no Done before a joint");
    r.pin(&links, (2, 1), links[1].from);
    assert_eq!((r.prompt(), r.read(|v| v.mechanism_lit())), (Some(tr!("tool.mechanism.soFar", n = 1)), 2));
    r.pin(&links, (3, 2), links[2].from);
    r.pin(&links, (4, 3), links[3].from);
    r.pin(&links, (4, 1), links[3].to);
    assert_eq!(r.steps(), features(&links), "nothing is written yet");
    r.row("mechanism-choice-4");
    assert_eq!(r.prompt(), Some(i18n::t("tool.mechanism.whichDrive")));
    r.row("mechanism-choice-1");

    let want = four_bar_step(&links, json!({"drive": "pin1"}));
    assert!(alike(&r.made(), &want), "{} is not {want}", r.made());
    assert_eq!((r.prompt(), r.card(), r.rows()), (None, false, vec!["f13".to_string()]));
    r.pose(&links);
    r.undo();
    assert_eq!(r.steps(), features(&links), "one undo step");
}

#[gpui::test]
fn a_slider_crank_is_made_with_the_keys(app: &mut TestAppContext) {
    let links = slider_crank(AS_MADE);
    let Some(mut r) = rig(app, features(&links), json!({})) else { return };
    r.tool("mechanism");
    r.row("row-b:body1");
    assert_eq!(r.prompt(), Some(i18n::t("tool.mechanism.firstKind")), "its Items row gives the ground");
    r.pin(&links, (2, 1), links[1].from);
    r.keys("enter");
    r.edge(3, links[2].upright(links[2].from));
    r.edge(2, links[1].upright(links[2].from));
    r.keys("1");
    r.edge(4, links[3].upright(links[3].from));
    r.edge(3, links[2].upright(links[3].from));
    r.keys("down enter");
    assert_eq!(r.prompt(), Some(tr!("tool.mechanism.pickMoves", id = "slide1")));
    r.edge(4, links[3].rail());
    r.edge(1, links[0].rail());
    r.keys("up enter");
    r.keys("down down down enter");
    let want = slider_step(&links, json!({"drive": "slide1"}));
    assert!(alike(&r.made(), &want), "{} is not {want}", r.made());
    r.pose(&links);
}

#[gpui::test]
fn a_mechanism_may_be_closed_with_no_drive(app: &mut TestAppContext) {
    let links = four_bar(AS_MADE);
    let Some(mut r) = rig(app, features(&links), json!({})) else { return };
    r.tool("mechanism");
    r.edge(1, links[0].rail());
    r.pin(&links, (2, 1), links[1].from);
    r.keys("4 2");
    let mut want = four_bar_step(&links, json!({}));
    want["joints"].as_array_mut().unwrap().truncate(1);
    assert!(alike(&r.made(), &want), "{} is not {want}", r.made());
    r.built(|v| v.bodies().len() == 4);
    r.double("step-f13");
    assert_eq!((r.running(), r.said()), (None, Some(i18n::t("edit.valuesInHistory"))));
    assert_eq!(r.rows(), ["f13"]);
}

#[gpui::test]
fn esc_at_any_step_writes_nothing(app: &mut TestAppContext) {
    let links = four_bar(AS_MADE);
    let Some(mut r) = rig(app, features(&links), json!({})) else { return };
    let undos = r.read(|v| v.can_undo());
    for stop in 0..5 {
        r.tool("mechanism");
        let to: [&dyn Fn(&mut Rig); 4] = [
            &|r| r.edge(1, links[0].rail()),
            &|r| r.keys("1"),
            &|r| r.edge(2, links[1].upright(links[1].from)),
            &|r| {
                r.edge(1, links[0].upright(links[1].from));
                r.keys("4");
            },
        ];
        to.iter().take(stop).for_each(|go| go(&mut r));
        assert!(r.prompt().is_some(), "{stop}");
        r.keys("escape");
        assert_eq!((r.prompt(), r.card(), r.running()), (None, false, None), "{stop}");
        assert_eq!(r.said(), Some(i18n::t("tool.mechanism.cancelled")), "{stop}");
        assert_eq!((r.steps(), r.read(|v| v.can_undo())), (features(&links), undos), "{stop}");
    }
}

#[gpui::test]
fn opening_a_fillet_from_history_ends_the_picks(app: &mut TestAppContext) {
    let links = four_bar(AS_MADE);
    let mut steps = features(&links);
    let (a, b) = links[0].upright(links[0].from);
    let edge = json!({"kind": "edge", "by": "nearest", "point": ((a + b) / 2.0).to_array(), "body": "body1"});
    steps.as_array_mut().unwrap().push(json!({"id": "f13", "type": "fillet", "radius": 0.5, "edges": [edge]}));
    let Some(mut r) = rig(app, steps, json!({})) else { return };
    r.tool("mechanism");
    assert!(r.prompt().is_some());
    r.double("step-f13");
    assert_eq!(r.read(|v| v.editing_step().map(str::to_owned)).as_deref(), Some("f13"));
    assert_eq!((r.prompt(), r.card()), (None, false));
}

#[gpui::test]
fn a_miss_or_the_same_part_keeps_waiting_and_backspace_takes_back(app: &mut TestAppContext) {
    let links = four_bar(AS_MADE);
    let Some(mut r) = rig(app, features(&links), json!({})) else { return };
    let first = links[1].upright(links[1].from);
    r.tool("mechanism");
    let empty = gpui::point(px(700.), px(1040.));
    assert!(r.read(|v| v.surface_hit(empty)).is_none());
    r.click(empty, 1);
    assert_eq!(r.prompt(), Some(i18n::t("tool.mechanism.pickGround")));
    r.edge(1, links[0].rail());
    r.keys("1");
    r.edge(2, first);
    let joins = Some(tr!("tool.mechanism.pickJoins", id = "pin1"));
    r.edge(2, links[1].upright(links[1].to));
    assert_eq!((r.prompt(), r.said()), (joins.clone(), Some(i18n::t("tool.mechanism.samePart"))));
    r.keys("backspace");
    assert_eq!(r.prompt(), Some(tr!("tool.mechanism.pickMoves", id = "pin1")));
    r.edge(2, first);
    r.edge(1, links[0].upright(links[1].from));
    assert_eq!(r.prompt(), Some(tr!("tool.mechanism.soFar", n = 1)));
    r.row("mechanism-back");
    assert_eq!(r.prompt(), Some(i18n::t("tool.mechanism.firstKind")));
    assert_eq!(r.steps(), features(&links), "Backspace deleted no step");
    r.pin(&links, (2, 1), links[1].from);
    r.keys("4");
    assert_eq!(r.prompt(), Some(i18n::t("tool.mechanism.whichDrive")));
    r.keys("backspace");
    assert_eq!(r.prompt(), Some(tr!("tool.mechanism.soFar", n = 1)), "the joint stays");
    r.keys("4");
    r.row("mechanism-back");
    assert_eq!(r.prompt(), Some(i18n::t("tool.mechanism.firstKind")), "the joint's own button removes it");
}

#[gpui::test]
fn undo_or_another_tool_ends_it_cleanly(app: &mut TestAppContext) {
    let links = four_bar(AS_MADE);
    let Some(mut r) = rig(app, features(&links), json!({})) else { return };
    let half = |r: &mut Rig| {
        r.tool("mechanism");
        r.edge(1, links[0].rail());
        r.keys("1");
    };
    half(&mut r);
    r.keys("ctrl-z");
    assert_eq!((r.prompt(), r.steps()), (None, features(&links)));
    half(&mut r);
    r.tool("fillet");
    assert_eq!((r.prompt(), r.running()), (None, Some("f13".into())));
    r.keys("escape");
    assert_eq!((r.running(), r.steps()), (None, features(&links)));
    half(&mut r);
    r.tool("mechanism");
    assert_eq!(r.prompt(), Some(i18n::t("tool.mechanism.pickGround")), "it starts over");
}

#[gpui::test]
fn a_tool_that_picks_points_ends_it_and_gets_the_keys(app: &mut TestAppContext) {
    let links = four_bar(AS_MADE);
    let Some(mut r) = rig(app, features(&links), json!({})) else { return };
    for id in ["datum-point", "datum-axis", "plane-points"] {
        r.tool("mechanism");
        r.edge(1, links[0].rail());
        r.keys("1");
        r.tool(id);
        assert_eq!((r.prompt(), r.card(), r.read(|v| v.point_picking())), (None, false, true), "{id}");
        r.keys("escape");
        assert_eq!((r.prompt(), r.read(|v| v.point_picking())), (None, false), "{id}: one Esc ends it");
        assert_eq!(r.steps(), features(&links), "{id}");
    }
}

#[gpui::test]
fn a_drive_left_alone_is_saved_as_it_was_and_a_moved_one_with_its_value(app: &mut TestAppContext) {
    let links = four_bar(AS_MADE);
    let start = with(&links, &[four_bar_step(&links, json!({"drive": "pin1"}))]);
    let Some(mut r) = rig(app, start, json!({})) else { return };
    r.pose(&links);
    let saved = |r: &mut Rig| r.read(|v| v.doc_for_save().unwrap().into_owned());
    let before = saved(&mut r);
    r.double("step-f13");
    r.handle();
    assert!(r.made()["angle"].is_number(), "the handle has a value to start from");
    assert_eq!(saved(&mut r), before);
    let opened = r.made()["angle"].clone();
    let (from, stops) = r.read(|v| v.joint_turn(&[31.0]));
    r.drag(from, &stops);
    r.drop_at(stops[0]);
    assert_ne!(r.made()["angle"], opened);
    let mut moved = before.clone();
    moved["features"][12]["angle"] = r.made()["angle"].clone();
    assert_eq!(saved(&mut r), moved);
    r.keys("escape");
    assert_eq!((r.running(), saved(&mut r)), (None, before));
}

#[gpui::test]
fn a_picked_body_that_goes_or_another_document_ends_it(app: &mut TestAppContext) {
    let links = four_bar(AS_MADE);
    let Some(mut r) = rig(app, features(&links), json!({})) else { return };
    r.tool("mechanism");
    r.edge(1, links[0].rail());
    r.keys("1");
    r.edge(2, links[1].upright(links[1].from));
    let gone = |r: &mut Rig, ids: [&str; 3]| {
        let ids = ids.map(String::from).to_vec();
        r.cx.update(|_, cx| r.s.update(cx, |s, cx| s.delete_rows(ids, cx)));
    };
    gone(&mut r, ["f10", "f11", "f12"]);
    r.built(|v| v.bodies().len() == 3);
    assert_eq!(r.prompt(), Some(tr!("tool.mechanism.pickJoins", id = "pin1")), "body4 is not in it");
    gone(&mut r, ["f4", "f5", "f6"]);
    r.built(|v| v.bodies().len() == 2);
    assert_eq!((r.prompt(), r.card()), (None, false));

    r.tool("mechanism");
    assert!(r.prompt().is_some());
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), features(&links));
    r.cx.update(|_, cx| r.v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    assert_eq!(r.prompt(), None);
}

#[gpui::test]
fn the_dial_turns_the_linkage_live_with_later_steps_shown(app: &mut TestAppContext) {
    let links = four_bar(AS_MADE);
    let mech = four_bar_step(&links, json!({"drive": "pin1"}));
    let later = json!({"id": "f14", "type": "box", "length": 5.0, "width": 6.0, "height": 7.0});
    let start = with(&links, &[mech, later]);
    let Some(mut r) = rig(app, start.clone(), json!({})) else { return };
    r.built(|v| v.bodies().len() == 5);
    r.pose(&links);
    r.double("step-f13");
    assert_eq!(r.running(), Some("f13".into()));
    r.handle();
    r.keys("escape");
    assert_eq!((r.running(), r.steps()), (None, start.clone()));
    r.double("step-f13");
    r.handle();
    r.keys("enter");
    assert_eq!((r.running(), r.steps()), (None, start.clone()), "left alone it writes no value");

    r.double("step-f13");
    r.handle();
    let (from, stops) = r.read(|v| v.joint_turn(&[15.0, 31.0]));
    r.drag(from, &stops);
    let angle = r.made()["angle"].as_f64().expect("live before the release") as f32;
    assert_eq!(angle.abs(), 30.0);
    // Edges are listed either way along, so the dial may turn about the plane's own up or down.
    let up = r.read(|v| v.joint_shown().unwrap().1).as_vec3().dot(turn() * Vec3::Z).signum();
    let turned = four_bar(AS_MADE + angle * up);
    r.pose(&turned);
    assert_eq!(r.read(|v| v.bodies().len()), 5, "the later step stays");
    r.drop_at(stops[1]);
    r.keys("enter");
    assert_eq!((r.running(), r.made()["angle"].as_f64()), (None, Some(angle as f64)));
    r.undo();
    assert_eq!(r.steps(), start, "one undo step");
}

#[gpui::test]
fn a_slider_drive_opens_where_it_stands_and_keeps_its_last_pose_past_the_end(app: &mut TestAppContext) {
    let links = slider_crank(AS_MADE);
    let start = with(&links, &[slider_step(&links, json!({"drive": "slide1"}))]);
    let Some(mut r) = rig(app, start.clone(), json!({})) else { return };
    r.pose(&links);
    r.double("row-m:f13");
    assert_eq!(r.running(), Some("f13".into()), "from Items too");
    r.handle();
    let at = r.made()["offset"].as_f64().unwrap() as f32;
    assert!((at.abs() - slid(AS_MADE).abs()).abs() < 1e-3, "{at} is not {}", slid(AS_MADE));
    let sign = at.signum() * slid(AS_MADE).signum();

    let (from, to) = r.read(|v| v.joint_slide(30.0));
    r.drag(from, &[to]);
    let why = |v: &Viewport| v.feature_issues().iter().find(|i| i.feature_id == "f13").map(|i| i.message.clone());
    let v = r.v.clone();
    wait("the refusal", r.cx, |cx| why(v.read(cx)).is_some());
    r.redraw();
    let said = r.read(why).unwrap();
    assert!(said.starts_with("The linkage cannot reach this value, it locks near"), "{said}");
    r.pose(&links);
    assert!(r.read(|v| v.joint_shown().is_some()), "the arrow stays to take it back");
    r.drop_at(to);
    r.keys("escape");
    assert_eq!((r.running(), r.steps()), (None, start.clone()));
    r.built(|v| why(v).is_none());

    let to = sign * slid(70.0);
    r.double("step-f13");
    r.handle();
    r.keys(&format!("{} enter", typed(&format!("{to:.3}"))));
    assert_eq!((r.running(), r.made()["offset"].as_f64()), (None, format!("{to:.3}").parse().ok()));
    r.pose(&slider_crank(70.0));
    r.undo();
    assert_eq!(r.steps(), start, "one undo step");
    r.pose(&links);
    r.double("row-m:f13");
    r.handle();
    r.keys("ctrl-a 0 enter");
    assert_eq!((r.running(), r.made()["offset"].as_f64()), (None, Some(0.0)), "0 is a place on the rail");
    r.undo();
    assert_eq!(r.steps(), start);
}

#[gpui::test]
fn a_parameter_that_holds_the_drive_is_what_moves(app: &mut TestAppContext) {
    let links = four_bar(AS_MADE);
    let start = with(&links, &[four_bar_step(&links, json!({"drive": "pin1", "angle": 10.0}))]);
    let def = |expr: &str| {
        json!({"swing": {"expr": "10", "value": 10.0, "unit": "deg"},
            "d1": {"expr": expr, "value": 10.0, "unit": "deg",
                "target": {"kind": "feature", "feature": "f13", "field": "angle"}}})
    };
    let Some(mut r) = rig(app, start.clone(), def("swing")) else { return };
    r.double("step-f13");
    r.handle();
    let (from, stops) = r.read(|v| v.joint_turn(&[38.0]));
    r.drag(from, &stops);
    r.drop_at(stops[0]);
    let angle = r.made()["angle"].as_f64().unwrap();
    assert_ne!(angle, 10.0);
    let params = r.read(|v| v.doc().unwrap()["paramDefs"].clone());
    assert_eq!(params["swing"]["value"].as_f64(), Some(angle));
    assert_eq!(params["d1"]["expr"], json!("swing"), "the link is kept");
    r.keys("enter");
    r.undo();
    assert_eq!((r.steps(), r.read(|v| v.doc().unwrap()["paramDefs"].clone())), (start, def("swing")));
}

#[gpui::test]
fn an_expression_on_the_drive_opens_the_value_rows(app: &mut TestAppContext) {
    let links = four_bar(AS_MADE);
    let start = with(&links, &[four_bar_step(&links, json!({"drive": "pin1", "angle": 10.0}))]);
    let defs = json!({"swing": {"expr": "5", "value": 5.0, "unit": "deg"},
        "d1": {"expr": "swing * 2", "value": 10.0, "unit": "deg",
            "target": {"kind": "feature", "feature": "f13", "field": "angle"}}});
    let Some(mut r) = rig(app, start.clone(), defs) else { return };
    for row in ["step-f13", "row-m:f13"] {
        r.double(row);
        assert_eq!((r.running(), r.said()), (None, Some(i18n::t("edit.valuesInHistory"))), "{row}");
        assert_eq!(r.rows(), ["f13"], "{row}");
    }
    assert_eq!(r.steps(), start);
}

#[gpui::test]
fn a_value_past_the_end_leaves_the_range_to_be_found_again(app: &mut TestAppContext) {
    let links = slider_crank(AS_MADE);
    let start = with(&links, &[slider_step(&links, json!({"drive": "slide1"}))]);
    let Some(mut r) = rig(app, start, json!({})) else { return };
    r.double("step-f13");
    r.handle();
    r.built(|v| v.stop_ends("offset").is_some());
    let v = r.v.clone();
    r.cx.update(|_, cx| v.update(cx, |v, cx| v.drive_to(90.0, cx)));
    wait("the search from there to be refused", r.cx, |cx| v.read(cx).motion_range().is_some_and(|m| m.failed));
    r.cx.update(|_, cx| v.update(cx, |v, cx| v.drive_to(10.0, cx)));
    r.built(|v| v.stop_ends("offset").is_some());
}

/// The four bar with a block standing in the crank's way on one side of it.
fn blocked() -> Value {
    let links = four_bar(AS_MADE);
    let mut start = with(&links, &[four_bar_step(&links, json!({"drive": "pin1"}))]);
    let block = Link { from: polar(9.0, 112.0), to: polar(13.0, 112.0), z: 5.0 };
    let mut more = features(&[block]);
    for (f, id) in more.as_array_mut().unwrap().iter_mut().zip(["f14", "f15", "f16"]) {
        f["id"] = json!(id);
        if f["type"] == "move" {
            f["bodies"] = json!(["body5"]);
        }
    }
    start.as_array_mut().unwrap().append(more.as_array_mut().unwrap());
    start
}

#[gpui::test]
fn a_drag_stops_where_two_parts_touch_unless_told_not_to(app: &mut TestAppContext) {
    let start = blocked();
    let Some(mut r) = rig(app, start.clone(), json!({})) else { return };
    r.built(|v| v.bodies().len() == 5);
    r.double("step-f13");
    r.handle();
    r.built(|v| v.stop_ends("angle").is_some());
    let ends = r.read(|v| v.stop_ends("angle")).unwrap();
    let at = r.made()["angle"].as_f64().unwrap();
    // The block is met first on its own side of the crank, which way round the picked edge decides.
    let near = ends.iter().min_by(|a, b| (a.0 - at).abs().total_cmp(&(b.0 - at).abs())).unwrap().clone();
    let (stop, End::Contact(a, b)) = near else { panic!("{ends:?}") };
    assert!((20.0..62.0).contains(&(stop - at).abs()), "{at} {ends:?}");
    let way = (stop - at).signum();

    let over = |r: &mut Rig| r.read(|v| v.joint_turn(&[way * 10.0, way * 35.0, way * 75.0]));
    let (from, stops) = over(&mut r);
    r.drag(from, &stops);
    assert_eq!(r.made()["angle"], json!(stop));
    assert_eq!(r.said(), Some(tr!("tool.joint.touch", a = a.as_str(), b = b.as_str())));
    r.drop_at(stops[2]);
    r.keys("escape");
    assert_eq!(r.steps(), start);

    r.double("step-f13");
    r.handle();
    r.cx.update(|_, cx| r.v.update(cx, |v, cx| v.toggle_contact_stop(cx)));
    let (from, stops) = over(&mut r);
    r.drag(from, &stops);
    let past = r.made()["angle"].as_f64().unwrap();
    assert!((past - stop) * way > 5.0, "{past} is past {stop}");
    r.drop_at(stops[2]);
}

#[gpui::test]
fn ok_before_the_contact_is_found_still_stops_there(app: &mut TestAppContext) {
    let start = blocked();
    let Some(mut r) = rig(app, start.clone(), json!({})) else { return };
    r.built(|v| v.bodies().len() == 5);
    r.double("step-f13");
    r.handle();
    r.built(|v| v.stop_ends("angle").is_some());
    let at = r.made()["angle"].as_f64().unwrap();
    let ends = r.read(|v| v.stop_ends("angle")).unwrap().map(|e| e.0);
    let stop = ends.into_iter().min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs())).unwrap();
    let way = (stop - at).signum();
    r.keys("escape");

    let v = r.v.clone();
    let past_it = |r: &mut Rig| {
        r.double("step-f13");
        r.handle();
        r.cx.update(|_, cx| v.update(cx, |v, _| v.stops_stall()));
        let (from, past) = r.read(|v| v.joint_turn(&[way * 10.0, way * 35.0, way * 75.0]));
        r.drag(from, &past);
        r.drop_at(past[2]);
        assert_ne!(r.made()["angle"], json!(stop), "not known yet");
        r.keys("enter");
    };
    past_it(&mut r);
    r.cx.update(|_, cx| v.update(cx, |v, cx| v.stops_go(cx)));
    r.built(|v| v.running().is_none());
    assert_eq!(r.made()["angle"], json!(stop));
    r.undo();
    assert_eq!(r.steps(), start, "one undo step");

    past_it(&mut r);
    r.keys("escape");
    r.cx.update(|_, cx| v.update(cx, |v, cx| v.stops_go(cx)));
    r.redraw();
    assert_eq!((r.running(), r.steps()), (None, start), "Esc takes the waiting OK back");

    past_it(&mut r);
    let (from, back) = r.read(|v| v.joint_turn(&[-way * 5.0]));
    r.drag(from, &back);
    r.cx.update(|_, cx| v.update(cx, |v, cx| v.stops_go(cx)));
    r.built(|v| v.running().is_none() || v.stop_ends("angle").is_some());
    assert!(r.running().is_some(), "a new drag takes it back too");
    r.drop_at(back[0]);
}

#[gpui::test]
fn a_played_motion_runs_to_each_contact_and_holds_when_asked(app: &mut TestAppContext) {
    let start = blocked();
    let Some(mut r) = rig(app, start.clone(), json!({})) else { return };
    r.built(|v| v.bodies().len() == 5);
    r.double("step-f13");
    r.handle();
    let from = r.made()["angle"].as_f64().unwrap();
    r.row("range-play");
    assert!(r.read(Viewport::drive_playing));
    r.built(|v| !v.drive_playing());
    let [(low, _), (high, End::Contact(a, b))] = r.read(|v| v.stop_ends("angle")).unwrap() else {
        panic!("no contact")
    };
    assert_eq!(r.made()["angle"], json!(high));
    assert_eq!(r.said(), Some(tr!("tool.joint.touch", a = a.as_str(), b = b.as_str())));

    r.row("range-play");
    r.built(|v| v.drive_value().is_some_and(|(_, at)| at < high - 5.0));
    r.row("range-play");
    let held = r.made()["angle"].as_f64().unwrap();
    for _ in 0..5 {
        r.cx.executor().advance_clock(std::time::Duration::from_millis(50));
        r.redraw();
    }
    assert_eq!((r.read(Viewport::drive_playing), r.made()["angle"].as_f64()), (false, Some(held)));

    r.row("range-play");
    r.built(|v| !v.drive_playing());
    assert_eq!(r.made()["angle"], json!(low), "on the way it was held on, started at {from}");
    r.row("range-play");
    r.cx.update(|_, cx| r.v.update(cx, |v, cx| v.set_drive_limits([None, Some(from)], cx)));
    r.built(|v| !v.drive_playing());
    assert_eq!(r.made()["angle"].as_f64(), Some(from), "its own limit ends it too");
    r.row("range-play");
    r.keys("escape");
    assert_eq!((r.running(), r.steps()), (None, start));
    assert!(!r.read(Viewport::drive_playing));
}

#[gpui::test]
fn the_range_becomes_the_limits_and_they_hold_the_drag(app: &mut TestAppContext) {
    let start = blocked();
    let Some(mut r) = rig(app, start.clone(), json!({})) else { return };
    r.built(|v| v.bodies().len() == 5);
    r.double("step-f13");
    r.handle();
    assert!(r.cx.debug_bounds("motion-range").is_some());
    r.built(|v| v.stop_ends("angle").is_some());
    let found = r.read(|v| v.motion_range()).unwrap().to_set();
    assert!(r.cx.debug_bounds("range-clear").is_none());
    r.row("range-set");
    assert_eq!(["min", "max"].map(|k| r.made()[k].as_f64()), found);
    assert!(r.cx.debug_bounds("range-set").is_none(), "nothing left to set");
    let turned = r.made()["angle"].as_f64().unwrap();
    r.keys("enter");
    assert_eq!(r.running(), None);
    let kept = r.made();
    assert_eq!(kept["min"].as_f64().zip(kept["max"].as_f64()), found[0].zip(found[1]), "{kept}");
    r.undo();
    assert_eq!(r.steps(), start, "one undo step");

    // The step's own limits hold a drag with nothing in the way too.
    let mut limited = start.clone();
    limited[12]["min"] = json!(turned - 20.0);
    limited[12]["max"] = json!(turned + 20.0);
    let mut doc = r.read(|v| v.doc().unwrap().clone());
    doc.insert("features".into(), limited.clone());
    r.cx.update(|_, cx| r.v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    r.built(|v| v.bodies().len() == 5);
    r.double("step-f13");
    r.handle();
    let (from, stops) = r.read(|v| v.joint_turn(&[-15.0, -40.0]));
    r.drag(from, &stops);
    assert!((r.made()["angle"].as_f64().unwrap() - (turned - 20.0)).abs() < 1e-9, "{}", r.made());
    r.drop_at(stops[1]);
    r.row("range-clear");
    assert_eq!((r.made().get("min"), r.made().get("max")), (None, None));
}
