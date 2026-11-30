use gpui::{AppContext as _, TestAppContext};
use serde_json::json;

use super::*;
use crate::shell::stress::probe::spot_owners;
use crate::viewport::Viewport;

fn with_spots() -> Setup {
    let mut s = Setup::new(Some("body1".into()));
    s.add_load();
    s.supports[0].spots.push(json!({"at": [0, 0, 0], "radius": 4}));
    s.loads[1].spots.push(json!({"at": [0, 0, 0], "radius": 0}));
    s.loads[1].spots.push(json!({"at": [1, 0, 0], "radius": 5}));
    s
}

#[test]
fn each_ring_the_view_draws_points_back_at_its_row_and_place() {
    let s = with_spots();
    let load = s.loads[1].id;
    assert_eq!(
        spot_owners(&s),
        vec![(Target::Support(1), 0), (Target::Load(load), 1)],
        "a spot of no size is not drawn"
    );
}

#[test]
fn a_spot_radius_reads_and_writes_in_its_row() {
    let mut s = with_spots();
    let load = Target::Load(s.loads[1].id);
    assert_eq!(spot_radius(&mut s, load, 1), Some(5.));
    set_spot_radius(&mut s, load, 1, 6.5);
    assert_eq!(spot_radius(&mut s, load, 1), Some(6.5));
    assert_eq!(s.loads[1].spots[1]["at"], json!([1, 0, 0]), "only the radius changes");
    set_spot_radius(&mut s, load, 7, 1.);
    assert_eq!(spot_radius(&mut s, load, 7), None);
}

#[test]
fn a_rim_drag_holds_the_save_and_esc_puts_the_radius_back() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    let p = cx.update(|w, cx| cx.new(|cx| StressPanel::new(v.clone(), w, cx)));
    cx.update(|_, cx| {
        p.update(cx, |p, cx| {
            p.open = true;
            p.setup = Some(with_spots());
            let load = Target::Load(p.setup.as_ref().unwrap().loads[1].id);
            p.rim_radius(1, 7., cx);
            assert_eq!(p.rim, Some(Held { target: load, index: 1, was: 5. }));
            assert!(p.dirty && p.save_task.is_none(), "no save while the rim is held");
            p.rim_radius(1, 8., cx);
            assert_eq!(p.rim.map(|h| h.was), Some(5.), "the radius from before the drag is kept");
            assert_eq!(spot_radius(p.setup.as_mut().unwrap(), load, 1), Some(8.));
            p.rim_end(true, cx);
            assert_eq!(p.rim, None);
            assert_eq!(spot_radius(p.setup.as_mut().unwrap(), load, 1), Some(5.));

            p.rim_radius(0, 3., cx);
            p.rim_end(false, cx);
            assert_eq!(spot_radius(p.setup.as_mut().unwrap(), Target::Support(1), 0), Some(3.));
            p.rim_radius(9, 3., cx);
            assert_eq!(p.rim, None, "a spot the view no longer has is let be");
        })
    });
}

#[test]
fn a_save_refused_under_a_drag_is_tried_again_once_edits_are_free() {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    let p = cx.update(|w, cx| cx.new(|cx| StressPanel::new(v.clone(), w, cx)));
    cx.update(|_, cx| {
        p.update(cx, |p, cx| {
            p.setup = Some(with_spots());
            p.save_refused = true;
            assert!(!p.viewport.read(cx).edits_held());
            p.retry_save(cx);
            assert!(!p.save_refused, "nothing holds the edits now, so the save went again");
        })
    });
}
