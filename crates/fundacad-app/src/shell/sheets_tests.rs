use std::time::Duration;

use gpui::{
    point, px, size, Bounds, Edges, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, WindowInsets,
};
use std::prelude::v1::test;

use super::Sheet;
use crate::commands::run;
use crate::shell::regions::tests::{bare, in_a_value_box, with_bodies};
use crate::shell::Shell;
use crate::ui::compact::{self, INSETS, TARGET};

/// A phone sideways and upright, a smaller one, and a small tablet both ways.
const SIZES: [(f32, f32); 5] = [(891., 412.), (780., 360.), (412., 891.), (960., 600.), (600., 960.)];
const LANGUAGES: [&str; 6] = ["en", "de", "es", "fr", "ja", "zh-CN"];

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..24 {
        cx.executor().advance_clock(Duration::from_millis(50));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

/// Sizes the window as Android does, which leaves the keyboard's height out of it.
fn fit(cx: &mut VisualTestContext, (w, h): (f32, f32), safe: Edges<f32>, keyboard: f32) {
    let safe_area = Edges { top: px(safe.top), right: px(safe.right), bottom: px(safe.bottom), left: px(safe.left) };
    let ime = Edges { bottom: px(keyboard), ..Edges::default() };
    INSETS.set(Some(WindowInsets { safe_area, ime, ..Default::default() }));
    cx.simulate_resize(size(px(w), px(h - keyboard)));
    settle(cx);
}

/// A phone's status bar, and the cutout and gesture bar.
fn bars((w, h): (f32, f32)) -> Edges<f32> {
    if w > h {
        Edges { top: 0., right: 0., bottom: 16., left: 32. }
    } else {
        Edges { top: 32., right: 0., bottom: 16., left: 0. }
    }
}

fn press(cx: &mut VisualTestContext, id: &'static str) {
    let b = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} is not drawn"));
    cx.simulate_click(b.center(), Modifiers::none());
    settle(cx);
}

fn open(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<Sheet> {
    cx.read(|cx| shell.read(cx).view_ctl.sheets.open)
}

fn inside(b: Bounds<Pixels>, (w, h): (f32, f32), safe: Edges<f32>) -> bool {
    let near = |v: f32, v2: f32| v >= v2 - 0.6;
    near(b.left().as_f32(), safe.left)
        && near(b.top().as_f32(), safe.top)
        && near(w - safe.right, b.right().as_f32())
        && near(h - safe.bottom, b.bottom().as_f32())
}

/// What is wrong with the targets drawn: one outside the window, or two whose reach a finger cannot tell apart.
fn faults(cx: &mut VisualTestContext, (w, h): (f32, f32)) -> Vec<String> {
    let (targets, reach) = cx.update(|window, _| (window.press_targets(), window.press_reach()));
    assert_eq!(reach, px(TARGET));
    let mut all: Vec<Bounds<Pixels>> = Vec::new();
    // What a list has half scrolled away is left out, the window itself may cut nothing off.
    for (b, mask) in targets {
        let whole = b.intersect(&mask) == b;
        if (whole || mask.size.width >= px(w) && mask.size.height >= px(h)) && !all.contains(&b) {
            all.push(b);
        }
    }
    let show = |b: &Bounds<Pixels>| {
        let v = |p: Pixels| p.as_f32().round();
        format!("{}x{} at {},{}", v(b.size.width), v(b.size.height), v(b.left()), v(b.top()))
    };
    let holds = |a: &Bounds<Pixels>, b: &Bounds<Pixels>| {
        b.left() >= a.left() && b.top() >= a.top() && b.right() <= a.right() && b.bottom() <= a.bottom()
    };
    let taken = |b: &Bounds<Pixels>| {
        let grow = |v: Pixels| ((px(TARGET) - v) / 2.).max(px(0.));
        let by = point(grow(b.size.width), grow(b.size.height));
        Bounds::from_corners(b.origin - by, b.bottom_right() + by)
    };
    let mut out = Vec::new();
    for (i, a) in all.iter().enumerate() {
        if !inside(*a, (w, h), Edges::default()) {
            out.push(format!("{} leaves the window", show(a)));
        }
        for b in &all[i + 1..] {
            let both = taken(a).intersect(&taken(b));
            let overlap = both.size.width > px(1.) && both.size.height > px(1.);
            if overlap && !holds(a, b) && !holds(b, a) && !holds(&taken(a), b) && !holds(&taken(b), a) {
                out.push(format!("{} against {}", show(a), show(b)));
            }
        }
    }
    out
}

#[test]
fn the_desktop_keeps_its_cards_and_a_smaller_window_shows_one_sheet_at_a_time() {
    let mut app = TestAppContext::single();
    let (_, shell, cx) = bare(&mut app);
    fit(cx, (1000., 640.), Edges::default(), 0.);
    assert!(!cx.update(|_, _| compact::on()));
    assert!(cx.debug_bounds("compact-menu").is_none() && cx.debug_bounds("sheet").is_none());

    for at in SIZES {
        fit(cx, at, bars(at), 0.);
        assert_eq!((open(&shell, cx), cx.debug_bounds("sheet")), (None, None), "{at:?}");
        press(cx, "sheet-items");
        assert_eq!(open(&shell, cx), Some(Sheet::Items));
        let card = cx.debug_bounds("sheet").unwrap();
        assert!(inside(card, at, bars(at)), "{at:?} {card:?}");
        press(cx, "sheet-side");
        assert_eq!(open(&shell, cx), Some(Sheet::Side), "{at:?} History takes the place of Items");
        press(cx, "sheet-side");
        assert_eq!(open(&shell, cx), None, "{at:?} its button closes it");

        press(cx, "sheet-items");
        let view = point(px(at.0 * 0.4), px(at.1 * 0.25));
        cx.simulate_click(view, Modifiers::none());
        settle(cx);
        assert_eq!(open(&shell, cx), None, "{at:?} a press on the view closes it");

        press(cx, "sheet-items");
        cx.simulate_keystrokes("escape");
        settle(cx);
        assert_eq!(open(&shell, cx), None, "{at:?} Esc closes it");
    }
    fit(cx, (1000., 640.), Edges::default(), 0.);
    assert!(cx.debug_bounds("compact-menu").is_none(), "a window made larger turns back");
}

#[test]
fn a_long_error_leaves_the_cube_and_the_phone_menu_free() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    let at = (891., 412.);
    fit(cx, at, bars(at), 0.);
    cx.update(|_, cx| {
        crate::overlay::toast(cx, crate::overlay::Toast::error("Failed to open the document. ".repeat(12)))
    });
    settle(cx);
    let notice = cx.debug_bounds("error-notice").expect("error shown");
    assert_eq!(cx.debug_bounds("rail:search").unwrap().size.width, px(crate::theme::RAIL_TILE));
    assert!(notice.right() <= px(at.0 - crate::shell::view_cube::SIZE - TARGET));
    assert!(faults(cx, at).is_empty());
    press(cx, "compact-menu");
    assert!(cx.read(crate::overlay::menu_open));
    assert!(cx.debug_bounds("error-notice").is_none());
    assert!(faults(cx, at).is_empty());
}

#[test]
fn every_target_is_a_fingers_and_stays_in_the_window() {
    let mut app = TestAppContext::single();
    let (_, shell, cx) = bare(&mut app);
    let mut wrong = Vec::new();
    for at in SIZES {
        fit(cx, at, bars(at), 0.);
        let mut look = |what: &str, cx: &mut VisualTestContext| {
            wrong.extend(faults(cx, at).into_iter().map(|f| format!("{}x{} {what}: {f}", at.0, at.1)));
        };
        look("view", cx);
        for sheet in [Sheet::Items, Sheet::Side] {
            cx.update(|_, cx| shell.update(cx, |s, _| s.view_ctl.sheets.open = Some(sheet)));
            settle(cx);
            look(&format!("{sheet:?}"), cx);
        }
        cx.update(|_, cx| shell.update(cx, |s, _| s.view_ctl.sheets.open = None));
        settle(cx);
        press(cx, "compact-menu");
        look("menu", cx);
        cx.update(crate::overlay::close_menus);
        settle(cx);
        for page in crate::prefs::Page::ALL {
            if page == crate::prefs::Page::Shortcuts {
                continue;
            }
            cx.update(|window, cx| crate::prefs::open_at(page, window, cx));
            settle(cx);
            look(&format!("{page:?}"), cx);
        }
        cx.simulate_keystrokes("escape");
        settle(cx);
        cx.update(|window, cx| run("home", window, cx));
        settle(cx);
        look("home", cx);
        cx.update(|window, cx| run("home", window, cx));
        settle(cx);
        for tab in ["material", "environment", "camera"] {
            cx.update(|window, cx| run("workspace-render", window, cx));
            cx.update(|window, cx| run(&format!("render-tab-{tab}"), window, cx));
            settle(cx);
            assert_eq!(open(&shell, cx), Some(Sheet::Render), "{at:?} {tab}");
            look(tab, cx);
            if tab == "material" {
                assert!(cx.debug_bounds("rd-library").is_some() && cx.debug_bounds("rd-details").is_none(), "{at:?}");
                cx.update(|_, cx| crate::shell::render_dock::show_fields(true, cx));
                settle(cx);
                look("fields", cx);
                assert!(cx.debug_bounds("rd-apply").is_some(), "{at:?} material actions stay in the scrollable sheet");
                assert!(cx.debug_bounds("rd-library").is_none(), "{at:?}");
                assert!(cx.debug_bounds("rd-details").unwrap().size.height >= px(120.), "{at:?} room for the fields");
                cx.update(|_, cx| crate::shell::render_dock::show_fields(false, cx));
            }
        }
        cx.update(|window, cx| run("workspace-model", window, cx));
        settle(cx);
        assert_eq!(open(&shell, cx), None, "{at:?} the Render sheet goes with its workspace");
        cx.update(|window, cx| {
            let choices = ["Save", "Don't save", "Cancel"].map(crate::overlay::Choice::plain).to_vec();
            drop(crate::overlay::confirm(window, cx, "Save the changes?", choices));
        });
        settle(cx);
        look("question", cx);
        cx.simulate_keystrokes("escape");
        settle(cx);
    }
    assert!(wrong.is_empty(), "{} faults\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn the_phone_names_the_rail_until_a_canvas_press_and_again_under_the_pen() {
    let mut app = TestAppContext::single();
    let (_, _, cx) = bare(&mut app);
    let at = (412., 891.);
    fit(cx, at, bars(at), 0.);
    let search = |cx: &mut VisualTestContext| cx.debug_bounds("rail:search").unwrap();
    let tile = px(crate::theme::RAIL_TILE);
    // A build without an engine starts with a notice. Let it expire without a tap on the canvas.
    if cx.read(crate::overlay::notice).is_some() {
        assert_eq!(search(cx).size.width, tile, "a startup notice has room beside the icons");
        cx.executor().advance_clock(Duration::from_secs(10));
        settle(cx);
        assert!(cx.read(crate::overlay::notice).is_none());
    }
    let named = search(cx);
    assert!(named.size.width > tile, "the search name shows before any hover");
    let canvas = point(px(262.), px(416.));
    gpui::note_pointer(gpui::PointerKind::Touch);
    cx.simulate_mouse_down(canvas, gpui::MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(canvas, gpui::MouseButton::Left, Modifiers::none());
    settle(cx);
    assert_eq!(search(cx).size.width, tile);
    gpui::note_pointer(gpui::PointerKind::Pen);
    let icon = search(cx).center();
    cx.simulate_mouse_move(icon, None, Modifiers::none());
    settle(cx);
    assert_eq!(search(cx), named);
    cx.simulate_mouse_move(point(named.right() - px(3.), named.center().y), None, Modifiers::none());
    settle(cx);
    assert_eq!(search(cx), named, "the pen can cross from the icon to its name");
    cx.simulate_mouse_move(canvas, None, Modifiers::none());
    settle(cx);
    gpui::note_pointer(gpui::PointerKind::Mouse);
    assert_eq!(search(cx).size.width, tile);
}

#[test]
fn a_sketchs_options_stay_in_their_sheet_clear_of_finish() {
    let mut app = TestAppContext::single();
    let doc = serde_json::json!({"features": [{"id": "sketch1", "type": "sketch", "plane": "XY", "entities": [
        {"type": "rectangle", "id": "r1", "x": 3.5, "y": -2.0, "width": 7.0, "height": 4.0}]}]});
    let Some((v, shell, cx)) = with_bodies(&mut app, doc.as_object().unwrap().clone(), vec![]) else { return };
    cx.update(|_, cx| v.update(cx, |v, cx| v.edit_sketch("sketch1", cx)));
    for at in SIZES {
        fit(cx, at, bars(at), 0.);
        press(cx, "sheet-side");
        assert_eq!(open(&shell, cx), Some(Sheet::Side), "{at:?}");
        let [sheet, options, finish] =
            ["sheet", "sketch-options", "act-finish"].map(|id| cx.debug_bounds(id).unwrap_or_else(|| panic!("{id}")));
        assert!(inside(sheet, at, bars(at)) && inside(finish, at, bars(at)), "{at:?} {sheet:?} {finish:?}");
        assert!((sheet.size.height - options.size.height).abs() < px(3.), "{at:?} {options:?}");
        assert!(sheet.bottom() <= finish.top(), "{at:?} {sheet:?} {finish:?}");
        assert_eq!(faults(cx, at), Vec::<String>::new(), "{at:?}");
        press(cx, "sheet-side");
        assert_eq!(faults(cx, at), Vec::<String>::new(), "{at:?} without the sheet");
        let tile = cx.debug_bounds("rail:construction").unwrap();
        assert_eq!(tile.size.width, px(crate::theme::RAIL_TILE), "{at:?} the view beside a tile is free");
    }
}

#[test]
fn panels_beside_the_sheets_stay_in_the_window_with_their_last_button() {
    let mut app = TestAppContext::single();
    let doc = serde_json::json!({"parameters": {"width": 20.0}, "features": [
        {"id": "box1", "type": "box", "length": 10, "width": 10, "height": 10}]});
    let Some((_, _, cx)) = with_bodies(&mut app, doc.as_object().unwrap().clone(), vec![]) else { return };
    let mut wrong = Vec::new();
    let panels = [
        ("stress", "stress-panel", Some("stress-run")),
        ("parameters", "params-panel", None),
        ("parameter-setup", "tune-panel", None),
    ];
    for at in SIZES {
        fit(cx, at, bars(at), 0.);
        for (command, panel, last) in panels {
            cx.update(|window, cx| run(command, window, cx));
            settle(cx);
            let card = cx.debug_bounds(panel).unwrap_or_else(|| panic!("{at:?} no {panel}"));
            assert!(inside(card, at, bars(at)), "{at:?} {panel} {card:?}");
            if let Some(last) = last {
                let b = cx.debug_bounds(last).unwrap_or_else(|| panic!("{at:?} no {last}"));
                assert!(card.intersect(&b) == b, "{at:?} {last} {b:?} in {card:?}");
            }
            wrong.extend(faults(cx, at).into_iter().map(|f| format!("{}x{} {panel}: {f}", at.0, at.1)));
            cx.update(|window, cx| run(command, window, cx));
            settle(cx);
        }
    }
    assert!(wrong.is_empty(), "{} faults\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn a_running_tools_buttons_and_field_stay_over_the_keyboard_and_clear_of_the_bars() {
    for at in SIZES {
        let mut app = TestAppContext::single();
        let Some((v, shell, cx)) = in_a_value_box(&mut app) else { return };
        // Sideways a phone's keyboard takes about half its height.
        for keyboard in [0., (at.1 * if at.0 > at.1 { 0.5 } else { 0.42 }).round()] {
            let bars = Edges { bottom: if keyboard > 0. { 0. } else { bars(at).bottom }, ..bars(at) };
            fit(cx, at, bars, keyboard);
            let left = (at.0, at.1 - keyboard);
            let mut parts = Vec::new();
            let field = cx.read(|cx| format!("tool:{}:field:0", v.read(cx).running().unwrap().feature));
            for id in ["act-cancel", "act-ok", field.leak()] {
                let b = cx.debug_bounds(id).unwrap_or_else(|| panic!("{at:?} {keyboard} no {id}"));
                assert!(inside(b, left, bars), "{at:?} {keyboard} {id} {b:?}");
                parts.push((id, b));
            }
            for (i, (a, x)) in parts.iter().enumerate() {
                for (b, y) in &parts[i + 1..] {
                    let both = x.intersect(y).size;
                    assert!(both.width <= px(0.) || both.height <= px(0.), "{at:?} {keyboard} {a} over {b}");
                }
            }
            assert_eq!(faults(cx, left), Vec::<String>::new(), "{at:?} {keyboard}");
        }
        cx.simulate_keystrokes("7 . 5");
        press(cx, "act-ok");
        let (running, distance) = cx.read(|cx| {
            let v = v.read(cx);
            (v.running().is_some(), v.doc().unwrap()["features"][1]["distance"].as_f64())
        });
        assert_eq!((running, distance), (false, Some(7.5)), "{at:?} OK takes what was typed");
        assert_eq!(open(&shell, cx), None, "{at:?} the tool's sheet goes with it");
        assert!(cx.debug_bounds("act-ok").is_none());
    }
}

#[test]
fn turning_the_window_keeps_the_tool_and_what_was_typed() {
    let mut app = TestAppContext::single();
    let Some((v, _, cx)) = in_a_value_box(&mut app) else { return };
    fit(cx, (891., 412.), Edges::default(), 210.);
    cx.simulate_keystrokes("6 . 2");
    for at in [(412., 891.), (600., 960.), (891., 412.)] {
        fit(cx, at, bars(at), 0.);
        assert!(cx.read(|cx| v.read(cx).running().is_some()), "{at:?}");
    }
    cx.simulate_keystrokes("5");
    press(cx, "act-ok");
    assert_eq!(cx.read(|cx| v.read(cx).doc().unwrap()["features"][1]["distance"].as_f64()), Some(6.25));
}

#[test]
fn no_language_pushes_a_bar_or_the_tools_buttons_out_of_a_phone() {
    for code in LANGUAGES {
        let mut app = TestAppContext::single();
        let Some((_, _, cx)) = in_a_value_box(&mut app) else { return };
        crate::i18n::speak(code);
        for at in SIZES {
            fit(cx, at, bars(at), 0.);
            let ids = ["bar-home", "compact-menu", "bar-undo", "bar-redo", "sheet-items", "sheet-side", "sheet-tool"];
            let mut end: Option<(Pixels, Pixels)> = None;
            for id in ids {
                let Some(b) = cx.debug_bounds(id) else {
                    assert_eq!(id, "sheet-tool", "{code} {at:?}");
                    continue;
                };
                assert!(inside(b, at, bars(at)), "{code} {at:?} {id} {b:?}");
                if let Some((right, top)) = end.filter(|(_, top)| (*top - b.top()).abs() < px(8.)) {
                    assert!(b.left() >= right - px(0.6), "{code} {at:?} {id} over its neighbor, {top:?}");
                }
                end = Some((b.right(), b.top()));
            }
            for id in ["act-cancel", "act-ok"] {
                let b = cx.debug_bounds(id).unwrap();
                assert!(inside(b, at, bars(at)), "{code} {at:?} {id} {b:?}");
            }
        }
        crate::i18n::speak("en");
    }
}

#[test]
fn the_pad_edits_the_extrude_field_without_the_system_keyboard() {
    let mut app = TestAppContext::single();
    let Some((v, _, cx)) = in_a_value_box(&mut app) else { return };
    let size = (891., 412.);
    fit(cx, size, bars(size), 0.);
    cx.update(|_, cx| crate::shell::numpad::set_mode(1, cx));
    let id = cx.read(|cx| format!("tool:{}:field:0", v.read(cx).running().unwrap().feature));
    let field = cx.debug_bounds(id.leak()).unwrap();
    cx.simulate_click(field.center(), Modifiers::none());
    settle(cx);
    let card = cx.debug_bounds("number-pad").expect("numeric field shows pad");
    assert!(inside(card, size, bars(size)));
    assert!(!card.contains(&field.center()));
    assert!(gpui::virtual_keyboard_held());
    let ok = cx.debug_bounds("pad-key-39").unwrap();
    let cancel = cx.debug_bounds("pad-key-38").unwrap();
    assert!(cancel.right() < ok.left() && ok.size.height >= px(44.));
    for page in ["pad-key-1", "pad-key-2", "pad-key-5", "pad-key-0"] {
        press(cx, page);
        assert_eq!(cx.debug_bounds("pad-key-39"), Some(ok));
        assert_eq!(cx.debug_bounds("pad-key-38"), Some(cancel));
        if page == "pad-key-5" {
            assert!(card.contains(&cx.debug_bounds("pad-key-36").unwrap().center()));
        }
    }
    for name in ["pad-key-17", "pad-key-6", "pad-key-25", "pad-key-13", "pad-key-39"] {
        press(cx, name);
    }
    assert_eq!(cx.read(|cx| v.read(cx).doc().unwrap()["features"][1]["distance"].as_f64()), Some(7.5));
    assert!(!gpui::virtual_keyboard_held());
    cx.update(|_, cx| crate::shell::numpad::set_mode(0, cx));
}
