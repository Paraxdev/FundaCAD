use std::sync::Arc;

use super::*;
use crate::viewport::scene::tests::block;
use crate::viewport::scene::SceneBody;

fn v(x: f32, y: f32) -> Vec2 {
    Vec2::new(x, y)
}

fn rect(x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
    Rect { min: v(x0, y0), max: v(x1, y1) }
}

#[test]
fn the_drag_direction_picks_the_mode() {
    let (r, mode) = drag_box(v(50.0, 10.0), v(10.0, 40.0));
    assert_eq!(mode, Mode::Crossing);
    assert_eq!(r, rect(10.0, 10.0, 50.0, 40.0));
    assert_eq!(drag_box(v(10.0, 40.0), v(50.0, 10.0)).1, Mode::Window);
    assert_eq!(drag_box(v(10.0, 10.0), v(10.0, 50.0)).1, Mode::Window, "straight down is the stricter window");
}

#[test]
fn a_small_box_inside_a_big_triangle_touches_it() {
    let tri = [v(0.0, 0.0), v(1000.0, 0.0), v(0.0, 1000.0)];
    let r = rect(100.0, 100.0, 120.0, 120.0);
    assert!(triangle_in(&tri, &r, Mode::Crossing));
    assert!(!triangle_in(&tri, &r, Mode::Window));
}

#[test]
fn a_box_past_a_triangles_hypotenuse_misses_it() {
    let tri = [v(0.0, 0.0), v(100.0, 0.0), v(0.0, 100.0)];
    assert!(!convex_touches(&tri, &rect(60.0, 60.0, 90.0, 90.0)), "inside the bounding box, outside the triangle");
    assert!(convex_touches(&tri, &rect(40.0, 40.0, 90.0, 90.0)));
}

#[test]
fn a_line_crossing_the_box_with_no_sample_inside_counts_for_a_crossing_only() {
    let line = [v(0.0, 50.0), v(200.0, 50.0)];
    let r = rect(80.0, 0.0, 120.0, 100.0);
    assert!(polyline_in(&line, &r, Mode::Crossing));
    assert!(!polyline_in(&line, &r, Mode::Window));
    assert!(polyline_in(&line, &rect(-10.0, 0.0, 210.0, 100.0), Mode::Window));
}

#[test]
fn a_point_behind_the_eye_is_never_inside() {
    let nan = Vec2::splat(f32::NAN);
    let r = rect(-1e9, -1e9, 1e9, 1e9);
    assert!(!triangle_in(&[v(0.0, 0.0), v(1.0, 0.0), nan], &r, Mode::Window));
    assert!(!triangle_in(&[v(0.0, 0.0), v(1.0, 0.0), nan], &r, Mode::Crossing));
    assert_eq!(extent(&[v(0.0, 0.0), nan]), None);
    assert_eq!(quick(None, &r, Mode::Window), Some(false));
    assert_eq!(quick(None, &r, Mode::Crossing), None);
}

#[test]
fn an_extent_off_the_box_rules_a_crossing_out() {
    let r = rect(0.0, 0.0, 10.0, 10.0);
    assert_eq!(quick(Some((v(20.0, 0.0), v(30.0, 5.0))), &r, Mode::Crossing), Some(false));
    assert_eq!(quick(Some((v(5.0, 0.0), v(30.0, 5.0))), &r, Mode::Crossing), None);
    assert_eq!(quick(Some((v(1.0, 1.0), v(9.0, 9.0))), &r, Mode::Window), Some(true));
}

#[test]
fn the_filter_cycles_round_its_four_kinds() {
    let mut t = Takes::All;
    let ids: Vec<&str> = (0..5)
        .map(|_| {
            let id = t.id();
            t = t.next();
            id
        })
        .collect();
    assert_eq!(ids, ["all", "faces", "edges", "bodies", "all"]);
}

/// Two blocks seen straight down the -Z axis, one pixel per millimetre, the first from 0 to 10 and the second from 20
/// to 30 along X.
fn two_blocks() -> (Vec<SceneBody>, Vec<crate::viewport::edges::Lines>) {
    let a = SceneBody::new(Arc::new(block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1")));
    let b = SceneBody::new(Arc::new(block(Vec3::new(20.0, 0.0, 0.0), Vec3::new(30.0, 10.0, 5.0), "ex2")));
    let lines = vec![
        Arc::new(vec![vec![Vec3::new(0.0, 0.0, 5.0), Vec3::new(10.0, 0.0, 5.0)]]),
        Arc::new(vec![vec![Vec3::new(20.0, 0.0, 5.0), Vec3::new(30.0, 0.0, 5.0)]]),
    ];
    (vec![a, b], lines)
}

fn top_down(bodies: &[SceneBody], lines: &[crate::viewport::edges::Lines]) -> Shot {
    shoot(bodies, lines, |p| Some(v(p.x, -p.y)), |_, n| n.dot(-Vec3::Z) < 0.0, |_| true, false)
}

#[test]
fn a_window_takes_only_the_body_wholly_inside() {
    let (bodies, lines) = two_blocks();
    let shot = top_down(&bodies, &lines);
    let got = collect(&shot, &rect(-1.0, -11.0, 25.0, 1.0), Mode::Window);
    assert_eq!(got.bodies, vec![0]);
    assert_eq!(got.faces, vec![(0, 5)], "only the top faces the eye looking down");
    assert_eq!(got.edges, vec![(0, 0)]);
}

#[test]
fn a_crossing_takes_every_body_it_touches() {
    let (bodies, lines) = two_blocks();
    let shot = top_down(&bodies, &lines);
    let got = collect(&shot, &rect(5.0, -11.0, 25.0, 1.0), Mode::Crossing);
    assert_eq!(got.bodies, vec![0, 1]);
    assert_eq!(got.faces, vec![(0, 5), (1, 5)]);
    assert_eq!(got.edges, vec![(0, 0), (1, 0)]);
}

#[test]
fn see_through_reaches_the_faces_turned_away() {
    let (bodies, lines) = two_blocks();
    let shot = shoot(&bodies, &lines, |p| Some(v(p.x, -p.y)), |_, _| false, |_| true, true);
    let got = collect(&shot, &rect(-1.0, -11.0, 11.0, 1.0), Mode::Window);
    assert_eq!(got.faces.len(), 6);
}

#[test]
fn what_a_section_cuts_away_is_not_taken() {
    let (bodies, lines) = two_blocks();
    let shot = shoot(&bodies, &lines, |p| Some(v(p.x, -p.y)), |_, n| n.z > 0.0, |p| p.x < 15.0, false);
    let got = collect(&shot, &rect(-1.0, -11.0, 40.0, 1.0), Mode::Crossing);
    assert_eq!(got.bodies, vec![0]);
    assert_eq!(got.edges, vec![(0, 0)]);
}

mod viewport {
    use std::sync::Arc;

    use glam::Vec3;
    use gpui::{point, px, size, AppContext as _, Bounds, TestAppContext};

    use crate::selection::{Filter, Mods, Pick};
    use crate::viewport::scene::tests::block;
    use crate::viewport::{Camera, Viewport};

    fn faces(picks: &[Pick]) -> Vec<u32> {
        picks.iter().filter_map(|p| if let Pick::Face { face, .. } = p { Some(*face) } else { None }).collect()
    }

    #[test]
    fn a_box_over_the_view_follows_the_filter_and_shift_adds() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                let mut b = block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1");
                b.edges.points = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [0.0, 0.0]]
                    .iter()
                    .flat_map(|[x, y]| [*x, *y, 5.0])
                    .collect();
                b.edges.counts = vec![5];
                v.show(&[Arc::new(b)]);
                v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
                v.win.camera = Camera { target: Vec3::new(5.0, 5.0, 2.5), yaw: 0.3, pitch: 1.4, distance: 80.0 };
                let body = v.scene.bodies[0].source.id.clone();

                v.area_begin(point(px(2.), px(2.)), Mods::default());
                v.area_to(point(px(798.), px(598.)), cx);
                let took = faces(&v.picking.area.as_ref().unwrap().preview);
                assert!(took.contains(&5) && !took.contains(&4), "top in, bottom out: {took:?}");
                assert!(v.shown_picks().iter().any(|p| matches!(p, Pick::Edge { .. })), "the box takes edges too");

                v.picking.filter = Filter::Bodies;
                v.area_to(point(px(799.), px(599.)), cx);
                v.area_end(cx);
                assert_eq!(v.picking.selection.picks, vec![Pick::Body { body: body.clone() }]);
                assert!(v.picking.area.is_none());

                v.picking.filter = Filter::Auto;
                v.area_begin(point(px(2.), px(2.)), Mods::default());
                v.area_to(point(px(798.), px(598.)), cx);
                let preview = &v.picking.area.as_ref().unwrap().preview;
                assert_eq!(
                    preview,
                    &vec![Pick::Body { body: body.clone() }],
                    "after a body, the default box takes bodies"
                );
                v.picking.area = None;

                v.picking.filter = Filter::Faces;
                v.area_begin(point(px(799.), px(599.)), Mods { shift: true, ..Mods::default() });
                v.area_to(point(px(1.), px(1.)), cx);
                v.area_end(cx);
                let picks = &v.picking.selection.picks;
                assert_eq!(picks[0], Pick::Body { body }, "shift keeps what was selected");
                assert!(faces(picks).contains(&5), "and adds the crossing's faces");
            })
        });
    }

    #[test]
    fn a_build_landing_mid_drag_takes_the_box_again() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                let mut second = block(Vec3::new(20.0, 0.0, 0.0), Vec3::new(30.0, 10.0, 5.0), "ex2");
                second.id = "body2".into();
                let two = [Arc::new(block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1")), Arc::new(second)];
                v.show(&two);
                v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
                v.win.camera = Camera { target: Vec3::new(15.0, 5.0, 2.5), yaw: 0.3, pitch: 1.4, distance: 120.0 };
                v.area_begin(point(px(2.), px(2.)), Mods::default());
                v.show(&two[..1]);
                v.area_to(point(px(798.), px(598.)), cx);
                v.area_end(cx);
                assert!(!v.picking.selection.picks.is_empty());
                assert!(v.picking.selection.picks.iter().all(|p| p.body() == Some("body1")));

                v.show(&two);
                v.picking.selection.picks.clear();
                v.area_begin(point(px(2.), px(2.)), Mods::default());
                v.area_to(point(px(798.), px(598.)), cx);
                assert!(v.shown_picks().iter().any(|p| p.body() == Some("body2")));
                v.show(&two[..1]);
                v.area_end(cx);
                assert!(!v.picking.selection.picks.is_empty());
                assert!(v.picking.selection.picks.iter().all(|p| p.body() == Some("body1")), "let go without a move");
            })
        });
    }

    #[test]
    fn a_view_moved_mid_drag_takes_what_the_box_covers_now() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                v.show(&[Arc::new(block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1"))]);
                v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
                let over = Camera { target: Vec3::new(5.0, 5.0, 2.5), yaw: 0.3, pitch: 1.4, distance: 80.0 };
                let off = Camera { target: Vec3::new(900.0, 5.0, 2.5), ..over.clone() };
                for moved in [true, false] {
                    v.win.camera = off.clone();
                    v.area_begin(point(px(2.), px(2.)), Mods::default());
                    v.area_to(point(px(790.), px(590.)), cx);
                    assert!(v.shown_picks().is_empty());
                    v.win.camera = over.clone();
                    if moved {
                        v.area_to(point(px(798.), px(598.)), cx);
                        assert!(!v.shown_picks().is_empty());
                    }
                    v.area_end(cx);
                    assert!(!v.picking.selection.picks.is_empty(), "{moved}");
                    v.picking.selection.picks.clear();
                }
            })
        });
    }
}
