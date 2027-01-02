use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::{datum, tools, Mark, Vec3, Viewport};
use crate::i18n::t;
use crate::selection::Pick;
use crate::shell::start_tool;
use crate::shell::test_app::{open, wait};

fn settled(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    wait("the engine", cx, |cx| v.read(cx).shows_model() && !v.read(cx).building());
}

/// A box 30 x 24 x 20 about the origin and `more`.
fn boxed(v: &Entity<Viewport>, cx: &mut VisualTestContext, more: &[Value]) {
    let mut doc = crate::files::new_document();
    let mut steps = vec![json!({"id": "f1", "type": "box", "length": 30.0, "width": 24.0, "height": 20.0})];
    steps.extend_from_slice(more);
    doc.insert("features".into(), json!(steps));
    cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
    settled(v, cx);
}

fn begin(v: &Entity<Viewport>, cx: &mut VisualTestContext, tool: &'static str, picks: Vec<Pick>) {
    cx.update(|_, cx| {
        v.update(cx, |v, cx| v.set_selection(picks, cx));
        start_tool(v, tools::tool(tool).unwrap(), cx);
    });
    settled(v, cx);
}

fn face(v: &Entity<Viewport>, cx: &mut VisualTestContext, out: Vec3) -> Pick {
    cx.update(|_, cx| {
        let b = &v.read(cx).scene.bodies[0];
        let faces = b.vertices.iter().map(|v| v.face);
        let at = |f| crate::viewport::popup_spot::face_centre(b, f).map(|(at, n)| (f, at, n));
        let (face, point, normal) = faces.filter_map(at).find(|(_, _, n)| n.dot(out) > 0.99).unwrap();
        Pick::Face { body: b.source.id.clone(), face, point: point.to_array(), normal: normal.to_array() }
    })
}

/// The index of the edge whose middle is at `mid`, and the pick of it.
fn edge(v: &Entity<Viewport>, cx: &mut VisualTestContext, mid: Vec3) -> (usize, Pick) {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let picks = (0..v.picking.lines()[0].len()).filter_map(|e| Some((e, v.edge_pick(0, e)?)));
        let mut at =
            picks.filter(|(_, p)| matches!(p, Pick::Edge { mid: m, .. } if Vec3::from(*m).distance(mid) < 0.01));
        at.next().expect("an edge there")
    })
}

fn take(v: &Entity<Viewport>, cx: &mut VisualTestContext, pick: Pick) {
    cx.update(|_, cx| v.update(cx, |v, cx| v.pick_target(pick, true, cx)));
    settled(v, cx);
}

fn step(v: &Entity<Viewport>, cx: &mut VisualTestContext, at: usize) -> Value {
    cx.update(|_, cx| v.read(cx).doc().unwrap()["features"][at].clone())
}

fn armed(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Option<&'static str> {
    cx.update(|_, cx| {
        let v = v.read(cx);
        let run = v.tool.as_ref()?;
        datum::ask(tools::feature(v.doc()?, &run.feature)?, run.arm.as_ref()?)
    })
}

fn said(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| v.read(cx).said.clone())
}

#[gpui::test]
fn a_midplane_asks_for_both_faces_shows_itself_and_is_one_step(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    boxed(&v, cx, &[]);
    let (top, bottom) = (face(&v, cx, Vec3::Z), face(&v, cx, Vec3::NEG_Z));
    begin(&v, cx, "midplane", vec![]);
    assert_eq!(armed(&v, cx), Some("tool.datum.midFirst"));
    assert!(cx.update(|_, cx| v.read(cx).tool_refusal()).is_none(), "a datum half picked is no failure");
    take(&v, cx, top.clone());
    assert_eq!(armed(&v, cx), Some("tool.datum.midSecond"));

    take(&v, cx, top.clone());
    assert_eq!(said(&v, cx), Some(t("tool.datum.midNone")));
    assert_eq!(armed(&v, cx), Some("tool.datum.midSecond"), "the same face twice is not taken");

    cx.update(|_, cx| v.update(cx, |v, _| v.picking.hover_plane = Some("XY".into())));
    let ghost = cx.update(|_, cx| v.read(cx).datum_ghost());
    let Some(Mark::Plane { plane, .. }) = ghost else { panic!("{ghost:?}") };
    assert!((plane.origin.z - 5.0).abs() < 1e-5, "between the top at 10 and XY: {}", plane.origin);
    cx.update(|_, cx| v.update(cx, |v, _| v.picking.hover_plane = None));
    cx.update(|_, cx| v.update(cx, |v, cx| v.light(Some(bottom.clone()), cx)));
    let ghost = cx.update(|_, cx| v.read(cx).datum_ghost());
    let Some(Mark::Plane { plane, .. }) = ghost else { panic!("{ghost:?}") };
    assert!(plane.origin.z.abs() < 1e-5, "between the top and the lit row's bottom: {}", plane.origin);
    cx.update(|_, cx| v.update(cx, |v, cx| v.light(None, cx)));

    assert!(cx.update(|_, cx| v.update(cx, |v, cx| v.escape_local(cx))));
    settled(&v, cx);
    assert_eq!(armed(&v, cx), Some("tool.datum.midFirst"));
    assert!(!cx.update(|_, cx| v.update(cx, |v, cx| v.datum_escape(cx))), "the next Esc cancels the tool");

    take(&v, cx, top);
    take(&v, cx, bottom);
    assert_eq!(armed(&v, cx), None);
    cx.update(|_, cx| v.update(cx, |v, cx| v.finish(true, cx)));
    settled(&v, cx);
    assert_eq!(step(&v, cx, 1)["plane"]["origin"][2].as_f64().map(f64::abs), Some(0.0));
    cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
    settled(&v, cx);
    assert_eq!(step(&v, cx, 1), Value::Null);
    assert!(!cx.update(|_, cx| v.read(cx).can_undo()), "one step");
}

#[gpui::test]
fn a_midplane_of_planes_barely_out_of_parallel_shows_what_gets_built(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    let flat = json!({"origin": [0.0, 0.0, 0.0], "normal": [0.0, 0.0, 1.0], "xdir": [1.0, 0.0, 0.0]});
    boxed(&v, cx, &[json!({"id": "f2", "type": "datumPlane", "plane": flat, "offset": 10.0, "tiltX": 0.07})]);
    begin(&v, cx, "midplane", vec![Pick::Plane { id: "f2".into() }]);
    cx.update(|_, cx| v.update(cx, |v, _| v.picking.hover_plane = Some("XY".into())));
    let ghost = cx.update(|_, cx| v.read(cx).datum_ghost());
    let Some(Mark::Plane { plane, .. }) = ghost else { panic!("{ghost:?}") };
    take(&v, cx, Pick::Plane { id: "XY".into() });
    let built = cx.update(|_, cx| v.read(cx).plane_of("f3")).expect("the engine places it");
    let off = (built.origin - plane.origin).dot(plane.n).abs();
    assert!(built.n.cross(plane.n).length() < 1e-4 && off < 1e-3, "shown {plane:?}, built {built:?}");
}

#[gpui::test]
fn a_plane_through_edges_refuses_a_skew_one_and_shows_the_one_it_would_make(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    boxed(&v, cx, &[]);
    let (_, first) = edge(&v, cx, Vec3::new(0.0, 12.0, 10.0));
    let (_, skew) = edge(&v, cx, Vec3::new(15.0, 0.0, -10.0));
    let (across, other) = edge(&v, cx, Vec3::new(0.0, -12.0, -10.0));
    begin(&v, cx, "plane-two-edges", vec![first]);
    assert_eq!(armed(&v, cx), Some("tool.datum.edgeSecond"), "the selected edge is taken");
    let before = step(&v, cx, 1);
    take(&v, cx, skew);
    assert_eq!(said(&v, cx), Some(t("tool.datum.edgesApart")));
    assert_eq!(step(&v, cx, 1), before);
    cx.update(|_, cx| v.update(cx, |v, _| v.picking.hover_edge = Some((0, across))));
    let ghost = cx.update(|_, cx| v.read(cx).datum_ghost());
    let Some(Mark::Plane { plane, .. }) = ghost else { panic!("{ghost:?}") };
    take(&v, cx, other);
    assert_eq!(armed(&v, cx), None);
    let built = cx.update(|_, cx| v.read(cx).plane_of("f2")).expect("the engine places it");
    assert!(built.n.dot(plane.n).abs() > 1.0 - 1e-9 && (built.origin - plane.origin).dot(plane.n).abs() < 1e-5);
}

#[gpui::test]
fn selected_references_that_give_no_datum_are_refused_and_good_ones_place_it(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    boxed(&v, cx, &[]);
    let (_, first) = edge(&v, cx, Vec3::new(0.0, 12.0, 10.0));
    let (_, skew) = edge(&v, cx, Vec3::new(15.0, 0.0, -10.0));
    let (_, other) = edge(&v, cx, Vec3::new(0.0, -12.0, -10.0));
    let (top, bottom) = (face(&v, cx, Vec3::Z), face(&v, cx, Vec3::NEG_Z));
    for (tool, picks, why) in [
        ("plane-two-edges", vec![first.clone(), skew], "tool.datum.edgesApart"),
        ("axis-planes", vec![top, bottom], "tool.datum.planesRefused"),
    ] {
        begin(&v, cx, tool, picks);
        assert!(cx.update(|_, cx| v.read(cx).tool.is_none()), "{tool}");
        assert_eq!(cx.update(|_, cx| crate::overlay::toasts(cx).pop().unwrap().to_string()), t(why));
        assert_eq!(step(&v, cx, 1), Value::Null);
    }
    begin(&v, cx, "plane-two-edges", vec![first, other]);
    let (kept, built) = (step(&v, cx, 1), cx.update(|_, cx| v.read(cx).plane_of("f2")).expect("the engine places it"));
    let kept = crate::sketch::Plane::from_spec(&kept["plane"]).unwrap();
    assert!(built.n.dot(kept.n).abs() > 1.0 - 1e-6 && (built.origin - kept.origin).dot(kept.n).abs() < 1e-3);
}

#[gpui::test]
fn move_opens_a_selected_datum_plane_and_leaves_the_origin(app: &mut TestAppContext) {
    let Some((_, v, cx)) = open(app, None) else { return };
    boxed(&v, cx, &[json!({"id": "f2", "type": "datumPlane", "plane": "XY", "offset": 8.0})]);
    begin(&v, cx, "move", vec![Pick::Plane { id: "XY".into() }]);
    assert!(cx.update(|_, cx| v.read(cx).tool.is_none()));
    begin(&v, cx, "move", vec![Pick::Plane { id: "f2".into() }]);
    let open = cx.update(|_, cx| v.read(cx).tool.as_ref().map(|r| r.feature.clone()));
    assert_eq!(open.as_deref(), Some("f2"));
    assert_eq!(step(&v, cx, 2), Value::Null, "no step is added");
}
