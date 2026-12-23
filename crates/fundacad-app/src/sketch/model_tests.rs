use glam::{DVec2, DVec3, Vec3};
use serde_json::{json, Map, Value};

use super::*;
use crate::i18n::t;

fn doc() -> Map<String, Value> {
    let mut d = json!({"features": [], "parameters": {"w": 40}}).as_object().cloned().unwrap();
    add_sketch(&mut d, json!("XY")).unwrap();
    d
}

fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn editor() -> Editor {
    Editor::open(&doc(), "sketch1").unwrap()
}

#[test]
fn a_new_sketch_is_written_in_the_funda_shape() {
    let d = doc();
    let f = feature(&d, "sketch1").unwrap();
    assert_eq!(f["type"], "sketch");
    assert_eq!(f["plane"], "XY");
    assert_eq!(f["name"], "Sketch 1");
}

#[test]
fn named_planes_follow_fundacad_1_axes() {
    let xz = Plane::named("XZ").unwrap();
    assert_eq!(xz.to_3d(p(1.0, 2.0)), DVec3::new(1.0, 0.0, 2.0));
    assert_eq!(xz.n, DVec3::new(0.0, -1.0, 0.0));
    let face = Plane::on_face(Vec3::new(0.0, 0.0, 5.0), Vec3::Z);
    assert_eq!(face.to_2d(DVec3::new(3.0, 4.0, 5.0)), p(3.0, 4.0));
    assert_eq!(Plane::from_spec(&face.spec()).unwrap(), face);
    let hit = Plane::named("XY").unwrap().hit(Vec3::new(2.0, 3.0, 10.0), Vec3::NEG_Z).unwrap();
    assert_eq!(hit, p(2.0, 3.0));
}

#[test]
fn a_nearly_level_line_is_drawn_horizontal_and_chains_on() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    assert_eq!(e.click(p(0.0, 0.0), 10.0), None);
    assert_eq!(e.click(p(20.0, 0.5), 10.0).as_deref(), Some("Add Line 1"));
    assert_eq!(e.entities[0]["y2"].as_f64(), Some(0.0));
    assert!(e.constraints.iter().any(|c| c["type"] == "horizontal" && c["line"] == "line1"));
    // The chain goes on from the end, and the next line's start is tied to it.
    assert_eq!(e.clicks.len(), 1);
    e.click(p(20.0, 10.0), 10.0);
    assert!(e.constraints.iter().any(|c| c["type"] == "coincident" && c["e1"] == "line2" && c["e2"] == "line1"));
    assert!(e.constraints.iter().any(|c| c["type"] == "vertical" && c["line"] == "line2"));
}

#[test]
fn a_one_cell_rise_snapped_on_the_grid_is_kept_and_unsnapped_it_is_squared() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    e.click(p(10.0, -15.0), 10.0);
    e.hover(p(210.0, -10.0), 10.0);
    assert_eq!((e.line_axis_hint(), e.preview().map(|v| v["y2"].clone())), (None, Some(json!(-10.0))));
    e.click(p(210.0, -10.0), 10.0);
    assert_eq!(e.entities[0]["y2"].as_f64(), Some(-10.0));
    assert!(e.constraints.iter().all(|c| c["type"] != "horizontal"));

    let mut e = editor();
    e.snap_grid = false;
    e.set_tool(Tool::Line);
    e.click(p(10.0, -15.0), 10.0);
    e.hover(p(210.0, -10.0), 10.0);
    assert_eq!((e.line_axis_hint(), e.preview().map(|v| v["y2"].clone())), (Some("horizontal"), Some(json!(-15.0))));
    e.click(p(210.0, -10.0), 10.0);
    assert_eq!(e.entities[0]["y2"].as_f64(), Some(-15.0));
    assert_eq!(e.constraints.iter().filter(|c| c["type"] == "horizontal" && c["line"] == "line1").count(), 1);
}

#[test]
fn the_axis_hint_names_vertical_only_while_a_line_is_drawn() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    e.hover(p(-7.3, 4.1), 10.0);
    assert_eq!(e.line_axis_hint(), None);
    e.click(p(-7.3, 4.1), 10.0);
    e.hover(p(-6.1, 64.7), 10.0);
    assert_eq!(e.line_axis_hint(), Some("vertical"));
    e.hover(p(30.2, 64.7), 10.0);
    assert_eq!(e.line_axis_hint(), None);
    e.set_tool(Tool::Rectangle);
    e.click(p(-7.3, 4.1), 10.0);
    e.hover(p(-6.1, 64.7), 10.0);
    assert_eq!(e.line_axis_hint(), None);
}

#[test]
fn snapping_prefers_endpoints_then_alignment_then_the_grid() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    e.click(p(0.0, 0.0), 10.0);
    e.click(p(25.0, 15.0), 10.0);
    let cands = snap::candidates(&e.solved.entities, &e.plane);
    let s = snap::snap(p(24.6, 15.3), &cands, &snap::curves(&e.solved.entities), 10.0, true);
    assert_eq!((s.kind, s.p), (snap::Kind::Endpoint, p(25.0, 15.0)));
    let s = snap::snap(p(12.4, 7.6), &cands, &snap::curves(&e.solved.entities), 10.0, true);
    assert_eq!(s.kind, snap::Kind::Midpoint);
    let s = snap::snap(p(24.8, 40.3), &cands, &snap::curves(&e.solved.entities), 10.0, true);
    assert_eq!((s.kind, s.p), (snap::Kind::Align, p(25.0, 40.0)));
    let s = snap::snap(p(51.0, 61.0), &cands, &snap::curves(&e.solved.entities), 10.0, true);
    assert_eq!((s.kind, s.p), (snap::Kind::Grid, p(50.0, 60.0)));
}

#[test]
fn the_grid_takes_each_axis_only_near_its_line_as_fc1() {
    let s = snap::snap(p(52.3, 60.4), &[], &[], 10.0, true);
    assert_eq!((s.kind, s.p), (snap::Kind::Grid, p(52.3, 60.0)), "x is 2.3 mm, 23 px, off its line");
    let s = snap::snap(p(52.3, 57.6), &[], &[], 10.0, true);
    assert_eq!((s.kind, s.p), (snap::Kind::Free, p(52.3, 57.6)), "between lines the cursor is followed");
    let s = snap::snap(p(52.3, 57.6), &[], &[], 10.0, false);
    assert_eq!(s.kind, snap::Kind::Free);
}

#[test]
fn a_closed_line_loop_and_a_rectangle_are_regions() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    for q in [p(0.0, 0.0), p(30.0, 0.0), p(30.0, 20.0), p(0.0, 20.0), p(0.0, 0.0)] {
        e.click(q, 10.0);
    }
    assert!(e.clicks.is_empty(), "closing on the start ends the chain");
    assert_eq!(e.regions().len(), 1);
    e.set_tool(Tool::Rectangle);
    e.click(p(50.0, 0.0), 10.0);
    e.click(p(70.0, 10.0), 10.0);
    let regions = e.regions();
    assert_eq!(regions.len(), 2);
    assert!(regions::contains(&regions[1], regions::inside(&regions[1], &[]).unwrap()));
}

#[test]
fn dimensions_drive_the_sketch_and_fix_its_freedom() {
    let mut e = editor();
    e.set_tool(Tool::Rectangle);
    e.click(p(0.0, 0.0), 10.0);
    e.click(p(30.0, 20.0), 10.0);
    assert!(e.solved.dof > 0);
    // The first corner snapped to the origin is tied to it.
    let dims = e.dims(5.0);
    assert!(dims
        .iter()
        .any(|d| d.key == "entities.rect1.width" && d.value == 30.0 && d.label == "Width of Rectangle 1"));
    e.set_tool(Tool::Dimension);
    assert_eq!(e.click(p(15.0, 0.2), 10.0).as_deref(), Some("Dimension Rectangle 1"));
    e.click(p(30.1, 10.0), 10.0);
    let dims = e.dims(5.0);
    let len = dims.iter().find(|d| d.label == "Length of Rectangle 1 edge 1").unwrap();
    assert!(!dims.iter().any(|d| d.key == "entities.rect1.width"), "the constraint stands in for the width");
    let key = len.key.clone();
    e.set_dim(&key, 50.0).unwrap();
    let Some(Entity::Rectangle { width, height, .. }) = e.solved.entities.first() else { panic!() };
    assert!((width - 50.0).abs() < 1e-6 && (height - 20.0).abs() < 1e-6, "{width} {height}");
    assert!(e.set_dim(&key, -1.0).is_err());
}

#[test]
fn a_circle_snapped_to_an_endpoint_is_tied_to_it() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    e.click(p(0.0, 0.0), 10.0);
    e.click(p(20.0, 5.0), 10.0);
    e.escape();
    e.set_tool(Tool::Circle);
    e.click(p(20.2, 5.1), 10.0);
    e.click(p(25.0, 5.0), 10.0);
    assert!(e
        .constraints
        .iter()
        .any(|c| c["type"] == "coincident" && c["e1"] == "circle1" && c["e2"] == "line1" && c["p2"] == 1));
}

#[test]
fn construction_and_delete_edit_the_selected_shape() {
    let mut e = editor();
    e.set_tool(Tool::Circle);
    e.click(p(0.0, 0.0), 10.0);
    e.click(p(10.0, 0.0), 10.0);
    e.set_tool(Tool::Select);
    e.click(p(10.05, 0.0), 10.0);
    assert_eq!(e.single().as_deref(), Some("circle1"));
    assert_eq!(e.toggle_construction().as_deref(), Some("Construction Circle 1"));
    assert!(e.regions().is_empty(), "construction shapes make no region");
    e.set_tool(Tool::Dimension);
    e.click(p(10.0, 0.0), 10.0);
    e.selected = vec!["circle1".into()];
    assert_eq!(e.delete_selected().as_deref(), Some("Delete Circle 1"));
    assert!(e.entities.is_empty() && e.constraints.is_empty());
}

#[test]
fn a_dragged_point_moves_through_the_solver_and_writes_back() {
    let mut e = editor();
    e.set_tool(Tool::Line);
    e.click(p(5.0, 5.0), 10.0);
    e.click(p(25.0, 5.3), 10.0);
    e.escape();
    e.set_tool(Tool::Select);
    assert!(e.drag_start(p(25.2, 5.0), 1.0));
    e.drag_to(p(40.0, 9.0));
    assert!(e.drag_end().is_some());
    let l = &e.entities[0];
    assert!((l["y2"].as_f64().unwrap() - l["y1"].as_f64().unwrap()).abs() < 1e-6, "horizontal holds: {l}");
    assert!((l["x2"].as_f64().unwrap() - 40.0).abs() < 1e-6, "{l}");
}

#[test]
fn a_select_drag_lands_on_another_shape_s_endpoint_but_not_its_own_unless_ctrl_is_held() {
    let mut e = editor();
    e.entities = vec![
        json!({"id": "l0", "type": "line", "x1": 3.0, "y1": -2.0, "x2": 18.0, "y2": 9.0}),
        json!({"id": "l1", "type": "line", "x1": 30.0, "y1": 4.0, "x2": 41.0, "y2": 15.0}),
    ];
    e.resolve(false);
    let start = |e: &Editor| {
        let l = &e.entities[1];
        p(l["x1"].as_f64().unwrap(), l["y1"].as_f64().unwrap())
    };
    assert!(e.drag_start(p(30.2, 4.1), 1.0));
    e.drag_snapped(p(18.4, 9.3), 10.0, false);
    assert!(start(&e).distance(p(18.0, 9.0)) < 1e-6, "{:?}", e.entities[1]);
    assert_eq!(e.cursor.as_ref().map(|c| c.kind), Some(snap::Kind::Endpoint));
    e.drag_snapped(p(18.4, 9.3), 10.0, true);
    assert!(start(&e).distance(p(18.4, 9.3)) < 1e-6, "{:?}", e.entities[1]);
    assert_eq!(e.cursor.as_ref().map(|c| c.kind), Some(snap::Kind::Free));
    e.drag_snapped(p(40.7, 15.4), 10.0, false);
    assert!(start(&e).distance(p(40.7, 15.4)) < 1e-6, "{:?}", e.entities[1]);
    assert!(e.drag_end().is_some());
}

#[test]
fn a_part_from_scratch_adds_an_extrude_of_the_sketch() {
    let mut d = doc();
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.set_tool(Tool::Polygon);
    e.click(p(0.0, 0.0), 10.0);
    e.click(p(10.0, 0.0), 10.0);
    assert_eq!(e.regions().len(), 1);
    e.write(&mut d).unwrap();
    let id = add_extrude(&mut d, "sketch1", 10.0, &[]).unwrap();
    let f = feature(&d, &id).unwrap();
    assert_eq!((f["sketch"].as_str(), f["name"].as_str()), (Some("sketch1"), Some("Extrude 1")));
    assert_eq!(feature(&d, "sketch1").unwrap()["entities"][0]["sides"], 6);
}

#[test]
fn a_dimension_edited_in_the_document_solves_the_sketch_again() {
    let mut d = doc();
    let f = feature_mut(&mut d, "sketch1").unwrap();
    f.insert("entities".into(), json!([{"type": "line", "id": "l1", "x1": 0, "y1": 0, "x2": 10, "y2": 0}]));
    f.insert(
        "constraints".into(),
        json!([{"type": "horizontal", "line": "l1"}, {"type": "distance", "id": "d1", "line": "l1", "value": 25}]),
    );
    solve::resolve_feature(&mut d, "sketch1", Some("constraints.d1.value"));
    let l = &feature(&d, "sketch1").unwrap()["entities"][0];
    assert!((l["x2"].as_f64().unwrap() - l["x1"].as_f64().unwrap() - 25.0).abs() < 1e-6, "{l}");
}

#[test]
fn a_circle_inside_a_rectangle_is_left_out_of_the_extrude() {
    let rect = vec![p(0.0, 0.0), p(40.0, 0.0), p(40.0, 20.0), p(0.0, 20.0)];
    let circle: Vec<DVec2> =
        (0..32).map(|k| p(20.0, 10.0) + DVec2::from_angle(k as f64 / 32.0 * std::f64::consts::TAU) * 5.0).collect();
    let pts = regions::fill_points(&[rect.clone(), circle.clone()]);
    assert_eq!(pts.len(), 1, "only the rectangle's area, the circle is its hole");
    assert!(regions::contains(&rect, pts[0]) && !regions::contains(&circle, pts[0]));
    let island: Vec<DVec2> = circle.iter().map(|q| p(20.0, 10.0) + (*q - p(20.0, 10.0)) * 0.4).collect();
    assert_eq!(regions::fill_points(&[rect, circle, island]).len(), 2, "an island in the hole fills again");
}

#[test]
fn a_face_sketch_keeps_its_face_reference_beside_the_plane() {
    let mut d = Map::new();
    let face = json!({"kind": "face", "by": "nearest", "point": [0, 0, 5], "body": "b1"});
    let mut spec = Plane::on_face(Vec3::new(0.0, 0.0, 5.0), Vec3::Z).spec();
    spec["face"] = face.clone();
    spec["at"] = json!([1, 2, 5]);
    let id = add_sketch(&mut d, spec).unwrap();
    let f = feature(&d, &id).unwrap();
    assert_eq!((&f["face"], &f["at"]), (&face, &json!([1, 2, 5])));
    assert!(f["plane"].get("face").is_none() && f["plane"].get("at").is_none());
    assert!(Plane::from_spec(&f["plane"]).is_some());
}

#[test]
fn a_circle_shows_and_takes_its_diameter_as_fc1_did() {
    let mut d = doc();
    let f = feature_mut(&mut d, "sketch1").unwrap();
    f.insert("entities".into(), json!([{"type": "circle", "id": "c1", "x": 0, "y": 0, "radius": 5}]));
    let dim = dims::feature_dims(feature(&d, "sketch1").unwrap(), &Default::default()).remove(0);
    assert_eq!(
        (dim.key.as_str(), dim.label.as_str(), dim.value),
        ("entities.c1.diameter", "Diameter of Circle 1", 10.0)
    );
    assert_eq!(dims::virtual_field(feature(&d, "sketch1").unwrap(), &dim.key), Some((&json!(5), 2.0)));
    feature_mut(&mut d, "sketch1").unwrap()["entities"][0]["diameter"] = json!(16);
    solve::resolve_feature(&mut d, "sketch1", Some(&dim.key));
    let c = &feature(&d, "sketch1").unwrap()["entities"][0];
    assert_eq!((c["radius"].as_f64(), c.get("diameter")), (Some(8.0), None));
    let mut e = Editor::open(&d, "sketch1").unwrap();
    e.set_dim("entities.c1.diameter", 30.0).unwrap();
    assert_eq!(e.entities[0]["radius"].as_f64(), Some(15.0));
}

#[test]
fn a_dimension_held_by_a_parameter_keeps_its_name() {
    let mut d = doc();
    feature_mut(&mut d, "sketch1").unwrap().insert(
        "entities".into(),
        json!([{"type": "circle", "id": "c1", "x": 0, "y": 0, "radius": "w"},
               {"type": "rectangle", "id": "r1", "x": 0, "y": 0, "width": "w", "height": 8}]),
    );
    let mut e = Editor::open(&d, "sketch1").unwrap();
    let dia = e.dims(0.0).into_iter().find(|d| d.key == "entities.c1.diameter").unwrap();
    assert_eq!(dia.expr.as_deref(), Some("w"));
    assert!(e.set_dim("entities.c1.diameter", 30.0).is_err());
    assert!(e.set_dim("entities.r1.width", 30.0).is_err());
    assert_eq!((&e.entities[0]["radius"], &e.entities[1]["width"]), (&json!("w"), &json!("w")));
}

#[test]
fn degenerate_shapes_make_no_region_and_no_arc() {
    let mut e = editor();
    e.entities = vec![json!({"type": "line", "id": "l1", "x1": 3, "y1": 3, "x2": 3, "y2": 3})];
    e.resolve(false);
    assert!(e.regions().is_empty());
    e.set_tool(Tool::Arc);
    e.click(p(0.0, 0.0), 10.0);
    e.click(p(20.0, 0.0), 10.0);
    assert_eq!(e.click(p(10.0, 0.0), 10.0), None, "three points in a row make no arc");
}

#[test]
fn a_revolve_keeps_its_areas_as_fc1_wrote_them() {
    let mut d = doc();
    let id =
        add_revolve(&mut d, "sketch1", json!({"origin": [0, 0, 0], "dir": [0, 1, 0]}), &[[5.0, 1.0, 0.0]]).unwrap();
    assert_eq!(feature(&d, &id).unwrap()["regions"], json!([[5.0, 1.0, 0.0]]));
}

#[test]
fn typing_a_line_length_moves_its_far_end_along_it() {
    let mut e = editor();
    e.entities = vec![json!({"type": "line", "id": "l1", "x1": 1, "y1": 1, "x2": 4, "y2": 5})];
    e.resolve(false);
    e.set_dim("entities.l1.length", 10.0).unwrap();
    let (a, b) = e.solved.entities[0].as_line_seg().unwrap();
    assert!((a.x - 1.0).abs() < 1e-6 && (b.x - 7.0).abs() < 1e-6 && (b.y - 9.0).abs() < 1e-6, "{a:?} {b:?}");
}

#[test]
fn a_line_held_to_another_length_refuses_a_typed_one_rather_than_keeping_its_old_one() {
    let mut e = editor();
    e.entities = vec![
        json!({"type": "line", "id": "l1", "x1": 0, "y1": 0, "x2": 3, "y2": 4}),
        json!({"type": "line", "id": "l2", "x1": 0, "y1": 10, "x2": 5, "y2": 10}),
    ];
    e.constraints =
        vec![json!({"type": "fix", "id": "f", "e": "l2"}), json!({"type": "equal", "id": "q", "l1": "l1", "l2": "l2"})];
    e.resolve(false);
    assert!(e.set_dim("entities.l1.length", 10.0).is_err());
    assert_eq!(e.entities[0]["x2"].as_f64(), Some(3.0));
}

#[test]
fn a_zero_length_line_takes_a_typed_length_along_x() {
    let mut e = editor();
    e.entities = vec![json!({"type": "line", "id": "l1", "x1": 2, "y1": 1, "x2": 2, "y2": 1})];
    e.resolve(false);
    e.set_dim("entities.l1.length", 5.0).unwrap();
    let (a, b) = e.solved.entities[0].as_line_seg().unwrap();
    assert!(((b.x - a.x).hypot(b.y - a.y) - 5.0).abs() < 1e-6, "{a:?} {b:?}");
}

#[test]
fn a_line_with_a_parameter_end_refuses_a_typed_length() {
    let mut e = editor();
    e.params.insert("w".into(), 4.0);
    e.entities = vec![json!({"type": "line", "id": "l1", "x1": 0, "y1": 0, "x2": "w", "y2": 0})];
    e.resolve(false);
    let err = e.set_dim("entities.l1.length", 10.0).unwrap_err();
    assert!(err.contains('w'), "{err}");
    assert_eq!(e.entities[0]["x2"], json!("w"));
}

#[test]
fn a_slots_length_and_width_and_a_polygons_radius_take_a_typed_number() {
    let mut e = editor();
    e.entities = vec![
        json!({"type": "slot", "id": "q", "x1": 0, "y1": 0, "x2": 30, "y2": 0, "width": 8}),
        json!({"type": "polygon", "id": "p", "x": 50, "y": 0, "radius": 10, "sides": 6, "angle": 0}),
    ];
    e.resolve(false);
    e.set_dim("entities.q.length", 40.0).unwrap();
    e.set_dim("entities.q.width", 6.0).unwrap();
    e.set_dim("entities.p.radius", 12.0).unwrap();
    assert_eq!((e.entities[0]["x2"].as_f64(), e.entities[0]["width"].as_f64()), (Some(40.0), Some(6.0)));
    assert_eq!(e.entities[1]["radius"].as_f64(), Some(12.0));
}

fn fixture(name: &str) -> Map<String, Value> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures").join(name);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn an_fc1_bspline_file_solves_and_writes_back_unchanged_and_leaks_nothing_into_the_next_document() {
    let file = fixture("fc1_bspline.funda");
    let sketch = &file["features"][0];
    let mut e = Editor::open(&file, "sk1").unwrap();
    e.resolve(true);
    assert!(e.solved.ok && e.solved.conflicts.is_empty());
    let degrees: Vec<_> = e
        .solved
        .entities
        .iter()
        .filter_map(|x| match x {
            Entity::Bspline { degree, knots, closed, .. } => Some((*degree, knots.clone(), *closed)),
            _ => None,
        })
        .collect();
    assert_eq!(
        degrees,
        [
            (Some(2.0), Some(vec![0.0, 0.5, 1.75, 2.0, 3.5]), false),
            (Some(3.0), Some(vec![0.0, 1.0, 1.4, 2.0, 3.0, 4.0, 5.0, 5.5, 6.0]), true)
        ]
    );
    let mut out = file.clone();
    e.write(&mut out).unwrap();
    assert_eq!(out["features"][0]["entities"], sketch["entities"]);
    assert_eq!(out["features"][0]["constraints"], sketch["constraints"]);
    assert_eq!(out, file);

    let mut plain = json!({"features": [{"type": "sketch", "id": "sk1", "plane": "XY", "entities": [
        {"type": "line", "id": "l1", "x1": 3.5, "y1": -2, "x2": 17, "y2": 9.25}
    ]}]})
    .as_object()
    .cloned()
    .unwrap();
    assert!(e.reload(&plain));
    let line = Entity::Line { id: "l1".into(), x1: 3.5, y1: -2.0, x2: 17.0, y2: 9.25 };
    assert_eq!(e.solved.entities, [line.clone()]);
    assert!(e.constraints.is_empty());
    let fresh = Editor::open(&plain, "sk1").unwrap();
    assert_eq!(fresh.solved.entities, [line]);
    let before = plain.clone();
    e.write(&mut plain).unwrap();
    assert_eq!(plain, before);
}

#[test]
fn a_face_plane_takes_the_engines_origin_wherever_the_face_was_clicked() {
    let face = Plane::on_face(Vec3::new(30.0, -20.0, 5.0), Vec3::Z);
    assert_eq!(face.origin, DVec3::new(0.0, 0.0, 5.0));
    let stored = Plane { origin: DVec3::new(30.0, -20.0, 5.0), ..face };
    assert_eq!(stored.following_face(), face);
}

fn drawing(tool: Tool, at: &[(f64, f64)]) -> Editor {
    let mut e = editor();
    e.snap_grid = false;
    e.set_tool(tool);
    for &(x, y) in at {
        e.click(p(x, y), 10.0);
    }
    e
}

#[test]
fn a_line_chain_runs_through_other_shapes_and_ends_on_its_own_start() {
    let mut e = drawing(Tool::Rectangle, &[(10.0, 5.0), (50.0, 35.0)]);
    e.set_tool(Tool::Line);
    // A free start, then the rectangle's edge, its corner and a midpoint.
    for to in [(-7.0, -11.0), (10.0, 17.0), (50.0, 35.0), (30.0, 5.0), (63.0, -40.0)] {
        e.click(p(to.0, to.1), 10.0);
        assert_eq!(e.clicks.len(), 1, "{to:?}");
    }
    e.click(p(-7.0, -11.0), 10.0);
    assert!(e.clicks.is_empty());
    assert_eq!(e.entities.len(), 6);
}

#[test]
fn a_shape_with_no_size_is_refused_aloud_and_keeps_its_clicks() {
    let a = (-13.0, 8.0);
    let tools = [
        (Tool::Line, 1),
        (Tool::Rectangle, 1),
        (Tool::Circle, 1),
        (Tool::Polygon, 1),
        (Tool::CenterRectangle, 1),
        (Tool::Circle2, 1),
        (Tool::Circle3, 1),
        (Tool::Rectangle3, 1),
        (Tool::Slot, 1),
        (Tool::Arc, 1),
    ];
    for (tool, kept) in tools {
        let e = drawing(tool, &[a, a]);
        assert_eq!(e.notice, Some(t("sketch.keys.tooSmall")), "{tool:?}");
        assert_eq!((e.clicks.len(), e.entities.len()), (kept, 0), "{tool:?}");
    }
}

#[test]
fn three_points_in_a_row_are_refused_aloud_and_the_third_can_move_off() {
    let line = [(23.0, 8.0), (37.0, 15.0), (51.0, 22.0)];
    for (tool, why) in [(Tool::Arc, "straight"), (Tool::Circle3, "straight"), (Tool::Rectangle3, "tooSmall")] {
        let mut e = drawing(tool, &line);
        assert_eq!(e.notice.take(), Some(t(&format!("sketch.keys.{why}"))), "{tool:?}");
        assert_eq!((e.clicks.len(), e.entities.len()), (2, 0), "{tool:?}");
        e.click(p(45.0, -24.0), 10.0);
        assert_eq!((e.clicks.len(), e.entities.len()), (0, 1), "{tool:?}");
    }
}

#[test]
fn points_nearly_in_a_row_are_refused_and_a_real_bend_is_kept() {
    let (a, b) = (p(-10.3, -4.1), p(5.9, 4.2));
    let (along, side) = ((b - a).normalize(), (b - a).normalize().perp());
    let third = |off: f64| a + along * 41.7 + side * off;
    for tool in [Tool::Arc, Tool::Circle3, Tool::Rectangle3] {
        let noise = if tool == Tool::Rectangle3 { 9e-4 } else { 1.9e-3 };
        for off in [1e-6, -1e-6, noise, -noise] {
            let e = drawing(tool, &[(a.x, a.y), (b.x, b.y), third(off).into()]);
            assert_eq!((e.notice.is_some(), e.clicks.len(), e.entities.len()), (true, 2, 0), "{tool:?} {off}");
        }
        let e = drawing(tool, &[(a.x, a.y), (b.x, b.y), third(-0.01).into()]);
        assert_eq!((e.notice, e.entities.len()), (None, 1), "{tool:?}");
    }
}

#[test]
fn a_shape_that_would_be_stored_with_no_size_is_refused() {
    let a = (-13.2, 8.4);
    let tools = [
        Tool::Line,
        Tool::Rectangle,
        Tool::Circle,
        Tool::Polygon,
        Tool::CenterRectangle,
        Tool::Circle2,
        Tool::Circle3,
        Tool::Rectangle3,
        Tool::Slot,
        Tool::Arc,
    ];
    for tool in tools {
        let e = drawing(tool, &[a, (a.0 + 3e-4, a.1 - 2e-4)]);
        assert_eq!(e.notice, Some(t("sketch.keys.tooSmall")), "{tool:?}");
        assert_eq!((e.clicks.len(), e.entities.len()), (1, 0), "{tool:?}");
    }
}

#[test]
fn lines_without_a_corner_say_so_and_let_go() {
    let mut e = drawing(Tool::Line, &[(2.0, 3.0), (22.0, 9.0)]);
    e.escape();
    e.click(p(2.0, 23.0), 10.0);
    e.click(p(22.0, 29.0), 10.0);
    e.set_tool(Tool::Fillet);
    e.click(p(12.0, 6.0), 10.0);
    e.click(p(12.0, 26.0), 10.0);
    assert!(e.entry.is_some());
    assert_eq!(e.entry_key("enter", None), None);
    assert_eq!((e.notice.clone(), e.entry.is_some()), (Some(t("sketch.keys.noCorner")), false));
}

#[test]
fn a_dragged_fixed_point_says_so_once_per_drag() {
    let mut e = editor();
    (e.entities, e.constraints) = match (
        json!([
            {"id": "l1", "type": "line", "x1": 4, "y1": -3, "x2": 25, "y2": 8},
            {"id": "pr", "type": "projected", "source": {"kind": "edge", "body": "b1", "sel": {"kind": "edge", "by": "nearest", "point": [0, 0, 0]}},
             "curve": {"kind": "line", "x1": -40, "y1": 11, "x2": -22, "y2": 30}}
        ]),
        json!([{"type": "fix", "e": "l1", "p": 0}]),
    ) {
        (Value::Array(es), Value::Array(cs)) => (es, cs),
        _ => unreachable!(),
    };
    e.resolve(false);
    let before = e.entities.clone();
    for (at, why) in [(p(4.0, -3.0), "sketch.mode.pointFixed"), (p(-22.0, 30.0), "sketch.projectedFixed")] {
        for _ in 0..2 {
            assert!(e.drag_start(at, 1.0), "{why}");
            e.drag_to(at + p(3.0, 2.0));
            assert_eq!(e.notice.take(), Some(crate::i18n::t(why)));
            e.drag_to(at + p(6.0, 4.0));
            assert_eq!((e.notice.take(), e.drag_end()), (None, None), "{why}");
        }
    }
    assert_eq!(e.entities, before);
    assert!(e.drag_start(p(25.0, 8.0), 1.0));
    e.drag_to(p(29.0, 13.0));
    assert_eq!((e.notice.take(), e.drag_end().is_some()), (None, true));
}
