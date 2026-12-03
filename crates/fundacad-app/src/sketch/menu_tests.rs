use glam::DVec2;
use serde_json::{json, Value};

use super::Entry;
use crate::sketch::{add_sketch, Editor, Tool};

const TOL: f64 = 1.0;

fn editor(shapes: Value) -> Editor {
    let mut d = json!({"features": []}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.entities = shapes.as_array().unwrap().clone();
    e.resolve(false);
    e
}

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn shapes() -> Value {
    let source = json!({"kind": "edge", "body": "b1", "sel": {"kind": "edge", "by": "nearest", "point": [0, 0, 0]}});
    json!([
        {"id": "l1", "type": "line", "x1": 0, "y1": 0, "x2": 20, "y2": 0},
        {"id": "c1", "type": "circle", "x": 40, "y": 0, "radius": 5},
        {"id": "a1", "type": "arc", "x1": 80, "y1": 0, "x2": 90, "y2": 0, "mx": 85, "my": 5},
        {"id": "pt", "type": "point", "x": 30, "y": 30},
        {"id": "r1", "type": "rectangle", "x": 0, "y": 50, "width": 10, "height": 4},
        {"id": "p1", "type": "projected", "source": source, "curve": {"kind": "line", "x1": 0, "y1": -30, "x2": 20, "y2": -30}},
        {"id": "b1", "type": "bspline", "poles": [{"x": 0, "y": 80}, {"x": 10, "y": 90}, {"x": 20, "y": 80}], "closed": false},
        {"id": "b2", "type": "bspline", "poles": [{"x": 50, "y": 80}, {"x": 60, "y": 90}], "closed": false}
    ])
}

fn tail(on: bool) -> Vec<Entry> {
    vec![Entry::Construction(on), Entry::Separator, Entry::Delete(1)]
}

#[test]
fn an_empty_spot_with_nothing_selected_offers_exit_sketching() {
    let mut e = editor(shapes());
    assert_eq!(e.menu(Some(p(200.0, 200.0)), TOL), [Entry::Exit]);
    assert_eq!(e.menu(None, TOL), [Entry::Exit]);
}

#[test]
fn a_right_click_selects_the_shape_under_it() {
    let mut e = editor(shapes());
    e.selected = vec!["c1".into()];
    e.menu(Some(p(10.0, 0.0)), TOL);
    assert_eq!(e.single().as_deref(), Some("l1"));
    e.menu(Some(p(200.0, 200.0)), TOL);
    assert_eq!(e.single().as_deref(), Some("l1"), "a miss keeps the selection");
}

#[test]
fn a_line_offers_horizontal_vertical_and_a_fix_on_the_clicked_end() {
    let mut e = editor(shapes());
    let mut want = vec![Entry::Rule("horizontal"), Entry::Rule("vertical"), Entry::Separator];
    want.extend(tail(false));
    assert_eq!(e.menu(Some(p(10.0, 0.0)), TOL), want);
    let mut want =
        vec![Entry::Rule("horizontal"), Entry::Rule("vertical"), Entry::Fix { p: 1, label: "fix" }, Entry::Separator];
    want.extend(tail(false));
    assert_eq!(e.menu(Some(p(19.8, 0.0)), TOL), want);
}

#[test]
fn a_circle_and_an_arc_offer_their_fixes_and_a_radius_until_sized() {
    let mut e = editor(shapes());
    let mut want = vec![Entry::Fix { p: 0, label: "fixCentre" }, Entry::Radius, Entry::Separator];
    want.extend(tail(false));
    assert_eq!(e.menu(Some(p(45.0, 0.0)), TOL), want);
    e.constraints.push(json!({"type": "diameter", "circle": "c1", "value": 10}));
    assert!(!e.menu(Some(p(45.0, 0.0)), TOL).contains(&Entry::Radius));
    let arc = e.menu(Some(p(85.0, 5.0)), TOL);
    assert_eq!(
        arc[..4],
        [
            Entry::Fix { p: 2, label: "fixCentre" },
            Entry::Fix { p: 0, label: "fixStart" },
            Entry::Fix { p: 1, label: "fixEnd" },
            Entry::Radius
        ]
    );
}

#[test]
fn a_point_offers_fix_and_a_rectangle_side_no_constraints() {
    let mut e = editor(shapes());
    let mut want = vec![Entry::Fix { p: 0, label: "fix" }, Entry::Separator];
    want.extend(tail(false));
    e.selected = vec!["pt".into()];
    assert_eq!(e.menu(None, TOL), want);
    e.entities[4]["construction"] = json!(true);
    e.resolve(false);
    assert_eq!(e.menu(Some(p(2.0, 48.0)), TOL), tail(true));
    assert_eq!(e.single().as_deref(), Some("r1~0"));
}

#[test]
fn a_rectangle_corner_offers_fix_on_that_corner() {
    let mut e = editor(shapes());
    let corners = e.solved.entities.iter().find(|x| x.id() == "r1").unwrap().dim_ref_points();
    let (k, q) = corners[2];
    let rows = e.menu(Some(p(q.x + 0.1, q.y)), TOL);
    assert!(e.single().as_deref().is_some_and(|s| s.starts_with("r1~")));
    assert_eq!(rows[0], Entry::Fix { p: k, label: "fix" });
    assert!(e.menu_run(&rows[0]).is_some());
    assert_eq!(e.constraints[0], json!({"type": "fix", "e": "r1", "p": k}));
}

#[test]
fn a_projected_curve_offers_break_link_and_no_constraints() {
    let mut e = editor(shapes());
    let mut want = vec![Entry::BreakLink(1)];
    want.extend(tail(false));
    assert_eq!(e.menu(Some(p(10.0, -30.0)), TOL), want);
    assert!(e.menu_run(&Entry::BreakLink(1)).is_some());
    assert_eq!(e.entities[5]["type"], "line");
    assert!(!e.menu(Some(p(10.0, -30.0)), TOL).contains(&Entry::BreakLink(1)));
}

#[test]
fn a_control_point_curve_offers_close_until_closed_then_open() {
    let mut e = editor(shapes());
    e.selected = vec!["b1".into()];
    assert_eq!(e.menu(None, TOL)[0], Entry::CloseCurve { enabled: true });
    assert!(e.menu_run(&Entry::CloseCurve { enabled: true }).is_some());
    assert_eq!(e.entities[6]["closed"], true);
    assert_eq!(e.menu(None, TOL)[0], Entry::OpenCurve);
    e.selected = vec!["b2".into()];
    assert_eq!(e.menu(None, TOL)[0], Entry::CloseCurve { enabled: false }, "two poles cannot close");
}

#[test]
fn close_and_open_curve_drop_stored_knots_and_keep_the_degree() {
    let poles = json!([{"x": -6.5, "y": 12}, {"x": 4, "y": 27.5}, {"x": 19, "y": 15}, {"x": 31.5, "y": 33}]);
    let mut e = editor(json!([
        {"id": "b1", "type": "bspline", "poles": poles, "degree": 2, "knots": [0, 0.6, 2], "construction": true},
        {"id": "b2", "type": "bspline", "poles": poles, "degree": 2, "closed": true, "knots": [0, 1, 1.5, 3, 4]},
        {"id": "b3", "type": "bspline", "poles": poles, "knots": [0, 2]}
    ]));
    e.selected = vec!["b1".into()];
    assert!(e.menu_run(&Entry::CloseCurve { enabled: true }).is_some());
    e.selected = vec!["b2".into()];
    assert!(e.menu_run(&Entry::OpenCurve).is_some());
    assert_eq!(
        e.entities,
        [
            json!({"id": "b1", "type": "bspline", "poles": poles, "degree": 2, "closed": true, "construction": true}),
            json!({"id": "b2", "type": "bspline", "poles": poles, "degree": 2, "closed": false}),
            json!({"id": "b3", "type": "bspline", "poles": poles, "knots": [0, 2]})
        ]
    );
}

#[test]
fn the_rows_run_their_edits() {
    let mut e = editor(shapes());
    e.menu(Some(p(10.0, 0.0)), TOL);
    assert!(e.menu_run(&Entry::Rule("horizontal")).is_some());
    assert_eq!(e.constraints.last().unwrap(), &json!({"type": "horizontal", "line": "l1"}));
    e.menu(Some(p(45.0, 0.0)), TOL);
    assert!(e.menu_run(&Entry::Fix { p: 0, label: "fixCentre" }).is_some());
    assert_eq!(e.constraints.last().unwrap()["type"], "fix");
    assert!(e.menu_run(&Entry::Radius).is_some());
    let r = e.constraints.last().unwrap();
    assert_eq!((r["type"].as_str(), r["e"].as_str(), r["value"].as_f64()), (Some("radius"), Some("c1"), Some(5.0)));
    assert!(e.menu_run(&Entry::Construction(false)).is_some());
    assert!(e.is_construction("c1"));
    assert!(e.menu_run(&Entry::Delete(1)).is_some());
    assert!(e.entities.iter().all(|x| x["id"] != "c1"));
    assert!(e.constraints.iter().all(|c| c.get("e").and_then(Value::as_str) != Some("c1")));
}

#[test]
fn other_tools_give_no_menu_and_dimension_offers_driven() {
    let mut e = editor(shapes());
    e.arm(Tool::Line);
    assert!(e.menu(Some(p(10.0, 0.0)), TOL).is_empty());
    e.arm(Tool::Dimension);
    let rows = |on: bool| {
        [Entry::DimRound("radius", false), Entry::DimRound("diameter", false), Entry::Separator, Entry::Driven(on)]
    };
    assert_eq!(e.menu(None, TOL), rows(false));
    e.reference = true;
    assert_eq!(e.menu(None, TOL), rows(true));
}

#[test]
fn the_dimension_menu_picks_radius_or_diameter_for_the_next_round() {
    let mut e = editor(shapes());
    e.arm(Tool::Dimension);
    e.menu_run(&Entry::DimRound("radius", false));
    assert_eq!(e.menu(None, TOL)[0], Entry::DimRound("radius", true));
    e.click(p(45.0, 0.0), 1.0);
    assert_eq!(e.constraints.last().unwrap()["type"], "radius");
    e.menu_run(&Entry::DimRound("diameter", false));
    e.click(p(85.0, 5.0), 1.0);
    let last = e.constraints.last().unwrap();
    assert_eq!((last["type"].as_str(), last["circle"].as_str()), (Some("diameter"), Some("a1")));
    e.menu_run(&Entry::DimRound("diameter", true));
    assert_eq!(e.dim_round, None);
    e.arm(Tool::Select);
    e.arm(Tool::Dimension);
    assert_eq!(e.dim_round, None);
}

#[test]
fn the_offset_menu_greys_flip_ok_and_cancel_until_a_curve_is_picked() {
    let mut e = editor(json!([{"id": "c1", "type": "circle", "x": 0, "y": 0, "radius": 5}]));
    e.arm(Tool::Offset);
    let idle = e.menu(None, TOL);
    assert_eq!(
        idle,
        [
            Entry::Chain(true),
            Entry::Flip { enabled: false },
            Entry::Separator,
            Entry::Ok { enabled: false },
            Entry::Cancel { enabled: false }
        ]
    );
    assert!(idle.iter().filter(|r| r.checked().is_none() && *r != &Entry::Separator).all(|r| !r.enabled()));
    e.menu_run(&Entry::Chain(true));
    assert!(!e.offset_chain);
    e.click(p(5.0, 0.0), 10.0);
    assert_eq!(
        e.menu(None, TOL),
        [
            Entry::Chain(false),
            Entry::Flip { enabled: true },
            Entry::Separator,
            Entry::Ok { enabled: true },
            Entry::Cancel { enabled: true }
        ]
    );
}

#[test]
fn flip_puts_the_offset_on_the_other_side_and_ok_applies_it() {
    let mut e = editor(json!([{"id": "c1", "type": "circle", "x": 0, "y": 0, "radius": 5}]));
    e.arm(Tool::Offset);
    e.click(p(5.0, 0.0), 10.0);
    e.hover(p(8.0, 0.0), 10.0);
    assert_eq!(e.modify_preview()[0]["radius"], 8.0);
    e.menu_run(&Entry::Flip { enabled: true });
    assert_eq!(e.modify_preview()[0]["radius"], 2.0);
    assert!(e.menu_run(&Entry::Ok { enabled: true }).is_some());
    assert_eq!(e.constraints[0]["value"], -3.0);
    assert_eq!(e.tool, Tool::Offset, "the tool stays armed for the next curve");
}

#[test]
fn flip_turns_a_typed_distance_and_cancel_drops_the_pick() {
    let mut e = editor(json!([{"id": "c1", "type": "circle", "x": 0, "y": 0, "radius": 5}]));
    e.arm(Tool::Offset);
    e.click(p(5.0, 0.0), 10.0);
    e.entry_key("2", Some("2"));
    assert_eq!(e.modify_preview()[0]["radius"], 7.0);
    e.menu_run(&Entry::Flip { enabled: true });
    assert_eq!(e.entry.as_deref(), Some("-2"));
    assert_eq!(e.modify_preview()[0]["radius"], 3.0);
    e.menu_run(&Entry::Flip { enabled: true });
    assert_eq!(e.entry.as_deref(), Some("2"));
    e.menu_run(&Entry::Cancel { enabled: true });
    assert!(e.offset.is_none() && e.entry.is_none());
    assert!(e.constraints.is_empty());
}

#[test]
fn each_row_reads_fundacad_1s_label() {
    assert_eq!(Entry::Exit.label(), "Exit Sketching");
    assert_eq!(Entry::BreakLink(2).label(), "Break Link (2)");
    assert_eq!(Entry::Fix { p: 2, label: "fixCentre" }.label(), "Fix centre");
    assert_eq!(Entry::Driven(true).label(), "Driven (reference)");
    assert_eq!(Entry::Chain(true).label(), "Chain Selection");
    assert_eq!(Entry::Flip { enabled: true }.label(), "Flip");
    assert_eq!(Entry::Construction(true).checked(), Some(true));
    assert_eq!(Entry::Delete(1).command(), Some("delete"));
}

fn projected(id: &str, x1: f64, y1: f64, x2: f64, y2: f64) -> Value {
    let source = json!({"kind": "edge", "body": "b1", "sel": {"kind": "edge", "by": "nearest", "point": [0, 0, 0]}});
    json!({"id": id, "type": "projected", "source": source, "curve": {"kind": "line", "x1": x1, "y1": y1, "x2": x2, "y2": y2}})
}

#[test]
fn a_projected_edge_chain_offsets_as_one_and_flips() {
    let mut e = editor(json!([
        projected("p1", 0.0, 0.0, 10.0, 0.0),
        projected("p2", 10.0, 0.0, 10.0, 10.0),
        projected("p3", 10.0, 10.0, 0.0, 10.0),
        projected("p4", 0.0, 10.0, 0.0, 0.0)
    ]));
    e.arm(Tool::Offset);
    e.click(p(5.0, 0.0), 10.0);
    assert_eq!(e.picked(), ["p1", "p2", "p3", "p4"]);
    e.hover(p(5.0, 2.0), 10.0);
    let inside = e.modify_preview();
    assert_eq!(inside.len(), 4);
    e.menu_run(&Entry::Flip { enabled: true });
    let outside = e.modify_preview();
    assert_eq!(outside.len(), 4);
    assert_ne!(inside, outside);
    assert!(e.menu_run(&Entry::Ok { enabled: true }).is_some());
    assert_eq!(e.entities.len(), 8);
    assert_eq!(e.constraints[0]["type"], "offset");
    assert_eq!(e.constraints[0]["pairs"].as_array().unwrap().len(), 4);
}
