use std::path::Path;

use glam::{DVec3, Mat4, Vec2, Vec3};
use serde_json::{json, Map, Value};

use super::tests::toolbox_logic;
use crate::plugins::logic::{Event, Logic, NoDocument, Outbox, Setup, UiEvent};
use crate::plugins::view_hook::{value, ViewCamera};

#[path = "../../../../../plugins/FundaCAD.PrintToolbox/logic-rs/src/posts.rs"]
mod posts;

fn logic() -> Logic {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.PrintToolbox/manifest.json");
    let m = crate::plugins::manifest::Manifest::parse(&std::fs::read_to_string(dir).unwrap()).unwrap();
    let setup = Setup {
        id: m.id.clone(),
        grants: m.grants.iter().cloned().collect(),
        assets: None,
        settings: None,
        broker: Box::new(NoDocument),
        generators: Default::default(),
        hosts: vec![],
        ledger: Default::default(),
    };
    let mut l = Logic::load(toolbox_logic(), setup).unwrap();
    l.activate("en").unwrap();
    l.take_outbox();
    l
}

/// A flat floor seen by a camera, every press aimed at a place on it.
struct Scene {
    cam: ViewCamera,
    floor: posts::Floor,
    on: DVec3,
    n: DVec3,
}

fn scene(on: [f64; 3], n: DVec3) -> Scene {
    let on = DVec3::from(on);
    let (target, size) = (on.as_vec3(), Vec2::new(800., 600.));
    let eye = target + n.as_vec3() * 150. + Vec3::new(30., -60., 10.);
    let clip = Mat4::perspective_rh(0.8, size.x / size.y, 0.1, 5000.) * Mat4::look_at_rh(eye, target, Vec3::Z);
    let cam = ViewCamera { clip: clip.to_cols_array(), size: size.into(), eye, target };
    Scene { cam, floor: posts::Floor::new(on.into(), n.into()).unwrap(), on, n }
}

impl Scene {
    fn pixel(&self, p: [f64; 2]) -> [f32; 2] {
        let c = Mat4::from_cols_array(&self.cam.clip) * DVec3::from(self.floor.at(p)).as_vec3().extend(1.);
        let [w, h] = self.cam.size;
        [(c.x / c.w + 1.) * 0.5 * w, (1. - c.y / c.w) * 0.5 * h]
    }

    fn start(&self) -> Map<String, Value> {
        let face = json!({"kind": "face", "by": "nearest", "point": self.on.to_array(), "body": "b1"});
        json!({"type": "screwBoss", "faces": [face], "place": "points", "points": [], "size": "M4"})
            .as_object()
            .unwrap()
            .clone()
    }

    /// The pointer over a place of the floor's plane, on `body`.
    fn send(&self, l: &mut Logic, phase: &str, p: [f64; 2], body: Option<&str>, f: &Map<String, Value>) -> Outbox {
        let world = DVec3::from(self.floor.at(p)).as_vec3();
        let hit = body.map(|b| (world, self.n.as_vec3(), b.to_owned()));
        let ray = (self.cam.eye, (world - self.cam.eye).normalize());
        let value = value(phase, self.pixel(p), ray, hit, false, false, &self.cam, "f1", f);
        let e = UiEvent { surface: "view".into(), node: String::new(), action: phase.into(), value };
        l.on_view(&Event::Ui(e)).unwrap();
        l.take_outbox()
    }

    fn click(&self, l: &mut Logic, p: [f64; 2], f: &Map<String, Value>) -> Map<String, Value> {
        assert!(self.send(l, "down", p, Some("b1"), f).claim, "a press on the floor is the tool's");
        self.send(l, "up", p, Some("b1"), f).tool_edit.unwrap_or_else(|| f.clone())
    }
}

fn places(f: &Map<String, Value>) -> Vec<(String, f64, f64)> {
    let read = |p: &Value| (p["key"].as_str().unwrap().to_owned(), p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap());
    f["points"].as_array().unwrap().iter().map(read).collect()
}

fn at(key: &str, x: f64, y: f64) -> (String, f64, f64) {
    (key.into(), x, y)
}

#[test]
fn a_click_adds_a_post_a_drag_moves_it_and_a_click_on_it_takes_it_away() {
    let tilted = DVec3::new(0.3, -0.4, 0.8).normalize();
    for s in [scene([0., 0., 2.], DVec3::Z), scene([12., 5., 30.], tilted), scene([4., 0., 0.], DVec3::X)] {
        let mut l = logic();
        let f = s.start();
        s.send(&mut l, "start", [0., 0.], None, &f);
        let o = s.floor.at([0., 0.]);
        let to = |x: f64, y: f64| {
            // Near the picked point, wherever the floor's own zero lies.
            let d = s.on - DVec3::from(o);
            let axis = |p: [f64; 2]| (DVec3::from(s.floor.at(p)) - DVec3::from(o)).dot(d);
            [(axis([1., 0.]) + x).round(), (axis([0., 1.]) + y).round()]
        };
        let (a, b, c) = (to(10., 6.), to(-12., 4.), to(-3., -15.));
        let f = s.click(&mut l, a, &f);
        assert_eq!(f["size"], json!("M4"), "the other values stay");
        let f = s.click(&mut l, b, &f);
        assert_eq!(places(&f), [at("p1", a[0], a[1]), at("p2", b[0], b[1])]);

        assert!(s.send(&mut l, "down", b, Some("b1"), &f).claim);
        let moved = s.send(&mut l, "drag", c, None, &f).tool_edit.unwrap();
        assert!(s.send(&mut l, "up", c, None, &moved).tool_edit.is_none(), "letting go adds nothing");
        assert_eq!(places(&moved), [at("p1", a[0], a[1]), at("p2", c[0], c[1])]);

        let f = s.click(&mut l, a, &moved);
        assert_eq!(places(&f), [at("p2", c[0], c[1])]);
        let f = s.click(&mut l, a, &f);
        assert_eq!(places(&f)[1], at("p3", a[0], a[1]), "a key is not used again beside a later one");
    }
}

#[test]
fn a_press_beside_the_floor_or_with_posts_in_the_corners_is_left_to_the_pick() {
    let s = scene([0., 0., 2.], DVec3::Z);
    let mut l = logic();
    let f = s.start();
    s.send(&mut l, "hover", [0., 0.], Some("b1"), &f);
    assert!(!s.send(&mut l, "down", [5., 5.], Some("b2"), &f).claim, "the lid is picked as before");
    assert!(!s.send(&mut l, "down", [5., 5.], None, &f).claim);
    let mut corners = f.clone();
    corners.insert("place".into(), json!("corners"));
    assert!(!s.send(&mut l, "down", [5., 5.], Some("b1"), &corners).claim);
    let mut none = f;
    none.remove("faces");
    assert!(!s.send(&mut l, "down", [5., 5.], Some("b1"), &none).claim, "the first press picks the floor");
}

#[test]
fn the_posts_are_drawn_where_they_stand_and_a_named_place_keeps_its_name() {
    let s = scene([0., 0., 2.], DVec3::Z);
    let mut p = posts::Posts::default();
    let mut f = s.start();
    f.insert("points".into(), json!([{"key": "p1", "x": "w", "y": 3}, {"key": "p2", "x": "gone", "y": 0}]));
    let mut go = |phase: &str, at: [f64; 2]| {
        let world = DVec3::from(s.floor.at(at)).as_vec3();
        let ray = (s.cam.eye, (world - s.cam.eye).normalize());
        let hit = Some((world, Vec3::Z, "b1".to_owned()));
        let v = value(phase, s.pixel(at), ray, hit, false, false, &s.cam, "f1", &f);
        let mut v: Value = serde_json::from_str(&v).unwrap();
        v["params"] = json!({"w": 7});
        p.on_view(&v.to_string())
    };
    let drawn: Value = serde_json::from_str(&go("hover", [0., 0.]).overlay.unwrap()).unwrap();
    assert_eq!(drawn["points"].as_array().unwrap().len(), 1, "a place whose parameter is missing is not drawn");
    assert_eq!(drawn["points"][0]["at"], json!([7., 3., 2.]));
    crate::plugins::view_hook::parse(&drawn.to_string()).expect("the host takes the dots");
    assert!(go("down", [7., 3.]).claim);
    let moved = go("drag", [20., 11.]).edit.unwrap();
    assert_eq!(moved["points"][0], json!({"key": "p1", "x": "w", "y": 11.0}));
}

#[test]
fn a_place_counts_from_the_floors_point_nearest_the_origin() {
    let n = DVec3::new(-0.5, 0.2, 0.7).normalize();
    let on = DVec3::new(3., 9., -4.);
    let o = n * on.dot(n);
    let x = (DVec3::X - n * n.x).normalize();
    let want = o + x * 3. + n.cross(x) * 4.;
    let got = DVec3::from(posts::Floor::new(on.into(), n.into()).unwrap().at([3., 4.]));
    assert!(got.distance(want) < 1e-9, "{got} {want}");
}

#[test]
fn a_floor_almost_square_to_x_keeps_the_axes_its_geometry_counts_along() {
    for tilt in [2e-5, 2e-6, 2e-7, 0.] {
        let n = DVec3::new(1., tilt, 0.).normalize();
        let axis = if tilt < 1e-6 { DVec3::Y } else { DVec3::X };
        let x = (axis - n * axis.dot(n)).normalize();
        let got = DVec3::from(posts::Floor::new([0.; 3], n.into()).unwrap().at([10., 5.]));
        assert!(got.distance(x * 10. + n.cross(x) * 5.) < 1e-6, "{got}");
    }
}
