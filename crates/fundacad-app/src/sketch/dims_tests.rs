use glam::DVec2;
use serde_json::{json, Map, Value};

use super::dims::{dims, feature_dims, Dim, Look};
use super::solve::resolve;

fn all(entities: Value, constraints: Value) -> Vec<Dim> {
    let (es, cs) = (entities.as_array().unwrap().clone(), constraints.as_array().unwrap().clone());
    dims(&es, &cs, &resolve(&es, &Default::default()), &Default::default(), 0.)
}

fn keys(ds: &[Dim]) -> Vec<&str> {
    ds.iter().map(|d| d.key.as_str()).collect()
}

#[test]
fn a_free_line_shows_its_length_beside_it() {
    let ds = all(json!([{"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 30, "y2": 40}]), json!([]));
    assert_eq!(keys(&ds), ["entities.l.length"]);
    assert!((ds[0].value - 50.).abs() < 1e-9);
    let Look::Linear { normal } = ds[0].look else { panic!("{:?}", ds[0].look) };
    assert!(normal.distance(DVec2::new(-0.8, 0.6)) < 1e-12);
}

#[test]
fn a_construction_line_shows_no_length() {
    let ds =
        all(json!([{"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 5, "y2": 0, "construction": true}]), json!([]));
    assert!(ds.is_empty());
}

#[test]
fn a_distance_on_a_line_stands_in_for_its_length() {
    let ds = all(
        json!([{"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 40, "y2": 0}]),
        json!([{"type": "distance", "id": "d1", "line": "l", "value": 40}]),
    );
    assert_eq!(keys(&ds), ["constraints.d1.value"]);
}

#[test]
fn a_circle_with_a_radius_shows_both_its_diameter_and_the_radius() {
    let ds = all(
        json!([{"type": "circle", "id": "k", "x": 20, "y": 12, "radius": 6}]),
        json!([{"type": "radius", "id": "d3", "e": "k", "value": 6}]),
    );
    assert_eq!(keys(&ds), ["constraints.d3.value", "entities.k.diameter"]);
    assert_eq!((ds[0].look, ds[1].look), (Look::Radius, Look::Diameter));
    assert!((ds[0].from.distance(ds[0].to) - 6.).abs() < 1e-9);
    assert!((ds[1].value - 12.).abs() < 1e-9);
    assert!(!ds[0].driven && ds[1].driven, "the radius drives, the diameter beside it is measured");
}

#[test]
fn a_driven_radius_leaves_the_diameter_editable() {
    let ds = all(
        json!([{"type": "circle", "id": "k", "x": 0, "y": 0, "radius": 6}]),
        json!([{"type": "radius", "id": "d3", "e": "k", "value": 6, "driven": true}]),
    );
    assert!(ds[0].driven && !ds[1].driven);
}

#[test]
fn a_diameter_constraint_stands_in_for_the_circle_diameter() {
    let ds = all(
        json!([{"type": "circle", "id": "k", "x": 0, "y": 0, "radius": 6}]),
        json!([{"type": "diameter", "id": "d", "circle": "k", "value": 12}]),
    );
    assert_eq!(keys(&ds), ["constraints.d.value"]);
}

#[test]
fn a_rectangle_dimensions_its_bottom_and_left_sides_outward() {
    let ds = all(json!([{"type": "rectangle", "id": "r", "x": 0, "y": 0, "width": 40, "height": 20}]), json!([]));
    assert_eq!(keys(&ds), ["entities.r.width", "entities.r.height"]);
    assert_eq!(ds[0].look, Look::Linear { normal: DVec2::new(0., -1.) });
    assert_eq!(ds[1].look, Look::Linear { normal: DVec2::new(-1., 0.) });
}

#[test]
fn the_inspector_lists_no_line_lengths() {
    let mut f = Map::new();
    f.insert(
        "entities".into(),
        json!([{"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 5, "y2": 0},
               {"type": "circle", "id": "k", "x": 0, "y": 0, "radius": 2}]),
    );
    assert_eq!(keys(&feature_dims(&f, &Default::default())), ["entities.k.diameter"]);
}

#[test]
fn the_inspector_lists_a_radius_held_circle_by_its_radius_alone() {
    let mut f = Map::new();
    f.insert("entities".into(), json!([{"type": "circle", "id": "k", "x": 0, "y": 0, "radius": 2}]));
    f.insert("constraints".into(), json!([{"type": "radius", "id": "d3", "e": "k", "value": 2}]));
    assert_eq!(keys(&feature_dims(&f, &Default::default())), ["constraints.d3.value"]);
}

#[test]
fn a_label_reads_its_placement_where_fc1_keeps_it() {
    use super::place::PlaceAt;
    let ds = all(
        json!([
            {"type": "line", "id": "l", "x1": 0, "y1": 0, "x2": 10, "y2": 0, "dimPlace": {"length": {"ox": 0, "oy": -4}}},
            {"type": "line", "id": "m", "x1": 0, "y1": 0, "x2": 0, "y2": 10}
        ]),
        json!([
            {"type": "distance", "id": "d1", "line": "l", "value": 10},
            {"type": "angle", "id": "d2", "l1": "l", "l2": "m", "value": 90, "place": {"ox": 1, "oy": 2}}
        ]),
    );
    let d1 = ds.iter().find(|d| d.key == "constraints.d1.value").unwrap();
    assert_eq!(d1.place_at, Some(PlaceAt::Entity { id: "l".into(), field: "length" }));
    assert_eq!(d1.place, Some(DVec2::new(0., -4.)));
    let d2 = ds.iter().find(|d| d.key == "constraints.d2.value").unwrap();
    assert_eq!(d2.place_at, Some(PlaceAt::Constraint { id: "d2".into() }));
    assert_eq!(d2.place, Some(DVec2::new(1., 2.)));
}

#[test]
fn a_polygon_shows_its_radius_and_a_slot_its_length_and_width() {
    let ds = all(
        json!([
            {"type": "polygon", "id": "p", "x": 0, "y": 0, "radius": 10, "sides": 6, "angle": 90},
            {"type": "slot", "id": "q", "x1": 0, "y1": 0, "x2": 30, "y2": 0, "width": 8}
        ]),
        json!([]),
    );
    assert_eq!(keys(&ds), ["entities.p.radius", "entities.q.length", "entities.q.width"]);
    assert_eq!(ds[0].look, Look::Spoke);
    assert!(ds[0].to.distance(DVec2::new(0., 10.)) < 1e-9);
    assert_eq!((ds[1].value, ds[2].value), (30., 8.));
    assert_eq!(ds[1].look, Look::Linear { normal: DVec2::Y });
    assert_eq!((ds[2].from, ds[2].to), (DVec2::new(0., 4.), DVec2::new(0., -4.)));
    assert_eq!(ds[2].look, Look::Linear { normal: -DVec2::X });
}

#[test]
fn a_polygon_and_a_slot_on_parameters_show_their_resolved_dims() {
    let es = json!([
        {"type": "polygon", "id": "p", "x": 0, "y": 0, "radius": "r", "sides": 6, "angle": 0},
        {"type": "slot", "id": "q", "x1": 0, "y1": 0, "x2": "len", "y2": 0, "width": "w"}
    ]);
    let es = es.as_array().unwrap().clone();
    let params = [("r".to_string(), 12.), ("len".to_string(), 40.), ("w".to_string(), 6.)].into_iter().collect();
    let ds = dims(&es, &[], &resolve(&es, &params), &params, 0.);
    assert_eq!(keys(&ds), ["entities.p.radius", "entities.q.length", "entities.q.width"]);
    assert_eq!((ds[0].value, ds[1].value, ds[2].value), (12., 40., 6.));
    assert_eq!((ds[0].expr.as_deref(), ds[2].expr.as_deref()), (Some("r"), Some("w")));
    assert!(dims(&es, &[], &resolve(&es, &Default::default()), &Default::default(), 0.).is_empty());
}

fn stepped() -> [Value; 2] {
    [
        json!([
            {"type": "point", "id": "a", "x": 4, "y": 30},
            {"type": "point", "id": "b", "x": -8, "y": 13}
        ]),
        json!([
            {"type": "hDistance", "id": "h", "e1": "a", "p1": 0, "e2": "b", "p2": 0, "value": -12},
            {"type": "vDistance", "id": "v", "e1": "a", "p1": 0, "e2": "b", "p2": 0, "value": 99, "driven": true}
        ]),
    ]
}

#[test]
fn horizontal_and_vertical_distances_are_dimensions_along_their_axis() {
    let [es, cs] = stepped();
    let ds = all(es, cs);
    assert_eq!(keys(&ds), ["constraints.h.value", "constraints.v.value"]);
    assert_eq!((ds[0].value, ds[1].value), (-12., -17.));
    assert!(ds[0].label.starts_with("Horizontal distance") && ds[1].label.starts_with("Vertical distance"));
    let drawn = super::annot::draw(&ds[0], 0.1, 0.);
    let (a, b) = drawn.lines[2];
    assert!((a.y - b.y).abs() < 1e-9 && a.y > 30., "level and clear of the upper point: {a} {b}");
    assert!((drawn.label.x + 2.).abs() < 1e-9);
}

#[test]
fn a_typed_horizontal_distance_can_run_either_way() {
    let [es, cs] = stepped();
    let mut doc = json!({"features": [
        {"type": "sketch", "id": "s", "plane": "XY", "entities": es, "constraints": [cs[0]]}
    ]});
    let mut e = super::Editor::open(doc.as_object_mut().unwrap(), "s").unwrap();
    let gap = |e: &super::Editor| {
        let at = |i: usize| e.solved.entities[i].ref_point(0).unwrap().x;
        at(1) - at(0)
    };
    for value in [-20., 7.] {
        e.set_dim("constraints.h.value", value).unwrap();
        assert!((gap(&e) - value).abs() < 1e-6);
    }
    assert!(e.set_dim("constraints.h.value", f64::NAN).is_err());
}
