use std::time::Instant;

use gpui::{bounds, point, px, size, Bounds, Pixels, Point};

use super::{choose, Ask, Steady, MODEL_COST, REST};

const PANEL: (f32, f32) = (264., 300.);

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn part(x: f32, y: f32, w: f32, h: f32) -> (Bounds<Pixels>, f32) {
    (bounds(at(x, y), size(px(w), px(h))), 1.)
}

fn placed(avoid: &[(Bounds<Pixels>, f32)], now: Option<Point<Pixels>>) -> Point<Pixels> {
    choose(&Ask {
        panel: size(px(PANEL.0), px(PANEL.1)),
        from: at(340., 12.),
        to: at(1500., 860.),
        home: at(340., 200.),
        avoid,
        now,
    })
}

fn covers(p: Point<Pixels>, b: Bounds<Pixels>) -> bool {
    Bounds::new(p, size(px(PANEL.0), px(PANEL.1))).intersects(&b)
}

#[test]
fn it_stands_beside_the_pressed_tool_while_nothing_is_in_the_way() {
    assert_eq!(placed(&[], None), at(340., 200.));
    assert_eq!(placed(&[part(900., 300., 200., 200.)], None), at(340., 200.));
}

#[test]
fn it_leaves_the_picked_face_in_sight_and_goes_no_farther_than_it_has_to() {
    let face = part(400., 250., 500., 90.);
    let p = placed(&[face], None);
    assert!(!covers(p, face.0), "{p:?}");
    assert!(p.x < px(420.) && p.y >= px(340.), "below the face, still by the rail: {p:?}");

    let tall = part(360., 0., 500., 900.);
    let p = placed(&[tall], None);
    assert!(!covers(p, tall.0) && p.x >= px(860.), "{p:?}");
}

#[test]
fn a_face_over_the_whole_view_leaves_it_by_the_pressed_tool() {
    assert_eq!(placed(&[part(0., 0., 1600., 900.)], None), at(340., 200.));
}

#[test]
fn it_stays_where_it_is_until_something_comes_under_it() {
    let now = Some(at(700., 420.));
    assert_eq!(placed(&[part(400., 250., 100., 100.)], now), now.unwrap());
    let under = part(720., 440., 100., 100.);
    assert!(!covers(placed(&[under], now), under.0));
}

#[test]
fn what_costs_more_is_covered_last() {
    let (light, mut heavy) = (part(300., 0., 580., 900.), part(880., 0., 700., 900.));
    heavy.1 = 4.;
    assert!(placed(&[light, heavy], None).x < px(620.));
    let (mut light, heavy) = (light, part(880., 0., 700., 900.));
    light.1 = 4.;
    assert!(placed(&[light, heavy], None).x >= px(880.));
}

#[test]
fn a_stage_smaller_than_the_card_keeps_its_top_left_corner_in_view() {
    let p = choose(&Ask {
        panel: size(px(264.), px(300.)),
        from: at(12., 12.),
        to: at(180., 110.),
        home: at(340., 200.),
        avoid: &[part(50., 50., 40., 40.)],
        now: None,
    });
    assert_eq!(p, at(12., 12.));
}

#[test]
fn a_little_more_or_less_cover_does_not_make_it_jump() {
    let whole = |x: f32| [part(x, 0., 1500., 900.)];
    let now = Some(at(900., 300.));
    for x in [320., 330., 345., 360.] {
        assert_eq!(placed(&whole(x), now), now.unwrap(), "{x}");
    }
}

#[test]
fn a_thin_edge_under_it_is_reason_enough_to_move() {
    let edge = part(460., 210., 0., 280.);
    assert!(!covers(placed(&[edge], None), edge.0));
    assert!(!covers(placed(&[edge], Some(at(340., 200.))), edge.0));
}

#[test]
fn it_leaves_the_part_in_sight_when_there_is_room_but_never_for_a_picked_face() {
    let mut body = part(340., 100., 700., 700.);
    body.1 = MODEL_COST;
    assert!(!covers(placed(&[body], None), body.0));
    let picked = part(1052., 0., 500., 900.);
    assert!(!covers(placed(&[body, picked], None), picked.0));
    body.0 = bounds(at(0., 0.), size(px(1600.), px(900.)));
    assert_eq!(placed(&[body], None), at(340., 200.), "nowhere is free, so it stays by the pressed tool");
}

#[test]
fn a_moving_view_holds_it_until_the_view_rests() {
    let s = Steady::default();
    let t = Instant::now();
    let seen = |x: f32| vec![part(x, 0., 10., 10.).0];
    assert!(s.rest(seen(0.), t) && s.rest(seen(1.), t + REST / 2), "a tool that just started may place its card");
    assert!(!s.rest(seen(2.), t + REST * 2));
    assert!(!s.rest(seen(3.), t + REST * 3));
    assert!(!s.rest(seen(3.), t + REST * 7 / 2));
    assert!(s.rest(seen(3.), t + REST * 4));
}
