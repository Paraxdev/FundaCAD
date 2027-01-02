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
fn a_material_without_a_graph_shows_the_material_node_wired_to_the_output() {
    let g = Graph::of_material(&json!({"id": "m", "color": "#fff"}));
    assert_eq!(g, Graph::implicit());
    assert_eq!(g.links(), vec![("bsdf".into(), "out".into(), "surface".into())]);
    assert_eq!(g.stored(), None);
}

#[test]
fn old_glitter_draws_over_the_stored_finish_and_becomes_editable_once() {
    let mut d = doc();
    d.get_mut(LIBRARY_KEY).unwrap()[0] = json!({
        "id": "m-a", "name": "Teal", "color": "#167773", "flakes": 0.17, "flakeSize": 0.32,
        "surfaceGraph": {"nodes": [
            {"id": "flakes", "type": "noise", "params": {"scale": 7}},
            {"id": "base", "type": "principled", "in": {"roughness": "flakes"}},
            {"id": "end", "type": "output", "in": {"surface": "base"}}
        ], "output": "end"}
    });
    let was = d.clone();
    let g = of_doc(Some(&d), "m-a").unwrap();
    let flakes = g.nodes.iter().find(|n| n.kind == "flakes").unwrap();
    assert_eq!((flakes.number("cover", 0.0), flakes.number("scale", 0.0)), (0.17, 0.32));
    assert_eq!(g.source_of("roughness").unwrap().kind, "noise");
    assert!(g.upstream(&g.output, &flakes.id, false) && g.upstream(&g.output, "base", false));
    assert!(!g.overlapping());
    let drawn = material::finish_of(&d[LIBRARY_KEY][0]).unwrap().graph;
    assert_eq!(d, was);
    let edit = Edit::Param { id: flakes.id.clone(), key: "scale".into(), value: json!(0.52) };
    apply(&mut d, "m-a", &edit).unwrap();
    let m = &d[LIBRARY_KEY][0];
    assert!(m.get("flakes").is_none() && m.get("flakeSize").is_none());
    assert_eq!(m["color"], "#167773");
    let edited = Graph::of_material(m);
    assert_eq!(edited.nodes.iter().filter(|n| n.kind == "flakes").count(), 1);
    assert_ne!(material::finish_of(m).unwrap().graph, drawn);
}

#[test]
fn a_positive_flakes_value_alone_gives_glitter_at_the_old_default_size() {
    let mut m = json!({"id": "old", "color": "#324152", "flakes": 0.2});
    let g = Graph::of_material(&m);
    assert_eq!(g.node("flakes").unwrap().number("scale", 0.0), 0.1);
    assert!(!material::finish_of(&m).unwrap().graph.is_empty());
    for off in [json!(0), json!(-0.2), json!([1, 2])] {
        m["flakes"] = off;
        assert_eq!(Graph::of_material(&m), Graph::implicit());
        assert!(material::finish_of(&m).unwrap().graph.is_empty());
    }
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
    assert_eq!(g.link("bsdf", "bsdf", "roughness"), Err(LinkError::SameNode));
    let b = g.add("bump", (0.0, 0.0)).unwrap();
    assert_eq!(g.link(&b, &m, "a"), Err(LinkError::Mismatch));
    assert_eq!(g.link(&rgb, &m, "b"), Ok(()), "a colour into a value converts");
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
    assert!(
        apply(&mut d, "m-a", &Edit::Link { from: "bsdf".into(), to: "value".into(), input: "value".into() }).is_err()
    );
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
fn every_addable_kind_is_listed_once_under_the_group_of_its_definition() {
    let all: Vec<_> = addable().collect();
    let grouped = search_groups("", &all, |k| k.to_string());
    let mut listed: Vec<_> = grouped.iter().flat_map(|(_, k)| k.clone()).collect();
    listed.sort();
    let mut want = all.clone();
    want.sort();
    assert_eq!(listed, want);
    let names: Vec<_> = grouped.iter().map(|(g, _)| *g).collect();
    assert_eq!(names, vec!["patterns", "edges", "colour", "maths", "vectors", "surface"]);
    assert_eq!(names, groups());
}

#[test]
fn the_search_filters_across_groups_and_leaves_out_the_empty_ones() {
    let name = |k: &str| match k {
        "noise" => "Noise pattern".to_string(),
        "fresnel" => "Facing ratio".to_string(),
        k => k.to_string(),
    };
    let all: Vec<_> = addable().collect();
    let found = search_groups("pattern", &all, name);
    assert_eq!(found, vec![("patterns", vec!["noise"])]);
    let found = search_groups("u", &all, name);
    assert!(found.iter().any(|(g, _)| *g == "patterns") && found.iter().any(|(g, _)| *g == "surface"));
    assert!(found.iter().all(|(_, kinds)| !kinds.is_empty()));
    assert!(search_groups("nothing like it", &all, name).is_empty());
    assert_eq!(search_groups("", &["math", "noise"], name), vec![("patterns", vec!["noise"]), ("maths", vec!["math"])]);
}

fn listed(query: &str) -> Vec<&'static str> {
    let all: Vec<_> = addable().collect();
    search_groups(query, &all, |k| k.to_string()).into_iter().flat_map(|(_, k)| k).collect()
}

#[test]
fn search_matches_the_name_or_the_kind() {
    let found = listed("ramp");
    assert_eq!(found, vec!["colorramp", "ramp"]);
    assert!(!listed("").contains(&PRINCIPLED));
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

#[test]
fn links_convert_between_compatible_sockets_and_refuse_the_rest() {
    use super::{conversion, Convert, Socket::*};
    assert_eq!(conversion(Float, Float), Some(Convert::Same));
    assert_eq!(conversion(Float, Color), Some(Convert::Gray));
    assert_eq!(conversion(Color, Float), Some(Convert::Luminance));
    assert_eq!(conversion(Float, Normal), Some(Convert::Height));
    assert_eq!(conversion(Color, Normal), Some(Convert::Height));
    for (a, b) in [(Shader, Float), (Shader, Color), (Float, Shader), (Color, Shader), (Normal, Float), (Normal, Color)]
    {
        assert_eq!(conversion(a, b), None, "{a:?} into {b:?}");
    }

    let mut g = Graph::implicit();
    let n = g.add("noise", (0.0, 0.0)).unwrap();
    let rgb = g.add("rgb", (0.0, 0.0)).unwrap();
    let ramp = g.add("colorramp", (0.0, 0.0)).unwrap();
    g.link(&rgb, "bsdf", "roughness").unwrap();
    assert_eq!(g.link_conversion("bsdf", "roughness"), Some(Convert::Luminance));
    g.link(&n, "bsdf", "baseColor").unwrap();
    assert_eq!(g.link_conversion("bsdf", "baseColor"), Some(Convert::Gray));
    g.link(&n, "bsdf", "normal").unwrap();
    assert_eq!(g.link_conversion("bsdf", "normal"), Some(Convert::Height));
    g.link(&rgb, &ramp, "t").unwrap();
    assert_eq!(g.link_conversion(&ramp, "t"), Some(Convert::Luminance));
    g.link(&ramp, "bsdf", "metallic").unwrap();
    assert_eq!(g.link("bsdf", &ramp, "t"), Err(LinkError::Mismatch), "a shader into a value");
    assert_eq!(g.link(&n, "out", "surface"), Err(LinkError::Mismatch), "a value into a surface");
    g.link("bsdf", "out", "surface").unwrap();
    assert_eq!(g.link_conversion("out", "surface"), Some(Convert::Same));
}

fn principled_inputs() -> &'static [Input] {
    spec(PRINCIPLED).unwrap().inputs
}

#[test]
fn every_material_field_is_a_principled_input_with_the_fields_range() {
    for field in material::Field::ALL {
        let i = principled_inputs().iter().find(|i| principled_store(i.key) == Some(Store::Field(field)));
        let i = i.unwrap_or_else(|| panic!("{field:?} has no input on the node"));
        assert_eq!(i.socket, Socket::Float);
        assert_eq!((i.lo, i.hi), field.range(), "{field:?}");
        assert_eq!(i.default, field.default(), "{field:?}");
    }
    let stores: Vec<Store> = principled_inputs().iter().filter_map(|i| principled_store(i.key)).collect();
    for s in [
        Store::Colour(material::Colour::Base),
        Store::Colour(material::Colour::Tint),
        Store::TintDepth,
        Store::Colour(material::Colour::Scatter),
    ] {
        assert!(stores.contains(&s), "{s:?} has no input on the node");
    }
    let depth = principled_inputs().iter().find(|i| i.key == "tintDepth").unwrap();
    assert_eq!((depth.lo, depth.hi), material::TINT_DEPTH_RANGE);
    for i in principled_inputs() {
        assert!(
            principled_store(i.key).is_some() || matches!(i.socket, Socket::Normal | Socket::Height),
            "{} keeps no value",
            i.key
        );
    }
}

#[test]
fn every_principled_input_has_an_english_label() {
    let en: serde_json::Value = serde_json::from_str(include_str!("../i18n/locales/en.json")).expect("en.json parses");
    for i in principled_inputs() {
        assert!(en.get(format!("shader.in.{}", i.key)).is_some(), "shader.in.{} has no line", i.key);
    }
}

#[test]
fn a_principled_input_written_reads_back_from_the_material() {
    let mut d = doc();
    for (key, v) in [("metallic", 0.7), ("dispersion", 3.0), ("tintDepth", 42.0), ("emission", 0.4)] {
        set_principled(&mut d, "m-a", key, v).unwrap();
        let m = material::library(Some(&d))[0].clone();
        let f = material::finish_of(&m).unwrap();
        assert!((principled_value(key, &f) - v).abs() < 1e-4, "{key}: {}", principled_value(key, &f));
        assert_eq!(Graph::of_material(&m).principled().unwrap().value(key, &f), principled_value(key, &f));
    }
    assert!(set_principled(&mut d, "m-a", "baseColor", 0.5).is_err());
}

#[test]
fn the_panel_plugs_a_source_into_an_input_through_the_graph() {
    assert!(pluggable(Socket::Normal).contains(&"noise") && pluggable(Socket::Normal).contains(&"bump"));
    assert!(pluggable(Socket::Float).contains(&"rgb") && !pluggable(Socket::Float).contains(&"bump"));
    assert!(pluggable(Socket::Color).contains(&"noise"));
    let normal = pluggable(Socket::Normal);
    assert!(["position", "projection", "mapping"].iter().all(|k| !normal.contains(k)) && normal.contains(&"direction"));
    let mut d = doc();
    let plug = Edit::Plug { kind: "noise".into(), to: "bsdf".into(), input: "roughness".into() };
    apply(&mut d, "m-a", &plug).unwrap();
    let g = of_doc(Some(&d), "m-a").unwrap();
    let src = g.source_of("roughness").unwrap();
    assert_eq!(src.kind, "noise");
    assert!(src.pos.0 < g.principled().unwrap().pos.0, "the new source sits left of the node it feeds");
    apply(&mut d, "m-a", &Edit::Unlink { to: "bsdf".into(), input: "roughness".into() }).unwrap();
    assert!(of_doc(Some(&d), "m-a").unwrap().source_of("roughness").is_none());
    let bad = Edit::Plug { kind: "bump".into(), to: "bsdf".into(), input: "roughness".into() };
    assert!(apply(&mut d, "m-a", &bad).is_err());
    assert!(of_doc(Some(&d), "m-a").unwrap().nodes.iter().all(|n| n.kind != "bump"), "a refused plug adds nothing");
}

#[test]
fn stored_input_ids_keep_loading() {
    let m = json!({"id": "m", "color": "#fff", "surfaceGraph": {"nodes": [
        {"id": "n", "type": "noise"},
        {"id": "bsdf", "type": "principled", "in": {"roughness": "n", "baseColor": "n", "normal": "n"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"}});
    let g = Graph::of_material(&m);
    for key in ["roughness", "baseColor", "normal"] {
        assert_eq!(g.source_of(key).map(|n| n.id.as_str()), Some("n"), "{key}");
    }
    assert_eq!(Graph::of_json(&g.to_json()).unwrap(), g);
}

fn gap_between(a: &Node, b: &Node) -> f32 {
    let (a, b) = (layout::rect(a), layout::rect(b));
    (b.1 - (a.1 + a.3)).max(a.1 - (b.1 + b.3))
}

#[test]
fn several_plugs_from_the_panel_stack_in_the_column_left_of_the_node_without_overlapping() {
    let mut d = doc();
    for (kind, input) in [("noise", "roughness"), ("value", "metallic"), ("wave", "baseColor"), ("noise", "coat")] {
        let plug = Edit::Plug { kind: kind.into(), to: "bsdf".into(), input: input.into() };
        apply(&mut d, "m-a", &plug).unwrap();
    }
    let g = of_doc(Some(&d), "m-a").unwrap();
    assert!(!g.overlapping());
    let bsdf = g.principled().unwrap().clone();
    let added: Vec<&Node> = g.nodes.iter().filter(|n| n.kind != PRINCIPLED && n.kind != OUTPUT).collect();
    assert_eq!(added.len(), 4);
    for (i, a) in added.iter().enumerate() {
        assert!(a.pos.0 + layout::width(a) + layout::COL_GAP <= bsdf.pos.0 + 0.01, "{:?}", a.pos);
        assert_eq!(a.pos.0, added[0].pos.0, "one column");
        for b in &added[i + 1..] {
            assert!(gap_between(a, b) >= layout::ROW_GAP - 0.01, "{:?} {:?}", a.pos, b.pos);
        }
    }
}

#[test]
fn nodes_stored_without_a_position_land_clear_of_the_placed_ones() {
    let all_unplaced = json!({"nodes": [
        {"id": "n", "type": "noise"},
        {"id": "bsdf", "type": "principled", "in": {"roughness": "n"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"});
    let free = Graph::of_json(&all_unplaced).unwrap();
    let at = free.node("n").unwrap().pos;
    let bsdf = free.node("bsdf").unwrap().pos;
    let out = free.node("out").unwrap().pos;
    let mixed = json!({"nodes": [
        {"id": "k", "type": "wave", "x": at.0, "y": at.1},
        {"id": "n", "type": "noise"},
        {"id": "m", "type": "value"},
        {"id": "bsdf", "type": "principled", "x": bsdf.0, "y": bsdf.1, "in": {"roughness": "n", "metallic": "m"}},
        {"id": "out", "type": "output", "x": out.0, "y": out.1, "in": {"surface": "bsdf"}}
    ], "output": "out"});
    let g = Graph::of_json(&mixed).unwrap();
    assert!(!g.overlapping(), "{:?}", g.nodes.iter().map(|n| (&n.id, n.pos)).collect::<Vec<_>>());
    assert_eq!(g.node("k").unwrap().pos, at, "a placed card stays put");
    assert!(g.node("n").unwrap().pos.0 < bsdf.0);
}

#[test]
fn a_preview_band_sits_over_the_header_and_moves_the_rows_down() {
    let n = Node::new("n", "noise", (10.0, 20.0));
    let mut hidden = n.clone();
    hidden.no_preview = true;
    assert!(layout::preview_shown(&n) && !layout::preview_shown(&hidden));
    assert_eq!(layout::height(&n), layout::height(&hidden) + layout::PREVIEW);
    assert_eq!(layout::row_y(&n, 0), 20.0 + layout::PREVIEW + layout::HEADER);
    assert_eq!(layout::output_socket(&n).unwrap().1, layout::output_socket(&hidden).unwrap().1 + layout::PREVIEW);
    let g = Graph { nodes: vec![n.clone()], output: String::new(), frames: vec![], extra: Default::default() };
    assert_eq!(layout::hit(&g, (60.0, 30.0)), Hit::Header("n".into()), "the band drags the card");
    let head = 20.0 + layout::PREVIEW + 5.0;
    assert_eq!(layout::hit(&g, (60.0, head)), Hit::Header("n".into()));
    assert_eq!(layout::hit(&g, (10.0 + layout::width(&n) - 6.0, head)), Hit::Eye("n".into()));
    let bsdf = Graph::implicit();
    assert!(bsdf.nodes.iter().all(|n| layout::top(n) == 0.0), "the Material and output nodes have none");
}

#[test]
fn laid_out_cards_keep_their_gap_with_previews() {
    let g = Graph::of_json(&json!({"nodes": [
        {"id": "a", "type": "noise"}, {"id": "b", "type": "voronoi"}, {"id": "c", "type": "wave"},
        {"id": "r", "type": "colorramp", "in": {"t": "a"}},
        {"id": "bsdf", "type": "principled", "in": {"baseColor": "r", "roughness": "b", "metallic": "c"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"}))
    .unwrap();
    let mut laid = g.clone();
    laid.place(&g.arranged());
    for (i, a) in laid.nodes.iter().enumerate() {
        for b in &laid.nodes[i + 1..] {
            let (ra, rb) = (layout::rect(a), layout::rect(b));
            let side = ra.0 + ra.2 <= rb.0 || rb.0 + rb.2 <= ra.0;
            assert!(side || gap_between(a, b) >= layout::ROW_GAP - 0.01, "{} {}", a.id, b.id);
        }
    }
}

#[test]
fn noise_shows_offset_gain_and_w_only_for_the_types_that_use_them() {
    let mut n = Node::new("n", "noise", (0.0, 0.0));
    let rows = |n: &Node| layout::rows(n);
    assert!(!rows(&n).contains(&Row::Param("gain")) && !rows(&n).contains(&Row::Input("w")));
    assert_eq!(n.choice("kind"), "fractal");
    n.params.insert("kind".into(), json!("ridged"));
    n.params.insert("dims".into(), json!("4d"));
    assert!(rows(&n).contains(&Row::Param("gain")) && rows(&n).contains(&Row::Param("offset")));
    assert!(rows(&n).contains(&Row::Input("w")));
    n.params.insert("kind".into(), json!("bogus"));
    assert_eq!(n.choice("kind"), "fractal", "an unknown stored type reads as the default");
}

#[test]
fn the_scatter_radius_is_one_colour_input_and_an_old_channel_link_moves_onto_it() {
    let keys: Vec<_> = spec(PRINCIPLED).unwrap().inputs.iter().map(|i| (i.key, i.socket)).collect();
    assert!(keys.contains(&("subsurfaceRadius", Socket::Color)));
    assert!(!keys.iter().any(|(k, _)| k.starts_with("subsurfaceRadius") && k.len() > "subsurfaceRadius".len()));
    assert_eq!(principled_store("subsurfaceRadius"), Some(Store::Colour(Colour::Scatter)));
    let old = json!({"nodes": [
        {"id": "v", "type": "rgb"},
        {"id": "bsdf", "type": "principled", "in": {"subsurfaceRadiusG": "v"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"});
    let g = Graph::of_json(&old).unwrap();
    let bsdf = g.principled().unwrap();
    assert_eq!(bsdf.links.get("subsurfaceRadius").map(String::as_str), Some("v"));
    assert_eq!(bsdf.links.len(), 1);
}

#[test]
fn laid_out_wires_run_level_from_a_previewed_node() {
    let g = Graph::of_json(&json!({"nodes": [
        {"id": "a", "type": "noise"},
        {"id": "r", "type": "colorramp", "in": {"t": "a"}},
        {"id": "bsdf", "type": "principled", "in": {"baseColor": "r"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"}))
    .unwrap();
    let mut laid = g.clone();
    laid.place(&g.arranged());
    let (a, r, bsdf) = (laid.node("a").unwrap(), laid.node("r").unwrap(), laid.node("bsdf").unwrap());
    assert!(layout::top(a) > 0.0 && layout::top(r) > 0.0);
    assert_eq!(layout::output_socket(a).unwrap().1, layout::input_socket(r, "t").unwrap().1);
    assert_eq!(layout::output_socket(r).unwrap().1, layout::input_socket(bsdf, "baseColor").unwrap().1);
}

#[test]
fn a_plugged_in_node_lands_level_with_the_input_it_feeds() {
    let mut g = Graph::implicit();
    g.apply(&Edit::Plug { kind: "noise".into(), to: "bsdf".into(), input: "roughness".into() }).unwrap();
    let bsdf = g.principled().unwrap();
    let n = g.nodes.iter().find(|n| n.kind == "noise").unwrap();
    assert_eq!(layout::output_socket(n).unwrap().1, layout::input_socket(bsdf, "roughness").unwrap().1);
}

#[test]
fn every_input_of_the_material_stands_in_one_section_after_the_amount_it_needs() {
    let spec: Vec<&str> = spec(PRINCIPLED).unwrap().inputs.iter().map(|i| i.key).collect();
    let listed: Vec<&str> = SECTIONS.iter().flat_map(|s| s.inputs.iter().map(|i| i.key)).collect();
    assert_eq!(spec, listed);
    let once: std::collections::BTreeSet<&str> = listed.iter().copied().collect();
    assert_eq!(once.len(), listed.len());
    for s in SECTIONS.iter().filter(|s| s.amount) {
        let lead = &s.inputs[0];
        assert!(lead.socket == Socket::Float && lead.lo == 0.0, "{} is no amount", lead.key);
    }
}
