use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use glam::{DVec3, Mat4, Vec2, Vec3};
use serde_json::{json, Map, Value};

use super::{form, session};
use crate::plugins::logic::{Event, Logic, NoDocument, Outbox, Setup, UiEvent};
use crate::plugins::view_hook::{value, ViewCamera};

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
        id: super::ID.into(),
        grants: grants.iter().map(|g| g.to_string()).collect(),
        assets: None,
        settings: None,
        broker: Box::new(NoDocument),
        generators: BTreeSet::new(),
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
    let o = send(&mut l, &s, "down", [10., 10.], None, (false, false), &f2).overlay.unwrap();
    assert_eq!(o.points.len(), 2);
    assert_eq!(o.lines.len(), 12 + 1, "the box's edges and one chain");
    let o = send(&mut l, &s, "up", [10., 10.], None, (false, false), &f2);
    assert_eq!(o.overlay.unwrap().points.len(), 3, "the release placed a third node");
}

#[test]
fn the_plugin_needs_document_read_for_the_view_and_write_to_edit() {
    assert!(load(&[]).is_err(), "view.register is refused without document.read");
    let (s, mut l) = (scene(), load(&["document.read"]).unwrap());
    let f0 = start();
    assert!(send(&mut l, &s, "down", [400., 300.], None, (false, false), &f0).claim);
    assert!(send(&mut l, &s, "up", [400., 300.], None, (false, false), &f0).tool_edit.is_none(), "tool.edit refused");
}
