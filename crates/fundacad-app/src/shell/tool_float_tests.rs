use super::place;
use crate::shell::regions::tests::{in_a_value_box, with_bodies};
use crate::theme::FLOAT_GAP;
use gpui::{point, px, size, Bounds, Modifiers, MouseButton, Pixels, TestAppContext, VisualTestContext};

#[test]
fn a_dragged_tool_card_remains_reachable_after_a_resize() {
    let panel = size(px(264.), px(360.));
    let large = size(px(1600.), px(960.));
    let rail = px(320.);
    let preferred = point(px(1110.), px(422.));
    let small = size(px(880.), px(540.));
    let fit = place(small, panel, rail, preferred);
    assert!(fit.x + panel.width <= small.width && fit.y + panel.height <= small.height);
    assert_eq!(place(large, panel, rail, preferred), preferred);
    let tiny = place(size(px(190.), px(120.)), panel, rail, preferred);
    assert_eq!(tiny, point(px(FLOAT_GAP), px(FLOAT_GAP)));
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..8 {
        cx.executor().advance_clock(std::time::Duration::from_millis(50));
        cx.update(|w, _| w.refresh());
        cx.run_until_parked();
    }
}

#[test]
fn dragging_the_tool_title_moves_only_the_panel_and_remembers_its_position() {
    let mut app = TestAppContext::single();
    let Some((v, _, cx)) = with_bodies(&mut app, crate::files::new_document(), vec![]) else { return };
    let run = |cmd, cx: &mut VisualTestContext| {
        cx.update(|w, cx| crate::commands::run(cmd, w, cx));
        settle(cx);
    };
    run("primitive-box", cx);
    let before = cx.debug_bounds("tool-settings").unwrap();
    let start = cx.debug_bounds("tool-settings-handle").unwrap().center();
    let shift = point(px(153.), px(79.));
    let running = cx.update(|_, cx| v.read(cx).running().unwrap().feature.clone());
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(start + shift, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(start + shift, MouseButton::Left, Modifiers::none());
    settle(cx);
    let moved = cx.debug_bounds("tool-settings").unwrap();
    assert_eq!(moved.origin, before.origin + shift);
    let kept = [900., 1200., 2000.].iter().any(|w| super::saved_place(super::class(px(*w))).is_some());
    assert!(kept, "the next session starts there");
    assert_eq!(cx.update(|_, cx| v.read(cx).running().unwrap().feature.clone()), running);
    run("escape", cx);
    assert!(cx.debug_bounds("tool-settings").is_none());
    run("primitive-box", cx);
    assert_eq!(cx.debug_bounds("tool-settings").unwrap().origin, moved.origin);
    let at = cx.debug_bounds("tool-settings-handle").unwrap().center();
    cx.simulate_event(gpui::MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        modifiers: Modifiers::none(),
        click_count: 2,
        first_mouse: false,
    });
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    settle(cx);
    assert_eq!(cx.debug_bounds("tool-settings").unwrap().origin, before.origin);
}

fn press(id: &'static str, cx: &mut VisualTestContext) {
    let at = cx.debug_bounds(id).unwrap_or_else(|| panic!("no {id}")).center();
    cx.simulate_click(at, Modifiers::none());
    settle(cx);
}

#[test]
fn the_settings_of_a_tool_with_a_value_box_leave_the_picked_face_and_the_box_in_sight() {
    // Around the face of the smaller window no gap is as tall or as wide as the card.
    for (w, h, most) in [(1600., 900., 0.), (1100., 700., 0.05)] {
        let mut app = TestAppContext::single();
        let Some((v, _, cx)) = in_a_value_box(&mut app) else { return };
        cx.simulate_resize(size(px(w), px(h)));
        settle(cx);
        let card = cx.debug_bounds("tool-settings").expect("the settings are up beside the value box");
        let focus = cx.update(|_, cx| v.read(cx).tool_focus());
        let (handle, faces) = focus.split_last().expect("the face and its handle");
        assert!(!card.intersects(handle), "{w}x{h} {card:?} covers the handle {handle:?}");
        let area = |b: &Bounds<Pixels>| b.size.width.as_f32().max(0.) * b.size.height.as_f32().max(0.);
        assert!(!faces.is_empty());
        for b in faces {
            assert!(area(&card.intersect(b)) <= area(b) * most, "{w}x{h} {card:?} covers {b:?}");
        }
        let field = cx.read(|cx| format!("tool:{}:field:0", v.read(cx).running().unwrap().feature));
        for part in [field.leak(), "icon-settings"] {
            assert!(!card.intersects(&cx.debug_bounds(part).unwrap()), "{w}x{h} {card:?} covers {part}");
        }
        assert!(cx.debug_bounds("tool-card-ok").is_none(), "the value box already ends the tool");
    }
}

#[test]
fn the_value_box_puts_the_settings_away_and_the_next_tool_leaves_them_away() {
    let mut app = TestAppContext::single();
    let Some((v, _, cx)) = in_a_value_box(&mut app) else { return };
    settle(cx);
    assert!(cx.debug_bounds("tool-settings").is_some());
    press("icon-settings", cx);
    assert!(cx.debug_bounds("tool-settings").is_none());
    assert!(cx.read(|cx| v.read(cx).running().is_some()), "the tool goes on");
    assert_eq!(crate::settings::read::<bool>(super::SHOWN), Some(false));
    press("icon-settings", cx);
    assert!(cx.debug_bounds("tool-settings").is_some());
}

#[test]
fn folding_keeps_the_title_and_the_buttons() {
    let mut app = TestAppContext::single();
    let Some((_, _, cx)) = with_bodies(&mut app, crate::files::new_document(), vec![]) else { return };
    cx.update(|w, cx| crate::commands::run("primitive-box", w, cx));
    settle(cx);
    let open = cx.debug_bounds("tool-settings").unwrap();
    press("tool-settings-fold", cx);
    let folded = cx.debug_bounds("tool-settings").unwrap();
    assert!(folded.size.height < open.size.height * 0.7, "{folded:?} {open:?}");
    assert_eq!(folded.origin, open.origin);
    assert!(cx.debug_bounds("tool-card-ok").is_some());
    press("tool-settings-fold", cx);
    assert_eq!(cx.debug_bounds("tool-settings").unwrap().size, open.size);
}

#[test]
fn each_window_width_keeps_its_own_dragged_place() {
    let key = |w: f32| super::class(px(w));
    assert_eq!(key(1000.), key(1599.));
    assert!(key(999.) != key(1000.) && key(1599.) != key(1600.));
    super::save_place(key(1200.), Some(point(px(30.), px(40.5))));
    assert_eq!(super::saved_place(key(1200.)), Some(point(px(30.), px(40.5))));
    assert_eq!(super::saved_place(key(2000.)), None);
    super::save_place(key(1200.), None);
    assert_eq!(super::saved_place(key(1200.)), None);
}

#[test]
fn a_click_on_the_title_keeps_the_place_it_was_dragged_to() {
    let mut app = TestAppContext::single();
    let Some((_, _, cx)) = with_bodies(&mut app, crate::files::new_document(), vec![]) else { return };
    let title = |cx: &mut VisualTestContext| cx.debug_bounds("tool-settings-handle").unwrap().center();
    cx.simulate_resize(size(px(1300.), px(900.)));
    cx.update(|w, cx| crate::commands::run("primitive-box", w, cx));
    settle(cx);
    let start = title(cx);
    let to = start + point(px(100.), px(400.));
    cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    settle(cx);
    let saved = super::saved_place(super::class(px(1300.)));
    let low = cx.debug_bounds("tool-settings").unwrap().origin;
    assert!(saved.is_some());
    // A shorter window holds the card higher up.
    cx.simulate_resize(size(px(1300.), px(660.)));
    settle(cx);
    assert!(cx.debug_bounds("tool-settings").unwrap().origin.y < low.y);
    let at = title(cx);
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    settle(cx);
    assert_eq!(super::saved_place(super::class(px(1300.))), saved);
    cx.simulate_resize(size(px(1300.), px(900.)));
    settle(cx);
    assert_eq!(cx.debug_bounds("tool-settings").unwrap().origin, low);
}
