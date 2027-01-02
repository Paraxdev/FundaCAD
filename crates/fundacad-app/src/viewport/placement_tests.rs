use glam::Quat;
use serde_json::json;

use super::*;
use crate::viewport::material_library::shipped;
use crate::viewport::shader_graph::GRAPH_KEY;

fn graph(nodes: serde_json::Value) -> Graph {
    Graph::of_json(&json!({ "nodes": nodes, "output": "out" })).unwrap()
}

fn node<'a>(g: &'a Graph, p: &Placement) -> Option<&'a Node> {
    match p {
        Placement::Node(id) => g.node(id),
        _ => None,
    }
}

#[test]
fn every_shipped_pattern_takes_a_size_and_a_turn_and_still_draws() {
    let mut free = 0;
    for m in shipped().iter().filter(|m| m.get(GRAPH_KEY).is_some()) {
        let g = Graph::of_material(m);
        if of(&g) != Some(Placement::Free) {
            continue;
        }
        free += 1;
        let name = &m["name"];
        let sized = with(&g, Row::Size, 2.5).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let turned = with(&sized, Row::Turn, 45.0).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(turned.nodes.len(), g.nodes.len() + 2, "{name}: one Mapping and its Position, put in once");
        assert_eq!(report(&turned).undrawn, report(&g).undrawn, "{name}");
        let at = of(&turned).unwrap();
        let n = node(&turned, &at).unwrap_or_else(|| panic!("{name}: {at:?}"));
        assert_eq!(Row::Size.of(Some(n)), Some(2.5), "{name}");
        assert!((Row::Turn.of(Some(n)).unwrap() - 45.0).abs() < 0.05, "{name}");
        let read = Graph::of_json(&turned.to_json()).unwrap();
        assert_eq!(of(&read), Some(at), "{name}: the file reads back the same");
    }
    assert!(free > 100, "{free}");
}

#[test]
fn a_mapping_made_in_the_node_editor_is_the_one_the_rows_write() {
    let g = graph(json!([
        { "id": "out", "type": "output", "in": { "surface": "bsdf" } },
        { "id": "bsdf", "type": "principled", "in": { "roughness": "noise" } },
        { "id": "noise", "type": "noise", "in": { "position": "own" } },
        { "id": "own", "type": "mapping", "params": { "scaleX": 2, "turnY": -0.5 } }
    ]));
    let at = of(&g).unwrap();
    assert_eq!(at, Placement::Node("own".into()));
    let n = node(&g, &at);
    assert_eq!(Row::Size.of(n), None, "the three scales differ");
    assert!((Row::Tilt.of(n).unwrap() - 0.5f32.to_degrees()).abs() < 0.01);
    let next = with(&g, Row::MoveY, 12.5).unwrap();
    assert_eq!(next.nodes.len(), g.nodes.len());
    let own = next.node("own").unwrap();
    assert_eq!((&own.params["moveY"], &own.params["scaleX"]), (&json!(12.5), &json!(2)));
    let even = with(&next, Row::Size, 400.0).unwrap();
    assert_eq!(Row::Size.of(even.node("own")), Some(Row::Size.range().1), "held to what the node takes");
}

#[test]
fn a_material_without_a_pattern_or_with_a_pattern_placed_by_other_nodes_has_nothing_to_set() {
    assert_eq!(of(&Graph::implicit()), None);
    let loose = graph(json!([
        { "id": "out", "type": "output", "in": { "surface": "bsdf" } },
        { "id": "bsdf", "type": "principled" },
        { "id": "noise", "type": "noise" }
    ]));
    assert_eq!(of(&loose), None, "a pattern that feeds nothing is not on the part");
    let wired = graph(json!([
        { "id": "out", "type": "output", "in": { "surface": "bsdf" } },
        { "id": "bsdf", "type": "principled", "in": { "roughness": "noise" } },
        { "id": "noise", "type": "noise", "in": { "position": "sum" } },
        { "id": "sum", "type": "vectormath" }
    ]));
    assert_eq!(of(&wired), Some(Placement::Wired));
    assert!(matches!(with(&wired, Row::Size, 2.0), Err(Refused::Other(_))));
}

#[test]
fn the_grain_runs_along_the_first_axis_of_the_frame_it_is_given() {
    let frame = Mat3::from_quat(Quat::from_euler(EulerRot::ZYX, 0.8, -0.5, 0.3));
    let sides = Vec3::new(10.0, 60.0, 30.0);
    for (kind, params) in [
        ("noise", json!({})),
        ("brushed", json!({ "angle": 0.6 })),
        ("wave", json!({ "profile": "rings", "angle": 1.2 })),
        ("wave", json!({ "angle": 0.4 })),
        ("wood", json!({ "axis": "alongY" })),
        ("solidwood", json!({})),
        ("solidwood", json!({ "grain": "nextSide" })),
        ("picture", json!({})),
    ] {
        let g = graph(json!([
            { "id": "out", "type": "output", "in": { "surface": "bsdf" } },
            { "id": "bsdf", "type": "principled", "in": { "roughness": "p" } },
            { "id": "p", "type": kind, "params": params }
        ]));
        for f in [frame, Mat3::from_quat(Quat::from_rotation_arc(Vec3::X, Vec3::Z))] {
            let laid = along(&g, f, sides).unwrap();
            assert!(runs(&laid, sides).dot(f.x_axis) > 0.9999, "{kind}: {}", runs(&laid, sides));
            let again = along(&laid, Mat3::IDENTITY, sides).unwrap();
            assert_eq!(again.nodes.len(), laid.nodes.len());
            assert!(runs(&again, sides).dot(Vec3::X) > 0.9999, "{kind} back on X");
        }
    }
}

/// What grain.wgsl's g_side_of picks.
fn drawn_side(half: Vec3, thin: bool) -> usize {
    let h = if thin { -half } else { half } * Vec3::new(1.0, 1.0, 1.02);
    if h.x >= h.y {
        if h.z > h.x {
            2
        } else {
            0
        }
    } else if h.z > h.y {
        2
    } else {
        1
    }
}

#[test]
fn a_wood_laid_by_the_sides_of_its_body_runs_as_it_is_drawn_also_on_a_cube() {
    let wood = |grain: &str| {
        graph(json!([
            { "id": "out", "type": "output", "in": { "surface": "bsdf" } },
            { "id": "bsdf", "type": "principled", "in": { "roughness": "p" } },
            { "id": "p", "type": "solidwood", "params": { "grain": grain } }
        ]))
    };
    assert_eq!(runs(&wood("nextSide"), Vec3::new(51.0, 51.0, 50.0)), Vec3::Y);
    let lengths = [10.0, 10.1, 30.0];
    for (x, y, z) in lengths.iter().flat_map(|x| lengths.iter().flat_map(move |y| lengths.map(|z| (*x, *y, z)))) {
        let sides = Vec3::new(x, y, z);
        let longest = drawn_side(sides * 0.5, false);
        let next = 3 - longest - drawn_side(sides * 0.5, true);
        assert_eq!(runs(&wood("longestSide"), sides), Vec3::AXES[longest], "{sides}");
        assert_eq!(runs(&wood("nextSide"), sides), Vec3::AXES[next], "{sides}");
    }
}
