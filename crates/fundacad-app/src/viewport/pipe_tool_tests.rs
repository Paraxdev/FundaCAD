//! Pipe through the whole shell with a real engine: started, dragged, typed, hollowed, kept, thrown away, reopened.

use std::f64::consts::PI;

use gpui::{point, px, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{gizmo, Viewport};
use crate::selection::Pick;
use crate::shell::test_app::{open, wait};
use crate::tools::along::ALONG;

const XDIR: [f64; 3] = [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0];
pub(super) const LONG: f64 = 45.0;
const BLOCK: f64 = 60.0 * 14.0 * 9.0;

/// A line on a slanted plane off the origin, `v` up its own y axis.
fn sketch(id: &str, v: f64) -> Value {
    json!({"id": id, "type": "sketch",
        "plane": {"origin": [-21.0, 33.0, 22.0], "normal": [2.0 / 3.0, -2.0 / 3.0, 1.0 / 3.0], "xdir": XDIR},
        "entities": [{"id": "l", "type": "line", "x1": -35.0, "y1": v, "x2": 10.0, "y2": v}]})
}

/// A spot of the sketch planes.
pub(super) fn place(u: f64, v: f64) -> glam::Vec3 {
    let (x, n) = (glam::DVec3::from(XDIR), glam::DVec3::new(2.0 / 3.0, -2.0 / 3.0, 1.0 / 3.0));
    (glam::DVec3::new(-21.0, 33.0, 22.0) + x * u + n.cross(x) * v).as_vec3()
}

fn volume(v: &Viewport) -> f64 {
    let mut six = 0.0;
    for b in v.shown_bodies() {
        let p = |i: u32| glam::Vec3::from_slice(&b.positions[i as usize * 3..]).as_dvec3();
        six += b.indices.chunks_exact(3).map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2])))).sum::<f64>();
    }
    six / 6.0
}

pub(super) fn ring(outer: f64, inner: f64) -> f64 {
    PI / 4.0 * (outer * outer - inner * inner)
}

pub(super) struct Bench<'a> {
    pub(super) v: gpui::Entity<Viewport>,
    pub(super) cx: &'a mut VisualTestContext,
}

impl<'a> Bench<'a> {
    pub(super) fn new(app: &'a mut TestAppContext, lines: usize) -> Option<Self> {
        let (_files, v, cx) = open(app, None)?;
        let mut list = vec![
            json!({"id": "b1", "type": "box", "length": 60, "width": 14, "height": 9}),
            json!({"id": "m1", "type": "move", "bodies": ["body1"], "dx": 5, "dy": -4, "dz": -13, "rx": 15, "ry": 10, "rz": 25}),
        ];
        list.extend((0..lines).map(|i| sketch(&format!("s{i}"), 12.0 * i as f64)));
        let mut doc = crate::files::new_document();
        doc.insert("features".into(), json!(list));
        cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
        let mut b = Bench { v, cx };
        b.holds(0.0);
        // The view opens on the body alone, with the lines above its top edge.
        b.v.clone().update(b.cx, |v, _| {
            v.win.motion = Default::default();
            v.win.camera.fit(glam::vec3(-8.0, 14.0, 4.0), 60.0);
        });
        Some(b)
    }

    /// Waits until the model holds `more` than the block. A round wall's mesh is a little short of the true volume.
    pub(super) fn holds(&mut self, more: f64) {
        let v = self.v.clone();
        wait(&format!("{more} mm3 of pipe"), self.cx, |cx| {
            (volume(v.read(cx)) - BLOCK - more).abs() < 0.1 + more * 0.02
        });
        self.read(|v| assert!(v.feature_issues().is_empty()));
    }

    pub(super) fn read<R>(&self, f: impl FnOnce(&Viewport) -> R) -> R {
        self.cx.read(|cx| f(self.v.read(cx)))
    }

    fn start(&mut self, picks: Vec<Pick>) {
        self.run("pipe", picks);
    }

    pub(super) fn run(&mut self, tool: &'static str, picks: Vec<Pick>) {
        let v = self.v.clone();
        self.cx.update(|window, cx| {
            v.update(cx, |v, cx| v.set_selection(picks, cx));
            crate::commands::run(tool, window, cx);
        });
        self.cx.run_until_parked();
    }

    pub(super) fn list(&self) -> Value {
        self.read(|v| v.doc().unwrap()["features"].clone())
    }

    pub(super) fn last(&self) -> Value {
        self.list().as_array().unwrap().last().unwrap().clone()
    }

    pub(super) fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    pub(super) fn option(&mut self, field: &'static str, value: Value) {
        let (v, id) = (self.v.clone(), self.last()["id"].as_str().unwrap().to_owned());
        self.cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                let set = move |d: &mut crate::tools::Doc| crate::inspector::set_option(d, &id, field, &value);
                if v.running().is_some() {
                    v.run_edit(move |_, d| set(d).unwrap(), cx);
                } else {
                    v.edit(set, cx).unwrap();
                }
            })
        });
        self.cx.run_until_parked();
    }

    pub(super) fn click(&mut self, at: glam::Vec3) {
        let spot = self.read(|v| v.to_screen(at).unwrap());
        self.cx.simulate_mouse_move(spot, None, Modifiers::none());
        self.cx.simulate_click(spot, Modifiers::none());
        self.cx.run_until_parked();
    }

    /// Pulls the arrow `by` mm further out.
    fn drag(&mut self, by: f32) {
        let (from, to) = self.v.clone().update(self.cx, |v, _| {
            let (kind, f, at) = v.gizmo_target().expect("the diameter arrow");
            assert_eq!(kind, gizmo::Kind::Pipe);
            let shapes = v.gizmo_shapes(kind, &f, at).unwrap();
            let mid = shapes[0].1.iter().sum::<glam::Vec2>() / shapes[0].1.len() as f32;
            let n = v.normal_frame(kind, &f).unwrap().1;
            let d = v.to_screen(at + n * by).unwrap() - v.to_screen(at).unwrap();
            let from = point(px(mid.x), px(mid.y));
            (from, from + d)
        });
        self.cx.simulate_mouse_move(from, None, Modifiers::none());
        self.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
        assert!(self.read(|v| v.gizmo_dragging()), "the press took the arrow");
        self.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
        self.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
        self.cx.run_until_parked();
    }
}

#[gpui::test]
fn the_only_line_becomes_a_pipe_dragged_typed_hollowed_and_kept_in_one_step(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 1) else { return };
    let before = b.list();
    b.start(Vec::new());
    assert_eq!(b.last()["path"], json!("s0"));
    b.holds(ring(10.0, 0.0) * LONG);

    b.drag(3.0);
    let d = b.last()["diameter"].as_f64().unwrap();
    assert!((15.0..=17.0).contains(&d), "3 mm more on each side, got {d}");
    b.holds(ring(d, 0.0) * LONG);

    let field = b.cx.debug_bounds("tool:f4:field:0").expect("the value box");
    b.cx.simulate_click(field.center(), Modifiers::none());
    b.cx.simulate_keystrokes("ctrl-a");
    b.cx.simulate_input("20");
    b.cx.run_until_parked();
    b.holds(ring(20.0, 0.0) * LONG);
    b.option("hollow", json!(true));
    assert_eq!(b.last()["thickness"], json!(2.0));
    b.holds(ring(20.0, 16.0) * LONG);
    b.keys("enter");
    assert!(b.read(|v| v.running().is_none()));
    b.holds(ring(20.0, 16.0) * LONG);
    b.option("hollow", json!(false));
    assert_eq!(b.last().get("thickness"), None);
    b.holds(ring(20.0, 0.0) * LONG);

    let v = b.v.clone();
    for _ in 0..2 {
        b.cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    }
    assert_eq!(b.list(), before, "one step to make it, one to fill it");
    b.holds(0.0);
}

#[gpui::test]
fn it_waits_for_its_path_takes_a_clicked_line_and_esc_leaves_nothing(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 2) else { return };
    let before = b.list();
    b.start(Vec::new());
    assert_eq!(b.read(|v| v.arm()), Some(ALONG));
    b.click(place(-5.0, 12.0));
    assert_eq!((b.read(|v| v.arm()), &b.last()["path"]), (None, &json!("s1")));
    b.holds(ring(10.0, 0.0) * LONG);
    b.keys("escape");
    assert!(b.read(|v| v.running().is_none()));
    assert_eq!(b.list(), before);
    b.holds(0.0);
}

#[gpui::test]
fn a_picked_edge_carries_a_pipe_that_joins_its_body_and_opens_again(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 1) else { return };
    let edge = b.read(|v| v.edge_pick(0, 0).unwrap());
    b.start(vec![edge]);
    assert_eq!((b.last().get("path"), b.last()["edges"].as_array().map(Vec::len)), (None, Some(1)));
    assert!(b.v.clone().update(b.cx, |v, _| v.gizmo_target()).is_some(), "the arrow stands on the edge");
    b.cx.simulate_input("2");
    b.cx.run_until_parked();
    b.option("operation", json!("join"));
    let v = b.v.clone();
    wait("one body with a round lip", b.cx, |cx| {
        let v = v.read(cx);
        v.shown_bodies().len() == 1 && volume(v) > BLOCK + 5.0
    });
    let more = b.read(|v| volume(v) - BLOCK);
    let long = [60.0, 14.0, 9.0].map(|l| PI * 0.75 * l);
    assert!(long.iter().any(|l| (more - l).abs() < l * 0.05), "three quarters of a round bar stand out, got {more}");
    b.keys("enter");
    let kept = b.last();
    let id = kept["id"].as_str().unwrap().to_owned();
    b.cx.update(|window, cx| v.update(cx, |v, cx| assert!(v.open_step(&id, window, cx))));
    b.cx.run_until_parked();
    assert!(b.read(|v| v.running().is_some()), "it opens from the History again");
    b.cx.simulate_input("3");
    b.keys("enter");
    assert_eq!((b.last()["diameter"].as_f64(), &b.last()["edges"]), (Some(3.0), &kept["edges"]));
}

#[gpui::test]
fn a_wall_thicker_than_the_radius_says_so_and_adds_nothing(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 1) else { return };
    b.start(Vec::new());
    b.holds(ring(10.0, 0.0) * LONG);
    b.keys("enter");
    let (v, id) = (b.v.clone(), b.last()["id"].as_str().unwrap().to_owned());
    b.cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let wall = crate::document::Target::Field { feature: id, key: "thickness".into() };
            v.edit(move |d| crate::inspector::set_number(d, &wall, 6.0), cx).unwrap()
        })
    });
    let v = b.v.clone();
    wait("the refusal", b.cx, |cx| !v.read(cx).feature_issues().is_empty());
    let said = b.read(|v| format!("{:?}", v.feature_issues()));
    assert!(said.contains("wall"), "{said}");
}
