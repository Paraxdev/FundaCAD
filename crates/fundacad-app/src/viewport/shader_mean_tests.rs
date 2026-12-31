use super::{driven, ramp_at, Driven, EMISSION, GLOW, TRANSMISSION};
use crate::viewport::material::{finish_of, is_shiny};
use crate::viewport::trace::feed::page_material;
use serde_json::json;

fn dressed(mut m: serde_json::Value, nodes: serde_json::Value, links: serde_json::Value) -> serde_json::Value {
    let mut all = nodes.as_array().unwrap().clone();
    all.push(json!({"id": "bsdf", "type": "principled", "in": links}));
    all.push(json!({"id": "out", "type": "output", "in": {"surface": "bsdf"}}));
    m["surfaceGraph"] = json!({"nodes": all, "output": "out"});
    m
}

#[test]
fn a_program_that_drives_nothing_more_has_no_means() {
    let plain = [[2.0, 0.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0], [2.0; 4], [21.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 0.0]];
    assert_eq!(driven(&plain), Driven::default());
    assert_eq!(driven(&[]), Driven::default());
}

#[test]
fn a_ramp_holds_its_ends_and_blends_between_its_stops() {
    let stops = [(0.25, [0.0, 1.0, 0.0, 1.0]), (0.75, [1.0, 0.0, 0.5, 1.0])];
    assert_eq!(ramp_at(&stops, 0.1), [0.0, 1.0, 0.0, 1.0]);
    assert_eq!(ramp_at(&stops, 0.5), [0.5, 0.5, 0.25, 1.0]);
    assert_eq!(ramp_at(&stops, 0.9), [1.0, 0.0, 0.5, 1.0]);
}

#[test]
fn a_noise_that_drives_glass_makes_the_body_glass_and_a_known_zero_does_not() {
    let steel = json!({"id": "mean-a", "color": "#8f959b", "roughness": 0.3});
    let nodes = json!([{"id": "n", "type": "noise"}, {"id": "z", "type": "value", "params": {"value": 0.0}}]);
    let f = finish_of(&dressed(steel.clone(), nodes.clone(), json!({"transmission": "n"}))).unwrap();
    let t = f.averaged().transmission_weight;
    assert!((t - 0.5).abs() < 0.05, "{t}");
    assert_eq!(f.transmission_weight, 0.0, "the panel still reads the material's own value");
    assert_eq!(page_material(Some(&f)).transmission, Some(t));
    let mut off = dressed(steel, nodes, json!({"transmission": "z"}));
    off["id"] = json!("mean-b");
    let off = finish_of(&off).unwrap();
    assert_eq!(off.graph.1.mean(TRANSMISSION), Some([0.0; 3]));
    assert_eq!(page_material(Some(&off)).transmission, None);
}

#[test]
fn a_coat_that_only_a_graph_brings_keeps_its_color_and_index() {
    let paint = json!({"id": "mean-e", "color": "#8f959b", "clearcoatIor": 2.0, "clearcoatColor": "#ff0000",
        "clearcoatRoughness": 0.3});
    let f = finish_of(&dressed(paint, json!([{"id": "n", "type": "noise"}]), json!({"coat": "n"}))).unwrap();
    let m = page_material(Some(&f));
    assert!(m.clearcoat.is_some_and(|c| (c - 0.5).abs() < 0.05), "{:?}", m.clearcoat);
    assert_eq!((m.clearcoat_ior, m.clearcoat_color), (Some(2.0), Some([1.0, 0.0, 0.0])));
    assert_eq!(m.clearcoat_roughness, Some(0.3));
}

#[test]
fn a_value_lights_in_the_base_color_and_a_color_in_its_own() {
    let red = json!({"id": "mean-c", "color": "#ff0000"});
    let nodes = json!([
        {"id": "v", "type": "value", "params": {"value": 0.5}},
        {"id": "c", "type": "rgb", "params": {"color": "#00ff00"}}
    ]);
    let f = finish_of(&dressed(red.clone(), nodes.clone(), json!({"emission": "v"}))).unwrap();
    let m = page_material(Some(&f));
    assert_eq!((m.emissive, m.emissive_intensity), (Some([1.0, 0.0, 0.0]), Some(2.0)));
    assert_eq!(f.graph.1.mean(EMISSION), Some([2.0; 3]));
    let mut green = dressed(red, nodes, json!({"emission": "c"}));
    green["id"] = json!("mean-d");
    let f = finish_of(&green).unwrap();
    let m = page_material(Some(&f));
    assert_eq!((m.emissive, m.emissive_intensity), (Some([0.0, 4.0, 0.0]), Some(1.0)));
    assert_eq!(f.graph.1.mean(GLOW), Some([0.0, 4.0, 0.0]));
}

#[test]
fn a_body_that_only_its_graph_makes_glow_blooms() {
    let nodes = json!([{"id": "v", "type": "value", "params": {"value": 0.5}}]);
    let matte = json!({"id": "mean-f", "color": "#ff0000", "roughness": 0.55});
    assert!(!is_shiny(&finish_of(&matte).unwrap()));
    assert!(is_shiny(&finish_of(&dressed(matte, nodes, json!({"emission": "v"}))).unwrap()));
}
