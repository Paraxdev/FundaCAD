//! 3D Curve through the whole shell with a real engine: points clicked, dropped, typed, then followed by a pipe.

use gpui::{Modifiers, TestAppContext};
use serde_json::json;

use super::datums::geom::{curve_points, Mark};
use super::pipe_tool_tests::{place, ring, Bench};
use super::Viewport;
use crate::selection::Pick;
use crate::shell::test_app::wait;
use crate::tools::{along::ALONG, curve};

/// Waits until the points of the built curve `id` stand at `want`.
fn waits(b: &mut Bench, id: &str, want: &[glam::Vec3]) {
    let v = b.v.clone();
    let near = |at: &[glam::DVec3]| {
        at.len() == want.len() && at.iter().zip(want).all(|(a, b)| a.as_vec3().distance(*b) < 1e-3)
    };
    wait(&format!("{} points", want.len()), b.cx, |cx| {
        v.read(cx).datums.mesh.as_ref().is_some_and(|m| near(&curve_points(&m.result, id)))
    });
}

#[gpui::test]
fn clicked_points_follow_the_sketch_and_a_pipe_runs_along_the_curve(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 2) else { return };
    let before = b.list();
    b.run("curve", Vec::new());
    assert_eq!(b.read(|v| v.arm()), Some(curve::POINTS));
    b.keys("enter");
    assert!(b.read(|v| v.running().is_some()), "a curve without points is not kept");

    let ends = [place(-35.0, 0.0), place(10.0, 12.0), place(10.0, 0.0)];
    ends.iter().for_each(|p| b.click(*p));
    let id = b.last()["id"].as_str().unwrap().to_owned();
    assert_eq!(b.last()["points"][1]["on"], json!({"sketch": "s1", "entity": "l", "p": 1}));
    waits(&mut b, &id, &ends);
    assert_eq!(b.read(|v| v.target_rows().unwrap().len()), 3);
    b.click(ends[2]);
    waits(&mut b, &id, &ends[..2]);
    b.keys("enter");
    assert_eq!(b.read(|v| (v.running().is_none(), v.feature_issues().to_vec())), (true, Vec::new()));
    assert_eq!(b.list().as_array().unwrap().len(), before.as_array().unwrap().len() + 1);
    b.holds(0.0);

    b.run("pipe", Vec::new());
    assert_eq!(b.read(|v| v.arm()), Some(ALONG), "two sketches and a curve, one is picked");
    b.click((ends[0] + ends[1]) * 0.5);
    assert_eq!(b.last()["path"], json!(id));
    b.holds(ring(10.0, 0.0) * f64::from(ends[0].distance(ends[1])));
    let arrow = b.v.clone().update(b.cx, |v, _| v.gizmo_target()).expect("the diameter arrow").2;
    assert!((arrow.distance((ends[0] + ends[1]) * 0.5) - 5.0).abs() < 1e-3, "on the round wall, {arrow}");
    b.keys("escape");

    let v = b.v.clone();
    b.cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(b.list(), before, "the curve is one step");
}

#[gpui::test]
fn typed_points_have_rows_a_twin_is_refused_and_hiding_takes_the_line_away(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 1) else { return };
    b.run("curve", Vec::new());
    for _ in 0..3 {
        let add = b.cx.debug_bounds("curve-add-point").expect("the button");
        b.cx.simulate_click(add.center(), Modifiers::none());
        b.cx.run_until_parked();
    }
    let id = b.last()["id"].as_str().unwrap().to_owned();
    let typed = |x: f32, y: f32, z: f32| glam::vec3(x, y, z);
    waits(&mut b, &id, &[typed(0., 0., 0.), typed(10., 0., 0.), typed(20., 0., 0.)]);
    b.option("closed", json!(true));
    b.option("smooth", json!(true));
    let set = |b: &mut Bench, key: &str, to: f64| {
        let at = crate::document::Target::Field { feature: id.clone(), key: key.into() };
        let v = b.v.clone();
        b.cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                v.run_edit(move |_, d| crate::inspector::set_number(d, &at, to).unwrap(), cx);
            })
        });
        b.cx.run_until_parked();
    };
    set(&mut b, "points.p3.y", 25.0);
    set(&mut b, "points.p2.z", -8.0);
    waits(&mut b, &id, &[typed(0., 0., 0.), typed(10., 0., -8.), typed(20., 25., 0.)]);
    b.keys("enter");
    assert_eq!(b.read(|v| (v.running().is_none(), v.feature_issues().to_vec())), (true, Vec::new()));
    let lines = |b: &Bench| {
        b.read(|v| {
            v.datum_marks().iter().filter(|m| matches!(m, Mark::Curve { lines, .. } if lines[0].len() > 20)).count()
        })
    };
    assert_eq!(lines(&b), 1, "it bends, so it is drawn in many pieces");

    let (v, eye) = (b.v.clone(), id.clone());
    b.cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let hide = move |d: &mut crate::tools::Doc| {
                d.insert("planeVisibility".into(), json!({eye.as_str(): false}));
                Ok::<_, String>(())
            };
            v.edit(hide, cx).unwrap()
        })
    });
    assert_eq!(lines(&b), 0);

    let (v, id) = (b.v.clone(), id.clone());
    b.cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let to = move |key: &str| crate::document::Target::Field { feature: id.clone(), key: key.into() };
            let twin = move |d: &mut crate::tools::Doc| {
                crate::inspector::set_number(d, &to("points.p2.x"), 0.0)?;
                crate::inspector::set_number(d, &to("points.p2.z"), 0.0)
            };
            v.edit(twin, cx).unwrap()
        })
    });
    let v = b.v.clone();
    wait("the refusal", b.cx, |cx| !v.read(cx).feature_issues().is_empty());
    let said = b.read(|v| format!("{:?}", v.feature_issues()));
    assert!(said.contains("Points 1 and 2"), "{said}");
}

#[gpui::test]
fn a_body_and_a_plane_cross_and_the_curve_follows_the_body(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 0) else { return };
    let plane = json!({"id": "d1", "type": "datumPlane",
        "plane": {"origin": [5, -4, -13], "normal": [0, 0, 1], "xdir": [1, 0, 0]}});
    let v = b.v.clone();
    let add = move |d: &mut crate::tools::Doc| crate::tools::insert(d, plane.clone());
    b.cx.update(|_, cx| v.update(cx, |v, cx| v.edit(add, cx)).unwrap());
    b.holds(0.0);
    let before = b.list();

    b.run("curve-cross", vec![Pick::Plane { id: "d1".into() }]);
    assert_eq!(b.read(|v| v.arm()), Some(curve::SECOND));
    b.click(b.read(|v| v.scene.bounds().unwrap().0));
    let last = b.last();
    assert_eq!((&last["first"], &last["second"]), (&json!({"plane": "d1"}), &json!({"body": "body1"})));
    let id = last["id"].as_str().unwrap().to_owned();
    let long = |b: &mut Bench, at_least: f64| {
        let (v, id) = (b.v.clone(), id.clone());
        wait(&format!("a loop of {at_least}"), b.cx, move |cx| {
            let line = v.read(cx).curve_line(&id).unwrap_or_default();
            let round = line.windows(2).map(|w| w[0].distance(w[1])).sum::<f64>();
            line.iter().all(|p| (p.z + 13.0).abs() < 1e-3) && (at_least..at_least + 40.0).contains(&round)
        });
    };
    b.keys("enter");
    assert_eq!(b.read(|v| (v.running().is_none(), v.feature_issues().to_vec())), (true, Vec::new()));
    long(&mut b, 130.0);
    let v = b.v.clone();
    let wider = move |d: &mut crate::tools::Doc| {
        crate::inspector::set_option(d, "b1", "width", &json!(50.0)).map_err(|e| e.to_string())
    };
    b.cx.update(|_, cx| v.update(cx, |v, cx| v.edit(wider, cx)).unwrap());
    long(&mut b, 175.0);
    let v = b.v.clone();
    b.cx.update(|_, cx| v.update(cx, |v, cx| (v.undo(cx), v.undo(cx))));
    assert_eq!(b.list(), before, "the curve is one step");
}

#[gpui::test]
fn a_bridge_joins_the_ends_next_to_the_clicks(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 2) else { return };
    let before = b.list();
    b.run("curve-bridge", Vec::new());
    assert_eq!(b.read(|v| v.arm()), Some(curve::FROM));
    b.click(place(6.0, 0.0));
    assert_eq!(b.last()["from"], json!({"sketch": "s0", "entity": "l", "p": 1}));
    b.click(place(6.0, 12.0));
    assert_eq!(b.last()["to"], json!({"sketch": "s1", "entity": "l", "p": 1}));
    let id = b.last()["id"].as_str().unwrap().to_owned();
    let ends = [place(10.0, 0.0), place(10.0, 12.0)];
    waits(&mut b, &id, &ends);
    let along = (place(1.0, 0.0) - place(0.0, 0.0)).normalize();
    let reach = |v: &Viewport, id: &str| {
        let line = v.curve_line(id).unwrap_or_default();
        line.iter().map(|p| (p.as_vec3() - ends[0]).dot(along)).fold(0.0, f32::max)
    };
    let was = b.read(|v| reach(v, &id));
    assert!((2.5..3.5).contains(&was), "it runs on past both ends, {was}");
    b.option("startStrength", json!(3));
    let (v, probe) = (b.v.clone(), id.clone());
    wait("a longer reach", b.cx, move |cx| reach(v.read(cx), &probe) > was + 1.0);
    b.option("start", json!("touch"));
    b.option("end", json!("touch"));
    let (v, probe) = (b.v.clone(), id.clone());
    wait("a straight line", b.cx, move |cx| v.read(cx).curve_line(&probe).is_some_and(|l| l.len() == 2));
    b.keys("enter");
    assert_eq!(b.read(|v| (v.running().is_none(), v.feature_issues().to_vec())), (true, Vec::new()));
    let v = b.v.clone();
    b.cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    assert_eq!(b.list(), before, "the curve is one step");
}

#[gpui::test]
fn a_bridge_leaves_a_corner_of_the_body_and_asks_again_beside_everything(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 1) else { return };
    b.run("curve-bridge", Vec::new());
    let edge = b.read(|v| {
        let (e, line) = v.picking.lines()[0].iter().enumerate().max_by(|a, b| {
            let top = |l: &Vec<glam::Vec3>| l.iter().map(|p| p.z).sum::<f32>() / l.len() as f32;
            top(a.1).total_cmp(&top(b.1))
        })?;
        Some((v.edge_pick(0, e)?, *line.last()?))
    });
    let (pick, corner) = edge.unwrap();
    let v = b.v.clone();
    b.cx.update(|_, cx| v.update(cx, |v, cx| v.pick_target(pick.clone(), false, cx)));
    let from = b.last()["from"].clone();
    assert_eq!(from["edge"], pick.selector().unwrap());
    b.click(place(-10.0, 40.0));
    assert!(b.last().get("to").is_none() && b.read(|v| v.arm()) == Some(curve::TO), "nothing there");
    b.click(place(-30.0, 0.0));
    let id = b.last()["id"].as_str().unwrap().to_owned();
    let at = |v: &serde_json::Value| glam::Vec3::from_array([0, 1, 2].map(|i| v[i].as_f64().unwrap() as f32));
    let start = at(&from["point"]);
    assert!(start.distance(corner) < 1e-3 || from["end"] == "start");
    waits(&mut b, &id, &[start, place(-35.0, 0.0)]);
    b.keys("enter");
    assert_eq!(b.read(|v| (v.running().is_none(), v.feature_issues().to_vec())), (true, Vec::new()));
}

#[gpui::test]
fn a_bridge_takes_no_end_of_a_piece_it_could_not_name(app: &mut TestAppContext) {
    let Some(mut b) = Bench::new(app, 0) else { return };
    let top = json!({"kind": "face", "by": "nearest", "point": [-20, 10, 3], "body": "body1"});
    let list = json!([
        {"id": "bx", "type": "box", "length": 60, "width": 40, "height": 6},
        {"id": "cy", "type": "cylinder", "radius": 4, "height": 20},
        {"id": "mv", "type": "move", "bodies": ["body2"], "dx": 18},
        {"id": "bo", "type": "boolean", "operation": "subtract", "target": "body1", "tools": ["body2"]},
        {"id": "x1", "type": "curve", "kind": "cross", "first": {"face": top}, "second": {"plane": "XZ"}}
    ]);
    let v = b.v.clone();
    b.cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            let mut doc = crate::files::new_document();
            doc.insert("features".into(), list);
            v.open_doc(doc, cx).unwrap();
            v.win.motion = Default::default();
            v.win.camera.fit(glam::Vec3::ZERO, 50.0);
        })
    });
    wait("both pieces", b.cx, |cx| {
        let marks = v.read(cx).datum_marks();
        marks.iter().any(|m| matches!(m, Mark::Curve { lines, .. } if lines.len() == 2))
    });
    b.run("curve-bridge", Vec::new());
    for short in [23.0, 29.0] {
        b.click(glam::vec3(short, 0.0, 3.0));
        assert!(b.last().get("from").is_none(), "at {short}: {}", b.last());
    }
    b.click(glam::vec3(12.0, 0.0, 3.0));
    let end = b.last()["from"].clone();
    assert_eq!(end["curve"], "x1");
    let line = b.read(|v| v.curve_line("x1")).unwrap();
    let at = if end["end"] == "end" { line.last() } else { line.first() }.unwrap();
    assert!((at.x - 14.0).abs() < 1e-3, "{at}");
}
