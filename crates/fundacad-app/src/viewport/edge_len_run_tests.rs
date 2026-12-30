use glam::Vec3;
use gpui::{Modifiers, MouseButton, Pixels, Point, TestAppContext};
use serde_json::{json, Value};

use super::feel::turned_box;
use super::{bench, bored, facing, imported, round_of, Bench};
use crate::selection::Pick;

impl Bench<'_> {
    /// Clicks a visible edge `take` agrees with, a fifth of the way in from the end it gives.
    fn click_edge(&mut self, take: impl Fn(&[Vec3]) -> Option<Vec3>) -> f64 {
        let spots: Vec<Point<Pixels>> = self.act(|v, _| {
            v.scene.bodies[0].warm_sharpness();
            let near = |line: &Vec<Vec3>| {
                let end = take(line)?;
                let (a, b) = (line[0], line[line.len() - 1]);
                let far = if end == a { b } else { a };
                let at = if a.distance(b) < 1e-3 || line.len() > 2 { line[line.len() / 5] } else { end.lerp(far, 0.2) };
                v.sees(at).then(|| v.to_screen(at)).flatten()
            };
            v.picking.lines()[0].iter().filter_map(near).collect()
        });
        for at in spots {
            self.cx.simulate_mouse_move(at, None, Modifiers::none());
            self.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
            self.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
            self.cx.run_until_parked();
            let hit = self.act(|v, _| {
                let [Pick::Edge { edge, .. }] = &v.selection().picks[..] else { return false };
                take(&v.picking.lines()[0][*edge as usize]).is_some()
            });
            if hit {
                return self.size();
            }
        }
        panic!("no such edge on screen");
    }

    /// The selected edge as the box reads it.
    fn size(&mut self) -> f64 {
        self.act(|v, _| v.len_read(&v.selection().picks[0]).unwrap().size() as f64)
    }

    fn keys(&mut self, keys: &str) {
        for k in keys.split(' ') {
            let text = (k.chars().count() == 1).then_some(k);
            assert!(self.act(|v, cx| v.len_key(k, text, cx)), "{k} was not taken, {:?}", self.said());
        }
    }

    fn said(&mut self) -> Option<String> {
        self.act(|v, _| v.said.clone())
    }

    fn problem(&mut self) -> Option<String> {
        self.act(|v, _| v.len_problem())
    }

    fn far_end(&mut self) -> [Vec3; 2] {
        self.act(|v, _| {
            let Pick::Edge { edge, .. } = &v.selection().picks[0] else { panic!() };
            let l = &v.picking.lines()[0][*edge as usize];
            [l[0], l[l.len() - 1]]
        })
    }

    /// Types `typed` on the selected edge, which ends up that long, with one undo that takes it back.
    fn sets(&mut self, typed: &str, want: f64) -> Value {
        let before = self.doc();
        self.keys(typed);
        self.keys("enter");
        assert_eq!(self.problem(), None);
        assert!(!self.act(|v, _| v.len_open()));
        self.built();
        assert_eq!((self.said(), self.errors()), (None, vec![]));
        assert!((self.size() - want).abs() < 1e-3, "{} for {want}", self.size());
        let after = self.doc();
        self.act(|v, cx| v.undo(cx));
        assert_eq!(self.doc(), before, "one undo takes it all back");
        self.act(|v, cx| v.redo(cx));
        self.built();
        assert_eq!(self.doc(), after);
        after["features"].clone()
    }
}

fn straight(way: Vec3) -> impl Fn(&[Vec3]) -> Option<Vec3> {
    move |l: &[Vec3]| {
        let (a, b) = (l[0], *l.last()?);
        let dir = (b - a).try_normalize()?.dot(way.normalize());
        (l.len() == 2 && dir.abs() > 0.999).then_some(if dir > 0.0 { b } else { a })
    }
}

fn ring(r: f32) -> impl Fn(&[Vec3]) -> Option<Vec3> {
    move |l: &[Vec3]| {
        let c = crate::viewport::edge_ends::circle(l, 1e-3)?;
        (c.closed && (c.radius - r).abs() < 1e-2).then_some(l[0])
    }
}

/// The upper rim of the plate's fillet.
fn arc(l: &[Vec3]) -> Option<Vec3> {
    let c = crate::viewport::edge_ends::circle(l, 1e-3)?;
    (!c.closed && l[0].z > 11.9).then_some(l[0])
}

fn same(a: Vec3, b: Vec3) -> bool {
    a.distance(b) < 1e-3
}

fn plate() -> Value {
    json!([
        {"id": "sk", "type": "sketch", "plane": "XY", "entities": [
            {"id": "r1", "type": "rectangle", "x": 32, "y": -9, "width": 30, "height": 18}]},
        {"id": "ex", "type": "extrude", "sketch": "sk", "distance": 12, "operation": "new"}
    ])
}

#[gpui::test]
fn five_and_enter_makes_an_edge_of_a_box_five_long(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, turned_box()) else { return };
    let turn = |v: Vec3| glam::Quat::from_euler(glam::EulerRot::ZYX, 0.0, 15f32.to_radians(), 20f32.to_radians()) * v;
    let long = |l: &[Vec3]| {
        let (a, z) = (l[0], *l.last()?);
        ((a.distance(z) - 30.0).abs() < 1e-2).then_some(if (a - z).dot(turn(Vec3::X)) > 0.0 { a } else { z })
    };
    assert!((b.click_edge(long) - 30.0).abs() < 1e-3);
    let hint = b.act(|v, _| v.prompt()).unwrap_or_default();
    assert!(hint.contains("type a number to set its size"), "{hint}");
    gpui::note_pointer(gpui::PointerKind::Touch);
    let touch_prompt = b.act(|v, _| (v.len_status(), v.blend_status()));
    gpui::note_pointer(gpui::PointerKind::Mouse);
    assert_eq!(touch_prompt, (None, Some("Tap or drag the handle".into())));
    b.keys("5");
    let r = b.act(|v, _| v.len_readout()).expect("a box");
    assert_eq!((r.text.as_str(), r.held), ("5|", true));
    assert_eq!(b.act(|v, _| v.len_label()), "Length");
    assert!(b.act(|v, _| v.blend_target().is_none()), "the fillet arrow makes way");
    b.keys("backspace");
    assert_eq!(b.act(|v, _| v.len_readout().map(|r| (r.text, r.held))), Some(("|".into(), false)));
    b.keys("5 escape");
    assert!(b.act(|v, _| !v.len_open() && v.blend_target().is_some()));
    assert_eq!(b.feature("bx")["length"], json!(30), "Esc changes nothing");
    let f = b.sets("5", 5.0);
    assert_eq!((f[0]["length"].as_f64(), &f[2]["type"]), (Some(30.0), &json!("press-pull")), "it is turned: {f}");

    let plain = json!([
        {"id": "bx", "type": "box", "length": 30, "width": 24, "height": 14},
        {"id": "mv", "type": "move", "dx": 7, "dy": -4, "dz": 9, "rx": 0, "ry": 0, "rz": 0}
    ]);
    let doc = json!({"parameters": {}, "features": plain}).as_object().unwrap().clone();
    b.act(|v, cx| v.open_doc(doc, cx).unwrap());
    b.built();
    b.click_edge(straight(Vec3::X));
    let f = b.sets("5", 5.0);
    assert_eq!((f[0]["length"].as_f64(), f[1]["dx"].as_f64()), (Some(5.0), Some(-5.5)), "{f}");
    assert_eq!(f.as_array().unwrap().len(), 2, "no step is added: {f}");
}

#[gpui::test]
fn the_end_near_the_click_moves_and_tab_takes_the_other(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, plate()) else { return };
    for (way, tab, still) in [(Vec3::X, false, 17.0), (Vec3::NEG_X, false, 47.0), (Vec3::X, true, 47.0)] {
        b.click_edge(straight(way));
        b.keys("5");
        if tab {
            b.keys("tab");
        }
        assert_eq!(b.act(|v, _| v.len_arrows().len()), 1, "{way}");
        b.keys("enter");
        b.built();
        assert_eq!((b.said(), b.problem()), (None, None));
        let ends = b.far_end();
        assert!(ends.iter().any(|p| (p.x - still).abs() < 1e-3), "{way} tab {tab}: {ends:?}");
        assert!((b.size() - 5.0).abs() < 1e-3);
        let sketch = b.feature("sk");
        assert_eq!(sketch["entities"][0]["width"].as_f64(), Some(5.0), "the number the sketch shows, {sketch}");
        assert_eq!(b.doc()["features"].as_array().unwrap().len(), 2);
        b.act(|v, cx| v.undo(cx));
        b.built();
    }
    b.click_edge(straight(Vec3::Z));
    let f = b.sets("2 0", 20.0);
    assert_eq!(f[1]["distance"], json!(20.0));
}

#[gpui::test]
fn a_slanted_end_and_an_edge_without_a_dimension_use_a_press_pull(app: &mut TestAppContext) {
    let line = |id: &str, a: [f64; 2], b: [f64; 2]| json!({"id": id, "type": "line", "x1": a[0], "y1": a[1], "x2": b[0], "y2": b[1]});
    let features = json!([
        {"id": "sk", "type": "sketch", "plane": "XY", "entities": [
            line("a", [10.0, -8.0], [40.0, -8.0]), line("b", [40.0, -8.0], [32.0, 7.0]),
            line("c", [32.0, 7.0], [10.0, 7.0]), line("d", [10.0, 7.0], [10.0, -8.0])]},
        {"id": "ex", "type": "extrude", "sketch": "sk", "distance": 9, "operation": "new"}
    ]);
    let Some(mut b) = bench(app, features) else { return };
    let front = |l: &[Vec3]| straight(Vec3::X)(l).filter(|p| same(*p, Vec3::new(40.0, -8.0, 9.0)));
    assert!((b.click_edge(front) - 30.0).abs() < 1e-3);
    let f = b.sets("2 5", 25.0);
    assert_eq!(f[2]["type"], "press-pull", "{f}");
    let ends = b.far_end();
    assert!(ends.iter().any(|p| same(*p, Vec3::new(10.0, -8.0, 9.0))), "{ends:?}");
}

#[gpui::test]
fn an_edge_that_ends_in_a_fillet_is_as_long_as_drawn(app: &mut TestAppContext) {
    let mut features = plate();
    let corner = json!([{"kind": "edge", "by": "nearest", "point": [47, -18, 6], "body": "body1"}]);
    features.as_array_mut().unwrap().push(json!({"id": "fl", "type": "fillet", "radius": 4, "edges": corner}));
    let Some(mut b) = bench(app, features) else { return };
    assert_eq!(b.errors(), Vec::<String>::new());
    let top = |l: &[Vec3]| straight(Vec3::X)(l).filter(|p| (p.x - 43.0).abs() < 1e-2);
    assert!((b.click_edge(top) - 26.0).abs() < 1e-3);
    let f = b.sets("2 0", 20.0);
    assert_eq!((&f[2]["radius"], f[0]["entities"][0]["width"].as_f64()), (&json!(4), Some(24.0)), "{f}");
}

#[gpui::test]
fn an_edge_of_an_imported_body_takes_a_length(app: &mut TestAppContext) {
    let Some(mut b) = imported(app, "asm_flat.step") else { return };
    let was = b.click_edge(straight(Vec3::Z));
    let f = b.sets("7 . 5", 7.5);
    assert!((was - 7.5).abs() > 0.1);
    assert_eq!(f.as_array().unwrap().last().unwrap()["type"], "press-pull", "{f}");
}

#[gpui::test]
fn a_hole_takes_a_diameter_from_its_rim(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, bored()) else { return };
    assert!((b.click_edge(ring(6.0)) - 12.0).abs() < 1e-2);
    b.keys("9");
    assert_eq!(b.act(|v, _| v.len_label()), "Diameter");
    b.keys("escape");
    b.sets("9", 9.0);

    let mut features = plate();
    let more = json!([
        {"id": "s2", "type": "sketch", "plane": "XY", "entities": [
            {"id": "c1", "type": "circle", "x": 30, "y": -10, "radius": 4}]},
        {"id": "ct", "type": "extrude", "sketch": "s2", "distance": 40, "operation": "cut"}
    ]);
    features.as_array_mut().unwrap().extend(more.as_array().unwrap().iter().cloned());
    let doc = json!({"parameters": {}, "features": features}).as_object().unwrap().clone();
    b.act(|v, cx| v.open_doc(doc, cx).unwrap());
    b.built();
    b.look(Vec3::new(0.3, -0.35, 0.8));
    assert_eq!(b.errors(), Vec::<String>::new());
    b.click_edge(ring(4.0));
    let f = b.sets("1 1", 11.0);
    assert_eq!(f[2]["entities"][0]["radius"].as_f64(), Some(5.5), "{f}");
    assert_eq!(f.as_array().unwrap().len(), 4);
}

fn with_params(b: &mut Bench, params: Value, defs: Value, features: Value) {
    let doc = json!({"parameters": params, "paramDefs": defs, "features": features}).as_object().unwrap().clone();
    b.act(|v, cx| v.open_doc(doc, cx).unwrap());
    b.built();
    b.look(Vec3::new(0.55, -0.65, 0.5));
}

#[gpui::test]
fn a_bound_edge_writes_its_parameter_and_an_expression_asks_which(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, json!([])) else { return };
    let mut features = plate();
    features[1]["distance"] = json!("tall");
    with_params(&mut b, json!({"tall": 12}), json!({}), features.clone());
    b.click_edge(straight(Vec3::Z));
    let f = b.sets("1 7", 17.0);
    assert_eq!((b.doc()["parameters"]["tall"].as_f64(), &f[1]["distance"]), (Some(17.0), &json!("tall")));

    features[1]["distance"] = json!(12);
    let mm = |e: &str| json!({"expr": e, "unit": "mm", "value": e.parse::<f64>().unwrap()});
    let defs = json!({"a": mm("10"), "c": mm("2"), "d1": {"expr": "a + c", "unit": "mm", "value": 12,
        "target": {"kind": "feature", "feature": "ex", "field": "distance"}}});
    with_params(&mut b, json!({"a": 10, "c": 2, "d1": 12}), defs, features);
    b.click_edge(straight(Vec3::Z));
    let before = b.doc();
    b.keys("1 5 enter");
    assert_eq!(b.doc(), before, "it asks first");
    assert!(b.act(|v, _| v.len_open()));
    b.act(|v, cx| v.choose_free("d1", "c", cx));
    b.built();
    assert!((b.size() - 15.0).abs() < 1e-3);
    assert_eq!(b.doc()["parameters"]["c"].as_f64(), Some(5.0));
    assert_eq!(b.doc()["parameters"]["a"].as_f64(), Some(10.0));
}

#[gpui::test]
fn a_length_the_model_cannot_take_goes_back(app: &mut TestAppContext) {
    let mut features = plate();
    let corner = json!([{"kind": "edge", "by": "nearest", "point": [47, -18, 6], "body": "body1"}]);
    features.as_array_mut().unwrap().push(json!({"id": "fl", "type": "fillet", "radius": 4, "edges": corner}));
    let Some(mut b) = bench(app, features) else { return };
    let side = |l: &[Vec3]| straight(Vec3::Y)(l).filter(|p| (p.x - 47.0).abs() < 1e-2);
    b.click_edge(side);
    let before = b.doc();
    let undo = b.act(|v, _| v.undo.can_undo());
    b.keys("0 enter");
    assert!(b.problem().unwrap().contains("Length"), "{:?}", b.problem());
    b.keys("escape");
    b.act(|v, cx| v.set_selection(vec![], cx));
    b.click_edge(arc);
    b.keys("3 0 0 enter");
    b.built();
    let said = b.said().expect("a reason");
    assert!(said.starts_with("The size stayed as it was"), "{said}");
    assert_eq!(b.doc(), before);
    assert_eq!(b.act(|v, _| v.undo.can_undo()), undo, "nothing is left to undo");
    b.built();
    assert_eq!(b.errors(), Vec::<String>::new());
}

#[gpui::test]
fn digits_set_the_whole_size_of_a_held_face_and_of_one_just_let_go(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, plate()) else { return };
    let top = b.find(facing(Vec3::Z));
    let before = b.doc();
    let at = b.hold(&top, 3.0);
    b.keys("2 0");
    assert_eq!(b.act(|v, _| (v.len_label(), v.len_unit())), ("Depth".into(), "mm"));
    b.to(top.at);
    b.to(at);
    assert_eq!(b.act(|v, _| v.len_readout().map(|r| r.text)), Some("20|".into()), "the pointer keeps the digits");
    b.keys("enter");
    assert_eq!(b.feature("ex")["distance"].as_f64(), Some(20.0));
    b.drop_at(at);
    b.built();

    b.keys("2 5 enter");
    b.built();
    assert_eq!(b.feature("ex")["distance"].as_f64(), Some(25.0), "{:?}", b.said());
    b.act(|v, cx| v.undo(cx));
    assert_eq!(b.doc(), before, "the drag and its numbers are one step");
    b.built();

    b.hold(&top, 3.0);
    b.to(top.at);
    b.keys("9");
    b.drop_at(top.at);
    b.keys("enter");
    b.built();
    assert_eq!(b.feature("ex")["distance"].as_f64(), Some(9.0), "let go before Enter, {:?}", b.said());
    b.act(|v, cx| v.undo(cx));
    assert_eq!(b.doc(), before);
}

#[gpui::test]
fn what_has_no_length_says_why(app: &mut TestAppContext) {
    let post = json!([
        {"id": "cy", "type": "cylinder", "radius": 6, "height": 15},
        {"id": "mv", "type": "move", "dx": 21, "dy": -4, "dz": 9, "rx": 0, "ry": 0, "rz": 0}
    ]);
    let Some(mut b) = bench(app, plate()) else { return };
    let before = b.doc();
    b.click_edge(straight(Vec3::Z));
    let one = b.act(|v, _| v.selection().picks[0].clone());
    b.click_edge(straight(Vec3::X));
    b.act(move |v, cx| {
        let two = v.selection().picks[0].clone();
        v.set_selection(vec![one, two], cx)
    });
    b.keys("5");
    assert_eq!(b.said().as_deref(), Some("Select a single edge to type its size"));
    b.act(|v, cx| v.set_selection(vec![], cx));
    assert!(!b.act(|v, cx| v.len_key("5", Some("5"), cx)), "with nothing selected the key is free");
    assert_eq!(b.doc(), before);

    let doc = json!({"parameters": {}, "features": post}).as_object().unwrap().clone();
    b.act(|v, cx| v.open_doc(doc, cx).unwrap());
    b.built();
    let seam = b.act(|v, _| (0..v.picking.lines()[0].len()).find(|i| v.picking.lines()[0][*i].len() == 2));
    if let Some(ei) = seam {
        b.act(|v, cx| {
            let pick = v.edge_pick(0, ei).unwrap();
            v.set_selection(vec![pick], cx)
        });
        b.keys("5");
        assert_eq!(b.said().as_deref(), Some("This is only the seam of a round face"));
    }
    b.look(Vec3::new(0.55, -0.65, 0.5));
    let shaft = b.find(round_of(6.0, false));
    assert!(shaft.point.z > 0.0);
    b.click_edge(ring(6.0));
    let f = b.sets("1 0", 10.0);
    assert_eq!(f[0]["radius"].as_f64(), Some(5.0), "{f}");
}

#[gpui::test]
fn an_arc_takes_a_radius(app: &mut TestAppContext) {
    let mut features = plate();
    let corner = json!([{"kind": "edge", "by": "nearest", "point": [47, -18, 6], "body": "body1"}]);
    features.as_array_mut().unwrap().push(json!({"id": "fl", "type": "fillet", "radius": 4, "edges": corner}));
    let Some(mut b) = bench(app, features) else { return };
    assert!((b.click_edge(arc) - 4.0).abs() < 1e-2);
    b.keys("6");
    assert_eq!(b.act(|v, _| v.len_label()), "Radius");
    b.keys("escape");
    let f = b.sets("6", 6.0);
    assert_eq!((f[2]["radius"].as_f64(), f.as_array().unwrap().len()), (Some(6.0), 3), "{f}");
}

#[gpui::test]
fn an_edge_built_a_hair_off_the_number_goes_back(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, plate()) else { return };
    let before = b.doc();
    for (off, stays) in [(0.0006, true), (0.002, false)] {
        b.click_edge(straight(Vec3::X));
        b.keys("2 1 enter");
        b.act(|v, _| v.edge_len.expect_more(off));
        b.built();
        b.built();
        assert_eq!(b.doc() != before, stays, "{off}");
        match stays {
            true => assert_eq!(b.said(), None),
            false => {
                assert!(b.said().unwrap().ends_with("the edge came out at 21 mm, not 21.002 mm"), "{:?}", b.said())
            }
        }
        if stays {
            b.act(|v, cx| v.undo(cx));
            b.built();
        }
    }
}

/// Selects the first edge `take` agrees with, as a click before the build is back would.
fn select(b: &mut Bench, take: impl Fn(&[Vec3]) -> Option<Vec3>) {
    b.act(|v, cx| {
        let edge = v.picking.lines()[0].iter().position(|l| take(l).is_some()).unwrap();
        let pick = v.edge_pick(0, edge).unwrap();
        v.set_selection(vec![pick], cx);
    });
}

#[gpui::test]
fn a_build_that_lands_between_two_digits_leaves_them_on_their_edge(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, plate()) else { return };
    for (z, up) in [(0.0, "2 0 enter"), (12.0, "2 0 enter"), (12.0, "9 0 enter")] {
        let before = b.doc();
        b.click_edge(straight(Vec3::Z));
        b.keys(up);
        select(&mut b, |l| straight(Vec3::X)(l).filter(|p| (p.z - z).abs() < 1e-2 && p.y < -10.0));
        b.keys("4");
        b.built();
        b.look(Vec3::new(0.55, -0.65, 0.5));
        assert_eq!(b.act(|v, _| v.len_readout().map(|r| r.text)), Some("4|".into()), "{z}, {up}");
        b.keys("5 enter");
        b.built();
        assert!((b.size() - 45.0).abs() < 1e-3, "{z}, {up}: {}", b.size());
        assert!(b.far_end().iter().all(|p| (p.z > 1.0) == (z > 1.0) && p.y < -10.0), "{z}, {up}: {:?}", b.far_end());
        let tall = if up.starts_with('2') { 20.0 } else { 90.0 };
        assert_eq!(b.feature("ex")["distance"].as_f64(), Some(tall), "{z}");
        assert_eq!(b.feature("sk")["entities"][0]["width"].as_f64(), Some(45.0), "{z}, {up}");
        b.act(|v, cx| v.undo(cx));
        b.act(|v, cx| v.undo(cx));
        assert_eq!(b.doc(), before);
        b.act(|v, cx| v.set_selection(vec![], cx));
        b.built();
    }
}

/// The plate with a notch cut into its front right corner.
fn notched() -> Value {
    let mut features = plate();
    let more = json!([
        {"id": "s2", "type": "sketch", "plane": "XY", "entities": [
            {"id": "n", "type": "rectangle", "x": 47, "y": -9, "width": 10, "height": 6}]},
        {"id": "ct", "type": "extrude", "sketch": "s2", "distance": 12, "operation": "cut"}
    ]);
    features.as_array_mut().unwrap().extend(more.as_array().unwrap().iter().cloned());
    features
}

/// Sizes the front edge to 60 and selects edge `ei` before the build is back. Gives its ends.
fn size_and_go_on(b: &mut Bench, ei: usize) -> [Vec3; 2] {
    b.act(|v, cx| v.set_selection(vec![], cx));
    b.look(Vec3::new(0.55, -0.65, 0.5));
    b.click_edge(|l| straight(Vec3::X)(l).filter(|p| p.y < -17.9 && l[0].distance(l[1]) > 29.0));
    b.keys("6 0 enter");
    b.act(|v, cx| {
        let pick = v.edge_pick(0, ei).unwrap();
        v.set_selection(vec![pick], cx);
    });
    b.far_end()
}

#[gpui::test]
fn digits_stay_on_their_edge_or_go_when_the_build_numbers_the_edges_anew(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, notched()) else { return };
    let lines = b.act(|v, _| v.picking.lines()[0].clone());
    assert_eq!(lines.len(), 24);
    let (mut kept, mut renumbered) = (0, 0);
    for ei in 0..lines.len() {
        let was = size_and_go_on(&mut b, ei);
        b.keys("4");
        b.built();
        let after = b.doc();
        if b.act(|v, _| v.len_open()) {
            let now = b.far_end();
            let on = |p: Vec3| was.iter().any(|w| same(*w, p) || same(*w + Vec3::X * 30.0, p));
            assert!(now.iter().all(|p| on(*p)), "{ei}: {was:?} is now {now:?}");
            let way = |e: [Vec3; 2]| (e[1] - e[0]).normalize().dot(Vec3::ONE.normalize()).abs();
            assert!((way(was) - way(now)).abs() < 1e-3, "{ei}: {was:?} is now {now:?}");
            b.look(Vec3::new(0.55, -0.65, 0.5));
            assert_eq!(b.act(|v, _| v.len_readout().map(|r| r.text)), Some("4|".into()), "{ei}");
            b.act(|v, _| v.len_close());
            kept += 1;
            renumbered += usize::from(!matches!(b.act(|v, _| v.selection().picks[0].clone()),
                Pick::Edge { edge, .. } if edge as usize == ei));
        } else {
            assert!(b.said().is_some(), "{ei}");
            b.act(|v, cx| {
                assert!(v.selection().picks.is_empty());
                assert!(!v.len_key("5", Some("5"), cx) && !v.len_key("enter", None, cx));
            });
            b.built();
        }
        assert_eq!(b.doc(), after, "{ei}: nothing is applied without Enter");
        b.act(|v, cx| v.undo(cx));
        b.built();
    }
    assert!(kept >= 18 && renumbered > 0, "{kept} kept, {renumbered} renumbered");
}

#[gpui::test]
fn a_number_goes_to_the_long_edge_and_not_to_the_notch(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, notched()) else { return };
    let back = |l: &Vec<Vec3>| l.iter().all(|p| p.y > -0.1 && p.z > 11.9) && l[0].distance(l[1]) > 29.0;
    let ei = b.act(|v, _| v.picking.lines()[0].iter().position(back)).unwrap();
    size_and_go_on(&mut b, ei);
    b.keys("4");
    b.built();
    b.keys("5 enter");
    b.built();
    assert_eq!((b.said(), b.errors()), (None, vec![]));
    assert!((b.size() - 45.0).abs() < 1e-3, "{}", b.size());
    assert!(b.far_end().iter().all(|p| p.y > -0.1 && p.z > 11.9), "{:?}", b.far_end());
    assert_eq!(b.feature("s2"), notched()[2], "the notch stays");
}

#[gpui::test]
fn digits_typed_on_the_same_edge_before_the_build_are_its_next_size(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, plate()) else { return };
    b.click_edge(straight(Vec3::Z));
    b.keys("2 0 enter 3");
    b.built();
    b.keys("5 enter");
    b.built();
    assert_eq!((b.feature("ex")["distance"].as_f64(), b.size()), (Some(35.0), 35.0));
}

#[gpui::test]
fn a_selection_cleared_before_the_build_stays_cleared(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, plate()) else { return };
    b.click_edge(straight(Vec3::Z));
    b.keys("1 5 enter");
    b.act(|v, cx| v.set_selection(vec![], cx));
    b.built();
    assert_eq!(b.feature("ex")["distance"].as_f64(), Some(15.0));
    assert_eq!(b.act(|v, _| v.selection().picks.len()), 0);
}

#[gpui::test]
fn the_box_closes_when_something_else_changes_the_selection(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, plate()) else { return };
    let before = b.doc();
    for other in [false, true] {
        b.click_edge(straight(Vec3::Z));
        b.keys("5");
        assert!(b.act(|v, _| v.len_open()));
        match other {
            true => select(&mut b, straight(Vec3::X)),
            false => b.act(|v, cx| v.set_selection(vec![], cx)),
        }
        assert!(b.act(|v, _| !v.len_open() && v.len_readout().is_none()));
        b.act(|v, cx| v.len_enter(cx));
        b.built();
        assert_eq!(b.doc(), before, "{other}");
    }
    b.keys("7");
    assert_eq!(b.act(|v, _| v.len_readout().map(|r| r.text)), Some("7|".into()), "a new box, not the digits before");
}

#[gpui::test]
fn a_sketch_dimension_driven_by_a_parameter_takes_a_size(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, json!([])) else { return };
    let mm = |v: f64| json!({"expr": v.to_string(), "unit": "mm", "value": v});
    let rule = json!({"kind": "constraint", "sketch": "sk", "constraint": "c1"});
    for (expr, w, name, want) in
        [("30", 7.0, "d1", 40.0), ("w", 30.0, "w", 40.0), ("w / 2 + 3", 54.0, "w", 74.0), ("w + k", 28.0, "k", 12.0)]
    {
        let defs = json!({"w": mm(w), "k": mm(2.0),
            "d1": {"expr": expr, "unit": "mm", "value": 30.0, "target": rule}});
        let mut f = plate();
        f[0]["constraints"] = json!([{"type": "distance", "id": "c1", "line": "r1~0", "value": 30}]);
        with_params(&mut b, json!({"w": w, "k": 2.0, "d1": 30.0}), defs, f);
        b.click_edge(straight(Vec3::X));
        b.keys("4 0 enter");
        if expr == "w + k" {
            assert!(b.act(|v, _| v.len_open()), "it asks first");
            b.act(|v, cx| v.choose_free("d1", "k", cx));
        }
        b.built();
        assert_eq!((b.said(), b.problem()), (None, None), "{expr}");
        assert!((b.size() - 40.0).abs() < 1e-3, "{expr}: {}", b.size());
        let doc = b.doc();
        assert!((doc["parameters"][name].as_f64().unwrap() - want).abs() < 1e-9, "{expr}: {}", doc["parameters"]);
        assert_eq!(doc["parameters"]["d1"].as_f64(), Some(40.0), "{expr}");
        if expr != "30" {
            assert_eq!(doc["paramDefs"]["d1"]["expr"], expr, "the expression stays");
        }
        assert!(b.far_end().iter().any(|p| (p.x - 17.0).abs() < 1e-3), "{expr}: {:?}", b.far_end());
        b.act(|v, cx| v.set_selection(vec![], cx));
    }
}

#[gpui::test]
fn a_turned_body_takes_a_length_at_the_end_clicked(app: &mut TestAppContext) {
    let Some(mut b) = bench(app, json!([])) else { return };
    let load = |b: &mut Bench, [w, h]: [f64; 2], moves: Value| {
        let mut f = json!([
            {"id": "sk", "type": "sketch", "plane": "XY", "entities": [
                {"id": "r1", "type": "rectangle", "x": 3, "y": -2, "width": w, "height": h}]},
            {"id": "ex", "type": "extrude", "sketch": "sk", "distance": 12, "operation": "new"}]);
        f.as_array_mut().unwrap().extend(moves.as_array().unwrap().iter().cloned());
        with_params(b, json!({"turn": 90}), json!({}), f);
        assert_eq!(b.errors(), Vec::<String>::new());
    };
    let turn = |id: &str, rz: Value| json!({"id": id, "type": "move", "dx": 4, "dy": 1, "dz": 0, "rz": rz});
    let far = json!({"id": "bx", "type": "box", "length": 5, "width": 5, "height": 5});
    for (size, moves, field) in [
        ([20.0, 20.0], json!([turn("m", json!(90))]), "height"),
        ([20.0, 20.0], json!([turn("m", json!("turn"))]), "height"),
        ([20.0, 20.0], json!([turn("m", json!(45)), turn("n", json!(45))]), "height"),
        ([30.0, 20.0], json!([turn("m", json!(180))]), "width"),
        ([20.0, 20.0], json!([far, {"id": "m", "type": "move", "dx": 90, "rz": 90}]), "width"),
    ] {
        for way in [Vec3::X, Vec3::NEG_X] {
            load(&mut b, size, moves.clone());
            b.click_edge(straight(way));
            let was = b.far_end();
            let still = if way.x > 0.0 { was[0].x.min(was[1].x) } else { was[0].x.max(was[1].x) };
            b.keys("4 0 enter");
            b.built();
            assert_eq!((b.said(), b.problem()), (None, None), "{moves} {way}");
            assert!((b.size() - 40.0).abs() < 1e-3, "{moves} {way}");
            assert_eq!(b.feature("sk")["entities"][0][field].as_f64(), Some(40.0), "{moves} {way}");
            let now = b.far_end();
            assert!(now.iter().any(|p| (p.x - still).abs() < 1e-3), "{moves} {way}: {was:?} {now:?}");
            b.act(|v, cx| v.set_selection(vec![], cx));
        }
    }

    let hole = json!([
        {"id": "s2", "type": "sketch", "plane": "XY", "entities": [
            {"id": "c1", "type": "circle", "x": 6, "y": -4, "radius": 4}]},
        {"id": "ct", "type": "extrude", "sketch": "s2", "distance": 40, "operation": "cut"},
        turn("m", json!(90))]);
    load(&mut b, [40.0, 30.0], hole);
    b.look(Vec3::new(0.3, -0.35, 0.8));
    b.click_edge(ring(4.0));
    let f = b.sets("1 1", 11.0);
    assert_eq!(f[2]["entities"][0]["radius"].as_f64(), Some(5.5), "{f}");
}
