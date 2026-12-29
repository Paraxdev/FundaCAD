use super::*;

/// noise -> math -> material roughness.
fn graph() -> (Graph, String, String) {
    let mut g = Graph::implicit();
    let n = g.add("noise", (-900.0, 40.0)).unwrap();
    let k = g.add("math", (-500.0, 60.0)).unwrap();
    let m = g.principled().unwrap().id.clone();
    g.link(&n, &k, "a").unwrap();
    g.link(&k, &m, "roughness").unwrap();
    g.node_mut(&n).unwrap().set_label("Grain");
    (g, n, k)
}

#[test]
fn a_copy_keeps_values_names_and_the_wires_among_the_copied() {
    let (mut g, n, k) = graph();
    let before = g.clone();
    let clip = Clip::read(&Clip::of(&g, &[n.clone(), k.clone()]).unwrap().text()).unwrap();
    let new = g.paste(&clip, (100.0, 900.0));
    assert_eq!(new.len(), 2);
    assert!(before.nodes.iter().all(|b| g.node(&b.id) == Some(b)), "what was there is as it was");
    assert_eq!(g.node(&new[0]).unwrap().label().as_deref(), Some("Grain"));
    assert_eq!(g.node(&new[1]).unwrap().links.get("a"), Some(&new[0]));
    let mid = Clip::of(&g, &new).unwrap().middle();
    assert!((mid.0 - 100.0).abs() < 0.01 && (mid.1 - 900.0).abs() < 0.01, "{mid:?}");
    let alone = Clip::of(&g, std::slice::from_ref(&k)).unwrap();
    assert!(alone.nodes[0].links.is_empty(), "a wire from outside stays behind");
}

#[test]
fn a_whole_group_is_copied_as_one_and_a_part_of_it_loose() {
    let (mut g, n, k) = graph();
    let id = g.group(&[n.clone(), k.clone()]).unwrap();
    g.frame_mut(&id).unwrap().folded = true;
    let clip = Clip::of(&g, &[n.clone(), k]).unwrap();
    let new = g.paste(&clip, (0.0, 0.0));
    let f = g.frame_of(&new[0]).unwrap();
    assert!(f.id != id && f.folded && f.nodes == new);
    assert!(Clip::of(&g, &[n]).unwrap().frames.is_empty());
}

#[test]
fn the_material_node_and_the_output_are_never_copied() {
    let (g, ..) = graph();
    let own = [g.principled().unwrap().id.clone(), g.output.clone()];
    assert_eq!(Clip::of(&g, &own), None);
    let forged = json!({ KEY: 1, "nodes": [{"id": "x", "type": "output"}, {"id": "y", "type": "principled"}]});
    assert_eq!(Clip::read(&forged.to_string()), None);
}

#[test]
fn any_other_text_is_no_nodes() {
    for text in ["", "noise", "{}", "[1]", r#"{"nodes": []}"#, r#"{"fundacadNodes": 1}"#] {
        assert_eq!(Clip::read(text), None, "{text}");
    }
}

#[test]
fn a_ring_in_a_forged_text_is_opened() {
    let forged = json!({ KEY: 1, "nodes": [
        {"id": "a", "type": "math", "in": {"a": "b"}}, {"id": "b", "type": "math", "in": {"a": "a"}}]});
    let mut g = Graph::implicit();
    let new = g.paste(&Clip::read(&forged.to_string()).unwrap(), (0.0, 0.0));
    assert_eq!(new.iter().filter(|id| !g.node(id).unwrap().links.is_empty()).count(), 1);
}
