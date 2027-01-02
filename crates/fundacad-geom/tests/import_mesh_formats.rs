//! PLY, OFF, AMF and text glTF imports, fixtures written here: a 10 mm cube
//! and two named coloured cubes 20 mm apart.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::import::{self, blobstore::BlobStore};
use fundacad_geom::{kernel, mesh};
use serde_json::{json, Map, Value};

const V: [[f32; 3]; 8] = [
    [0.0, 0.0, 0.0],
    [10.0, 0.0, 0.0],
    [10.0, 10.0, 0.0],
    [0.0, 10.0, 0.0],
    [0.0, 0.0, 10.0],
    [10.0, 0.0, 10.0],
    [10.0, 10.0, 10.0],
    [0.0, 10.0, 10.0],
];
const T: [[i32; 3]; 12] = [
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
const Q: [[i32; 4]; 6] = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];

fn dir() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("fundacad-import-mesh-formats-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("blobs")).unwrap();
        std::env::set_var("FUNDACAD_BLOB_DIR", dir.join("blobs"));
        dir
    })
}

fn write(name: &str, bytes: &[u8]) -> PathBuf {
    let p = dir().join(name);
    std::fs::write(&p, bytes).unwrap();
    p
}

fn import_as(path: &Path, fmt: &str) -> Result<Map<String, Value>, String> {
    let store = BlobStore::open(&dir().join("blobs")).unwrap();
    import::import_geometry(&path.to_string_lossy(), fmt, &store)
}

fn build(reply: Map<String, Value>, fmt: &str) -> Rebuild {
    let mut f = reply;
    f.remove("faces");
    f.insert("id".into(), json!("f1"));
    f.insert("type".into(), json!("import"));
    f.insert("format".into(), json!(fmt));
    let doc = json!({"version": 1, "parameters": {}, "features": [f]});
    let typed: CadDocument = serde_json::from_value(doc.clone()).unwrap();
    let r = builder::rebuild(&typed, &doc, &NoWatch).unwrap_or_else(|_| panic!("cancelled"));
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    r
}

fn assert_cube(reply: &Map<String, Value>, what: &str) {
    assert_eq!(reply["solid"], json!(true), "{what}: {reply:?}");
    assert_eq!(reply["faces"], json!(6), "{what}: {reply:?}");
}

fn color(reply: &Map<String, Value>) -> String {
    reply.get("color").and_then(Value::as_str).unwrap_or("").to_lowercase()
}

fn ply_ascii() -> Vec<u8> {
    let mut s = String::from(
        "ply\nformat ascii 1.0\ncomment cube\nobj_info made here\nelement vertex 8\nproperty float x\nproperty float y\n\
         property float z\nelement face 6\nproperty list uchar int vertex_indices\nend_header\n",
    );
    for v in V {
        s += &format!("{} {} {}\n", v[0], v[1], v[2]);
    }
    for q in Q {
        s += &format!("4 {} {} {} {}\n", q[0], q[1], q[2], q[3]);
    }
    s.into_bytes()
}

fn ply_binary(big: bool) -> Vec<u8> {
    let order = if big { "binary_big_endian" } else { "binary_little_endian" };
    let mut b = format!(
        "ply\nformat {order} 1.0\nelement vertex 8\nproperty float x\nproperty float y\nproperty float z\n\
         property uchar red\nproperty uchar green\nproperty uchar blue\nelement edge 1\nproperty int vertex1\n\
         property int vertex2\nelement face 12\nproperty list uchar int vertex_indices\nproperty list uchar float texcoord\nend_header\n"
    )
    .into_bytes();
    let f = |x: f32| if big { x.to_be_bytes() } else { x.to_le_bytes() };
    let i = |x: i32| if big { x.to_be_bytes() } else { x.to_le_bytes() };
    for v in V {
        for c in v {
            b.extend(f(c));
        }
        b.extend([200, 30, 30]);
    }
    b.extend(i(0));
    b.extend(i(1));
    for t in T {
        b.push(3);
        for k in t {
            b.extend(i(k));
        }
        b.push(2);
        b.extend(f(0.5));
        b.extend(f(0.5));
    }
    b
}

fn off() -> Vec<u8> {
    let mut s = String::from("OFF\n# cube\n8 6 12\n");
    for v in V {
        s += &format!("{} {} {}\n", v[0], v[1], v[2]);
    }
    for q in Q {
        s += &format!("4 {} {} {} {} 0.0 0.5 1.0\n", q[0], q[1], q[2], q[3]);
    }
    s.into_bytes()
}

fn amf() -> String {
    let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<amf unit=\"inch\" version=\"1.1\">\n");
    for (i, (name, off, col)) in
        [("Left", 0.0, "1</r><g>0</g><b>0"), ("Right", 20.0, "0</r><g>0</g><b>1")].iter().enumerate()
    {
        s += &format!(
            " <object id=\"{i}\">\n  <metadata type=\"name\">{name}</metadata>\n  <color><r>{col}</b></color>\n  <mesh>\n   <vertices>\n"
        );
        for v in V {
            s += &format!(
                "    <vertex><coordinates><x>{}</x><y>{}</y><z>{}</z></coordinates></vertex>\n",
                (v[0] + off) / 25.4,
                v[1] / 25.4,
                v[2] / 25.4
            );
        }
        s += "   </vertices>\n   <volume>\n";
        for t in T {
            s += &format!("    <triangle><v1>{}</v1><v2>{}</v2><v3>{}</v3></triangle>\n", t[0], t[1], t[2]);
        }
        s += "   </volume>\n  </mesh>\n </object>\n";
    }
    s + "</amf>\n"
}

fn zipped(name: &str, body: &[u8]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    let mut z = zip::ZipWriter::new(&mut out);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    z.start_file(name, opts).unwrap();
    z.write_all(body).unwrap();
    z.finish().unwrap();
    out.into_inner()
}

/// The cube in metres, Y up, as a glTF exporter writes it.
fn gltf_buffer() -> Vec<u8> {
    let mut b = Vec::new();
    for v in V {
        for c in [v[0] / 1000.0, v[2] / 1000.0, -v[1] / 1000.0] {
            b.extend(c.to_le_bytes());
        }
    }
    for t in T {
        for k in t {
            b.extend((k as u16).to_le_bytes());
        }
    }
    b
}

fn gltf_json(uri: &str) -> Value {
    let n = gltf_buffer().len();
    json!({
        "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}], "nodes": [{"mesh": 0, "name": "Cube"}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1, "material": 0}]}],
        "materials": [{"pbrMetallicRoughness": {"baseColorFactor": [0.2, 0.6, 0.2, 1]}}],
        "buffers": [{"byteLength": n, "uri": uri}],
        "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 96}, {"buffer": 0, "byteOffset": 96, "byteLength": 72}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 8, "type": "VEC3"},
            {"bufferView": 1, "componentType": 5123, "count": 36, "type": "SCALAR"}
        ]
    })
}

fn glb() -> Vec<u8> {
    let mut doc = gltf_json("");
    doc["buffers"][0].as_object_mut().unwrap().remove("uri");
    packed_glb(&doc, &gltf_buffer())
}

fn packed_glb(doc: &Value, bin: &[u8]) -> Vec<u8> {
    let mut js = serde_json::to_vec(doc).unwrap();
    while js.len() % 4 != 0 {
        js.push(b' ');
    }
    let total = 12 + 8 + js.len() + 8 + bin.len();
    let mut out = Vec::new();
    out.extend(b"glTF");
    out.extend(2u32.to_le_bytes());
    out.extend((total as u32).to_le_bytes());
    out.extend((js.len() as u32).to_le_bytes());
    out.extend(b"JSON");
    out.extend(&js);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(b"BIN\0");
    out.extend(bin);
    out
}

#[test]
fn ply_ascii_binary_and_off_cubes_import_as_one_solid() {
    let r = import_as(&write("cube_ascii.ply", &ply_ascii()), "ply").unwrap();
    assert_cube(&r, "ascii ply");
    for (name, big) in [("cube_le.ply", false), ("cube_be.ply", true)] {
        let r = import_as(&write(name, &ply_binary(big)), "ply").unwrap();
        assert_cube(&r, name);
        assert_eq!(color(&r), "#c81e1e", "{name}");
        let b = build(r, "ply");
        assert_eq!(b.bodies.len(), 1);
        assert!((kernel::volume(&b.bodies[0].shape) - 1000.0).abs() < 1e-3, "{name}");
    }
    let r = import_as(&write("cube.off", &off()), "off").unwrap();
    assert_cube(&r, "off");
    assert_eq!(color(&r), "#0080ff");
}

#[test]
fn a_broken_ply_or_off_says_what_it_is() {
    let mut cut = ply_binary(false);
    cut.truncate(cut.len() - 20);
    let e = import_as(&write("cut.ply", &cut), "ply").unwrap_err();
    assert!(e.contains("PLY"), "{e}");
    let huge = b"ply\nformat binary_little_endian 1.0\nelement vertex 4000000000\nproperty float x\nproperty float y\n\
                 property float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n";
    let e = import_as(&write("huge.ply", huge), "ply").unwrap_err();
    assert!(e.contains("PLY"), "{e}");
    let dense = b"ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\n\
                  element face 10000001\nproperty list uchar int vertex_indices\nend_header\n";
    let e = import_as(&write("dense.ply", dense), "ply").unwrap_err();
    assert!(e.contains("reference scan"), "{e}");
    let e = import_as(&write("bad.off", b"OFF\n8 1 0\n0 0 0\n"), "off").unwrap_err();
    assert!(e.contains("OFF"), "{e}");
}

#[test]
fn amf_objects_become_named_coloured_bodies() {
    let text = amf();
    for (name, bytes) in [("two.amf", text.clone().into_bytes()), ("two_zip.amf", zipped("two.amf", text.as_bytes()))] {
        let reply = import_as(&write(name, &bytes), "amf").unwrap();
        assert_eq!(reply["solid"], json!(true), "{name}");
        let parts = reply["parts"].as_array().unwrap();
        assert_eq!(parts.len(), 2, "{name}");
        assert_eq!(parts[0]["color"], json!("#ff0000"));
        assert_eq!(parts[1]["color"], json!("#0000ff"));
        let b = build(reply, "amf");
        let names: Vec<&str> = b.bodies.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Left", "Right"], "{name}");
        for body in &b.bodies {
            assert!((kernel::volume(&body.shape) - 1000.0).abs() < 1e-2, "{name}: inches to mm");
        }
        let bb = kernel::bbox(&b.bodies[1].shape).unwrap();
        assert!((bb[0] - 20.0).abs() < 1e-3, "{bb:?}");
    }
}

#[test]
fn gltf_text_matches_glb() {
    let want = import_as(&write("cube.glb", &glb()), "glb").unwrap();
    assert_cube(&want, "glb");
    use base64::Engine as _;
    let data = format!(
        "data:application/octet-stream;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(gltf_buffer())
    );
    write("cube ext.bin", &gltf_buffer());
    for (name, uri) in [("embedded.gltf", data.as_str()), ("external.gltf", "cube%20ext.bin")] {
        let got = import_as(&write(name, &serde_json::to_vec(&gltf_json(uri)).unwrap()), "gltf").unwrap();
        assert_cube(&got, name);
        assert_eq!(color(&got), color(&want), "{name}");
        let b = build(got, "gltf");
        assert!((kernel::volume(&b.bodies[0].shape) - 1000.0).abs() < 1e-3, "{name}");
    }
}

#[test]
fn gltf_buffers_outside_the_file_folder_are_refused() {
    for uri in ["../outside.bin", "C:/x.bin", "/etc/x.bin", "https://example.com/x.bin", "sub/../../x.bin"] {
        let e = import_as(&write("escape.gltf", &serde_json::to_vec(&gltf_json(uri)).unwrap()), "gltf").unwrap_err();
        assert!(e.contains("folder"), "{uri}: {e}");
    }
    let e =
        import_as(&write("missing.gltf", &serde_json::to_vec(&gltf_json("nope.bin")).unwrap()), "gltf").unwrap_err();
    assert!(e.contains("nope.bin"), "{e}");
}

/// The cube's triangles over `points`, with the accessor fields `extra` adds for them.
fn gltf_of(points: &[u8], extra: Value, node: Value, tail: &[u8]) -> Vec<u8> {
    use base64::Engine as _;
    let triangles: Vec<u8> = T.iter().flatten().flat_map(|k| (*k as u16).to_le_bytes()).collect();
    let bytes = [points, &triangles, tail].concat();
    let uri =
        format!("data:application/octet-stream;base64,{}", base64::engine::general_purpose::STANDARD.encode(&bytes));
    let mut doc = gltf_json(&uri);
    doc["buffers"][0]["byteLength"] = json!(bytes.len());
    let ends = [0, points.len(), points.len() + triangles.len(), bytes.len()];
    doc["bufferViews"] =
        ends.windows(2).map(|e| json!({"buffer": 0, "byteOffset": e[0], "byteLength": e[1] - e[0]})).collect();
    for (key, v) in extra.as_object().unwrap() {
        doc["accessors"][0][key] = v.clone();
    }
    for (key, v) in node.as_object().unwrap() {
        doc["nodes"][0][key] = v.clone();
    }
    serde_json::to_vec(&doc).unwrap()
}

fn only_box(reply: Map<String, Value>) -> [f64; 6] {
    let b = build(reply, "gltf");
    assert_eq!(b.bodies.len(), 1);
    kernel::bbox(&b.bodies[0].shape).unwrap()
}

#[test]
fn whole_number_gltf_points_read_as_the_fractions_they_stand_for() {
    let cube = |high: i16, low: i16| -> Vec<u8> {
        V.iter().flat_map(|v| v.map(|c| if c > 0.0 { high } else { low })).flat_map(i16::to_le_bytes).collect()
    };
    let node = json!({"scale": [0.02, 0.02, 0.02], "translation": [0.1, 0.0, 0.0]});
    let points = |normalized: bool| json!({"componentType": 5122, "normalized": normalized});
    let bytes = gltf_of(&cube(i16::MAX, i16::MIN), points(true), node, &[]);
    let got = only_box(import_as(&write("normalized.gltf", &bytes), "gltf").unwrap());
    assert_near(got, [80.0, -20.0, -20.0, 120.0, 20.0, 20.0], 1e-3, "normalized");
    let node = json!({"scale": [0.001, 0.001, 0.001]});
    let bytes = gltf_of(&cube(20, 5), points(false), node, &[]);
    let got = only_box(import_as(&write("whole.gltf", &bytes), "gltf").unwrap());
    assert_near(got, [5.0, -20.0, 5.0, 20.0, -5.0, 20.0], 1e-3, "plain whole numbers");
}

#[test]
fn a_sparse_gltf_accessor_moves_the_points_it_lists() {
    let floats = |v: &[[f32; 3]]| -> Vec<u8> { v.iter().flatten().flat_map(|c| c.to_le_bytes()).collect() };
    let y_up = |v: [f32; 3], high: f32| [v[0] / 1000.0, if v[2] > 0.0 { high } else { 0.0 }, -v[1] / 1000.0];
    let raised = floats(&V[4..].iter().map(|v| y_up(*v, 0.03)).collect::<Vec<_>>());
    let tail = [vec![4u8, 5, 6, 7], raised].concat();
    let sparse = json!({"count": 4, "indices": {"bufferView": 2, "componentType": 5121},
        "values": {"bufferView": 2, "byteOffset": 4}});
    let bytes = gltf_of(&floats(&V.map(|v| y_up(v, 0.01))), json!({"sparse": sparse}), json!({}), &tail);
    let got = only_box(import_as(&write("sparse.gltf", &bytes), "gltf").unwrap());
    assert_near(got, [0.0, 0.0, 0.0, 10.0, 10.0, 30.0], 1e-3, "sparse");
}

#[test]
fn a_gltf_packed_beyond_reading_says_so() {
    let with = |name: &str| {
        let mut doc: Value = serde_json::from_slice(&gltf_of(
            &gltf_buffer()[..96],
            json!({}),
            json!({"translation": [0.03, 0.0, 0.0]}),
            &[],
        ))
        .unwrap();
        doc["extensionsRequired"] = json!([name]);
        import_as(&write("required.gltf", &serde_json::to_vec(&doc).unwrap()), "gltf")
    };
    for name in ["KHR_draco_mesh_compression", "EXT_meshopt_compression", "KHR_meshopt_compression", "ACME_rocks"] {
        let e = with(name).unwrap_err();
        assert!(e.contains(name), "{e}");
    }
    for name in ["KHR_mesh_quantization", "KHR_materials_unlit", "KHR_texture_transform"] {
        assert_near(only_box(with(name).unwrap()), [30.0, 0.0, 0.0, 40.0, 10.0, 10.0], 1e-3, name);
    }
}

fn arrays(name: &str) -> (Vec<f64>, Vec<u32>) {
    let raw = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/export/{name}.mesh"))).unwrap();
    let nv = u32::from_le_bytes(raw[0..4].try_into().unwrap()) as usize;
    let nt = u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize;
    let pos = raw[8..8 + nv * 24].chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect();
    let idx = raw[8 + nv * 24..8 + nv * 24 + nt * 12]
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes(c.try_into().unwrap()))
        .collect();
    (pos, idx)
}

#[test]
fn ply_and_off_answer_as_the_stl_oracle_does() {
    let oracle: Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/mesh_import/oracle.json")).unwrap(),
    )
    .unwrap();
    let store = BlobStore::open(&dir().join("blobs")).unwrap();
    for name in ["box", "box_minus_cylinder", "two_solids"] {
        let (pos, idx) = arrays(name);
        let want = &oracle[format!("{name}.stl")];
        let mut ply = format!(
            "ply\nformat binary_little_endian 1.0\nelement vertex {}\nproperty double x\nproperty double y\nproperty double z\n\
             element face {}\nproperty list uchar uint vertex_indices\nend_header\n",
            pos.len() / 3,
            idx.len() / 3
        )
        .into_bytes();
        pos.iter().for_each(|v| ply.extend(v.to_le_bytes()));
        for t in idx.chunks_exact(3) {
            ply.push(3);
            t.iter().for_each(|i| ply.extend(i.to_le_bytes()));
        }
        let mut off = format!("OFF\n{} {} 0\n", pos.len() / 3, idx.len() / 3);
        pos.chunks_exact(3).for_each(|p| off += &format!("{:?} {:?} {:?}\n", p[0], p[1], p[2]));
        idx.chunks_exact(3).for_each(|t| off += &format!("3 {} {} {}\n", t[0], t[1], t[2]));
        for (fmt, bytes) in [("ply", ply), ("off", off.into_bytes())] {
            let path = write(&format!("{name}.{fmt}"), &bytes);
            let mut reply = import::import_geometry(&path.to_string_lossy(), fmt, &store).unwrap();
            let geom = reply.remove("geom").unwrap();
            let shape =
                fundacad_geom::features::import::blob_to_shape(&store.get_bytes(geom.as_str().unwrap()).unwrap())
                    .unwrap();
            let w = &want["reply"];
            assert_eq!((&reply["solid"], &reply["faces"]), (&w["solid"], &w["faces"]), "{name}.{fmt}");
            let wv = want["volume"].as_f64().unwrap();
            assert!((kernel::volume(&shape) - wv).abs() < 2e-3 * wv.abs(), "{name}.{fmt}");
            assert_eq!(
                kernel::count(&shape, kernel::Kind::Solid) as u64,
                want["solids"].as_u64().unwrap(),
                "{name}.{fmt}"
            );
        }
    }
}

fn metres(v: [f32; 3], dx: f32) -> String {
    format!("{} {} {}", (v[0] + dx) / 1000.0, v[2] / 1000.0, -v[1] / 1000.0)
}

/// Two cubes in metres, Y up: one DEF named and red, one placed by a
/// Transform and used again further along.
fn wrl() -> String {
    let pts: Vec<String> = V.iter().map(|&v| metres(v, 0.0)).collect();
    let idx: Vec<String> = Q.iter().map(|q| format!("{} {} {} {} -1", q[0], q[1], q[2], q[3])).collect();
    format!(
        "#VRML V2.0 utf8\n# comment\nWorldInfo {{ title \"two cubes\" info [ \"a\" \"b\" ] }}\n\
         PROTO Unused [ field SFFloat x 1 ] {{ Group {{ }} }}\n\
         DEF Red Transform {{ children [ Shape {{ appearance Appearance {{ material Material {{ diffuseColor 1 0 0 }} }}\n\
         geometry DEF Cube IndexedFaceSet {{ coord Coordinate {{ point [ {} ] }} coordIndex [ {} ] }} }} ] }}\n\
         DEF Moved Transform {{ translation 0.02 0 0 children Shape {{ geometry USE Cube }} }}\n\
         Shape {{ geometry Sphere {{ radius 1 }} }}\n\
         ROUTE A.b TO C.d\n",
        pts.join(", "),
        idx.join(", ")
    )
}

fn x3d() -> String {
    let pts: Vec<String> = V.iter().map(|&v| metres(v, 0.0)).collect();
    let tri: Vec<String> = T.iter().map(|t| format!("{} {} {}", t[0], t[1], t[2])).collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<X3D profile=\"Interchange\" version=\"3.3\"><head><meta name=\"a\" content=\"b\"/></head><Scene>\
         <Transform DEF=\"Red\"><Shape><Appearance><Material diffuseColor=\"1 0 0\"/></Appearance>\
         <IndexedTriangleSet DEF=\"Cube\" index=\"{}\"><Coordinate point=\"{}\"/></IndexedTriangleSet></Shape></Transform>\
         <Transform DEF=\"Moved\" translation=\"0.02 0 0\" rotation=\"0 1 0 1.5707963267948966\" center=\"0.005 0.005 -0.005\">\
         <Shape><IndexedTriangleSet USE=\"Cube\"/></Shape></Transform></Scene></X3D>\n",
        tri.join(" "),
        pts.join(" ")
    )
}

#[test]
fn vrml_and_x3d_scenes_become_one_body_per_top_node() {
    for (name, fmt, text) in [("two.wrl", "vrml", wrl()), ("two.x3d", "x3d", x3d())] {
        let reply = import_as(&write(name, text.as_bytes()), fmt).unwrap();
        assert_eq!(reply["solid"], json!(true), "{name}");
        assert_eq!(reply["parts"][0]["color"], json!("#ff0000"), "{name}");
        let b = build(reply, fmt);
        let names: Vec<&str> = b.bodies.iter().map(|b| b.name.as_str()).collect();
        assert_eq!(names, ["Red", "Moved"], "{name}");
        for body in &b.bodies {
            assert!((kernel::volume(&body.shape) - 1000.0).abs() < 1e-2, "{name}: metres to mm");
        }
        let bb = kernel::bbox(&b.bodies[1].shape).unwrap();
        assert!((bb[0] - 20.0).abs() < 1e-3 && (bb[2]).abs() < 1e-3 && (bb[5] - 10.0).abs() < 1e-3, "{name}: {bb:?}");
    }
}

#[test]
fn a_vrml_scene_says_what_it_skipped_and_v1_is_refused() {
    let reply = import_as(&write("skips.wrl", wrl().as_bytes()), "vrml").unwrap();
    let notes = reply["notes"].to_string();
    assert!(notes.contains("Sphere") && notes.contains("ROUTE or PROTO"), "{notes}");
    let e = import_as(&write("old.wrl", b"#VRML V1.0 ascii\nSeparator { }\n"), "vrml").unwrap_err();
    assert!(e.contains("VRML 1.0"), "{e}");
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(wrl().as_bytes()).unwrap();
    let reply = import_as(&write("packed.wrl", &gz.finish().unwrap()), "vrml").unwrap();
    assert_eq!(reply["parts"].as_array().map(Vec::len), Some(2));
}

#[test]
fn a_unit_chosen_at_import_scales_gltf_vrml_and_x3d() {
    let store = BlobStore::open(&dir().join("blobs")).unwrap();
    // The files hold a 0.01 unit cube, 10 mm when a unit is a metre.
    let cases = [
        ("unit.glb", "glb", glb()),
        ("unit.gltf", "gltf", {
            use base64::Engine as _;
            let uri = format!(
                "data:application/octet-stream;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(gltf_buffer())
            );
            serde_json::to_vec(&gltf_json(&uri)).unwrap()
        }),
        ("unit.wrl", "vrml", wrl().into_bytes()),
        ("unit.x3d", "x3d", x3d().into_bytes()),
    ];
    for (name, fmt, bytes) in cases {
        let path = write(name, &bytes);
        for (unit, side) in [("m", 10.0_f64), ("cm", 0.1), ("inch", 0.254)] {
            let reply = import::import_geometry_in(&path.to_string_lossy(), fmt, &store, Some(unit)).unwrap();
            assert_eq!(reply["unit"], json!(unit), "{name}");
            let b = build(reply, fmt);
            let v = kernel::volume(&b.bodies[0].shape);
            assert!((v / side.powi(3) - 1.0).abs() < 1e-4, "{name} in {unit}: {v}");
        }
        let e = import::import_geometry_in(&path.to_string_lossy(), fmt, &store, Some("furlong")).unwrap_err();
        assert!(e.contains("furlong"), "{e}");
        assert!(!import_as(&path, fmt).unwrap().contains_key("unit"), "{name}");
    }
}

fn fbx_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tests/fixtures/fbx_{name}.fbx"))
}

fn assert_near(got: [f64; 6], want: [f64; 6], tol: f64, what: &str) {
    assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < tol), "{what}: {got:?} vs {want:?}");
}

#[test]
fn fbx_mesh_nodes_become_named_coloured_bodies() {
    let reply = import_as(&fbx_fixture("blender_two"), "fbx").unwrap();
    assert_eq!(reply["solid"], json!(true), "{reply:?}");
    let parts = reply["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 3);
    assert_eq!(parts[0]["color"], json!("#ff0000"));
    assert_eq!(parts[1]["color"], json!("#0000ff"));
    assert!(parts[2].get("color").is_none_or(Value::is_null), "{:?}", parts[2]);
    let notes = reply["notes"].to_string();
    assert!(notes.contains("1 camera and 1 light were skipped"), "{notes}");
    let b = build(reply, "fbx");
    let names: Vec<&str> = b.bodies.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Left", "Right", "Top"]);
    for (body, want) in b.bodies.iter().zip([8000.0, 8000.0, 1000.0]) {
        assert!((kernel::volume(&body.shape) - want).abs() < 1e-2, "{}: centimetres to mm", body.name);
    }
    let rot = 10.0 * (30f64.to_radians().cos() + 30f64.to_radians().sin());
    assert_near(kernel::bbox(&b.bodies[0].shape).unwrap(), [-10.0, -10.0, 0.0, 10.0, 10.0, 20.0], 1e-3, "Left");
    assert_near(
        kernel::bbox(&b.bodies[1].shape).unwrap(),
        [50.0 - rot, -rot, 0.0, 50.0 + rot, rot, 20.0],
        1e-3,
        "Right",
    );
    let top = kernel::bbox(&b.bodies[2].shape).unwrap();
    assert!((top[2] - 35.0).abs() < 1e-3 && (top[5] - 45.0).abs() < 1e-3, "Top sits in Right's frame: {top:?}");
}

#[test]
fn ascii_fbx_6_and_7_read_their_unit_and_y_up() {
    for (name, lo_x) in [("ascii74", 254.0), ("ascii61", 254.0), ("mirror74", 0.0)] {
        let reply = import_as(&fbx_fixture(name), "fbx").unwrap();
        assert_cube(&reply, name);
        assert_eq!(color(&reply), "#00ff00", "{name}");
        let b = build(reply, "fbx");
        let vol = kernel::volume(&b.bodies[0].shape);
        assert!((vol / 254f64.powi(3) - 1.0).abs() < 1e-6, "{name}: {vol}");
        assert_near(
            kernel::bbox(&b.bodies[0].shape).unwrap(),
            [lo_x, -254.0, 0.0, lo_x + 254.0, 0.0, 254.0],
            1e-3,
            name,
        );
    }
}

#[test]
fn fbx_without_a_unit_reads_centimetres() {
    let b = build(import_as(&fbx_fixture("nounit74"), "fbx").unwrap(), "fbx");
    assert_near(kernel::bbox(&b.bodies[0].shape).unwrap(), [100.0, -100.0, 0.0, 200.0, 0.0, 100.0], 1e-3, "nounit");
}

#[test]
fn a_file_that_is_not_fbx_says_so() {
    let e = import_as(&write("not.fbx", b"solid nothing\nendsolid\n"), "fbx").unwrap_err();
    assert!(e.contains("FBX"), "{e}");
}

#[test]
fn fbx_axes_keep_up_up_in_either_handedness() {
    // Legs of 100, 200 and 300 mm along file X, Y and Z: each bbox side names its file axis.
    for (name, want) in
        [("tetra_yup74", [0.0, -300.0, 0.0, 100.0, 0.0, 200.0]), ("tetra_lh74", [-100.0, -300.0, 0.0, 0.0, 0.0, 200.0])]
    {
        let reply = import_as(&fbx_fixture(name), "fbx").unwrap();
        assert_eq!(reply["solid"], json!(true), "{name}: {reply:?}");
        let b = build(reply, "fbx");
        assert_near(kernel::bbox(&b.bodies[0].shape).unwrap(), want, 1e-3, name);
        let vol = kernel::volume(&b.bodies[0].shape);
        assert!((vol - 1.0e6).abs() < 1.0, "{name}: {vol}");
    }
}

fn threeds_fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../tests/fixtures/threeds_{name}.3ds"))
}

#[test]
fn threeds_objects_become_named_coloured_bodies() {
    let reply = import_as(&threeds_fixture("two"), "3ds").unwrap();
    assert_eq!(reply["solid"], json!(true), "{reply:?}");
    let parts = reply["parts"].as_array().unwrap();
    assert_eq!(parts[0]["color"], json!("#ff0000"));
    assert_eq!(parts[1]["color"], json!("#0000ff"));
    let b = build(reply, "3ds");
    let names: Vec<&str> = b.bodies.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["Red", "Blue"]);
    for body in &b.bodies {
        assert!((kernel::volume(&body.shape) - 1000.0).abs() < 1e-2, "{}", body.name);
    }
    assert_near(kernel::bbox(&b.bodies[0].shape).unwrap(), [0.0, 0.0, 0.0, 10.0, 10.0, 10.0], 1e-3, "Red");
    assert_near(
        kernel::bbox(&b.bodies[1].shape).unwrap(),
        [30.0, 0.0, 0.0, 40.0, 10.0, 10.0],
        1e-3,
        "Blue keeps its stored points, its mirror matrix moves nothing",
    );
}

#[test]
fn threeds_master_scale_multiplies_the_points() {
    let b = build(import_as(&threeds_fixture("scaled"), "3ds").unwrap(), "3ds");
    assert_near(kernel::bbox(&b.bodies[0].shape).unwrap(), [0.0, 0.0, 0.0, 25.0, 25.0, 25.0], 1e-3, "scaled");
}

#[test]
fn a_broken_3ds_errors_instead_of_reading_past_its_chunks() {
    let good = std::fs::read(threeds_fixture("two")).unwrap();
    for cut in [0, 3, 6, 20, good.len() / 2, good.len() - 1] {
        let e = import_as(&write("cut.3ds", &good[..cut]), "3ds").unwrap_err();
        assert!(e.contains("3DS"), "cut at {cut}: {e}");
    }
    // The point array claims 65535 points inside a chunk that holds eight.
    let at = good.windows(2).position(|w| w == [0x10, 0x41]).unwrap();
    let mut lie = good.clone();
    lie[at + 6..at + 8].copy_from_slice(&u16::MAX.to_le_bytes());
    let e = import_as(&write("lie.3ds", &lie), "3ds").unwrap_err();
    assert!(e.contains("points"), "{e}");
    let e = import_as(
        &write(
            "not.3ds",
            b"solid nothing
endsolid
",
        ),
        "3ds",
    )
    .unwrap_err();
    assert!(e.contains("3DS"), "{e}");
}

/// The smallest PNG there is, one gray pixel, told apart by a trailing byte.
fn png(mark: u8) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\0\0\0\0:~\x9bU\0\0\0\nIDATx\x9cch\0\0\0\x82\0\x81w\xcdr\xb6\0\0\0\0IEND\xaeB`\x82".to_vec();
    b.push(mark);
    b
}

/// The cube stood on a slant away from the origin, its bottom in brick and the rest in slate.
fn slanted_obj(coords: bool) -> String {
    let (s, c) = 0.4f64.sin_cos();
    let mut t = String::from("mtllib looks.mtl\n");
    for v in V {
        let v = v.map(f64::from);
        t += &format!("v {} {} {}\n", 40.0 + v[0] * c - v[2] * s, v[1] - 25.0, 7.0 + v[0] * s + v[2] * c);
    }
    t += "vt 0 0\nvt 2 0\nvt 2 0.5\nvt 0 0.5\n";
    for (i, q) in Q.iter().enumerate() {
        t += ["usemtl brick\n", "usemtl Slate Blue\n"].get(i).copied().unwrap_or("");
        let at = |k: usize| if coords { format!("{}/{}", q[k] + 1, k + 1) } else { format!("{}", q[k] + 1) };
        t += &format!("f {} {} {} {}\n", at(0), at(1), at(2), at(3));
    }
    t
}

const LOOKS: &str = "newmtl brick\nKd 1 0 0\nNs 0\nmap_Kd -s 2 3 -o 0.25 0.5 my brick.png\n\
    map_Bump -bm 0.5 brick_normal.png\nnewmtl unused\nmap_Kd nowhere.png\nnewmtl Slate Blue\nKd 0 0 0.5\nPr 0.3\nPm 1\nKe 2 1 0\n\
    map_Ke ../secret.png\n";

#[test]
fn an_obj_with_pictures_keeps_its_groups_and_coordinates() {
    let hash = |b: &[u8]| BlobStore::open(&dir().join("blobs")).unwrap().put_bytes(b).unwrap();
    std::fs::create_dir_all(dir().join("obj")).unwrap();
    write("secret.png", &png(9));
    write("obj/looks.mtl", LOOKS.as_bytes());
    write("obj/my brick.png", &png(1));
    write("obj/brick_normal.png", &png(2));
    let r = import_as(&write("obj/box.obj", slanted_obj(true).as_bytes()), "obj").unwrap();
    assert_eq!((&r["scan"], &r["triangles"], &r["faces"]), (&json!(true), &json!(12), &json!(2)));
    assert_eq!(r["worn"], json!([[0, 1]]));
    let picture = |slot: &str, mark, name: &str, offset: [f64; 2], scale: [f64; 2], strength: f64| {
        json!({"slot": slot, "image": hash(&png(mark)), "name": name, "offset": offset, "scale": scale, "turn": 0.0,
            "repeat": "tile", "strength": strength})
    };
    assert_eq!(
        r["materials"],
        json!([
            {"name": "brick", "color": "#ff0000", "roughness": 1.0, "pictures": [
                picture("baseColor", 1, "my brick.png", [0.25, -2.5], [2.0, 3.0], 1.0),
                picture("normal", 2, "brick_normal.png", [0.0, 0.0], [1.0, 1.0], 0.5),
            ]},
            {"name": "Slate Blue", "color": "#000080", "roughness": 0.3, "metalness": 1.0, "emissive": 0.5,
                "glow": "#ffbc00"},
        ])
    );
    let notes = r["notes"].to_string();
    assert!(notes.contains("own texture coordinates") && notes.contains("secret.png"), "{notes}");
    let b = build(r, "obj");
    assert_eq!(b.bodies.len(), 1);
    // The app finds the import a body came from by its faces' owner.
    assert_eq!(b.bodies[0].face_owners.as_deref(), Some(&vec![Some("f1".to_owned()); 2]));
    let shape = &b.bodies[0].shape;
    let access = opencascade::mesh_access::MeshAccess::new(shape);
    let params = mesh::MeshParams {
        linear: 0.1,
        angular: 0.5,
        interior: 1.0,
        relative: false,
        display: true,
        force_remesh: false,
    };
    let t = mesh::tessellate(shape, &access, params);
    let uvs = t.uvs.as_ref().unwrap();
    assert_eq!(uvs.len(), t.positions.len() / 3 * 2);
    // Two units of u and half a one of v on every side, v counted from the top.
    for (i, f) in t.indices.chunks_exact(3).enumerate() {
        let [a, b, c] = [f[0], f[1], f[2]].map(|v| v as usize);
        let p = |v: usize| [0, 1, 2].map(|k| t.positions[3 * v + k]);
        let edge = |a: usize, b: usize| (0..3).map(|k| (p(a)[k] - p(b)[k]).powi(2)).sum::<f64>();
        for (a, b) in [(a, b), (b, c), (c, a)] {
            let (du, dv) = (uvs[2 * a] - uvs[2 * b], uvs[2 * a + 1] - uvs[2 * b + 1]);
            let along = f64::from(du * du) * 25.0 + f64::from(dv * dv) * 400.0;
            assert!((edge(a, b) - along).abs() < 1e-3, "triangle {i}, {du} {dv}");
        }
    }
    assert!(uvs.chunks_exact(2).all(|c| c[1] >= 0.5 && c[1] <= 1.0));
}

#[test]
fn an_obj_without_pictures_stays_a_solid_and_its_faces_know_their_material() {
    std::fs::create_dir_all(dir().join("plain")).unwrap();
    write("plain/looks.mtl", b"newmtl brick\nKd 1 0 0\nnewmtl Slate Blue\nKd 0 0 0.5\n");
    let r = import_as(&write("plain/box.obj", slanted_obj(false).as_bytes()), "obj").unwrap();
    assert_cube(&r, "obj");
    let names: Vec<Value> = r["materials"].as_array().unwrap().iter().map(|m| m["name"].clone()).collect();
    let worn = r["worn"][0].as_array().unwrap().clone();
    let b = build(r, "obj");
    let faces = kernel::subshapes(&b.bodies[0].shape, kernel::Kind::Face);
    assert_eq!((b.bodies.len(), worn.len(), faces.len()), (1, 6, 6));
    let low = |f: &opencascade::primitives::Shape| kernel::face_area_centre(f).unwrap()[3];
    let bottom = (0..6).min_by(|&a, &b| low(&faces[a]).total_cmp(&low(&faces[b]))).unwrap();
    for (i, m) in worn.iter().enumerate() {
        let want = if i == bottom { "brick" } else { "Slate Blue" };
        assert_eq!(names[m.as_u64().unwrap() as usize], want, "face {i}");
    }
}

#[test]
fn a_glb_with_pictures_keeps_its_material_whole() {
    let mut doc = gltf_json("");
    let mut bin = gltf_buffer();
    let uv_at = bin.len();
    for i in 0..8 {
        for c in [i as f32 * 0.25, 1.0 - i as f32 * 0.125] {
            bin.extend(c.to_le_bytes());
        }
    }
    let png_at = bin.len();
    bin.extend(png(3));
    let row = |v: Value, key: &str, doc: &mut Value| doc[key].as_array_mut().unwrap().push(v);
    row(json!({"buffer": 0, "byteOffset": uv_at, "byteLength": 64}), "bufferViews", &mut doc);
    row(json!({"buffer": 0, "byteOffset": png_at, "byteLength": bin.len() - png_at}), "bufferViews", &mut doc);
    row(json!({"bufferView": 2, "componentType": 5126, "count": 8, "type": "VEC2"}), "accessors", &mut doc);
    doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_1"] = json!(2);
    doc["images"] = json!([{"bufferView": 3, "mimeType": "image/png", "name": "Bark"}]);
    doc["samplers"] = json!([{"wrapS": 33648}]);
    doc["textures"] = json!([{"source": 0, "sampler": 0}]);
    doc["materials"] = json!([{
        "name": "Oak",
        "pbrMetallicRoughness": {
            "baseColorFactor": [1, 1, 1, 1], "metallicFactor": 0.25,
            "baseColorTexture": {"index": 0, "texCoord": 1,
                "extensions": {"KHR_texture_transform": {"offset": [0.5, 0.25], "scale": [2, 3], "rotation": 0.3}}},
            "metallicRoughnessTexture": {"index": 0, "texCoord": 0}
        },
        "emissiveFactor": [0, 0.5, 0],
        "extensions": {"KHR_materials_emissive_strength": {"emissiveStrength": 4},
            "KHR_materials_clearcoat": {"clearcoatFactor": 0.75, "clearcoatRoughnessFactor": 0.125}}
    }]);
    doc["buffers"][0] = json!({"byteLength": bin.len()});
    let r = import_as(&write("oak.glb", &packed_glb(&doc, &bin)), "glb").unwrap();
    let hash = BlobStore::open(&dir().join("blobs")).unwrap().put_bytes(&png(3)).unwrap();
    assert_eq!((&r["scan"], &r["worn"]), (&json!(true), &json!([[0]])));
    assert_eq!(
        r["materials"],
        json!([{"name": "Oak", "color": "#ffffff", "metalness": 0.25, "roughness": 1.0, "clearcoat": 0.75,
            "clearcoatRoughness": 0.125, "emissive": 0.5, "glow": "#00ff00",
            "pictures": [{"slot": "baseColor", "image": hash, "name": "Bark", "offset": [0.5, 0.25],
                "scale": [2.0, 3.0], "turn": 0.3, "repeat": "mirror", "strength": 1.0}]}])
    );
    assert!(r["notes"].to_string().contains("second set"), "{}", r["notes"]);
}

fn shown(shape: &opencascade::primitives::Shape) -> mesh::Tessellation {
    let access = opencascade::mesh_access::MeshAccess::new(shape);
    let params = mesh::MeshParams {
        linear: 0.1,
        angular: 0.5,
        interior: 1.0,
        relative: false,
        display: true,
        force_remesh: false,
    };
    mesh::tessellate(shape, &access, params)
}

/// The coordinates a slanted quad with a picture comes in with, its four packed as `uvs`.
fn quad_coordinates(name: &str, accessor: Value, uvs: &[u8]) -> [[f32; 2]; 4] {
    const QUAD: [[f32; 3]; 4] = [[0.01, 0.02, 0.03], [0.05, 0.02, 0.04], [0.05, 0.06, 0.05], [0.01, 0.06, 0.04]];
    let mut bin: Vec<u8> = QUAD.iter().flatten().flat_map(|c| c.to_le_bytes()).collect();
    bin.extend([0u16, 1, 2, 0, 2, 3].iter().flat_map(|i| i.to_le_bytes()));
    bin.extend(uvs);
    let picture = bin.len();
    bin.extend(png(3));
    let mut doc = gltf_json("");
    let ends = [0, 48, 60, picture, bin.len()];
    doc["bufferViews"] =
        ends.windows(2).map(|e| json!({"buffer": 0, "byteOffset": e[0], "byteLength": e[1] - e[0]})).collect();
    let mut coords = json!({"bufferView": 2, "count": 4, "type": "VEC2"});
    coords.as_object_mut().unwrap().extend(accessor.as_object().unwrap().clone());
    doc["accessors"] = json!([
        {"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3"},
        {"bufferView": 1, "componentType": 5123, "count": 6, "type": "SCALAR"},
        coords,
    ]);
    doc["meshes"][0]["primitives"][0]["attributes"]["TEXCOORD_0"] = json!(2);
    doc["images"] = json!([{"bufferView": 3, "mimeType": "image/png"}]);
    doc["textures"] = json!([{"source": 0}]);
    doc["materials"] = json!([{"pbrMetallicRoughness": {"baseColorTexture": {"index": 0}}}]);
    doc["buffers"][0] = json!({"byteLength": bin.len()});
    let r = import_as(&write(&format!("{name}.glb"), &packed_glb(&doc, &bin)), "glb").unwrap();
    let t = shown(&build(r, "glb").bodies[0].shape);
    let held = t.uvs.as_ref().unwrap();
    QUAD.map(|[x, y, z]| {
        let p = [x, -z, y].map(|c| f64::from(c) * 1000.0);
        let near = |q: &[f64]| q.iter().zip(p).all(|(a, b)| (a - b).abs() < 1e-3);
        let at = t.positions.chunks_exact(3).position(|q| near(&[0, 1, 2].map(|k| f64::from(q[k])))).unwrap();
        [held[2 * at], held[2 * at + 1]]
    })
}

#[test]
fn gltf_coordinates_in_whole_numbers_read_as_the_ones_in_floats() {
    const UV: [[f32; 2]; 4] = [[0.0, 0.2], [1.0, 0.4], [0.6, 1.0], [0.2, 0.6]];
    let near = |got: [[f32; 2]; 4], want: [[f32; 2]; 4], what: &str| {
        let off = got.iter().flatten().zip(want.iter().flatten()).any(|(a, b)| (a - b).abs() > 1e-6);
        assert!(!off, "{what}: got {got:?}, want {want:?}");
    };
    let floats: Vec<u8> = UV.iter().flatten().flat_map(|c| c.to_le_bytes()).collect();
    near(quad_coordinates("uv_floats", json!({"componentType": 5126}), &floats), UV, "floats");
    let shorts: Vec<u8> = UV.iter().flatten().flat_map(|c| ((c * 65535.0).round() as u16).to_le_bytes()).collect();
    let shorts = quad_coordinates("uv_shorts", json!({"componentType": 5123, "normalized": true}), &shorts);
    near(shorts, UV, "normalized shorts");
    let bytes: Vec<u8> = UV.iter().flatten().map(|c| (c * 255.0).round() as u8).collect();
    let bytes = quad_coordinates("uv_bytes", json!({"componentType": 5121, "normalized": true}), &bytes);
    near(bytes, UV, "normalized bytes");
    let raw: Vec<u8> = [0u16, 1, 3, 2, 5, 7, 1, 4].iter().flat_map(|c| c.to_le_bytes()).collect();
    let raw = quad_coordinates("uv_raw", json!({"componentType": 5123}), &raw);
    near(raw, [[0.0, 1.0], [3.0, 2.0], [5.0, 7.0], [1.0, 4.0]], "plain shorts");
}

/// Every corner of every triangle as its place, coordinates and normal, in an order of their own.
fn corners(t: &mesh::Tessellation, moved: impl Fn([f32; 2], u32) -> [f32; 2]) -> Vec<[i64; 8]> {
    let (uvs, normals) = (t.uvs.as_ref().unwrap(), t.normals.as_ref().unwrap());
    let mut out: Vec<[i64; 8]> = Vec::new();
    for (f, &face) in t.indices.chunks_exact(3).zip(&t.face_ids) {
        for &i in f {
            let i = i as usize;
            let uv = moved([uvs[2 * i], uvs[2 * i + 1]], face);
            let p = [0, 1, 2].map(|k| (t.positions[3 * i + k] * 100.0).round() as i64);
            let n = [0, 1, 2].map(|k| (normals[3 * i + k] * 100.0).round() as i64);
            let uv = uv.map(|v| (f64::from(v) * 100.0).round() as i64);
            out.push([p[0], p[1], p[2], n[0], n[1], n[2], uv[0], uv[1]]);
        }
    }
    out.sort_unstable();
    out
}

#[test]
fn a_mesh_leaves_as_glb_and_obj_with_the_materials_and_coordinates_it_came_with() {
    let image = |mark| BlobStore::open(&dir().join("blobs")).unwrap().put_bytes(&png(mark)).unwrap();
    std::fs::create_dir_all(dir().join("out")).unwrap();
    write("out/looks.mtl", b"newmtl brick\nmap_Kd brick.png\n");
    write("out/brick.png", &png(1));
    let r = import_as(&write("out/box.obj", slanted_obj(true).as_bytes()), "obj").unwrap();
    let mut f = r;
    f.insert("id".into(), json!("f1"));
    f.insert("type".into(), json!("import"));
    f.insert("format".into(), json!("obj"));
    let picture = |id: &str, image: String, usage: &str, more: Value| {
        let mut params = json!({"image": image, "name": id, "use": usage, "projection": "own"});
        params.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({"id": id, "type": "picture", "params": params, "in": {}})
    };
    let lay = json!({"tilesX": 2, "tilesY": 3, "shiftX": 0.25, "turn": 0.5});
    let graph = json!({"output": "out", "nodes": [
        picture("wood", image(3), "asColor", lay.clone()),
        {"id": "tint", "type": "blend", "params": {"mode": "multiply", "t": 1.0, "bColor": "#ff8040"}, "in": {"a": "wood"}},
        picture("both", image(4), "asData", json!({"repeat": "once"})),
        {"id": "split", "type": "split", "params": {}, "in": {"vector": "both"}},
        {"id": "half", "type": "math", "params": {"op": "multiply", "b": 0.5}, "in": {"a": "split:y"}},
        picture("bend", image(5), "asNormal", {
            let mut m = lay.clone();
            m["strength"] = json!(0.25);
            m
        }),
        {"id": "lamp", "type": "rgb", "params": {"color": "#bc0000"}, "in": {}},
        {"id": "bsdf", "type": "principled", "in": {"baseColor": "tint", "roughness": "half", "metallic": "split:z",
            "normal": "bend:normal", "emission": "lamp"}},
        {"id": "out", "type": "output", "in": {"surface": "bsdf"}},
    ]});
    let doc = json!({
        "version": 1, "parameters": {},
        "features": [f, {"id": "f2", "type": "move", "rx": 20, "rz": 35, "dx": 3, "dy": -4, "dz": 5}],
        "materials": [
            {"id": "wood", "name": "Old Wood", "color": "#123456", "metalness": 0.2, "surfaceGraph": graph},
            {"id": "slate", "name": "Slate", "color": "#102030", "roughness": 0.3, "metalness": 1.0, "clearcoat": 0.5},
        ],
        "bodyMaterial": {"body1": "slate"},
        "faceMaterials": {"body1#0": "wood"},
    });
    let typed: CadDocument = serde_json::from_value(doc.clone()).unwrap();
    let b = builder::rebuild(&typed, &doc, &NoWatch).unwrap_or_else(|_| panic!("cancelled"));
    assert!(b.errors.is_empty(), "{:?}", b.errors);
    let was = shown(&b.bodies[0].shape);
    let back = |doc: &Value, fmt: &str| {
        let to = dir().join(format!("out/my box.{fmt}"));
        let req = json!({"palette": [], "bodyColors": {}});
        let path = to.to_string_lossy();
        let reply = fundacad_geom::export::export_built(req.as_object().unwrap(), doc, fmt, &path, &b.bodies, &[]);
        assert_eq!((reply.get("error"), reply.get("warnings")), (None, None));
        let r = import_as(&to, fmt).unwrap();
        assert_eq!(r["worn"], json!([[0, 1]]), "{fmt}");
        r
    };
    write("out/my_box.mtl", b"someone else's");
    let slot = |slot: &str, mark, name: &str, lay: [Value; 4], repeat: &str, strength: f64| {
        let [offset, scale, turn, _] = lay;
        json!({"slot": slot, "image": image(mark), "name": name, "offset": offset, "scale": scale, "turn": turn,
            "repeat": repeat, "strength": strength})
    };
    let lain = || [json!([0.25, 0.0]), json!([2.0, 3.0]), json!(0.5), json!(null)];
    let flat = || [json!([0.0, 0.0]), json!([1.0, 1.0]), json!(0.0), json!(null)];
    let glb = back(&doc, "glb");
    assert_eq!(
        glb["materials"],
        json!([
            {"name": "Old Wood", "color": "#ff8040", "metalness": 1.0, "roughness": 0.5, "emissive": 0.5029,
                "glow": "#ff0000", "pictures": [
                slot("baseColor", 3, "wood", lain(), "tile", 1.0), slot("metalRough", 4, "both", flat(), "once", 1.0),
                slot("normal", 5, "bend", lain(), "tile", 0.25)]},
            {"name": "Slate", "color": "#102030", "metalness": 1.0, "roughness": 0.3, "clearcoat": 0.5,
                "clearcoatRoughness": 0.0},
        ])
    );
    let same = |uv: [f32; 2], _| uv;
    assert_eq!(corners(&shown(&build(glb, "glb").bodies[0].shape), same), corners(&was, same));

    let obj = back(&doc, "obj");
    assert_eq!(
        obj["materials"],
        json!([
            {"name": "Old_Wood", "color": "#ff8040", "metalness": 0.1, "roughness": 0.5, "emissive": 0.5029,
                "glow": "#ff0000", "ior": 1.5, "pictures": [
                slot("baseColor", 3, "my_box_1.png", flat(), "tile", 1.0),
                slot("normal", 5, "my_box_2.png", flat(), "tile", 0.25)]},
            {"name": "Slate", "color": "#102030", "metalness": 1.0, "roughness": 0.3, "ior": 1.5},
        ]),
        "a turned picture is laid by the coordinates, one that lies another way is left out"
    );
    let (s, c) = 0.5f32.sin_cos();
    let laid = |uv: [f32; 2], face| {
        let [x, y] = [uv[0] * 2.0, uv[1] * 3.0];
        if face == 0 {
            [c * x + s * y + 0.25, c * y - s * x]
        } else {
            uv
        }
    };
    assert_eq!(corners(&shown(&build(obj, "obj").bodies[0].shape), same), corners(&was, laid));

    let mut apart = doc.clone();
    let nodes = apart["materials"][0]["surfaceGraph"]["nodes"].as_array_mut().unwrap();
    let into = &mut nodes.iter_mut().find(|n| n["id"] == "bsdf").unwrap()["in"];
    for input in ["roughness", "metallic", "emission"] {
        into[input] = json!("both");
    }
    let beside = |name: &str| std::fs::read(dir().join("out").join(name)).ok();
    assert_eq!(beside("my_box.mtl").as_deref(), Some(&b"someone else's"[..]));
    assert!(beside("my_box_2.mtl").is_some());
    let library = beside("my_box_2.mtl").unwrap();
    write("out/other.obj", &beside("my box.obj").unwrap());
    write("out/my_box_1.png", &png(9));
    for (fmt, glows) in [("glb", true), ("obj", false)] {
        let wood = &back(&apart, fmt)["materials"][0];
        assert_eq!((&wood["metalness"], &wood["roughness"]), (&json!(0.1), &json!(0.55)), "{fmt}");
        assert_eq!(wood["emissive"].as_f64().unwrap_or(0.0) > 0.0, glows, "{fmt}: {wood}");
    }
    assert_eq!(beside("my_box.mtl").as_deref(), Some(&b"someone else's"[..]), "exported again");
    assert_eq!(beside("my_box_2.mtl").unwrap(), library, "another model still uses this library");
    assert_eq!(beside("my_box_1.png").unwrap(), png(9), "an edited picture survives");
    assert!(beside("my_box_3.mtl").is_some());
}
