//! The colors a 3MF file gives its objects.

use fundacad_geom::import::{blobstore::BlobStore, import_geometry};
use serde_json::{json, Map, Value};

#[path = "support/threemf.rs"]
mod threemf;

fn cube(id: u32, attrs: &str, at: f64, triangle: impl Fn(usize) -> &'static str) -> String {
    let corners = [(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0), (0, 0, 1), (1, 0, 1), (1, 1, 1), (0, 1, 1)];
    let tris = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    let v: String = corners
        .iter()
        .map(|(x, y, z)| format!(r#"<vertex x="{}" y="{}" z="{}"/>"#, at + f64::from(*x) * 9.0, y * 9, z * 9))
        .collect();
    let t: String = tris
        .iter()
        .enumerate()
        .map(|(i, [a, b, c])| format!(r#"<triangle v1="{a}" v2="{b}" v3="{c}" {}/>"#, triangle(i)))
        .collect();
    format!(r#"<object id="{id}" {attrs}><mesh><vertices>{v}</vertices><triangles>{t}</triangles></mesh></object>"#)
}

fn import(name: &str, objects: &str) -> Map<String, Value> {
    let dir = std::env::temp_dir().join(format!("fundacad-3mf-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("part.3mf");
    let model = format!(
        r##"<model xmlns:m="m"><resources>
        <basematerials id="1"><base name="r" displaycolor="#D23B30FF"/><base name="b" displaycolor="#3050c8"/></basematerials>
        <m:colorgroup id="2"><m:color color="#3AA04A"/></m:colorgroup>{objects}</resources></model>"##
    );
    std::fs::write(&path, threemf::repeated_part(model.as_bytes(), 1)).unwrap();
    let got = import_geometry(path.to_str().unwrap(), "3mf", &BlobStore::open(dir.join("blobs")).unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    got
}

#[test]
fn objects_of_several_colors_keep_them_and_their_names() {
    let green_mostly = |i| if i < 9 { r#"pid="2" p1="0""# } else { "" };
    let objects = [
        cube(3, r#"name="Lid" pid="1" pindex="1""#, 0.0, |_| ""),
        cube(4, r#"pid="1" pindex="0""#, 20.0, green_mostly),
        cube(5, r#"name="Plain""#, 40.0, |_| ""),
    ]
    .concat();
    let got = import("several", &objects);
    let names: Vec<&Value> = got["nodes"].as_array().unwrap().iter().map(|n| &n["name"]).collect();
    assert_eq!(names, ["Lid", "Object 2", "Plain"]);
    let parts: Vec<(&Value, &Value, &Value)> =
        got["parts"].as_array().unwrap().iter().map(|p| (&p["node"], &p["faces"], &p["color"])).collect();
    assert_eq!(
        parts,
        [
            (&json!(0), &json!(6), &json!("#3050c8")),
            (&json!(1), &json!(6), &json!("#3aa04a")),
            (&json!(2), &json!(6), &Value::Null)
        ]
    );
}

#[test]
fn one_color_is_the_files_and_none_leaves_the_reply_as_it_was() {
    let two = |attrs: &str| [cube(3, attrs, 0.0, |_| ""), cube(4, attrs, 20.0, |_| "")].concat();
    let one = import("one", &two(r#"pid="1" pindex="0""#));
    assert_eq!((one.get("color"), one.get("nodes")), (Some(&json!("#d23b30")), None));
    let none = import("none", &two(""));
    assert!(["color", "nodes", "parts"].iter().all(|k| !none.contains_key(*k)), "{none:?}");
}

#[test]
fn a_triangle_without_a_group_takes_the_objects_and_names_are_unescaped() {
    let blue_mostly = |i| if i < 9 { r#"p1="1""# } else { "" };
    let objects = [
        cube(3, r#"name="Nut &amp; bolt" pid="1" pindex="0""#, 0.0, blue_mostly),
        cube(4, r#"pid="1" pindex="0""#, 20.0, |_| ""),
    ]
    .concat();
    let got = import("inherited", &objects);
    assert_eq!(got["nodes"][0]["name"], json!("Nut & bolt"));
    assert_eq!((&got["parts"][0]["color"], &got["parts"][1]["color"]), (&json!("#3050c8"), &json!("#d23b30")));
}
