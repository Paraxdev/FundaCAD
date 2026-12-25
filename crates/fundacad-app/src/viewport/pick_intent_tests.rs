use std::sync::Arc;

use fundacad_client::Body;
use glam::{Vec2, Vec3};
use gpui::{point, px, size, AppContext as _, Bounds, MouseButton, MouseMoveEvent, Pixels, Point, TestAppContext};

use super::EdgeReach;
use crate::overlay::test_window;
use crate::prefs::direct_edit::DirectEdit;
use crate::selection::{Mods, Pick};
use crate::viewport::{edges, Viewport};

/// A slanted quad off the origin, both halves face 0, with `lines` as its edges and the indices in `smooth` tangent.
fn plate(id: &str, centre: Vec3, u: Vec3, w: Vec3, lines: &[Vec<Vec3>], smooth: &[u32]) -> Body {
    let corners = [centre - u - w, centre + u - w, centre + u + w, centre - u + w];
    let mut b = Body {
        id: id.into(),
        positions: corners.iter().flat_map(|c| c.to_array()).collect(),
        indices: vec![0, 1, 2, 0, 2, 3],
        face_ids: vec![0, 0],
        ..Default::default()
    };
    b.edges.points = lines.iter().flatten().flat_map(|p| p.to_array()).collect();
    b.edges.counts = lines.iter().map(|l| l.len() as u32).collect();
    b.edges.smooth = smooth.to_vec();
    b
}

const CENTRE: Vec3 = Vec3::new(37.0, -12.0, 5.0);
const U: Vec3 = Vec3::new(300.0, 40.0, 80.0);
const W: Vec3 = Vec3::new(-50.0, 260.0, 120.0);

fn view(bodies: Vec<Body>) -> Viewport {
    let mut v = Viewport::new();
    v.win.bounds = Bounds::new(point(px(13.0), px(27.0)), size(px(900.0), px(640.0)));
    v.show(&bodies.into_iter().map(Arc::new).collect::<Vec<_>>());
    v
}

/// The same camera over new bodies, as a rebuild keeps it once the view is fitted.
fn reshow(mut v: Viewport, bodies: Vec<Body>) -> Viewport {
    v.show(&bodies.into_iter().map(Arc::new).collect::<Vec<_>>());
    v
}

fn at(v: &Viewport, p: Vec3) -> Point<Pixels> {
    let s = v.screen()(p).expect("in front of the camera");
    v.win.bounds.origin + point(px(s.x), px(s.y))
}

fn screen_px(v: &Viewport, cursor: Point<Pixels>, line: &[Vec3]) -> f32 {
    let local = cursor - v.win.bounds.origin;
    let c = Vec2::new(local.x.as_f32(), local.y.as_f32());
    edges::within(&[line.to_vec()], v.screen(), c, 1000.0)[0].distance
}

/// A long line running along `along`, moved from `p` toward `toward` until it lies `want` pixels from `p` on screen.
fn line_px_off(v: &Viewport, p: Vec3, toward: Vec3, along: Vec3, want: f32) -> Vec<Vec3> {
    let cursor = at(v, p);
    let line = |s: f32| vec![p + toward * s - along * 0.4, p + toward * s + along * 0.4];
    let mut s = 0.01;
    for _ in 0..8 {
        s *= want / screen_px(v, cursor, &line(s));
    }
    line(s)
}

fn edge_of(v: &Viewport, cursor: Point<Pixels>, reach: EdgeReach) -> Option<(usize, usize)> {
    v.picks_ranked(cursor, reach).1.map(|(bi, ei, ..)| (bi, ei))
}

/// The plate with a sharp edge `near_sharp` px from the cursor, another a pixel further on the other side and a smooth
/// one 2 px off, as a vent grid or a filleted rim puts them, and the cursor point on the plate.
fn dense(near_sharp: f32) -> (Viewport, Point<Pixels>, Vec<Vec<Vec3>>) {
    let probe = view(vec![plate("a", CENTRE, U, W, &[], &[])]);
    let p = CENTRE + U * 0.21 - W * 0.13;
    let lines = vec![
        line_px_off(&probe, p, W, U, near_sharp),
        line_px_off(&probe, p, -W, U, near_sharp + 1.0),
        line_px_off(&probe, p, U, W, 2.0),
    ];
    let v = reshow(probe, vec![plate("a", CENTRE, U, W, &lines, &[2])]);
    let cursor = at(&v, p);
    (v, cursor, lines)
}

#[test]
fn over_a_face_an_edge_is_taken_only_within_its_band() {
    let (v, cursor, lines) = dense(8.0);
    let d: Vec<f32> = lines.iter().map(|l| (screen_px(&v, cursor, l) * 10.0).round() / 10.0).collect();
    assert_eq!(d, vec![8.0, 9.0, 2.0]);
    let (face, edge) = v.picks_ranked(cursor, EdgeReach::View);
    assert!(matches!(face, Some(Pick::Face { ref body, face: 0, .. }) if body == "a"), "{face:?}");
    assert!(edge.is_none());
    // The edge tools keep the whole grab radius, a smooth edge ranked 6 px back.
    assert_eq!(edge_of(&v, cursor, EdgeReach::Tool), Some((0, 0)));

    let (v, cursor, _) = dense(6.5);
    assert_eq!(edge_of(&v, cursor, EdgeReach::View), Some((0, 0)));
}

#[test]
fn a_click_on_a_face_among_dense_edges_selects_the_body() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = test_window(&mut app);
    let (v, cursor, _) = dense(8.0);
    let v = cx.update(|_, cx| cx.new(|_| v));
    let picks = cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.click(cursor, Mods::default(), cx);
            v.picking.selection.picks.clone()
        })
    });
    assert_eq!(picks, vec![Pick::Body { body: "a".into() }]);
}

#[test]
fn off_the_model_an_edge_is_taken_as_far_out_as_on_it() {
    let border = vec![CENTRE + U - W, CENTRE + U + W];
    let v = view(vec![plate("a", CENTRE, U, W, &[border.clone()], &[])]);
    let p = CENTRE + U + W * 0.3;
    for (off, want) in [(4.0, Some((0, 0))), (6.8, Some((0, 0))), (7.2, None)] {
        let shifted = line_px_off(&v, p, U, W, off);
        let cursor = at(&v, shifted[0].lerp(shifted[1], 0.5));
        assert!(v.picks_ranked(cursor, EdgeReach::View).0.is_none(), "{off} px out is off the plate");
        assert_eq!(edge_of(&v, cursor, EdgeReach::View), want, "{off} px");
    }
}

#[test]
fn a_narrow_face_keeps_its_middle_third() {
    // 12 px across, long and turned on screen, so its box is wide and only the strip itself is narrow.
    let off = |v: &Viewport, px_off: f32| line_px_off(v, CENTRE, U, W, px_off)[0];
    let v = view(vec![plate("a", CENTRE, U, W, &[], &[])]);
    let half = (off(&v, 6.0) - CENTRE).dot(U.normalize()) * U.normalize();
    let sides = [-1.0, 1.0].map(|s| vec![CENTRE + half * s - W, CENTRE + half * s + W]);
    let v = reshow(v, vec![plate("a", CENTRE, half, W, &sides, &[])]);
    v.scene.bodies[0].warm_sharpness();
    let got = [-5.0, -3.0, -1.0, 1.0, 3.0, 5.0].map(|px_off: f32| {
        let l = line_px_off(&v, CENTRE, U * px_off.signum(), W, px_off.abs());
        edge_of(&v, at(&v, l[0].lerp(l[1], 0.5)), EdgeReach::View)
    });
    assert_eq!(got, [Some((0, 0)), Some((0, 0)), None, None, Some((0, 1)), Some((0, 1))]);
}

/// Moved `depth` straight away from the eye along its own sight line, so it stays on the same pixels.
fn behind(v: &Viewport, q: Vec3, depth: f32) -> Vec3 {
    let (_, dir) = v.ray_at(at(v, q));
    q + dir * depth
}

/// An edge only body whose edge lies 1 px from the cursor on screen, `gap` of the model's diagonal behind the plate.
fn stacked(gap: f32) -> (Viewport, Point<Pixels>) {
    let probe = view(vec![plate("front", CENTRE, U, W, &[], &[])]);
    let p = CENTRE + U * 0.31 + W * 0.17;
    let depth = probe.radius * 2.0 * gap;
    let line: Vec<Vec3> = line_px_off(&probe, p, W, U, 1.0).into_iter().map(|q| behind(&probe, q, depth)).collect();
    let back = plate("back", CENTRE, Vec3::ZERO, Vec3::ZERO, &[line], &[]);
    let v = reshow(probe, vec![plate("front", CENTRE, U, W, &[], &[]), back]);
    let cursor = at(&v, p);
    (v, cursor)
}

#[test]
fn an_edge_behind_the_front_face_is_not_picked() {
    // FC1's bias is 0.002 of the diagonal: 0.001 behind is tessellation slack, 0.005 lies behind the surface.
    let (v, cursor) = stacked(0.001);
    assert_eq!(edge_of(&v, cursor, EdgeReach::View), Some((1, 0)));
    let (v, cursor) = stacked(0.005);
    assert_eq!(edge_of(&v, cursor, EdgeReach::View), None);
    assert_eq!(edge_of(&v, cursor, EdgeReach::Tool), None);
}

#[test]
fn beside_a_silhouette_an_edge_behind_the_body_is_not_picked() {
    let probe = view(vec![plate("front", CENTRE, U, W, &[], &[])]);
    let inside = CENTRE + U * 0.99 + W * 0.2;
    let hidden: Vec<Vec3> = [inside - W * 0.4, inside + W * 0.4].map(|q| behind(&probe, q, 40.0)).to_vec();
    let outside = CENTRE + U * 1.01 + W * 0.2;
    let back = plate("back", CENTRE, Vec3::ZERO, Vec3::ZERO, &[hidden.clone()], &[]);
    let v = reshow(probe, vec![plate("front", CENTRE, U, W, &[], &[]), back.clone()]);
    let cursor = at(&v, outside);
    let d = screen_px(&v, cursor, &hidden);
    assert!(d > 1.0 && d < edges::NEAR_PX, "{d}");
    assert!(v.picks_ranked(cursor, EdgeReach::View).0.is_none(), "no face under the cursor");
    assert_eq!(edge_of(&v, cursor, EdgeReach::View), None);
    assert_eq!(edge_of(&v, cursor, EdgeReach::Tool), None);
    // The same edge with nothing in front of it is taken.
    let away = plate("front", CENTRE + U * 9.0, U * 0.1, W * 0.1, &[], &[]);
    let v = reshow(v, vec![away, back]);
    assert_eq!(edge_of(&v, cursor, EdgeReach::View), Some((1, 0)));
}

#[test]
fn a_press_with_jitter_on_a_bare_edge_starts_no_fillet() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = test_window(&mut app);
    let (v, cursor, _) = dense(2.0);
    let v = cx.update(|_, cx| cx.new(|_| v));
    let (target, blend) = cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let target = v.press_target(cursor).is_some();
            v.picking.pressed = Some((cursor, Mods::default()));
            let to = cursor + point(px(3.5), px(-3.0));
            let ev = MouseMoveEvent { position: to, pressed_button: Some(MouseButton::Left), ..Default::default() };
            v.mouse_move(&ev, cx);
            v.release(cx);
            (target, v.blend.is_some())
        })
    });
    assert_eq!((target, blend), (false, false));
}

#[test]
fn the_selected_edges_knob_still_starts_a_fillet() {
    let (mut v, cursor, lines) = dense(2.0);
    let pick = v.edge_pick(0, 0).unwrap();
    assert!(v.press_target(cursor).is_none(), "the bare edge before it is selected");
    v.picking.selection.picks = vec![pick];
    let t = v.blend_target().expect("a selected edge shows its handle");
    let (_, tip) =
        v.handle_px(t.anchor, v.handle_way(t.anchor, t.tangent).axis(crate::edgedrag::Treatment::Fillet)).unwrap();
    let knob = v.win.bounds.origin + point(px(tip.x), px(tip.y));
    assert_eq!(v.press_target(knob).map(|t| t.edges.len()), Some(1));
    let along = at(&v, lines[0][0].lerp(lines[0][1], 0.85));
    assert!(v.press_target(along).is_none(), "the selected edge itself, off its handle");
}

/// Every edge pick across a grid of cursors, the face too.
fn sweep(v: &Viewport) -> Vec<(Option<Pick>, Option<(usize, usize)>)> {
    let b = v.win.bounds;
    (0..24)
        .flat_map(|i| (0..16).map(move |j| (i, j)))
        .map(|(i, j)| {
            let p = b.origin + point(b.size.width * (i as f32 / 24.0), b.size.height * (j as f32 / 16.0));
            let (face, edge) = v.picks_ranked(p, EdgeReach::Tool);
            (face, edge.map(|(bi, ei, ..)| (bi, ei)))
        })
        .collect()
}

#[test]
fn edges_kept_on_screen_follow_the_camera_and_the_rebuild() {
    let (v, _, lines) = dense(4.5);
    let fresh = |cam: &crate::viewport::camera::Camera, lines: &[Vec<Vec3>]| {
        let mut f = view(vec![plate("a", CENTRE, U, W, lines, &[2])]);
        f.win.camera = cam.clone();
        sweep(&f)
    };
    let mut v = v;
    assert_eq!(sweep(&v), fresh(&v.win.camera, &lines));
    let before = sweep(&v);
    v.win.camera.orbit(Vec2::new(60.0, -25.0), 640.0);
    let turned = sweep(&v);
    assert_ne!(turned, before, "the orbit moves what lies under the cursors");
    assert_eq!(turned, fresh(&v.win.camera.clone(), &lines));
    let moved: Vec<Vec<Vec3>> = lines.iter().map(|l| l.iter().map(|p| *p + U * 0.05).collect()).collect();
    let cam = v.win.camera.clone();
    let v = reshow(v, vec![plate("a", CENTRE, U, W, &moved, &[2])]);
    assert_eq!(sweep(&v), fresh(&cam, &moved));
}

#[test]
fn the_hover_comes_back_where_the_pointer_rests_after_a_rebuild() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = test_window(&mut app);
    let (v, cursor, lines) = dense(4.5);
    let v = cx.update(|_, cx| cx.new(|_| v));
    let hovered = cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.win.pointer = Some(cursor);
            v.hover_at(cursor, cx);
            assert!(v.hover.is_some());
            v.hover = None;
            v.show(&[Arc::new(plate("a", CENTRE, U, W, &lines, &[2]))]);
            v.hover_again(cursor, cx);
            v.hover.as_ref().map(|(h, _)| (h.body, h.face))
        })
    });
    assert_eq!(hovered, Some((0, 0)));
}

#[test]
fn no_hover_comes_back_for_a_pointer_that_left_or_holds_a_button() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = test_window(&mut app);
    let (v, cursor, _) = dense(4.5);
    let v = cx.update(|_, cx| cx.new(|_| v));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.win.pointer = None;
            v.hover_again(cursor, cx);
            assert!(v.hover.is_none(), "the pointer left the view");
            let held =
                MouseMoveEvent { position: cursor, pressed_button: Some(MouseButton::Middle), ..Default::default() };
            v.mouse_move(&held, cx);
            v.hover = None;
            v.hover_again(cursor, cx);
            assert!(v.hover.is_none(), "a button is held");
        })
    });
}

#[test]
fn a_mesh_swapped_in_place_is_picked_by_its_own_edges() {
    let (mut v, _, lines) = dense(4.5);
    let moved: Vec<Vec<Vec3>> = lines.iter().map(|l| l.iter().map(|p| *p + U * 0.05).collect()).collect();
    let cam = v.win.camera.clone();
    sweep(&v);
    v.scene.bodies[0] = crate::viewport::scene::SceneBody::new(Arc::new(plate("a", CENTRE, U, W, &moved, &[2])));
    v.scene.revision += 1;
    v.picking.rescan_body(&v.scene, 0);
    let mut fresh = view(vec![plate("a", CENTRE, U, W, &moved, &[2])]);
    fresh.win.camera = cam;
    assert_eq!(sweep(&v), sweep(&fresh));
}

#[test]
fn with_edge_drag_off_a_selected_edge_shows_no_handle() {
    let (mut v, cursor, _) = dense(2.0);
    v.picking.selection.picks = vec![v.edge_pick(0, 0).unwrap()];
    DirectEdit { edge_drag: false, ..DirectEdit::default() }.put();
    assert!(v.blend_target().is_none());
    assert!(v.press_target(cursor).is_none());
    DirectEdit::default().put();
    assert!(v.blend_target().is_some());
}

#[test]
fn with_face_drag_off_a_face_press_makes_no_grip_and_says_nothing() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = test_window(&mut app);
    let (v, cursor, _) = dense(8.0);
    let v = cx.update(|_, cx| cx.new(|_| v));
    let (grip, pushed, prompt) = cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.press(cursor, false, cx);
            let grip = v.hover.as_ref().map(|(_, g)| g.clone().err());
            (grip, v.push.is_some(), v.prompt())
        })
    });
    assert_eq!((grip, pushed, prompt), (Some(Some(String::new())), false, None));
    DirectEdit { face_drag: true, ..DirectEdit::default() }.put();
    let grip = cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.press(cursor, false, cx);
            v.hover.as_ref().map(|(_, g)| g.clone().err())
        })
    });
    DirectEdit::default().put();
    assert!(grip.flatten().is_some_and(|why| !why.is_empty()), "on, the face is read for a grip");
}
