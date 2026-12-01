use glam::{DVec3, Vec2};
use serde_json::{json, Map, Value};

use super::form::*;
use super::session::*;

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().unwrap()
}

fn three() -> Map<String, Value> {
    obj(json!({
        "type": "organic",
        "nodes": [
            {"id": "n1", "x": 0, "y": 0, "z": 0, "sx": 5, "sy": 5, "sz": 5},
            {"id": "n2", "x": 10, "y": 0, "z": 0, "sx": 3, "sy": 4, "sz": 5},
            {"id": "n3", "x": 20, "y": 0, "z": 0, "sx": 5, "sy": 5, "sz": 5},
        ],
        "chains": [["n1", "n2", "n3"]],
    }))
}

#[test]
fn a_fresh_id_skips_the_ones_taken() {
    let f = three();
    assert_eq!(fresh_node_id(nodes(&f)), "n4");
    let gap = obj(json!({"nodes": [{"id": "n2"}]}));
    assert_eq!(fresh_node_id(nodes(&gap)), "n3");
    assert_eq!(fresh_node_id(&[]), "n1");
}

#[test]
fn a_first_node_gets_a_round_size() {
    assert_eq!(round_size(3.7), 5.);
    assert_eq!(round_size(14.), 20.);
    assert_eq!(round_size(0.9), 1.);
    assert_eq!(round_size(0.), 5.);
    assert_eq!(round_size(f64::NAN), 5.);
}

#[test]
fn linking_extends_a_chain_at_its_ends_or_starts_a_new_one() {
    let c = vec![vec!["a".to_owned(), "b".to_owned()]];
    assert_eq!(link(&c, "b", "c"), [["a", "b", "c"]]);
    assert_eq!(link(&c, "a", "c"), [["c", "a", "b"]]);
    assert_eq!(link(&c, "a", "b"), c);
    assert_eq!(link(&c, "b", "a"), c);
    let fresh = link(&c, "x", "y");
    assert_eq!(fresh.len(), 2);
    assert_eq!(fresh[1], ["x", "y"]);
}

#[test]
fn removing_a_middle_node_splits_its_chain_and_drops_lone_ends() {
    let c: Vec<Vec<String>> = vec![["a", "b", "c", "d", "e"].map(String::from).to_vec()];
    assert_eq!(unlink_node(&c, "c"), [["a", "b"], ["d", "e"]]);
    assert_eq!(unlink_node(&c, "b"), [vec!["c", "d", "e"]]);
    let mut f = three();
    remove_node(&mut f, "n2");
    assert_eq!(nodes(&f).len(), 2);
    assert!(chains(&f).is_empty());
}

#[test]
fn a_placed_node_takes_the_picked_ones_size_and_links_from_it() {
    let mut f = three();
    let id = add_node(&mut f, DVec3::new(1.234_567_89, 2., 3.), Some("n2"), 9., Some("n3"));
    assert_eq!(id, "n4");
    let n = node(&f, "n4").unwrap();
    assert_eq!(radii(n), [3., 4., 5.]);
    assert_eq!(n["x"], json!(1.234568));
    assert_eq!(chains(&f), [["n1", "n2", "n3", "n4"]]);
    let mut empty = Map::new();
    assert_eq!(add_node(&mut empty, DVec3::ZERO, None, 5., None), "n1");
    assert_eq!(radii(node(&empty, "n1").unwrap()), [5.; 3]);
    assert!(chains(&empty).is_empty());
}

#[test]
fn a_move_leaves_a_bound_coordinate_alone() {
    let mut f = three();
    move_node(&mut f, "n1", DVec3::new(1., 2., 3.), &|k| k == "y");
    let n = node(&f, "n1").unwrap();
    assert_eq!(centre(n), DVec3::new(1., 0., 3.));
}

#[test]
fn a_turned_node_reaches_further_along_the_axis_it_turned_into() {
    let n = json!({"sx": 10, "sy": 2, "sz": 2, "rz": 90});
    let h = half_extent(&n);
    assert!((h.x - 2.).abs() < 1e-9 && (h.y - 10.).abs() < 1e-9, "{h}");
    let a = axes(&n);
    assert!((a[0] - DVec3::Y).length() < 1e-9);
    let (lo, hi) = nodes_box(nodes(&three())).unwrap();
    assert_eq!((lo, hi), (DVec3::new(-5., -5., -5.), DVec3::new(25., 5., 5.)));
}

#[test]
fn the_size_reads_in_millimetres_or_round_centimetres() {
    assert_eq!(size_label(4.), "4 mm");
    assert_eq!(size_label(20.), "2 cm");
    assert_eq!(size_label(12.5), "12.5 mm");
    assert_eq!(size_text(&json!({"sx": 5, "sy": 5, "sz": 5})), "\u{2300} 1 cm");
    assert_eq!(size_text(&json!({"sx": 1, "sy": 2, "sz": 5})), "2 mm \u{d7} 4 mm \u{d7} 1 cm");
}

#[test]
fn rows_address_nodes_by_id() {
    let rows = node_rows(&three());
    assert_eq!(rows.len(), 27);
    assert_eq!(rows[3].0, "nodes.n1.sx");
    assert_eq!(rows[3].3, Group::Radius);
    assert_eq!(rows[9].0, "nodes.n2.x");
}

#[test]
fn a_click_on_empty_space_places_a_node_linked_from_the_picked_one() {
    let mut s = Session::new();
    s.press(Vec2::ZERO, None, None, false, false);
    assert_eq!(s.release(), Some(Click::Place { like: None, from: None }));
    s.selected = Some("n1".into());
    s.press(Vec2::ZERO, None, None, false, false);
    assert_eq!(s.release(), Some(Click::Place { like: Some("n1".into()), from: Some("n1".into()) }));
    s.link_new = false;
    s.press(Vec2::ZERO, None, None, false, false);
    assert_eq!(s.release(), Some(Click::Place { like: Some("n1".into()), from: None }));
}

#[test]
fn shift_clicking_another_node_links_it() {
    let mut s = Session::new();
    s.selected = Some("n1".into());
    s.press(Vec2::ZERO, Some("n2".into()), None, true, false);
    assert_eq!(s.release(), Some(Click::Link("n1".into(), "n2".into())));
    s.press(Vec2::ZERO, Some("n1".into()), None, true, false);
    assert_eq!(s.release(), Some(Click::Select("n1".into())));
    s.press(Vec2::ZERO, Some("n2".into()), None, false, false);
    assert_eq!(s.release(), Some(Click::Select("n2".into())));
}

#[test]
fn a_press_that_travels_becomes_a_drag_and_no_click() {
    let mut s = Session::new();
    s.press(Vec2::ZERO, Some("n1".into()), None, false, false);
    assert_eq!(s.moved(Vec2::new(2., 0.)), None);
    assert!(!s.dragging());
    assert_eq!(s.moved(Vec2::new(10., 0.)), Some(Drag::Begin(Grab::Node("n1".into()))));
    assert!(s.dragging());
    assert_eq!(s.moved(Vec2::new(20., 0.)), Some(Drag::To(Vec2::new(20., 0.))));
    assert_eq!(s.release(), None);
    assert!(!s.dragging());
    assert_eq!(s.moved(Vec2::new(30., 0.)), None);
}

#[test]
fn alt_pulls_a_copy_an_arrow_slides_and_empty_space_never_drags() {
    let mut s = Session::new();
    s.press(Vec2::ZERO, Some("n1".into()), Some(Handle::Arrow(0)), false, true);
    assert_eq!(s.moved(Vec2::new(9., 0.)), Some(Drag::Begin(Grab::Pull("n1".into()))));
    s.cancel_press();
    s.press(Vec2::ZERO, None, Some(Handle::Arrow(2)), false, false);
    assert_eq!(s.moved(Vec2::new(9., 0.)), Some(Drag::Begin(Grab::Axis(2))));
    s.cancel_press();
    s.press(Vec2::ZERO, None, Some(Handle::Arrow(1)), false, false);
    assert_eq!(s.release(), None);
    s.press(Vec2::ZERO, None, None, false, false);
    assert_eq!(s.moved(Vec2::new(50., 0.)), None);
}

#[test]
fn the_nearest_dot_in_reach_is_hit() {
    let dots = vec![("a".to_owned(), Vec2::new(0., 0.)), ("b".to_owned(), Vec2::new(8., 0.))];
    assert_eq!(node_at(&dots, Vec2::new(5., 0.)).as_deref(), Some("b"));
    assert_eq!(node_at(&dots, Vec2::new(-3., 0.)).as_deref(), Some("a"));
    assert_eq!(node_at(&dots, Vec2::new(40., 0.)), None);
}

#[test]
fn rays_meet_planes_and_axes() {
    let hit = plane_hit(DVec3::new(0., 0., 10.), DVec3::NEG_Z, DVec3::Z, DVec3::ZERO).unwrap();
    assert_eq!(hit, DVec3::ZERO);
    assert_eq!(plane_hit(DVec3::new(0., 0., 10.), DVec3::Z, DVec3::Z, DVec3::ZERO), None);
    assert_eq!(plane_hit(DVec3::ZERO, DVec3::X, DVec3::Z, DVec3::ZERO), None);
    let t = axis_param(DVec3::new(3., -10., 0.), DVec3::Y, DVec3::ZERO, DVec3::X).unwrap();
    assert!((t - 3.).abs() < 1e-9);
    assert_eq!(axis_param(DVec3::ZERO, DVec3::X, DVec3::ZERO, DVec3::X), None);
}

#[test]
fn a_node_lands_on_the_picked_level_or_the_ground() {
    let down = DVec3::new(0., 0.5, -0.8).normalize();
    let c = DVec3::new(1., 2., 3.);
    assert_eq!(place_plane(down, Some(c), DVec3::ZERO), (DVec3::Z, c));
    assert_eq!(place_plane(DVec3::X, Some(c), DVec3::ZERO), (DVec3::X, c));
    assert_eq!(place_plane(DVec3::Y, Some(c), DVec3::ZERO), (DVec3::Y, c));
    assert_eq!(place_plane(down, None, c), (DVec3::Z, DVec3::ZERO));
    assert_eq!(place_plane(DVec3::X, None, c), (DVec3::X, c));
}

#[test]
fn the_tool_starts_an_empty_body_and_waits_for_its_first_node() {
    use crate::plugins::features::kind;
    let s = (super::TOOL.start)(&Default::default(), &Default::default()).unwrap();
    assert!(s.need.is_empty());
    assert_eq!(s.feature["operation"], json!("new"));
    let k = kind("organic").unwrap();
    let f = s.feature.as_object().unwrap();
    assert_eq!((k.short)(f), Some("organic.error.noNodes"));
    assert_eq!((k.short)(&three()), None);
    let item = crate::shell::rail::model::ribbon_tool("node-body").unwrap();
    assert_eq!(item.glyph, k.glyph);
    assert_ne!(crate::i18n::english(super::TOOL.label, &[]), super::TOOL.label);
}

#[test]
fn every_node_gets_nine_rows_with_the_geometrys_rules() {
    use crate::inspector::{value_problem, Kind};
    let k = crate::plugins::features::kind("organic").unwrap();
    let rows = (k.more)(&three());
    assert_eq!(rows.len(), 27);
    assert_eq!(rows[0].0, "nodes.n1.x");
    assert!(matches!(rows[6].2, Kind::Angle));
    assert!(value_problem("R", (k.rule)("nodes.n2.sy"), 0.).is_some());
    assert!(value_problem("X", (k.rule)("nodes.n2.y"), -3.).is_none());
    assert!(value_problem("B", (k.rule)("blend"), -1.).is_some());
    assert_eq!((k.absent)("nodes.n9.sz"), None);
    assert_eq!((k.absent)("blend"), Some(0.));
    assert_eq!(radii(&json!({"sx": 8})), [8.; 3]);
    assert_eq!(radii(&json!({})), [5.; 3]);
}

#[test]
fn an_arrow_is_hit_along_its_shaft_but_not_at_the_dot() {
    use super::view::arrow_at;
    let arrows = [Some((Vec2::ZERO, Vec2::new(50., 0.))), Some((Vec2::ZERO, Vec2::new(0., -50.))), None];
    assert_eq!(arrow_at(&arrows, Vec2::new(30., 3.)), Some(0));
    assert_eq!(arrow_at(&arrows, Vec2::new(2., -40.)), Some(1));
    assert_eq!(arrow_at(&arrows, Vec2::new(2., 1.)), None);
    assert_eq!(arrow_at(&arrows, Vec2::new(30., 20.)), None);
}

#[test]
fn new_nodes_link_on_by_default() {
    assert!(Session::default().link_new);
}

#[test]
fn a_long_press_on_empty_space_places_nothing() {
    let mut s = Session::new();
    s.press(Vec2::ZERO, None, None, false, false);
    assert_eq!(s.moved(Vec2::new(50., 0.)), None);
    assert_eq!(s.moved(Vec2::ZERO), None);
    assert_eq!(s.release(), None);
}

#[test]
fn a_ring_or_cube_is_hit_near_its_line_or_square() {
    use super::view::{cube_at, ring_at};
    let ring: Vec<Vec2> = (0..=16)
        .map(|i| {
            let t = i as f32 / 16. * std::f32::consts::TAU;
            Vec2::new(40. * t.cos(), 40. * t.sin())
        })
        .collect();
    let rings = vec![ring.clone(), ring.iter().map(|p| *p * 2.).collect()];
    assert_eq!(ring_at(&rings, Vec2::new(41., 0.)), Some(0));
    assert_eq!(ring_at(&rings, Vec2::new(0., -79.)), Some(1));
    assert_eq!(ring_at(&rings, Vec2::new(60., 0.)), None);
    let cubes = [Some(Vec2::new(70., 0.)), Some(Vec2::new(0., -70.)), None];
    assert_eq!(cube_at(&cubes, Vec2::new(73., 2.)), Some(0));
    assert_eq!(cube_at(&cubes, Vec2::new(40., 40.)), None);
}

#[test]
fn a_reopened_body_writes_back_to_the_same_step_once() {
    use crate::tools;
    let doc = obj(json!({"features": [
        {"id": "f1", "type": "box"},
        {"id": "f2", "type": "organic", "nodes": three()["nodes"], "chains": three()["chains"], "blend": 1,
         "operation": "join"},
        {"id": "f3", "type": "fillet"},
    ]}));
    assert!(super::edit_run(&doc, "f1").is_none());
    assert!(super::edit_run(&doc, "f9").is_none());

    let mut run = super::edit_run(&doc, "f2").unwrap();
    assert_eq!(run.feature, "f2");
    assert!(run.need.is_empty());
    let mut now = doc.clone();
    let mut f = tools::feature(&now, "f2").unwrap().as_object().cloned().unwrap();
    let start = node(&f, "n2").cloned().unwrap();
    scale_node(&mut f, "n2", &start, 0, 2.);
    assert!(turn_node(&mut f, "n2", &start, 2, std::f64::consts::FRAC_PI_2, &Default::default()));
    tools::replace(&mut now, "f2", Value::Object(f)).unwrap();
    let (before, label) = run.finish(&mut now, true).unwrap().unwrap();
    assert_eq!(before, doc);
    assert!(label.contains(&crate::timeline::labels::name_of(&doc, "f2")));
    let ids: Vec<_> = crate::timeline::ids(&now);
    assert_eq!(ids, ["f1", "f2", "f3"]);
    let saved = now["features"][1].clone();
    assert_eq!(saved["operation"], json!("join"));
    assert_eq!(saved["nodes"][1]["sx"], json!(6.0));
    assert_eq!(saved["nodes"][1]["rz"], json!(90.0));

    let mut again = super::edit_run(&now, "f2").unwrap();
    let mut emptied = now.clone();
    let mut f = tools::feature(&emptied, "f2").unwrap().as_object().cloned().unwrap();
    for id in ["n1", "n2", "n3"] {
        remove_node(&mut f, id);
    }
    tools::replace(&mut emptied, "f2", Value::Object(f)).unwrap();
    assert_eq!(again.finish(&mut emptied, true), Err(crate::i18n::t("organic.error.noNodes")));
    assert_eq!(again.finish(&mut emptied, false), Ok(None));
    assert_eq!(emptied, now, "Cancel puts the saved body back as it was");
}

#[test]
fn only_a_node_body_with_no_node_waits_for_its_first_input() {
    assert!(super::waiting(&obj(json!({"type": super::TYPE, "nodes": []}))));
    assert!(!super::waiting(&three()));
    assert!(!super::waiting(&obj(json!({"type": "extrude"}))));
}

#[test]
fn a_cube_collapsed_on_the_centre_is_left_out_so_the_arrows_bases_take_the_press() {
    use super::view::handle_in;
    let arrows = [Some((Vec2::ZERO, Vec2::new(56., 0.))), Some((Vec2::ZERO, Vec2::new(0., -56.))), None];
    let cubes = [Some(Vec2::new(70., 0.)), Some(Vec2::new(0., -70.)), None];
    let base = Vec2::new(10., 1.);
    assert_eq!(handle_in(&cubes, &arrows, &[], base), Some(Handle::Arrow(0)));
    let collapsed = [cubes[0], cubes[1], Some(Vec2::new(4., 0.))];
    assert_eq!(handle_in(&collapsed, &arrows, &[], base), Some(Handle::Cube(2)), "what the left out one would steal");
    assert_eq!(handle_in(&cubes, &arrows, &[], Vec2::new(71., 0.)), Some(Handle::Cube(0)));
}
