//! Rib and Web through the whole shell with a real engine: started, dragged, typed, kept, thrown away, reopened.

use gpui::{px, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{gizmo, Viewport};
use crate::selection::Pick;
use crate::shell::test_app::{open, wait};

fn slanted() -> Value {
    json!({"origin": [-21.0, 33.0, 12.0], "normal": [2.0 / 3.0, -2.0 / 3.0, 1.0 / 3.0],
        "xdir": [1.0 / 3.0, 2.0 / 3.0, 2.0 / 3.0]})
}

fn line(id: &str, a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"id": id, "type": "line", "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]})
}

fn sketch(id: &str, ents: Value) -> Value {
    json!({"id": id, "type": "sketch", "plane": slanted(), "entities": ents})
}

/// An L bracket 40 wide with a gusset line of legs 30, its ends 1 mm short, or an open box with a cross above.
fn features(web: bool) -> Value {
    if web {
        let rect = |w: f64, h: f64| json!([{"id": "a", "type": "rectangle", "x": 0, "y": 0, "width": w, "height": h}]);
        return json!([
            sketch("s1", rect(80.0, 60.0)),
            {"id": "x1", "type": "extrude", "sketch": "s1", "distance": -30, "operation": "new"},
            sketch("s3", rect(70.0, 50.0)),
            {"id": "x3", "type": "extrude", "sketch": "s3", "distance": -26, "operation": "cut"},
            sketch("s2", json!([line("h", [-34.0, 3.0], [34.0, 3.0]), line("v", [6.0, -24.0], [6.0, 24.0])])),
        ]);
    }
    let pts = [[-5., -5.], [50., -5.], [50., 0.], [0., 0.], [0., 45.], [-5., 45.]];
    let ents: Vec<Value> = (0..6).map(|i| line(&format!("e{i}"), pts[i], pts[(i + 1) % 6])).collect();
    json!([
        sketch("s1", json!(ents)),
        {"id": "x1", "type": "extrude", "sketch": "s1", "distance": 20, "symmetric": true, "operation": "new"},
        sketch("s2", json!([line("g", [1.0, 29.0], [29.0, 1.0])])),
    ])
}

fn volume(v: &Viewport) -> f64 {
    let mut six = 0.0;
    for b in v.shown_bodies() {
        let p = |i: u32| {
            let i = i as usize * 3;
            glam::DVec3::new(b.positions[i].into(), b.positions[i + 1].into(), b.positions[i + 2].into())
        };
        six += b.indices.chunks_exact(3).map(|t| p(t[0]).dot(p(t[1]).cross(p(t[2])))).sum::<f64>();
    }
    six / 6.0
}

struct Bench<'a> {
    v: gpui::Entity<Viewport>,
    cx: &'a mut VisualTestContext,
    bare: f64,
}

impl<'a> Bench<'a> {
    fn new(app: &'a mut TestAppContext, web: bool, params: Value) -> Option<Self> {
        let (_files, v, cx) = open(app, None)?;
        let mut doc = crate::files::new_document();
        doc.insert("parameters".into(), params);
        doc.insert("features".into(), features(web));
        cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
        let bare = if web { 80. * 60. * 30. - 70. * 50. * 26. } else { (55. * 5. + 45. * 5.) * 40. };
        let mut b = Bench { v, cx, bare };
        b.adds(0.0);
        Some(b)
    }

    /// Waits until the model has `more` than the bare part, exact to the mesh's single precision.
    fn adds(&mut self, more: f64) {
        let (v, want) = (self.v.clone(), self.bare + more);
        wait(&format!("{more} mm3 added"), self.cx, |cx| (volume(v.read(cx)) - want).abs() < 0.2);
        self.cx.read(|cx| assert!(self.v.read(cx).feature_issues().is_empty()));
    }

    fn read<R>(&self, f: impl FnOnce(&Viewport) -> R) -> R {
        self.cx.read(|cx| f(self.v.read(cx)))
    }

    fn run(&mut self, tool: &str, pick: Option<&str>) {
        let (v, picks) = (self.v.clone(), pick.map(|s| Pick::Sketch { feature: s.into() }));
        self.cx.update(|window, cx| {
            v.update(cx, |v, cx| v.set_selection(picks.into_iter().collect(), cx));
            crate::commands::run(tool, window, cx);
        });
        self.cx.run_until_parked();
    }

    fn last(&self) -> Value {
        self.read(|v| v.doc().unwrap()["features"].as_array().unwrap().last().unwrap().clone())
    }

    fn set(&mut self, key: &'static str, value: Value) {
        let v = self.v.clone();
        self.cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                let id = v.running().unwrap().feature.clone();
                v.run_edit(
                    |_, d| {
                        let f = d["features"].as_array_mut().unwrap().iter_mut().find(|f| f["id"] == json!(id));
                        f.unwrap()[key] = value;
                    },
                    cx,
                );
            })
        });
        self.cx.run_until_parked();
    }

    fn undo(&mut self) {
        let v = self.v.clone();
        self.cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
        self.cx.run_until_parked();
    }
}

/// The triangle of legs 30 a line at 45 degrees closes off in the bracket's corner.
const GUSSET: f64 = 450.0;

#[gpui::test]
fn a_gusset_is_dragged_flipped_kept_in_one_step_and_undone(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, false, json!({})) else { return };
    let before = b.read(|v| v.doc().unwrap().clone());
    b.run("rib", Some("s2"));
    b.adds(GUSSET * 2.0);

    let (from, to) = b.v.clone().update(b.cx, |v, _| {
        let (kind, f, at) = v.gizmo_target().expect("the thickness arrow");
        assert_eq!(kind, gizmo::Kind::Rib);
        let shapes = v.gizmo_shapes(kind, &f, at).unwrap();
        let mid = shapes[0].1.iter().sum::<glam::Vec2>() / shapes[0].1.len() as f32;
        let n = crate::tools::rib::frame(v.doc().unwrap(), &f).unwrap().1;
        let d = v.to_screen(at + n * 4.0).unwrap() - v.to_screen(at).unwrap();
        let from = gpui::point(px(mid.x), px(mid.y));
        (from, from + d)
    });
    b.cx.simulate_mouse_move(from, None, Modifiers::none());
    b.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    assert!(b.read(|v| v.gizmo_dragging()), "the press took the arrow");
    b.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    b.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    b.cx.run_until_parked();
    let t = b.last()["thickness"].as_f64().unwrap();
    assert!((8.0..=12.0).contains(&t), "4 mm more on each side, got {t}");
    b.adds(GUSSET * t);
    assert!(b.read(|v| v.running().is_some()), "letting go only ends the drag");

    let popup = |b: &mut Bench, by: glam::Vec3| {
        b.v.clone().update(b.cx, |v, _| {
            v.gizmo_target().unwrap();
            v.gizmo.shift_root(by);
            v.popup_place().unwrap().0
        })
    };
    let placed = popup(&mut b, glam::Vec3::ZERO);
    assert_ne!(popup(&mut b, glam::Vec3::splat(9.0)), placed, "the popup takes the arrow's place, not a new solve");
    b.set("side", json!("inside"));
    b.set("side", json!("center"));
    assert_eq!(popup(&mut b, glam::Vec3::ZERO), placed);

    for side in ["inside", "outside"] {
        b.set("side", json!(side));
        b.adds(GUSSET * t);
    }
    b.cx.simulate_keystrokes("enter");
    b.cx.run_until_parked();
    assert!(b.read(|v| v.running().is_none()));
    let kept = b.last();
    assert_eq!((&kept["type"], &kept["kind"], &kept["side"]), (&json!("rib"), &json!("rib"), &json!("outside")));
    b.adds(GUSSET * t);
    b.undo();
    assert_eq!(b.read(|v| v.doc().unwrap()["features"].clone()), before["features"], "one step, one undo");
    b.adds(0.0);
}

#[gpui::test]
fn a_typed_thickness_shows_live_esc_writes_nothing_and_a_parameter_drives_it(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, false, json!({"wall": 6})) else { return };
    let before = b.read(|v| v.doc().unwrap().clone());
    b.run("rib", Some("s2"));
    b.cx.simulate_input("5");
    b.cx.run_until_parked();
    b.adds(GUSSET * 5.0);
    b.cx.simulate_keystrokes("escape");
    b.cx.run_until_parked();
    assert!(b.read(|v| v.running().is_none()));
    assert_eq!(b.read(|v| v.doc().unwrap()["features"].clone()), before["features"]);
    b.adds(0.0);

    for wall in [6.0, 3.0] {
        let v = b.v.clone();
        let rib = json!({"id": "r9", "type": "rib", "kind": "rib", "sketch": "s2", "thickness": "wall"});
        b.cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                v.edit(
                    move |d| {
                        d["parameters"]["wall"] = json!(wall);
                        let list = d["features"].as_array_mut().unwrap();
                        list.retain(|f| f["id"] != "r9");
                        list.push(rib.clone());
                        Ok(())
                    },
                    cx,
                )
            })
            .unwrap()
        });
        b.cx.run_until_parked();
        b.adds(GUSSET * wall);
    }
}

#[gpui::test]
fn a_web_cross_waits_for_its_line_and_its_rows_change_it(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, true, json!({})) else { return };
    let cross = |t: f64| (70.0 * t + 50.0 * t - t * t) * 26.0;
    b.run("web", None);
    assert_eq!(b.read(|v| v.arm()), Some(crate::tools::rib::LINE));
    let v = b.v.clone();
    let pick = |b: &mut Bench, s: &str| {
        let p = Pick::Sketch { feature: s.into() };
        b.cx.update(|_, cx| v.update(cx, |v, cx| v.pick_target(p, true, cx)));
        b.cx.run_until_parked();
    };
    pick(&mut b, "s1");
    assert_eq!(b.last().get("sketch"), None, "closed areas are refused");
    pick(&mut b, "s2");
    b.adds(cross(2.0));
    b.cx.simulate_input("4");
    b.adds(cross(4.0));
    b.cx.simulate_keystrokes("enter");
    b.cx.run_until_parked();
    let id = b.last()["id"].as_str().unwrap().to_owned();
    assert_eq!(b.last()["kind"], json!("web"));
    let edit = |b: &mut Bench, f: fn(&mut crate::tools::Doc, &str) -> Result<(), String>| {
        let id = id.clone();
        b.cx.update(|_, cx| v.update(cx, |v, cx| v.edit(move |d| f(d, &id), cx)).unwrap());
        b.cx.run_until_parked();
    };
    edit(&mut b, |d, id| {
        let depth = crate::document::Target::Field { feature: id.into(), key: "depth".into() };
        crate::inspector::set_number(d, &depth, 10.0)
    });
    b.adds(cross(4.0) / 2.6);
    edit(&mut b, |d, id| crate::inspector::set_option(d, id, "kind", &json!("rib")));
    let v = b.v.clone();
    wait("the refusal of a rib from two crossing lines", b.cx, |cx| !v.read(cx).feature_issues().is_empty());
}

/// The bracket keys light faces and edges, never a sketch line.
#[gpui::test]
fn a_lit_face_or_edge_is_no_line_and_a_running_web_takes_neither(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, true, json!({})) else { return };
    let v = b.v.clone();
    let body = b.read(|v| v.shown_bodies()[0].id.clone());
    let lit = [Pick::Edge { body: body.clone(), edge: 0, mid: [0.0; 3], dir: None }, Pick::Body { body }];
    b.run("web", None);
    for pick in lit {
        b.cx.update(|_, cx| v.update(cx, |v, cx| v.take_step(pick, false, cx)));
        b.cx.run_until_parked();
        assert_eq!(b.read(|v| v.arm()), Some(crate::tools::rib::LINE));
        assert_eq!(b.last().get("sketch"), None);
    }
    assert!(!b.cx.update(|_, cx| v.update(cx, |v, cx| v.refuse_step(cx))), "it still waits for a line");
    b.cx.update(|_, cx| v.update(cx, |v, cx| v.pick_target(Pick::Sketch { feature: "s2".into() }, true, cx)));
    b.adds((70.0 * 2.0 + 50.0 * 2.0 - 4.0) * 26.0);
    assert!(b.cx.update(|_, cx| v.update(cx, |v, cx| v.refuse_step(cx))), "it has its line");
    b.cx.simulate_input("4");
    b.adds((70.0 * 4.0 + 50.0 * 4.0 - 16.0) * 26.0);
}

#[gpui::test]
fn a_typed_depth_fills_toward_the_corner_from_either_end_of_the_line(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, false, json!({})) else { return };
    let high = 30.0 / 2f64.sqrt();
    for ends in [[[1.0, 29.0], [29.0, 1.0]], [[29.0, 1.0], [1.0, 29.0]]] {
        for depth in [3.0, 10.0] {
            let v = b.v.clone();
            b.cx.update(|_, cx| {
                v.update(cx, |v, cx| {
                    v.edit(
                        move |d| {
                            let list = d["features"].as_array_mut().unwrap();
                            list.truncate(2);
                            list.push(sketch("s2", json!([line("g", ends[0], ends[1])])));
                            list.push(
                                json!({"id": "r1", "type": "rib", "kind": "rib", "sketch": "s2", "thickness": 2}),
                            );
                            let t = crate::document::Target::Field { feature: "r1".into(), key: "depth".into() };
                            crate::inspector::set_number(d, &t, depth)
                        },
                        cx,
                    )
                })
                .unwrap()
            });
            b.cx.run_until_parked();
            b.adds(GUSSET * 2.0 * (1.0 - (1.0 - depth / high).powi(2)));
        }
    }
}

#[gpui::test]
fn esc_and_another_document_drop_a_rib_at_every_stage(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, false, json!({})) else { return };
    let before = b.read(|v| v.doc().unwrap()["features"].clone());
    b.run("rib", Some("s2"));
    b.adds(GUSSET * 2.0);
    let (from, to) = b.v.clone().update(b.cx, |v, _| {
        let (kind, f, at) = v.gizmo_target().expect("the thickness arrow");
        let shapes = v.gizmo_shapes(kind, &f, at).unwrap();
        let mid = shapes[0].1.iter().sum::<glam::Vec2>() / shapes[0].1.len() as f32;
        let n = crate::tools::rib::frame(v.doc().unwrap(), &f).unwrap().1;
        let d = v.to_screen(at + n * 4.0).unwrap() - v.to_screen(at).unwrap();
        let from = gpui::point(px(mid.x), px(mid.y));
        (from, from + d)
    });
    b.cx.simulate_mouse_move(from, None, Modifiers::none());
    b.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    b.cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    b.cx.simulate_keystrokes("escape");
    b.cx.run_until_parked();
    b.cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    b.cx.run_until_parked();
    assert!(!b.read(|v| v.gizmo_dragging()));
    if b.read(|v| v.running().is_some()) {
        b.cx.simulate_keystrokes("escape");
        b.cx.run_until_parked();
    }
    assert!(b.read(|v| v.running().is_none()));
    assert_eq!(b.read(|v| v.doc().unwrap()["features"].clone()), before);

    b.run("web", None);
    assert_eq!(b.read(|v| v.arm()), Some(crate::tools::rib::LINE));
    b.cx.simulate_keystrokes("escape");
    b.cx.run_until_parked();
    assert_eq!(b.read(|v| (v.arm(), v.running().is_some())), (None, false));
    assert_eq!(b.read(|v| v.doc().unwrap()["features"].clone()), before);

    b.run("rib", Some("s2"));
    let v = b.v.clone();
    b.cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    b.cx.run_until_parked();
    assert_eq!(b.read(|v| (v.arm(), v.running().is_some())), (None, false));
    assert_eq!(b.v.clone().update(b.cx, |v, _| v.gizmo_target().is_some()), false);
    assert_eq!(b.read(|v| v.doc().unwrap()["features"].clone()), json!([]));
}

#[gpui::test]
fn the_arrow_of_a_one_sided_web_points_into_its_wall_on_either_turn(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    for end in [[20.0, -20.0], [20.0, 20.0]] {
        let plane = |z: i32| json!({"origin": [0, 0, z], "normal": [0, 0, 1], "xdir": [1, 0, 0]});
        let mut doc = crate::files::new_document();
        doc.insert(
            "features".into(),
            json!([
                {"id": "s1", "type": "sketch", "plane": plane(0),
                    "entities": [{"id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 90, "height": 90}]},
                {"id": "x1", "type": "extrude", "sketch": "s1", "distance": -5, "operation": "new"},
                {"id": "s2", "type": "sketch", "plane": plane(10),
                    "entities": [line("g", [-30.0, 0.0], [0.0, 0.0]), line("h", [0.0, 0.0], end)]},
                {"id": "r1", "type": "rib", "kind": "web", "sketch": "s2", "thickness": 6, "side": "inside"},
            ]),
        );
        cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
        wait("the web", cx, |cx| volume(v.read(cx)) > 90.0 * 90.0 * 5.0 + 1000.0);
        let (at, way) = cx.read(|cx| {
            let d = v.read(cx).doc().unwrap();
            crate::tools::rib::frame(d, &d["features"].as_array().unwrap()[3]).unwrap()
        });
        let ends: Vec<f32> = cx.read(|cx| {
            let bodies = v.read(cx).shown_bodies();
            let points = bodies.iter().flat_map(|b| b.positions.chunks_exact(3).map(glam::Vec3::from_slice));
            points.filter(|p| p.z > 9.0 && p.x < -29.0).map(|p| (p - at).dot(way)).collect()
        });
        let (low, high) = ends.iter().fold((f32::MAX, f32::MIN), |(l, h), d| (l.min(*d), h.max(*d)));
        assert!(low.abs() < 1e-3 && (high - 6.0).abs() < 1e-3, "{end:?}: {ends:?}");
    }
}

/// The bracket with its kept rib.
fn ribbed(app: &mut TestAppContext) -> Option<Bench<'_>> {
    let mut b = Bench::new(app, false, json!({}))?;
    b.run("rib", Some("s2"));
    b.adds(GUSSET * 2.0);
    b.cx.simulate_keystrokes("enter");
    b.cx.run_until_parked();
    Some(b)
}

/// Starts `tool` with a face the rib made picked.
fn pattern_the_rib(b: &mut Bench, tool: &str) {
    let rib = b.last()["id"].clone();
    let face = b.read(|v| {
        v.shown_bodies().iter().find_map(|body| {
            let at = body.face_owners.iter().position(|o| o.as_deref() == rib.as_str())?;
            Some(Pick::Face { body: body.id.clone(), face: at as u32, point: [0.0; 3], normal: [0.0, 0.0, 1.0] })
        })
    });
    let v = b.v.clone();
    b.cx.update(|window, cx| {
        v.update(cx, |v, cx| v.set_selection(vec![face.expect("a face the rib made")], cx));
        crate::commands::run(tool, window, cx);
    });
    b.cx.run_until_parked();
    assert_eq!(b.last()["features"], json!([rib]), "{tool}");
}

/// Patterns the rib with `tool` and takes it back with Esc.
fn pattern_and_leave(b: &mut Bench, tool: &str) {
    let base = b.read(|v| v.doc().unwrap()["features"].clone());
    pattern_the_rib(b, tool);
    b.cx.simulate_keystrokes("escape");
    b.cx.run_until_parked();
    assert!(!b.read(|v| v.running().is_some()), "{tool}");
    assert_eq!(b.read(|v| v.doc().unwrap()["features"].clone()), base, "{tool}");
    b.adds(GUSSET * 2.0);
}

#[gpui::test]
fn a_pattern_of_a_picked_rib_face_repeats_the_rib_and_esc_takes_it_back(app: &mut TestAppContext) {
    let Some(mut b) = ribbed(app) else { return };
    pattern_and_leave(&mut b, "pattern-linear");
    pattern_and_leave(&mut b, "pattern-circular");
}

#[gpui::test]
fn another_document_drops_a_pattern_of_a_rib(app: &mut TestAppContext) {
    let Some(mut b) = ribbed(app) else { return };
    pattern_and_leave(&mut b, "pattern-rect");
    pattern_the_rib(&mut b, "pattern-linear");
    let v = b.v.clone();
    b.cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    b.cx.run_until_parked();
    assert!(!b.read(|v| v.running().is_some()));
    assert_eq!(b.read(|v| v.doc().unwrap()["features"].clone()), json!([]));
}

/// Two stubs on a plate: one over a blind hole, which it fills, one over a hole through, which it cannot.
#[gpui::test]
fn every_note_of_a_web_reaches_its_step_and_its_card(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let top = |z: f64| json!({"origin": [0.0, 0.0, z], "normal": [0.0, 0.0, 1.0], "xdir": [1.0, 0.0, 0.0]});
    let sk = |id: &str, z: f64, ents: Value| json!({"id": id, "type": "sketch", "plane": top(z), "entities": ents});
    let ring = |x: f64| json!([{"id": "c", "type": "circle", "x": x, "y": 3.0, "radius": 3.0}]);
    let plate = json!([{"id": "r", "type": "rectangle", "x": 6.0, "y": -4.0, "width": 100.0, "height": 50.0}]);
    let stubs = json!([line("i", [-21.0, 3.2], [-19.0, 3.2]), line("j", [19.0, 3.2], [21.0, 3.2])]);
    let mut doc = crate::files::new_document();
    doc.insert(
        "features".into(),
        json!([
            sk("a", 0.0, plate),
            {"id": "x1", "type": "extrude", "sketch": "a", "distance": 25.0, "operation": "new"},
            sk("b", 5.0, ring(-20.0)),
            {"id": "x2", "type": "extrude", "sketch": "b", "distance": 80.0, "operation": "cut"},
            sk("c", -5.0, ring(20.0)),
            {"id": "x3", "type": "extrude", "sketch": "c", "distance": 80.0, "operation": "cut"},
            sk("s", 40.0, stubs),
            {"id": "w1", "type": "rib", "kind": "web", "sketch": "s", "thickness": 4},
        ]),
    );
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    wait("a note on the web", cx, |cx| !v.read(cx).feature_issues().is_empty());
    let want = [crate::i18n::t("tool.rib.leavesLineOut"), crate::i18n::t("tool.rib.fillsHole")].join("\n");
    cx.read(|cx| {
        let v = v.read(cx);
        let doc = v.doc().unwrap();
        let card = crate::inspector::rows(doc, "w1", v.feature_issues());
        assert!(card.contains(&crate::inspector::Row::Note { text: want.clone(), warning: true }));
        let step = crate::timeline::chips::marks(doc, v.feature_issues());
        assert_eq!(step.last().unwrap().warning.as_deref(), Some(want.as_str()));
    });
}
