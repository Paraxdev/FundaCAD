use super::*;
use crate::viewport::shader_program;

/// noise -> math -> material roughness, and a loose value.
fn graph() -> (Graph, [String; 3]) {
    let mut g = Graph::implicit();
    let n = g.add("noise", (-900.0, 40.0)).unwrap();
    let k = g.add("math", (-500.0, 60.0)).unwrap();
    let v = g.add("value", (-900.0, 600.0)).unwrap();
    let m = g.principled().unwrap().id.clone();
    g.link(&n, &k, "a").unwrap();
    g.link(&k, &m, "roughness").unwrap();
    (g, [n, k, v])
}

#[test]
fn a_group_survives_the_file_with_what_it_does_not_know() {
    let (mut g, [n, k, _]) = graph();
    let id = g.group(&[n.clone(), k.clone(), g.output.clone()]).unwrap();
    let f = g.frame_mut(&id).unwrap();
    assert_eq!(f.nodes, [n, k], "the output stays out");
    (f.name, f.folded) = ("Grain".into(), true);
    f.extra.insert("tint".into(), json!("red"));
    assert_eq!(Graph::of_json(&g.to_json()).unwrap().frames, g.frames);
    g.ungroup(&g.frames[0].nodes.clone());
    assert!(g.frames.is_empty() && g.to_json().get(FRAMES_KEY).is_none(), "a graph without groups is as it was");
}

#[test]
fn a_group_changes_nothing_that_is_drawn() {
    let (mut g, [n, k, _]) = graph();
    let before = shader_program::compile(&g);
    let id = g.group(&[n, k]).unwrap();
    g.frame_mut(&id).unwrap().folded = true;
    assert_eq!(shader_program::compile(&g), before);
}

#[test]
fn a_node_is_in_one_group_and_an_empty_group_goes() {
    let (mut g, [n, k, v]) = graph();
    let a = g.group(&[n.clone(), k.clone()]).unwrap();
    let b = g.group(&[k.clone(), v.clone()]).unwrap();
    assert_eq!((g.frame_of(&n).unwrap().id.clone(), g.frame_of(&k).unwrap().id.clone()), (a.clone(), b.clone()));
    g.join(&[n.clone()], &b);
    assert!(g.frame(&a).is_none() && g.frame(&b).unwrap().nodes.len() == 3);
    g.join(&[n.clone()], "gone");
    assert_eq!(g.frame_of(&n).unwrap().id, b);
    g.delete(&[n, k, v]);
    assert!(g.frames.is_empty());
}

#[test]
fn a_file_with_broken_groups_reads_into_sound_ones() {
    let (g, [n, k, _]) = graph();
    let mut v = g.to_json();
    v[FRAMES_KEY] = json!([
        {"id": "a", "nodes": [n, "gone", 7]}, {"id": "a", "nodes": [k, n], "name": "  two\nlines "},
        {"nodes": []}, "junk", {"id": "x"}, {"nodes": [g.output]}]);
    let g = Graph::of_json(&v).unwrap();
    let got: Vec<_> = g.frames.iter().map(|f| (f.nodes.clone(), f.name.as_str())).collect();
    assert_eq!(got, [(vec![n], ""), (vec![k], "two lines")]);
    assert_ne!(g.frames[0].id, g.frames[1].id);
}

#[test]
fn a_name_is_one_short_line() {
    assert_eq!(clean("  a\tb\n"), "a b");
    assert_eq!(clean(&"é".repeat(200)).chars().count(), NAME_MOST);
}

#[test]
fn a_folded_group_has_a_socket_for_each_wire_through_its_edge() {
    let (mut g, [n, k, v]) = graph();
    g.link(&v, &k, "b").unwrap();
    let id = g.group(std::slice::from_ref(&k)).unwrap();
    g.frame_mut(&id).unwrap().folded = true;
    let f = g.frame(&id).unwrap();
    let card = g.card(f);
    assert_eq!(card.outs, [k.clone()]);
    assert_eq!(card.ins, [(k.clone(), "a".to_string()), (k.clone(), "b".to_string())]);
    let m = g.principled().unwrap().id.clone();
    assert_eq!(layout::wire_start(&g, &k), card.out_at(&k));
    assert_eq!(layout::wire(&g, &n, &k, "a").unwrap().1, card.in_at(&k, "a").unwrap());
    assert_eq!(layout::wire(&g, &k, &m, "roughness").unwrap().0, card.out_at(&k).unwrap());
    assert!(g.shown().all(|n| n.id != k));
}

#[test]
fn a_wire_inside_a_folded_group_is_not_drawn_and_a_loose_end_keeps_a_socket() {
    let (mut g, [n, k, v]) = graph();
    let id = g.group(&[n.clone(), k.clone(), v.clone()]).unwrap();
    g.frame_mut(&id).unwrap().folded = true;
    assert!(layout::wire(&g, &n, &k, "a").is_none());
    let card = g.card(g.frame(&id).unwrap());
    assert_eq!((card.outs, card.ins), (vec![k, v], vec![]));
}

#[test]
fn a_box_takes_every_card_it_touches_and_a_folded_group_whole() {
    let (mut g, [n, k, v]) = graph();
    let mut got = g.in_box((-950.0, 0.0), (-450.0, 100.0));
    got.sort();
    let mut want = vec![k.clone(), n.clone()];
    want.sort();
    assert_eq!(got, want);
    let id = g.group(&[n.clone(), v.clone()]).unwrap();
    g.frame_mut(&id).unwrap().folded = true;
    let (x, y, ..) = g.frame_rect(g.frame(&id).unwrap());
    assert_eq!(g.in_box((x - 5.0, y - 5.0), (x + 5.0, y + 5.0)), [n.clone(), v.clone()]);
    assert_eq!(g.whole_cards(std::slice::from_ref(&v)), [v, n]);
}
