use std::time::Duration;

use gpui::{Modifiers, MouseButton, PlatformInput, ScrollDelta, point, px};

use super::{Mouse, TipMotion};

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
fn other_contacts_never_release_the_tip_or_change_its_button() {
    let at = point(px(71.), px(92.));
    let end = point(px(137.), px(163.));
    for (buttons, button) in [(0, "Left"), (0x20, "Right"), (0x40, "Right")] {
        let mut mouse = Mouse::default();
        let mut tip =
            |index, position, action| mouse.tip(index, position, action, Modifiers::default(), Duration::ZERO);
        let down = tip(0, at, TipMotion::Down { changed: 0, buttons });
        assert_eq!(names(&down), ["move None".to_owned(), format!("down {button} 1")]);
        assert!(tip(0, at, TipMotion::Down { changed: 1, buttons: 0 }).is_empty());
        assert_eq!(names(&tip(0, end, TipMotion::Move)), [format!("move Some({button})")]);
        assert!(tip(0, end, TipMotion::Up { changed: 1 }).is_empty());
        let release = tip(0, end, TipMotion::Up { changed: 0 });
        assert_eq!(names(&release), [format!("move Some({button})"), format!("up {button} 1")]);
        assert!(matches!(&release[1], PlatformInput::MouseUp(event) if event.position == end));
        assert!(!mouse.held());
    }
}

#[test]
fn the_pen_can_land_after_a_finger_and_change_index_when_the_finger_lifts() {
    let at = point(px(116.), px(53.));
    let mut mouse = Mouse::default();
    let mut tip = |index, action| mouse.tip(index, at, action, Modifiers::default(), Duration::ZERO);
    let down = tip(1, TipMotion::Down { changed: 1, buttons: 0 });
    assert_eq!(names(&down), ["move None", "down Left 1"]);
    assert!(tip(1, TipMotion::Up { changed: 0 }).is_empty());
    assert_eq!(names(&tip(0, TipMotion::Move)), ["move Some(Left)"]);
    assert_eq!(names(&tip(0, TipMotion::Cancel)), ["move Some(Left)", "up Left 1"]);
    assert_eq!(names(&tip(0, TipMotion::Move)), ["move None"]);
    assert!(!mouse.held());
}

#[test]
fn a_pen_can_lift_before_the_finger_beside_it() {
    let at = point(px(116.), px(53.));
    let mut mouse = Mouse::default();
    let mut tip = |action| mouse.tip(1, at, action, Modifiers::default(), Duration::ZERO);
    assert_eq!(names(&tip(TipMotion::Down { changed: 1, buttons: 0 })), ["move None", "down Left 1"]);
    assert_eq!(names(&tip(TipMotion::Up { changed: 1 })), ["move Some(Left)", "up Left 1"]);
    assert!(!mouse.held());
}
