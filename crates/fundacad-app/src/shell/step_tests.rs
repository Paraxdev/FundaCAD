use fundacad_client::Body;
use glam::Vec3;
use gpui::{point, px, Entity, KeyDownEvent, KeyUpEvent, Keystroke, Modifiers, TestAppContext, VisualTestContext};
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

fn keys(cx: &mut VisualTestContext, keys: &'static str) {
    for key in keys.split(' ') {
        cx.simulate_keystrokes(key);
        release(cx, key);
    }
}

fn release(cx: &mut VisualTestContext, key: &'static str) {
    cx.simulate_event(KeyUpEvent { keystroke: Keystroke::parse(key).unwrap() });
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
fn shift_turns_the_brackets_to_edges_vertices_and_planes_and_enter_on_a_plane_starts_a_sketch() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    keys(cx, "] shift-]");
    assert_eq!(lit(&shell, cx), None);
    assert_eq!(cx.read(|cx| shell.read(cx).items.geo.kind()), GeomKind::Edges);
    keys(cx, "] ] enter");
    assert_eq!(picks(&shell, cx), ["e:a:1"]);
    keys(cx, "} ]");
    assert_eq!(lit(&shell, cx).as_deref(), Some("v:a:0"));
    assert_eq!(said(&v, cx).as_deref(), Some("Lid: Vertex 1, X 3.5, Y -7.25, Z 1.5 mm"));
    keys(cx, "enter");
    assert_eq!((lit(&shell, cx).as_deref(), picks(&shell, cx).len()), (Some("v:a:0"), 1), "no tool takes it");
    assert!(cx.read(crate::overlay::toasts)[0].starts_with("A vertex is taken by Datum Point"));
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
fn a_tool_that_asks_for_points_steps_the_vertices_and_takes_them() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    cx.update(|_, cx| crate::shell::start_tool(&v, crate::tools::tool("datum-axis").unwrap(), cx));
    keys(cx, "] enter");
    assert!(cx.read(|cx| v.read(cx).point_picking()));
    keys(cx, "]");
    assert_eq!(lit(&shell, cx).as_deref(), Some("v:a:1"), "it goes on from the vertex taken");
    keys(cx, "enter");
    let axis = feature(&v, cx);
    assert_eq!(axis["type"], "datumAxis");
    let ends = cx.read(|cx| v.read(cx).doc().unwrap()["features"][0].to_string());
    assert!(ends.contains("start") && ends.contains("end"), "{ends}");
}

#[test]
fn the_pointer_going_down_the_vertex_rows_lights_each_one() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    run_id(cx, "browse-geometry");
    cx.update(|_, cx| {
        shell.update(cx, |s, cx| {
            s.items.geo.set_kind(GeomKind::Vertices);
            cx.notify();
        })
    });
    cx.run_until_parked();
    for tool in [None, Some("datum-axis")] {
        if let Some(tool) = tool {
            cx.update(|_, cx| crate::shell::start_tool(&v, crate::tools::tool(tool).unwrap(), cx));
            cx.run_until_parked();
        }
        let spot = |at| crate::tools::Spot { at, by: None };
        let (first, second) = (spot(Vec3::new(3.5, -7.25, 1.5)), spot(Vec3::new(9., 4., 2.5)));
        for (row, spot) in
            [("geo-v:a:0", &first), ("geo-v:a:1", &second), ("geo-v:a:0", &first), ("geo-v:a:1", &second)]
        {
            let at = cx.debug_bounds(row).expect(row).center();
            cx.simulate_mouse_move(at, None, Modifiers::none());
            cx.run_until_parked();
            assert!(cx.read(|cx| v.read(cx).spot_lit(spot)), "{row} {tool:?}");
        }
    }
    cx.simulate_mouse_move(point(px(811.), px(5.)), None, Modifiers::none());
    cx.run_until_parked();
    let last = crate::tools::Spot { at: Vec3::new(9., 4., 2.5), by: None };
    assert!(!cx.read(|cx| v.read(cx).spot_lit(&last)), "nor the one lit before the tool began");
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
fn n_goes_round_the_neighbors_of_a_face_until_enter_takes_one() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    keys(cx, "n");
    assert_eq!(lit(&shell, cx), None);
    assert!(cx.read(crate::overlay::toasts)[0].starts_with("Select a face first"));

    keys(cx, "] ]");
    let round = |face: u32, cx: &mut VisualTestContext| {
        let faces = cx.read(|cx| v.read(cx).face_neighbors("a", face));
        assert_eq!(faces.len(), 4, "{face}");
        faces.iter().map(|f| Some(format!("f:a:{f}"))).collect::<Vec<_>>()
    };
    let home = round(1, cx);
    for i in [0, 1, 2, 3, 0] {
        keys(cx, "n");
        assert_eq!(lit(&shell, cx), home[i], "{i}");
    }
    keys(cx, "shift-n");
    assert_eq!(lit(&shell, cx), home[3]);
    keys(cx, "space n");
    assert_eq!(lit(&shell, cx), home[0], "Space adds and stays with the face");
    assert_eq!(picks(&shell, cx), [home[3].clone().unwrap()]);
    keys(cx, "enter n");
    let taken: u32 = home[0].as_deref().unwrap()[4..].parse().unwrap();
    assert_eq!(lit(&shell, cx), round(taken, cx)[0], "Enter goes on from the face it took");
}

#[test]
fn a_step_to_a_face_out_of_sight_brings_the_camera_and_one_in_sight_does_not() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    let heading = |cx: &mut VisualTestContext| cx.read(|cx| v.read(cx).heading_camera());
    let start = heading(cx);
    let mut turned = 0;
    for _ in 0..6 {
        let before = heading(cx);
        keys(cx, "]");
        let face = lit(&shell, cx).unwrap()[4..].parse().unwrap();
        turned += usize::from(heading(cx) != before);
        let shown = cx.read(|cx| v.read(cx).face_in_sight("a", face));
        assert!(shown, "face {face}");
    }
    assert!((1..6).contains(&turned), "{turned} of the six from {start:?}");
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
        assert!(!fillet_state(&v, cx).0, "the next Enter applies it");
    }
}

/// `key` pressed and kept down, as the platform repeats it: X11 does not mark a repeat.
fn hold(cx: &mut VisualTestContext, key: &'static str, marked: bool) {
    for is_held in [false, marked, marked, marked] {
        let keystroke = Keystroke::parse(key).unwrap();
        cx.simulate_event(KeyDownEvent { keystroke, is_held, prefer_character_input: false });
        cx.run_until_parked();
    }
}

#[test]
fn a_held_key_takes_the_lit_row_once() {
    for marked in [true, false] {
        let mut app = TestAppContext::single();
        let Some((v, shell, cx)) = open(&mut app) else { return };
        keys(cx, "] ]");
        hold(cx, "space", marked);
        assert_eq!(picks(&shell, cx), ["f:a:1"]);
        release(cx, "space");
        hold(cx, "space", marked);
        assert_eq!(picks(&shell, cx), Vec::<String>::new(), "a second press takes it out");
        release(cx, "space");
        hold(cx, "]", marked);
        assert_eq!(lit(&shell, cx).as_deref(), Some("f:a:5"), "a held bracket walks on");

        keys(cx, "escape");
        run_id(cx, "fillet");
        keys(cx, "shift-] ]");
        hold(cx, "enter", marked);
        assert_eq!(fillet_state(&v, cx), (true, 1, true), "the repeats land in the value box and apply nothing");
        release(cx, "enter");
        hold(cx, "enter", marked);
        assert!(!fillet_state(&v, cx).0, "the next press applies it");
    }
}

#[test]
fn a_key_whose_release_went_to_another_window_or_after_another_key_takes_again() {
    let mut app = TestAppContext::single();
    let Some((_, shell, cx)) = open(&mut app) else { return };
    keys(cx, "] ]");
    hold(cx, "space", false);
    release(cx, "a");
    hold(cx, "space", false);
    assert_eq!(picks(&shell, cx), ["f:a:1"], "another key that comes up leaves it held");
    cx.deactivate_window();
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    hold(cx, "space", false);
    assert_eq!(picks(&shell, cx), Vec::<String>::new(), "the window lost the keyboard");
    cx.simulate_keystrokes("]");
    hold(cx, "space", false);
    assert_eq!(picks(&shell, cx), ["f:a:2"], "another key went down");
}

fn feature(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> serde_json::Value {
    cx.read(|cx| v.read(cx).doc().unwrap()["features"][0].clone())
}

fn said(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Option<String> {
    cx.read(|cx| v.read(cx).step_said())
}

#[test]
fn a_fillet_with_an_edge_takes_more_from_its_value_box_and_gives_them_back() {
    for id in ["fillet", "chamfer"] {
        let mut app = TestAppContext::single();
        let Some((v, shell, cx)) = open(&mut app) else { return };
        run_id(cx, id);
        keys(cx, "shift-] ] enter");
        assert_eq!(fillet_state(&v, cx), (true, 1, true), "{id}");
        let first = feature(&v, cx)["edges"][0].clone();
        keys(cx, "]");
        assert_eq!(lit(&shell, cx).as_deref(), Some("e:a:1"), "{id} goes on from the edge it took");
        keys(cx, "space");
        assert_eq!((fillet_state(&v, cx), lit(&shell, cx)), ((true, 2, true), None), "{id}");
        keys(cx, "] enter");
        assert_eq!(fillet_state(&v, cx), (true, 3, true), "{id}");
        keys(cx, "[ [ enter");
        assert_eq!(fillet_state(&v, cx), (true, 2, true), "{id} gives e:a:0 back");
        assert!(!feature(&v, cx)["edges"].as_array().unwrap().contains(&first), "{id}");
        keys(cx, "enter");
        assert_eq!(fillet_state(&v, cx), (false, 2, false), "{id} is applied once nothing is lit");
    }
}

/// The value and the picks of the running step.
fn valued(v: &Entity<Viewport>, cx: &mut VisualTestContext, value: &str, picks: &str) -> (Option<f64>, usize) {
    fillet_state(v, cx);
    let f = feature(v, cx);
    (f[value].as_f64(), f[picks].as_array().map_or(0, |a| a.len()))
}

#[test]
fn a_number_typed_after_a_second_pick_by_key_is_the_value() {
    for (id, first, value, picks) in [
        ("fillet", "shift-] ] enter", "radius", "edges"),
        ("chamfer", "shift-] ] enter", "distance", "edges"),
        ("shell", "] enter", "thickness", "faces"),
        ("draft", "] enter", "angle", "faces"),
        ("offset-face", "] enter", "distance", "faces"),
    ] {
        for take in ["enter", "space"] {
            let mut app = TestAppContext::single();
            let Some((v, _, cx)) = open(&mut app) else { return };
            run_id(cx, id);
            keys(cx, first);
            assert_eq!(valued(&v, cx, value, picks).1, 1, "{id}");
            keys(cx, "]");
            keys(cx, take);
            assert!(fillet_state(&v, cx).2, "{id} has the keyboard in its box after {take}");
            keys(cx, "3 . 5 enter");
            assert_eq!(valued(&v, cx, value, picks), (Some(3.5), 2), "{id} {take}");
            assert!(!fillet_state(&v, cx).0, "{id} {take} is applied");
            run_id(cx, "undo");
            assert_eq!(feature(&v, cx), json!(null), "{id} {take} is one undo step");
        }
    }
}

#[test]
fn a_number_typed_after_a_second_edge_by_mouse_is_the_value() {
    let mut app = TestAppContext::single();
    let Some((v, _, cx)) = open(&mut app) else { return };
    run_id(cx, "fillet");
    keys(cx, "shift-] ] enter");
    assert_eq!(fillet_state(&v, cx), (true, 1, true));
    let at = cx.read(|cx| v.read(cx).window_point(Vec3::new(3.5, -5.25, 1.5).lerp(Vec3::new(9., 4., 4.5), 0.85)));
    let at = at.expect("the edge is in view");
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_click(at, Modifiers::none());
    assert_eq!(fillet_state(&v, cx), (true, 2, true));
    keys(cx, "3 . 5 enter");
    assert_eq!((valued(&v, cx, "radius", "edges"), fillet_state(&v, cx).0), ((Some(3.5), 2), false));
}

#[test]
fn a_fillet_whose_only_edge_goes_back_by_key_waits_for_another() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    run_id(cx, "fillet");
    keys(cx, "shift-] ] enter ] [ space");
    assert_eq!(fillet_state(&v, cx).1, 0);
    keys(cx, "]");
    assert!(lit(&shell, cx).is_some(), "the brackets still reach the model");
    keys(cx, "enter");
    assert_eq!(fillet_state(&v, cx), (true, 1, true));
}

#[test]
fn a_value_typed_before_a_step_is_kept() {
    let mut app = TestAppContext::single();
    let Some((v, _, cx)) = open(&mut app) else { return };
    run_id(cx, "fillet");
    keys(cx, "shift-] ] enter");
    assert!(fillet_state(&v, cx).2);
    keys(cx, "3 . 5 ] enter");
    let f = feature(&v, cx);
    assert_eq!((f["radius"].as_f64(), f["edges"].as_array().unwrap().len()), (Some(3.5), 2));
}

#[test]
fn the_face_tools_take_more_faces_by_key() {
    for (id, field) in [("shell", "faces"), ("draft", "faces"), ("offset-face", "faces"), ("presspull", "face")] {
        let mut app = TestAppContext::single();
        let Some((v, shell, cx)) = open(&mut app) else { return };
        run_id(cx, id);
        let count = |cx: &mut VisualTestContext| match &feature(&v, cx)[field] {
            serde_json::Value::Array(a) => a.len(),
            serde_json::Value::Object(_) => 1,
            _ => 0,
        };
        keys(cx, "] enter");
        fillet_state(&v, cx);
        assert_eq!(count(cx), 1, "{id}");
        keys(cx, "] space");
        assert_eq!((count(cx), lit(&shell, cx)), (2, None), "{id}");
        assert!(cx.read(|cx| v.read(cx).running().is_some()), "{id}");
        if id != "presspull" {
            keys(cx, "[ ] space");
            assert_eq!(count(cx), 1, "{id} gives the second back");
        }
    }
}

#[test]
fn the_first_bracket_of_a_new_tool_lights_the_first_edge() {
    for (first, end) in [("shift-] ] ] enter", "enter"), ("shift-] ] ] enter", "escape"), ("shift-] ] enter", "enter")]
    {
        let mut app = TestAppContext::single();
        let Some((v, shell, cx)) = open(&mut app) else { return };
        run_id(cx, "fillet");
        keys(cx, first);
        assert_eq!(fillet_state(&v, cx), (true, 1, true), "{first}");
        keys(cx, end);
        assert!(!fillet_state(&v, cx).0, "{end} ends it");
        run_id(cx, "go-model");
        run_id(cx, "fillet");
        keys(cx, "]");
        assert_eq!(lit(&shell, cx).as_deref(), Some("e:a:0"), "{first} {end}");
    }
}

#[test]
fn a_tool_that_takes_no_more_picks_says_so_at_a_bracket() {
    let mut app = TestAppContext::single();
    let Some((v, shell, cx)) = open(&mut app) else { return };
    keys(cx, "] enter");
    run_id(cx, "move");
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    assert!(cx.read(|cx| v.read(cx).running().is_some() && !v.read(cx).takes_more()));
    let before = feature(&v, cx);
    keys(cx, "]");
    assert_eq!((said(&v, cx).as_deref(), lit(&shell, cx)), (Some("Finish the tool first"), None), "from its box");
    assert_eq!(feature(&v, cx), before);

    let canvas = cx.update(|_, cx| v.update(cx, |v, cx| v.canvas_focus(cx)));
    cx.update(|window, cx| {
        v.update(cx, |v, cx| v.say(String::new(), cx));
        window.focus(&canvas, cx);
    });
    keys(cx, "[");
    assert_eq!(said(&v, cx).as_deref(), Some("Finish the tool first"), "from the 3D view");
}
