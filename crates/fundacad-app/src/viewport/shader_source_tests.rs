use serde_json::json;

use super::*;
use crate::viewport::material::{Doc, LIBRARY_KEY};
use crate::viewport::shader_graph::{apply, of_doc, pluggable, spec, Edit, LIBRARY, MIX_MATERIALS, REROUTE};

const M: &str = "m-a";

/// A wave shaping a noise that feeds two inputs, and cells through a ramp that feed one.
fn doc() -> Doc {
    let nodes = json!([
        {"id": "w", "type": "wave", "x": -900.0, "y": 71.0},
        {"id": "n", "type": "noise", "x": -610.0, "y": 33.0,
         "params": {"dims": "4d", "scale": 7.25}, "in": {"w": "w"}},
        {"id": "v", "type": "voronoi", "x": -911.0, "y": 702.0},
        {"id": "r", "type": "colorramp", "x": -603.0, "y": 697.0, "in": {"t": "v"}},
        {"id": "bsdf", "type": "principled", "x": 13.0, "y": -17.0,
         "in": {"roughness": "n", "coat": "n", "baseColor": "r"}},
        {"id": "out", "type": "output", "x": 400.0, "y": 0.0, "in": {"surface": "bsdf"}}
    ]);
    let mut d = Doc::new();
    let m = json!({"id": M, "name": "A", "color": "#808080", "roughness": 0.3,
        "surfaceGraph": {"nodes": nodes, "output": "out"}});
    d.insert(LIBRARY_KEY.into(), json!([m]));
    d
}

fn graph() -> Graph {
    of_doc(Some(&doc()), M).unwrap()
}

fn ids(g: &Graph) -> Vec<&str> {
    let mut ids: Vec<_> = g.nodes.iter().map(|n| n.id.as_str()).collect();
    ids.sort();
    ids
}

#[test]
fn a_source_bumps_only_through_an_input_that_takes_a_normal() {
    let mut g = graph();
    let bumps = |g: &Graph| ["roughness", "baseColor", "normal"].map(|i| bumps(g, "bsdf", i));
    assert_eq!(bumps(&g), [false; 3]);
    g.nodes.iter_mut().find(|n| n.id == "bsdf").unwrap().links.insert("normal".into(), "n".into());
    assert_eq!(bumps(&g), [true, false, true], "the noise feeds the roughness and the normal");
}

#[test]
fn a_removed_source_takes_what_fed_only_it_and_spares_what_feeds_more() {
    let mut g = graph();
    assert_eq!(chain(&g, "bsdf", "baseColor"), ["r", "v"]);
    remove(&mut g, "bsdf", "baseColor").unwrap();
    assert_eq!(ids(&g), ["bsdf", "n", "out", "w"]);
    assert!(g.source_of("baseColor").is_none() && g.source_of("roughness").is_some());

    let mut g = graph();
    g.link("v", "bsdf", "metallic").unwrap();
    remove(&mut g, "bsdf", "baseColor").unwrap();
    assert_eq!(ids(&g), ["bsdf", "n", "out", "v", "w"], "the cells still feed another input");
    assert!(remove(&mut g, "bsdf", "ior").is_err(), "nothing plugged there");
}

#[test]
fn a_node_already_there_is_offered_once_for_the_inputs_it_can_feed() {
    let mut g = graph();
    assert_eq!(reusable(&g, "bsdf", "metallic"), ["w", "n", "v", "r"]);
    assert_eq!(reusable(&g, "bsdf", "roughness"), ["w", "v", "r"], "the one plugged there is left out");
    assert_eq!((other_uses(&g, "bsdf", "roughness"), other_uses(&g, "bsdf", "baseColor")), (1, 0));
    g.link("n", "r", "t").unwrap();
    assert_eq!(reusable(&g, "n", "w"), ["v"], "never the ramp the noise itself feeds");
}

#[test]
fn a_swap_keeps_the_shared_settings_and_the_wires_that_fit() {
    let mut g = graph();
    g.delete(&["r".to_string()]);
    g.link("n", "bsdf", "baseColor").unwrap();
    g.node_mut("bsdf").unwrap().links.retain(|k, _| k == "baseColor");
    let old = g.node("n").unwrap().clone();
    plug(&mut g, "voronoi", "bsdf", "baseColor").unwrap();
    let new = g.source_of("baseColor").unwrap();
    assert_eq!((new.kind.as_str(), new.params.get("scale")), ("voronoi", Some(&json!(7.25))));
    assert!(g.node("n").is_none(), "what it replaced fed nothing else");
    assert_eq!(new.pos.0 + layout::width(new), old.pos.0 + layout::width(&old), "in the same place");

    let mut g = graph();
    plug(&mut g, "ramp", "bsdf", "baseColor").unwrap();
    let new = g.source_of("baseColor").unwrap();
    assert_eq!((new.kind.as_str(), new.links.get("t").map(String::as_str)), ("ramp", Some("v")), "the same input");
    let mut g = graph();
    plug(&mut g, "math", "bsdf", "baseColor").unwrap();
    let new = g.source_of("baseColor").unwrap();
    assert_eq!(new.links.get("a").map(String::as_str), Some("v"), "the first input that takes it");
}

#[test]
fn a_mix_plugged_into_the_surface_takes_the_material_that_was_there() {
    let mut g = graph();
    plug(&mut g, MIX_MATERIALS, "out", "surface").unwrap();
    let mix = source(&g, "out", "surface").unwrap();
    assert_eq!((mix.kind.as_str(), mix.links.len()), (MIX_MATERIALS, 1));
    assert_eq!(mix.links["a"], "bsdf");
    assert!(g.source_of("roughness").is_some() && !g.overlapping());
    plug(&mut g, LIBRARY, "out", "surface").unwrap();
    assert!(g.nodes.iter().all(|n| n.kind != MIX_MATERIALS) && g.node("bsdf").is_some());
}

#[test]
fn a_value_is_never_handed_to_a_pattern_as_its_place() {
    let mut g = graph();
    plug(&mut g, "noise", "bsdf", "baseColor").unwrap();
    assert!(g.source_of("baseColor").unwrap().links.is_empty());
}

#[test]
fn a_swap_of_a_shared_source_leaves_it_for_its_other_input() {
    let mut g = graph();
    plug(&mut g, "wave", "bsdf", "roughness").unwrap();
    let new = g.source_of("roughness").unwrap().id.clone();
    assert_ne!(new, "n");
    assert_eq!(g.source_of("coat").map(|n| n.id.as_str()), Some("n"));
    assert!(!g.overlapping());
}

#[test]
fn a_loose_wire_lists_only_kinds_that_take_it_and_each_one_lands_on_it() {
    let g = graph();
    let at = (-222.0, 611.0);
    for end in
        [End::From("v".into()), End::Into("bsdf".into(), "normal".into()), End::Into("bsdf".into(), "ior".into())]
    {
        let kinds = takes(&g, &end);
        assert!(!kinds.is_empty());
        for kind in kinds {
            let mut g = g.clone();
            add_on(&mut g, kind, &end, at).unwrap_or_else(|e| panic!("{kind} on {end:?}: {e}"));
            let new = g.nodes.iter().find(|n| graph().node(&n.id).is_none()).unwrap();
            let socket = match &end {
                End::From(from) => {
                    let (key, _) = new.links.iter().find(|(_, f)| *f == from).expect("wired");
                    layout::input_socket(new, key)
                }
                End::Into(to, input) => {
                    assert_eq!(g.node(to).unwrap().links.get(input), Some(&new.id));
                    layout::output_socket(new)
                }
            };
            let (x, y) = socket.unwrap();
            assert!((x - at.0).abs() < 0.01 && (y - at.1).abs() < 0.01, "{kind} {end:?} {x} {y}");
        }
    }
    let value = takes(&g, &End::From("v".into()));
    assert!(!value.contains(&"value") && !value.contains(&"rgb"), "they take no wire");
    let into = takes(&g, &End::Into("bsdf".into(), "ior".into()));
    assert_eq!(into, [pluggable(Socket::Float), vec![REROUTE]].concat());
}

#[test]
fn a_kind_added_to_the_definition_needs_a_group_the_picker_can_name() {
    let c = crate::i18n::Catalog::new("en", None);
    for kind in crate::viewport::shader_graph::addable() {
        let key = format!("shader.group.{}", spec(kind).unwrap().group);
        assert_ne!(c.text(&key, &[]), key, "{kind}");
    }
}

#[test]
fn a_refused_edit_leaves_the_document_alone() {
    let mut d = doc();
    let before = d.clone();
    let bad = [
        Edit::RemoveSource { to: "bsdf".into(), input: "metallic".into() },
        Edit::AddOn { kind: "value".into(), end: End::From("v".into()), at: (3.0, 4.0) },
        Edit::Plug { kind: "bump".into(), to: "bsdf".into(), input: "coat".into() },
    ];
    for e in bad {
        assert!(apply(&mut d, M, &e).is_err(), "{e:?}");
        assert_eq!(d, before);
    }
}

#[test]
fn the_material_node_is_no_source_to_remove_but_can_be_plugged_back() {
    let mut g = graph();
    let all = ids(&g).join(" ");
    assert!(chain(&g, "out", "surface").is_empty());
    assert!(remove(&mut g, "out", "surface").is_err());
    assert_eq!(ids(&g).join(" "), all);
    assert!(reusable(&g, "out", "surface").is_empty(), "it is plugged in already");
    g.node_mut("out").unwrap().links.clear();
    assert_eq!(reusable(&g, "out", "surface"), ["bsdf"]);
}

#[test]
fn a_link_that_names_an_output_is_the_same_source() {
    let mut g = graph();
    plug(&mut g, "picture", "bsdf", "roughness").unwrap();
    let id = source(&g, "bsdf", "roughness").unwrap().id.clone();
    let out = |g: &Graph, input: &str| output_for(g, &id, "bsdf", input);
    assert_eq!(out(&g, "roughness"), Some(format!("{id}:value")), "a number from the output that is one");
    assert_eq!(out(&g, "baseColor"), Some(id.clone()), "the first output goes without its name");
    g.link(&format!("{id}:alpha"), "bsdf", "roughness").unwrap();
    g.link(&format!("{id}:value"), "bsdf", "metallic").unwrap();
    assert_eq!(source(&g, "bsdf", "roughness").map(|n| &n.id), Some(&id));
    assert_eq!((other_uses(&g, "bsdf", "roughness"), other_uses(&g, "bsdf", "metallic")), (1, 1));
    assert!(!reusable(&g, "bsdf", "roughness").contains(&id), "the one plugged there is left out");
    assert!(reusable(&g, "bsdf", "coat").contains(&id));
    let mut one = g.clone();
    one.node_mut("bsdf").unwrap().links.retain(|k, _| k != "metallic");
    assert_eq!(chain(&one, "bsdf", "roughness"), [id.clone()]);
    remove(&mut one, "bsdf", "roughness").unwrap();
    assert!(one.node(&id).is_none());
    remove(&mut g, "bsdf", "roughness").unwrap();
    assert!(
        g.node(&id).is_none() && !g.links().iter().any(|l| l.0.starts_with(id.as_str())),
        "a shared one goes everywhere"
    );
}

#[test]
fn an_output_takes_over_what_another_feeds_but_never_what_feeds_it() {
    let mut g = graph();
    let library = g.add(LIBRARY, (0., 0.)).unwrap();
    assert!(takes_over(&g, &library, "bsdf"));
    take_over(&mut g, &library, "bsdf").unwrap();
    assert_eq!(g.node("out").unwrap().links.get("surface"), Some(&library));
    assert!(!takes_over(&g, &library, "bsdf"), "it feeds nothing now");
    assert!(take_over(&mut g, &library, "bsdf").is_err());

    let mut g = graph();
    assert!(!takes_over(&g, "n", "bsdf"), "a number is no material");
    assert!(!takes_over(&g, "n", "n"));
    take_over(&mut g, "v", "n").unwrap();
    let bsdf = &g.node("bsdf").unwrap().links;
    assert_eq!((bsdf.get("roughness"), bsdf.get("coat")), (Some(&"v".to_string()), Some(&"v".to_string())));

    let mut g = graph();
    assert!(!takes_over(&g, "n", "w"), "the wave feeds only the noise itself");
    g.link("w", "bsdf", "metallic").unwrap();
    take_over(&mut g, "n", "w").unwrap();
    assert_eq!(g.node("bsdf").unwrap().links.get("metallic").map(String::as_str), Some("n"));
    assert_eq!(g.node("n").unwrap().links.get("w").map(String::as_str), Some("w"), "that one would close a loop");
}
