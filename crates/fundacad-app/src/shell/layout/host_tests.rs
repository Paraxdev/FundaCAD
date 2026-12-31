use gpui::{
    point, px, size, Bounds, InputEvent as _, Modifiers, MouseButton, Pixels, TestAppContext, TouchDragEvent,
    TouchPhase, VisualTestContext,
};
use serde_json::json;

use super::super::tests::{drag, let_go, seen, settle};
use super::super::{hosted, now, place, save, Layout, Part, Place, RailAt};
use crate::shell::regions::tests::bare;
use crate::theme::FLOAT_GAP;

fn arrange(cx: &mut VisualTestContext, saved: serde_json::Value) {
    save(Layout::read(&saved));
    settle(cx);
}

fn inside(b: Bounds<Pixels>, w: f32, h: f32) -> bool {
    let (left, top) = (b.left().as_f32(), b.top().as_f32());
    left >= 0. && top >= 0. && b.right().as_f32() <= w && b.bottom().as_f32() <= h
}

fn apart(a: Bounds<Pixels>, b: Bounds<Pixels>) -> bool {
    a.right() <= b.left() || b.right() <= a.left() || a.bottom() <= b.top() || b.bottom() <= a.top()
}

#[test]
fn a_header_carries_its_panel_to_the_other_side_and_esc_puts_it_back() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    settle(cx);
    let (items, history) = (seen(cx, "docked-items"), seen(cx, "docked-history"));
    let grip = seen(cx, "panel-head-history").center();
    let by = point(px(60.) - grip.x, px(700.) - grip.y);
    drag(cx, grip, by);
    let ghost = seen(cx, "layout-ghost");
    assert!(ghost.left() < px(20.) && ghost.top() > px(500.), "under the panel that stands there: {ghost:?}");
    assert_eq!(seen(cx, "docked-history").origin, history.origin, "it moves only once it is let go");
    cx.simulate_keystrokes("escape");
    settle(cx);
    assert!(cx.debug_bounds("layout-ghost").is_none());
    let_go(cx, grip + by);
    assert_eq!(now(), Layout::default());

    drag(cx, grip, by);
    let_go(cx, grip + by);
    assert_eq!(place(Part::History), Some(Place::Left));
    let (above, below) = (seen(cx, "docked-items"), seen(cx, "docked-history"));
    assert_eq!((above.origin, below.left()), (items.origin, items.left()));
    assert_eq!(below.top(), above.bottom() + px(FLOAT_GAP));

    // Over the upper half of Items it goes above it.
    let grip = seen(cx, "panel-head-history").center();
    let by = point(px(0.), px(80.) - grip.y);
    drag(cx, grip, by);
    let_go(cx, grip + by);
    assert!(seen(cx, "docked-history").bottom() < seen(cx, "docked-items").top());

    let grip = seen(cx, "panel-head-history").center();
    let by = point(px(1580.) - grip.x, px(0.));
    drag(cx, grip, by);
    let_go(cx, grip + by);
    assert_eq!(now(), Layout::default(), "back home nothing is left to save");
    assert_eq!((seen(cx, "docked-items"), seen(cx, "docked-history").origin), (items, history.origin));
}

#[test]
fn a_panel_floats_where_it_was_let_go_and_stays_in_reach_of_a_small_window() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    settle(cx);
    let head = seen(cx, "panel-head-history");
    let grip = head.center();
    drag(cx, grip, point(px(-500.), px(300.)));
    let ghost = seen(cx, "layout-ghost");
    let_go(cx, grip + point(px(-500.), px(300.)));
    let card = seen(cx, "float-history");
    assert_eq!(card.origin, ghost.origin, "where the preview was");
    assert_eq!(seen(cx, "panel-head-history").origin, head.origin + point(px(-500.), px(300.)));
    // Its corner sizes it, the opposite one stays.
    let corner = card.bottom_right();
    drag(cx, corner, point(px(60.), px(140.)));
    let_go(cx, corner + point(px(60.), px(140.)));
    let sized = seen(cx, "float-history");
    assert_eq!((sized.origin, sized.size), (card.origin, card.size + size(px(60.), px(140.))));
    cx.simulate_resize(size(px(1040.), px(660.)));
    settle(cx);
    let (small, items) = (seen(cx, "float-history"), seen(cx, "docked-items"));
    assert!(inside(small, 1040., 660.) && apart(small, items), "{small:?} {items:?}");
    cx.simulate_resize(size(px(1600.), px(1100.)));
    settle(cx);
    assert_eq!(seen(cx, "float-history"), sized, "a larger window has it back where it was");
}

#[test]
fn the_menu_of_a_header_moves_a_panel_without_a_drag() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    settle(cx);
    for (keys, to) in
        [("down enter", Place::Left), ("down down enter", Place::Right), ("down down down enter", Place::Float)]
    {
        let at = seen(cx, "panel-head-history").center();
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
        settle(cx);
        cx.simulate_keystrokes(keys);
        settle(cx);
        assert_eq!(place(Part::History), Some(to));
    }
}

#[test]
fn the_tool_rail_goes_right_or_on_top_and_opens_its_tools_there() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    settle(cx);
    let cube = seen(cx, "docked-history");
    let grip = seen(cx, "rail-grip").center();
    let by = point(px(1500.) - grip.x, px(500.));
    drag(cx, grip, by);
    let ghost = seen(cx, "layout-ghost");
    let_go(cx, grip + by);
    assert_eq!(now().rail, RailAt::Right);
    let tile = seen(cx, "rail:search");
    assert_eq!(tile.left(), ghost.left());
    assert_eq!(tile.right() + px(FLOAT_GAP), cube.left(), "beside the panels there");

    let grip = seen(cx, "rail-grip").center();
    let by = point(px(-600.), px(60.) - grip.y);
    drag(cx, grip, by);
    let_go(cx, grip + by);
    assert_eq!(now().rail, RailAt::Top);
    let (tile, last) = (seen(cx, "rail:search"), seen(cx, "rail:measure"));
    assert!(last.right() <= px(1600. - FLOAT_GAP) && last.top() == tile.top(), "{tile:?} {last:?}");
    assert_eq!(seen(cx, "docked-items").top(), cube.top() + px(crate::ui::tokens::RAIL_BAR));
}

#[test]
fn larger_panels_drag_and_land_where_the_pointer_is() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    settle(cx);
    let (items, search) = (seen(cx, "docked-items"), seen(cx, "rail:search"));
    arrange(cx, json!({"scale": {"panels": 1.5, "rail": 1.25}}));
    let large = seen(cx, "docked-items");
    assert_eq!((large.origin, large.size.width), (items.origin, items.size.width * 1.5));
    assert_eq!(large.bottom(), items.bottom(), "it still fills the height");
    let tile = seen(cx, "rail:search");
    assert_eq!((tile.size.width, tile.left()), (search.size.width * 1.25, large.right() + px(FLOAT_GAP)));

    let edge = seen(cx, "edge-items-right");
    assert_eq!(edge.left(), large.right());
    drag(cx, edge.center(), point(px(30.), px(0.)));
    let_go(cx, edge.center() + point(px(30.), px(0.)));
    assert_eq!(seen(cx, "docked-items").right(), large.right() + px(30.), "the edge stays under the pointer");
    assert_eq!(super::width(Part::Items), Part::Items.default_width() + 20.);

    let grip = seen(cx, "panel-head-history").center();
    let by = point(px(-500.), px(300.));
    drag(cx, grip, by);
    let ghost = seen(cx, "layout-ghost");
    let_go(cx, grip + by);
    let card = seen(cx, "float-history");
    assert_eq!((card.origin, card.size.width), (ghost.origin, ghost.size.width));
    assert_eq!(seen(cx, "panel-head-history").center(), grip + by);
    let corner = card.bottom_right();
    drag(cx, corner, point(px(60.), px(150.)));
    let_go(cx, corner + point(px(60.), px(150.)));
    let sized = seen(cx, "float-history");
    assert_eq!((sized.origin, sized.size), (card.origin, card.size + size(px(60.), px(150.))));

    let head = seen(cx, "panel-head-history").center();
    cx.simulate_mouse_down(head, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(head, MouseButton::Right, Modifiers::none());
    settle(cx);
    cx.simulate_keystrokes("down enter");
    settle(cx);
    assert_eq!(place(Part::History), Some(Place::Left));
    arrange(cx, json!({}));
    assert_eq!((seen(cx, "docked-items"), seen(cx, "rail:search")), (items, search));
}

#[test]
fn a_finger_drags_what_has_a_size_of_its_own_and_scrolls_beside_it() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    settle(cx);
    for scale in [1., 0.75, 1.75] {
        arrange(cx, json!({"scale": {"panels": scale, "rail": scale}}));
        let claimed = |cx: &mut VisualTestContext, at| {
            let touch = TouchDragEvent { phase: TouchPhase::Started, start_position: at, position: at };
            cx.update(|w, cx| w.dispatch_event(touch.to_platform_input(), cx).default_prevented)
        };
        for id in ["panel-head-history", "panel-head-items", "edge-items-right", "rail-grip"] {
            let at = seen(cx, id).center();
            assert!(claimed(cx, at), "{id} at {scale}");
        }
        let card = seen(cx, "docked-items");
        assert!(!claimed(cx, point(card.center().x, card.bottom() - px(60.))), "the list at {scale}");
    }
}

#[test]
fn the_render_settings_count_as_a_panel_while_they_are_open() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    arrange(cx, json!({"scale": {"panels": 2}}));
    let offered = || {
        let name = crate::i18n::t("layout.part.render");
        super::view_rows().iter().any(|r| matches!(r, crate::overlay::MenuRow::Submenu { label, .. } if *label == name))
    };
    assert!(!offered());
    cx.update(|w, cx| crate::commands::run("workspace-render", w, cx));
    settle(cx);
    assert!(offered(), "the View menu moves it as well");
    let zoom = super::zoom(super::Area::Panels);
    assert!((1.5..1.7).contains(&zoom), "its width leaves less for a larger size: {zoom}");
}

#[test]
fn opening_the_render_settings_makes_a_middling_window_narrow_at_once() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    cx.simulate_resize(size(px(1250.), px(900.)));
    settle(cx);
    let shown = |cx: &mut VisualTestContext| ["docked-items", "docked-history"].map(|id| cx.debug_bounds(id).is_some());
    assert_eq!(shown(cx), [true, true]);
    cx.update(|w, cx| crate::commands::run("workspace-render", w, cx));
    cx.run_until_parked();
    let first = shown(cx);
    settle(cx);
    assert_eq!((first, shown(cx)), ([false, false], [false, false]));
}

#[test]
fn the_number_pad_leaves_a_field_of_a_larger_panel_free() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    cx.update(|w, cx| {
        crate::shell::numpad::set_mode(1, cx);
        w.dispatch_action(Box::new(crate::shell::OpenParameters), cx);
    });
    arrange(cx, json!({"parameters": {"place": "right"}, "scale": {"panels": 2}}));
    let field = seen(cx, "param-field:NewExpr").center();
    assert!(field.x > px(800.) && field.x < px(1600.), "at the right: {field:?}");
    cx.simulate_click(field, Modifiers::none());
    settle(cx);
    assert!(seen(cx, "number-pad").right() < field.x, "the pad stands at the other side");
    cx.update(|_, cx| crate::shell::numpad::set_mode(0, cx));
}

/// Whatever is saved, every panel's header and every tool can be reached and no docked place is covered.
#[test]
fn no_arrangement_puts_anything_out_of_reach() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    cx.update(|w, cx| w.dispatch_action(Box::new(crate::shell::OpenParameters), cx));
    settle(cx);
    let places = ["left", "right", "float"];
    for (w, h, rail_z, z) in [(1600., 1100., 1., 1.), (1100., 650., 1., 1.), (1700., 900., 1.25, 1.75)] {
        cx.simulate_resize(size(px(w), px(h)));
        for rail in ["left", "right", "top"] {
            for i in 0..27 {
                let spot = |at: usize| json!({"place": places[at], "at": [9000, 9000], "height": 4000, "width": 9000});
                let saved = json!({
                    "rail": rail, "items": spot(i % 3), "history": spot(i / 3 % 3), "parameters": spot(i / 9),
                    "scale": {"rail": rail_z, "panels": z}
                });
                arrange(cx, saved.clone());
                assert!(hosted(Part::Parameters));
                let mut docked = vec![seen(cx, "rail:search")];
                let ids = [
                    ("panel-head-items", "docked-items"),
                    ("panel-head-history", "docked-history"),
                    ("panel-head-parameters", "docked-parameters"),
                ];
                for (head, cell) in ids {
                    let head = seen(cx, head);
                    assert!(inside(head, w, h), "{w}x{h} {saved}: {head:?}");
                    docked.extend(cx.debug_bounds(cell));
                }
                assert!(inside(seen(cx, "rail:measure"), w, h), "{w}x{h} {saved}");
                for (n, a) in docked.iter().enumerate() {
                    assert!(docked[n + 1..].iter().all(|b| apart(*a, *b)), "{w}x{h} {saved}: {docked:?}");
                }
            }
        }
    }
}

#[test]
fn the_readouts_at_the_bottom_stay_off_every_panel() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    let floating = |x: f64| json!({"history": {"place": "float", "at": [x, 500], "height": 580}});
    for saved in [
        json!({}),
        json!({"history": {"width": 640}, "items": {"width": 480}}),
        json!({"history": {"place": "left"}, "items": {"place": "right"}, "rail": "right"}),
        json!({"scale": {"panels": 1.5}}),
        floating(420.),
        floating(700.),
        floating(1000.),
    ] {
        arrange(cx, saved.clone());
        settle(cx);
        let panels = ["docked-items", "docked-history", "float-history"].map(|id| cx.debug_bounds(id));
        for id in ["rebuild-readout", "render-readout"] {
            let pill = seen(cx, id);
            assert!(inside(pill, 1600., 1100.) && pill.bottom() > px(1060.), "{id} {saved}: {pill:?}");
            assert!(panels.iter().flatten().all(|p| apart(pill, *p)), "{id} {saved}: {pill:?} {panels:?}");
        }
        assert!(apart(seen(cx, "rebuild-readout"), seen(cx, "render-readout")), "{saved}");
    }
}
