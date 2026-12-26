use std::time::{Duration, Instant};

use super::{Dwell, HOVER_DWELL};

#[test]
fn a_pause_starts_when_the_cursor_arrives_on_a_body_and_counts_once_the_delay_has_passed() {
    let t0 = Instant::now();
    let mut d = Dwell::default();
    assert!(d.hover(Some("b1"), t0));
    assert!(!d.hover(Some("b1"), t0 + Duration::from_millis(100)), "moving on the same body is the same pause");
    assert!(!d.dwelt("b1", t0 + HOVER_DWELL - Duration::from_millis(1), HOVER_DWELL));
    assert!(d.dwelt("b1", t0 + HOVER_DWELL, HOVER_DWELL));
    assert!(!d.dwelt("b2", t0 + HOVER_DWELL, HOVER_DWELL));
}

#[test]
fn another_body_or_leaving_starts_over() {
    let t0 = Instant::now();
    let mut d = Dwell::default();
    d.hover(Some("b1"), t0);
    assert!(d.hover(Some("b2"), t0 + HOVER_DWELL));
    assert!(!d.dwelt("b2", t0 + HOVER_DWELL, HOVER_DWELL) && !d.is_on("b1"));
    assert!(!d.hover(None, t0 + HOVER_DWELL * 2));
    assert!(!d.dwelt("b2", t0 + HOVER_DWELL * 3, HOVER_DWELL));
}

#[test]
fn a_held_button_drops_the_pause() {
    let t0 = Instant::now();
    let mut d = Dwell::default();
    d.hover(Some("b1"), t0);
    d.clear();
    assert!(!d.dwelt("b1", t0 + HOVER_DWELL * 5, HOVER_DWELL));
    assert!(d.hover(Some("b1"), t0 + HOVER_DWELL * 5), "arriving again is a new pause");
}

mod viewport {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use glam::Vec3;
    use gpui::{point, px, size, AppContext as _, Bounds, TestAppContext};

    use super::HOVER_DWELL;
    use crate::selection::{Filter, Mods, Pick};
    use crate::viewport::renderer::WHOLE;
    use crate::viewport::scene::tests::block;
    use crate::viewport::{Camera, Viewport};

    /// One block seen from above, its top face (5) under the middle of the view.
    fn above(v: &mut Viewport) {
        let mut b = block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1");
        b.edges.points = vec![0.0, 0.0, 5.0, 10.0, 0.0, 5.0];
        b.edges.counts = vec![2];
        v.show(&[Arc::new(b)]);
        v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
        v.win.camera = Camera { target: Vec3::new(5.0, 5.0, 2.5), yaw: 0.0, pitch: 1.55, distance: 60.0 };
    }

    fn middle(v: &Viewport) -> gpui::Point<gpui::Pixels> {
        let s = v.screen()(Vec3::new(5.0, 5.0, 5.0)).unwrap();
        point(px(s.x), px(s.y))
    }

    fn body() -> Pick {
        Pick::Body { body: "body1".into() }
    }

    #[test]
    fn under_the_default_filter_the_cursor_lights_what_a_click_would_take() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                above(v);
                let at = middle(v);
                v.hover_at(at, cx);
                let face = v.hover.as_ref().map(|(h, _)| h.face).expect("the cursor is over the top face");
                assert_eq!(v.hover_key().map(|k| k.1), Some(WHOLE), "a first click takes the body, so the body lights");

                v.picking.selection.click(Some(body()), Mods::default());
                assert_eq!(
                    v.hover_key().map(|k| k.1),
                    Some(face),
                    "a click on a chosen body drills, so the face lights"
                );

                v.picking.selection.picks.clear();
                v.picking.filter = Filter::Faces;
                assert_eq!(v.hover_key().map(|k| k.1), Some(face), "the Faces filter lights the face");
            })
        });
    }

    #[test]
    fn an_edge_under_the_cursor_is_all_that_lights() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                above(v);
                let s = v.screen()(Vec3::new(5.0, 0.0, 5.0)).unwrap();
                let at = point(px(s.x), px(s.y));
                v.hover_at(at, cx);
                v.hover_edge_at(at, cx);
                assert!(v.picking.hover_edge.is_some());
                assert_eq!(v.hover_key(), None);
            })
        });
    }

    #[test]
    fn a_cursor_that_rested_on_the_body_lights_and_takes_its_face() {
        let mut app = TestAppContext::single();
        let (cx, _overlay) = crate::overlay::test_window(&mut app);
        let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                above(v);
                let at = middle(v);
                v.hover_at(at, cx);
                v.note_dwell(Some(0), cx);
                v.click(at, Mods::default(), cx);
                assert_eq!(v.picking.selection.picks, vec![body()], "just arrived, the click takes the body");

                v.picking.selection.picks.clear();
                v.dwell.clear();
                v.dwell.hover(Some("body1"), Instant::now() - HOVER_DWELL - Duration::from_millis(1));
                assert_ne!(v.hover_key().map(|k| k.1), Some(WHOLE));
                v.click(at, Mods::default(), cx);
                assert!(matches!(v.picking.selection.picks.as_slice(), [Pick::Face { face: 5, .. }]));

                v.stop_dwell();
                v.picking.selection.picks.clear();
                v.click(at, Mods::default(), cx);
                assert_eq!(v.picking.selection.picks, vec![body()], "a drag with a button held is not a pause");
            })
        });
    }
}

#[test]
fn a_stored_hover_delay_is_read_as_fundacad_1_reads_it() {
    use super::as_dwell_ms;
    use serde_json::json;
    assert_eq!(as_dwell_ms(&json!(800)), Some(800));
    assert_eq!(as_dwell_ms(&json!(1234.6)), Some(1235));
    assert_eq!(as_dwell_ms(&json!("650")), Some(650));
    assert_eq!(as_dwell_ms(&json!(50)), Some(200));
    assert_eq!(as_dwell_ms(&json!(9000)), Some(2000));
    assert_eq!(as_dwell_ms(&json!("")), None);
    assert_eq!(as_dwell_ms(&json!("soon")), None);
    assert_eq!(as_dwell_ms(&json!(null)), None);
    assert_eq!(as_dwell_ms(&json!(true)), None);
}
