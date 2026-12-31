use std::sync::Arc;

use glam::{DVec3, Vec3};
use gpui::{point, px, size, AppContext as _, Bounds, Pixels, Point, TestAppContext};
use serde_json::json;

use super::{tangent_plane, Route, Target};
use crate::inspect::section::Section;
use crate::selection::Pick;
use crate::shell::test_app::open;
use crate::sketch::Plane;
use crate::viewport::origin_tiles as tiles;
use crate::viewport::renderer::WHOLE;
use crate::viewport::round_face::Round;
use crate::viewport::scene::tests::block;
use crate::viewport::{Camera, View, Viewport};

fn close(a: DVec3, b: DVec3) -> bool {
    a.distance(b) < 1e-9
}

fn same_plane(got: Plane, want: Plane) {
    assert!(
        close(got.origin, want.origin) && close(got.u, want.u) && close(got.v, want.v) && close(got.n, want.n),
        "{got:?} != {want:?}"
    );
}

fn slanted_cylinder() -> (Round, DVec3, DVec3) {
    let axis = DVec3::new(1.0, 2.0, 0.5).normalize();
    let radial = axis.cross(DVec3::Z).normalize();
    (Round::Cylinder { point: DVec3::new(12.0, -7.0, 3.0), axis, radius: 4.5 }, axis, radial)
}

#[test]
fn a_round_face_gives_its_tangent_plane_on_the_true_surface_along_the_axis() {
    let (round, axis, radial) = slanted_cylinder();
    let foot = DVec3::new(12.0, -7.0, 3.0) + axis * 3.0;
    // A mesh point sits a sagitta inside the true surface.
    let at = foot + radial * 4.3;
    let want = Plane { origin: foot + radial * 4.5, u: axis, v: radial.cross(axis), n: radial };
    same_plane(tangent_plane(round, at, radial).expect("a shaft"), want);
    let bore = Plane { origin: foot + radial * 4.5, u: axis, v: (-radial).cross(axis), n: -radial };
    same_plane(tangent_plane(round, at, -radial * 0.7).expect("a bore faces its axis"), bore);
}

#[test]
fn a_point_on_the_axis_or_a_sphere_gives_no_tangent_plane() {
    let (round, axis, _) = slanted_cylinder();
    assert_eq!(tangent_plane(round, DVec3::new(12.0, -7.0, 3.0) + axis * 2.5, DVec3::Z), None);
    let ball = Round::Sphere { centre: DVec3::new(3.0, -4.0, 6.0), radius: 2.5 };
    assert_eq!(tangent_plane(ball, DVec3::new(5.5, -4.0, 6.0), DVec3::X), None);
}

/// A slab around the origin seen from a slanted view, its top face 5 at z = 8. `bent` tilts the top face's
/// normals apart so it is neither flat nor round.
fn slab(v: &mut Viewport, bent: bool) {
    let mut b = block(Vec3::new(-30.0, -25.0, -12.0), Vec3::new(40.0, 35.0, 8.0), "ex1");
    if bent {
        let normals = b.normals.as_mut().unwrap();
        let tilted = [[0.3, 0.0, 0.95], [-0.3, 0.1, 0.95], [0.0, 0.3, 0.95], [0.1, -0.3, 0.95]];
        for (i, n) in tilted.into_iter().enumerate() {
            let n = Vec3::from(n).normalize();
            normals[(20 + i) * 3..(21 + i) * 3].copy_from_slice(&n.to_array());
        }
    }
    v.show(&[Arc::new(b)]);
    v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
    v.win.camera = Camera { target: Vec3::new(5.0, 5.0, 0.0), yaw: 0.6, pitch: 0.5, distance: 150.0 };
}

fn at(v: &Viewport, p: Vec3) -> Point<Pixels> {
    let s = v.screen()(p).unwrap();
    point(px(s.x), px(s.y))
}

fn xy_tile(v: &Viewport) -> Point<Pixels> {
    let unit = v.tile_unit().unwrap() as f64;
    at(v, (tiles::tile_pose(0).centre * unit).as_vec3())
}

fn keys(cx: &mut gpui::VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn with_view(f: impl FnOnce(&mut Viewport, &mut gpui::Context<Viewport>) + 'static) {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| v.update(cx, f));
}

#[test]
fn hovering_a_flat_face_lights_that_face_and_a_tile_hover_clears_it() {
    with_view(|v, cx| {
        slab(v, false);
        v.sketch_ui.picking = true;
        let far = at(v, Vec3::new(33.0, -18.0, 8.0));
        v.pick_hover(far, cx);
        assert_eq!(v.hover_key(), Some((0, 5, v.hover.as_ref().unwrap().1.is_ok())), "the face, not the body");
        assert_ne!(v.hover_key().map(|k| k.1), Some(WHOLE));
        let Some(Target::Face(plane, _)) = v.sketch_target(far) else { panic!("a flat face is taken") };
        assert!(close(plane.n, DVec3::Z) && (plane.origin.z - 8.0).abs() < 1e-6);
        assert_eq!((v.sketch_ui.refused, v.sketch_ui.plane_hover.is_none()), (false, true));

        let tile = xy_tile(v);
        v.pick_hover(tile, cx);
        assert!(v.hover.is_none(), "a lit tile leaves no face lit");
        assert_eq!(v.sketch_ui.plane_hover, Some((Plane::named("XY").unwrap(), json!("XY"))));
        assert_eq!(v.sketch_target(tile), Some(Target::Tile(Plane::named("XY").unwrap(), json!("XY"))));
    });
}

#[test]
fn a_click_takes_the_face_the_section_leaves_in_sight() {
    with_view(|v, cx| {
        slab(v, false);
        v.sketch_ui.picking = true;
        // Under the cut the pointer over the top looks through it at the inside of the bottom.
        let far = at(v, Vec3::new(33.0, 28.0, 8.0));
        let keep_low = Section { normal: Vec3::Z, at: Vec3::new(0.0, 0.0, -5.0), ..Section::along(2, Vec3::ZERO) };
        for cut in [keep_low, keep_low.flipped()] {
            v.inspect.section = Some(cut);
            v.pick_hover(far, cx);
            let lit = v.hover_key().map(|k| k.1);
            let target = v.sketch_target(far);
            let Some(Target::Face(plane, spec)) = target else { panic!("a flat face is taken, {target:?} {cut:?}") };
            let (o, d) = v.ray_at(far);
            let hit = v.pick_ray(o, d).unwrap();
            assert_eq!(lit, Some(hit.face));
            assert!(cut.keeps(plane.origin.as_vec3()), "{spec}");
        }
    });
}

#[test]
fn a_face_with_no_plane_refuses_the_press_and_lights_nothing() {
    with_view(|v, cx| {
        slab(v, true);
        v.sketch_ui.picking = true;
        let far = at(v, Vec3::new(33.0, -18.0, 8.0));
        assert_eq!(v.sketch_target(far), Some(Target::Refused));
        assert_eq!(Target::Refused.spec(), None);
        v.pick_hover(far, cx);
        assert_eq!((v.sketch_ui.refused, v.hover.is_none(), v.sketch_ui.plane_hover.is_none()), (true, true, true));
        // The tiles are drawn over the model, so the same bent face still gives way to a tile.
        let tile = xy_tile(v);
        assert_eq!(v.sketch_target(tile).and_then(Target::spec), Some(json!("XY")));
        v.pick_hover(tile, cx);
        assert!(!v.sketch_ui.refused, "leaving the refused face drops the note");
    });
}

#[test]
fn ending_the_pick_drops_every_hover_it_left() {
    with_view(|v, cx| {
        slab(v, false);
        v.sketch_ui.picking = true;
        v.pick_hover(at(v, Vec3::new(33.0, -18.0, 8.0)), cx);
        assert!(v.hover.is_some());
        v.sketch_ui.plane_hover = Some((Plane::named("YZ").unwrap(), json!("YZ")));
        v.sketch_ui.refused = true;
        v.sketch_ui.datum_hover = Some("datum2".into());
        v.end_plane_pick();
        let ui = &v.sketch_ui;
        assert_eq!(
            (ui.picking, ui.plane_hover.clone(), ui.refused, ui.datum_hover.clone(), v.hover.is_none()),
            (false, None, false, None, true)
        );
    });
}

#[test]
fn a_slanted_view_with_nothing_selected_opens_the_pick() {
    with_view(|v, _| {
        slab(v, false);
        assert_eq!(v.sketch_route(), Route::Pick);
    });
}

#[test]
fn a_view_square_to_each_side_sketches_on_the_plane_facing_the_eye() {
    let sides = [
        (View::Top, DVec3::Z),
        (View::Bottom, -DVec3::Z),
        (View::Front, -DVec3::Y),
        (View::Back, DVec3::Y),
        (View::Right, DVec3::X),
        (View::Left, -DVec3::X),
    ];
    with_view(move |v, _| {
        slab(v, false);
        for (side, normal) in sides {
            let (yaw, pitch) = side.angles();
            v.win.camera = Camera { target: Vec3::new(7.0, -3.0, 2.0), yaw, pitch, distance: 120.0 };
            let Route::Snapped(spec) = v.sketch_route() else { panic!("{side:?} snaps") };
            let plane = Plane::from_spec(&spec).unwrap();
            assert!(close(plane.n, normal) && close(plane.origin, DVec3::ZERO), "{side:?}: {spec}");
        }
    });
}

#[test]
fn a_selected_flat_face_is_preferred_over_a_snapped_view() {
    with_view(|v, _| {
        slab(v, false);
        let (yaw, pitch) = View::Top.angles();
        v.win.camera.yaw = yaw;
        v.win.camera.pitch = pitch;
        v.picking.selection.picks =
            vec![Pick::Face { body: "body1".into(), face: 5, point: [12.5, -4.0, 8.0], normal: [0.0, 0.0, 1.0] }];
        let want = v.selected_face_plane().expect("a flat face");
        assert_eq!(want["face"]["point"], json!([12.5, -4.0, 8.0]));
        assert_eq!(v.sketch_route(), Route::Selected(want));
    });
}

#[gpui::test]
fn a_tool_started_during_the_plane_pick_ends_it(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    cx.update(|_, cx| v.update(cx, |v, _| (v.win.camera.yaw, v.win.camera.pitch) = (0.6, 0.5)));
    for first in ["s", "l"] {
        keys(cx, first);
        assert!(cx.update(|_, cx| v.read(cx).sketch_ui.picking), "{first}");
        begin_box(&v, cx);
        cx.update(|_, cx| {
            let v = v.read(cx);
            assert_eq!((v.tool.is_some(), v.sketch_ui.picking, v.sketch_ui.armed), (true, false, None), "{first}");
        });
        cx.update(|_, cx| v.update(cx, |v, cx| v.finish(false, cx)));
        cx.update(|_, cx| assert!(v.read(cx).doc().unwrap()["features"].as_array().unwrap().is_empty(), "{first}"));
    }
}

fn begin_box(v: &gpui::Entity<Viewport>, cx: &mut gpui::VisualTestContext) {
    let feature = json!({"id": "box1", "type": "box", "width": 12, "height": 7, "depth": 5});
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let add = move |d: &mut crate::tools::Doc| crate::tools::insert(d, feature.clone());
            v.begin_tool("Box".into(), "Add Box".into(), "box1".into(), Vec::new(), add, cx)
        })
    })
    .unwrap();
}

#[gpui::test]
fn what_is_changed_beside_a_running_tool_outlives_its_cancel_as_a_step_of_its_own(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let state = |cx: &mut gpui::VisualTestContext| {
        cx.update(|_, cx| {
            let d = v.read(cx).doc().unwrap();
            let ids: Vec<String> = crate::tools::features(d).iter().map(|f| f["id"].as_str().unwrap().into()).collect();
            (d.get("parameters").and_then(|p| p.get("wall")).cloned(), ids)
        })
    };
    for ok in [false, true] {
        begin_box(&v, cx);
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                let wall = |d: &mut crate::tools::Doc| {
                    d.insert("parameters".into(), json!({"wall": 3.0}));
                    Ok(())
                };
                v.edit(wall, cx).unwrap();
                v.add_imported(vec![json!({"id": "i1", "type": "import", "name": "lid"})], None, cx).unwrap();
                let deeper = json!({"id": "box1", "type": "box", "width": 12, "height": 7, "depth": 9});
                v.edit(move |d| crate::tools::replace(d, "box1", deeper.clone()), cx).unwrap();
                v.finish(ok, cx);
            })
        });
        let (wall, ids) = state(cx);
        assert_eq!(wall, Some(json!(3.0)), "OK {ok}");
        assert_eq!((ids.contains(&"i1".into()), ids.contains(&"box1".into())), (true, ok));
        let undo = |cx: &mut gpui::VisualTestContext| {
            cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
            state(cx)
        };
        if ok {
            assert_eq!(undo(cx), (Some(json!(3.0)), vec!["i1".into()]));
        }
        assert_eq!(undo(cx), (Some(json!(3.0)), vec![]));
        assert_eq!(undo(cx), (None, vec![]));
    }
}

#[gpui::test]
fn a_panel_drag_given_up_beside_a_running_tool_leaves_the_tool_its_step(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let state = |v: &Viewport| {
        let d = v.doc().unwrap();
        (d.contains_key("customMaterials"), crate::tools::features(d).len())
    };
    begin_box(&v, cx);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            for rough in [0.2, 0.7] {
                let drag = move |d: &mut crate::tools::Doc| {
                    d.insert("customMaterials".into(), json!([{"id": "m1", "roughness": rough}]));
                    Ok(())
                };
                v.edit_step(Some("material:m1:roughness".into()), None, drag, cx).unwrap();
            }
            assert_eq!(state(v), (true, 1));
            assert!(v.revert_step("material:", cx));
            assert_eq!(state(v), (false, 1), "only the drag goes back");
            v.finish(false, cx);
            assert_eq!(state(v), (false, 0), "Cancel does not bring the drag back");
        })
    });
}

#[gpui::test]
fn a_sketch_is_refused_while_a_tool_runs_and_ends_an_ambient_move(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    cx.update(|_, cx| v.update(cx, |v, _| (v.win.camera.yaw, v.win.camera.pitch) = (0.6, 0.5)));
    begin_box(&v, cx);
    for id in ["sketch", "sketch-xy", "line"] {
        cx.update(|window, cx| crate::commands::run(id, window, cx));
        cx.update(|_, cx| {
            let v = v.read(cx);
            assert!(v.tool.is_some() && v.sketch.is_none() && !v.sketch_ui.picking, "{id}");
            assert_eq!(v.said, Some(crate::i18n::t("ctx.busy")), "{id}");
            assert_eq!(v.doc().unwrap()["features"].as_array().unwrap().len(), 1, "{id}");
        });
    }
    cx.update(|window, cx| {
        v.update(cx, |v, _| v.mark_ambient(true));
        crate::commands::run("sketch", window, cx);
        let v = v.read(cx);
        assert_eq!((v.tool.is_some(), v.sketch_ui.picking), (false, true));
        assert_eq!(v.doc().unwrap()["features"][0]["id"], "box1");
    });
}
