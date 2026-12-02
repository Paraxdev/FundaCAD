use gpui::{point, px};

use super::{dist_to_segment, menu, picked, scrubbed, Pick, Scrub, SCRUB_STEP_PX};

#[test]
fn a_scrub_waits_for_the_slop_then_steps_a_count_per_stretch() {
    let mut s = Scrub { name: "count", x0: 100., from: 6., moved: false };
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
    assert_eq!(count.iter().map(|(_, p)| *p).collect::<Vec<_>>(), [Pick::Spread, Pick::KeepStep, Pick::Flip]);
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
