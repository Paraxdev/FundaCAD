use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use glam::{Quat, Vec3};
use gpui::{point, px, size, AppContext as _, Bounds, Entity, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::*;
use crate::inspect::section::Section;
use crate::selection::{Pick, Selection};
use crate::tools::{from_points, points_needed, points_plane};
use crate::viewport::scene::tests::block;
use crate::viewport::scene::Body;
use crate::viewport::ToolRun;

const LO: Vec3 = Vec3::new(-6.0, -4.0, -3.0);
const HI: Vec3 = Vec3::new(6.0, 4.0, 3.0);
const SHIFT: Vec3 = Vec3::new(3.0, -2.0, 5.0);

pub(in crate::viewport) fn turn() -> Quat {
    Quat::from_rotation_z(0.4) * Quat::from_rotation_x(0.3)
}

pub(in crate::viewport) fn place(p: Vec3) -> Vec3 {
    turn() * p + SHIFT
}

/// A box off the origin and slanted, with its twelve edges.
pub(in crate::viewport) fn slanted() -> Arc<Body> {
    let mut b = block(LO, HI, "ex1");
    for p in b.positions.chunks_exact_mut(3) {
        p.copy_from_slice(&place(Vec3::new(p[0], p[1], p[2])).to_array());
    }
    for n in b.normals.as_mut().unwrap().chunks_exact_mut(3) {
        n.copy_from_slice(&(turn() * Vec3::new(n[0], n[1], n[2])).to_array());
    }
    let corner = |i: usize| Vec3::from_array(std::array::from_fn(|k| if i >> k & 1 == 1 { HI[k] } else { LO[k] }));
    for a in 0..8 {
        for k in 0..3 {
            if a >> k & 1 == 0 {
                for p in [corner(a), corner(a | 1 << k)] {
                    b.edges.points.extend(place(p).to_array());
                }
                b.edges.counts.push(2);
            }
        }
    }
    Arc::new(b)
}

fn viewport(app: &mut TestAppContext) -> (&mut VisualTestContext, Entity<Viewport>) {
    let (cx, _overlay) = crate::overlay::test_window(app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            v.win.bounds = Bounds { origin: point(px(30.0), px(20.0)), size: size(px(800.0), px(600.0)) };
            v.built = vec![slanted()];
            v.show(&[slanted()]);
        })
    });
    (cx, v)
}

fn screen(v: &Viewport, p: Vec3) -> Point<Pixels> {
    v.to_screen(p).unwrap()
}

/// The box corner nearest the eye and the one straight across from it.
fn front_and_back(v: &Viewport) -> (Vec3, Vec3) {
    let (_, d) = v.ray_at(screen(v, place(Vec3::ZERO)));
    let local = turn().inverse() * d;
    let near = Vec3::from_array(std::array::from_fn(|k| if local[k] < 0.0 { HI[k] } else { LO[k] }));
    (near, LO + HI - near)
}

/// `corner` with axis `k` sent to the other end.
fn across(corner: Vec3, k: usize) -> Vec3 {
    let mut p = corner;
    p[k] = LO[k] + HI[k] - p[k];
    p
}

fn referenced(spot: &Spot) -> (&Value, &str) {
    let by = spot.by.as_ref().unwrap();
    (&by["edge"], by["end"].as_str().unwrap())
}

fn click(v: &mut Viewport, at: Point<Pixels>, cx: &mut Context<Viewport>) {
    assert!(v.point_pick_press(at));
    assert!(v.point_pick_release(at, cx));
}

#[gpui::test]
fn the_snap_takes_corners_and_middles_in_sight_and_drops_hidden_ones(app: &mut TestAppContext) {
    let (cx, v) = viewport(app);
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            let (near, far) = front_and_back(v);
            let at = screen(v, place(near)) + point(px(3.0), px(2.0));
            let spot = v.point_snap(at).unwrap();
            assert!(spot.at.distance(place(near)) < 1e-4);
            let (edge, end) = referenced(&spot);
            assert_eq!((edge["kind"].as_str(), edge["body"].as_str()), (Some("edge"), Some("body1")));
            assert!(end == "start" || end == "end", "{end}");

            let mid = (place(near) + place(across(near, 0))) / 2.0;
            let spot = v.point_snap(screen(v, mid)).unwrap();
            assert!(spot.at.distance(mid) < 1e-4);
            assert_eq!(referenced(&spot).1, "mid");

            let hidden = v.point_snap(screen(v, place(far))).unwrap();
            assert!(hidden.at.distance(place(far)) > 1.0, "{hidden:?}");
        })
    });
}

#[gpui::test]
fn the_snap_takes_a_face_centre_a_bare_spot_and_nothing_off_the_model(app: &mut TestAppContext) {
    let (cx, v) = viewport(app);
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            let (near, _) = front_and_back(v);
            // The face turned most toward the eye, the others are too near edge on.
            let (_, d) = v.ray_at(screen(v, place(Vec3::ZERO)));
            let local = (turn().inverse() * d).abs();
            let k = (0..3).max_by(|a, b| local[*a].total_cmp(&local[*b])).unwrap();
            let mut centre = (LO + HI) / 2.0;
            centre[k] = near[k];
            let at = screen(v, place(centre)) + point(px(3.0), px(0.0));
            let spot = v.point_snap(at).unwrap();
            assert!(spot.at.distance(place(centre)) < 1e-4);
            let face = &spot.by.as_ref().unwrap()["face"];
            assert_eq!((face["kind"].as_str(), face["by"].as_str()), (Some("face"), Some("nearest")));

            let mut bare = centre + (near - centre) * 0.45;
            bare[(k + 1) % 3] = centre[(k + 1) % 3] + (near[(k + 1) % 3] - centre[(k + 1) % 3]) * 0.6;
            bare[k] = near[k];
            let at = screen(v, place(bare));
            let spot = v.point_snap(at).unwrap();
            assert!(spot.at.distance(place(bare)) < 1e-3, "{spot:?}");
            assert_eq!(spot.by, None);

            assert_eq!(v.point_snap(v.win.bounds.origin + point(px(2.0), px(2.0))), None);
        })
    });
}

/// A strip of a cylinder of radius `r`, `sweep` wide, whose middle touches `place(LO)` and faces `eye`, with no edges.
fn strip(r: f32, sweep: f32, eye: Vec3) -> Body {
    const N: u32 = 48;
    let axis = eye.cross(turn() * Vec3::Y).normalize();
    let side = axis.cross(eye);
    let mut b = Body { id: "body1".into(), face_owners: vec![Some("ex1".into())], ..Default::default() };
    let normals = b.normals.insert(Vec::new());
    for i in 0..=N {
        let a = sweep * (i as f32 / N as f32 - 0.5);
        let n = eye * a.cos() + side * a.sin();
        for h in [-9.0, 9.0] {
            b.positions.extend((place(LO) + (n - eye) * r + axis * h).to_array());
            normals.extend(n.to_array());
        }
    }
    for i in 0..N {
        let k = i * 2;
        b.indices.extend([k, k + 1, k + 3, k, k + 3, k + 2]);
        b.face_ids.extend([0, 0]);
    }
    b
}

#[gpui::test]
fn the_centre_of_a_round_face_carries_no_reference(app: &mut TestAppContext) {
    let (cx, v) = viewport(app);
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            let (_, d) = v.ray_at(screen(v, place(LO)));
            // A whole cylinder has its centre on the axis, the shallow strip bends too little for its normals to tell.
            for (r, sweep) in [(5.0, std::f32::consts::TAU), (200.0, 0.06)] {
                let body = Arc::new(strip(r, sweep, -d));
                v.built = vec![body.clone()];
                v.show(&[body]);
                let centre = place(LO) + d * r * (1.0 - (sweep / 2.0).sin() / (sweep / 2.0));
                let spot = v.point_snap(screen(v, centre) + point(px(4.0), px(2.0))).unwrap();
                assert!(spot.at.distance(centre) < 0.02, "{sweep}: {spot:?} is not {centre}");
                assert_eq!(spot.by, None, "{sweep}");
                assert_eq!(v.point_snap_kind(screen(v, centre)).unwrap().1, PointKind::Centre, "{sweep}: still a snap");
            }
        })
    });
}

#[gpui::test]
fn a_clipped_corner_is_not_offered(app: &mut TestAppContext) {
    let (cx, v) = viewport(app);
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            let (near, _) = front_and_back(v);
            let at = screen(v, place(near));
            let out = (place(near) - place(Vec3::ZERO)).normalize();
            let mut cut = Section::on_plane(place(near) - out, out, place(Vec3::ZERO)).unwrap();
            cut.flip = false;
            if cut.keeps(place(near)) {
                cut.flip = true;
            }
            v.inspect.section = Some(cut);
            assert!(v.point_snap(at).is_none_or(|s| s.at.distance(place(near)) > 0.5));
        })
    });
}

type Picked = Rc<RefCell<Vec<(&'static str, Vec<Spot>)>>>;

fn listen(cx: &mut VisualTestContext, v: &Entity<Viewport>) -> Picked {
    let got = Picked::default();
    let sink = got.clone();
    cx.update(|_, cx| {
        cx.subscribe(v, move |_, e: &PointsPicked, _| sink.borrow_mut().push((e.tool, e.spots.clone()))).detach()
    });
    got
}

#[gpui::test]
fn clicks_take_points_esc_steps_back_and_the_third_finishes(app: &mut TestAppContext) {
    let (cx, v) = viewport(app);
    let got = listen(cx, &v);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.start_point_pick("plane-points", 3, Vec::new(), cx).unwrap();
            assert_eq!(v.point_pick_prompt().unwrap(), "Select three points for the plane · 0 of 3 · Esc");
            let (near, _) = front_and_back(v);
            let a = screen(v, place(near));
            let b = screen(v, (place(near) + place(across(near, 0))) / 2.0);
            let c = screen(v, place(across(near, 1)));

            assert!(v.point_pick_press(a));
            assert!(v.point_pick_release(a + point(px(40.0), px(0.0)), cx), "a drag takes nothing");
            click(v, v.win.bounds.origin + point(px(2.0), px(2.0)), cx);
            assert_eq!(v.point_pick.as_ref().map(|p| p.taken.len()), Some(0));

            click(v, a, cx);
            click(v, a, cx);
            assert_eq!(v.said.as_deref(), Some("Pick two different spots"));
            click(v, b, cx);
            click(v, screen(v, place(across(near, 0))), cx);
            assert_eq!(v.said.as_deref(), Some("The three points are in a line, pick one off it"));
            assert_eq!(v.point_pick.as_ref().map(|p| p.taken.len()), Some(2));

            assert!(v.escape_local(cx));
            assert_eq!(v.point_pick.as_ref().map(|p| p.taken.len()), Some(1));
            click(v, b, cx);
            click(v, c, cx);
            assert!(!v.point_picking());
        })
    });
    cx.run_until_parked();
    let got = got.borrow();
    let [(tool, spots)] = got.as_slice() else { panic!("{got:?}") };
    assert_eq!((*tool, spots.len()), ("plane-points", 3));
    assert!(spots.iter().all(|s| s.by.is_some()));
}

#[gpui::test]
fn esc_with_nothing_taken_ends_the_pick_and_a_running_tool_refuses_one(app: &mut TestAppContext) {
    let (cx, v) = viewport(app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.start_point_pick("datum-axis", 2, Vec::new(), cx).unwrap();
            assert_eq!(v.point_pick_prompt().unwrap(), "Select two points for the datum axis · 0 of 2 · Esc");
            assert!(v.escape_local(cx));
            assert!(!v.point_picking());
            assert!(!v.point_pick_press(point(px(100.0), px(100.0))));

            v.tool = Some(ToolRun::new(Default::default(), "Fillet".into(), "Fillet".into(), "f1".into(), vec![]));
            assert!(v.start_point_pick("datum-point", 1, Vec::new(), cx).is_err());
            assert!(!v.point_picking());
        })
    });
}

#[gpui::test]
fn a_selected_edge_is_the_first_point(app: &mut TestAppContext) {
    let (cx, v) = viewport(app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let (near, _) = front_and_back(v);
            let mid = (place(near) + place(across(near, 0))) / 2.0;
            let held = Pick::Edge { body: "body1".into(), edge: 0, mid: mid.to_array(), dir: None };
            let taken = crate::tools::points_held("datum-axis", &Selection { picks: vec![held] });
            v.start_point_pick("datum-axis", 2, taken, cx).unwrap();
            assert_eq!(v.point_pick_prompt().unwrap(), "Select two points for the datum axis · 1 of 2 · Esc");
            let at = screen(v, place(across(near, 1)));
            click(v, at, cx);
            assert!(!v.point_picking());
        })
    });
}

#[gpui::test]
fn undo_and_redo_drop_the_taken_points_and_keep_the_pick(app: &mut TestAppContext) {
    if fundacad_client::WorkerCommand::locate().is_err() {
        eprintln!("skipped: no fundacad-engine to undo in");
        return;
    }
    app.executor().allow_parking();
    let (cx, v) = viewport(app);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.open_doc(crate::files::new_document(), cx).unwrap();
            v.built = vec![slanted()];
            v.show(&[slanted()]);
            v.start_point_pick("plane-points", 3, Vec::new(), cx).unwrap();
            let taken = |v: &Viewport| v.point_pick.as_ref().map(|p| p.taken.len());
            let at = screen(v, place(front_and_back(v).0));
            click(v, at, cx);
            v.undo(cx);
            assert_eq!(taken(v), Some(1), "nothing to undo changes nothing");
            v.edit(
                |d| {
                    d.insert("name".into(), json!("Bracket"));
                    Ok(())
                },
                cx,
            )
            .unwrap();
            v.undo(cx);
            assert_eq!(taken(v), Some(0));
            click(v, at, cx);
            assert_eq!(taken(v), Some(1));
            v.redo(cx);
            assert_eq!(taken(v), Some(0));
        })
    });
}

#[test]
fn a_pick_starts_only_when_the_selection_does_not_give_the_points() {
    let edge = |i| Pick::Edge { body: "b1".into(), edge: i, mid: [1.0, 2.0, 3.0], dir: None };
    let face = Pick::Face { body: "b1".into(), face: 0, point: [1.0, 2.0, 3.0], normal: [0.0, 0.0, 1.0] };
    let need = |id: &str, picks: Vec<Pick>| points_needed(id, &Selection { picks });
    assert_eq!(need("plane-points", vec![edge(1), edge(2), face.clone()]), Some(3));
    assert_eq!(need("plane-points", vec![edge(1), edge(2), edge(3)]), None);
    assert_eq!(need("datum-axis", vec![edge(1)]), Some(2));
    assert_eq!(need("datum-axis", vec![edge(1), edge(2)]), None);
    assert_eq!(need("datum-point", vec![]), Some(1));
    assert_eq!(need("datum-point", vec![face]), None);
    assert_eq!(need("datum-plane", vec![]), None);
}

fn spot(at: [f32; 3], by: Option<Value>) -> Spot {
    Spot { at: at.into(), by }
}

#[test]
fn references_are_written_only_when_every_point_has_one() {
    let (a, b, c) = (json!({"datum": "p1"}), json!({"datum": "p2"}), json!({"datum": "p3"}));
    let at = [[1.0, 2.0, 5.0], [4.0, 2.0, 5.0], [1.0, 7.0, 5.0]];
    let plane = json!({"origin": [0.0, 0.0, 5.0], "normal": [0.0, 0.0, 1.0], "xdir": [1.0, 0.0, 0.0]});
    let all = [spot(at[0], Some(a.clone())), spot(at[1], Some(b.clone())), spot(at[2], Some(c.clone()))];
    assert_eq!(
        from_points("plane-points", &all).unwrap().feature,
        json!({"type": "datumPlane", "plane": plane, "name": "Plane",
            "through": {"kind": "points", "points": [a, b, c]}})
    );
    let bare = [all[0].clone(), spot(at[1], None), all[2].clone()];
    assert_eq!(
        from_points("plane-points", &bare).unwrap().feature,
        json!({"type": "datumPlane", "plane": plane, "name": "Plane"})
    );
    assert_eq!(
        from_points("datum-axis", &all[..2]).unwrap().feature,
        json!({"type": "datumAxis", "origin": [1.0, 2.0, 5.0], "dir": [3.0, 0.0, 0.0], "name": "Axis",
            "through": {"kind": "points", "a": {"datum": "p1"}, "b": {"datum": "p2"}}})
    );
    assert_eq!(
        from_points("datum-axis", &bare[..2]).unwrap().feature,
        json!({"type": "datumAxis", "origin": [1.0, 2.0, 5.0], "dir": [3.0, 0.0, 0.0], "name": "Axis"})
    );
    assert_eq!(
        from_points("datum-point", &all[..1]).unwrap().feature,
        json!({"type": "datumPoint", "point": [1.0, 2.0, 5.0], "name": "Point", "at": {"datum": "p1"}})
    );
    assert!(from_points("datum-axis", &[all[0].clone(), all[0].clone()]).is_err());
}

#[test]
fn a_nearly_straight_triple_makes_no_plane() {
    let v = Vec3::new;
    let a = v(10.0, -3.0, 2.0);
    let d = v(3.0, 4.0, 1.0);
    assert_eq!(points_plane([a, a + d, a + d * 7.0]), None);
    assert!(points_plane([a, a + d, a + d * 7.0 + v(0.0, 0.0, 0.01)]).is_some());
}
