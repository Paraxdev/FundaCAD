use std::time::Duration;

use gpui::{Modifiers, Pixels, PlatformInput, Point, ScrollDelta, point, px};

use crate::mouse::{Mouse, PadMotion};

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn run(steps: &[(PadMotion, &[Point<Pixels>])]) -> Vec<String> {
    let mut mouse = Mouse::default();
    let mut said = Vec::new();
    for (motion, fingers) in steps {
        for event in mouse.pad(*motion, fingers, Modifiers::default(), Duration::ZERO) {
            said.push(match event {
                PlatformInput::MouseMove(e) => format!("move {:?}", e.position.x),
                PlatformInput::MouseDown(e) => format!("down {:?}", e.button),
                PlatformInput::MouseUp(e) => format!("up {:?}", e.button),
                PlatformInput::Scroll(e) => {
                    let ScrollDelta::Pixels(d) = e.delta else { panic!("pixels") };
                    format!("scroll {:?} at {:?} by {:?} {:?}", e.touch_phase, e.position.x, d.x, d.y)
                }
                PlatformInput::Pinch(e) => format!("pinch {:?} at {:?} by {}", e.phase, e.position.x, e.delta),
                _ => "other".into(),
            });
        }
    }
    assert!(!mouse.on_pad() && !mouse.held());
    said
}

#[test]
fn a_swipe_of_two_fingers_scrolls_and_presses_nothing() {
    let steps: [(PadMotion, &[_]); 5] = [
        (PadMotion::Down, &[at(100., 50.)]),
        (PadMotion::Move, &[at(100., 54.)]),
        (PadMotion::Move, &[at(100., 70.)]),
        (PadMotion::Move, &[at(97., 90.)]),
        (PadMotion::Up, &[at(97., 90.)]),
    ];
    assert_eq!(
        run(&steps),
        [
            "move 100px",
            "scroll Started at 100px by 0px 0px",
            "scroll Moved at 100px by 0px 20px",
            "scroll Moved at 100px by -3px 20px",
            "scroll Ended at 100px by 0px 0px",
        ]
    );
}

#[test]
fn a_pinch_zooms_where_the_pointer_is() {
    let (near, far) = ([at(50., 0.), at(150., 0.)], [at(25., 0.), at(175., 0.)]);
    let steps: [(PadMotion, &[_]); 6] = [
        (PadMotion::Down, &near[..1]),
        (PadMotion::Move, &near),
        (PadMotion::Move, &far),
        (PadMotion::Move, &far),
        (PadMotion::Move, &far[..1]),
        (PadMotion::Up, &far[..1]),
    ];
    assert_eq!(
        run(&steps),
        ["move 50px", "pinch Started at 50px by 0", "pinch Moved at 50px by 0.5", "pinch Ended at 50px by 0"]
    );
}

#[test]
fn a_tap_without_a_button_still_clicks_and_a_cancelled_one_does_not() {
    let down: (PadMotion, &[_]) = (PadMotion::Down, &[at(10., 20.)]);
    assert_eq!(
        run(&[down, (PadMotion::Up, &[at(11., 20.)])]),
        ["move 10px", "move 10px", "down Left", "move 10px", "up Left"]
    );
    assert_eq!(run(&[down, (PadMotion::Cancel, &[at(11., 20.)])]), ["move 10px"]);
}
