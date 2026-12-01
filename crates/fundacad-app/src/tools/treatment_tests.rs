use serde_json::json;

use super::*;

#[test]
fn a_fillet_flips_to_a_chamfer_of_the_same_size_and_keeps_its_edges_and_shared_options() {
    let f = json!({"id": "f2", "type": "fillet", "radius": 3.5, "edges": [1, 2], "tangentEdges": false,
        "profile": 0.5, "continuity": "G3", "sizeType": "chord"});
    let (c, aside) = flip(&f, None).unwrap();
    assert_eq!(c, json!({"id": "f2", "type": "chamfer", "distance": 3.5, "edges": [1, 2], "tangentEdges": false}));
    assert_eq!(aside, json!({"radius": 3.5, "profile": 0.5, "continuity": "G3", "sizeType": "chord"}));
}

#[test]
fn a_tab_back_finds_the_profile_and_continuity_again_with_the_chamfers_size() {
    let f = json!({"id": "f2", "type": "fillet", "radius": 2, "edges": [1], "profile": -0.5, "continuity": "G2"});
    let (c, aside) = flip(&f, None).unwrap();
    let mut c = c;
    c["distance"] = json!(1.25);
    c["chamferType"] = json!("twoDistance");
    c["distance2"] = json!(0.5);
    let (back, chamfer) = flip(&c, Some(&aside)).unwrap();
    assert_eq!(
        back,
        json!({"id": "f2", "type": "fillet", "radius": 1.25, "edges": [1], "profile": -0.5, "continuity": "G2"})
    );
    assert_eq!(chamfer, json!({"distance": 1.25, "chamferType": "twoDistance", "distance2": 0.5}));
    let (again, _) = flip(&back, Some(&chamfer)).unwrap();
    assert_eq!(again["chamferType"], "twoDistance");
    assert_eq!(again["distance"], 1.25);
}

#[test]
fn a_size_bound_to_a_parameter_does_not_flip() {
    let f = json!({"type": "fillet", "radius": "=r1", "edges": [1]});
    assert!(flip(&f, None).unwrap_err().contains("radius"));
    assert!(flip(&json!({"type": "shell"}), None).is_err());
}

#[test]
fn the_one_command_titles_both_tools_and_names_each_size_field() {
    assert_eq!(title("fillet"), Some("tool.family.filletChamfer"));
    assert_eq!(title("chamfer"), Some("tool.family.filletChamfer"));
    assert_eq!(title("shell"), None);
    assert_eq!((size_field("fillet"), size_field("chamfer")), ("radius", "distance"));
    assert_eq!(edge_count(&json!({"edges": [1, 2, 3]})), 3);
    assert_eq!(edge_count(&json!({"edges": {"kind": "edge"}})), 1);
    assert_eq!(edge_count(&json!({})), 0);
}
