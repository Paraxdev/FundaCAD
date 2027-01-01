//! The colors, places and sizes a 3MF file gives its objects.

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch};
use fundacad_geom::import::{blobstore::BlobStore, import_geometry};
use fundacad_geom::kernel;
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
    import_model(name, "", objects, "", |got| got.unwrap())
}

/// Hands the reply over while the blobs it names are still there.
fn import_model<T>(
    name: &str,
    attrs: &str,
    objects: &str,
    build: &str,
    then: impl FnOnce(Result<Map<String, Value>, String>) -> T,
) -> T {
    let dir = std::env::temp_dir().join(format!("fundacad-3mf-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("part.3mf");
    let model = format!(
        r##"<model xmlns:m="m" {attrs}><resources>
        <basematerials id="1"><base name="r" displaycolor="#D23B30FF"/><base name="b" displaycolor="#3050c8"/></basematerials>
        <m:colorgroup id="2"><m:color color="#3AA04A"/></m:colorgroup>{objects}</resources>{build}</model>"##
    );
    std::fs::write(&path, threemf::repeated_part(model.as_bytes(), 1)).unwrap();
    let store = BlobStore::open(dir.join("blobs")).unwrap();
    let got = then(import_geometry(path.to_str().unwrap(), "3mf", &store));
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

/// Name, box and volume of every body the file builds.
fn bodies(name: &str, attrs: &str, objects: &str, build: &str) -> Vec<(String, [f64; 6], f64)> {
    let dir = std::env::temp_dir().join(format!("fundacad-3mf-{}-{name}", std::process::id()));
    import_model(name, attrs, objects, build, |got| {
        let mut f = got.unwrap();
        f.remove("faces");
        f.extend(
            [("id", json!("f1")), ("type", json!("import")), ("format", json!("3mf"))].map(|(k, v)| (k.into(), v)),
        );
        let doc = json!({"version": 6, "parameters": {}, "features": [f]});
        let typed: CadDocument = serde_json::from_value(doc.clone()).unwrap();
        std::env::set_var("FUNDACAD_BLOB_DIR", dir.join("blobs"));
        let r = builder::rebuild(&typed, &doc, &NoWatch).unwrap_or_else(|_| panic!("cancelled"));
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        let round = |v: f64| (v * 1e3).round() / 1e3;
        let one = |b: &builder::BuiltBody| {
            (b.name.clone(), kernel::bbox(&b.shape).unwrap().map(round), round(kernel::volume(&b.shape)))
        };
        r.bodies.iter().map(one).collect()
    })
}

// One test, the blob folder is the whole process's.
#[test]
fn objects_are_built_where_and_as_large_as_the_file_says() {
    let cube_at = |id, attrs: &str, at| cube(id, attrs, at, |_| "");
    let sides = |b: &[(String, [f64; 6], f64)]| b.iter().map(|b| (b.1, b.2)).collect::<Vec<_>>();

    let inches = bodies("inch", r#"unit="inch""#, &cube_at(3, "", 1.0), "");
    assert_eq!(inches[0].1, [25.4, 0.0, 0.0, 254.0, 228.6, 228.6]);
    assert!((inches[0].2 - 228.6_f64.powi(3)).abs() < 1.0, "{inches:?}");

    let shouted = bodies("shouted", r#"unit="Inch""#, &cube_at(3, "", 1.0), "");
    assert_eq!(shouted[0].1, inches[0].1);

    let twice = r#"<build><item objectid="3"/><item objectid="3" transform="1 0 0 0 1 0 0 0 1 50 0 7"/></build>"#;
    let two = bodies("twice", "", &[cube_at(3, r#"name="Peg""#, 0.0), cube_at(4, "", 500.0)].concat(), twice);
    assert_eq!(
        sides(&two),
        [([0.0, 0.0, 0.0, 9.0, 9.0, 9.0], 729.0), ([50.0, 0.0, 7.0, 59.0, 9.0, 16.0], 729.0)],
        "an object no item builds is left out"
    );

    // The turn is about Z, so x' = -y and y' = x, then the item mirrors X and moves in centimetres.
    let group = [
        cube_at(3, r#"name="Peg""#, 1.0),
        cube_at(4, r#"pid="1" pindex="1""#, 0.0),
        r#"<object id="5" name="Rack"><components><component objectid="3" transform="0 1 0 -1 0 0 0 0 1 0 0 2"/>
        <component objectid="4" transform="1 0 0 0 1 0 0 0 1 0 20 0"/></components></object>"#
            .to_owned(),
    ]
    .concat();
    let build = r#"<build><item objectid="5" transform="-1 0 0 0 1 0 0 0 1 100 0 0"/></build>"#;
    let rack = bodies("rack", r#"unit="centimeter""#, &group, build);
    assert_eq!(
        rack,
        [
            ("Peg".to_owned(), [1000.0, 10.0, 20.0, 1090.0, 100.0, 110.0], 729_000.0),
            ("Rack".to_owned(), [910.0, 200.0, 0.0, 1000.0, 290.0, 90.0], 729_000.0)
        ]
    );
}

#[test]
fn a_file_that_places_its_objects_wrong_says_so() {
    let one = |build: &str, attrs: &str, extra: &str| {
        let objects = cube(3, "", 0.0, |_| "") + extra;
        import_model("wrong", attrs, &objects, build, |got| got.unwrap_err())
    };
    let ring = r#"<object id="7"><components><component objectid="7"/><component objectid="3"/></components></object>"#;
    let e = one(r#"<build><item objectid="7"/></build>"#, "", ring);
    assert!(e.contains("nested too deep"), "{e}");
    let e = one(r#"<build><item objectid="3" transform="1 0 0"/></build>"#, "", "");
    assert!(e.contains("transform"), "{e}");
    let e = one("", r#"unit="furlong""#, "");
    assert!(e.contains("furlong"), "{e}");
}
