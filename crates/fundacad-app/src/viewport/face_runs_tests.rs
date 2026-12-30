use std::sync::Arc;

use glam::Vec3;
use gpui::{point, px, size, AppContext as _, Bounds, Pixels, Point, TestAppContext};
use serde_json::json;

use super::*;
use crate::inspect::measure::Probe;
use crate::selection::{Filter, Mods, PickKind};
use crate::viewport::push_faces::{tap_face, Tap};
use crate::viewport::Camera;

/// The upper half of a rod along X, its wall two patches (0 at +Y, 1 at -Y), beside a flat floor in two patches, 2
/// and 3. The engine names both pairs as runs of one surface.
fn rod() -> Body {
    let mut b = Body { id: "body1".into(), face_owners: vec![Some("imp".into()); 4], ..Default::default() };
    let mut quad = |face: u32, corners: [Vec3; 4]| {
        let at = b.positions.len() as u32 / 3;
        b.positions.extend(corners.iter().flat_map(|c| c.to_array()));
        b.indices.extend([at, at + 1, at + 2, at, at + 2, at + 3]);
        b.face_ids.extend([face, face]);
    };
    let rim = |i: u32| {
        let a = std::f32::consts::PI * i as f32 / 16.0;
        Vec3::new(0.0, 5.0 * a.cos(), 5.0 * a.sin())
    };
    let along = Vec3::X * 12.0;
    for i in 0..16 {
        quad(i / 8, [rim(i), rim(i) + along, rim(i + 1) + along, rim(i + 1)]);
    }
    for (face, x) in [(2, 0.0), (3, 6.0)] {
        quad(face, [[x, 8.0], [x + 6.0, 8.0], [x + 6.0, 14.0], [x, 14.0]].map(|[x, y]| Vec3::new(x, y, 0.0)));
    }
    b.fields.insert("faceCount".into(), json!(4));
    b.fields.insert("faceBands".into(), json!([[0, 1], [2, 3]]));
    b
}

/// The middle of a facet of `face`, its outward normal beside it.
fn facet(face: u32) -> (Vec3, Vec3) {
    let b = SceneBody::new(Arc::new(rod()));
    let t = b
        .indices
        .chunks_exact(3)
        .filter(|t| b.vertices[t[0] as usize].face == face)
        .nth(8)
        .or_else(|| b.indices.chunks_exact(3).find(|t| b.vertices[t[0] as usize].face == face));
    let [p, q, r] = [0, 1, 2].map(|k| b.vertices[t.unwrap()[k] as usize].position());
    ((p + q + r) / 3.0, (q - p).cross(r - p).normalize())
}

fn on(face: u32) -> Pick {
    let (at, n) = facet(face);
    Pick::Face { body: "body1".into(), face, point: at.to_array(), normal: n.to_array() }
}

fn above(v: &mut Viewport) {
    v.show(&[Arc::new(rod())]);
    v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
    v.win.camera = Camera { target: Vec3::new(6.0, 4.0, 0.0), yaw: 0.0, pitch: 1.55, distance: 60.0 };
    v.picking.filter = Filter::Faces;
}

fn spot(v: &Viewport, face: u32) -> Point<Pixels> {
    let s = v.screen()(facet(face).0).unwrap();
    point(px(s.x), px(s.y))
}

fn faces(picks: &[Pick]) -> Vec<u32> {
    picks.iter().filter_map(|p| if let Pick::Face { face, .. } = p { Some(*face) } else { None }).collect()
}

#[test]
fn only_round_runs_that_no_divide_face_made_are_one_face() {
    let mut b = rod();
    let none = HashSet::new();
    let run = |b: &Body, face, d: &HashSet<String>| run_in(b, face, d).to_vec();
    assert_eq!((run(&b, 0, &none), run(&b, 1, &none)), (vec![0, 1], vec![0, 1]));
    assert_eq!((run(&b, 2, &none), run(&b, 3, &none)), (vec![2], vec![3]), "flat patches stay apart");
    let doc = json!({"features": [{"id": "imp", "type": "import"}, {"id": "cutline", "type": "imprint"}]});
    let made = divides(doc.as_object().unwrap());
    assert_eq!(run(&b, 0, &made), [0, 1], "the body's owner is no Divide Face");
    b.face_owners[1] = Some("cutline".into());
    assert_eq!((run(&b, 0, &made), run(&b, 1, &made)), (vec![0], vec![1]));
}

#[test]
fn both_patches_of_a_rod_light_and_are_picked_as_one() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            above(v);
            for (at, lit) in [(0, 0), (1, 0), (2, 2), (3, 3)] {
                v.hover_at(spot(v, at), cx);
                assert_eq!(v.hover_key().map(|k| k.1), Some(lit), "over patch {at}");
            }
            let drawn = v.scene.led(0, &v.scene.bodies[0]);
            assert!(drawn
                .iter()
                .zip(&v.scene.bodies[0].vertices)
                .all(|(d, own)| d.face == [0, 0, 2, 3][own.face as usize]));

            let (ctrl, shift) = (Mods { ctrl: true, ..Default::default() }, Mods { shift: true, ..Default::default() });
            v.click(spot(v, 1), Mods::default(), cx);
            assert_eq!(faces(&v.selection().picks), [1]);
            let tint = crate::viewport::select::Picking::tinted(v.selection().picks.iter(), &v.scene);
            assert_eq!(tint, [(0, Some(vec![0, 1]))]);
            v.click(spot(v, 0), shift, cx);
            assert_eq!(faces(&v.selection().picks), [1], "it is held already");
            v.click(spot(v, 2), ctrl, cx);
            assert_eq!(faces(&v.whole_faces(&v.selection().picks)), [1, 2, 0]);
            v.click(spot(v, 0), ctrl, cx);
            assert_eq!(faces(&v.selection().picks), [2], "a click on the other patch takes the face off");
        })
    });
}

#[test]
fn measure_reads_every_patch_of_the_face_that_lights() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            above(v);
            v.inspect_click(Some(on(1)), None, cx);
            let [Probe::Face { area, .. }] = &v.inspect.probes[..] else { panic!("{:?}", v.inspect.probes) };
            assert!((area - std::f32::consts::PI * 5.0 * 12.0).abs() < 1.0, "{area}");
        })
    });
}

#[test]
fn a_ctrl_click_gives_thicken_every_patch_and_takes_them_back_together() {
    let (before, none) = ([Arc::new(rod())], HashSet::new());
    let floor = on(2).selector().unwrap();
    let step = |ty: &str| json!({"type": ty, "thickness": 1, "distance": 1, "body": "body1", "faces": [floor.clone()]});
    let set = |tap| if let Some(Tap::Set(f)) = tap { f } else { panic!("{tap:?}") };
    let two = set(tap_face(&step("thicken"), &before, Some(&on(0)), &none));
    let held = two["faces"].as_array().unwrap();
    assert_eq!((held.len(), &held[1]), (3, &on(0).selector().unwrap()));
    assert!(held[2]["point"][1].as_f64().unwrap() < 0.0, "the other patch is at -Y, {held:?}");
    assert_eq!(set(tap_face(&two, &before, Some(&on(1)), &none)), step("thicken"));
    let one = set(tap_face(&step("offsetFace"), &before, Some(&on(0)), &none));
    assert_eq!(one["faces"].as_array().unwrap().len(), 2, "the engine follows the wall itself");
    assert_eq!(set(tap_face(&one, &before, Some(&on(1)), &none)), step("offsetFace"));
}

#[gpui::test]
fn the_pick_of_a_running_thicken_holds_every_patch_and_lets_go_of_all(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = crate::shell::test_app::open(app, None) else { return };
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), json!([{"id": "f1", "type": "box", "length": 30.0, "width": 24.0, "height": 20.0}]));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    crate::shell::test_app::wait("the box", cx, |cx| v.read(cx).shows_model() && !v.read(cx).building());
    cx.update(|_, cx| crate::shell::start_tool(&v, crate::tools::tool("thicken").unwrap(), cx));
    cx.run_until_parked();
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let held = |v: &Viewport| {
                let f = tools::feature(v.doc().unwrap(), &v.running().unwrap().feature).unwrap();
                f["faces"].as_array().map_or(0, Vec::len)
            };
            let arm = tools::Target { field: "faces", kind: PickKind::Face, many: true };
            v.set_arm(Some(arm), cx);
            v.show(&[Arc::new(rod())]);
            v.pick_target(on(0), false, cx);
            assert_eq!(held(v), 2);
            v.set_arm(Some(arm), cx);
            v.show(&[Arc::new(rod())]);
            v.pick_target(on(1), false, cx);
            assert_eq!(held(v), 0);
        })
    });
}
