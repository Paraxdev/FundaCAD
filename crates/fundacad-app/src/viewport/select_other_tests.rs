use std::sync::Arc;

use glam::Vec3;
use gpui::{point, px, size, AppContext as _, Bounds, Context, Pixels, Point, TestAppContext};

use crate::inspect::section::Section;
use crate::selection::{Filter, Pick, PickKind};
use crate::tools::Target;
use crate::viewport::scene::tests::block;
use crate::viewport::session::ToolRun;
use crate::viewport::{Camera, Viewport};

const LOW: Vec3 = Vec3::new(3.0, 2.0, 0.0);

/// A plate and a lid floating over it, both off the origin, from a slanted view on the lid's top.
fn stacked(v: &mut Viewport) {
    let mut plate = block(LOW, LOW + Vec3::new(10.0, 8.0, 5.0), "ex1");
    let mut lid = block(LOW + Vec3::Z * 7.0, LOW + Vec3::new(10.0, 8.0, 9.0), "ex2");
    lid.id = "body2".into();
    plate.edges.points = vec![8.0, 2.0, 5.0, 8.0, 10.0, 5.0];
    plate.edges.counts = vec![2];
    v.show(&[Arc::new(plate), Arc::new(lid)]);
    v.win.bounds = Bounds { origin: point(px(20.), px(30.)), size: size(px(800.), px(600.)) };
    v.win.camera = Camera { target: Vec3::new(8.0, 6.0, 5.0), yaw: 0.4, pitch: 1.4, distance: 60.0 };
}

fn on(v: &Viewport, p: Vec3) -> Point<Pixels> {
    v.to_screen(p).expect("in view")
}

/// Under the plate's own edge, which the lid hides.
fn spot(v: &Viewport) -> Point<Pixels> {
    on(v, Vec3::new(8.0, 6.0, 5.0))
}

fn names(v: &Viewport) -> Vec<String> {
    let rows = v.pick_choice().map(|c| c.rows.as_slice()).unwrap_or_default();
    rows.iter()
        .map(|(_, p)| match p {
            Pick::Edge { body, edge, .. } => format!("{body} edge {edge}"),
            Pick::Face { body, face, .. } => format!("{body} face {face}"),
            Pick::Body { body } => body.clone(),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn with(f: impl FnOnce(&mut Viewport, &mut Context<Viewport>)) {
    let mut app = TestAppContext::single();
    let (cx, _overlay) = crate::overlay::test_window(&mut app);
    let v = cx.update(|_, cx| cx.new(|_| Viewport::new()));
    cx.update(|_, cx| {
        v.update(cx, |v, cx| {
            stacked(v);
            f(v, cx)
        })
    });
}

const ALL: [&str; 7] =
    ["body2 face 5", "body2", "body2 face 4", "body1 edge 0", "body1 face 5", "body1", "body1 face 4"];

#[test]
fn everything_on_the_line_is_listed_nearest_first_the_hidden_too() {
    with(|v, cx| {
        let at = spot(v);
        v.offer_other(at, cx);
        assert_eq!(names(v), ALL);
        let mut labels: Vec<String> = v.pick_choice().unwrap().rows.iter().map(|(l, _)| l.clone()).collect();
        labels.sort();
        labels.dedup();
        assert_eq!(labels.len(), ALL.len(), "no two rows read alike: {labels:?}");

        let off = point(px(25.), px(35.));
        v.picking.choice = None;
        v.offer_other(off, cx);
        assert!(v.pick_choice().is_none(), "nothing under the cursor opens nothing");
    });
}

#[test]
fn a_row_lights_what_the_lid_hides_and_a_click_takes_it_with_shift_adding() {
    with(|v, cx| {
        let at = spot(v);
        v.offer_other(at, cx);
        v.light_choice(Some(6), cx);
        assert_eq!(v.picking.lit_through.len(), 4, "the hidden floor's four sides");
        assert!(v.picking.lit_through.iter().flatten().all(|p| p.z == 0.0));
        v.light_choice(None, cx);
        assert!(v.picking.lit_through.is_empty());

        v.light_choice(Some(6), cx);
        v.choose(6, false, cx);
        assert!(v.picking.lit_through.is_empty() && v.pick_choice().is_none());
        assert!(matches!(&v.selection().picks[..], [Pick::Face { body, face: 4, .. }] if body == "body1"));

        v.offer_other(at, cx);
        v.choose(0, true, cx);
        assert_eq!(v.selection().picks.len(), 2, "Shift keeps the first");
        v.offer_other(at, cx);
        v.choose(1, false, cx);
        assert_eq!(v.selection().picks, [Pick::Body { body: "body2".into() }]);
    });
}

#[test]
fn the_filter_and_the_section_leave_out_what_a_click_could_not_take() {
    with(|v, cx| {
        let at = spot(v);
        v.picking.filter = Filter::Bodies;
        v.offer_other(at, cx);
        assert_eq!(names(v), ["body2", "body1"]);

        v.picking.filter = Filter::Auto;
        let middle = Vec3::new(8.0, 6.0, 6.0);
        let mut cut = Section::on_plane(middle, Vec3::Z, middle).unwrap();
        if cut.keeps(middle + Vec3::Z) {
            cut.flip = !cut.flip;
        }
        v.inspect.section = Some(cut);
        v.offer_other(at, cx);
        assert_eq!(names(v), ALL[3..]);
    });
}

#[test]
fn a_waiting_tool_is_offered_only_what_it_takes() {
    with(|v, cx| {
        let at = spot(v);
        for (kind, want) in [
            (PickKind::Edge, vec![ALL[3]]),
            (PickKind::Face, vec![ALL[0], ALL[2], ALL[4], ALL[6]]),
            (PickKind::Body, vec!["body2", "body1"]),
        ] {
            let target = Target { field: "picks", kind, many: true };
            let mut run = ToolRun::new(Default::default(), "Tool".into(), "Tool".into(), "f1".into(), vec![target]);
            run.arm = Some(target);
            v.tool = Some(run);
            assert!(v.other_feeds_tool());
            assert!(v.offer_found(at, cx));
            assert_eq!(names(v), want, "{kind:?}");
        }

        v.picking.choice = None;
        v.tool.as_mut().unwrap().arm = None;
        v.offer_other_here(cx);
        assert!(v.pick_choice().is_none(), "a tool that takes no pick keeps the selection as it is");
        v.tool = None;
        v.offer_other_here(cx);
        assert!(v.pick_choice().is_some());
    });
}
