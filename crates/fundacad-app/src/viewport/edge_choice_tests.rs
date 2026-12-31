use super::{distinguish, dominant_owner, label, ties, TIE_BAND};

fn c(label: &str, d: f32) -> (String, f32, &'static str) {
    (label.to_string(), d, "x")
}

#[test]
fn edges_within_the_band_with_different_labels_are_a_question() {
    let got = ties(vec![c("B", 2.5), c("A", 1.0), c("C", 4.5)], TIE_BAND);
    assert_eq!(got.iter().map(|g| g.0.as_str()).collect::<Vec<_>>(), ["A", "B"], "nearest first, C is past the band");
}

#[test]
fn one_label_or_one_edge_is_no_question() {
    assert!(ties(vec![c("A", 1.0), c("A", 1.5)], TIE_BAND).is_empty());
    assert!(ties(vec![c("A", 1.0)], TIE_BAND).is_empty());
    assert!(ties(vec![c("A", 1.0), c("B", f32::NAN)], TIE_BAND).is_empty());
}

#[test]
fn the_nearest_of_each_label_is_kept() {
    let got = ties(vec![("A".into(), 2.0, 1), ("A".into(), 1.0, 2), ("B".into(), 1.5, 3)], TIE_BAND);
    assert_eq!(got, vec![("A".to_string(), 2), ("B".to_string(), 3)]);
}

#[test]
fn the_owner_of_most_faces_names_the_body_ties_to_the_smaller_id() {
    let o = |s: &str| Some(s.to_string());
    assert_eq!(dominant_owner(&[o("f2"), o("f1"), o("f2"), None]), Some("f2"));
    assert_eq!(dominant_owner(&[o("f3"), o("f1")]), Some("f1"));
    assert_eq!(dominant_owner(&[None]), None);
}

#[test]
fn labels_read_general_to_specific_and_drop_a_feature_named_as_the_body() {
    assert_eq!(label("Edge".into(), Some("Box 2"), Some("Extrude 1"), Some("Box")), "Edge · Box 2 · Extrude 1");
    assert_eq!(label("Edge".into(), Some("Box 2"), Some("Box"), Some("Box")), "Edge · Box 2");
    assert_eq!(label("Edge".into(), None, None, None), "Edge");
}

#[test]
fn labels_that_read_alike_are_numbered() {
    let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert_eq!(
        distinguish(&l(&["Edge · Box", "Edge · Box", "Edge · Pad"])),
        l(&["Edge · Box (1)", "Edge · Box (2)", "Edge · Pad"])
    );
}

mod viewport {
    use std::sync::Arc;

    use glam::Vec3;
    use gpui::{point, px, size, AppContext as _, Bounds, TestAppContext};

    use crate::selection::{Filter, Mods, Pick};
    use crate::viewport::scene::tests::block;
    use crate::viewport::{Camera, Viewport};

    /// Two blocks touching along x = 10, each with its own edge on the shared top line, seen from above.
    fn touching(v: &mut Viewport) {
        let mut a = block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1");
        let mut b = block(Vec3::new(10.0, 0.0, 0.0), Vec3::new(20.0, 10.0, 5.0), "ex2");
        b.id = "body2".into();
        for (body, x) in [(&mut a, 10.0), (&mut b, 10.0)] {
            body.edges.points = vec![x, 0.0, 5.0, x, 10.0, 5.0];
            body.edges.counts = vec![2];
        }
        v.show(&[Arc::new(a), Arc::new(b)]);
        v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
        v.win.camera = Camera { target: Vec3::new(10.0, 5.0, 2.5), yaw: 0.0, pitch: 1.55, distance: 60.0 };
    }

    fn on_edge(v: &Viewport) -> gpui::Point<gpui::Pixels> {
        let s = v.screen()(Vec3::new(10.0, 5.0, 5.0)).unwrap();
        point(px(s.x), px(s.y))
    }

    #[test]
    fn a_click_on_two_bodies_shared_edge_asks_which_and_a_row_takes_it() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                touching(v);
                v.picking.filter = Filter::Faces;
                let at = on_edge(v);
                v.click(at, Mods::default(), cx);
                assert!(v.picking.selection.picks.is_empty(), "the menu asks before the selection changes");
                let choice = v.pick_choice().expect("tied edges ask").clone();
                assert_eq!(choice.rows.len(), 2);
                assert!(choice.rows.iter().all(|(l, _)| l.starts_with("Edge · ")), "{:?}", choice.rows);
                assert_ne!(choice.rows[0].0, choice.rows[1].0);
                assert_eq!(choice.at, at + point(px(16.), px(16.)), "offset so it does not cover the edges");

                v.light_choice(Some(1), cx);
                assert!(v.picking.lit_edge.is_some(), "the row under the pointer lights its edge");
                v.choose(1, false, cx);
                assert_eq!(v.picking.selection.picks, vec![choice.rows[1].1.clone()]);
                assert!(v.picking.lit_edge.is_none() && v.pick_choice().is_none());
            })
        });
    }

    #[test]
    fn a_rebuild_drops_an_open_choice() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                touching(v);
                let at = on_edge(v);
                v.click(at, Mods::default(), cx);
                assert!(v.pick_choice().is_some(), "the default filter takes an edge straight away, so it asks too");
                let bodies: Vec<_> = v.scene.bodies.iter().map(|b| b.source.clone()).collect();
                v.show(&bodies);
                assert!(v.pick_choice().is_none());
                v.choose(0, false, cx);
                assert!(v.picking.selection.picks.is_empty(), "a stale row does nothing");
            })
        });
    }

    #[test]
    fn a_back_edge_on_the_same_pixels_is_no_question_beside_the_silhouette() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                let mut b = block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1");
                b.edges.points = vec![0.0, 0.0, 5.0, 10.0, 0.0, 5.0, 0.0, 10.0, 5.0, 10.0, 10.0, 5.0];
                b.edges.counts = vec![2, 2];
                v.show(&[Arc::new(b)]);
                v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
                let yaw = -std::f32::consts::FRAC_PI_2;
                v.win.camera = Camera { target: Vec3::new(5.0, 5.0, 4.8), yaw, pitch: -0.01, distance: 60.0 };
                let front = v.screen()(Vec3::new(5.0, 0.0, 5.0)).unwrap();
                let back = v.screen()(Vec3::new(5.0, 10.0, 5.0)).unwrap();
                assert!(
                    back.y > front.y && back.y - front.y < 3.0,
                    "the back edge drawn just under the front one: {front} {back}"
                );
                let above = point(px(front.x), px(front.y - 2.0));
                v.picking.filter = Filter::Faces;
                v.click(above, Mods::default(), cx);
                assert!(v.pick_choice().is_none(), "the back edge is hidden behind the front face");
                assert!(matches!(v.picking.selection.picks.as_slice(), [Pick::Edge { edge: 0, .. }]));
            })
        });
    }

    #[test]
    fn a_lone_edge_is_taken_without_a_menu() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                touching(v);
                let one = vec![v.scene.bodies[0].source.clone()];
                v.show(&one);
                assert_eq!(v.picking.lines().len(), 1);
                let at = on_edge(v);
                v.click(at, Mods::default(), cx);
                assert!(v.pick_choice().is_none());
                assert!(matches!(v.picking.selection.picks.as_slice(), [Pick::Edge { .. }]));
            })
        });
    }

    #[test]
    fn a_smooth_edge_ranks_behind_a_sharp_one_on_the_same_pixels() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                touching(v);
                let mut smooth = (*v.scene.bodies[0].source).clone();
                smooth.edges.smooth = vec![0];
                let sharp = v.scene.bodies[1].source.clone();
                v.show(&[Arc::new(smooth), sharp]);
                let at = on_edge(v);
                v.click(at, Mods::default(), cx);
                assert!(v.pick_choice().is_none(), "a faint tangent edge beside a sharp one is not a question");
                assert!(matches!(v.picking.selection.picks.as_slice(), [Pick::Edge { body, .. }] if body == "body2"));
            })
        });
    }
}
