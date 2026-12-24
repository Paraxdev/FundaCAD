use gpui::{point, px, Entity, Pixels, Point, TestAppContext, VisualTestContext};

use super::leave_hover_tests::{face_middle, hover};
use crate::selection::{Filter, PickKind};
use crate::tools::Target;
use crate::viewport::inspecting::Card;
use crate::viewport::section_tool::tests::mounted;
use crate::viewport::{ToolRun, Viewport};

/// A place on the model where the pointer takes an edge, the face it borders under it too.
fn edge_spot(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Point<Pixels> {
    let mid = cx.update(|_, cx| face_middle(v.read(cx)));
    for step in 1..600 {
        let at = point(mid.x + px(step as f32), mid.y);
        hover(cx, at);
        if cx.update(|_, cx| v.read(cx).picking.hover_edge.is_some() && v.read(cx).hover.is_some()) {
            return at;
        }
    }
    panic!("no edge to the right of the face");
}

fn arm(v: &Entity<Viewport>, cx: &mut VisualTestContext, field: &'static str, kind: PickKind) {
    let target = Target { field, kind, many: true };
    cx.update(|_, cx| {
        v.update(cx, |v, _| {
            let mut run = ToolRun::new(Default::default(), "Fillet".into(), "Fillet".into(), "f1".into(), vec![target]);
            run.arm = Some(target);
            v.tool = Some(run);
        })
    });
}

fn face_lit(v: &Entity<Viewport>, cx: &mut VisualTestContext, at: Point<Pixels>) -> bool {
    hover(cx, point(at.x + px(1.), at.y));
    hover(cx, at);
    cx.update(|_, cx| v.read(cx).hover_key().is_some())
}

#[gpui::test]
fn an_edge_in_reach_lights_alone_under_the_faces_filter_measure_and_an_axis_pick(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let edge = edge_spot(&v, cx);
    let face = cx.update(|_, cx| face_middle(v.read(cx)));
    cx.update(|_, cx| v.update(cx, |v, _| v.picking.filter = Filter::Faces));
    assert!(!face_lit(&v, cx, edge) && face_lit(&v, cx, face));

    cx.update(|_, cx| v.update(cx, |v, _| v.picking.filter = Filter::Auto));
    arm(&v, cx, "axisRef", PickKind::Edge);
    assert!(!face_lit(&v, cx, edge) && face_lit(&v, cx, face));

    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            v.tool = None;
            v.open_card(Some(Card::Measure), cx);
        })
    });
    assert!(!face_lit(&v, cx, edge) && face_lit(&v, cx, face));
}

#[gpui::test]
fn no_face_lights_while_the_armed_pick_takes_edges(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let face = cx.update(|_, cx| face_middle(v.read(cx)));
    arm(&v, cx, "edges", PickKind::Edge);
    assert!(!face_lit(&v, cx, face));
    arm(&v, cx, "faces", PickKind::Face);
    assert!(face_lit(&v, cx, face));
}

#[gpui::test]
fn aiming_a_section_lights_the_face_and_no_edge(app: &mut TestAppContext) {
    let (v, cx) = mounted(app);
    let edge = edge_spot(&v, cx);
    cx.update(|_, cx| v.update(cx, |v, cx| v.aim_section(cx)));
    assert!(face_lit(&v, cx, edge));
    assert_eq!(cx.update(|_, cx| v.read(cx).picking.hover_edge), None);
}
