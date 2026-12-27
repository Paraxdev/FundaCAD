use std::time::Duration;

use gpui::{Modifiers, MouseButton, PlatformInput, ScrollDelta, point, px};

use super::Mouse;

fn names(events: &[PlatformInput]) -> Vec<String> {
    events
        .iter()
        .map(|e| match e {
            PlatformInput::MouseMove(e) => format!("move {:?}", e.pressed_button),
            PlatformInput::MouseDown(e) => format!("down {:?} {}", e.button, e.click_count),
            PlatformInput::MouseUp(e) => format!("up {:?} {}", e.button, e.click_count),
            _ => "other".into(),
        })
        .collect()
}

#[test]
fn a_change_of_buttons_is_a_press_and_a_release() {
    let mut m = Mouse::default();
    let at = point(px(10.), px(20.));
    let ms = Duration::from_millis;
    assert_eq!(names(&m.at(at, 0, Modifiers::default(), ms(0))), ["move None"]);
    assert_eq!(names(&m.at(at, 1, Modifiers::default(), ms(10))), ["move None", "down Left 1"]);
    assert!(m.held());
    assert_eq!(names(&m.at(at, 1, Modifiers::default(), ms(20))), ["move Some(Left)"]);
    assert_eq!(names(&m.at(at, 0, Modifiers::default(), ms(30))), ["move Some(Left)", "up Left 1"]);
    assert_eq!(names(&m.at(at, 1, Modifiers::default(), ms(90))), ["move None", "down Left 2"]);
}

#[test]
fn the_right_and_the_middle_button_keep_their_names() {
    let mut m = Mouse::default();
    let at = point(px(0.), px(0.));
    let down = m.at(at, 2 | 4, Modifiers::default(), Duration::ZERO);
    let pressed: Vec<_> =
        down.iter().filter_map(|e| if let PlatformInput::MouseDown(e) = e { Some(e.button) } else { None }).collect();
    assert_eq!(pressed, [MouseButton::Right, MouseButton::Middle]);
}

#[test]
fn a_wheel_turn_counts_in_lines() {
    let PlatformInput::Scroll(e) = Mouse::default().wheel(point(px(0.), px(0.)), 0., 1., Modifiers::default()) else {
        panic!("a scroll")
    };
    assert!(matches!(e.delta, ScrollDelta::Lines(d) if d.y == 1. && d.x == 0.));
}

#[test]
fn a_tip_drag_keeps_its_button_until_lift() {
    let at = point(px(7.), px(9.));
    for (bit, button) in [(1, "Left"), (2, "Right")] {
        let mut m = Mouse::default();
        m.at(at, bit, Modifiers::default(), Duration::ZERO);
        assert_eq!(names(&m.tip_move(at, Modifiers::default())), [format!("move Some({button})")]);
        m.at(at, 0, Modifiers::default(), Duration::from_secs(1));
        assert_eq!(names(&m.tip_move(at, Modifiers::default())), ["move None"]);
    }
}
