use glam::DVec2;

use super::key_cursor::{coarse_step, fine_step, hit_at, snap_ring, step_coord, KeyWalk};
use super::point_entry::Field;
use super::snap::{Cand, Kind, Snap};
use super::Tool;

fn editor(tool: Tool) -> super::Editor {
    let mut d = serde_json::json!({"features": []}).as_object().cloned().unwrap();
    super::add_sketch(&mut d, serde_json::json!("XY")).unwrap();
    let mut e = super::Editor::open(&d, "sketch1").unwrap();
    e.entities = vec![serde_json::json!({"id": "l0", "type": "line", "x1": 15.0, "y1": -5.0, "x2": 40.0, "y2": 10.0})];
    e.resolve(false);
    e.set_tool(tool);
    // 10 px per mm puts the lattice at 5 mm.
    e.hover(DVec2::new(7.3, 2.1), 10.);
    e
}

fn at(e: &mut super::Editor, x: f64, y: f64) {
    e.cursor = Some(Snap::free(DVec2::new(x, y)));
}

fn cur(e: &super::Editor) -> (DVec2, Kind) {
    let c = e.cursor.as_ref().unwrap();
    (c.p, c.kind)
}

fn cand(x: f64, y: f64, priority: u8) -> Cand {
    Cand { p: DVec2::new(x, y), kind: Kind::Endpoint, priority, ..Default::default() }
}

#[test]
fn a_step_lands_on_the_next_lattice_line_and_moves_a_whole_step_from_one() {
    assert_eq!(step_coord(3.7, 2., 1.), 4.);
    assert_eq!(step_coord(4., 2., 1.), 6.);
    assert_eq!(step_coord(3.7, 2., -1.), 2.);
    assert_eq!(step_coord(-3.7, 2., -1.), -4.);
    assert_eq!(step_coord(0.2, 0.1, 1.), 0.3);
    assert_eq!(step_coord(0., 2.5, -1.), -2.5);
}

#[test]
fn shift_steps_a_fifth_no_finer_than_the_snap_floor_and_alt_five_times() {
    assert_eq!((fine_step(10.), coarse_step(10.)), (2., 50.));
    assert_eq!((fine_step(0.02), coarse_step(0.02)), (0.01, 0.1));
}

#[test]
fn the_hit_is_the_highest_priority_candidate_within_a_micron() {
    let cs = [cand(3.2, -1.1, 80), cand(3.2005, -1.1, 100), cand(3.2, -1.1, 90), cand(3.21, -1.1, 110)];
    assert_eq!(hit_at(DVec2::new(3.2, -1.1), &cs), Some(&cs[1]));
    assert_eq!(hit_at(DVec2::new(3.2, -1.1), &cs[..1]), Some(&cs[0]));
    assert_eq!(hit_at(DVec2::new(3.2, -1.1), &[]), None);
    assert_eq!(hit_at(DVec2::new(3.1, -1.1), &cs), None);
}

#[test]
fn the_ring_is_nearest_first_one_per_spot_without_the_start_or_skipped_points() {
    let from = DVec2::new(1.5, -2.);
    let cs = [
        cand(9., 4., 100),
        cand(1.5, -2., 100),
        cand(3., -1., 80),
        cand(3.0004, -1., 100),
        cand(-4., 6., 90),
        cand(2., 7.5, 100),
    ];
    let ps = |v: Vec<Cand>| v.into_iter().map(|c| (c.p, c.priority)).collect::<Vec<_>>();
    assert_eq!(
        ps(snap_ring(from, &cs, &[], 16)),
        vec![
            (DVec2::new(3.0004, -1.), 100),
            (DVec2::new(2., 7.5), 100),
            (DVec2::new(9., 4.), 100),
            (DVec2::new(-4., 6.), 90)
        ]
    );
    assert_eq!(
        ps(snap_ring(from, &cs, &[DVec2::new(2., 7.5)], 2)),
        vec![(DVec2::new(3.0004, -1.), 100), (DVec2::new(9., 4.), 100)]
    );
    assert_eq!(ps(snap_ring(from, &cs[1..2], &[], 16)), vec![]);
}

#[test]
fn arrows_step_one_axis_up_and_right_plus_shift_finer_alt_coarser() {
    let mut e = editor(Tool::Line);
    at(&mut e, 7.3, 2.1);
    assert!(e.arrow_key(Field::X, 1., false, false));
    assert_eq!(cur(&e), (DVec2::new(10., 2.1), Kind::Free));
    assert!(e.arrow_key(Field::Y, 1., false, false));
    assert_eq!(cur(&e).0, DVec2::new(10., 5.));
    assert!(e.arrow_key(Field::X, -1., true, true));
    assert_eq!(cur(&e).0, DVec2::new(9., 5.));
    assert!(e.arrow_key(Field::Y, -1., false, true));
    assert_eq!(cur(&e).0, DVec2::new(9., 0.));
    assert_eq!(e.key_walk, KeyWalk { engaged: true, ring: None });
}

#[test]
fn arrows_are_only_the_draw_tools_and_not_once_a_box_has_typing() {
    let mut e = editor(Tool::Arc);
    at(&mut e, 7.3, 2.1);
    assert!(!e.arrow_key(Field::X, 1., false, false));
    assert_eq!(cur(&e).0, DVec2::new(7.3, 2.1));
    let mut e = editor(Tool::Circle);
    at(&mut e, 7.3, 2.1);
    e.open_point(crate::prefs::units::Unit::Mm, '.');
    assert!(e.arrow_key(Field::X, 1., false, false));
    e.point_key("4", Some("4"), (1., 1.), '.');
    assert!(!e.arrow_key(Field::X, 1., false, false));
    assert_eq!(cur(&e).0, DVec2::new(10., 2.1));
}

#[test]
fn an_arrow_carries_the_snap_it_lands_on_and_none_one_lattice_line_short() {
    let mut e = editor(Tool::Line);
    at(&mut e, 15., -12.3);
    e.arrow_key(Field::Y, 1., false, false);
    assert_eq!(cur(&e), (DVec2::new(15., -10.), Kind::Free));
    e.arrow_key(Field::Y, 1., false, false);
    assert_eq!(cur(&e), (DVec2::new(15., -5.), Kind::Endpoint));
    assert!(e.cursor.as_ref().unwrap().r.is_some());
}

#[test]
fn an_arrow_stops_at_1_km_and_walks_back_in_from_past_it() {
    let mut e = editor(Tool::Rectangle);
    at(&mut e, 999_998., 3.1);
    assert!(e.arrow_key(Field::X, 1., false, false));
    assert_eq!(cur(&e).0, DVec2::new(1_000_000., 3.1));
    assert!(e.notice.is_none());
    assert!(e.arrow_key(Field::X, 1., false, false));
    assert_eq!(cur(&e).0, DVec2::new(1_000_000., 3.1));
    assert!(e.notice.take().is_some());
    at(&mut e, -1_000_007., 3.1);
    assert!(e.arrow_key(Field::X, 1., false, false));
    assert_eq!(cur(&e).0, DVec2::new(-1_000_005., 3.1));
    assert_eq!(e.place_by_enter(), None);
    assert!(e.notice.is_some());
    assert!(e.clicks.is_empty());
}

#[test]
fn tab_walks_the_snaps_nearest_first_back_to_the_start_and_shift_walks_back() {
    let mut e = editor(Tool::Line);
    assert!(!e.tab_key(false));
    at(&mut e, 20., -1.);
    e.arrow_key(Field::Y, 1., false, false);
    let mut stops = Vec::new();
    for _ in 0..5 {
        assert!(e.tab_key(false));
        stops.push(cur(&e));
    }
    assert_eq!(
        stops,
        vec![
            (DVec2::new(15., -5.), Kind::Endpoint),
            (DVec2::new(27.5, 2.5), Kind::Midpoint),
            (DVec2::ZERO, Kind::Center),
            (DVec2::new(40., 10.), Kind::Endpoint),
            (DVec2::new(20., 0.), Kind::Free),
        ]
    );
    assert!(e.tab_key(true));
    assert_eq!(cur(&e).0, DVec2::new(40., 10.));
    assert!(e.tab_key(true));
    assert_eq!(cur(&e).0, DVec2::ZERO);
    e.hover(DVec2::new(7.3, 2.1), 10.);
    assert!(!e.tab_key(false));
}

#[test]
fn enter_places_the_walked_snap_and_the_next_walk_skips_the_placed_point() {
    let mut e = editor(Tool::Line);
    at(&mut e, 20., -1.);
    e.arrow_key(Field::Y, 1., false, false);
    e.tab_key(false);
    assert_eq!(e.place_by_enter(), None);
    assert_eq!(
        e.clicks.iter().map(|c| (c.p, c.kind)).collect::<Vec<_>>(),
        vec![(DVec2::new(15., -5.), Kind::Endpoint)]
    );
    assert_eq!(e.key_walk, KeyWalk::default());
    assert!(!e.tab_key(false));
    e.arrow_key(Field::X, 1., false, false);
    e.tab_key(false);
    assert_eq!(cur(&e).0, DVec2::new(27.5, 2.5));
    assert!(e.place_by_enter().is_some());
    let l = e.entities.last().unwrap();
    assert_eq!(["x1", "y1", "x2", "y2"].map(|k| l[k].as_f64().unwrap()), [15., -5., 27.5, 2.5]);
}

#[test]
fn at_in_an_untouched_size_box_opens_x_and_y_with_single_keys_off_and_only_with_a_point_placed() {
    use super::point_entry::box_opener;
    let mut e = editor(Tool::Rectangle);
    at(&mut e, 6.2, -3.4);
    e.place_by_enter();
    e.hover(DVec2::new(13.7, 4.9), 10.);
    assert_eq!(e.dims_key("@", Some("@"), false, 1.), None);
    let opens = [(true, false), (false, false), (true, true)].map(|(f, s)| box_opener("@", Some("@"), s, f));
    assert_eq!(opens, [true, false, true]);
    assert_eq!([box_opener("7", Some("7"), false, true), box_opener("enter", None, false, false)], [false, true]);
    assert_eq!(e.dims_key("4", Some("4"), false, 1.), Some(None));
    assert_eq!(e.dims_key("@", Some("@"), false, 1.), Some(None));
}

#[test]
fn a_held_enter_is_swallowed_in_the_draw_tools_and_places_nothing() {
    let mut e = editor(Tool::Circle);
    at(&mut e, 6.2, -3.4);
    e.open_point(crate::prefs::units::Unit::Mm, '.');
    let m = super::key_cursor::Mods::default();
    assert_eq!(e.cursor_key("enter", true, m, false), Some(None));
    assert!(e.point_box.is_some() && e.clicks.is_empty());
    assert_eq!(e.cursor_key("enter", false, m, false), None);
    let meta = super::key_cursor::Mods { meta: true, ..m };
    assert_eq!(e.cursor_key("enter", true, meta, false), None);
    let mut e = editor(Tool::Arc);
    assert_eq!(e.cursor_key("enter", true, m, false), None);
}

#[test]
fn after_an_undo_tab_drops_its_walk_and_walks_the_snaps_that_are_left() {
    let mut e = editor(Tool::Line);
    at(&mut e, 20., -1.);
    e.arrow_key(Field::Y, 1., false, false);
    assert!(e.tab_key(false));
    assert_eq!(cur(&e), (DVec2::new(15., -5.), Kind::Endpoint));
    e.entities.clear();
    e.resolve(false);
    e.history_moved();
    assert_eq!(e.key_walk, KeyWalk { engaged: true, ring: None });
    assert_eq!(cur(&e), (DVec2::new(15., -5.), Kind::Free));
    assert!(e.tab_key(false));
    assert_eq!(cur(&e), (DVec2::ZERO, Kind::Center));
}

#[test]
fn a_press_ends_the_key_walk_even_where_the_plane_declines_it() {
    let mut e = editor(Tool::Line);
    at(&mut e, 20., -1.);
    e.arrow_key(Field::Y, 1., false, false);
    assert!(e.key_walk.engaged);
    e.pointer_pressed();
    assert_eq!(e.key_walk, KeyWalk::default());
}

#[test]
fn edge_on_the_arrows_and_tab_are_left_to_the_view_and_enter_says_why_placing_nothing() {
    let mut e = editor(Tool::Line);
    let m = super::key_cursor::Mods::default();
    at(&mut e, 7.3, 2.1);
    assert_eq!(e.cursor_key("right", false, m, true), None);
    assert_eq!(e.cursor_key("right", false, m, false), Some(None));
    assert_eq!(e.cursor_key("tab", false, m, true), None);
    assert_eq!(e.cursor_key("enter", false, m, true), Some(None));
    assert!(e.notice.take().is_some() && e.clicks.is_empty());
    let shift = super::key_cursor::Mods { shift: true, ..m };
    assert_eq!(e.cursor_key("enter", false, shift, false), None);
    assert_eq!(e.cursor_key("enter", false, m, false), Some(None));
    assert_eq!(e.clicks.iter().map(|c| c.p).collect::<Vec<_>>(), vec![DVec2::new(10., 2.1)]);
}
