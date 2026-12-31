use super::*;
use crate::viewport::shader_graph::Graph;
use crate::viewport::shader_program;

fn map(v: Value) -> Map<String, Value> {
    v.as_object().unwrap().clone()
}

fn picture(slot: &str) -> Value {
    json!({"slot": slot, "image": "ab".repeat(32), "name": slot, "offset": [2.25, -0.5], "scale": [3.0, 1.0],
        "turn": 7.0, "repeat": "tile", "strength": 0.5})
}

fn reply() -> Value {
    json!({
        "materials": [
            {"name": "Brick", "color": "#ff8040", "roughness": 0.5, "metalness": 1.0, "pictures":
                [picture("baseColor"), picture("metalRough"), picture("normal")]},
            {"name": "Paint", "color": "#3050c8", "roughness": 0.4, "metalness": 0.0},
            {"name": "Unused", "color": "#000000"},
        ],
        "worn": [[1, 0, 0], [0, null], [1, 1]],
    })
}

fn node<'a>(m: &'a Map<String, Value>, id: &str) -> &'a Value {
    m[GRAPH_KEY]["nodes"].as_array().unwrap().iter().find(|n| n["id"] == id).unwrap()
}

#[test]
fn pictures_come_in_as_nodes_that_go_by_the_mesh_coordinates_with_the_files_factors() {
    let looks = Looks::of(&map(reply())).unwrap();
    let brick = &looks.materials[0];
    let into = &node(brick, "bsdf")["in"];
    let tint = node(brick, into["baseColor"].as_str().unwrap());
    assert_eq!(tint["params"], json!({"mode": "multiply", "t": 1.0, "bColor": "#ff8040"}));
    let color = &node(brick, tint["in"]["a"].as_str().unwrap())["params"];
    assert_eq!((&color["use"], &color["projection"]), (&json!("asColor"), &json!("own")));
    assert_eq!((&color["tilesX"], &color["shiftX"], &color["shiftY"]), (&json!(3.0), &json!(0.25), &json!(0.5)));
    assert!((color["turn"].as_f64().unwrap() - (7.0 - TAU)).abs() < 1e-12);
    assert_eq!(color.get("tilesY"), None, "a plain value is not written");

    let half = node(brick, into["roughness"].as_str().unwrap());
    assert_eq!(half["params"], json!({"op": "multiply", "b": 0.5}));
    let split = half["in"]["a"].as_str().unwrap().strip_suffix(":y").unwrap();
    assert_eq!(into["metallic"], json!(format!("{split}:z")), "a factor of one needs no node");
    let normal = into["normal"].as_str().unwrap().strip_suffix(":normal").unwrap();
    assert_eq!(node(brick, normal)["params"]["strength"], 0.5);

    let (program, left_out) = shader_program::compile_report(&Graph::of_material(&json!(brick)));
    assert!(program.carried() && left_out.is_empty(), "{left_out:?}");
    assert_eq!(looks.materials[1].get(GRAPH_KEY), None);
}

#[test]
fn a_material_that_glows_keeps_its_light_apart_from_its_color() {
    let dim = |glow: &str, pictures: Value| {
        entry(&map(json!({"name": "Lamp", "color": "#ffffff", "emissive": 0.25, "glow": glow, "pictures": pictures})))
    };
    let plain = dim("#ff0000", json!([]));
    let light = node(&plain, node(&plain, "bsdf")["in"]["emission"].as_str().unwrap());
    assert_eq!((&light["type"], &light["params"]["color"]), (&json!("rgb"), &json!("#890000")));
    let same = dim("#ffffff", json!([]));
    assert_eq!(same.get(GRAPH_KEY), None, "a body that glows in its own color needs no node");
    assert_eq!(same.get("glow"), None);
    let shown = dim("#ffffff", json!([picture("emission")]));
    let tint = node(&shown, node(&shown, "bsdf")["in"]["emission"].as_str().unwrap());
    assert_eq!((&tint["type"], &tint["params"]["bColor"]), (&json!("blend"), &json!("#898989")));
}

#[test]
fn every_face_wears_what_the_file_put_on_it() {
    let looks = Looks::of(&map(reply())).unwrap();
    let mut d = Doc::new();
    let bodies = [("b1".to_string(), 3), ("b2".to_string(), 2), ("b3".to_string(), 5)];
    looks.put(&mut d, &bodies, "Imported colors");
    let brought: Vec<_> =
        d["materials"].as_array().unwrap().iter().filter(|m| m[GROUP_KEY] == "Imported colors").collect();
    assert_eq!(brought.iter().map(|m| m["name"].as_str().unwrap()).collect::<Vec<_>>(), ["Brick", "Paint"]);
    let id = |i: usize| brought[i]["id"].clone();
    assert_eq!(d[material::ASSIGN_KEY], json!({"b1": id(0), "b3": id(1)}), "b2 has a bare face, b3 other faces");
    assert_eq!(d[material::FACE_KEY], json!({material::face_key("b1", 0): id(1), material::face_key("b2", 0): id(0)}));

    let before = d.clone();
    looks.put(&mut d, &bodies, "Imported colors");
    assert_eq!(d, before, "the same file again shares the materials it brought");
}

#[test]
fn a_reply_that_names_no_material_or_a_missing_one_puts_nothing_on() {
    assert_eq!(Looks::of(&map(json!({"worn": [[0]]}))), None);
    assert_eq!(Looks::of(&map(json!({"materials": [], "worn": [[0]]}))), None);
    let looks = Looks::of(&map(json!({"materials": [{"name": "A"}], "worn": [[1, -4, "x"], 7]}))).unwrap();
    let mut d = Doc::new();
    looks.put(&mut d, &[("b1".into(), 3), ("b2".into(), 1)], "g");
    assert_eq!(d, Doc::new());
}
