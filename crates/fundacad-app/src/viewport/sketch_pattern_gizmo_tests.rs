use gpui::{point, px};

use gpui::MouseButton;
use serde_json::Value;

use super::{
    chip_origin, dist_to_segment, grip_at, menu, picked, scrub_move, scrubbed, Grip, Pick, Scrub, ARROW_GRAB_PX,
    CHIP_GAP, SCRUB_STEP_PX,
};

#[test]
fn a_scrub_waits_for_the_slop_then_steps_a_count_per_stretch() {
    let mut s = Scrub { name: "count", x0: 100., start: Value::Null, from: 6., moved: false };
    assert_eq!(scrubbed(&mut s, 102.), None);
    assert_eq!(scrubbed(&mut s, 100. + SCRUB_STEP_PX * 2.), Some(8.));
    assert_eq!(scrubbed(&mut s, 101.), Some(6.), "once moving, the slop no longer holds it");
    assert_eq!(scrubbed(&mut s, 100. - SCRUB_STEP_PX * 3.), Some(3.));
}

#[test]
fn the_menus_offer_only_what_a_pattern_can_hold() {
    let (_, sweep) = menu("angle");
    assert_eq!(sweep.iter().filter(|(_, p)| matches!(p, Pick::Sweep(_))).count(), 3);
    assert!(sweep.iter().all(|(_, p)| !matches!(p, Pick::Spread | Pick::KeepStep)));
    let (_, count) = menu("countX");
    assert_eq!(
        count.iter().map(|(_, p)| *p).collect::<Vec<_>>(),
        [Pick::Spread, Pick::KeepStep, Pick::Flip, Pick::Symmetric]
    );
}

#[test]
fn a_menu_marks_the_spacing_in_force_and_a_preset_either_way_round() {
    let mut q = crate::sketch::pattern::Pending {
        pat: crate::sketch::pattern::defaults("patternCircular", "p", glam::DVec2::ZERO, &[]),
        centre: glam::DVec2::ZERO,
        original: None,
        sweep: None,
        typed: Vec::new(),
        slot: None,
        centre_drag: false,
        grip: None,
        keep_step: false,
    };
    assert!(picked(&q, Pick::Spread) && !picked(&q, Pick::KeepStep));
    assert!(picked(&q, Pick::Sweep(360.)));
    q.flip("count");
    assert!(picked(&q, Pick::Sweep(360.)));
    assert!(!picked(&q, Pick::Sweep(90.)));
}

#[test]
fn a_point_on_a_segment_is_near_it() {
    let p = |x: f32, y: f32| point(px(x), px(y));
    assert_eq!(dist_to_segment(p(5., 3.), p(0., 0.), p(10., 0.)), 3.);
    assert_eq!(dist_to_segment(p(13., 4.), p(0., 0.), p(10., 0.)), 5.);
    assert_eq!(dist_to_segment(p(3., 4.), p(0., 0.), p(0., 0.)), 5.);
}

#[test]
fn a_scrub_ends_on_a_move_with_the_button_up() {
    let mut s = Some(Scrub { name: "countX", x0: 0., start: Value::Null, from: 3., moved: false });
    assert_eq!(
        scrub_move(&mut s, SCRUB_STEP_PX, Some(MouseButton::Left)).map(|(n, _, c)| (n, c)),
        Some(("countX", 4.))
    );
    assert_eq!(scrub_move(&mut s, SCRUB_STEP_PX * 2., None), None);
    assert!(s.is_none(), "a release outside the window still ends the scrub");
}

#[test]
fn a_chip_stays_clear_of_its_handle_every_way_round() {
    let tip = point(px(200.), px(200.));
    let size = glam::Vec2::new(96., 30.);
    let clear = ARROW_GRAB_PX + CHIP_GAP;
    for k in 0..24 {
        let d = glam::Vec2::from_angle(k as f32 * std::f32::consts::TAU / 24.);
        let o = chip_origin(tip, d, size, clear);
        let (lo, hi) =
            (glam::Vec2::new(o.x.as_f32(), o.y.as_f32()), glam::Vec2::new(o.x.as_f32(), o.y.as_f32()) + size);
        let near = glam::Vec2::new(200., 200.).clamp(lo, hi);
        assert!(near.distance(glam::Vec2::new(200., 200.)) >= clear - 1e-3, "direction {k}");
    }
    let up = chip_origin(tip, glam::Vec2::new(0., -1.), size, clear);
    assert_eq!(up.y.as_f32() + size.y, 200. - clear);
}

#[test]
fn a_press_takes_the_arrow_it_leans_toward_and_the_centre_over_a_crowding_handle() {
    let o = point(px(0.), px(0.));
    let arrows = [(Grip::Spacing(0), o, point(px(100.), px(0.))), (Grip::Spacing(1), o, point(px(0.), px(-100.)))];
    assert_eq!(grip_at(point(px(5.), px(-3.)), &arrows, None), Some(Grip::Spacing(0)));
    assert_eq!(grip_at(point(px(2.), px(-6.)), &arrows, None), Some(Grip::Spacing(1)));
    assert_eq!(grip_at(point(px(50.), px(-30.)), &arrows, None), None);
    let sweep = [(Grip::Sweep, o, point(px(8.), px(0.)))];
    assert_eq!(grip_at(point(px(2.), px(0.)), &sweep, Some(o)), None, "the centre dot takes it");
    assert_eq!(grip_at(point(px(7.), px(0.)), &sweep, Some(o)), Some(Grip::Sweep));
    assert_eq!(grip_at(point(px(2.), px(0.)), &sweep, None), Some(Grip::Sweep));
}

#[test]
fn the_ring_count_menu_names_what_it_flips() {
    let (title, items) = menu("count");
    assert_eq!(title, "sketch.pattern.copies");
    assert!(items.contains(&("sketch.pattern.flipSweep", Pick::Flip)));
    assert_eq!(menu("countX").0, "sketch.pattern.spacing");
}
