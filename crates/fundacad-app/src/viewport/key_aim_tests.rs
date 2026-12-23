use glam::Vec3;

use super::*;
use crate::viewport::studio::{DEFAULT_KEY_AZIMUTH, DEFAULT_KEY_ELEVATION};

#[test]
fn angles_read_back_the_direction_they_make() {
    let (az, el) = key_angles(Vec3::from_array(key_direction(DEFAULT_KEY_AZIMUTH, DEFAULT_KEY_ELEVATION)));
    assert!((az - DEFAULT_KEY_AZIMUTH).abs() < 1e-3 && (el - DEFAULT_KEY_ELEVATION).abs() < 1e-3);
    assert_eq!(key_angles(Vec3::Z), (0.0, 90.0));
}

#[test]
fn a_swing_past_half_a_turn_reads_the_short_way_round() {
    assert_eq!(fold(190.0), -170.0);
    assert_eq!(fold(-180.0), 180.0);
    assert_eq!(fold(45.0), 45.0);
}

#[test]
fn a_drag_turns_the_light_by_the_move_and_snaps_it() {
    let start = (0.0, 0.0);
    let (az, el) = aimed(start, Vec3::X, Vec3::new(1.0, 1.0, 0.0).normalize(), 5.0);
    assert!((az - 45.0).abs() < 1e-3 && el.abs() < 1e-3, "{az} {el}");
    let (az, _) = aimed(start, Vec3::X, Vec3::new(1.0, 0.03, 0.0).normalize(), 5.0);
    assert_eq!(az, 0.0);
    let (az, _) = aimed(start, Vec3::X, Vec3::new(1.0, 0.03, 0.0).normalize(), 0.0);
    assert!(az > 1.0);
}

#[test]
fn the_aim_point_is_on_the_near_side_or_the_outline_under_a_miss() {
    let hit = aim_point(Vec3::new(0.0, -10.0, 0.0), Vec3::Y, Vec3::ZERO, 2.0);
    assert!(hit.distance(Vec3::new(0.0, -2.0, 0.0)) < 1e-5);
    let miss = aim_point(Vec3::new(5.0, -10.0, 0.0), Vec3::Y, Vec3::ZERO, 2.0);
    assert!(miss.distance(Vec3::new(2.0, 0.0, 0.0)) < 1e-5);
}

#[gpui::test]
fn esc_puts_the_aimed_light_back_and_keeps_the_selection(app: &mut gpui::TestAppContext) {
    use crate::selection::Pick;
    use gpui::{Modifiers, MouseButton};
    let Some((_files, v, cx)) = crate::shell::test_app::open(app, None) else { return };
    let mut doc = crate::files::new_document();
    doc.insert(
        "features".into(),
        serde_json::json!([{"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0},
            {"id": "f2", "type": "move", "bodies": ["body1"], "dx": 7.0, "dy": -4.0, "dz": 3.0,
             "rx": 10.0, "ry": 20.0, "rz": 35.0}]),
    );
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    crate::shell::test_app::wait("the box", cx, |cx| v.read(cx).shows_model());
    let picked = vec![Pick::Body { body: "body1".into() }];
    cx.update(|window, cx| {
        crate::commands::run("render-tab-environment", window, cx);
        v.update(cx, |v, cx| {
            v.set_key((-20.0, 35.0), cx);
            v.set_selection(picked.clone(), cx);
            v.start_key_aim(cx);
        })
    });
    cx.run_until_parked();
    let sun = cx.read(|cx| v.read(cx).stalk().unwrap().2);
    let key = |cx: &gpui::VisualTestContext| {
        cx.read(|cx| {
            let s = v.read(cx).display().studio;
            (s.key_azimuth, s.key_elevation)
        })
    };
    let (from, to) = (point(px(sun.x), px(sun.y)), point(px(sun.x - 40.0), px(sun.y + 25.0)));
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert!(key(cx) != (-20.0, 35.0), "the drag swung the light");
    cx.simulate_keystrokes("escape");
    assert_eq!(key(cx), (-20.0, 35.0));
    cx.read(|cx| {
        assert!(!v.read(cx).key_aiming());
        assert_eq!(v.read(cx).selection().picks, picked);
    });
    cx.update(|_, cx| v.update(cx, |v, cx| v.begin_cube_pick("top", cx)));
    cx.simulate_keystrokes("escape");
    cx.read(|cx| {
        assert!(v.read(cx).cube_pick.is_none());
        assert_eq!(v.read(cx).selection().picks, picked);
    });
    cx.simulate_keystrokes("escape");
    assert!(cx.read(|cx| v.read(cx).selection().picks.is_empty()), "with neither armed Esc clears the selection");
}
