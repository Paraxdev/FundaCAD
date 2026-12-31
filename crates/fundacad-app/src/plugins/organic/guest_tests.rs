use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use glam::{DVec3, Mat4, Vec2, Vec3};
use serde_json::{json, Map, Value};

use super::{form, session};
use crate::plugins::logic::{Event, Logic, NoDocument, Outbox, Setup, UiEvent};
use crate::plugins::view_hook::{value, Tone, ViewCamera};

fn package() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/FundaCAD.Organic")
}

/// Builds plugins/FundaCAD.Organic/logic-rs for wasm32-wasip2 once per test run.
fn organic_logic() -> &'static [u8] {
    static WASM: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    WASM.get_or_init(|| {
        let dir = package().join("logic-rs");
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| dir.join("target"))
            .join("organic-logic");
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let status = std::process::Command::new(cargo)
            .args(["build", "--locked", "--release", "--target", "wasm32-wasip2", "--manifest-path"])
            .arg(dir.join("Cargo.toml"))
            .env("CARGO_TARGET_DIR", &target)
            .status()
            .expect("cargo runs");
        assert!(status.success(), "the organic logic builds (needs rustup target add wasm32-wasip2)");
        std::fs::read(target.join("wasm32-wasip2").join("release").join("organic_logic.wasm")).unwrap()
    })
}

fn load(grants: &[&str]) -> Result<Logic, String> {
    let setup = Setup {
        id: "FundaCAD.Organic".into(),
        grants: grants.iter().map(|g| g.to_string()).collect(),
        assets: None,
        settings: None,
        broker: Box::new(NoDocument),
        generators: BTreeSet::new(),
        hosts: Vec::new(),
        ledger: Default::default(),
    };
    let mut l = Logic::load(organic_logic(), setup)?;
    l.activate("en")?;
    Ok(l)
}

struct Scene {
    cam: ViewCamera,
    view: Mat4,
}

fn scene() -> Scene {
    let (eye, target, size) = (Vec3::new(40., -160., 110.), Vec3::new(5., 0., 0.), Vec2::new(800., 600.));
    let view = Mat4::look_at_rh(eye, target, Vec3::Z);
    let clip = Mat4::perspective_rh(0.8, size.x / size.y, 0.1, 5000.) * view;
    Scene { cam: ViewCamera { clip: clip.to_cols_array(), size: size.into(), eye, target }, view }
}

impl Scene {
    fn clip(&self) -> Mat4 {
        Mat4::from_cols_array(&self.cam.clip)
    }

    fn ray(&self, at: [f32; 2]) -> (Vec3, Vec3) {
        let [w, h] = self.cam.size;
        let ndc = Vec2::new(at[0] / w * 2. - 1., 1. - at[1] / h * 2.);
        let inv = self.clip().inverse();
        let (a, b) = (inv.project_point3(ndc.extend(0.)), inv.project_point3(ndc.extend(1.)));
        (a, (b - a).normalize())
    }

    fn screen(&self, p: DVec3) -> [f32; 2] {
        let c = self.clip() * p.as_vec3().extend(1.);
        let [w, h] = self.cam.size;
        [(c.x / c.w + 1.) * 0.5 * w, (1. - c.y / c.w) * 0.5 * h]
    }

    fn look(&self) -> DVec3 {
        (self.cam.target - self.cam.eye).normalize_or_zero().as_dvec3()
    }

    /// The app's world length of a pixel, from the view matrix rather than the clip the plugin reads.
    fn per_px(&self, p: DVec3) -> f64 {
        let right = self.view.row(0).truncate();
        let (a, b) = (self.screen(p), self.screen((p.as_vec3() + right).as_dvec3()));
        f64::from(1. / Vec2::from(a).distance(Vec2::from(b)))
    }
}

fn d3(v: Vec3) -> DVec3 {
    v.as_dvec3()
}

fn send(
    l: &mut Logic,
    s: &Scene,
    phase: &str,
    at: [f32; 2],
    hit: Option<Vec3>,
    mods: (bool, bool),
    f: &Map<String, Value>,
) -> Outbox {
    let hit = hit.map(|p| (p, Vec3::Z, "b0".to_owned()));
    let value = value(phase, at, s.ray(at), hit, mods.0, mods.1, &s.cam, "f1", f);
    let e = UiEvent { surface: "view".into(), node: String::new(), action: phase.into(), value };
    l.on_view(&Event::Ui(e)).unwrap();
    l.take_outbox()
}

/// A press and its release at one point, the feature as the plugin leaves it.
fn click(
    l: &mut Logic,
    s: &Scene,
    at: [f32; 2],
    hit: Option<Vec3>,
    shift: bool,
    f: &Map<String, Value>,
) -> Map<String, Value> {
    assert!(send(l, s, "down", at, hit, (shift, false), f).claim, "the plugin takes every press while its tool runs");
    send(l, s, "up", at, hit, (shift, false), f).tool_edit.unwrap_or_else(|| f.clone())
}

fn start() -> Map<String, Value> {
    let f = json!({"type": "organic", "nodes": [], "chains": [], "blend": 0, "operation": "new"});
    f.as_object().unwrap().clone()
}

fn added(before: &Map<String, Value>, after: &Map<String, Value>) -> String {
    let had: Vec<_> = form::nodes(before).iter().filter_map(form::id_of).collect();
    form::nodes(after).iter().filter_map(form::id_of).find(|id| !had.contains(id)).unwrap().to_owned()
}

/// The app's node tool on an empty press and release: place on the surface hit, else on the plane facing the view.
fn native_place(
    s: &Scene,
    f: &Map<String, Value>,
    at: [f32; 2],
    hit: Option<Vec3>,
    like: Option<&str>,
) -> Map<String, Value> {
    let (o, d) = s.ray(at);
    let picked = like.and_then(|l| form::node(f, l)).map(form::centre);
    let target = d3(s.cam.target);
    let p = hit.map(d3).unwrap_or_else(|| {
        let (n, t) = session::place_plane(s.look(), picked, target);
        session::plane_hit(d3(o), d3(d), n, t).or_else(|| session::plane_hit(d3(o), d3(d), s.look(), target)).unwrap()
    });
    let size = form::round_size(s.per_px(p) * 30.);
    let mut want = f.clone();
    form::add_node(&mut want, p, like, size, like);
    want
}

fn native_drag(s: &Scene, f: &mut Map<String, Value>, id: &str, from: [f32; 2], to: [f32; 2]) {
    let c = form::centre(form::node(f, id).unwrap());
    let (o, d) = s.ray(from);
    let grabbed = session::plane_hit(d3(o), d3(d), s.look(), c).unwrap_or(c);
    let (o, d) = s.ray(to);
    let at = session::plane_hit(d3(o), d3(d), s.look(), c).unwrap() + (c - grabbed);
    let n = form::node(f, id).unwrap().clone();
    form::move_node(f, id, at, &|k| n.get(k).is_some_and(Value::is_string));
}

fn drag(
    l: &mut Logic,
    s: &Scene,
    from: [f32; 2],
    to: [f32; 2],
    alt: bool,
    f: &Map<String, Value>,
) -> Map<String, Value> {
    send(l, s, "down", from, None, (false, alt), f);
    let mid = [(from[0] + to[0]) / 2., (from[1] + to[1]) / 2.];
    let f = send(l, s, "drag", mid, None, (false, false), f).tool_edit.unwrap();
    let f = send(l, s, "drag", to, None, (false, false), &f).tool_edit.unwrap();
    assert!(send(l, s, "up", to, None, (false, false), &f).tool_edit.is_none(), "a drag's release places nothing");
    f
}

#[test]
fn the_plugin_places_links_and_moves_nodes_as_the_native_tool() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let f0 = start();
    let f1 = click(&mut l, &s, [400., 300.], None, false, &f0);
    assert_eq!(f1, native_place(&s, &f0, [400., 300.], None, None));
    let n1 = added(&f0, &f1);

    let surface = Vec3::new(20., 4., 3.);
    let f2 = click(&mut l, &s, [520., 260.], Some(surface), false, &f1);
    assert_eq!(f2, native_place(&s, &f1, [520., 260.], Some(surface), Some(&n1)), "sized like and linked from n1");
    let n2 = added(&f1, &f2);

    let at1 = s.screen(form::centre(form::node(&f2, &n1).unwrap()));
    assert_eq!(click(&mut l, &s, at1, None, false, &f2), f2, "a click on a dot picks it");
    let f3 = click(&mut l, &s, [300., 420.], None, false, &f2);
    assert_eq!(f3, native_place(&s, &f2, [300., 420.], None, Some(&n1)), "placed from the picked n1");
    let n3 = added(&f2, &f3);

    let at = |f: &Map<String, Value>, id: &str| s.screen(form::centre(form::node(f, id).unwrap()));
    click(&mut l, &s, at(&f3, &n2), None, false, &f3);
    let f4 = click(&mut l, &s, at(&f3, &n3), None, true, &f3);
    let mut want = f3.clone();
    form::link_nodes(&mut want, &n2, &n3);
    assert_eq!(f4, want, "Shift links the picked node to the one clicked");
    let tree = l.render("nodes").unwrap();
    assert!(tree.contains("\"chains\""), "{tree}");
    crate::plugins::ui_tree::parse(&tree).expect("the host takes the list with no chain picked");

    let from = at(&f4, &n1);
    let to = [from[0] + 40., from[1] - 25.];
    let f5 = drag(&mut l, &s, from, to, false, &f4);
    let mut want = f4.clone();
    native_drag(&s, &mut want, &n1, from, to);
    assert_eq!(f5, want, "a drag moves the node in the plane facing the view");

    let from = at(&f5, &n2);
    let to = [from[0] - 30., from[1] + 35.];
    let f6 = drag(&mut l, &s, from, to, true, &f5);
    let mut want = f5.clone();
    let c = form::centre(form::node(&want, &n2).unwrap());
    let n4 = form::add_node(&mut want, c, Some(&n2), 5., Some(&n2));
    native_drag(&s, &mut want, &n4, from, to);
    assert_eq!(f6, want, "Alt pulls a linked copy out of the node");
}

#[test]
fn the_plugin_draws_the_nodes_and_chains_and_lights_the_picked_one() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let f0 = start();
    let f1 = click(&mut l, &s, [400., 300.], None, false, &f0);
    let f2 = click(&mut l, &s, [500., 300.], None, false, &f1);
    let dots = |o: &crate::plugins::view_hook::Overlay| o.points.iter().filter(|p| p.radius == 6.).count();
    let o = send(&mut l, &s, "down", [10., 10.], None, (false, false), &f2).overlay.unwrap();
    assert_eq!(dots(&o), 2);
    let axes = o.lines.iter().filter(|l| matches!(l.tone, Tone::X | Tone::Y | Tone::Z)).count();
    assert_eq!(o.lines.len() - axes, 12 + 1 + 3, "the box's edges, one chain and the picked node's three outlines");
    assert_eq!(axes, 3 + 3, "the picked node's rings and arrows");
    assert_eq!(o.points.iter().filter(|p| p.square).count(), 3, "and its cubes");
    assert_eq!(o.labels.len(), 1, "its size by it");
    let o = send(&mut l, &s, "up", [10., 10.], None, (false, false), &f2);
    assert_eq!(dots(&o.overlay.unwrap()), 3, "the release placed a third node");
}

#[test]
fn the_plugin_needs_document_read_for_the_view_and_write_to_edit() {
    assert!(load(&[]).is_err(), "view.register is refused without document.read");
    let (s, mut l) = (scene(), load(&["document.read"]).unwrap());
    let f0 = start();
    assert!(send(&mut l, &s, "down", [400., 300.], None, (false, false), &f0).claim);
    assert!(send(&mut l, &s, "up", [400., 300.], None, (false, false), &f0).tool_edit.is_none(), "tool.edit refused");
}

fn ray3(s: &Scene, at: [f32; 2]) -> (DVec3, DVec3) {
    let (o, d) = s.ray(at);
    (d3(o), d3(d))
}

/// A node placed and picked, its centre on screen and its world length per pixel.
fn picked_node(l: &mut Logic, s: &Scene) -> (Map<String, Value>, String, DVec3) {
    let f0 = start();
    let f1 = click(l, s, [400., 300.], None, false, &f0);
    let id = added(&f0, &f1);
    let c = form::centre(form::node(&f1, &id).unwrap());
    (f1, id, c)
}

fn handle_drag(
    l: &mut Logic,
    s: &Scene,
    from: [f32; 2],
    mid: [f32; 2],
    to: [f32; 2],
    f: &Map<String, Value>,
) -> Outbox {
    send(l, s, "down", from, None, (false, false), f);
    let f = send(l, s, "drag", mid, None, (false, false), f).tool_edit.expect("a handle's drag edits");
    let f = send(l, s, "drag", to, None, (false, false), &f).tool_edit.expect("a handle's drag edits");
    let mut up = send(l, s, "up", to, None, (false, false), &f);
    assert!(up.tool_edit.is_none());
    up.tool_edit = Some(f);
    up
}

#[test]
fn the_picked_nodes_arrow_slides_it_on_the_native_step_and_the_popup_types_the_slide() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let (f, id, c) = picked_node(&mut l, &s);
    let ax = form::axes(form::node(&f, &id).unwrap())[0];
    let from = s.screen(c + ax * s.per_px(c) * 56. * 0.7);
    let (mid, to) = ([from[0] + 15., from[1] + 2.], [from[0] + 47., from[1] - 3.]);
    let up = handle_drag(&mut l, &s, from, mid, to, &f);
    let (o0, d0) = ray3(&s, from);
    let (o1, d1) = ray3(&s, to);
    let t0 = session::axis_param(o0, d0, c, ax).unwrap();
    let step = crate::viewport::move_step(s.per_px(c) as f32, false);
    let slide = form::snap(session::axis_param(o1, d1, c, ax).unwrap() - t0, step);
    let mut want = f.clone();
    form::move_node(&mut want, &id, c + ax * slide, &|_| false);
    let got = up.tool_edit.unwrap();
    assert_eq!(got, want, "the arrow slides along the node's own X on the app's move step");
    let p = up.popup.flatten().expect("the release shows the values");
    assert_eq!(p.focus, Some(0), "Move is focused");
    assert_eq!(p.fields[0].value, form::field_text(slide));
    assert_eq!((p.fields[1].value.as_str(), p.fields[2].value.as_str()), ("0", "1"));

    let typed = json!({"phase": "typed", "field": 0, "number": 10.0, "feature": {"id": "f1", "values": got},
        "camera": {"clip": s.cam.clip, "size": s.cam.size, "eye": s.cam.eye.to_array(), "target": s.cam.target.to_array()}});
    let e = UiEvent { surface: "view".into(), node: String::new(), action: "typed".into(), value: typed.to_string() };
    l.on_view(&Event::Ui(e)).unwrap();
    let out = l.take_outbox();
    let typed = out.tool_edit.expect("a typed slide moves the node");
    let moved = form::centre(form::node(&typed, &id).unwrap());
    assert!(moved.distance(c + ax * 10.) < 1e-5, "the slide counts from where the drag began: {typed:?}");
    assert_eq!(out.popup.flatten().unwrap().fields[0].value, "0", "the values count from the typed slide");

    let e = UiEvent { surface: "view".into(), node: String::new(), action: "typed".into(),
        value: json!({"phase": "typed", "field": 1, "number": 30.0, "feature": {"id": "f1", "values": typed},
            "camera": {"clip": s.cam.clip, "size": s.cam.size, "eye": s.cam.eye.to_array(), "target": s.cam.target.to_array()}}).to_string() };
    l.on_view(&Event::Ui(e)).unwrap();
    let out = l.take_outbox();
    assert!(out.tool_edit.is_none(), "a turn typed after an arrow means nothing");
    assert_eq!(out.popup.flatten().unwrap().problem.as_deref(), Some("problem.needRing"));
}

#[test]
fn the_picked_nodes_cube_stretches_and_its_ring_turns_it_as_the_native_tool() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let (f, id, c) = picked_node(&mut l, &s);
    let n = form::node(&f, &id).unwrap().clone();
    let ax = form::axes(&n);
    let from = s.screen(c + ax[0] * s.per_px(c) * 70.);
    let (mid, to) = ([from[0] + 10., from[1]], [from[0] + 30., from[1] + 1.]);
    let up = handle_drag(&mut l, &s, from, mid, to, &f);
    let (o0, d0) = ray3(&s, from);
    let (o1, d1) = ray3(&s, to);
    let k = form::scale_factor(
        session::axis_param(o0, d0, c, ax[0]).unwrap(),
        session::axis_param(o1, d1, c, ax[0]).unwrap(),
    )
    .unwrap();
    let step = crate::viewport::move_step(s.per_px(c) as f32, false);
    let k = crate::viewport::snap_scale_factor(k, 2. * form::radii(&n)[0], step);
    let mut want = f.clone();
    form::scale_node(&mut want, &id, &n, 0, k);
    form::restore_bound(&mut want, &id, &n);
    assert_eq!(up.tool_edit.unwrap(), want, "the cube stretches the X radius on the app's step");
    assert_eq!(up.popup.flatten().unwrap().focus, Some(2), "Scale is focused");

    let (mut l, k40) = (load(&["document.read", "document.write"]).unwrap(), s.per_px(c) * 40.);
    let (f, id, c) = picked_node(&mut l, &s);
    let on = |t: f64| s.screen(c + (ax[0] * t.cos() + ax[1] * t.sin()) * k40);
    let (from, mid, to) = (on(0.8), on(1.2), on(1.9));
    let up = handle_drag(&mut l, &s, from, mid, to, &f);
    let angle = |at: [f32; 2]| {
        let (o, d) = ray3(&s, at);
        form::ring_angle(o, d, c, ax, 2).unwrap()
    };
    let (a0, a1, a2) = (angle(from), angle(mid), angle(to));
    let total = form::angle_step(a0, a1) + form::angle_step(a1, a2);
    let deg = form::snap(total.to_degrees(), form::turn_step(false));
    let mut want = f.clone();
    assert!(form::turn_node(&mut want, &id, &n, 2, deg.to_radians(), &Default::default()));
    assert_eq!(up.tool_edit.unwrap(), want, "the Z ring turns the node in the app's 15 degree steps");
    assert_eq!(up.popup.flatten().unwrap().fields[1].value, form::field_text(deg));
}

#[test]
fn the_tool_opens_its_node_list_and_the_list_removes_the_picked_node() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let f0 = start();
    let start_value = value("start", [0., 0.], (Vec3::ZERO, Vec3::ZERO), None, false, false, &s.cam, "f1", &f0);
    l.on_view(&Event::Ui(UiEvent {
        surface: "view".into(),
        node: String::new(),
        action: "start".into(),
        value: start_value,
    }))
    .unwrap();
    assert_eq!(l.take_outbox().panel, Some(("nodes".to_owned(), true)));
    let tree = l.render("nodes").unwrap();
    assert!(tree.contains("panel.placeFirst"), "{tree}");
    crate::plugins::ui_tree::parse(&tree).unwrap();
    let (f1, id, _) = picked_node(&mut l, &s);
    crate::plugins::ui_tree::parse(&l.render("nodes").unwrap()).unwrap();
    assert!(l.render("nodes").unwrap().contains(&format!("\"selected\":\"{id}\"")));
    assert!(l.render("nodes").unwrap().contains("\"remove\":true"));
    let press = UiEvent {
        surface: "nodes".into(),
        node: "nodes".into(),
        action: "remove".into(),
        value: json!(id).to_string(),
    };
    l.on_event(&Event::Ui(press)).unwrap();
    let out = l.take_outbox();
    let mut want = f1.clone();
    form::remove_node(&mut want, &id);
    assert_eq!(out.tool_edit, Some(want));
    let end = UiEvent {
        surface: "view".into(),
        node: String::new(),
        action: "end".into(),
        value: json!({"phase": "end", "feature": {"id": "f1"}}).to_string(),
    };
    l.on_view(&Event::Ui(end)).unwrap();
    assert_eq!(l.take_outbox().panel, Some(("nodes".to_owned(), false)));
}

fn view_event(l: &mut Logic, s: &Scene, phase: &str, f: &Map<String, Value>, extra: Value) -> Outbox {
    let mut v: Value =
        serde_json::from_str(&value(phase, [0., 0.], (Vec3::ZERO, Vec3::ZERO), None, false, false, &s.cam, "f1", f))
            .unwrap();
    for (k, x) in extra.as_object().unwrap() {
        v[k] = x.clone();
    }
    let e = UiEvent { surface: "view".into(), node: String::new(), action: phase.into(), value: v.to_string() };
    l.on_view(&Event::Ui(e)).unwrap();
    l.take_outbox()
}

#[test]
fn delete_removes_the_picked_chain_else_the_picked_node_and_nothing_without_a_pick() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let (f1, _, _) = picked_node(&mut l, &s);
    let f2 = click(&mut l, &s, [520., 300.], None, false, &f1);
    assert_eq!(form::chains(&f2).len(), 1, "a new node links to the picked one");
    let second = added(&f1, &f2);

    let select = UiEvent {
        surface: "nodes".into(),
        node: "chains".into(),
        action: "select".into(),
        value: json!("c0").to_string(),
    };
    l.on_event(&Event::Ui(select)).unwrap();
    l.take_outbox();
    let out = view_event(&mut l, &s, "key", &f2, json!({"key": "delete"}));
    let mut want = f2.clone();
    form::remove_chain(&mut want, 0);
    assert!(out.claim);
    assert_eq!(out.tool_edit, Some(want.clone()));

    let out = view_event(&mut l, &s, "key", &want, json!({"key": "delete"}));
    assert!(out.claim);
    let mut gone = want.clone();
    form::remove_node(&mut gone, &second);
    assert_eq!(out.tool_edit, Some(gone.clone()));

    let out = view_event(&mut l, &s, "key", &gone, json!({"key": "delete"}));
    assert!(!out.claim && out.tool_edit.is_none(), "nothing is picked any more");
}

#[test]
fn the_node_list_says_the_geometrys_error_in_the_packages_words() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let (f1, _, _) = picked_node(&mut l, &s);
    let tree = l.render("nodes").unwrap();
    assert!(!tree.contains("\"id\":\"error\""), "{tree}");
    let strings = crate::plugins::ui_tree::Strings::read(&package(), "en");
    let line = |l: &mut Logic| {
        let tree = crate::plugins::ui_tree::parse(&l.render("nodes").unwrap()).unwrap();
        let mut found = None;
        let mut walk = vec![&tree];
        while let Some(n) = walk.pop() {
            if n.id == "error" {
                let crate::plugins::ui_tree::Kind::Help { text, tone } = &n.kind else { panic!() };
                assert_eq!(*tone, crate::plugins::ui_tree::Tone::Error);
                found = Some(strings.fill(text, &n.label_args));
            }
            walk.extend(n.children());
        }
        found
    };
    let out =
        view_event(&mut l, &s, "issue", &f1, json!({"issue": "Node body: node 1 radius X must be greater than 0"}));
    assert!(out.invalidated.contains("nodes"));
    assert_eq!(line(&mut l).as_deref(), Some("A radius must be greater than 0"));
    view_event(&mut l, &s, "issue", &f1, json!({"issue": "Node body: the chain of nodes 1, 2: no limb"}));
    let said = line(&mut l).unwrap();
    assert_eq!(said, "Error: Node body: the chain of nodes 1, 2: no limb");
    let out = view_event(&mut l, &s, "issue", &f1, json!({"issue": null}));
    assert!(out.invalidated.contains("nodes"));
    assert_eq!(line(&mut l), None);
}

fn press(l: &mut Logic, node: &str, action: &str, value: Value) -> Outbox {
    let e = UiEvent { surface: "nodes".into(), node: node.into(), action: action.into(), value: value.to_string() };
    l.on_event(&Event::Ui(e)).unwrap();
    l.take_outbox()
}

/// Every text a person reads in a panel, filled with its data.
fn said(l: &mut Logic, strings: &crate::plugins::ui_tree::Strings) -> Vec<String> {
    use crate::plugins::ui_tree::{parse, Kind};
    let tree = parse(&l.render("nodes").unwrap()).unwrap();
    let mut out = Vec::new();
    let mut walk = vec![&tree];
    while let Some(n) = walk.pop() {
        out.extend(n.label.as_deref().map(|k| strings.fill(k, &n.label_args)));
        match &n.kind {
            Kind::Label { text, .. } | Kind::Help { text, .. } => out.push(strings.fill(text, &n.label_args)),
            Kind::List { items, .. } => {
                for i in items {
                    out.push(strings.fill(&i.label, &i.label_args));
                    out.extend(i.detail.as_deref().map(|d| strings.fill(d, &i.label_args)));
                }
            }
            _ => {}
        }
        walk.extend(n.children());
    }
    out
}

fn shuffled() -> Map<String, Value> {
    let f = json!({"type": "organic", "blend": 0, "operation": "new", "nodes": [
        {"id": "n7", "x": -20, "y": 6, "z": 11, "sx": 4, "sy": 5, "sz": 6},
        {"id": "n2", "x": 9, "y": -4, "z": 13, "sx": 5},
        {"id": "n11", "x": 33, "y": 14, "z": 2, "sx": 3}],
        "chains": [["n11", "n7"], ["n7", "n2"]]});
    f.as_object().unwrap().clone()
}

#[test]
fn a_node_is_called_by_its_place_everywhere_and_never_by_its_id_in_any_locale() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let f = shuffled();
    view_event(&mut l, &s, "start", &f, json!({}));
    let mut names = BTreeSet::new();
    for locale in ["en", "de", "es", "fr", "ja", "zh-CN"] {
        let strings = crate::plugins::ui_tree::Strings::read(&package(), locale);
        let o = press(&mut l, "nodes", "select", json!("n11")).overlay.expect("the pick is drawn at once");
        let tag = strings.fill(&o.labels[0].text, &o.labels[0].args);
        let mut all = said(&mut l, &strings);
        let name = strings.fill("panel.node", &[("place".into(), "3".into())]);
        assert!(all.contains(&name) && tag.starts_with(&name), "{locale}: {tag} {all:?}");
        all.push(tag);
        for t in &all {
            assert!(!["n7", "n2", "n11", "{", "panel."].iter().any(|raw| t.contains(raw)), "{locale}: {t}");
        }
        names.insert(name);
        if locale == "en" {
            for want in ["Node 1", "Node 2", "Node 3", "Chain 1", "Nodes 3 \u{2192} 1", "Chain 2", "Nodes 1 \u{2192} 2"]
            {
                assert!(all.iter().any(|t| t == want), "{want}: {all:?}");
            }
            assert_eq!(all.last().unwrap(), "Node 3 \u{b7} \u{2300} 6 mm");
        }
    }
    assert_eq!(names.len(), 6, "each locale has its own word");
}

#[test]
fn removing_a_node_leaves_no_gap_in_the_names_and_no_other_id_changed() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let f = shuffled();
    view_event(&mut l, &s, "start", &f, json!({}));
    let out = press(&mut l, "nodes", "remove", json!("n7"));
    let left = out.tool_edit.unwrap();
    assert_eq!(form::nodes(&left).iter().filter_map(form::id_of).collect::<Vec<_>>(), ["n2", "n11"]);
    let strings = crate::plugins::ui_tree::Strings::read(&package(), "en");
    let all = said(&mut l, &strings);
    assert!(all.contains(&"Node 1".into()) && all.contains(&"Node 2".into()) && !all.contains(&"Node 3".into()));
}

#[test]
fn a_picked_row_lights_its_node_or_its_chain_in_the_view() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let f = shuffled();
    view_event(&mut l, &s, "start", &f, json!({}));
    let lit = |o: &crate::plugins::view_hook::Overlay| {
        let dots = o.points.iter().filter(|p| p.radius == 6. && p.tone == Tone::Accent).map(|p| p.at[0]).collect();
        (dots, o.lines.iter().filter(|l| l.width == 3.).map(|l| l.points.len()).collect())
    };
    let o = press(&mut l, "nodes", "select", json!("n2")).overlay.unwrap();
    assert_eq!(lit(&o), (vec![9.], vec![]));
    let o = press(&mut l, "chains", "select", json!("c0")).overlay.unwrap();
    assert_eq!(lit(&o), (vec![-20., 9., 33.], vec![2]), "the picked chain's two nodes beside the picked node");
    let o = press(&mut l, "nodes", "select", json!("n11")).overlay.unwrap();
    assert_eq!(lit(&o), (vec![33.], vec![]), "picking a node lets go of the chain");
}

#[test]
fn a_node_removed_or_clicked_lets_go_of_the_picked_chain_so_delete_takes_no_other_one() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let f = shuffled();
    let chains = |f: &Map<String, Value>| f["chains"].clone();
    view_event(&mut l, &s, "start", &f, json!({}));
    press(&mut l, "chains", "select", json!("c0"));
    let left = press(&mut l, "nodes", "remove", json!("n11")).tool_edit.unwrap();
    assert_eq!(chains(&left), json!([["n7", "n2"]]));
    let out = view_event(&mut l, &s, "key", &left, json!({"key": "delete"}));
    assert!(out.tool_edit.is_none(), "the chain that moved up was never picked");

    let at = s.screen(form::centre(form::node(&f, "n2").unwrap()));
    view_event(&mut l, &s, "start", &f, json!({}));
    press(&mut l, "nodes", "select", json!("n2"));
    press(&mut l, "chains", "select", json!("c0"));
    send(&mut l, &s, "down", at, None, (false, false), &f);
    let out = send(&mut l, &s, "up", at, None, (false, false), &f);
    assert!(out.tool_edit.is_none() && out.invalidated.contains("nodes"));
    let cut = view_event(&mut l, &s, "key", &f, json!({"key": "delete"})).tool_edit.unwrap();
    assert_eq!(form::nodes(&cut).iter().filter_map(form::id_of).collect::<Vec<_>>(), ["n7", "n11"]);
    assert_eq!(chains(&cut), json!([["n11", "n7"]]));
}

#[test]
fn a_failed_build_is_said_until_the_edit_that_mends_it() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let f = shuffled();
    let strings = crate::plugins::ui_tree::Strings::read(&package(), "en");
    view_event(&mut l, &s, "start", &f, json!({}));
    view_event(&mut l, &s, "issue", &f, json!({"issue": "Node body: join produced an invalid solid"}));
    let text = "Error: Node body: join produced an invalid solid".to_owned();
    assert!(said(&mut l, &strings).contains(&text));
    let from = s.screen(form::centre(form::node(&f, "n2").unwrap()));
    let moved = drag(&mut l, &s, from, [from[0] + 22., from[1] - 9.], false, &f);
    assert_ne!(form::node(&moved, "n2"), form::node(&f, "n2"), "the body still edits while it does not build");
    view_event(&mut l, &s, "issue", &moved, json!({"issue": null}));
    assert!(!said(&mut l, &strings).contains(&text));
}

#[test]
fn a_view_event_on_thirty_nodes_stays_far_inside_its_budget() {
    let (s, mut l) = (scene(), load(&["document.read", "document.write"]).unwrap());
    let mut f = start();
    let mut from = None;
    for i in 0..30 {
        let a = f64::from(i) * 0.5;
        let at = DVec3::new(-30. + 2.5 * f64::from(i), 12. * a.sin(), 9. * a.cos());
        from = Some(form::add_node(&mut f, at, None, 4., from.as_deref()));
    }
    view_event(&mut l, &s, "start", &f, json!({}));
    let at = s.screen(form::centre(form::node(&f, &from.unwrap()).unwrap()));
    send(&mut l, &s, "down", at, None, (false, false), &f);
    let mut took: Vec<_> = (1..60)
        .map(|i| {
            let from = crate::plugins::logic::Clock::start();
            let out = send(&mut l, &s, "drag", [at[0] + i as f32, at[1]], None, (false, false), &f);
            assert!(out.tool_edit.is_some() || i < 5);
            from.ran()
        })
        .collect();
    took.sort();
    println!("30 nodes: median {:?}, longest {:?}", took[29], took[58]);
    assert!(took[29] < crate::plugins::logic::VIEW_BUDGET, "{took:?}");
    assert!(l.dead().is_none());
}
