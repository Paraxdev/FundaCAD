//! STEP import against the Python engine's reading of tests/fixtures/asm_*.step
//! (tests/step/gen.py on the legacy branch), and STEP export read back through the same reader.

use fundacad_geom::export::{step, ExportBody};
use fundacad_geom::import::{self, blobstore::BlobStore};
use fundacad_geom::kernel::{self, Kind};
use fundacad_isolated_test::isolated_test as test;
use opencascade::primitives::Shape;
use opencascade::xcaf;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fundacad-step-io-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn hex(c: Option<[u8; 3]>) -> Value {
    c.map_or(Value::Null, |c| json!(format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])))
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

#[test]
fn step_import_matches_python() {
    let oracle: Value =
        serde_json::from_str(&std::fs::read_to_string(root().join("tests/step/oracle.json")).unwrap()).unwrap();
    let store = BlobStore::open(scratch("blobs")).unwrap();
    let mut failures = Vec::new();
    for (name, want) in oracle.as_object().unwrap() {
        let path = root().join(format!("../../tests/fixtures/{name}.step"));
        let mut fail = |what: String| failures.push(format!("{name}: {what}"));
        let asm = xcaf::read_step_assembly(&path).unwrap();
        if json!(asm.is_assembly) != want["isAssembly"] {
            fail(format!("isAssembly {}", asm.is_assembly));
        }
        if json!(asm.roots.len()) != want["roots"] {
            fail(format!("roots {}", asm.roots.len()));
        }
        let leaves = want["leaves"].as_array().unwrap();
        if asm.leaves.len() != leaves.len() {
            fail(format!("{} leaves, want {}", asm.leaves.len(), leaves.len()));
        }
        for (i, (got, w)) in asm.leaves.iter().zip(leaves).enumerate() {
            if json!(got.node) != w["node"] {
                fail(format!("leaf {i} node {}", got.node));
            }
            if json!(kernel::count(&got.shape, Kind::Face)) != w["faces"]
                || json!(kernel::count(&got.shape, Kind::Solid)) != w["solids"]
            {
                fail(format!("leaf {i} topology"));
            }
            let vol = kernel::volume(&got.shape);
            if !close(vol, w["volume"].as_f64().unwrap(), 1e-6 * vol.abs().max(1.0)) {
                fail(format!("leaf {i} volume {vol} want {}", w["volume"]));
            }
            let bb = kernel::bbox(&got.shape).unwrap();
            for (k, v) in w["bbox"].as_array().unwrap().iter().enumerate() {
                if !close(bb[k], v.as_f64().unwrap(), 1e-3) {
                    fail(format!("leaf {i} bbox {bb:?} want {}", w["bbox"]));
                    break;
                }
            }
            let faces =
                got.face_colors.as_ref().map_or(Value::Null, |c| Value::Array(c.iter().map(|&x| hex(x)).collect()));
            if faces != w["faceColors"] {
                fail(format!("leaf {i} face colours {faces}"));
            }
            if hex(got.solid_color) != w["solidColor"] {
                fail(format!("leaf {i} solid colour {}", hex(got.solid_color)));
            }
        }
        for (i, (got, w)) in asm.nodes.iter().zip(want["nodes"].as_array().unwrap()).enumerate() {
            if hex(got.color) != w["color"] || json!(got.parent) != w["parent"] {
                fail(format!("node {i} colour or parent"));
            }
        }

        let mut reply = import::import_geometry(path.to_str().unwrap(), "step", &store).unwrap();
        let geom = reply.remove("geom").unwrap();
        if Value::Object(reply.clone()) != want["reply"] {
            fail(format!("reply {}\nwant  {}", Value::Object(reply), want["reply"]));
        }
        let bytes = store.get_bytes(geom.as_str().unwrap()).expect("the blob is stored");
        let back = xcaf::from_bin(&bytes).unwrap();
        if json!(kernel::count(&back, Kind::Face)) != want["reply"]["faces"] {
            fail("the blob reads back with another face count".into());
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn import_refuses_what_it_cannot_read() {
    let store = BlobStore::open(scratch("refuse")).unwrap();
    let dir = scratch("refuse-files");
    let junk = dir.join("junk.step");
    std::fs::write(&junk, "not a step file").unwrap();
    assert_eq!(
        import::import_geometry(junk.to_str().unwrap(), "step", &store).unwrap_err(),
        "could not read the STEP file (it may be truncated or not STEP)"
    );
    assert_eq!(
        import::import_geometry(junk.to_str().unwrap(), "dwg", &store).unwrap_err(),
        "unsupported import format: dwg"
    );
}

#[test]
fn brep_import_stores_a_readable_blob() {
    let store = BlobStore::open(scratch("brep")).unwrap();
    let path = root().join("tests/mesh_oracle/box_minus_cylinder.brep");
    let reply = import::import_geometry(path.to_str().unwrap(), "brep", &store).unwrap();
    assert_eq!(reply.keys().collect::<Vec<_>>(), ["geom", "solid", "faces", "name"]);
    assert_eq!(reply["solid"], true);
    assert_eq!(reply["faces"], 7);
    assert_eq!(reply["name"], "box_minus_cylinder");
    let shape = xcaf::from_bin(&store.get_bytes(reply["geom"].as_str().unwrap()).unwrap()).unwrap();
    let want = 4000.0 - std::f64::consts::PI * 9.0 * 10.0;
    assert!(close(kernel::volume(&shape), want, 1e-3));
}

fn body<'a>(id: &'a str, name: &'a str, shape: &'a Shape, node_ref: Option<&'a str>) -> ExportBody<'a> {
    ExportBody { id, name, shape, node_ref, mesh_passes: &[], scan: false }
}

#[test]
fn step_export_keeps_names_colours_and_placement() {
    let dir = scratch("export");
    let a = kernel::make_box(10.0, 10.0, 10.0).unwrap();
    let b = kernel::translated(&kernel::make_sphere(5.0).unwrap(), [30.0, 0.0, 0.0]).unwrap();

    let path = dir.join("single.step");
    let doc = json!({"features": []});
    let bodies = [body("body1", "Bracket (left)", &a, None)];
    step::write_tree(&step::build_export_tree(&doc, &bodies, "single").unwrap(), &path).unwrap();
    let back = xcaf::read_step_assembly(&path).unwrap();
    assert_eq!(back.nodes.len(), 1);
    assert_eq!(back.nodes[0].name, "Bracket (left)");
    assert!(close(kernel::volume(&back.leaves[0].shape), 1000.0, 1e-6));

    let path = dir.join("flat.step");
    let bodies = [body("body1", "Cube", &a, None), body("body2", "", &b, None)];
    step::write_tree(&step::build_export_tree(&doc, &bodies, "flat").unwrap(), &path).unwrap();
    let back = xcaf::read_step_assembly(&path).unwrap();
    let names: Vec<&str> = back.nodes.iter().map(|n| n.name.as_str()).collect();
    assert_eq!(names, ["flat", "Cube", "body2"]);
    assert_eq!(back.leaves.len(), 2);
    let bb = kernel::bbox(&back.leaves[1].shape).unwrap();
    assert!(close(bb[0], 25.0, 1e-3) && close(bb[3], 35.0, 1e-3), "{bb:?}");

    let path = dir.join("asm.step");
    let doc = json!({"features": [{"id": "imp", "type": "import", "nodes": [
        {"name": "Top", "parent": null},
        {"name": "Red Part", "parent": 0, "color": "#e51919"},
        {"name": "Plain", "parent": 0},
    ]}]});
    let c = kernel::make_box(2.0, 2.0, 2.0).unwrap();
    // one TShape is one STEP product, so a shape shared by two bodies would share a name
    let d = kernel::make_box(2.0, 2.0, 2.0).unwrap();
    let bodies = [
        body("b1", "Red Part", &a, Some("imp/1")),
        body("b2", "Plain 1", &b, Some("imp/2")),
        body("b3", "Plain 2", &c, Some("imp/2")),
        body("b4", "Loose", &d, Some("nowhere/0")),
    ];
    step::write_tree(&step::build_export_tree(&doc, &bodies, "asm").unwrap(), &path).unwrap();
    let back = xcaf::read_step_assembly(&path).unwrap();
    let names: Vec<(&str, Option<usize>, Value)> =
        back.nodes.iter().map(|n| (n.name.as_str(), n.parent, hex(n.color))).collect();
    assert_eq!(
        names,
        [
            ("asm", None, Value::Null),
            ("Top", Some(0), Value::Null),
            ("Red Part", Some(1), json!("#e51919")),
            ("Plain", Some(1), Value::Null),
            ("Plain 1", Some(3), Value::Null),
            ("Plain 2", Some(3), Value::Null),
            ("Loose", Some(0), Value::Null),
        ]
    );
    assert_eq!(back.leaves.len(), 4);

    let path = dir.join("one.step");
    step::write_body(&doc, &bodies[0], &path).unwrap();
    let back = xcaf::read_step_assembly(&path).unwrap();
    let one: Vec<(&str, Value)> = back.nodes.iter().map(|n| (n.name.as_str(), hex(n.color))).collect();
    assert_eq!(one, [("Red Part", json!("#e51919"))], "a body alone keeps its name and color, not its assembly");
}

fn replace_all(hay: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < hay.len() {
        if hay[i..].starts_with(from) {
            out.extend_from_slice(to);
            i += from.len();
        } else {
            out.push(hay[i]);
            i += 1;
        }
    }
    out
}

#[test]
fn step_names_in_a_local_code_page_read_as_written() {
    let dir = scratch("codepage");
    let a = kernel::make_box(10.0, 10.0, 10.0).unwrap();
    let path = dir.join("named.step");
    let doc = json!({"features": []});
    step::write_tree(
        &step::build_export_tree(&doc, &[body("body1", "NAMEHOLDER", &a, None)], "single").unwrap(),
        &path,
    )
    .unwrap();
    let written = std::fs::read(&path).unwrap();
    // The Ender-3 export's raw GBK bytes for a 4040 profile with 4 countersunk holes.
    let gbk: &[u8] = b"4040 profile\xa3\xac4\xb8\xf6\xb3\xc1\xcd\xb7\xbf\xd7";
    std::fs::write(&path, replace_all(&written, b"NAMEHOLDER", gbk)).unwrap();
    let back = xcaf::read_step_assembly(&path).unwrap();
    assert_eq!(back.nodes[0].name, "4040 profile\u{ff0c}4\u{4e2a}\u{6c89}\u{5934}\u{5b54}");

    // Escaped and UTF-8 names are untouched.
    let path = dir.join("escaped.step");
    std::fs::write(&path, replace_all(&written, b"NAMEHOLDER", br"M3\X2\00D7\X0\18")).unwrap();
    assert_eq!(xcaf::read_step_assembly(&path).unwrap().nodes[0].name, "M3\u{d7}18");
    let path = dir.join("utf8.step");
    std::fs::write(&path, replace_all(&written, b"NAMEHOLDER", "Gr\u{f6}\u{df}e".as_bytes())).unwrap();
    assert_eq!(xcaf::read_step_assembly(&path).unwrap().nodes[0].name, "Gr\u{f6}\u{df}e");
}

const YELLOW_FACE: &str = "#90001 = MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',(#90002),#CONTEXT);
#90002 = STYLED_ITEM('color',(#90003),#PAINTED);
#90003 = PRESENTATION_STYLE_ASSIGNMENT((#90004));
#90004 = SURFACE_STYLE_USAGE(.BOTH.,#90005);
#90005 = SURFACE_SIDE_STYLE('',(#90006));
#90006 = SURFACE_STYLE_FILL_AREA(#90007);
#90007 = FILL_AREA_STYLE('',(#90008));
#90008 = FILL_AREA_STYLE_COLOUR('',#90009);
#90009 = COLOUR_RGB('',1.,1.,0.);
";

fn id_of(data: &str, entity: &str) -> String {
    let line = data.lines().find(|l| l.contains(&format!(" = {entity}("))).unwrap();
    line[1..].split(' ').next().unwrap().to_owned()
}

/// Mirrored as that moves the faces themselves, a box with a placement is written as an assembly.
fn placed_box(at: f64) -> Shape {
    kernel::mirrored(&kernel::make_box(10.0, 20.0, 5.0).unwrap(), [at, 7.0, 3.0], [1.0, 2.0, 0.0]).unwrap()
}

fn paint_first_face(path: &Path) {
    let text = std::fs::read_to_string(path).unwrap();
    let context = text.split("SHAPE_REPRESENTATION('").nth(1).unwrap();
    let context = context.split(");").next().unwrap().rsplit('#').next().unwrap();
    let paint = YELLOW_FACE.replace("CONTEXT", context).replace("PAINTED", &id_of(&text, "ADVANCED_FACE"));
    let (body, _) = text.rsplit_once("ENDSEC;").unwrap();
    std::fs::write(path, format!("{body}{paint}ENDSEC;\nEND-ISO-10303-21;\n")).unwrap();
}

#[test]
fn a_lone_step_part_keeps_its_painted_faces() {
    let dir = scratch("painted");
    let store = BlobStore::open(dir.join("blobs")).unwrap();
    let path = dir.join("plate.step");
    let mut w = xcaf::StepWriter::new().unwrap();
    w.add(&placed_box(40.0), None, Some("Bracket"), None).unwrap();
    w.write(None, &path).unwrap();
    drop(w);
    paint_first_face(&path);
    let reply = import::import_geometry(path.to_str().unwrap(), "step", &store).unwrap();
    assert_eq!(reply["nodes"], json!([{"name": "plate", "parent": null}]), "a one body file is named by the import");
    let colors = fundacad_core::face_colors::decode_value(Some(&reply["parts"][0]["faceColors"]), 6);
    assert_eq!(colors.iter().flatten().collect::<Vec<_>>(), ["#ffff00"], "{colors:?}");
}

#[test]
fn a_painted_step_part_keeps_the_surface_beside_its_solid() {
    let dir = scratch("painted-loose");
    let store = BlobStore::open(dir.join("blobs")).unwrap();
    let path = dir.join("plate.step");
    let sheet = kernel::subshapes(&placed_box(90.0), Kind::Face).swap_remove(0);
    let mut w = xcaf::StepWriter::new().unwrap();
    w.add(&kernel::compound([&placed_box(40.0), &sheet]), None, Some("Bracket"), None).unwrap();
    w.write(None, &path).unwrap();
    drop(w);
    paint_first_face(&path);
    let asm = xcaf::read_step_assembly(&path).unwrap();
    assert!(!asm.is_assembly && asm.nodes.len() == 1, "the file holds one plain part");
    let reply = import::import_geometry(path.to_str().unwrap(), "step", &store).unwrap();
    let parts: Vec<(&Value, &Value)> =
        reply["parts"].as_array().unwrap().iter().map(|p| (&p["node"], &p["faces"])).collect();
    assert_eq!(parts, [(&json!(0), &json!(6)), (&json!(0), &json!(1))]);
    let colors = fundacad_core::face_colors::decode_value(Some(&reply["parts"][0]["faceColors"]), 6);
    assert_eq!(colors.iter().flatten().collect::<Vec<_>>(), ["#ffff00"], "{colors:?}");
}

#[test]
fn step_parts_side_by_side_keep_their_own_names_and_colors() {
    let dir = scratch("side-by-side");
    let store = BlobStore::open(dir.join("blobs")).unwrap();
    let path = dir.join("pair.step");
    let mut w = xcaf::StepWriter::new().unwrap();
    w.add(&placed_box(0.0), None, Some("Lid"), Some([1.0, 0.0, 0.0])).unwrap();
    w.add(&placed_box(60.0), None, Some("Cup"), Some([0.0, 0.0, 1.0])).unwrap();
    w.write(None, &path).unwrap();
    drop(w);
    let reply = import::import_geometry(path.to_str().unwrap(), "step", &store).unwrap();
    let nodes: Vec<(&Value, &Value)> =
        reply["nodes"].as_array().unwrap().iter().map(|n| (&n["name"], &n["color"])).collect();
    assert_eq!(nodes, [(&json!("Lid"), &json!("#ff0000")), (&json!("Cup"), &json!("#0000ff"))]);
    let parts: Vec<&Value> = reply["parts"].as_array().unwrap().iter().map(|p| &p["node"]).collect();
    assert_eq!(parts, [0, 1]);
}
