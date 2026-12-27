use super::place;
use crate::shell::regions::tests::with_bodies;
use crate::theme::FLOAT_GAP;
use gpui::{point, px, size, Modifiers, MouseButton, TestAppContext, VisualTestContext};

#[test]
fn the_tool_card_starts_beside_the_rail_and_remains_reachable_after_a_resize() {
    let panel = size(px(264.), px(360.));
    let large = size(px(1600.), px(960.));
    let rail = px(320.);
    let at = place(large, panel, rail, None);
    assert!(at.x > rail && at.y > px(60.) && at.y < large.height * 0.4);
    let preferred = Some(point(px(1110.), px(422.)));
    let small = size(px(880.), px(540.));
    let fit = place(small, panel, rail, preferred);
    assert!(fit.x + panel.width <= small.width && fit.y + panel.height <= small.height);
    assert_eq!(place(large, panel, rail, preferred), preferred.unwrap());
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
