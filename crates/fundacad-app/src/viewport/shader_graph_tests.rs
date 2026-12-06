use serde_json::json;

use super::layout::{self, Hit, Row};
use super::*;
use crate::viewport::material::{self, Doc, LIBRARY_KEY};

fn doc() -> Doc {
    let mut d = Doc::new();
    d.insert(LIBRARY_KEY.into(), json!([{"id": "m-a", "name": "A", "color": "#808080", "roughness": 0.3}]));
    d
}

fn ids(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_material_without_a_graph_shows_the_principled_bsdf_wired_to_the_output() {
    let g = Graph::of_material(&json!({"id": "m", "color": "#fff"}));
    assert_eq!(g, Graph::implicit());
    assert_eq!(g.links(), vec![("bsdf".into(), "out".into(), "surface".into())]);
    assert_eq!(g.stored(), None);
}

#[test]
fn the_principled_inputs_read_the_material_fields() {
    let m = json!({"id": "m", "color": "#fff", "roughness": 0.3, "metalness": 1});
    let f = material::finish_of(&m).unwrap();
    let g = Graph::of_material(&m);
    let p = g.principled().unwrap();
    assert_eq!((p.value("roughness", &f), p.value("metallic", &f)), (0.3, 1.0));
}

#[test]
fn add_link_and_round_trip_through_the_stored_json() {
    let mut g = Graph::implicit();
    let n = g.add("noise", (-250.0, 10.0)).unwrap();
    let r = g.add("colorramp", (-250.0, 120.0)).unwrap();
    assert_eq!((n.as_str(), r.as_str()), ("noise", "colorramp"));
    assert_eq!(g.add("noise", (0.0, 0.0)).unwrap(), "noise2");
    g.link(&n, "bsdf", "roughness").unwrap();
    g.link(&n, &r, "t").unwrap();
    g.link(&r, "bsdf", "baseColor").unwrap();
    g.set_param(&n, "scale", rounded(4.25));
    g.toggle_mute(&ids(&["noise2"]));
    let stored = g.stored().unwrap();
    assert_eq!(stored["output"], "out");
    let back = Graph::of_json(&stored).unwrap();
    assert_eq!(back, g);
    assert_eq!(back.source_of("roughness").unwrap().id, "noise");
    assert!(back.node("noise2").unwrap().muted);
}

#[test]
fn unknown_node_keys_survive_the_round_trip() {
    let raw = json!({"nodes": [{"id": "o", "type": "output", "x": 0, "y": 0, "note": "kept"}], "output": "o"});
    let g = Graph::of_json(&raw).unwrap();
    assert_eq!(g.to_json()["nodes"][0]["note"], "kept");
}

#[test]
fn links_check_socket_types_loops_and_replace_the_old_feed() {
    let mut g = Graph::implicit();
    let n = g.add("noise", (0.0, 0.0)).unwrap();
    let rgb = g.add("rgb", (0.0, 0.0)).unwrap();
    let m = g.add("math", (0.0, 0.0)).unwrap();
    assert_eq!(g.link(&rgb, "bsdf", "roughness"), Err(LinkError::Mismatch));
    assert_eq!(g.link(&n, "bsdf", "surface"), Err(LinkError::NoInput));
    assert_eq!(g.link(&m, &m, "a"), Err(LinkError::SameNode));
    assert_eq!(g.link("bsdf", "out", "surface"), Ok(()));
    let m2 = g.add("math", (0.0, 0.0)).unwrap();
    g.link(&m, &m2, "a").unwrap();
    assert_eq!(g.link(&m2, &m, "b"), Err(LinkError::Loop));
    g.link(&m, "bsdf", "roughness").unwrap();
    g.link(&n, "bsdf", "roughness").unwrap();
    assert_eq!(g.principled().unwrap().links["roughness"], n);
}

#[test]
fn unlink_and_delete_drop_the_links_but_keep_the_principled_and_output() {
    let mut g = Graph::implicit();
    let n = g.add("noise", (0.0, 0.0)).unwrap();
    let b = g.add("bump", (0.0, 0.0)).unwrap();
    g.link(&n, &b, "height").unwrap();
    g.link(&b, "bsdf", "normal").unwrap();
    assert!(g.unlink(&b, "height"));
    assert!(!g.unlink(&b, "height"));
    assert_eq!(g.delete(&ids(&["bsdf", "out", "bump"])), 1);
    assert!(g.node("bsdf").is_some() && g.node("out").is_some());
    assert!(!g.principled().unwrap().links.contains_key("normal"));
}

#[test]
fn mute_toggles_and_never_mutes_the_principled() {
    let mut g = Graph::implicit();
    let n = g.add("noise", (0.0, 0.0)).unwrap();
    g.toggle_mute(&ids(&[&n, "bsdf"]));
    assert!(g.node(&n).unwrap().muted);
    assert!(!g.principled().unwrap().muted);
    g.toggle_mute(&ids(&[&n]));
    assert!(!g.node(&n).unwrap().muted);
}

#[test]
fn a_cut_stroke_across_a_noodle_removes_that_link_only() {
    let mut g = Graph::implicit();
    let n = g.add("noise", (-300.0, 200.0)).unwrap();
    g.link(&n, "bsdf", "roughness").unwrap();
    let a = layout::output_socket(g.node(&n).unwrap()).unwrap();
    let b = layout::input_socket(g.principled().unwrap(), "roughness").unwrap();
    let mid = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    let stroke = [(mid.0 - 5.0, mid.1 - 60.0), (mid.0 + 5.0, mid.1 + 60.0)];
    let hit = layout::crossing(&g, &stroke);
    assert_eq!(hit, vec![("bsdf".to_string(), "roughness".to_string())]);
    assert_eq!(g.cut(&hit), 1);
    assert_eq!(g.links().len(), 1);
}

#[test]
fn hits_find_sockets_rows_and_headers() {
    let g = Graph::implicit();
    let p = g.principled().unwrap();
    let out = layout::output_socket(p).unwrap();
    assert_eq!(layout::hit(&g, out), Hit::Output("bsdf".into()));
    let s = layout::input_socket(p, "roughness").unwrap();
    assert_eq!(layout::hit(&g, s), Hit::Input("bsdf".into(), "roughness".into()));
    assert_eq!(layout::hit(&g, (s.0 + 30.0, s.1)), Hit::Row("bsdf".into(), Row::Input("roughness")));
    assert_eq!(layout::hit(&g, (p.pos.0 + 20.0, p.pos.1 + 5.0)), Hit::Header("bsdf".into()));
    assert_eq!(layout::hit(&g, (-900.0, -900.0)), Hit::None);
}

#[test]
fn an_older_graph_gains_the_principled_and_keeps_its_output_links() {
    let raw = json!({"nodes": [{"id": "n", "type": "noise", "params": {"scale": 2}},
        {"id": "o", "type": "output", "params": {"roughAmount": 0.5}, "in": {"roughness": "n"}}], "output": "o"});
    let g = Graph::of_json(&raw).unwrap();
    let out = g.node("o").unwrap();
    assert_eq!(out.links["roughness"], "n");
    assert_eq!(out.links["surface"], "bsdf");
    assert!(out.inputs().iter().any(|i| i.key == "roughness"));
    assert!(!out.inputs().iter().any(|i| i.key == "bump"));
    assert!(g.nodes.iter().all(|n| n.pos.0.is_finite() && n.pos.1.is_finite()));
    assert!(g.node("n").unwrap().pos.0 < out.pos.0);
}

#[test]
fn edits_on_the_document_store_the_graph_and_the_implicit_one_leaves() {
    let mut d = doc();
    apply(&mut d, "m-a", &Edit::Add { kind: "value".into(), pos: (-200.0, 0.0) }).unwrap();
    apply(&mut d, "m-a", &Edit::Link { from: "value".into(), to: "bsdf".into(), input: "roughness".into() }).unwrap();
    let stored = &d[LIBRARY_KEY][0][GRAPH_KEY];
    assert_eq!(stored["nodes"][1]["in"], json!({"surface": "bsdf"}));
    assert_eq!(of_doc(Some(&d), "m-a").unwrap().source_of("roughness").unwrap().kind, "value");
    assert!(apply(&mut d, "m-a", &Edit::Link { from: "value".into(), to: "bsdf".into(), input: "baseColor".into() })
        .is_err());
    apply(&mut d, "m-a", &Edit::Delete(ids(&["value"]))).unwrap();
    assert!(d[LIBRARY_KEY][0].get(GRAPH_KEY).is_none());
    assert_eq!(d[LIBRARY_KEY][0]["roughness"], json!(0.3));
}

#[test]
fn colour_ramp_stops_read_sorted_with_a_fallback() {
    assert_eq!(stops(Some("1:#ffffff;0:#ff0000")), vec![(0.0, 0xff0000), (1.0, 0xffffff)]);
    assert_eq!(stops(Some("junk")), vec![(0.0, 0), (1.0, 0xffffff)]);
}

#[test]
fn search_matches_the_name_or_the_kind() {
    let found = search("ramp", |k| k.to_string());
    assert_eq!(found, vec!["colorramp", "ramp"]);
    assert!(!search("", |k| k.to_string()).contains(&PRINCIPLED));
}

#[test]
fn small_drag_steps_add_up_and_keep_hundredths() {
    let mut d = doc();
    let bsdf = of_doc(Some(&d), "m-a").unwrap().principled().unwrap().clone();
    let start = bsdf.pos;
    for i in 1..=40 {
        let at = (start.0 + 0.1 * i as f32, start.1 - 0.05 * i as f32);
        apply(&mut d, "m-a", &Edit::Place(vec![(bsdf.id.clone(), at)])).unwrap();
    }
    let pos = of_doc(Some(&d), "m-a").unwrap().principled().unwrap().pos;
    assert!((pos.0 - (start.0 + 4.0)).abs() < 0.011 && (pos.1 - (start.1 - 2.0)).abs() < 0.011, "{pos:?}");
}

#[test]
fn unknown_top_level_keys_survive_an_edit() {
    let v = json!({"nodes": [{"id": "n1", "type": "noise"}], "output": "out", "note": {"by": "script"}});
    let g = Graph::of_json(&v).unwrap();
    assert_eq!(g.to_json()["note"], json!({"by": "script"}));
}

#[test]
fn an_older_output_input_is_rewired_but_not_offered_once_empty() {
    let v = json!({"nodes": [
        {"id": "n1", "type": "noise"}, {"id": "n2", "type": "wave"},
        {"id": "out", "type": "output", "in": {"roughness": "n1"}}
    ], "output": "out"});
    let mut g = Graph::of_json(&v).unwrap();
    assert!(g.node("out").unwrap().legacy("roughness"));
    g.link("n2", "out", "roughness").unwrap();
    assert_eq!(g.node("out").unwrap().links.get("roughness").map(String::as_str), Some("n2"));
    g.unlink("out", "roughness");
    assert!(g.can_link("n1", "out", "roughness").is_err());
}

#[test]
fn a_muted_source_does_not_count_as_linked() {
    let g = Graph::of_json(&json!({"nodes": [
        {"id": "n", "type": "noise", "muted": true},
        {"id": "bsdf", "type": "principled", "in": {"roughness": "n"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"}))
    .unwrap();
    assert!(g.source_of("roughness").is_none());
}
