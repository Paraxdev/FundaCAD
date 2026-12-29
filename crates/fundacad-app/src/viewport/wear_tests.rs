use serde_json::json;

use super::*;
use crate::viewport::material::{body_material, finish_of};
use crate::viewport::shader_graph::Graph;
use crate::viewport::shader_program::{compile, MAX_OPS, WEAR_OPS};

fn wear(m: Value) -> Wear {
    Wear::of(m.as_object().unwrap())
}

fn codes(p: &Program) -> Vec<f32> {
    (0..p.ops()).map(|i| p.0[1 + 2 * i][0]).collect()
}

fn doc() -> Doc {
    let mut d = Doc::new();
    d.insert("materials".into(), json!([{"id": "m-a", "name": "A", "color": "#336699", "ownKey": 7}]));
    d
}

fn entry(d: &Doc) -> Value {
    d["materials"][0].clone()
}

#[test]
fn a_material_without_wear_keeps_its_program_to_the_bit() {
    let graph = json!({"nodes": [{"id": "n", "type": "noise", "params": {"scale": 3}},
        {"id": "b", "type": "principled", "in": {"roughness": "n"}},
        {"id": "o", "type": "output", "in": {"surface": "b"}}], "output": "o"});
    let p = compile(&Graph::of_json(&graph).unwrap());
    // Width, break up and colors alone draw nothing.
    let off = json!({"id": "m", "color": "#445566", "wearWidth": 4, "wearBreakup": 1, "wearColor": "#ff0000", "wearAmount": 0});
    assert_eq!(wear(off.clone()).over(p.clone()), p);
    assert!(finish_of(&off).unwrap().graph.is_empty());
    let mut on = off;
    on["surfaceGraph"] = graph;
    assert_eq!(finish_of(&on).unwrap().graph, p);
    on["wearAmount"] = json!(0.4);
    let worn = finish_of(&on).unwrap().graph;
    assert_eq!(worn.0[1..1 + 2 * p.ops()], p.0[1..1 + 2 * p.ops()], "the material's own nodes run first");
    assert_eq!(fundacad_tracer::wear::reach(&worn.0), [4.0, 0.0]);
}

#[test]
fn wear_and_dirt_each_draw_their_own_side() {
    let w = wear(json!({"wearAmount": 0.5, "wearWidth": 2, "wearBreakup": 0}));
    let p = w.over(Program::default());
    assert_eq!(codes(&p), [NEAR, CONST, EDGE, OVER, OVER_FINISH]);
    assert_eq!((p.0[5][3], p.0[6]), (0.5, [2.0, 0.35, 0.0, 0.0]), "half as wide, a round counts by the full width");
    assert_eq!(fundacad_tracer::wear::reach(&p.0), [2.0, 0.0]);
    let w = wear(json!({"dirtAmount": 1, "wearWidth": 2, "wearBreakup": 0.5}));
    let p = w.over(Program::default());
    assert_eq!(codes(&p), [NEAR, NOISE, CONST, SEGMENT, EDGE, OVER]);
    assert_eq!(fundacad_tracer::wear::reach(&p.0), [0.0, 4.0]);
}

#[test]
fn the_longest_graph_still_leaves_room_for_wear_and_dirt() {
    let mut rows = vec![[0.0; 4]; 1 + 2 * MAX_OPS];
    rows[0][0] = MAX_OPS as f32;
    rows[1][0] = AT;
    let full = Program(rows.into(), Default::default(), None);
    let p = wear(json!({"wearAmount": 1, "dirtAmount": 1})).over(full);
    assert_eq!((p.ops(), p.0.len()), (MAX_OPS + WEAR_OPS, 1 + 2 * (MAX_OPS + WEAR_OPS)));
    assert_eq!(codes(&p)[p.ops() - 1], OVER);
    assert!(codes(&p)[MAX_OPS..].contains(&AT), "the wear's own noise leaves the place of the last pattern");
}

#[test]
fn sliders_and_colors_write_their_keys_and_leave_at_their_defaults() {
    let mut d = doc();
    for s in Slide::ALL {
        let (lo, hi) = s.range();
        set(&mut d, "m-a", s, hi + 3.0).unwrap();
        assert_eq!(s.of(&wear(entry(&d))), hi, "{s:?}");
        set(&mut d, "m-a", s, lo - 3.0).unwrap();
        assert_eq!(s.of(&wear(entry(&d))), lo, "{s:?}");
    }
    set(&mut d, "m-a", Slide::Width, 1.236).unwrap();
    assert_eq!(entry(&d)["wearWidth"], json!(1.24));
    set_tone(&mut d, "m-a", Tone::Under, 0x00ab12).unwrap();
    set_tone(&mut d, "m-a", Tone::Dirt, 0x010203).unwrap();
    assert_eq!((entry(&d)["wearColor"].clone(), entry(&d)["dirtColor"].clone()), (json!("#00ab12"), json!("#010203")));
    for s in Slide::ALL {
        set(&mut d, "m-a", s, s.default()).unwrap();
    }
    for t in [Tone::Under, Tone::Dirt] {
        set_tone(&mut d, "m-a", t, t.default()).unwrap();
    }
    assert_eq!(entry(&d), doc()["materials"][0]);
    assert!(set(&mut d, "gone", Slide::Amount, 1.0).is_err());
    assert_eq!(body_material(&d, "body1"), None);
}
