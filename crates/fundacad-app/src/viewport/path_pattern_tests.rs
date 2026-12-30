//! Path Pattern through the whole shell with a real engine: its path clicked, its count changed, kept, thrown away.

use gpui::{point, px, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::Viewport;
use crate::selection::Pick;
use crate::shell::test_app::{open, wait};
use crate::tools::along::ALONG;

const XDIR: [f64; 3] = [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0];
const COPY: f64 = 6.0 * 5.0 * 4.0;
const RAIL: f64 = 60.0 * 14.0 * 9.0;

/// A line on a slanted plane off the origin, `v` up its own y axis.
fn sketch(id: &str, v: f64) -> Value {
    json!({"id": id, "type": "sketch",
        "plane": {"origin": [-21.0, 33.0, 22.0], "normal": [2.0 / 3.0, -2.0 / 3.0, 1.0 / 3.0], "xdir": XDIR},
        "entities": [{"id": "l", "type": "line", "x1": -35.0, "y1": v, "x2": 10.0, "y2": v}]})
}

fn at(u: f64, v: f64) -> glam::Vec3 {
    let (x, n) = (glam::DVec3::from(XDIR), glam::DVec3::new(2.0 / 3.0, -2.0 / 3.0, 1.0 / 3.0));
    (glam::DVec3::new(-21.0, 33.0, 22.0) + x * u + n.cross(x) * v).as_vec3()
}

/// A small block to repeat, a slanted rail with long edges, and `lines` sketches.
fn features(lines: usize) -> Value {
    let mut list = vec![
        json!({"id": "b1", "type": "box", "length": 6, "width": 5, "height": 4}),
        json!({"id": "m1", "type": "move", "bodies": ["body1"], "dx": 37, "dy": -24, "dz": 11, "rx": 20, "ry": 0, "rz": 35}),
        json!({"id": "b2", "type": "box", "length": 60, "width": 14, "height": 9}),
        json!({"id": "m2", "type": "move", "bodies": ["body2"], "dx": 5, "dy": -4, "dz": -13, "rx": 15, "ry": 10, "rz": 25}),
    ];
    list.extend((0..lines).map(|i| sketch(&format!("s{i}"), 12.0 * i as f64)));
    json!(list)
}

fn volume(v: &Viewport) -> f64 {
    let mut six = 0.0;
    for b in v.shown_bodies() {
        let p = |i: u32| glam::Vec3::from_slice(&b.positions[i as usize * 3..]).as_dvec3();
        six += b.indices.chunks_exact(3).map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2])))).sum::<f64>();
    }
    six / 6.0
}

/// The middle of the box round the block and its copies, which stay one body.
fn middle(v: &Viewport) -> glam::Vec3 {
    let b = v.shown_bodies().into_iter().find(|b| b.id == "body1").unwrap();
    let all = || b.positions.chunks_exact(3).map(glam::Vec3::from_slice);
    (all().reduce(glam::Vec3::min).unwrap() + all().reduce(glam::Vec3::max).unwrap()) * 0.5
}

struct Bench<'a> {
    v: gpui::Entity<Viewport>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Bench<'a> {
    fn new(app: &'a mut TestAppContext, lines: usize) -> Option<Self> {
        let (_files, v, cx) = open(app, None)?;
        let mut doc = crate::files::new_document();
        doc.insert("features".into(), features(lines));
        cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
        let mut b = Bench { v, cx };
        b.stands(1);
        Some(b)
    }

    /// Waits until the block stands `n` times, exact to the mesh's single precision.
    fn stands(&mut self, n: usize) {
        let (v, want) = (self.v.clone(), RAIL + COPY * n as f64);
        wait(&format!("{n} blocks"), self.cx, |cx| (volume(v.read(cx)) - want).abs() < 0.2);
        self.read(|v| assert!(v.feature_issues().is_empty()));
    }

    fn read<R>(&self, f: impl FnOnce(&Viewport) -> R) -> R {
        self.cx.read(|cx| f(self.v.read(cx)))
    }

    /// Starts the tool on the block.
    fn start(&mut self) {
        let v = self.v.clone();
        let picks = vec![Pick::Body { body: "body1".into() }];
        self.cx.update(|window, cx| {
            v.update(cx, |v, cx| v.set_selection(picks, cx));
            crate::commands::run("pattern-path", window, cx);
        });
        self.cx.run_until_parked();
    }

    fn list(&self) -> Value {
        self.read(|v| v.doc().unwrap()["features"].clone())
    }

    fn last(&self) -> Value {
        self.list().as_array().unwrap().last().unwrap().clone()
    }

    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    fn click(&mut self, at: Point<Pixels>, mods: Modifiers) {
        self.cx.simulate_mouse_move(at, None, mods);
        self.cx.simulate_mouse_down(at, MouseButton::Left, mods);
        self.cx.simulate_mouse_up(at, MouseButton::Left, mods);
        self.cx.run_until_parked();
    }

    /// A spot clear of the panels on each of two edges of the rail that share a corner, the long one first.
    fn corner(&mut self) -> [Point<Pixels>; 2] {
        let panels: Vec<_> = ["tool-settings", "value-popup", "number-pad", "tool-popup-grip"]
            .into_iter()
            .filter_map(|id| self.cx.debug_bounds(id))
            .collect();
        self.read(|v| {
            let b = v.win.bounds;
            let mut spots: Vec<(u32, [f32; 3], Point<Pixels>)> = Vec::new();
            for (i, j) in (20..180).flat_map(|j| (20..180).map(move |i| (i, j))) {
                let at = b.origin + point(b.size.width * (i as f32 / 200.), b.size.height * (j as f32 / 200.));
                if panels.iter().any(|p| p.dilate(px(8.)).contains(&at)) {
                    continue;
                }
                let Some(hit) = v.picks_ranked(at, v.edge_reach()).1 else { continue };
                if let Pick::Edge { body, edge, mid, .. } = hit.2 {
                    if body == "body2" && spots.iter().all(|s| s.0 != edge) {
                        spots.push((edge, mid, at));
                    }
                }
            }
            let apart = |a: &[f32; 3], b: &[f32; 3]| glam::Vec3::from(*a).distance(glam::Vec3::from(*b));
            let (long, short) = (60f32, 14f32);
            let want = (long * long + short * short).sqrt() / 2.0;
            let found = spots.iter().flat_map(|a| spots.iter().map(move |b| (a, b))).find(|(a, b)| {
                let dir = |s: &[f32; 3]| (glam::Vec3::from(*s) - glam::vec3(5., -4., -13.)).length();
                (apart(&a.1, &b.1) - want).abs() < 0.05 && dir(&a.1) < dir(&b.1)
            });
            let (a, b) = found.unwrap_or_else(|| panic!("no corner among {spots:?}"));
            [a.2, b.2]
        })
    }
}

#[gpui::test]
fn the_only_line_in_view_is_followed_and_plus_and_minus_change_the_count(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 1) else { return };
    let (before, alone) = (b.list(), b.read(middle));
    b.start();
    let f = b.last();
    assert_eq!((&f["type"], &f["path"], &f["bodies"]), (&json!("patternPath"), &json!("s0"), &json!(["body1"])));
    b.stands(4);
    assert!(b.read(|v| crate::items::sketch_visible(v.doc().unwrap(), "s0")), "the path stays in view");
    b.keys("]");
    b.stands(5);
    b.keys("[");
    b.keys("[");
    b.stands(3);
    let half = glam::DVec3::from(XDIR).as_vec3() * 22.5;
    let moved = b.read(middle) - alone;
    assert!(moved.distance(half) < 1e-2, "the copies reach the line's end, so the middle moves {half}, not {moved}");

    b.keys("enter");
    assert!(b.read(|v| v.running().is_none()));
    assert_eq!(b.last()["count"], json!(3));
    b.stands(3);
    let v = b.v.clone();
    b.cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(b.list(), before, "one step, one undo");
    b.stands(1);
}

#[gpui::test]
fn a_click_on_one_of_two_lines_follows_it_and_esc_leaves_the_document_alone(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 2) else { return };
    let before = b.list();
    b.start();
    assert_eq!(b.read(|v| v.arm()), Some(ALONG));
    assert_eq!(b.last().get("path"), None);
    b.keys("]");
    assert_eq!((b.read(|v| v.arm()), &b.last()["count"]), (Some(ALONG), &json!(5)), "it still waits for the path");

    let spot = b.read(|v| v.to_screen(at(-5.0, 12.0)).unwrap());
    b.click(spot, Modifiers::none());
    assert_eq!((b.read(|v| v.arm()), &b.last()["path"]), (None, &json!("s1")));
    b.stands(5);
    b.keys("escape");
    assert!(b.read(|v| v.running().is_none()));
    assert_eq!(b.list(), before);
    b.stands(1);
}

#[gpui::test]
fn picking_edges_in_place_of_a_set_path_outlives_a_new_count(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 1) else { return };
    b.start();
    b.stands(4);
    let v = b.v.clone();
    b.cx.update(|_, cx| v.update(cx, |v, cx| v.set_arm(Some(ALONG), cx)));
    b.cx.run_until_parked();
    assert_eq!(b.read(|v| v.arm()), Some(ALONG));
    b.keys("]");
    assert_eq!((b.read(|v| v.arm()), &b.last()["count"]), (Some(ALONG), &json!(5)));
    let [long, _] = b.corner();
    b.click(long, Modifiers::none());
    assert_eq!((b.read(|v| v.arm()), b.last().get("path")), (None, None));
    b.stands(5);
}

#[gpui::test]
fn edges_are_followed_one_at_a_click_and_joined_with_ctrl(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 2) else { return };
    b.start();
    let [long, short] = b.corner();
    b.click(long, Modifiers::none());
    assert_eq!(b.read(|v| v.arm()), None, "one click is a whole path");
    b.stands(4);
    b.keys("escape");
    b.stands(1);

    b.start();
    let ctrl = Modifiers { control: true, ..Default::default() };
    b.click(long, ctrl);
    assert_eq!(b.read(|v| v.arm()), Some(ALONG), "Ctrl-click waits for more");
    b.click(short, ctrl);
    assert_eq!(b.last()["edges"].as_array().map(Vec::len), Some(2));
    b.keys("enter");
    assert!(b.read(|v| v.running().is_none()));
    b.stands(4);
    assert_eq!(b.last().get("path"), None);
}
