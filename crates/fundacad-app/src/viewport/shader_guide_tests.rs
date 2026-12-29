use super::*;
use crate::viewport::shader_graph::{Edit, OUTPUT_AT};

fn wired() -> Graph {
    let mut g = Graph::implicit();
    g.add("noise", (-600.0, 0.0)).unwrap();
    g.link("noise", "bsdf", "roughness").unwrap();
    g
}

/// `node` moved so its card's middle lies on the middle of the wire into `to`'s `input`.
fn over_wire(g: &mut Graph, node: &str, to: &str, input: &str) {
    let from = g.node(to).unwrap().links[input].clone();
    let a = layout::output_socket(g.node(&from).unwrap()).unwrap();
    let b = layout::input_socket(g.node(to).unwrap(), input).unwrap();
    let mid = layout::curve(a, b, 2)[1];
    let (_, _, w, h) = layout::rect(g.node(node).unwrap());
    g.place(&[(node.into(), (mid.0 - w / 2.0, mid.1 - h / 2.0))]);
}

#[test]
fn a_node_dropped_on_a_wire_goes_between() {
    let mut g = wired();
    let mix = g.add("mix", (0.0, 900.0)).unwrap();
    assert_eq!(wire_under(&g, &mix), None, "away from every wire");
    over_wire(&mut g, &mix, "bsdf", "roughness");
    let wire = wire_under(&g, &mix).unwrap();
    assert_eq!(wire, ("bsdf".into(), "roughness".into()));
    let at = vec![(mix.clone(), g.node(&mix).unwrap().pos)];
    g.apply(&Edit::Splice { at, node: mix.clone(), to: wire.0, input: wire.1 }).unwrap();
    assert_eq!(g.node("bsdf").unwrap().links["roughness"], mix);
    assert_eq!(g.node(&mix).unwrap().links["a"], "noise", "a blend takes the wire as its first value");
}

#[test]
fn a_node_that_cannot_pass_the_wire_on_only_lands() {
    let mut g = wired();
    let value = g.add("value", (0.0, 0.0)).unwrap();
    over_wire(&mut g, &value, "bsdf", "roughness");
    assert_eq!(wire_under(&g, &value), None, "no input");
    let bump = g.add("bump", (0.0, 0.0)).unwrap();
    over_wire(&mut g, &bump, "bsdf", "roughness");
    assert_eq!(wire_under(&g, &bump), None, "a normal is no roughness");
    let mix = g.add("mix", (0.0, 0.0)).unwrap();
    over_wire(&mut g, &mix, "out", "surface");
    assert_eq!(wire_under(&g, &mix), None, "a surface goes into no blend");
    let before = g.clone();
    assert!(splice(&mut g, &mix, "out", "surface").is_err());
    assert_eq!(g, before);
}

#[test]
fn a_node_with_a_wire_is_left_alone() {
    let mut g = wired();
    let mix = g.add("mix", (0.0, 0.0)).unwrap();
    g.link("noise", &mix, "t").unwrap();
    over_wire(&mut g, &mix, "bsdf", "roughness");
    assert_eq!(wire_under(&g, &mix), None);
    assert!(splice(&mut g, &mix, "bsdf", "roughness").is_err());
}

#[test]
fn a_splice_converts_where_the_sockets_differ() {
    let mut g = wired();
    g.link("noise", "bsdf", "baseColor").unwrap();
    let ramp = g.add("colorramp", (0.0, 0.0)).unwrap();
    splice(&mut g, &ramp, "bsdf", "baseColor").unwrap();
    assert_eq!(g.node(&ramp).unwrap().links["t"], "noise");
    assert_eq!(g.link_conversion("bsdf", "baseColor"), Some(Convert::Same));
    let math = g.add("math", (0.0, 0.0)).unwrap();
    splice(&mut g, &math, "bsdf", "baseColor").unwrap();
    assert_eq!(g.link_conversion(&math, "a"), Some(Convert::Luminance));
}

#[test]
fn a_dragged_wire_fits_only_where_it_may_link() {
    let mut g = wired();
    g.add("mix", (0.0, 0.0)).unwrap();
    g.link("noise", "mix", "a").unwrap();
    assert!(fits(&g, Some("noise"), None, "bsdf", Some("metallic")));
    assert!(!fits(&g, Some("noise"), None, "out", Some("surface")));
    assert!(!fits(&g, Some("noise"), None, "noise", None), "it is its own output");
    assert!(!fits(&g, Some("noise"), None, "bsdf", None), "a number is no material");
    assert!(!fits(&g, Some("mix"), None, "mix", Some("b")), "its own input");
    assert!(fits(&g, None, Some(("mix", "b")), "noise", None));
    g.add("math", (0.0, 0.0)).unwrap();
    g.link("mix", "math", "a").unwrap();
    assert!(!fits(&g, None, Some(("mix", "b")), "math", None), "that would close a loop");
    assert!(!fits(&g, None, Some(("mix", "b")), "bsdf", None));
}

#[test]
fn only_the_second_of_a_type_is_numbered() {
    let mut g = Graph::implicit();
    for _ in 0..3 {
        g.add("noise", OUTPUT_AT).unwrap();
    }
    g.add("mix", OUTPUT_AT).unwrap();
    let kind = |k: &str| k.to_uppercase();
    let shown: Vec<String> = names(&g, kind).into_iter().map(|n| n.1).collect();
    assert_eq!(shown, ["PRINCIPLED", "OUTPUT", "NOISE", "NOISE 2", "NOISE 3", "MIX"]);
    g.delete(&["noise2".into()]);
    assert_eq!(name_of(&g, "noise3", kind), "NOISE 2", "the number is a place among its type, not the id");
}

#[test]
fn a_value_let_go_over_a_color_tool_is_the_color_it_changes() {
    let mut g = Graph::implicit();
    for (kind, into) in
        [("invert", "color"), ("huesat", "color"), ("brightness", "color"), ("gamma", "color"), ("blend", "a")]
    {
        let id = g.add(kind, (0.0, 0.0)).unwrap();
        for from in [Socket::Float, Socket::Color, Socket::Vector] {
            assert_eq!(best_input(&g, &id, from), Some(into), "{kind} from {from:?}");
        }
    }
    let mix = g.add(MIX_MATERIALS, (0.0, 0.0)).unwrap();
    assert_eq!(best_input(&g, &mix, Socket::Float), Some("t"), "a value is no material");
}

#[test]
fn a_folded_group_of_one_goes_by_its_card() {
    let mut g = Graph::implicit();
    let noise = g.add("noise", (-900.0, 0.0)).unwrap();
    let m = g.principled().unwrap().id.clone();
    g.link(&noise, &m, "roughness").unwrap();
    let node = g.add("math", (0.0, 0.0)).unwrap();
    let id = g.group(std::slice::from_ref(&node)).unwrap();
    g.frame_mut(&id).unwrap().folded = true;
    let (a, b) = layout::wire(&g, &noise, &m, "roughness").unwrap();
    let card = g.frame_rect(g.frame(&id).unwrap());
    let own = layout::rect(g.node(&node).unwrap());
    assert!(own.3 > card.3 + 8.0, "the node's own card is the longer one: {own:?} {card:?}");
    let x = (a.0 + b.0) / 2.0 - card.2 / 2.0;
    let y = (a.1 + b.1) / 2.0;
    g.place(&[(node.clone(), (x, y - card.3 / 2.0))]);
    assert!(wire_under(&g, &node).is_some());
    g.place(&[(node.clone(), (x, y - (card.3 + own.3) / 2.0))]);
    assert_eq!(wire_under(&g, &node), None, "under the hidden card only");
}
