use gpui::{point, px, Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use glam::DVec2;

use super::{Viewport, BESIDE};
use crate::commands;
use crate::i18n;
use crate::shell::test_app::{open, wait};
use crate::sketch::{Editor, Tool};

pub(super) type View = Entity<Viewport>;

/// A flight moves only as frames are drawn.
pub(super) fn settle(v: &View, cx: &mut VisualTestContext) {
    for _ in 0..200 {
        cx.update(|window, _| window.refresh());
        cx.executor().advance_clock(std::time::Duration::from_millis(120));
        cx.run_until_parked();
        if !cx.update(|_, cx| v.read(cx).win.motion.moving()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(30));
    }
    panic!("the camera never came to rest");
}

pub(super) fn sketch_on_xy(v: &View, cx: &mut VisualTestContext) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.new_sketch(json!("XY"), cx)));
    settle(v, cx);
}

pub(super) fn spot(v: &View, cx: &mut VisualTestContext, x: f64, y: f64) -> Point<Pixels> {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let plane = v.sketch.as_ref().expect("a sketch is open").plane;
        v.to_screen(plane.to_3d(DVec2::new(x, y)).as_vec3()).expect("on screen")
    })
}

pub(super) fn click(cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::none());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

pub(super) fn click_on(v: &View, cx: &mut VisualTestContext, x: f64, y: f64) {
    let at = spot(v, cx, x, y);
    click(cx, at);
}

pub(super) fn keys(cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    cx.run_until_parked();
}

pub(super) fn run(cx: &mut VisualTestContext, id: &'static str) {
    cx.update(|window, cx| commands::run(id, window, cx));
    cx.run_until_parked();
}

pub(super) fn read<R>(v: &View, cx: &mut VisualTestContext, f: impl FnOnce(&Viewport) -> R) -> R {
    cx.update(|_, cx| f(v.read(cx)))
}

pub(super) fn editor<R>(v: &View, cx: &mut VisualTestContext, f: impl FnOnce(&Editor) -> R) -> R {
    read(v, cx, |v| f(v.sketch.as_ref().expect("a sketch is open")))
}

pub(super) fn features(v: &View, cx: &mut VisualTestContext) -> Vec<Value> {
    read(v, cx, |v| v.session.as_ref().unwrap().doc["features"].as_array().unwrap().clone())
}

pub(super) fn shapes(v: &View, cx: &mut VisualTestContext) -> usize {
    editor(v, cx, |e| e.entities.len())
}

/// Two joined lines, the chain then dropped with the Line tool still armed.
pub(super) fn corner(v: &View, cx: &mut VisualTestContext) {
    keys(cx, "l");
    click_on(v, cx, -31.0, -12.0);
    click_on(v, cx, 3.0, 9.0);
    click_on(v, cx, 27.0, -16.0);
    keys(cx, "escape");
    assert_eq!(shapes(v, cx), 2);
}

#[gpui::test]
fn undo_waits_for_a_held_sketch_gizmo(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    for x in [-21, 17] {
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                let e = v.sketch.as_mut().unwrap();
                let id = format!("c{}", e.entities.len() + 1);
                e.entities.push(json!({"id": id, "type": "circle", "x": x, "y": 3, "radius": 6}));
                e.resolve(false);
                v.commit_sketch("circle".into(), cx);
            })
        });
    }
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            let e = v.sketch.as_mut().unwrap();
            e.selected = vec!["c1".into()];
            e.arm(Tool::Move);
        })
    });
    let circles = |cx: &mut VisualTestContext| editor(&v, cx, |e| e.entities.clone());
    let before = circles(cx);
    let at = spot(&v, cx, -21.0, 3.0);
    let arrow = px(crate::viewport::gizmo::feel::MOVE_ARROW);
    let from = point(at.x + arrow * 0.5, at.y);
    let to = point(at.x + arrow, at.y);
    cx.simulate_mouse_move(from, None, Modifiers::none());
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::none());
    assert!(editor(&v, cx, |e| e.gizmo.is_some_and(|s| !s.is_identity())));
    keys(cx, "ctrl-z");
    assert_eq!(circles(cx), before, "the second circle went under the held handle");
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let moved = circles(cx);
    assert!(moved[0]["x"].as_f64().unwrap() > -21.0);
    assert_eq!(moved[1], before[1]);
    keys(cx, "ctrl-z");
    assert_eq!(circles(cx), before);
    keys(cx, "ctrl-y");
    assert_eq!(circles(cx), moved);
}

#[gpui::test]
fn undo_in_a_sketch_stops_where_it_was_opened(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let drawn = features(&v, cx);

    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(shapes(&v, cx), 0);
    keys(cx, "ctrl-z ctrl-z");
    assert_eq!(features(&v, cx).len(), 1, "the sketch itself stays");
    assert_eq!(read(&v, cx, |v| v.said.clone()), Some(i18n::t("sketch.mode.nothingToUndo")));
    keys(cx, "ctrl-y ctrl-y");
    assert_eq!(features(&v, cx), drawn);
    keys(cx, "ctrl-y");
    assert_eq!(read(&v, cx, |v| v.said.clone()), Some(i18n::t("sketch.mode.nothingToRedo")));

    run(cx, "finish-sketch");
    let id = drawn[0]["id"].as_str().unwrap().to_string();
    cx.update(|_, cx| v.update(cx, |v, cx| v.edit_sketch(&id, cx)));
    settle(&v, cx);
    keys(cx, "ctrl-z");
    assert_eq!(features(&v, cx), drawn, "work from before this edit is not undone from inside it");
    assert_eq!(read(&v, cx, |v| v.said.clone()), Some(i18n::t("sketch.mode.nothingToUndo")));

    keys(cx, "escape");
    assert!(read(&v, cx, |v| v.sketch.is_none()));
    keys(cx, "ctrl-z");
    assert_ne!(features(&v, cx), drawn, "outside the sketch the document history is open again");

    sketch_on_xy(&v, cx);
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    cx.run_until_parked();
    assert!(read(&v, cx, |v| v.sketch.is_none() && !v.can_undo() && !v.can_redo()));
}

#[gpui::test]
fn a_badge_takes_the_click_only_in_select(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let at = spot(&v, cx, 3.0, 9.0) + point(px(BESIDE.0), px(BESIDE.1));
    let constraints = editor(&v, cx, |e| e.constraints.clone());
    assert_eq!(editor(&v, cx, |e| e.tool), Tool::Line);
    assert_eq!(read(&v, cx, |v| v.glyph_at(at)), None);
    click(cx, at);
    assert_eq!(editor(&v, cx, |e| (e.clicks.len(), e.constraints.clone())), (1, constraints.clone()));

    keys(cx, "escape escape");
    assert_eq!(editor(&v, cx, |e| e.tool), Tool::Select);
    let badge = read(&v, cx, |v| v.glyph_at(at));
    assert!(badge.is_some(), "a badge sits beside the corner");
    click(cx, at);
    assert_ne!(editor(&v, cx, |e| e.constraints.clone()), constraints);
    keys(cx, "ctrl-z");
    assert_eq!(editor(&v, cx, |e| e.constraints.clone()), constraints);
}

#[gpui::test]
fn changing_the_tool_drops_the_open_dimension_field(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    keys(cx, "escape");
    for command in ["line", "horizontal", "midpoint"] {
        let key = editor(&v, cx, |e| e.dims(0.0).first().map(|d| d.key.clone())).unwrap_or_else(|| "d".into());
        cx.update(|_, cx| v.update(cx, |v, _| v.sketch_ui.typing = Some((key, "25".into()))));
        assert!(read(&v, cx, Viewport::sketch_typing));
        run(cx, command);
        assert!(!read(&v, cx, Viewport::sketch_typing), "{command}");
    }
    run(cx, "line");
    keys(cx, "r");
    assert_eq!(editor(&v, cx, |e| e.tool), Tool::Rectangle);
}

fn xy_tile(v: &View, cx: &mut VisualTestContext) -> Point<Pixels> {
    read(v, cx, |v| {
        let unit = v.tile_unit().expect("tiles show while picking") as f64;
        v.to_screen((crate::viewport::origin_tiles::tile_pose(0).centre * unit).as_vec3()).expect("on screen")
    })
}

#[gpui::test]
fn a_tool_key_outside_a_sketch_asks_for_the_plane_and_arms_after_it(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    // Slanted, so no side is square to the eye and the pick has to run.
    cx.update(|_, cx| v.update(cx, |v, _| (v.win.camera.yaw, v.win.camera.pitch) = (0.6, 0.5)));
    for first in ["l", "s l"] {
        keys(cx, first);
        assert!(read(&v, cx, |v| v.sketch.is_none() && v.sketch_ui.picking), "{first}");
        assert!(features(&v, cx).is_empty(), "{first}");
        let tile = xy_tile(&v, cx);
        click(cx, tile);
        assert_eq!(editor(&v, cx, |e| e.tool), Tool::Line, "{first}");
        keys(cx, "escape escape");
        keys(cx, "ctrl-z");
        run(cx, "finish-sketch");
        keys(cx, "ctrl-z");
        assert!(features(&v, cx).is_empty());
        cx.update(|_, cx| v.update(cx, |v, _| (v.win.camera.yaw, v.win.camera.pitch) = (0.6, 0.5)));
        settle(&v, cx);
    }
    // Esc and a plain S both forget the tool.
    for forget in ["escape s", "s"] {
        keys(cx, "r");
        keys(cx, forget);
        let tile = xy_tile(&v, cx);
        click(cx, tile);
        assert_eq!(editor(&v, cx, |e| e.tool), Tool::Select, "{forget}");
        run(cx, "finish-sketch");
        keys(cx, "ctrl-z");
        cx.update(|_, cx| v.update(cx, |v, _| (v.win.camera.yaw, v.win.camera.pitch) = (0.6, 0.5)));
        settle(&v, cx);
    }
}

#[gpui::test]
fn a_tool_key_with_a_face_selected_sketches_on_that_face(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let mut doc = crate::files::new_document();
    doc.insert(
        "features".into(),
        json!([{"id": "f1", "type": "box", "length": 30.0, "width": 18.0, "height": 12.0},
            {"id": "f2", "type": "move", "bodies": ["body1"], "dx": 7.0, "dy": -4.0, "dz": 3.0,
             "rx": 10.0, "ry": 20.0, "rz": 35.0}]),
    );
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    wait("the box", cx, |cx| v.read(cx).shows_model() && v.read(cx).message.is_none());
    settle(&v, cx);
    let face = read(&v, cx, |v| {
        let b = v.win.bounds;
        (50..150)
            .flat_map(|j| (50..150).map(move |i| (i, j)))
            .map(|(i, j)| b.origin + point(b.size.width * (i as f32 / 200.), b.size.height * (j as f32 / 200.)))
            .find(|at| {
                [(0., 0.), (-40., 0.), (40., 0.), (0., -40.), (0., 40.)]
                    .iter()
                    .all(|(x, y)| v.surface_hit(*at + point(px(*x), px(*y))).is_some())
                    && matches!(v.picks_ranked(*at, v.edge_reach()), (Some(_), None))
            })
            .expect("a face away from every edge")
    });
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            let picked = v.picks_ranked(face, v.edge_reach()).0.expect("a face");
            v.picking.selection.picks = vec![picked];
        })
    });
    let want = read(&v, cx, |v| v.selected_face_plane()).expect("a flat face is selected");
    keys(cx, "r");
    let made = features(&v, cx);
    assert_eq!(made.len(), 3);
    assert_eq!((&made[2]["plane"]["normal"], &made[2]["face"]), (&want["normal"], &want["face"]));
    assert_eq!(editor(&v, cx, |e| e.tool), Tool::Rectangle);
}

pub(super) fn type_size(cx: &mut VisualTestContext, size: &str) {
    for c in size.chars() {
        keys(cx, &c.to_string());
    }
    keys(cx, "enter");
}

#[gpui::test]
fn a_refused_fillet_says_why_and_keeps_the_two_lines(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let drawn = editor(&v, cx, |e| e.entities.clone());
    for (tool, id) in [("fillet-sketch", "arc"), ("chamfer-sketch", "line")] {
        run(cx, tool);
        click_on(&v, cx, -14.0, -1.5);
        click_on(&v, cx, 15.0, -3.5);
        assert!(editor(&v, cx, |e| e.entry.is_some()), "{tool}");
        for (size, why) in [("999", "sketch.keys.tooLarge"), ("0", "sketch.keys.needSize")] {
            type_size(cx, size);
            assert_eq!(read(&v, cx, |v| v.said.clone()), Some(i18n::t(why)), "{tool} {size}");
            assert_eq!(editor(&v, cx, |e| (e.entities.clone(), e.entry.is_some())), (drawn.clone(), true));
            for _ in size.chars() {
                keys(cx, "backspace");
            }
        }
        type_size(cx, "3");
        assert_eq!(shapes(&v, cx), 3, "{tool}");
        assert_eq!(editor(&v, cx, |e| e.entities[2]["type"].clone()), json!(id));
        keys(cx, "ctrl-z");
        assert_eq!(editor(&v, cx, |e| e.entities.clone()), drawn);
    }
}

#[gpui::test]
fn a_size_too_small_says_so_and_keeps_the_first_click(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    keys(cx, "r");
    click_on(&v, cx, -13.0, 8.0);
    click_on(&v, cx, -13.0, 8.0);
    assert_eq!(read(&v, cx, |v| v.said.clone()), Some(i18n::t("sketch.keys.tooSmall")));
    assert_eq!(editor(&v, cx, |e| (e.clicks.len(), e.entities.len())), (1, 0));
    click_on(&v, cx, 11.0, -9.0);
    assert_eq!(shapes(&v, cx), 1);
    keys(cx, "escape ctrl-z");
    assert_eq!(shapes(&v, cx), 0);
}

#[gpui::test]
fn a_zero_typed_for_the_shape_in_flight_says_why_and_keeps_the_click(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    let zero = Some(i18n::tr!("sketch.problem.notSize", value = 0));
    for tool in ["r", "c", "l"] {
        keys(cx, tool);
        click_on(&v, cx, -13.0, 8.0);
        let to = spot(&v, cx, 11.0, -9.0);
        cx.simulate_mouse_move(to, None, gpui::Modifiers::none());
        keys(cx, "0 enter");
        assert_eq!(read(&v, cx, |v| v.said.clone()), zero, "{tool}");
        assert_eq!(editor(&v, cx, |e| (e.clicks.len(), e.entities.len())), (1, 0), "{tool}");
        keys(cx, "backspace 0 . 0 0 0 2 enter");
        assert_eq!(read(&v, cx, |v| v.said.clone()), Some(i18n::t("sketch.keys.tooSmall")), "{tool}");
        assert_eq!(editor(&v, cx, |e| (e.clicks.len(), e.entities.len())), (1, 0), "{tool}");
        keys(cx, "backspace backspace backspace backspace backspace backspace 7 enter");
        assert_eq!(shapes(&v, cx), 1, "{tool}");
        keys(cx, "escape ctrl-z");
        assert_eq!(shapes(&v, cx), 0, "{tool}");
    }
}

#[gpui::test]
fn the_last_count_of_sides_stays_for_the_next_polygon_and_the_next_sketch(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let sides = |v: &View, cx: &mut VisualTestContext| {
        editor(v, cx, |e| e.entities.iter().map(|e| e["sides"].as_u64().unwrap()).collect::<Vec<_>>())
    };
    sketch_on_xy(&v, cx);
    run(cx, "polygon");
    click_on(&v, cx, -13.0, 8.0);
    keys(cx, "+ +");
    click_on(&v, cx, -4.0, 11.0);
    click_on(&v, cx, 17.0, 8.0);
    let to = spot(&v, cx, 24.0, 11.0);
    cx.simulate_mouse_move(to, None, Modifiers::none());
    keys(cx, "9 enter");
    assert_eq!(sides(&v, cx), [8, 8]);
    run(cx, "finish-sketch");
    sketch_on_xy(&v, cx);
    run(cx, "polygon");
    click_on(&v, cx, 13.0, -8.0);
    keys(cx, "-");
    click_on(&v, cx, 2.0, 3.0);
    assert_eq!(sides(&v, cx), [7]);
}

#[gpui::test]
fn three_clicks_in_a_slanted_row_draw_nothing_and_keep_two(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    for (tool, why) in [("arc", "straight"), ("circle3", "straight"), ("rectangle3", "tooSmall")] {
        for grid in [true, false] {
            cx.update(|_, cx| v.update(cx, |v, _| v.sketch.as_mut().unwrap().snap_grid = grid));
            run(cx, tool);
            for (x, y) in [(-10.0, -4.0), (6.0, 4.0), (22.0, 12.0)] {
                click_on(&v, cx, x, y);
            }
            let said = Some(i18n::t(&format!("sketch.keys.{why}")));
            assert_eq!(read(&v, cx, |v| v.said.clone()), said, "{tool} {grid}");
            assert_eq!(editor(&v, cx, |e| (e.clicks.len(), e.entities.clone())), (2, vec![]), "{tool} {grid}");
            click_on(&v, cx, 17.0, -9.0);
            assert_eq!(shapes(&v, cx), 1, "{tool} {grid}");
            keys(cx, "escape ctrl-z");
            assert_eq!(shapes(&v, cx), 0);
        }
    }
}

/// The last side back to the start runs within 3 degrees of an axis, which squaring would pull off the start.
#[gpui::test]
fn a_chain_clicked_back_on_its_start_closes_beside_an_axis(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let start = (-31.3, -12.2);
    for (grid, corners) in [
        (false, [(3.1, 19.4), (27.7, -10.3)]),
        (false, [(24.4, 6.1), (-29.4, 28.3)]),
        (true, [(3.0, 20.0), (28.0, -10.0)]),
    ] {
        sketch_on_xy(&v, cx);
        let snap = |v: &View, cx: &mut VisualTestContext, on| {
            cx.update(|_, cx| v.update(cx, |v, _| v.sketch.as_mut().unwrap().snap_grid = on));
        };
        snap(&v, cx, false);
        keys(cx, "l");
        click_on(&v, cx, -45.4, 21.6);
        click_on(&v, cx, start.0, start.1);
        keys(cx, "escape");
        snap(&v, cx, grid);
        for (x, y) in [start, corners[0], corners[1]] {
            click_on(&v, cx, x, y);
        }
        let at = spot(&v, cx, start.0, start.1);
        cx.simulate_mouse_move(at, None, Modifiers::none());
        let (shown, hint) = editor(&v, cx, |e| (e.preview().unwrap(), e.line_axis_hint()));
        click(cx, at);
        let (clicks, all, rules) = editor(&v, cx, |e| (e.clicks.len(), e.entities.clone(), e.constraints.clone()));
        assert_eq!((clicks, all.len(), hint), (0, 4, None), "{corners:?}");
        let last = &all[3];
        assert_eq!([&last["x2"], &last["y2"]], [&all[0]["x2"], &all[0]["y2"]], "{corners:?}");
        assert_eq!([&shown["x2"], &shown["y2"]], [&last["x2"], &last["y2"]], "the preview shows the same end");
        assert!(rules.iter().any(|c| c["type"] == "coincident" && c["e1"] == last["id"] && c["p1"] == 1), "{rules:?}");
        assert!(!rules.iter().any(|c| c["line"] == last["id"]), "{rules:?}");
        keys(cx, "escape");
        run(cx, "finish-sketch");
    }
}

#[gpui::test]
fn a_chain_closed_exactly_on_an_axis_keeps_it(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    keys(cx, "l");
    for (x, y) in [(-31.0, -12.0), (3.0, 19.0), (27.0, -12.0), (-31.0, -12.0)] {
        click_on(&v, cx, x, y);
    }
    let (clicks, last, rules) =
        editor(&v, cx, |e| (e.clicks.len(), e.entities[2]["id"].clone(), e.constraints.clone()));
    assert_eq!(clicks, 0);
    assert!(rules.iter().any(|c| c["type"] == "horizontal" && c["line"] == last), "{rules:?}");
    assert!(rules.iter().any(|c| c["type"] == "coincident" && c["e1"] == last && c["p1"] == 1), "{rules:?}");
}

#[gpui::test]
fn opening_a_document_ends_the_plane_pick_and_forgets_its_tool(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    cx.update(|_, cx| v.update(cx, |v, _| (v.win.camera.yaw, v.win.camera.pitch) = (0.6, 0.5)));
    keys(cx, "l");
    assert!(read(&v, cx, |v| v.sketch_ui.picking && v.sketch_ui.armed == Some(Tool::Line)));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    cx.run_until_parked();
    assert!(read(&v, cx, |v| !v.sketch_ui.picking && v.sketch_ui.armed.is_none()));
}

#[gpui::test]
fn a_comma_typed_in_a_fillet_size_is_a_decimal_mark(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let mut arcs = Vec::new();
    for size in ["2,5", "2.5"] {
        run(cx, "fillet-sketch");
        click_on(&v, cx, -14.0, -1.5);
        click_on(&v, cx, 15.0, -3.5);
        type_size(cx, size);
        arcs.push(editor(&v, cx, |e| e.entities[2].clone()));
        let arc = &arcs[arcs.len() - 1];
        let p = |x: &str, y: &str| DVec2::new(arc[x].as_f64().unwrap(), arc[y].as_f64().unwrap());
        let (a, b, m) = (p("x1", "y1"), p("x2", "y2"), p("mx", "my"));
        let r = a.distance(b) * b.distance(m) * m.distance(a) / (2.0 * (b - a).perp_dot(m - a).abs());
        assert!((r - 2.5).abs() < 0.02, "{size} made {r}");
        keys(cx, "ctrl-z");
    }
    assert_eq!(arcs[0], arcs[1]);
}

#[gpui::test]
fn a_lit_badge_goes_dark_as_a_tool_is_armed(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let at = spot(&v, cx, 3.0, 9.0) + point(px(BESIDE.0), px(BESIDE.1));
    for key in ["l", "r"] {
        keys(cx, "escape");
        assert_eq!(editor(&v, cx, |e| e.tool), Tool::Select);
        cx.simulate_mouse_move(at + point(px(90.), px(70.)), None, Modifiers::none());
        cx.simulate_mouse_move(at, None, Modifiers::none());
        cx.run_until_parked();
        assert!(read(&v, cx, |v| v.sketch_ui.glyph_hover.is_some() && v.sketch_ui.lit.is_some()));
        keys(cx, key);
        assert!(read(&v, cx, |v| v.sketch_ui.glyph_hover.is_none() && v.sketch_ui.lit.is_none()), "{key}");
    }
}

#[gpui::test]
fn a_palette_row_that_goes_away_under_the_pointer_leaves_nothing_lit(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    sketch_on_xy(&v, cx);
    corner(&v, cx);
    let lit = |cx: &mut VisualTestContext| read(&v, cx, |v| v.sketch_ui.lit.clone());
    for row in ["rel-0", "palette-held"] {
        let at = cx.debug_bounds(row).unwrap_or_else(|| panic!("no {row}")).center();
        cx.simulate_mouse_move(at, None, Modifiers::none());
        cx.run_until_parked();
        assert!(lit(cx).is_some_and(|(_, ids)| !ids.is_empty()), "{row}");
        for _ in 0..8 {
            if shapes(&v, cx) > 0 {
                keys(cx, "ctrl-z");
            }
        }
        cx.run_until_parked();
        assert_eq!(lit(cx), None, "{row}");
        corner(&v, cx);
    }
}
