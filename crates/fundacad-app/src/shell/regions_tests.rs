use std::sync::Arc;

use fundacad_client::Body;
use glam::Vec3;
use gpui::{point, px, size, AppContext as _, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use serde_json::json;
use std::prelude::v1::test;

use super::{current, next, Panel, Region};
use crate::commands::{self, run};
use crate::selection::Pick;
use crate::shell::Shell;
use crate::viewport::inspecting::Card;
use crate::viewport::scene::tests::block;
use crate::viewport::Viewport;

pub(crate) type Opened<'a> = (Entity<Viewport>, Entity<Shell>, &'a mut VisualTestContext);

/// The shell with every command of the app and no document, none of which needs an engine.
pub(crate) fn bare(app: &mut TestAppContext) -> Opened<'_> {
    app.executor().allow_parking();
    crate::ui::compact::INSETS.set(None);
    app.update(|cx| {
        gpui_kit::init(cx);
        crate::settings::init(cx);
        crate::i18n::init(cx);
        crate::theme::init(crate::theme::Settings::default(), vec![], cx);
        crate::theme::kit::bind(cx);
        crate::overlay::init(cx);
        crate::prefs::install(cx);
        commands::bind(cx);
        crate::diag::init(cx);
        crate::home::init(cx, false);
        crate::files::set_startup(cx, Vec::new());
    });
    let vp = app.new(|_| Viewport::new());
    let mut made = None;
    let (_, cx) = app.add_window_view(|window, cx| {
        let shell = cx.new(|cx| Shell::new(vp.clone(), crate::document::Document::named("keys".into()), window, cx));
        made = Some(shell.clone());
        gpui_kit::base::Root::new(shell, window, cx)
    });
    cx.simulate_resize(size(px(1600.), px(1100.)));
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    (vp, made.unwrap(), cx)
}

/// `bare` with a document open and `bodies` in it, None where no engine is built.
pub(in crate::shell) fn with_bodies(
    app: &mut TestAppContext,
    doc: fundacad_client::Doc,
    bodies: Vec<Body>,
) -> Option<Opened<'_>> {
    if fundacad_client::WorkerCommand::locate().is_err() {
        eprintln!("skipped: no fundacad-engine");
        return None;
    }
    let (vp, shell, cx) = bare(app);
    cx.update(|_, cx| {
        vp.update(cx, |v, cx| {
            v.open_doc(doc, cx).unwrap();
            v.put_bodies(bodies.into_iter().map(Arc::new).collect(), cx);
        })
    });
    cx.run_until_parked();
    Some((vp, shell, cx))
}

fn at(cx: &mut VisualTestContext) -> Option<Region> {
    cx.update(|window, _| current(window))
}

fn press(cx: &mut VisualTestContext, keys: &str) -> Option<Region> {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
    at(cx)
}

fn go(cx: &mut VisualTestContext, id: &'static str) -> Option<Region> {
    cx.update(|window, cx| run(id, window, cx));
    cx.run_until_parked();
    at(cx)
}

fn said(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|_, cx| crate::overlay::toasts(cx).iter().map(|s| s.to_string()).collect())
}

#[test]
fn the_next_part_follows_the_screen_order_and_wraps_even_from_a_part_that_closed() {
    let light = Region::Panel(Panel::Light);
    let shown = [Region::History, Region::Menubar, Region::Model, light];
    let walk = |from, back| next(&shown, from, back);
    assert_eq!(walk(None, false), Some(Region::Menubar));
    assert_eq!(walk(None, true), Some(Region::History));
    assert_eq!(walk(Some(Region::Menubar), false), Some(Region::Model));
    assert_eq!(walk(Some(Region::Model), false), Some(light));
    assert_eq!(walk(Some(Region::History), false), Some(Region::Menubar));
    assert_eq!(walk(Some(Region::Menubar), true), Some(Region::History));
    assert_eq!(walk(Some(Region::Panel(Panel::Tool)), false), Some(light));
    assert_eq!(walk(Some(Region::Panel(Panel::Stress)), true), Some(light));
    assert_eq!(next(&[], None, false), None);
}

#[test]
fn f6_walks_the_parts_on_screen_both_ways_and_a_press_takes_the_ring_off() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    assert_eq!((at(cx), cx.debug_bounds("ring")), (None, None));
    let forward: Vec<_> = (0..6).map(|_| press(cx, "f6").unwrap()).collect();
    let round = [Region::Menubar, Region::Tools, Region::Items, Region::Model, Region::History, Region::Menubar];
    assert_eq!(forward, round);
    let back: Vec<_> = (0..5).map(|_| press(cx, "shift-f6").unwrap()).collect();
    assert_eq!(back, [Region::History, Region::Model, Region::Items, Region::Tools, Region::Menubar]);

    press(cx, "f6 f6 f6");
    let ring = cx.debug_bounds("ring").expect("the model wears the ring");
    assert!(ring.size.width > px(1000.) && ring.size.height > px(600.), "{ring:?}");
    cx.simulate_mouse_down(point(px(800.), px(620.)), MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(cx.debug_bounds("ring"), None);
}

#[test]
fn an_open_panel_joins_the_walk_and_a_closed_one_is_skipped() {
    let mut app = TestAppContext::single();
    let (v, shell, cx) = bare(&mut app);
    assert_eq!(go(cx, "go-panels"), None);
    assert_eq!(said(cx), ["No panel is open"]);
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_card(Some(Card::Interference), cx)));
    cx.run_until_parked();
    let card = Some(Region::Panel(Panel::Inspect));
    assert_eq!(go(cx, "go-panels"), card);
    assert_eq!(press(cx, "shift-f6"), Some(Region::Model));
    assert_eq!(press(cx, "f6"), card);
    assert_eq!(press(cx, "f6"), Some(Region::History));

    cx.update(|_, cx| {
        v.update(cx, |v, cx| v.open_card(None, cx));
        shell.update(cx, |s, cx| {
            s.view_ctl.toggle_items();
            cx.notify();
        })
    });
    for _ in 0..40 {
        cx.executor().advance_clock(std::time::Duration::from_millis(50));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    assert_eq!(go(cx, "go-tools"), Some(Region::Tools));
    assert_eq!(press(cx, "f6"), Some(Region::Model), "Items is folded away");
    assert_eq!(go(cx, "go-items"), Some(Region::Items), "Go to brings it back");
    assert!(cx.update(|_, cx| !shell.read(cx).view_ctl.items_hidden));
}

/// Extrude on a slanted block's face, its value box focused.
pub(in crate::shell) fn in_a_value_box(app: &mut TestAppContext) -> Option<Opened<'_>> {
    let lid = Body { id: "a".into(), ..block(Vec3::new(3.5, -7.25, 1.5), Vec3::new(9., 4., 2.5), "ex1") };
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), json!([{"id": "ex1", "type": "box", "length": 9.0, "width": 4.0, "height": 2.5}]));
    let (v, shell, cx) = with_bodies(app, doc, vec![lid])?;
    let face = Pick::Face { body: "a".into(), face: 0, point: [3.5, -7., 2.5], normal: [0., 0., 1.] };
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(vec![face], cx)));
    go(cx, "extrude");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(typing(cx), "the value box has the keyboard");
    Some((v, shell, cx))
}

/// The distance of the extrude the box is for.
fn extruded(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Option<f64> {
    cx.read(|cx| v.read(cx).doc().unwrap()["features"][1]["distance"].as_f64())
}

fn typing(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.context_stack().iter().any(|c| c.contains("Input")))
}

#[test]
fn f6_leaves_a_value_box_from_the_model_it_floats_over_and_keeps_what_was_typed() {
    for (key, to) in [("f6", Region::Panel(Panel::Tool)), ("shift-f6", Region::Items)] {
        let mut app = TestAppContext::single();
        let Some((v, _, cx)) = in_a_value_box(&mut app) else { return };
        assert_eq!(at(cx), Some(Region::Model), "the box counts as the model");
        cx.simulate_keystrokes("7 . 5");
        assert_eq!((press(cx, key), typing(cx)), (Some(to), false), "{key}");
        assert!(cx.debug_bounds("ring").is_some(), "{key}");
        let distance = extruded(&v, cx);
        assert_eq!(distance, Some(7.5), "{key}");
    }
}

#[test]
fn leaving_by_key_sets_an_open_value_of_the_render_rows() {
    use crate::shell::render_dock::value_field;
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    let set = std::rc::Rc::new(std::cell::Cell::new(None));
    for typed in [None, Some("0.35")] {
        let took = set.clone();
        let done = cx.update(|window, cx| {
            let commit = std::rc::Rc::new(move |v, _: &mut gpui::App| took.set(Some(v)));
            let mut entry = value_field::Entry::new("roughness", "0.20".into(), (0., 1.), commit);
            if let Some(text) = typed {
                entry.put(text);
            }
            value_field::begin(entry, cx);
            run("region-next", window, cx);
            value_field::active(cx).is_none()
        });
        assert_eq!((done, set.get()), (true, typed.map(|_| 0.35)));
    }
}

#[test]
fn the_menu_bar_opens_its_first_menu_by_key() {
    for key in ["enter", "space", "down"] {
        let mut app = TestAppContext::single();
        let (v, _, cx) = bare(&mut app);
        let pitch = |cx: &mut VisualTestContext| cx.read(|cx| v.read(cx).camera().pitch);
        let before = pitch(cx);
        assert_eq!(go(cx, "go-menubar"), Some(Region::Menubar));
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        assert!(cx.update(|_, cx| crate::overlay::menu_open(cx)), "{key} opens the first menu");
        assert_eq!(pitch(cx), before, "{key} leaves the view");
    }
}

#[test]
fn f10_goes_to_the_menu_bar_and_back_to_where_the_focus_was() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    let open = |cx: &mut VisualTestContext| cx.read(crate::overlay::menu_open);
    for from in ["go-items", "go-tools"] {
        let was = go(cx, from);
        assert_eq!(press(cx, "f10"), Some(Region::Menubar));
        assert_eq!(press(cx, "f10"), was, "{from}");
        press(cx, "f10");
        press(cx, "down");
        assert!(open(cx));
        assert_eq!((press(cx, "f10"), open(cx)), (was, false), "{from}, with a menu open");
    }
    cx.update(|window, cx| window.blur(cx));
    press(cx, "f10");
    assert_eq!(press(cx, "f10"), None, "nothing had it");
}

#[test]
fn a_focused_menu_bar_lets_f6_and_the_other_keys_through() {
    let mut app = TestAppContext::single();
    let (v, _, cx) = bare(&mut app);
    let pitch = |cx: &mut VisualTestContext| cx.read(|cx| v.read(cx).camera().pitch);
    let before = pitch(cx);
    go(cx, "go-menubar");
    assert_eq!(press(cx, "f6"), Some(Region::Tools));
    press(cx, "shift-f6");
    press(cx, "shift-down");
    assert_ne!(pitch(cx), before, "Shift+Down still tilts the view");
}

#[test]
fn home_leaves_only_the_menu_bar_and_itself() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    go(cx, "home");
    for _ in 0..20 {
        cx.executor().advance_clock(std::time::Duration::from_millis(50));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
    let first = press(cx, "f6");
    let walk: Vec<_> = std::iter::once(first).chain((0..2).map(|_| press(cx, "f6"))).collect();
    let (m, h) = (Some(Region::Menubar), Some(Region::Home));
    assert!(walk == [m, h, m] || walk == [h, m, h], "{walk:?}");
    go(cx, "go-items");
    assert_eq!(said(cx), ["Items is not on screen"]);
}

/// FC1 ids FundaCAD 2 runs under another id, and the browser app's publish, which it does not have.
#[rustfmt::skip]
const RENAMED: &[&str] = &[
    "welcome", "show-console", "saveas", "finish", "interface-size-up", "interface-size-down", "interface-size-reset",
    "ta-publish",
];

#[test]
fn every_command_of_the_table_runs() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    let mut ids: Vec<&str> = commands::keys::table().iter().map(|r| r.action).collect();
    ids.extend(commands::NOT_REPEATED.iter().filter(|id| !RENAMED.contains(id)));
    ids.sort();
    ids.dedup();
    let missing: Vec<_> = cx.update(|_, cx| ids.into_iter().filter(|id| !commands::registered(cx, id)).collect());
    assert_eq!(missing, Vec::<&str>::new());
}

#[test]
fn enter_on_a_part_of_its_own_leaves_the_running_tool() {
    let parts = [
        ("go-menubar", Region::Menubar),
        ("go-tools", Region::Tools),
        ("go-items", Region::Items),
        ("go-history", Region::History),
    ];
    for (id, part) in parts {
        let mut app = TestAppContext::single();
        let Some((v, _, cx)) = in_a_value_box(&mut app) else { return };
        let runs = |cx: &mut VisualTestContext| cx.read(|cx| v.read(cx).running().is_some());
        cx.simulate_keystrokes("7 . 5");
        assert_eq!(go(cx, id), Some(part));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(runs(cx), "{id} keeps its Enter");
        let opened = cx.update(|_, cx| crate::overlay::menu_open(cx));
        assert_eq!(opened, part == Region::Menubar, "{id}");
        if opened {
            press(cx, "escape");
        }
        assert_eq!(go(cx, "go-model"), Some(Region::Model));
        press(cx, "enter");
        assert!(!runs(cx), "Enter on the model applies it after {id}");
        let distance = extruded(&v, cx);
        assert_eq!(distance, Some(7.5), "{id}");
    }
}

#[test]
fn a_click_on_a_row_or_a_button_leaves_enter_to_the_running_tool() {
    for (part, spot) in [("go-items", "row-b:a"), ("go-history", "step-ex1"), ("go-tools", "rail:section")] {
        for back_by_key in [false, true] {
            let mut app = TestAppContext::single();
            let Some((v, _, cx)) = in_a_value_box(&mut app) else { return };
            cx.simulate_keystrokes("7 . 5");
            go(cx, part);
            let b = cx.debug_bounds(spot).unwrap_or_else(|| panic!("{spot} is drawn"));
            cx.simulate_click(b.origin + point(px(15.), b.size.height / 2.), Modifiers::none());
            cx.run_until_parked();
            assert!(cx.read(|cx| v.read(cx).running().is_some()), "{spot} leaves the tool running");
            if back_by_key {
                go(cx, part);
            }
            let before = said(cx);
            press(cx, "enter");
            assert_eq!(cx.read(|cx| v.read(cx).running().is_some()), back_by_key, "{spot}");
            assert_eq!(said(cx), before, "{spot}");
            assert_eq!(extruded(&v, cx), Some(7.5), "{spot}");
        }
    }
}

#[test]
fn escape_on_a_part_of_its_own_still_cancels_the_running_tool() {
    for id in ["go-tools", "go-history"] {
        let mut app = TestAppContext::single();
        let Some((v, _, cx)) = in_a_value_box(&mut app) else { return };
        go(cx, id);
        press(cx, "escape");
        assert!(cx.read(|cx| v.read(cx).running().is_none()), "{id}");
    }
}
