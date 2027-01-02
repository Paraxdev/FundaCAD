use std::time::Duration;

use glam::Vec3;
use gpui::fingers::{Answer, Fingers};
use gpui::{
    point, px, Entity, Modifiers, Pixels, PlatformInput, Point, ScrollDelta, ScrollEvent, ScrollSource, TestAppContext,
    TouchDragEvent, TouchPhase, VisualTestContext,
};
use serde_json::{json, Value};

use super::{Nav, Viewport};
use crate::prefs::direct_edit::DirectEdit;
use crate::selection::Pick;
use crate::shell::test_app::{open, wait};

/// GPUI has no test job of its own, so the recognizer's own tests run here.
#[path = "../../../../third_party/gpui/gpui-pre/src/fingers_tests.rs"]
mod recognizer;

#[cfg(windows)]
#[path = "windows_finger_tests.rs"]
mod on_windows;

/// The recognizer of Android and Windows wired to a test window as its window wires it.
pub(crate) struct Hand {
    /// Whether the last press read as a finger's, when a text field asks for the keyboard.
    pub touched: bool,
    fingers: Fingers,
    now: Duration,
}

type Send<'a> = &'a mut dyn FnMut(PlatformInput) -> Answer;

impl Hand {
    pub fn new() -> Self {
        Self { touched: false, fingers: Fingers::default(), now: Duration::from_secs(100) }
    }

    fn act(&mut self, cx: &mut VisualTestContext, run: impl FnOnce(&mut Fingers, Duration, Send)) {
        cx.update(|window, cx| {
            run(&mut self.fingers, self.now, &mut |e| {
                if matches!(e, PlatformInput::MouseDown(_)) {
                    self.touched = gpui_kit::base::GlobalState::is_touch_press(cx);
                }
                Answer { claimed: window.dispatch_event(e, cx).default_prevented }
            })
        });
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        self.now += Duration::from_millis(16);
    }

    pub fn down(&mut self, cx: &mut VisualTestContext, id: u64, at: Point<Pixels>) {
        self.act(cx, |f, now, s| f.down(id, at, now, s));
    }

    pub fn moved(&mut self, cx: &mut VisualTestContext, moves: &[(u64, Point<Pixels>)]) {
        self.act(cx, |f, now, s| f.moved(moves, now, s));
    }

    pub fn up(&mut self, cx: &mut VisualTestContext, id: u64, at: Point<Pixels>) {
        self.act(cx, |f, now, s| f.up(id, at, now, s));
    }

    pub fn tap(&mut self, cx: &mut VisualTestContext, at: Point<Pixels>) {
        self.down(cx, 1, at);
        self.up(cx, 1, at);
    }

    /// A tap that stays down past a long press.
    pub fn rest(&mut self, cx: &mut VisualTestContext, at: Point<Pixels>) {
        self.now += Duration::from_secs(1);
        self.down(cx, 1, at);
        self.now += Duration::from_millis(600);
        self.up(cx, 1, at);
    }

    /// Down at `from` and along `by` in eight steps, still down.
    pub fn pull(&mut self, cx: &mut VisualTestContext, from: Point<Pixels>, by: Point<Pixels>) {
        self.now += Duration::from_secs(1);
        self.down(cx, 1, from);
        for i in 1..=8 {
            self.moved(cx, &[(1, from + by * (i as f32 / 8.))]);
        }
    }

    pub fn drag(&mut self, cx: &mut VisualTestContext, from: Point<Pixels>, by: Point<Pixels>) {
        self.pull(cx, from, by);
        self.up(cx, 1, from + by);
    }
}

#[path = "value_box_tests.rs"]
mod value_box;

fn settled(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    wait("built", cx, |cx| {
        let v = v.read(cx);
        v.shows_model() && !v.building()
    });
}

/// A slanted box off the origin.
fn show_box(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    let mut doc = crate::files::new_document();
    doc.insert(
        "features".into(),
        json!([{"id": "f1", "type": "box", "length": 30.0, "width": 24.0, "height": 20.0},
            {"id": "f2", "type": "move", "bodies": ["body1"], "dx": 7.0, "dy": -4.0, "dz": 3.0, "rz": 12.0, "rx": 4.0}]),
    );
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    settled(v, cx);
}

/// A spot well inside the box's top.
fn on_top(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Point<Pixels> {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let b = v.win.bounds;
        let on = |at: Point<Pixels>| {
            matches!(v.picks_ranked(at, v.edge_reach()),
                (Some(Pick::Face { normal, .. }), None) if Vec3::from(normal).dot(Vec3::Z) > 0.9)
        };
        let all: Vec<_> = (0..10_000)
            .map(|k| {
                b.origin + point(b.size.width * ((k % 100) as f32 / 100.), b.size.height * ((k / 100) as f32 / 100.))
            })
            .filter(|at| {
                [(-12., 0.), (12., 0.), (0., -12.), (0., 12.)].iter().all(|(x, y)| on(*at + point(px(*x), px(*y))))
            })
            .collect();
        all[all.len() / 2]
    })
}

fn camera(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> String {
    cx.update(|_, cx| format!("{:?}", v.read(cx).win.camera))
}

fn steps(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Vec<Value> {
    cx.update(|_, cx| v.read(cx).doc().unwrap()["features"].as_array().unwrap().clone())
}

/// A spot in the view clear of the body and of everything drawn over the view.
fn beside(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Point<Pixels> {
    let b = cx.update(|_, cx| v.read(cx).win.bounds);
    let mut free = |at: Point<Pixels>| {
        let bare = cx.update(|_, cx| {
            let v = v.read(cx);
            matches!(v.picks_ranked(at, v.edge_reach()), (None, None))
        });
        cx.simulate_mouse_move(at, None, Modifiers::none());
        let mut say = |phase| {
            let e = PlatformInput::TouchDrag(TouchDragEvent { phase, start_position: at, position: at });
            cx.update(|window, cx| window.dispatch_event(e, cx).default_prevented)
        };
        let claimed = say(TouchPhase::Started);
        say(TouchPhase::Cancelled);
        bare && claimed
    };
    let spots = (1..10).flat_map(|j| (1..10).map(move |i| (i as f32 / 10., j as f32 / 10.)));
    let mut spots = spots.map(|(x, y)| b.origin + point(b.size.width * x, b.size.height * y));
    spots.find(|at| free(*at)).expect("a bare spot")
}

fn orbiting(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| v.read(cx).nav.as_ref().is_some_and(|d| d.kind == Nav::Orbit))
}

fn boxing(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| v.read(cx).picking.area.is_some())
}

fn pushing(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| v.read(cx).push.as_ref().is_some_and(|p| !p.released))
}

#[gpui::test]
fn a_finger_orbits_right_after_a_key(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    show_box(&v, cx);
    let at = beside(&v, cx);
    let mut hand = Hand::new();
    for key in [None, Some("escape"), Some("f13")] {
        if let Some(key) = key {
            cx.simulate_keystrokes(key);
        }
        hand.pull(cx, at, point(px(80.), px(40.)));
        let is = (orbiting(&v, cx), boxing(&v, cx));
        hand.up(cx, 1, at + point(px(80.), px(40.)));
        assert_eq!(is, (true, false), "{key:?}");
    }
}

#[gpui::test]
fn a_finger_pushes_a_face_only_while_face_drags_are_on(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    show_box(&v, cx);
    let mut hand = Hand::new();
    let up = point(px(0.), px(-64.));
    for on in [true, false] {
        cx.update(|_, _| DirectEdit { face_drag: on, edge_drag: true }.put());
        let at = on_top(&v, cx);
        hand.pull(cx, at, up);
        assert_eq!((pushing(&v, cx), orbiting(&v, cx)), (on, !on), "face drags {on}");
        hand.up(cx, 1, at + up);
        settled(&v, cx);
    }
    let made = steps(&v, cx);
    assert_eq!((made.len(), made[2]["type"].as_str()), (3, Some("press-pull")));

    cx.update(|_, _| DirectEdit { face_drag: true, edge_drag: true }.put());
    let at = beside(&v, cx);
    hand.pull(cx, at, point(px(60.), px(30.)));
    assert!(orbiting(&v, cx) && !boxing(&v, cx));
    hand.up(cx, 1, at + point(px(60.), px(30.)));
}

#[gpui::test]
fn a_second_finger_leaves_a_push_alone_and_pans_from_an_orbit(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    show_box(&v, cx);
    let mut hand = Hand::new();
    let (by, beside) = (point(px(0.), px(-48.)), point(px(150.), px(20.)));

    cx.update(|_, _| DirectEdit { face_drag: true, edge_drag: true }.put());
    let (at, before) = (on_top(&v, cx), camera(&v, cx));
    hand.pull(cx, at, by);
    let value = |cx: &mut VisualTestContext| cx.update(|_, cx| v.read(cx).push.as_ref().unwrap().value);
    let held = value(cx);
    hand.down(cx, 2, at + beside);
    assert!(pushing(&v, cx));
    hand.moved(cx, &[(1, at + by * 2.), (2, at + beside * 2.)]);
    hand.up(cx, 2, at + beside * 2.);
    assert!(pushing(&v, cx) && value(cx) > held);
    assert_eq!(camera(&v, cx), before);
    hand.up(cx, 1, at + by * 2.);
    settled(&v, cx);
    assert_eq!(steps(&v, cx).len(), 3);

    cx.update(|_, _| DirectEdit { face_drag: false, edge_drag: true }.put());
    let at = on_top(&v, cx);
    hand.pull(cx, at, by);
    hand.down(cx, 2, at + beside);
    let panning = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let v = v.read(cx);
            (v.nav.is_some(), v.win.motion.scroll_held(&v.win.camera))
        })
    };
    assert_eq!(panning(cx), (false, false));
    let far = point(px(40.), px(30.));
    hand.moved(cx, &[(1, at + by + far), (2, at + beside + far)]);
    assert_eq!(panning(cx), (false, true));
}

#[gpui::test]
fn the_rail_claims_a_finger_only_with_tools_out_of_sight(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    show_box(&v, cx);
    let mut claims = |tall: f32| {
        cx.simulate_resize(gpui::size(px(1200.), px(tall)));
        cx.run_until_parked();
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        (0..40).any(|i| {
            let e = ScrollEvent {
                position: point(px(40.), px(tall * i as f32 / 40.)),
                delta: ScrollDelta::Pixels(point(px(0.), px(-1.))),
                touch_phase: TouchPhase::Started,
                source: ScrollSource::Touch,
                ..Default::default()
            };
            cx.update(|window, cx| window.dispatch_event(PlatformInput::Scroll(e), cx).default_prevented)
        })
    };
    assert_eq!((claims(420.), claims(2400.)), (true, false));
}

#[gpui::test]
fn a_finger_after_a_pen_turns_the_view_without_pulling_the_face(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    show_box(&v, cx);
    cx.update(|_, _| DirectEdit { face_drag: true, edge_drag: true }.put());
    let at = on_top(&v, cx);
    let by = point(px(0.), px(-64.));
    let mut hand = Hand::new();
    gpui::note_pointer(gpui::PointerKind::Pen);
    gpui::note_pointer(gpui::PointerKind::Touch);
    hand.pull(cx, at, by);
    assert!(orbiting(&v, cx));
    assert!(!pushing(&v, cx));
    hand.up(cx, 1, at + by);
    assert_eq!(steps(&v, cx).len(), 2);
    gpui::note_pointer(gpui::PointerKind::Mouse);
}

#[gpui::test]
fn a_finger_pulls_the_handle_of_a_picked_edge_into_a_fillet_and_the_view_stays(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    show_box(&v, cx);
    gpui::note_pointer(gpui::PointerKind::Touch);
    let mut hand = Hand::new();
    let edge = cx.update(|_, cx| {
        let v = v.read(cx);
        let b = v.win.bounds;
        let spots = (0..40_000).map(|k| {
            b.origin + point(b.size.width * ((k % 200) as f32 / 200.), b.size.height * ((k / 200) as f32 / 200.))
        });
        let on: Vec<_> = spots.filter(|at| v.picks_ranked(*at, v.edge_reach()).1.is_some()).collect();
        on.get(on.len() / 2).copied()
    });
    hand.tap(cx, edge.expect("an edge"));
    let (root, tip) = cx.update(|_, cx| {
        let v = v.read(cx);
        let t = v.blend_target().expect("the picked edge has a handle");
        let axis = v.handle_way(t.anchor, t.tangent).axis(crate::edgedrag::Treatment::Fillet);
        let (root, tip) = v.handle_px(t.anchor, axis).unwrap();
        let at = |p: glam::Vec2| v.win.bounds.origin + point(px(p.x), px(p.y));
        (at(root), at(tip))
    });
    let before = camera(&v, cx);
    let knob = root + (tip - root) * 0.8;
    hand.pull(cx, knob, tip - root);
    assert!(!orbiting(&v, cx));
    assert!(cx.update(|_, cx| v.read(cx).blend_held()));
    hand.up(cx, 1, knob + (tip - root));
    settled(&v, cx);
    assert_eq!(camera(&v, cx), before);
    let made = steps(&v, cx);
    assert_eq!((made.len(), made[2]["type"].as_str()), (3, Some("fillet")));
    gpui::note_pointer(gpui::PointerKind::Mouse);
}

#[gpui::test]
fn a_tapped_button_does_not_stay_hovered(app: &mut TestAppContext) {
    let Some((_files, _, cx)) = open(app, None) else { return };
    let at = cx.debug_bounds("rail:search").expect("search").center();
    cx.simulate_mouse_move(at, None, Modifiers::none());
    assert_eq!(cx.update(|window, _| window.mouse_position()), at);
    Hand::new().tap(cx, at);
    let left = cx.update(|window, _| window.mouse_position());
    assert!(left.x < px(0.) && left.y < px(0.), "{left:?}");
}

#[gpui::test]
fn no_gesture_leaves_the_pointer_behind_and_a_long_press_keeps_its_menu(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let gone = |cx: &mut VisualTestContext, what: &str| {
        let left = cx.update(|window, _| window.mouse_position());
        assert!(left.x < px(0.) && left.y < px(0.), "{what} {left:?}");
    };
    let at = cx.read(|cx| v.read(cx).win.bounds.center());
    let mut hand = Hand::new();
    hand.drag(cx, at, point(px(60.), px(0.)));
    gone(cx, "drag");
    let list = cx.debug_bounds("rail:search").expect("search").center();
    hand.drag(cx, list, point(px(0.), px(60.)));
    gone(cx, "swipe on the rail");
    hand.rest(cx, at);
    gone(cx, "long press");
    assert!(cx.read(crate::overlay::menu_open), "the menu stays after the finger is up");
    // A platform may report the last place inside the window with the exit.
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_event(gpui::MouseExitEvent { position: at, pressed_button: None, modifiers: Modifiers::none() });
    gone(cx, "exit");
    cx.simulate_resize(gpui::size(px(1200.), px(800.)));
    gone(cx, "resize");
}
