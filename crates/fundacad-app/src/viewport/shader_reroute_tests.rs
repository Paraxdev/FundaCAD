use std::borrow::Cow;

use super::*;
use crate::viewport::shader_graph::layout;
use crate::viewport::shader_program;
use crate::viewport::shader_source;

/// noise -> reroute -> material roughness, and the same graph wired straight.
fn pair() -> (Graph, Graph) {
    let mut g = Graph::implicit();
    let n = g.add("noise", (-600.0, 40.0)).unwrap();
    let m = g.principled().unwrap().id.clone();
    let mut straight = g.clone();
    straight.link(&n, &m, "roughness").unwrap();
    let r = g.add(REROUTE, (-200.0, 60.0)).unwrap();
    g.link(&n, &r, "in").unwrap();
    g.link(&r, &m, "roughness").unwrap();
    (g, straight)
}

fn id(g: &Graph, kind: &str) -> String {
    g.nodes.iter().find(|n| n.kind == kind).unwrap().id.clone()
}

#[test]
fn a_reroute_draws_what_the_wire_alone_draws() {
    let (g, straight) = pair();
    assert_eq!(shader_program::compile(&g), shader_program::compile(&straight));
    let (a, b) = (g.straight().into_owned(), straight.straight());
    assert!(matches!(b, Cow::Borrowed(_)));
    assert_eq!(a.links(), b.links());
}

#[test]
fn a_reroute_carries_the_kind_of_what_feeds_it_down_a_whole_line() {
    let mut g = Graph::implicit();
    let c = g.add("rgb", (0.0, 0.0)).unwrap();
    let a = g.add(REROUTE, (0.0, 0.0)).unwrap();
    let b = g.add(REROUTE, (0.0, 0.0)).unwrap();
    g.link(&a, &b, "in").unwrap();
    assert_eq!(g.gives(&b), Some(Socket::Float));
    g.link(&c, &a, "in").unwrap();
    assert_eq!((g.gives(&a), g.gives(&b)), (Some(Socket::Color), Some(Socket::Color)));
    assert!(g.link(&b, &a, "in").is_err(), "no loops");
}

#[test]
fn a_loose_reroute_takes_the_kind_of_what_it_is_wired_into() {
    let mut g = Graph::implicit();
    let m = g.principled().unwrap().id.clone();
    let out = g.node(&g.output).unwrap().id.clone();
    let r = g.add(REROUTE, (0.0, 0.0)).unwrap();
    g.link(&r, &out, "surface").unwrap();
    assert_eq!(g.gives(&r), Some(Socket::Shader));
    g.link(&m, &r, "in").unwrap();
    assert_eq!(g.through(&r), Some(m.as_str()));
    let v = g.add("value", (0.0, 0.0)).unwrap();
    assert!(g.link(&v, &r, "in").is_err(), "a number cannot go into the surface behind it");
}

#[test]
fn a_muted_or_unfed_reroute_is_a_wire_that_is_not_there() {
    let (mut g, _) = pair();
    let r = id(&g, REROUTE);
    assert_eq!(g.through(&r), Some(id(&g, "noise").as_str()));
    g.toggle_mute(&[r.clone()]);
    assert_eq!(g.through(&r), None);
    let m = g.principled().unwrap().id.clone();
    assert!(!g.straight().node(&m).unwrap().links.contains_key("roughness"));
    g.toggle_mute(&[r.clone()]);
    g.unlink(&r, "in");
    assert_eq!(g.through(&r), None);
}

#[test]
fn a_line_of_reroutes_that_a_file_wired_in_a_ring_ends() {
    let v = json!({"nodes": [
        {"id": "a", "type": REROUTE, "in": {"in": "b"}}, {"id": "b", "type": REROUTE, "in": {"in": "a"}},
        {"id": "out", "type": "output", "in": {"surface": "a"}}], "output": "out"});
    let g = Graph::of_json(&v);
    for g in g.into_iter() {
        assert_eq!(g.through("a"), None);
        assert!(g.straight().nodes.iter().all(|n| !n.is_reroute()));
    }
}

#[test]
fn a_wire_shown_as_a_name_is_neither_drawn_nor_cut() {
    let (mut g, _) = pair();
    let (r, m) = (id(&g, REROUTE), g.principled().unwrap().id.clone());
    assert!(layout::wire(&g, &r, &m, "roughness").is_some());
    g.node_mut(&r).unwrap().params.insert("wires".into(), json!("asName"));
    assert!(layout::wire(&g, &r, &m, "roughness").is_none());
    assert!(layout::wire(&g, &id(&g, "noise"), &r, "in").is_some(), "the one into it stays");
    assert!(layout::wire_end(&g, &m, "roughness").is_some(), "where its name stands");
}

#[test]
fn a_reroute_is_a_header_with_both_sockets_at_its_middle() {
    let mut g = Graph::implicit();
    let id = g.add(REROUTE, (10.0, 20.0)).unwrap();
    let n = g.node(&id).unwrap();
    let y = 20.0 + layout::HEADER / 2.0;
    assert_eq!(layout::rect(n), (10.0, 20.0, layout::REROUTE_W, layout::HEADER));
    assert_eq!(layout::input_socket(n, "in"), Some((10.0, y)));
    assert_eq!(layout::output_socket(n), Some((10.0 + layout::REROUTE_W, y)));
}

#[test]
fn a_source_picked_behind_a_reroute_replaces_what_feeds_it() {
    let (mut g, _) = pair();
    let m = g.principled().unwrap().id.clone();
    shader_source::plug(&mut g, "voronoi", &m, "roughness").unwrap();
    let r = id(&g, REROUTE);
    assert_eq!(g.node(&m).unwrap().links["roughness"], r, "the reroute is kept");
    assert_eq!(g.node(&g.through(&r).unwrap().to_string()).unwrap().kind, "voronoi");
    assert!(!g.nodes.iter().any(|n| n.kind == "noise"));
}

#[test]
fn a_line_of_reroutes_nothing_feeds_takes_the_kind_it_is_wired_into() {
    let mut g = Graph::implicit();
    let (a, b) = (g.add(REROUTE, (0.0, 0.0)).unwrap(), g.add(REROUTE, (0.0, 0.0)).unwrap());
    g.link(&a, &b, "in").unwrap();
    let (out, m) = (g.output.clone(), g.principled().unwrap().id.clone());
    g.link(&b, &out, "surface").unwrap();
    assert_eq!([g.gives(&a), g.gives(&b)], [Some(Socket::Shader); 2]);
    let c = g.add(REROUTE, (0.0, 0.0)).unwrap();
    g.link(&c, &a, "in").unwrap();
    assert_eq!(g.gives(&c), Some(Socket::Shader), "one put before the line as well");
    let noise = g.add("noise", (0.0, 0.0)).unwrap();
    assert!(g.can_link(&noise, &c, "in").is_err());
    g.link(&m, &c, "in").unwrap();
    assert_eq!(g.straight().node(&out).unwrap().links["surface"], m);
}
