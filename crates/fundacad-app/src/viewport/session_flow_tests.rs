use fundacad_core::body_ids::same_but_map;
use glam::{DVec3, Vec3};
use gpui::{
    point, px, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, TestAppContext,
    VisualTestContext,
};
use serde_json::{json, Value};

use crate::selection::{Pick, PickKind};
use crate::shell::test_app::{open, wait};
use crate::viewport::finger_tests::Hand;
use crate::viewport::gizmo::Handle;
use crate::viewport::Viewport;

#[path = "divide_flow_tests.rs"]
mod divide;
#[path = "hole_flow_tests.rs"]
mod hole;
#[path = "posts_flow_tests.rs"]
mod posts;
#[path = "repick_flow_tests.rs"]
mod repick;
#[path = "sketch_move_flow_tests.rs"]
mod sketch_move;
#[path = "split_flow_tests.rs"]
mod split;

const ORIGIN: [f64; 3] = [10.0, -20.0, 30.0];

fn plane() -> Value {
    let normal = DVec3::new(0.0, -0.6, 0.8);
    json!({"origin": ORIGIN, "normal": [normal.x, normal.y, normal.z], "xdir": [1.0, 0.0, 0.0]})
}

/// A turned box "body1", a slanted sketch beside it, then `more`.
fn doc(more: &[Value]) -> crate::tools::Doc {
    let mut features = vec![
        json!({"id": "f1", "type": "box", "length": 30.0, "width": 24.0, "height": 20.0}),
        json!({"id": "f2", "type": "move", "bodies": ["body1"], "dx": 7.0, "dy": -4.0, "dz": 3.0, "rz": 12.0}),
        json!({"id": "s1", "type": "sketch", "plane": plane(), "entities":
            [{"id": "a", "type": "rectangle", "x": 12.0, "y": 3.0, "width": 14.0, "height": 9.0}]}),
    ];
    features.extend_from_slice(more);
    let mut doc = crate::files::new_document();
    doc.insert("features".into(), Value::Array(features));
    doc
}

fn settled(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    wait("the engine", cx, |cx| {
        let v = v.read(cx);
        v.shows_model() && !v.building()
    });
}

fn load(v: &Entity<Viewport>, cx: &mut VisualTestContext, doc: crate::tools::Doc) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    settled(v, cx);
}

fn features(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Value {
    cx.update(|_, cx| v.read(cx).doc().unwrap()["features"].clone())
}

fn step(v: &Entity<Viewport>, cx: &mut VisualTestContext, id: &str) -> Value {
    features(v, cx).as_array().unwrap().iter().find(|f| f["id"] == id).cloned().unwrap()
}

fn running(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Option<(String, Option<&'static str>)> {
    cx.update(|_, cx| {
        let v = v.read(cx);
        v.running().map(|r| (r.feature.clone(), v.arm().map(|a| a.field)))
    })
}

fn keys(v: &Entity<Viewport>, cx: &mut VisualTestContext, keys: &str) {
    cx.simulate_keystrokes(keys);
    settled(v, cx);
}

fn undo(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    settled(v, cx);
}

fn click(v: &Entity<Viewport>, cx: &mut VisualTestContext, at: Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    settled(v, cx);
}

fn double_click(v: &Entity<Viewport>, cx: &mut VisualTestContext, at: Point<Pixels>) {
    click(v, cx, at);
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    cx.simulate_event(MouseDownEvent { position: at, button, modifiers, click_count: 2, first_mouse: false });
    cx.simulate_event(MouseUpEvent { position: at, button, modifiers, click_count: 2 });
    settled(v, cx);
}

fn chip(v: &Entity<Viewport>, cx: &mut VisualTestContext, n: &'static str) {
    let at = cx.debug_bounds(n).expect(n).center();
    cx.simulate_click(at, Modifiers::default());
    settled(v, cx);
}

/// A spot whose pick passes `want`, away from the edges of what it names.
fn spot(v: &Entity<Viewport>, cx: &mut VisualTestContext, want: impl Fn(&Pick) -> bool) -> (Point<Pixels>, Pick) {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let b = v.win.bounds;
        let at = |at| match v.picks_ranked(at, v.edge_reach()) {
            (Some(p), None) if want(&p) => Some(p),
            _ => None,
        };
        (10..70)
            .flat_map(|j| (10..70).map(move |i| (i, j)))
            .map(|(i, j)| b.origin + point(b.size.width * (i as f32 / 80.), b.size.height * (j as f32 / 80.)))
            .filter(|p| {
                [(-6., 0.), (6., 0.), (0., -6.), (0., 6.)].iter().all(|(x, y)| at(*p + point(px(*x), px(*y))).is_some())
            })
            .find_map(|p| at(p).map(|pick| (p, pick)))
            .expect("a spot")
    })
}

fn top_of(body: &'static str) -> impl Fn(&Pick) -> bool {
    move |p| matches!(p, Pick::Face { body: b, normal, .. } if b == body && normal[2] > 0.9)
}

fn start(v: &Entity<Viewport>, cx: &mut VisualTestContext, tool: &str) {
    cx.update(|_, cx| crate::shell::start_tool(v, crate::tools::tool(tool).unwrap(), cx));
    settled(v, cx);
}

fn open_step(v: &Entity<Viewport>, cx: &mut VisualTestContext, id: &str) -> bool {
    let opened = cx.update(|window, cx| v.update(cx, |v, cx| v.open_step(id, window, cx)));
    settled(v, cx);
    opened
}

fn other_document_ends_the_tool(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(crate::files::new_document(), cx)).unwrap());
    cx.run_until_parked();
    assert_eq!(running(v, cx), None);
    assert_eq!(features(v, cx), json!([]));
}

#[gpui::test]
fn a_double_clicked_extrude_opens_its_tool_again(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    load(&v, cx, doc(&[json!({"id": "e1", "type": "extrude", "sketch": "s1", "distance": 6.0, "operation": "new"})]));
    let was = features(&v, cx);
    let (at, _) = spot(&v, cx, |p| matches!(p, Pick::Face { body, .. } if body == "body2"));
    double_click(&v, cx, at);
    assert_eq!(running(&v, cx), Some(("e1".into(), None)));
    keys(&v, cx, "escape");
    assert_eq!((running(&v, cx), features(&v, cx)), (None, was.clone()));

    assert!(open_step(&v, cx, "e1"));
    keys(&v, cx, "9 enter");
    assert_eq!((running(&v, cx), step(&v, cx, "e1")["distance"].as_f64()), (None, Some(9.0)));
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);

    assert!(open_step(&v, cx, "e1"));
    other_document_ends_the_tool(&v, cx);
}

#[gpui::test]
fn a_revolve_a_datum_plane_and_a_hole_open_their_tools_again(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    load(&v, cx, doc(&[]));
    let (_, face) = spot(&v, cx, top_of("body1"));
    let Pick::Face { point: on, .. } = face else { unreachable!() };
    let more = [
        json!({"id": "r1", "type": "revolve", "sketch": "s1", "angle": 200.0, "operation": "new",
            "axis": {"origin": ORIGIN, "dir": [1.0, 0.0, 0.0]}}),
        json!({"id": "d1", "type": "datumPlane", "plane": plane(), "offset": 5.0}),
        json!({"id": "h1", "type": "hole", "holeType": "simple", "standard": "clearance", "size": "M3",
            "fit": "normal", "extent": "through", "depth": 10, "face": face.selector().unwrap(), "points": [on]}),
    ];
    load(&v, cx, doc(&more));
    let was = features(&v, cx);
    for (id, arm) in [("r1", None), ("d1", None), ("h1", Some("points"))] {
        assert!(open_step(&v, cx, id), "{id}");
        assert_eq!(running(&v, cx), Some((id.into(), arm)));
        keys(&v, cx, "escape");
        assert_eq!((running(&v, cx), features(&v, cx)), (None, was.clone()), "{id}");
    }
    assert!(open_step(&v, cx, "h1"));
    let (at, _) = spot(&v, cx, |p| {
        matches!(p, Pick::Face { body, point, normal, .. }
        if body == "body1" && normal[2] > 0.9 && Vec3::from(*point).distance(Vec3::from(on)) > 8.0)
    });
    click(&v, cx, at);
    assert_eq!(step(&v, cx, "h1")["points"].as_array().unwrap().len(), 2);
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(true, cx)));
    settled(&v, cx);
    assert_eq!(running(&v, cx), None);
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);
    assert!(open_step(&v, cx, "d1"));
    other_document_ends_the_tool(&v, cx);
}

#[gpui::test]
fn a_sweep_a_loft_and_a_split_open_their_tools_again(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let circle = |id: &str, z: f64| {
        json!({"id": id, "type": "sketch", "plane": {"origin": [0.0, 0.0, z], "normal": [0.0, 0.0, 1.0], "xdir": [1.0, 0.0, 0.0]},
            "entities": [{"id": "c", "type": "circle", "x": 0.0, "y": 0.0, "radius": 5.0}]})
    };
    let line = json!({"id": "p1", "type": "sketch", "plane": "XZ",
        "entities": [{"id": "l", "type": "line", "x1": 0.0, "y1": 0.0, "x2": 0.0, "y2": 30.0}]});
    let profile = |sketch: &str, z: f64| json!({"sketch": sketch, "region": [0.0, 0.0, z]});
    let steps = json!([circle("a", 0.0), circle("b", 20.0), line,
        {"id": "w1", "type": "sweep", "profile": "a", "region": [0.0, 0.0, 0.0], "path": "p1", "operation": "new"},
        {"id": "l1", "type": "loft", "profiles": [profile("a", 0.0), profile("b", 20.0)], "operation": "new"},
        {"id": "t1", "type": "split", "plane": "XY", "offset": 10.0, "keep": "both", "groupSides": true}]);
    let mut all = crate::files::new_document();
    all.insert("features".into(), steps);
    load(&v, cx, all);
    let was = features(&v, cx);
    for id in ["w1", "l1", "t1"] {
        assert!(open_step(&v, cx, id), "{id}");
        assert_eq!(running(&v, cx), Some((id.into(), None)));
        keys(&v, cx, "escape");
        assert_eq!((running(&v, cx), features(&v, cx)), (None, was.clone()), "{id}");
    }
    assert!(open_step(&v, cx, "t1"));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let edit = |doc: &mut crate::tools::Doc| {
                crate::tools::feature_mut(doc, "t1").map(|f| _ = f.insert("keep".into(), json!("top")))
            };
            v.edit_in_tool(edit, cx)
        })
    })
    .unwrap();
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(true, cx)));
    settled(&v, cx);
    assert_eq!((running(&v, cx), &step(&v, cx, "t1")["keep"]), (None, &json!("top")));
    undo(&v, cx);
    assert_eq!(features(&v, cx), was, "one undo step");
}

#[gpui::test]
fn an_extrude_accepted_with_no_depth_records_nothing(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    load(&v, cx, doc(&[]));
    let was = features(&v, cx);
    // (15, 5) in the slanted sketch, inside its rectangle.
    let inside = Vec3::new(25.0, -16.0, 33.0);
    let at = cx.update(|_, cx| v.read(cx).to_screen(inside).unwrap());
    let area = |v: &Entity<Viewport>, cx: &mut VisualTestContext| {
        start(v, cx, "extrude");
        click(v, cx, at);
        let id = running(v, cx).unwrap().0;
        assert_eq!(step(v, cx, &id)["regions"].as_array().map(Vec::len), Some(1));
        id
    };
    let id = area(&v, cx);
    keys(&v, cx, "enter");
    assert_eq!(running(&v, cx).map(|r| r.0), Some(id));
    keys(&v, cx, "escape");
    assert_eq!((running(&v, cx), features(&v, cx)), (None, was.clone()));

    load(&v, cx, doc(&[]));
    area(&v, cx);
    assert!(cx.update(|_, cx| v.update(cx, |v, cx| v.end_editing(cx))));
    settled(&v, cx);
    assert_eq!((running(&v, cx), features(&v, cx)), (None, was.clone()));

    load(&v, cx, doc(&[]));
    area(&v, cx);
    keys(&v, cx, "4 enter");
    assert_eq!(running(&v, cx), None);
    assert_eq!(features(&v, cx).as_array().unwrap().len(), 4);
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);
    load(&v, cx, doc(&[]));
    area(&v, cx);
    other_document_ends_the_tool(&v, cx);
}

#[gpui::test]
fn an_extrude_with_no_depth_yet_shows_no_error(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let said = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let v = v.read(cx);
            let wrong: Vec<String> = v.issues.iter().filter(|i| !i.note).map(|i| i.message.clone()).collect();
            (v.message.clone(), wrong)
        })
    };
    load(&v, cx, doc(&[]));
    start(&v, cx, "extrude");
    let at = cx.update(|_, cx| v.read(cx).to_screen(Vec3::new(25.0, -16.0, 33.0)).unwrap());
    click(&v, cx, at);
    assert_eq!(said(cx), (None, vec![]));
    for depth in [4.0, 0.0] {
        let id = running(&v, cx).unwrap().0;
        cx.update(|_, cx| v.update(cx, |v, cx| v.run_edit(|_, d| set(d, &id, depth), cx)));
        settled(&v, cx);
        assert_eq!(said(cx), (None, vec![]), "{depth}");
    }

    load(&v, cx, doc(&[json!({"id": "e1", "type": "extrude", "sketch": "s1", "distance": 6.0, "operation": "new"})]));
    assert!(open_step(&v, cx, "e1"));
    cx.update(|_, cx| v.update(cx, |v, cx| v.run_edit(|_, d| set(d, "e1", 0.0), cx)));
    settled(&v, cx);
    let (message, wrong) = said(cx);
    assert!(
        message.into_iter().chain(wrong).any(|m| m == crate::i18n::t("tool.refused.distanceZero")),
        "a step made before still says so"
    );
}

#[gpui::test]
fn a_finger_starts_an_extrude_without_an_error(app: &mut TestAppContext) {
    let Some((v, cx)) = crate::viewport::sketching::finger_tests::phone(app) else { return };
    let mut hand = Hand::new();
    load(&v, cx, doc(&[]));
    start(&v, cx, "extrude");
    let at = cx.update(|_, cx| v.read(cx).to_screen(Vec3::new(25.0, -16.0, 33.0)).unwrap());
    hand.tap(cx, at);
    settled(&v, cx);
    let id = running(&v, cx).expect("the extrude").0;
    let wrong = |cx: &mut VisualTestContext| {
        settled(&v, cx);
        cx.update(|_, cx| v.read(cx).message.is_some() || v.read(cx).issues.iter().any(|i| !i.note))
    };
    assert!(!wrong(cx));

    let (grip, along) = cx.update(|_, cx| {
        v.update(cx, |v, _| {
            let (kind, f, at) = v.gizmo_target().expect("the depth arrow");
            let line = &v.gizmo_shapes(kind, &f, at).unwrap()[0].1;
            let mid = line.iter().sum::<glam::Vec2>() / line.len() as f32;
            let along = (line[line.len() - 1] - line[0]).normalize();
            (point(px(mid.x), px(mid.y)), point(px(along.x), px(along.y)))
        })
    });
    hand.down(cx, 1, grip);
    for far in [3., 9., 10., 30.] {
        hand.moved(cx, &[(1, grip + along * far)]);
        assert!(!wrong(cx), "{far} px");
    }
    hand.up(cx, 1, grip + along * 30.);
    assert!(!wrong(cx));
    let deep = step(&v, cx, &id)["distance"].clone();
    assert!(deep.as_f64().is_some_and(|d| d.abs() > 1.), "{deep}");

    hand.touched = false;
    let field = cx.debug_bounds(Box::leak(format!("tool:{id}:field:0").into_boxed_str()));
    let field = field.expect("the distance").center();
    hand.tap(cx, field);
    assert!(hand.touched, "the field asks for the keyboard");
}

#[gpui::test]
fn an_extrude_let_go_with_no_depth_says_so_and_is_not_saved(app: &mut TestAppContext) {
    let Some((v, cx)) = crate::viewport::sketching::finger_tests::phone(app) else { return };
    let mut hand = Hand::new();
    load(&v, cx, doc(&[]));
    let was = features(&v, cx);
    let opened = cx.update(|_, cx| v.read(cx).doc().unwrap().clone());
    start(&v, cx, "extrude");
    let at = cx.update(|_, cx| v.read(cx).to_screen(Vec3::new(25.0, -16.0, 33.0)).unwrap());
    hand.tap(cx, at);
    settled(&v, cx);
    let id = running(&v, cx).expect("the extrude").0;
    let said = |cx: &mut VisualTestContext| {
        settled(&v, cx);
        let (message, wrong) = cx.update(|_, cx| {
            let v = v.read(cx);
            (v.message.clone(), v.issues.iter().any(|i| i.feature_id == id && !i.warning))
        });
        assert_eq!(message.is_some(), wrong, "{message:?}");
        message.is_some_and(|m| m == crate::i18n::t("tool.refused.distanceZero"))
    };
    let saved = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let v = v.read(cx);
            let doc = v.doc_for_save().unwrap()["features"].clone();
            let without = v.without_empty_depth();
            assert_eq!(without.is_some(), doc == was);
            assert!(without.is_none_or(|d| same_but_map(&d, &opened)));
            doc
        })
    };
    assert!(!said(cx));
    assert_eq!(saved(cx), was);
    let grip = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            v.update(cx, |v, _| {
                let (kind, f, at) = v.gizmo_target().expect("the depth arrow");
                let line = &v.gizmo_shapes(kind, &f, at).unwrap()[0].1;
                let mid = line.iter().sum::<glam::Vec2>() / line.len() as f32;
                let along = (line[line.len() - 1] - line[0]).normalize();
                (point(px(mid.x), px(mid.y)), point(px(along.x), px(along.y)))
            })
        })
    };
    let depth = |cx: &mut VisualTestContext| step(&v, cx, &id)["distance"].as_f64().unwrap();
    let (from, along) = grip(cx);
    hand.down(cx, 1, from);
    for far in [15., 30., 15., 0.] {
        hand.moved(cx, &[(1, from + along * far)]);
        assert!(!said(cx), "{far} px");
    }
    assert_eq!(depth(cx), 0.0);
    hand.up(cx, 1, from);
    assert!(said(cx), "lifted at zero");
    assert_eq!(saved(cx), was);

    let (from, along) = grip(cx);
    hand.drag(cx, from, along * 30.);
    assert!(!said(cx) && depth(cx).abs() > 1.);
    assert_ne!(saved(cx), was);

    load(&v, cx, doc(&[]));
    start(&v, cx, "extrude");
    hand.tap(cx, at);
    settled(&v, cx);
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(true, cx)));
    settled(&v, cx);
    let message = cx.update(|_, cx| v.read(cx).message.clone());
    assert!(message.is_some_and(|m| m == crate::i18n::t("tool.refused.distanceZero")), "accepted with no depth");
}

#[gpui::test]
fn edits_beside_an_extrude_with_no_depth_are_saved(app: &mut TestAppContext) {
    let Some((v, cx)) = crate::viewport::sketching::finger_tests::phone(app) else { return };
    load(&v, cx, doc(&[]));
    let mut kept = cx.update(|_, cx| v.read(cx).doc().unwrap().clone());
    start(&v, cx, "extrude");
    let at = cx.update(|_, cx| v.read(cx).to_screen(Vec3::new(25.0, -16.0, 33.0)).unwrap());
    Hand::new().tap(cx, at);
    settled(&v, cx);
    let id = running(&v, cx).expect("the extrude").0;
    let saved = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let v = v.read(cx);
            (v.doc_for_save().unwrap().into_owned(), v.without_empty_depth(), v.doc().unwrap().clone())
        })
    };
    let add = |cx: &mut VisualTestContext, step: Value| {
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                v.edit(
                    move |d| {
                        d.insert("parameters".into(), json!({"wall": "4"}));
                        d["features"].as_array_mut().unwrap().push(step.clone());
                        Ok(())
                    },
                    cx,
                )
            })
        })
        .unwrap();
        settled(&v, cx);
    };
    let late = json!({"id": "late", "type": "box", "length": 5.0, "width": 5.0, "height": 5.0});
    add(cx, late.clone());
    kept.insert("parameters".into(), json!({"wall": "4"}));
    kept["features"].as_array_mut().unwrap().push(late);
    let (file, recovered, _) = saved(cx);
    kept.insert("bodyIds".into(), file["bodyIds"].clone());
    assert_eq!((&file, recovered.as_ref()), (&kept, Some(&kept)));

    add(cx, json!({"id": "user", "type": "shell", "thickness": 1.0, "faces": [], "of": id}));
    let (file, recovered, open) = saved(cx);
    assert_eq!((&file, recovered), (&open, None), "a step that another names stays");
    assert!(crate::tools::feature(&file, &id).is_some());
}

fn set(doc: &mut crate::tools::Doc, id: &str, distance: f64) {
    let features = doc["features"].as_array_mut().unwrap();
    features.iter_mut().find(|f| f["id"] == id).unwrap()["distance"] = json!(distance);
}

#[gpui::test]
fn a_move_accepted_where_it_began_records_nothing(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    load(&v, cx, doc(&[]));
    let was = features(&v, cx);
    let (at, _) = spot(&v, cx, top_of("body1"));
    click(&v, cx, at);
    start(&v, cx, "move");
    assert!(running(&v, cx).is_some());
    keys(&v, cx, "enter");
    assert_eq!((running(&v, cx), features(&v, cx)), (None, was.clone()));
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);

    click(&v, cx, at);
    start(&v, cx, "move");
    keys(&v, cx, "escape");
    assert_eq!((running(&v, cx), features(&v, cx)), (None, was.clone()));
    start(&v, cx, "move");
    other_document_ends_the_tool(&v, cx);
}

#[gpui::test]
fn the_split_chip_picks_the_side_to_keep(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    load(&v, cx, doc(&[]));
    let was = features(&v, cx);
    start(&v, cx, "split");
    let id = running(&v, cx).unwrap().0;
    for keep in ["top", "bottom", "both", "top"] {
        chip(&v, cx, "popup-chip-0");
        assert_eq!(step(&v, cx, &id)["keep"], keep);
    }
    keys(&v, cx, "enter");
    assert_eq!((running(&v, cx), &step(&v, cx, &id)["keep"]), (None, &json!("top")));
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);
    start(&v, cx, "split");
    keys(&v, cx, "escape");
    assert_eq!((running(&v, cx), features(&v, cx)), (None, was.clone()));
    start(&v, cx, "split");
    other_document_ends_the_tool(&v, cx);
}

#[gpui::test]
fn the_text_popup_sets_alignment_and_style(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    load(&v, cx, doc(&[]));
    let was = features(&v, cx);
    let (at, pick) = spot(&v, cx, top_of("body1"));
    assert_eq!(pick.kind(), PickKind::Face);
    start(&v, cx, "text-on-face");
    click(&v, cx, at);
    let id = running(&v, cx).unwrap().0;
    chip(&v, cx, "popup-chip-1");
    chip(&v, cx, "popup-chip-2");
    let f = step(&v, cx, &id);
    assert_eq!((&f["align"], &f["style"]), (&json!("right"), &json!("bold")));
    keys(&v, cx, "escape");
    assert_eq!((running(&v, cx), features(&v, cx)), (None, was.clone()));
    start(&v, cx, "text-on-face");
    click(&v, cx, at);
    other_document_ends_the_tool(&v, cx);
}

fn undo_label(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| {
        let v = v.read(cx);
        v.undo.label(true, v.doc().unwrap()).map(|l| l.to_string())
    })
}

fn handles(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Vec<Handle> {
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            let Some((kind, f, at)) = v.gizmo_target() else { return Vec::new() };
            v.gizmo_shapes(kind, &f, at).unwrap().into_iter().map(|(h, _)| h).collect()
        })
    })
}

/// `doc` with the number `field` of step `id` driven by a parameter that names another one.
fn driven(mut doc: crate::tools::Doc, id: &str, field: &str, value: f64) -> crate::tools::Doc {
    doc.insert("parameters".into(), json!({"p": value, "q": value}));
    let def = |expr: String| json!({"expr": expr, "value": value, "unit": "mm"});
    let mut q = def("p".into());
    q["target"] = json!({"kind": "feature", "feature": id, "field": field});
    doc.insert("paramDefs".into(), json!({"p": def(value.to_string()), "q": q}));
    doc
}

fn datum() -> Value {
    json!({"id": "d1", "type": "datumPlane", "plane": plane(), "offset": 5.0, "name": "P"})
}

#[gpui::test]
fn a_double_click_on_a_profile_opens_its_sketch_where_the_extrude_arrow_stands(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let circle = json!({"id": "s2", "type": "sketch", "plane": "XY", "entities":
        [{"id": "a", "type": "circle", "x": 45.0, "y": 0.0, "radius": 9.0}]});
    load(&v, cx, doc(&[circle]));
    let at = cx.update(|_, cx| {
        let v = v.read(cx);
        let p = v.project(glam::Vec3::new(45., 0., 0.)).unwrap();
        v.win.bounds.origin + point(px(p.x), px(p.y))
    });
    click(&v, cx, at);
    let (knob, first) = cx.update(|_, cx| (v.read(cx).area_on_knob(at), v.read(cx).selection().picks.clone()));
    assert!(knob && matches!(first.as_slice(), [Pick::Area { .. }]), "{knob} {first:?}");
    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
    cx.simulate_event(MouseDownEvent { position: at, button, modifiers, click_count: 2, first_mouse: false });
    cx.simulate_event(MouseUpEvent { position: at, button, modifiers, click_count: 2 });
    settled(&v, cx);
    assert_eq!(running(&v, cx), None);
    assert!(cx.update(|_, cx| v.read(cx).sketching()));
}

#[gpui::test]
fn esc_on_a_step_opened_from_items_throws_the_typed_value_away(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    load(&v, cx, doc(&[datum()]));
    let (was, label) = (features(&v, cx), undo_label(&v, cx));
    let at = cx.debug_bounds("row-p:d1").expect("the datum's row").center();
    double_click(&v, cx, at);
    assert_eq!(running(&v, cx), Some(("d1".into(), None)));
    keys(&v, cx, "9");
    keys(&v, cx, "escape");
    assert_eq!((running(&v, cx), features(&v, cx), undo_label(&v, cx)), (None, was.clone(), label));

    let at = cx.debug_bounds("row-p:d1").expect("the datum's row").center();
    double_click(&v, cx, at);
    keys(&v, cx, "9 enter");
    assert_eq!((running(&v, cx), step(&v, cx, "d1")["offset"].as_f64()), (None, Some(9.0)));
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);
}

#[gpui::test]
fn no_handle_drags_a_value_a_parameter_drives(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    load(&v, cx, doc(&[]));
    let (_, face) = spot(&v, cx, top_of("body1"));
    let Pick::Face { point: on, .. } = face else { unreachable!() };
    let extrude = json!({"id": "e1", "type": "extrude", "sketch": "s1", "distance": 6.0, "taper": 4.0,
        "operation": "new"});
    let revolve = json!({"id": "r1", "type": "revolve", "sketch": "s1", "angle": 200.0, "pitch": 30.0,
        "operation": "new", "axis": {"origin": ORIGIN, "dir": [1.0, 0.0, 0.0]}});
    let hole = json!({"id": "h1", "type": "hole", "holeType": "simple", "standard": "clearance", "size": "M3",
        "fit": "normal", "extent": "blind", "depth": 10.0, "face": face.selector().unwrap(), "points": [on]});
    let (rings, all) = ([0, 1, 2].map(Handle::Ring), |h: &[Handle]| h.to_vec());

    load(&v, cx, doc(&[datum()]));
    assert!(open_step(&v, cx, "d1"));
    let free = handles(&v, cx);
    assert!(matches!(free[..], [Handle::Push(_), Handle::Ring(0), Handle::Ring(1), Handle::Ring(2)]), "{free:?}");
    load(&v, cx, driven(doc(&[datum()]), "d1", "offset", 5.0));
    assert!(open_step(&v, cx, "d1"));
    assert_eq!(handles(&v, cx), all(&rings));
    let mut tilted = datum();
    tilted["tiltY"] = json!(12.0);
    load(&v, cx, driven(doc(&[tilted]), "d1", "tiltY", 12.0));
    assert!(open_step(&v, cx, "d1"));
    assert_eq!(handles(&v, cx), [free[0], rings[0], rings[2]]);

    load(&v, cx, doc(std::slice::from_ref(&extrude)));
    assert!(open_step(&v, cx, "e1"));
    let free = handles(&v, cx);
    assert!(matches!(free[..], [Handle::Push(_), Handle::Taper]), "{free:?}");
    load(&v, cx, driven(doc(std::slice::from_ref(&extrude)), "e1", "taper", 4.0));
    assert!(open_step(&v, cx, "e1"));
    assert_eq!(handles(&v, cx), all(&free[..1]));

    for (step, id, field, value) in [
        (&extrude, "e1", "distance", 6.0),
        (&revolve, "r1", "angle", 200.0),
        (&revolve, "r1", "pitch", 30.0),
        (&hole, "h1", "depth", 10.0),
    ] {
        load(&v, cx, doc(std::slice::from_ref(step)));
        assert!(open_step(&v, cx, id), "{id} {field}");
        load(&v, cx, driven(doc(std::slice::from_ref(step)), id, field, value));
        let was = features(&v, cx);
        assert!(!open_step(&v, cx, id), "{id} {field}");
        assert_eq!((running(&v, cx), features(&v, cx)), (None, was), "{id} {field}");
    }
}

#[gpui::test]
fn tab_after_a_typed_value_goes_on_to_the_next_field(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    load(&v, cx, doc(&[]));
    let (at, _) = spot(&v, cx, top_of("body1"));
    for fresh in [true, false] {
        if fresh {
            start(&v, cx, "datum-plane");
            click(&v, cx, at);
        } else {
            load(&v, cx, doc(&[datum()]));
            assert!(open_step(&v, cx, "d1"));
        }
        let id = running(&v, cx).unwrap().0;
        for k in ["9", "tab", "7", "tab", "8", "enter"] {
            keys(&v, cx, k);
        }
        let f = step(&v, cx, &id);
        let got = ["offset", "tiltX", "tiltY", "spin"].map(|k| f[k].as_f64());
        assert_eq!((running(&v, cx), got), (None, [Some(9.0), Some(7.0), Some(8.0), None]), "fresh {fresh}");
    }

    load(&v, cx, doc(&[]));
    start(&v, cx, "text-on-face");
    click(&v, cx, at);
    let id = running(&v, cx).unwrap().0;
    cx.simulate_input("Ok");
    for k in ["tab", "5", "tab", "2", "tab", "3", "0", "enter"] {
        keys(&v, cx, k);
    }
    let f = step(&v, cx, &id);
    assert_eq!((running(&v, cx), f["text"].as_str()), (None, Some("Ok")));
    assert_eq!(["height", "depth", "angle"].map(|k| f[k].as_f64()), [Some(5.0), Some(2.0), Some(30.0)]);
}

#[gpui::test]
fn a_reopened_revolve_of_a_whole_sketch_has_its_handles(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let revolve = json!({"id": "r1", "type": "revolve", "sketch": "s1", "angle": 200.0, "operation": "new",
        "axis": {"origin": ORIGIN, "dir": [1.0, 0.0, 0.0]}});
    load(&v, cx, doc(&[revolve]));
    assert!(open_step(&v, cx, "r1"));
    let grabbed = cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let b = v.win.bounds;
            (0..150).flat_map(|j| (0..200).map(move |i| (i, j))).any(|(i, j)| {
                let k = (i as f32 / 200., j as f32 / 150.);
                v.revolve_press(b.origin + point(b.size.width * k.0, b.size.height * k.1), cx)
            })
        })
    });
    assert!(grabbed);
}

#[gpui::test]
fn sweep_picks_one_of_two_areas_in_the_same_sketch_and_undo_restores_both(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let path = json!({"id":"path","type":"sketch",
        "plane":{"origin":[22.0,-17.6,31.8],"normal":[0,-0.8,-0.6],"xdir":[1,0,0]},
        "entities":[{"id":"line","type":"line","x1":0,"y1":0,"x2":0,"y2":12.5}]});
    let mut d = doc(&[path]);
    d.get_mut("features").unwrap()[2]["entities"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"b","type":"circle","x":-1.0,"y":2.0,"radius":2.0}));
    let shown = crate::sketch::areas::shown(&d, false, None);
    let areas = &shown.iter().find(|s| s.sketch == "s1").unwrap().areas;
    assert_eq!(areas.len(), 2);
    let inside = Vec3::new(25.0, -16.0, 33.0);
    let wanted = areas.iter().find(|a| a.holds("s1", inside.as_dvec3().to_array())).unwrap().point;
    load(&v, cx, d);
    let was = features(&v, cx);
    start(&v, cx, "sweep");
    let (id, arm) = running(&v, cx).unwrap();
    assert_eq!(arm, Some("profile"));
    let at = cx.update(|_, cx| v.read(cx).to_screen(inside).unwrap());
    click(&v, cx, at);
    assert_eq!(running(&v, cx), Some((id.clone(), None)));
    let lit = cx.update(|_, cx| v.read(cx).held_areas().iter().map(|a| a.point).collect::<Vec<_>>());
    assert_eq!(lit, vec![wanted]);
    chip(&v, cx, "tool-card-ok");
    assert_eq!(running(&v, cx), None);
    assert_eq!(
        step(&v, cx, &id),
        json!({"id":id,"type":"sweep","operation":"new","profile":"s1",
        "path":"path","region":wanted})
    );
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);
}

#[gpui::test]
fn emboss_picks_a_slanted_profile_then_a_face_and_reopens_as_one_undo_step(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    load(&v, cx, doc(&[]));
    let was = features(&v, cx);
    // The middle of the top, since a profile past the edge is refused.
    let face = cx.update(|_, cx| v.read(cx).to_screen(Vec3::new(7., -4., 13.)).unwrap());
    // The rectangle is centered at (12, 3), so (19, 7.5) would pick its corner.
    let area = cx.update(|_, cx| v.read(cx).to_screen(Vec3::new(25., -16., 33.)).unwrap());
    start(&v, cx, "emboss");
    let id = running(&v, cx).unwrap().0;
    click(&v, cx, area);
    assert_eq!(running(&v, cx), Some((id.clone(), Some("face"))));
    click(&v, cx, face);
    assert_eq!(running(&v, cx), Some((id.clone(), None)));
    chip(&v, cx, "popup-chip-0");
    chip(&v, cx, "popup-chip-1");
    keys(&v, cx, "2 enter");
    let f = step(&v, cx, &id);
    assert_eq!(running(&v, cx), None);
    assert_eq!(f["sketch"], "s1");
    assert_eq!(f["regions"].as_array().map(Vec::len), Some(1));
    assert_eq!((&f["operation"], &f["flip"], f["depth"].as_f64()), (&json!("cut"), &json!(true), Some(2.0)));
    assert!(open_step(&v, cx, &id));
    assert!(!handles(&v, cx).is_empty());
    keys(&v, cx, "escape");
    assert_eq!(step(&v, cx, &id), f);
    undo(&v, cx);
    assert_eq!(features(&v, cx), was);
}

#[gpui::test]
fn emboss_moves_on_the_same_face_in_one_pick_and_cancel_restores_the_anchor(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let mark = json!({"id":"mark", "type":"emboss", "sketch":"s1", "depth":1, "scale":0.5, "angle":0,
        "operation":"join", "point":[7.,-4.,13.],
        "face":{"kind":"face", "by":"nearest", "body":"body1", "point":[7.,-4.,13.]}});
    load(&v, cx, doc(&[mark]));
    let before = step(&v, cx, "mark");
    assert!(open_step(&v, cx, "mark"));
    let arm = crate::tools::Target { field: "face", kind: PickKind::Face, many: false };
    cx.update(|_, cx| v.update(cx, |v, cx| v.set_arm(Some(arm), cx)));
    settled(&v, cx);
    let (_, mut pick) = spot(&v, cx, top_of("body1"));
    if let Pick::Face { point, .. } = &mut pick {
        *point = [8., -4., 13.];
    }
    cx.update(|_, cx| v.update(cx, |v, cx| v.pick_target(pick, false, cx)));
    settled(&v, cx);
    assert_eq!(running(&v, cx), Some(("mark".into(), None)));
    let moved = step(&v, cx, "mark");
    assert_eq!(moved["face"]["point"], json!([8., -4., 13.]));
    assert_eq!(moved["point"], moved["face"]["point"]);
    keys(&v, cx, "escape");
    assert_eq!(step(&v, cx, "mark"), before);
}

#[gpui::test]
fn a_press_pull_on_a_round_face_offers_no_taper_and_no_mode(app: &mut TestAppContext) {
    let Some((_files, v, cx)) = open(app, None) else { return };
    let mut round = crate::files::new_document();
    round.insert("features".into(), json!([{"id": "c1", "type": "cylinder", "radius": 14.0, "height": 40.0}]));
    load(&v, cx, round);
    for (normal_z, shaped) in [(1.0, true), (0.0, false)] {
        let of = |p: &Pick| matches!(p, Pick::Face { normal, .. } if (normal[2] - normal_z).abs() < 0.05);
        let (_, face) = spot(&v, cx, of);
        cx.update(|_, cx| v.update(cx, |v, cx| v.set_selection(vec![face], cx)));
        start(&v, cx, "presspull");
        let id = running(&v, cx).expect("the tool runs").0;
        let mut shown = |name: String| cx.debug_bounds(Box::leak(name.into_boxed_str())).is_some();
        assert!(shown(format!("tool:{id}:field:0")));
        // The settings chip stands last, so a second chip is the mode's.
        assert_eq!((shown(format!("tool:{id}:field:1")), shown("popup-chip-1".into())), (shaped, shaped));
        keys(&v, cx, "escape");
        keys(&v, cx, "escape");
    }
}
