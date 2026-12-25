use gpui::{point, px, Modifiers, MouseButton, TestAppContext, VisualTestContext};
use serde_json::json;

use super::polish_tests::{click, editor, keys, run, sketch_on_xy, spot, View};
use crate::shell::test_app::{open, wait};
use crate::sketch::text::cache_key;

/// A slanted text placed off origin with its letters laid out by the engine, and a point on its block.
fn placed(v: &View, cx: &mut VisualTestContext) -> glam::DVec2 {
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.sketch_do(cx, |e| {
                e.entities.push(json!({"type": "text", "id": "text1", "text": "HAM", "x": 6.5, "y": -9.25,
                    "height": 14, "angle": 25, "style": "regular", "align": "left"}));
                Some("text".into())
            })
        })
    });
    wait("the letters", cx, |cx| {
        v.read(cx).sketch.as_ref().is_some_and(|e| e.texts.contains_key(&cache_key(&e.entities[0])))
    });
    editor(v, cx, |e| {
        let pts = e.outlines().remove(0).1;
        pts.iter().sum::<glam::DVec2>() / pts.len() as f64
    })
}

#[gpui::test]
fn a_click_selects_a_placed_text_and_delete_takes_it_out_in_one_step(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let mid = placed(&v, cx);
    let at = spot(&v, cx, mid.x, mid.y);
    click(cx, at);
    assert_eq!(editor(&v, cx, |e| e.selected.clone()), ["text1"]);
    keys(cx, "delete");
    assert_eq!(editor(&v, cx, |e| e.entities.len()), 0);
    keys(cx, "ctrl-z");
    assert_eq!(editor(&v, cx, |e| e.entities[0]["text"].clone()), "HAM");
}

#[gpui::test]
fn a_box_round_a_text_selects_it_and_one_over_half_only_leftward(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let mid = placed(&v, cx);
    let (lo, hi) = editor(&v, cx, |e| {
        let pts = e.outlines().remove(0).1;
        pts.iter().fold((mid, mid), |(lo, hi), q| (lo.min(*q), hi.max(*q)))
    });
    let mut boxed = |a: (f64, f64), b: (f64, f64)| {
        let far = point(px(8.), px(8.));
        let (a, b) = (spot(&v, cx, a.0, a.1), spot(&v, cx, b.0, b.1));
        let (a, b) = if a.x < b.x { (a - far, b + far) } else { (a + far, b - far) };
        cx.simulate_mouse_move(a, None, Modifiers::none());
        cx.simulate_mouse_down(a, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(b, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(b, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        editor(&v, cx, |e| e.selected.clone())
    };
    assert_eq!(boxed((lo.x, hi.y), (hi.x, lo.y)), ["text1"]);
    assert!(boxed((lo.x, hi.y), (mid.x, lo.y)).is_empty());
    assert_eq!(boxed((mid.x, lo.y), (lo.x, hi.y)), ["text1"]);
}

#[gpui::test]
fn a_line_and_a_text_follow_a_drag_by_their_body_as_one_step_each(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let mid = placed(&v, cx);
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.sketch_do(cx, |e| {
                e.entities.push(json!({"type": "line", "id": "line1", "x1": -34, "y1": -13, "x2": -10, "y2": 19}));
                e.resolve(false);
                Some("line".into())
            })
        })
    });
    let was = editor(&v, cx, |e| e.entities.clone());
    for (i, from, keys_of) in [(1, glam::DVec2::new(-22.0, 3.0), ["x2", "y2"]), (0, mid, ["x", "y"])] {
        let by = glam::DVec2::new(4.5, -6.25);
        let (a, b) = (spot(&v, cx, from.x, from.y), spot(&v, cx, from.x + by.x, from.y + by.y));
        cx.simulate_mouse_move(a, None, Modifiers::none());
        cx.simulate_mouse_down(a, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(b, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_up(b, MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        let now = editor(&v, cx, |e| e.entities.clone());
        for (k, d) in keys_of.into_iter().zip([by.x, by.y]) {
            let gone = now[i][k].as_f64().unwrap() - was[i][k].as_f64().unwrap();
            assert!((gone - d).abs() < 0.02, "{k} went {gone}, not {d}");
        }
        assert_eq!(now[1 - i], was[1 - i]);
        assert_eq!(editor(&v, cx, |e| e.selected.clone()), [was[i]["id"].as_str().unwrap()]);
        keys(cx, "ctrl-z");
        assert_eq!(editor(&v, cx, |e| e.entities.clone()), was);
    }
}

#[gpui::test]
fn add_waits_for_words_and_an_emptied_text_stays_open(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let mid = placed(&v, cx);
    let was = editor(&v, cx, |e| e.entities.clone());
    let add = |cx: &mut VisualTestContext| {
        let at = cx.debug_bounds("text-add").expect("the form is open").center();
        click(cx, at);
    };
    let open = |cx: &mut VisualTestContext| cx.update(|_, cx| v.read(cx).text_form_open());
    run(cx, "text");
    let at = spot(&v, cx, mid.x, mid.y);
    click(cx, at);
    assert!(open(cx));
    for blank in ["backspace", "space"] {
        keys(cx, blank);
        add(cx);
        keys(cx, "ctrl-enter");
        assert!(open(cx), "{blank}");
        assert_eq!(editor(&v, cx, |e| e.entities.clone()), was, "{blank}");
    }
    cx.simulate_input("OAK");
    add(cx);
    assert!(!open(cx));
    assert_eq!(editor(&v, cx, |e| (e.entities.len(), e.entities[0]["text"].clone())), (1, " OAK".into()));
}

#[gpui::test]
fn a_list_of_the_form_gives_the_keys_back_to_the_field_typed_in(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let mid = placed(&v, cx);
    let at = spot(&v, cx, mid.x + 31.0, mid.y + 23.0);
    let was = editor(&v, cx, |e| e.entities.clone());
    let open = |cx: &mut VisualTestContext| cx.update(|_, cx| v.read(cx).text_form_open());
    let center = |cx: &mut VisualTestContext, id: String| cx.debug_bounds(id.leak()).expect("drawn").center();
    for (select, row, align) in [("text-align", 1, "center"), ("text-font", 0, "left")] {
        for close in ["row", "trigger", "elsewhere", "enter", "escape"] {
            let case = format!("{select} closed by {close}");
            run(cx, "text");
            click(cx, at);
            assert!(open(cx), "{case}");
            cx.simulate_input("OAK");
            let trigger = center(cx, select.into());
            click(cx, trigger);
            assert!(cx.update(|_, cx| crate::ui::select::is_open(cx)), "{case}");
            match close {
                "row" => {
                    let list = crate::ui::look::child_id(&select.into(), 1);
                    let to = center(cx, crate::ui::look::child_id(&list, row).to_string());
                    click(cx, to);
                }
                "trigger" => click(cx, trigger),
                "elsewhere" => click(cx, at + point(px(-60.), px(-60.))),
                key => keys(cx, key),
            }
            assert!(!cx.update(|_, cx| crate::ui::select::is_open(cx)), "{case}");
            cx.simulate_input("l");
            assert!(open(cx), "{case}");
            keys(cx, "tab");
            cx.simulate_input("23");
            keys(cx, "ctrl-enter");
            assert!(!open(cx), "{case}");
            let now = editor(&v, cx, |e| e.entities.clone());
            assert_eq!(now.len(), was.len() + 1, "{case}");
            let added = now.last().unwrap();
            assert_eq!((&added["text"], &added["height"]), (&json!("OAKl"), &json!(23.0)), "{case}");
            if close == "row" {
                assert_eq!(added["align"], align, "{case}");
            }
            keys(cx, "ctrl-z");
            assert_eq!(editor(&v, cx, |e| e.entities.clone()), was, "{case}");
        }
    }
}

#[gpui::test]
fn tab_in_the_text_moves_to_the_size_and_shift_tab_to_the_width(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let mid = placed(&v, cx);
    let at = spot(&v, cx, mid.x + 31.0, mid.y + 23.0);
    let mut added = |key: &str| {
        run(cx, "text");
        click(cx, at);
        cx.simulate_input("OAK");
        keys(cx, key);
        cx.simulate_input("17.5");
        keys(cx, "ctrl-enter");
        let e = editor(&v, cx, |e| e.entities.last().unwrap().clone());
        keys(cx, "ctrl-z");
        [e["text"].clone(), e["height"].clone(), e["boxWidth"].clone()]
    };
    assert_eq!(added("tab"), [json!("OAK"), json!(17.5), json!(null)]);
    assert_eq!(added("shift-tab"), [json!("OAK"), json!(10.0), json!(17.5)]);
}
