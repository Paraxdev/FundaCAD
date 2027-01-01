use serde_json::{json, Value};

use super::*;
use crate::tools::run::Run;

fn edge_at(x: f64) -> Value {
    json!({"kind": "edge", "by": "nearest", "point": [x, 0, 10], "body": "f1"})
}

fn blend_run(edges: Vec<Value>) -> (Run, tools::Doc) {
    let before = json!({"features": [{"id": "f1", "type": "box"}]}).as_object().unwrap().clone();
    let mut now = before.clone();
    tools::insert(&mut now, json!({"id": "f2", "type": "fillet", "radius": 2, "edges": edges})).unwrap();
    (Run::new(before, "Fillet / Chamfer".into(), "Add Fillet 1".into(), "f2".into(), vec![EDGES]), now)
}

#[test]
fn removing_an_edge_keeps_the_others_and_leaves_the_pick_alone() {
    let (mut r, mut d) = blend_run(vec![edge_at(1.), edge_at(2.), edge_at(3.)]);
    drop_entries(&mut r, &mut d, &[edge_at(2.)]).unwrap();
    assert_eq!(tools::entries(&d, "f2", "edges"), [edge_at(1.), edge_at(3.)]);
    assert_eq!(r.arm, None);
    drop_entries(&mut r, &mut d, &[edge_at(7.)]).unwrap();
    assert_eq!(tools::entries(&d, "f2", "edges").len(), 2);
}

#[test]
fn removing_the_last_edge_arms_the_edge_pick_and_ok_waits_for_one() {
    let (mut r, mut d) = blend_run(vec![edge_at(1.)]);
    drop_entries(&mut r, &mut d, &[edge_at(1.)]).unwrap();
    assert!(tools::entries(&d, "f2", "edges").is_empty());
    assert_eq!(r.arm, Some(EDGES));
    assert!(r.missing(&d).is_some());
    assert!(r.finish(&mut d, true).is_err());
}

#[test]
fn a_flip_and_back_finds_the_fillets_options_again_and_names_the_new_step_for_the_treatment() {
    let (mut r, mut d) = blend_run(vec![edge_at(1.)]);
    tools::set_target(&mut d, "f2", "profile", json!(0.5), false, false).unwrap();
    flip_run(&mut r, &mut d).unwrap();
    let f = tools::feature(&d, "f2").unwrap();
    assert_eq!((f["type"].as_str(), f["distance"].as_f64(), f.get("profile")), (Some("chamfer"), Some(2.), None));
    assert!(r.label.contains("Chamfer"), "{}", r.label);
    flip_run(&mut r, &mut d).unwrap();
    let f = tools::feature(&d, "f2").unwrap();
    assert_eq!(
        (f["type"].as_str(), f["radius"].as_f64(), f["profile"].as_f64()),
        (Some("fillet"), Some(2.), Some(0.5))
    );
    assert!(r.label.contains("Fillet"), "{}", r.label);
    assert!(r.finish(&mut d, true).unwrap().is_some());
}

#[test]
fn a_flip_of_a_saved_blend_keeps_the_edit_label() {
    let (_, mut d) = blend_run(vec![edge_at(1.)]);
    let mut r = Run::new(d.clone(), "Edges of Fillet 1".into(), "edges of Fillet 1".into(), "f2".into(), vec![]);
    flip_run(&mut r, &mut d).unwrap();
    assert_eq!(r.label, "edges of Fillet 1");
    assert_eq!(tools::feature(&d, "f2").unwrap()["type"], "chamfer");
}

fn edge_pick(x: f32) -> Pick {
    Pick::Edge { body: "f1".into(), edge: 0, mid: [x, 0., 10.], dir: Some([0., 1., 0.]) }
}

fn sel(x: f32) -> Value {
    edge_pick(x).selector().unwrap()
}

fn line_at(x: f32) -> Vec<Vec3> {
    vec![Vec3::new(x, -5., 10.), Vec3::new(x, 5., 10.)]
}

#[test]
fn a_click_on_an_edge_not_held_adds_it_and_one_on_a_held_edge_drops_it() {
    let (mut r, mut d) = blend_run(vec![edge_at(1.), edge_at(2.)]);
    let entries = tools::entries(&d, "f2", "edges");
    let (pick, line) = (edge_pick(3.), line_at(3.));
    let t = toggle(&entries, &[None, None], Some(Clicked { pick: &pick, line: &line, px: 2. }), None);
    assert_eq!(t, Toggle::Add(sel(3.)));
    Change::Add(vec![sel(3.)]).apply(&mut r, &mut d).unwrap();
    assert_eq!(tools::entries(&d, "f2", "edges"), [edge_at(1.), edge_at(2.), sel(3.)]);
    let entries = tools::entries(&d, "f2", "edges");
    let (pick, line) = (edge_pick(2.), line_at(2.));
    let t = toggle(&entries, &[None, None, None], Some(Clicked { pick: &pick, line: &line, px: 2. }), None);
    assert_eq!(t, Toggle::Drop(1));
    Change::Drop(vec![entries[1].clone()]).apply(&mut r, &mut d).unwrap();
    assert_eq!(tools::entries(&d, "f2", "edges"), [edge_at(1.), sel(3.)]);
    assert_eq!(r.arm, None);
}

#[test]
fn a_click_off_every_edge_keeps_the_tool_and_its_members() {
    let (r, d) = blend_run(vec![edge_at(1.)]);
    let entries = tools::entries(&d, "f2", "edges");
    let t = toggle(&entries, &[Some(40.)], None, None);
    assert_eq!(t, Toggle::Keep);
    assert_eq!(tools::entries(&d, "f2", "edges"), [edge_at(1.)]);
    assert!(r.missing(&d).is_none());
}

#[test]
fn a_members_line_in_reach_drops_it_unless_a_model_edge_is_clearly_nearer() {
    let entries = vec![edge_at(1.), edge_at(2.)];
    let (pick, line) = (edge_pick(7.), line_at(7.));
    let near = |px| Some(Clicked { pick: &pick, line: &line, px });
    assert_eq!(toggle(&entries, &[Some(9.), Some(4.)], None, None), Toggle::Drop(1));
    assert_eq!(toggle(&entries, &[Some(15.), Some(14.)], None, None), Toggle::Keep);
    assert_eq!(toggle(&entries, &[Some(8.), None], near(3.), None), Toggle::Drop(0));
    assert_eq!(toggle(&entries, &[Some(10.), None], near(3.), None), Toggle::Add(sel(7.)));
}

#[test]
fn the_last_member_toggled_off_arms_the_edge_pick() {
    let (mut r, mut d) = blend_run(vec![edge_at(1.)]);
    Change::Drop(vec![edge_at(1.)]).apply(&mut r, &mut d).unwrap();
    assert!(tools::entries(&d, "f2", "edges").is_empty());
    assert_eq!(r.arm, Some(EDGES));
}

#[test]
fn the_screen_distance_runs_to_the_nearest_segment_and_skips_points_behind_the_camera() {
    let flat = |p: Vec3| (p.z >= 0.).then(|| Vec2::new(p.x, p.y));
    let line = [Vec3::new(0., 0., 0.), Vec3::new(10., 0., 0.), Vec3::new(10., 10., -1.)];
    assert_eq!(screen_distance(&line, flat, Vec2::new(5., 3.)), 3.);
    assert_eq!(screen_distance(&line, flat, Vec2::new(13., 4.)), 5.);
    assert_eq!(screen_distance(&line[2..], flat, Vec2::ZERO), f32::INFINITY);
}

#[test]
fn a_click_on_a_members_rounding_drops_that_member_instead_of_adding_it_again() {
    let entries = vec![edge_at(1.), edge_at(2.)];
    let (border, near) = (line_at(1.6), line_at(9.));
    let ghosts = [Some(&line_at(1.)[..]), Some(&line_at(2.)[..])];
    let reach = rounding_reach(&json!({"type": "fillet", "radius": 0.25})).unwrap();
    assert_eq!(rounding_of(&border, &ghosts, reach), Some(1));
    assert_eq!(rounding_of(&near, &ghosts, reach), None);
    assert_eq!(rounding_of(&border, &[None, None], reach), None);
    let pick = edge_pick(1.6);
    let clicked = Some(Clicked { pick: &pick, line: &border, px: 0. });
    assert_eq!(toggle(&entries, &[Some(30.), Some(30.)], clicked, Some(1)), Toggle::Drop(1));
}

#[test]
fn a_corner_edge_running_away_from_a_member_is_not_its_rounding() {
    let ghosts = [Some(&line_at(0.)[..])];
    let side = vec![Vec3::new(0., 5., 10.), Vec3::new(0., 5., 0.)];
    assert_eq!(rounding_of(&side, &ghosts, 4.), None);
}

#[test]
fn a_chamfers_rounding_reaches_twice_its_larger_distance() {
    assert_eq!(rounding_reach(&json!({"type": "chamfer", "distance": 1, "distance2": 3})), Some(6.));
    assert_eq!(rounding_reach(&json!({"type": "fillet", "radius": "r * 2"})), None);
}

#[test]
fn the_first_edge_picked_into_an_empty_blend_ends_the_pick_and_later_ones_leave_it() {
    let (mut r, mut d) = blend_run(vec![]);
    r.set_arm(&mut d, Some(EDGES));
    let had_none = no_edges(&r, &d);
    r.pick(&mut d, edge_at(1.), None).unwrap();
    first_edge_picked(&mut r, &mut d, had_none);
    assert_eq!(r.arm, None);
    assert_eq!(tools::entries(&d, "f2", "edges"), [edge_at(1.)]);
    r.set_arm(&mut d, Some(EDGES));
    let had_none = no_edges(&r, &d);
    r.pick(&mut d, edge_at(2.), None).unwrap();
    first_edge_picked(&mut r, &mut d, had_none);
    assert_eq!(r.arm, Some(EDGES));
}

#[test]
fn ghosts_keep_a_members_unrounded_line_once_the_preview_rounds_it_away() {
    let mut g = Ghosts { lines: vec![(edge_at(1.), line_at(1.), false)], ..Default::default() };
    assert_eq!(g.rounded(&[edge_at(1.)]), [None]);
    g.rescan(&[edge_at(1.)], &Scene::default(), &[]);
    assert_eq!(g.line(&edge_at(1.)), Some(&line_at(1.)[..]));
    assert_eq!(g.rounded(&[edge_at(1.), edge_at(2.)]), [Some(&line_at(1.)[..]), None]);
    g.rescan(&[], &Scene::default(), &[]);
    assert_eq!(g.line(&edge_at(1.)), None);
}

#[test]
fn a_click_on_a_chain_member_drops_the_whole_chain_and_a_saved_member_drops_alone() {
    let (mut r, mut d) = blend_run(vec![edge_at(1.)]);
    let mut g = Ghosts::default();
    let added = Change::Add(joined(sel(2.), vec![sel(2.), sel(3.), edge_at(1.)], &tools::entries(&d, "f2", "edges")));
    assert_eq!(added, Change::Add(vec![sel(2.), sel(3.)]));
    added.apply(&mut r, &mut d).unwrap();
    g.note(&added);
    let entries = tools::entries(&d, "f2", "edges");
    assert_eq!(entries, [edge_at(1.), sel(2.), sel(3.)]);
    assert_eq!(g.chains.mates(&entries, 2), [sel(2.), sel(3.)]);
    assert_eq!(g.chains.mates(&entries, 0), [edge_at(1.)]);
    assert_eq!(g.chains.runs(&entries), [vec![0], vec![1, 2]]);
    Change::Drop(g.chains.mates(&entries, 2)).apply(&mut r, &mut d).unwrap();
    assert_eq!(tools::entries(&d, "f2", "edges"), [edge_at(1.)]);
    assert_eq!(r.arm, None);
}

#[test]
fn the_first_edge_picked_brings_its_chain_and_still_ends_the_pick() {
    let (mut r, mut d) = blend_run(vec![]);
    r.set_arm(&mut d, Some(EDGES));
    let had_none = no_edges(&r, &d);
    r.pick(&mut d, sel(1.), None).unwrap();
    Change::Add(vec![sel(1.), sel(2.)]).apply(&mut r, &mut d).unwrap();
    first_edge_picked(&mut r, &mut d, had_none);
    assert_eq!(tools::entries(&d, "f2", "edges"), [sel(1.), sel(2.)]);
    assert_eq!(r.arm, None);
}

#[test]
fn selected_edges_of_one_tangent_chain_seed_one_chain() {
    let found = vec![sel(1.), sel(2.), sel(3.)];
    let first = seed_chain(&sel(1.), found.clone(), &[]).unwrap();
    assert_eq!(first, [sel(1.), sel(2.), sel(3.)]);
    assert_eq!(seed_chain(&sel(3.), found, &[first]), None);
    assert_eq!(seed_chain(&sel(4.), vec![sel(4.)], &[]), None);
}

mod viewport {
    use std::sync::Arc;

    use glam::Vec3;
    use gpui::{point, px, size, AppContext as _, Bounds, TestAppContext};
    use serde_json::json;

    use crate::viewport::scene::tests::block;
    use crate::viewport::{Camera, Viewport};

    /// A block whose top carries two edges in one straight line and a third leaving their end at a corner, seen from
    /// `distance` above.
    fn lined(v: &mut Viewport, distance: f32) {
        let mut b = block(Vec3::ZERO, Vec3::new(10.0, 10.0, 5.0), "ex1");
        b.edges.points = vec![0., 5., 5., 5., 5., 5., 5., 5., 5., 10., 5., 5., 10., 5., 5., 10., 0., 5.];
        b.edges.counts = vec![2, 2, 2];
        v.show(&[Arc::new(b)]);
        v.win.bounds = Bounds { origin: point(px(0.), px(0.)), size: size(px(800.), px(600.)) };
        v.win.camera = Camera { target: Vec3::new(2.5, 5.0, 5.0), yaw: 0.0, pitch: 1.55, distance };
    }

    fn first_edge(v: &Viewport) -> serde_json::Value {
        v.edge_pick(0, 0).and_then(|p| p.selector()).unwrap()
    }

    #[test]
    fn a_handle_drag_takes_the_pressed_edges_tangent_chain_and_shift_the_one_edge() {
        let app = TestAppContext::single();
        let v = app.update(|cx| cx.new(|_| Viewport::new()));
        app.update(|cx| {
            v.update(cx, |v, _| {
                lined(v, 60.0);
                let e = first_edge(v);
                let chain = v.with_chains(&[e.clone()], false);
                assert_eq!(chain.len(), 2, "{chain:?}");
                assert_eq!(chain[0], e);
                assert_eq!(v.with_chains(&[e.clone()], true), [e.clone()]);
                assert_eq!(v.with_chains(&[e.clone(), chain[1].clone()], false).len(), 2, "no edge twice");
            })
        });
    }

    #[test]
    fn a_saved_blends_tangent_members_stay_one_chain_each_so_they_drop_singly() {
        let app = TestAppContext::single();
        let v = app.update(|cx| cx.new(|_| Viewport::new()));
        app.update(|cx| {
            v.update(cx, |v, _| {
                lined(v, 60.0);
                let saved = v.with_chains(&[first_edge(v)], false);
                assert_eq!(saved.len(), 2);
                let mut g = super::Ghosts::default();
                g.rescan(&saved, &v.scene, v.picking.lines());
                g.rescan(&saved, &v.scene, v.picking.lines());
                assert_eq!(g.chains.mates(&saved, 0), [saved[0].clone()]);
                assert_eq!(g.chains.mates(&saved, 1), [saved[1].clone()]);
            })
        });
    }

    #[test]
    fn zoomed_in_on_an_edge_a_pick_takes_that_edge_alone() {
        let app = TestAppContext::single();
        let v = app.update(|cx| cx.new(|_| Viewport::new()));
        app.update(|cx| {
            v.update(cx, |v, _| {
                lined(v, 60.0);
                assert!(!v.zoomed_on_edge(0, 0));
                lined(v, 2.0);
                assert!(v.zoomed_on_edge(0, 0));
                let e = first_edge(v);
                assert_eq!(v.with_chains(&[e.clone()], false), [e]);
            })
        });
    }

    #[test]
    fn members_lit_by_hover_go_dark_when_the_cursor_leaves_the_view() {
        let app = TestAppContext::single();
        let v = app.update(|cx| cx.new(|_| Viewport::new()));
        app.update(|cx| {
            v.update(cx, |v, cx| {
                v.picking.ghosts.hover = vec![json!({"kind": "edge"})];
                v.blend_left(cx);
                assert!(v.picking.ghosts.hover.is_empty());
            })
        });
    }
}

mod rim {
    use gpui::{point, px, Entity, Modifiers, TestAppContext, VisualTestContext};
    use serde_json::json;

    use super::super::{resolve, MemberRow};
    use crate::shell::start_tool;
    use crate::shell::test_app::{open, wait};
    use crate::viewport::Viewport;

    fn settled(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
        cx.run_until_parked();
        wait("the engine", cx, |cx| v.read(cx).shows_model() && !v.read(cx).building());
        cx.run_until_parked();
    }

    fn rows(v: &Entity<Viewport>, cx: &mut VisualTestContext) -> Vec<MemberRow> {
        cx.update(|_, cx| v.read(cx).blend_members().map(|m| m.rows).unwrap_or_default())
    }

    /// A fillet started on one top edge of a box with its four corners rounded, so the whole rim is one tangent run.
    fn rim(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
        let corner = |x: f64, y: f64| json!({"kind": "edge", "by": "nearest", "point": [x, y, 0.0], "body": "body1"});
        let corners = [corner(15., 12.), corner(-15., 12.), corner(15., -12.), corner(-15., -12.)];
        let mut doc = crate::files::new_document();
        doc.insert(
            "features".into(),
            json!([
                {"id": "f1", "type": "box", "length": 30.0, "width": 24.0, "height": 20.0},
                {"id": "f2", "type": "fillet", "radius": 5.0, "edges": corners},
            ]),
        );
        cx.update(|_, cx| v.update(cx, |v, cx| v.open_doc(doc, cx)).unwrap());
        settled(v, cx);
        start_on_rim(v, cx);
    }

    fn start_on_rim(v: &Entity<Viewport>, cx: &mut VisualTestContext) {
        let edge = json!({"kind": "edge", "by": "nearest", "point": [0.0, 12.0, 10.0], "body": "body1"});
        cx.update(|_, cx| {
            v.update(cx, |v, cx| {
                let pick = resolve(&v.scene, v.picking.lines(), &edge).expect("the rim's edge");
                v.set_selection(vec![pick], cx);
            });
            start_tool(v, crate::tools::tool("fillet").unwrap(), cx);
        });
        settled(v, cx);
    }

    #[gpui::test]
    fn a_tangent_run_is_one_row_that_lights_its_edges_and_is_removed_whole(app: &mut TestAppContext) {
        let Some((_, v, cx)) = open(app, None) else { return };
        rim(&v, cx);
        assert_eq!(rows(&v, cx), [MemberRow { at: 0, edges: 8, lost: 0, lit: false }]);
        let row = cx.debug_bounds("blend-edge-0").expect("the row").center();
        cx.simulate_mouse_move(row, None, Modifiers::default());
        assert!(rows(&v, cx)[0].lit);
        cx.simulate_mouse_move(point(row.x, row.y + px(400.)), None, Modifiers::default());
        assert!(!rows(&v, cx)[0].lit);
        cx.update(|_, cx| v.update(cx, |v, cx| v.drop_blend_edge(0, cx)));
        assert!(rows(&v, cx).is_empty());
    }

    #[gpui::test]
    fn an_undo_ends_a_running_blend_and_the_next_one_picks_afresh(app: &mut TestAppContext) {
        let Some((_, v, cx)) = open(app, None) else { return };
        rim(&v, cx);
        cx.update(|_, cx| v.update(cx, |v, cx| v.undo(cx)));
        settled(&v, cx);
        let steps = |cx: &mut VisualTestContext| cx.update(|_, cx| v.read(cx).doc().unwrap()["features"].clone());
        assert_eq!(steps(cx).as_array().map(Vec::len), Some(2));
        assert!(cx.update(|_, cx| v.read(cx).running().is_none()));
        start_on_rim(&v, cx);
        assert_eq!(rows(&v, cx).len(), 1);
        assert_eq!(steps(cx)[2]["edges"].as_array().map(Vec::len), Some(8));
    }
}
