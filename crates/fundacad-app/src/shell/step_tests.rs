use fundacad_client::Body;
use glam::Vec3;
use gpui::{point, px, Entity, KeyDownEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext};
use serde_json::json;
use std::prelude::v1::test;

use super::{bracket, walk};
use crate::commands::run;
use crate::items::geometry::GeomKind;
use crate::selection::Pick;
use crate::shell::regions::tests::{bare, with_bodies, Opened};
use crate::shell::Shell;
use crate::viewport::scene::tests::block;
use crate::viewport::Viewport;

/// `n` slanted edges of their own length.
fn edges(n: usize) -> fundacad_client::Edges {
    let points = (0..n).flat_map(|i| [3.5, i as f32 - 7.25, 1.5, 9., 4., 2.5 + i as f32]).collect();
    fundacad_client::Edges { points, counts: vec![2; n], ..Default::default() }
}

fn two() -> Vec<Body> {
    let a = Body {
        id: "a".into(),
        name: "Lid".into(),
        edges: edges(3),
        ..block(Vec3::new(3.5, -7.25, 1.5), Vec3::new(9., 4., 2.5), "ex1")
    };
    let b = Body {
        id: "b".into(),
        name: "Tray".into(),
        edges: edges(2),
        ..block(Vec3::new(-21., 2.25, -4.), Vec3::new(-6.5, 5., 8.75), "ex2")
    };
    vec![a, b]
}

fn open(app: &mut TestAppContext) -> Option<Opened<'_>> {
    let (v, shell, cx) = with_bodies(app, crate::files::new_document(), two())?;
    run_id(cx, "go-model");
    Some((v, shell, cx))
}

fn run_id(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| run(id, window, cx));
    cx.run_until_parked();
}

fn keys(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

fn lit(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Option<String> {
    cx.read(|cx| shell.read(cx).step.lit.as_ref().map(|l| l.row.key.clone()))
}

fn picks(shell: &Entity<Shell>, cx: &mut VisualTestContext) -> Vec<String> {
    cx.read(|cx| {
        let v = shell.read(cx).viewport.read(cx);
        let name = |p: &Pick| match p {
            Pick::Face { body, face, .. } => format!("f:{body}:{face}"),
            Pick::Edge { body, edge, .. } => format!("e:{body}:{edge}"),
            other => format!("{other:?}"),
        };
        v.selection().picks.iter().map(name).collect()
    })
}

#[test]
fn a_bracket_is_read_with_its_shift_whether_the_layout_reports_the_key_or_the_brace() {
    let read = |s: &'static str| bracket(&Keystroke::parse(s).unwrap());
    assert_eq!(read("]"), Some((true, false)));
    assert_eq!(read("["), Some((false, false)));
    assert_eq!(read("shift-]"), Some((true, true)));
    assert_eq!(read("}"), Some((true, true)));
    assert_eq!(read("{"), Some((false, true)));
    assert_eq!(read("ctrl-]"), None);
    assert_eq!(read("ctrl-alt-]"), Some((true, false)), "AltGr");
    assert_eq!(read("x"), None);
}

#[test]
fn the_walk_goes_over_empty_bodies_and_round_the_ends() {
    let counts = [2, 0, 3];
    let go = |at, first, forward| walk(at, first, 3, forward, |b| counts[b]);
    assert_eq!(go(None, 0, true), Some((0, 0)));
    assert_eq!(go(None, 0, false), Some((0, 1)));
    assert_eq!(go(None, 1, true), Some((2, 0)));
    assert_eq!(go(Some((0, 0)), 0, true), Some((0, 1)));
    assert_eq!(go(Some((0, 1)), 0, true), Some((2, 0)));
    assert_eq!(go(Some((2, 2)), 0, true), Some((0, 0)));
    assert_eq!(go(Some((0, 0)), 0, false), Some((2, 2)));
    assert_eq!(walk(None, 0, 2, true, |_| 0), None);
}

#[test]
fn brackets_light_faces_body_after_body_and_enter_and_space_take_them() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    let said = |cx: &mut VisualTestContext| cx.read(|cx| v.read(cx).step_said().unwrap_or_default());
    keys(cx, "]");
    assert_eq!(lit(&shell, cx).as_deref(), Some("f:a:0"));
    assert!(said(cx).starts_with("Lid: "), "{}", said(cx));
    assert_eq!(picks(&shell, cx), Vec::<String>::new(), "a light selects nothing");
    keys(cx, "] ] ] ] ] ]");
    assert_eq!(lit(&shell, cx).as_deref(), Some("f:b:0"));
    assert!(said(cx).starts_with("Tray: "), "{}", said(cx));
    keys(cx, "[");
    assert_eq!(lit(&shell, cx).as_deref(), Some("f:a:5"));
    keys(cx, "enter");
    assert_eq!(picks(&shell, cx), ["f:a:5"]);
    keys(cx, "[ space");
    assert_eq!(picks(&shell, cx), ["f:a:5", "f:a:4"]);
    keys(cx, "space");
    assert_eq!(picks(&shell, cx), ["f:a:5"], "Space again takes it out");
    keys(cx, "escape");
    assert_eq!((lit(&shell, cx), picks(&shell, cx)), (None, vec![]));
}

#[test]
fn shift_turns_the_brackets_to_edges_and_planes_and_enter_on_a_plane_starts_a_sketch() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    keys(cx, "] shift-]");
    assert_eq!(lit(&shell, cx), None);
    assert_eq!(cx.read(|cx| shell.read(cx).items.geo.kind()), GeomKind::Edges);
    keys(cx, "] ] enter");
    assert_eq!(picks(&shell, cx), ["e:a:1"]);
    keys(cx, "} ]");
    assert_eq!(lit(&shell, cx).as_deref(), Some("p:o:XY"));
    keys(cx, "] enter");
    assert_eq!(lit(&shell, cx), None);
    let plane = cx.read(|cx| {
        let v = v.read(cx);
        (v.sketching(), v.doc().unwrap()["features"][0]["plane"].clone())
    });
    assert_eq!(plane, (true, json!("XZ")));
    keys(cx, "]");
    assert_eq!(lit(&shell, cx), None, "an open sketch keeps the brackets");
}

#[test]
fn a_waiting_sketch_command_takes_the_lit_flat_face() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    cx.update(|_, cx| v.update(cx, |v, cx| v.wait_for_plane(cx)));
    keys(cx, "] ] enter");
    let (open, at) = cx.read(|cx| {
        let v = v.read(cx);
        (v.sketching(), v.doc().unwrap()["features"][0]["face"]["body"].clone())
    });
    assert_eq!((open, at, lit(&shell, cx)), (true, json!("a"), None));
}

#[test]
fn a_pointer_that_moves_a_rebuilt_body_and_a_part_that_takes_the_keyboard_put_the_light_out() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    keys(cx, "]");
    cx.simulate_mouse_move(point(px(811.), px(433.)), None, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(lit(&shell, cx), None, "the pointer moved");
    keys(cx, "]");
    cx.simulate_mouse_move(point(px(811.), px(433.)), None, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(lit(&shell, cx).as_deref(), Some("f:a:0"), "a pointer at rest keeps it");

    let again = two().into_iter().map(std::sync::Arc::new).collect();
    cx.update(|_, cx| v.update(cx, |v, cx| v.put_bodies(again, cx)));
    cx.run_until_parked();
    assert_eq!(lit(&shell, cx), None, "the body was rebuilt");

    keys(cx, "]");
    run_id(cx, "go-items");
    assert_eq!(lit(&shell, cx), None, "Items has the keyboard");
    keys(cx, "]");
    assert_eq!(lit(&shell, cx), None);
}

#[test]
fn a_lit_origin_plane_goes_out_when_another_document_opens() {
    for on_model in [true, false] {
        let mut app = TestAppContext::single();
        let Some((v, shell, cx)) = open(&mut app) else { return };
        if !on_model {
            cx.update(|window, cx| window.focus(&shell.read(cx).focus.clone(), cx));
        }
        keys(cx, "shift-[ ]");
        assert_eq!(lit(&shell, cx).as_deref(), Some("p:o:XY"));
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        assert_eq!(lit(&shell, cx).as_deref(), Some("p:o:XY"), "a redraw keeps it");
        cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
        cx.run_until_parked();
        assert_eq!(lit(&shell, cx), None, "keyboard on the model: {on_model}");
    }
}

#[test]
fn next_and_previous_select_from_the_selection_and_browse_opens_the_geometry_list() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    run_id(cx, "next-face");
    assert_eq!(picks(&shell, cx), ["f:a:0"]);
    run_id(cx, "next-face");
    assert_eq!(picks(&shell, cx), ["f:a:1"]);
    run_id(cx, "previous-face");
    run_id(cx, "previous-face");
    assert_eq!(picks(&shell, cx), ["f:b:5"]);
    run_id(cx, "next-edge");
    assert_eq!(picks(&shell, cx), ["e:b:0"], "the body worked on goes first");
    run_id(cx, "previous-edge");
    assert_eq!(picks(&shell, cx), ["e:a:2"]);

    run_id(cx, "browse-geometry");
    cx.read(|cx| {
        let s = shell.read(cx);
        assert_eq!((s.items_tab, s.items.geo.kind()), (1, GeomKind::Edges));
    });
    cx.update(|_, cx| v.update(cx, |v, cx| v.new_sketch(json!("YZ"), cx)));
    let before = picks(&shell, cx);
    run_id(cx, "next-face");
    assert_eq!(picks(&shell, cx), before);
    assert!(cx.read(|cx| crate::overlay::toasts(cx).iter().any(|s| s == "Finish the sketch first")));
}

#[test]
fn with_no_body_the_commands_say_so() {
    let mut app = TestAppContext::single();
    let (_, shell, cx) = bare(&mut app);
    run_id(cx, "next-face");
    assert_eq!(cx.read(crate::overlay::toasts), ["No body to step through"]);
    assert_eq!(picks(&shell, cx), Vec::<String>::new());
}

/// Whether the tool still runs, the edges of its step, and whether its value box has the keyboard.
fn fillet_state(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> (bool, usize, bool) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let typing = cx.update(|window, _| window.context_stack().iter().any(|c| c.contains("Input")));
    cx.read(|cx| {
        let v = v.read(cx);
        let edges = v.doc().unwrap()["features"][0]["edges"].as_array().map_or(0, |a| a.len());
        (v.running().is_some(), edges, typing)
    })
}

#[test]
fn enter_on_a_lit_edge_gives_it_to_fillet_and_leaves_it_running() {
    for take in ["enter", "space"] {
        let mut app = TestAppContext::single();
        let Some((v, _, cx)) = open(&mut app) else { return };
        run_id(cx, "fillet");
        keys(cx, "shift-] ]");
        keys(cx, take);
        assert_eq!(fillet_state(&v, cx), (true, 1, true), "{take}");
        keys(cx, "enter");
        assert_eq!(fillet_state(&v, cx).0, false, "the next Enter applies it");
    }
}

/// `key` pressed and kept down, as the platform repeats it.
fn hold(cx: &mut VisualTestContext, key: &str) {
    for is_held in [false, true, true, true] {
        let keystroke = Keystroke::parse(key).unwrap();
        cx.simulate_event(KeyDownEvent { keystroke, is_held, prefer_character_input: false });
        cx.run_until_parked();
    }
}

#[test]
fn a_held_key_takes_the_lit_row_once() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    keys(cx, "] ]");
    hold(cx, "space");
    assert_eq!(picks(&shell, cx), ["f:a:1"]);
    hold(cx, "space");
    assert_eq!(picks(&shell, cx), Vec::<String>::new(), "a second press takes it out");
    hold(cx, "]");
    assert_eq!(lit(&shell, cx).as_deref(), Some("f:a:5"), "a held bracket walks on");

    keys(cx, "escape");
    run_id(cx, "fillet");
    keys(cx, "shift-] ]");
    hold(cx, "enter");
    assert_eq!(fillet_state(&v, cx), (true, 1, true), "the repeats land in the value box and apply nothing");
}
