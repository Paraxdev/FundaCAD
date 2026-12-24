use serde_json::json;

use crate::viewport::shader_graph::{Edit, Graph, Socket};

fn graph(from: &str, use_as: &str) -> Graph {
    Graph::of_json(&json!({"nodes": [
        {"id": "p", "type": "picture", "params": {"use": use_as}},
        {"id": "a:b", "type": "value"},
        {"id": "bsdf", "type": "principled", "in": {"roughness": from}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}}
    ], "output": "out"}))
    .unwrap()
}

#[test]
fn a_plain_id_means_the_first_output_and_a_colon_names_a_further_one() {
    let g = graph("p:alpha", "asColor");
    let of = |from: &str| g.feed(from).map(|(n, key, s)| (n.id.clone(), key, s));
    assert_eq!(of("p"), Some(("p".into(), "color", Socket::Color)));
    assert_eq!(of("p:value"), Some(("p".into(), "value", Socket::Float)));
    assert_eq!(of("p:alpha"), Some(("p".into(), "alpha", Socket::Float)));
    assert_eq!(of("a:b").map(|f| f.0), Some("a:b".into()), "an id that holds a colon wins");
    assert_eq!(of("p:height"), None);
    assert_eq!(of("gone:alpha"), None);
}

#[test]
fn the_normal_output_comes_with_the_normal_map_use() {
    let keys = |use_as| graph("p", use_as).node("p").unwrap().outputs().iter().map(|o| o.0).collect::<Vec<_>>();
    assert_eq!(keys("asColor"), ["color", "value", "alpha"]);
    assert_eq!(keys("asNormal"), ["color", "value", "alpha", "normal"]);
    let g = graph("p:normal", "asData");
    assert_eq!(g.gives("p:normal"), None);
    assert_eq!(g.source_node("p:normal").map(|n| n.id.as_str()), Some("p"), "the link is still that node's");
}

#[test]
fn a_reference_reads_back_as_the_output_it_names() {
    let g = graph("p", "asNormal");
    let p = g.node("p").unwrap();
    assert_eq!(p.reference("color"), "p");
    for (key, socket) in p.outputs() {
        assert_eq!(g.feed(&p.reference(key)).map(|f| (f.1, f.2)), Some((key, socket)));
    }
}

#[test]
fn a_link_to_a_further_output_survives_the_document() {
    let g = graph("p:alpha", "asColor");
    let back = Graph::of_json(&g.to_json()).unwrap();
    assert_eq!(back.node("bsdf").unwrap().links["roughness"], "p:alpha");
}

#[test]
fn an_output_a_setting_takes_away_takes_its_wires_along() {
    let wired = || {
        let mut g = graph("p:alpha", "asNormal");
        g.apply(&Edit::Link { from: "p:normal".into(), to: "bsdf".into(), input: "normal".into() }).unwrap();
        g
    };
    let set = |g: &mut Graph, key: &str, value: &str| {
        g.apply(&Edit::Param { id: "p".into(), key: key.into(), value: json!(value) }).unwrap();
        g.node("bsdf").unwrap().links.clone().into_iter().collect::<Vec<_>>()
    };
    let both = [("normal".to_string(), "p:normal".to_string()), ("roughness".to_string(), "p:alpha".to_string())];
    let rest = &both[1..];
    let sorted = |key: &str, value: &str| {
        let mut l = set(&mut wired(), key, value);
        l.sort();
        l
    };
    assert_eq!(sorted("use", "asColor"), rest);
    assert_eq!(sorted("use", "asData"), rest);
    assert_eq!(sorted("use", "asNormal"), both);
    assert_eq!(sorted("repeat", "once"), both);
    // A wire a newer build made is kept, whatever is set here.
    let mut newer = graph("p:depth", "asNormal");
    assert_eq!(set(&mut newer, "use", "asColor"), [("roughness".to_string(), "p:depth".to_string())]);
}
