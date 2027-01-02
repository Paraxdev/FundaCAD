use std::time::Duration;

use gpui::{point, px, Pixels, PlatformInput, Point, ScrollDelta, TouchPhase};

use super::{Answer, Fingers};

/// What is under the finger: a view that takes drags, a list that scrolls up and down, or plain content.
#[derive(Clone, Copy, PartialEq)]
enum Under {
    View,
    List,
    Plain,
}

struct Screen {
    fingers: Fingers,
    under: Under,
    /// A tool holds the drag on the view, so it does not give the finger up.
    tool: bool,
    /// The list goes on after the finger left.
    glides: bool,
    log: Vec<String>,
}

fn at(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

fn ms(t: u64) -> Duration {
    Duration::from_millis(t)
}

impl Screen {
    fn new(under: Under) -> Self {
        Self { fingers: Fingers::default(), under, tool: false, glides: false, log: Vec::new() }
    }

    fn act(&mut self, f: impl FnOnce(&mut Fingers, &mut dyn FnMut(PlatformInput) -> Answer)) -> Vec<String> {
        let (under, tool, glides, log) = (self.under, self.tool, self.glides, &mut self.log);
        f(&mut self.fingers, &mut |e| {
            let (line, claimed) = match e {
                PlatformInput::MouseMove(e) => {
                    let held = if e.pressed_button.is_some() { "drag" } else { "hover" };
                    (format!("{held} {} {}", e.position.x.as_f32(), e.position.y.as_f32()), false)
                }
                PlatformInput::MouseDown(e) => (format!("down {:?} {}", e.button, e.click_count), false),
                PlatformInput::MouseUp(e) => (format!("up {:?}", e.button), false),
                PlatformInput::MouseExited(_) => ("gone".into(), false),
                PlatformInput::TouchDrag(e) => {
                    let claimed = under == Under::View && !(tool && e.phase == TouchPhase::Moved);
                    (format!("take {:?}", e.phase), claimed)
                }
                PlatformInput::LongPress(e) => (format!("long {:?}", e.phase), false),
                PlatformInput::Touch(e) => (format!("raw {:?}", e.phase), glides && e.phase == TouchPhase::Started),
                PlatformInput::Pinch(e) => (format!("pinch {:?} {:.2}", e.phase, e.delta), false),
                PlatformInput::Scroll(e) => {
                    let ScrollDelta::Pixels(d) = e.delta else { panic!("a finger scrolls in pixels") };
                    let (x, y) = (d.x.as_f32(), d.y.as_f32());
                    let kind = if e.modifiers.shift { "turn" } else { "scroll" };
                    (format!("{kind} {:?} {x} {y}", e.touch_phase), under == Under::List && y != 0.)
                }
                _ => panic!("no such event from a finger"),
            };
            log.push(line);
            Answer { claimed }
        });
        std::mem::take(&mut self.log)
    }

    fn down(&mut self, id: u64, p: Point<Pixels>, t: u64) -> Vec<String> {
        self.act(|f, s| f.down(id, p, ms(t), s))
    }

    fn moved(&mut self, moves: &[(u64, Point<Pixels>)], t: u64) -> Vec<String> {
        self.act(|f, s| f.moved(moves, ms(t), s))
    }

    fn up(&mut self, id: u64, p: Point<Pixels>, t: u64) -> Vec<String> {
        self.act(|f, s| f.up(id, p, ms(t), s))
    }
}

#[test]
fn a_tap_is_a_click_with_a_hover_before_and_none_after() {
    let mut s = Screen::new(Under::Plain);
    assert!(s.down(1, at(10., 10.), 0).is_empty());
    assert!(s.moved(&[(1, at(13., 12.))], 20).is_empty());
    assert_eq!(
        s.up(1, at(13., 12.), 60),
        ["take Started", "take Cancelled", "hover 10 10", "down Left 1", "up Left", "gone"]
    );
    s.down(1, at(12., 10.), 150);
    assert_eq!(s.up(1, at(12., 10.), 200)[3], "down Left 2");
    s.down(1, at(12., 10.), 2000);
    assert_eq!(s.up(1, at(12., 10.), 2050)[3], "down Left 1");
}

#[test]
fn a_finger_on_the_view_drags_with_the_left_button() {
    let mut s = Screen::new(Under::View);
    s.down(1, at(100., 100.), 0);
    assert_eq!(s.moved(&[(1, at(120., 100.))], 16), ["take Started", "hover 100 100", "down Left 1", "drag 120 100"]);
    assert_eq!(s.moved(&[(1, at(130., 100.))], 32), ["take Moved", "drag 130 100"]);
    assert_eq!(s.up(1, at(130., 100.), 48), ["take Moved", "drag 130 100", "up Left", "take Ended", "gone"]);
}

#[test]
fn a_finger_on_a_list_scrolls_it_and_sideways_it_drags() {
    let mut s = Screen::new(Under::List);
    s.down(1, at(50., 100.), 0);
    let start = s.moved(&[(1, at(51., 80.))], 16);
    assert_eq!(start, ["take Started", "scroll Started 0 -1", "scroll Ended 0 0", "raw Started", "raw Moved"]);
    assert_eq!(s.moved(&[(1, at(51., 60.))], 32), ["raw Moved"]);
    assert_eq!(s.up(1, at(51., 60.), 48), ["raw Moved", "raw Ended", "gone"]);

    let mut s = Screen::new(Under::List);
    s.down(1, at(50., 100.), 0);
    let start = s.moved(&[(1, at(80., 101.))], 16);
    assert_eq!(start[3..], ["hover 50 100", "down Left 1", "drag 80 101"]);
}

#[test]
fn a_finger_on_a_gliding_list_stops_it_without_a_click() {
    let mut s = Screen::new(Under::List);
    s.down(1, at(50., 100.), 0);
    s.moved(&[(1, at(50., 60.))], 16);
    s.up(1, at(50., 40.), 32);
    s.glides = true;
    assert_eq!(s.down(1, at(50., 100.), 300), ["raw Started"]);
    assert_eq!(s.up(1, at(50., 100.), 350), ["raw Ended", "gone"]);
    assert!(s.down(1, at(50., 100.), 600).is_empty());
    s.moved(&[(1, at(50., 60.))], 616);
    s.up(1, at(50., 40.), 700);
    s.glides = false;
    s.down(1, at(50., 100.), 900);
    assert_eq!(s.up(1, at(50., 100.), 950)[3], "down Left 1");
}

#[test]
fn a_still_finger_is_the_right_button_once() {
    let mut s = Screen::new(Under::View);
    s.down(1, at(30., 30.), 0);
    assert_eq!(s.fingers.due(ms(100)), Some(ms(350)));
    assert!(s.act(|f, send| f.tick(ms(200), send)).is_empty());
    let long = s.act(|f, send| f.tick(ms(450), send));
    assert_eq!(long, ["long Started", "hover 30 30", "down Right 1", "up Right", "gone"]);
    assert_eq!(s.fingers.due(ms(460)), None);
    assert!(s.moved(&[(1, at(90., 30.))], 500).is_empty());
    assert!(s.up(1, at(90., 30.), 520).is_empty());
    s.down(1, at(30., 30.), 900);
    assert_eq!(s.up(1, at(30., 30.), 950).len(), 6);
}

#[test]
fn two_fingers_pan_and_pinch_and_never_click() {
    let mut s = Screen::new(Under::View);
    s.down(1, at(100., 100.), 0);
    assert!(s.down(2, at(200., 100.), 30).is_empty());
    let pan = s.moved(&[(1, at(100., 120.)), (2, at(200., 120.))], 46);
    assert_eq!(pan, ["scroll Started 0 0", "scroll Moved 0 20"]);
    let zoom = s.moved(&[(1, at(75., 120.)), (2, at(225., 120.))], 62);
    assert_eq!(zoom, ["pinch Started 0.00", "pinch Moved 0.50"]);
    assert_eq!(s.up(2, at(225., 120.), 80), ["scroll Ended 0 0", "pinch Ended 0.00", "gone"]);
    assert!(s.moved(&[(1, at(10., 10.))], 96).is_empty());
    assert!(s.up(1, at(10., 10.), 110).is_empty());
}

#[test]
fn three_fingers_turn_the_view_and_a_fourth_stops_it() {
    let mut s = Screen::new(Under::View);
    s.down(1, at(100., 100.), 0);
    s.down(2, at(200., 100.), 20);
    s.moved(&[(1, at(100., 120.)), (2, at(200., 120.))], 30);
    assert_eq!(s.down(3, at(300., 150.), 40), ["scroll Ended 0 0", "gone"]);
    assert!(s.moved(&[(3, at(312., 150.))], 50).is_empty(), "a wobble turns nothing");
    let turn = s.moved(&[(1, at(118., 126.)), (2, at(218., 126.)), (3, at(318., 150.))], 60);
    assert_eq!(turn, ["turn Started 0 0", "turn Moved 18 4"]);
    assert_eq!(s.down(4, at(400., 150.), 70), ["turn Ended 0 0", "gone"]);
    assert!(s.moved(&[(1, at(10., 10.))], 80).is_empty());
    for id in 1..=4 {
        assert!(s.up(id, at(10., 10.), 90).is_empty());
    }
}

#[test]
fn a_second_finger_takes_the_view_from_the_first() {
    let mut s = Screen::new(Under::View);
    s.down(1, at(100., 100.), 0);
    s.moved(&[(1, at(140., 100.))], 16);
    assert_eq!(s.down(2, at(240., 100.), 40), ["take Moved", "raw Cancelled", "up Left", "take Cancelled", "gone"]);
    assert_eq!(s.moved(&[(1, at(140., 130.)), (2, at(240., 130.))], 56).len(), 2);
}

#[test]
fn a_second_finger_leaves_a_tools_drag_alone() {
    for (under, asked) in [(Under::View, vec!["take Moved"]), (Under::Plain, vec![])] {
        let mut s = Screen::new(under);
        s.tool = true;
        s.down(1, at(100., 100.), 0);
        s.moved(&[(1, at(140., 100.))], 16);
        assert_eq!(s.down(2, at(240., 100.), 40), asked);
        let both = s.moved(&[(1, at(140., 130.)), (2, at(240., 190.))], 56);
        assert_eq!(both.last().unwrap(), "drag 140 130");
        assert!(!both.iter().any(|l| l.starts_with("scroll") || l.starts_with("pinch")));
        assert!(!s.up(2, at(240., 190.), 60).contains(&"up Left".into()));
        assert_eq!(s.moved(&[(1, at(150., 135.))], 72).last().unwrap(), "drag 150 135");
        assert!(s.up(1, at(150., 135.), 90).contains(&"up Left".into()));
        assert!(s.down(1, at(100., 100.), 2000).is_empty());
        assert_eq!(s.up(1, at(100., 100.), 2050)[3], "down Left 1");
    }
}

#[test]
fn a_cancelled_finger_leaves_no_button_held() {
    let mut s = Screen::new(Under::Plain);
    s.down(1, at(100., 100.), 0);
    s.moved(&[(1, at(140., 100.))], 16);
    assert_eq!(s.act(|f, send| f.cancel(ms(20), send)), ["raw Cancelled", "up Left", "gone"]);
    s.down(1, at(100., 100.), 100);
    assert_eq!(s.up(1, at(100., 100.), 120).len(), 6);
}

#[test]
fn an_ignored_palm_cannot_tap_or_finish_another_fingers_gesture() {
    let mut s = Screen::new(Under::View);
    s.down(3, at(135., 89.), 10);
    assert!(s.up(4, at(280., 215.), 40).is_empty());
    assert!(s.fingers.tracks(3));
    assert_eq!(s.moved(&[(3, at(151., 132.))], 70), ["take Started", "hover 135 89", "down Left 1", "drag 151 132"]);
    assert!(s.up(5, at(239., 168.), 90).is_empty());
    assert!(s.up(3, at(154., 145.), 100).contains(&"up Left".into()));
    assert!(!s.fingers.touching());
}
