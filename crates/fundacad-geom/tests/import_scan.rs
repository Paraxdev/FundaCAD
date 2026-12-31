//! Dense meshes import as read-only reference scans: one surfaceless face that
//! holds the file's triangles, never sewn, never a boolean operand.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::OnceLock;

use fundacad_core::CadDocument;
use fundacad_geom::builder::{self, NoWatch, Rebuild};
use fundacad_geom::import::{self, blobstore::BlobStore, mesh::MAX_IMPORT_TRIANGLES};
use fundacad_geom::reply;
use fundacad_protocol::{JobResult, WireBody};
use serde_json::{json, Map, Value};

fn scratch() -> &'static PathBuf {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("fundacad-import-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("FUNDACAD_BLOB_DIR", &dir);
        dir
    })
}

/// A closed UV sphere of radius 20 around (0, 0, 20), pole fans included.
fn sphere(lat: usize, lon: usize) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let r = 20.0f64;
    let mut v = vec![[0.0, 0.0, 40.0f32]];
    for i in 1..lat {
        let th = std::f64::consts::PI * i as f64 / lat as f64;
        for j in 0..lon {
            let ph = std::f64::consts::TAU * j as f64 / lon as f64;
            v.push([(r * th.sin() * ph.cos()) as f32, (r * th.sin() * ph.sin()) as f32, (20.0 + r * th.cos()) as f32]);
        }
    }
    let south = v.len() as u32;
    v.push([0.0, 0.0, 0.0]);
    let at = |i: usize, j: usize| (1 + (i - 1) * lon + j % lon) as u32;
    let mut t = Vec::new();
    for j in 0..lon {
        t.push([0, at(1, j), at(1, j + 1)]);
        t.push([south, at(lat - 1, j + 1), at(lat - 1, j)]);
    }
    for i in 1..lat - 1 {
        for j in 0..lon {
            t.push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            t.push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    (v, t)
}

/// 151,240 triangles, just over the editable limit.
fn dense() -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let (v, t) = sphere(200, 380);
    assert!(t.len() as u64 > MAX_IMPORT_TRIANGLES);
    (v, t)
}

fn write_stl(path: &PathBuf, v: &[[f32; 3]], t: &[[u32; 3]]) {
    let mut out = vec![0u8; 80];
    out.extend_from_slice(&(t.len() as u32).to_le_bytes());
    for tri in t {
        out.extend_from_slice(&[0u8; 12]);
        for &k in tri {
            for c in v[k as usize] {
                out.extend_from_slice(&c.to_le_bytes());
            }
        }
        out.extend_from_slice(&[0u8; 2]);
    }
    std::fs::write(path, out).unwrap();
}

fn write_text(path: &PathBuf, fmt: &str, v: &[[f32; 3]], t: &[[u32; 3]]) {
    let mut s = String::new();
    match fmt {
        "obj" => {
            for p in v {
                writeln!(s, "v {} {} {}", p[0], p[1], p[2]).unwrap();
            }
            for f in t {
                writeln!(s, "f {} {} {}", f[0] + 1, f[1] + 1, f[2] + 1).unwrap();
            }
        }
        "off" => {
            writeln!(s, "OFF\n{} {} 0", v.len(), t.len()).unwrap();
            for p in v {
                writeln!(s, "{} {} {}", p[0], p[1], p[2]).unwrap();
            }
            for f in t {
                writeln!(s, "3 {} {} {}", f[0], f[1], f[2]).unwrap();
            }
        }
        _ => {
            write!(
                s,
                "ply\nformat ascii 1.0\nelement vertex {}\nproperty float x\nproperty float y\nproperty float z\n\
                 element face {}\nproperty list uchar int vertex_indices\nend_header\n",
                v.len(),
                t.len()
            )
            .unwrap();
            for p in v {
                writeln!(s, "{} {} {}", p[0], p[1], p[2]).unwrap();
            }
            for f in t {
                writeln!(s, "3 {} {} {}", f[0], f[1], f[2]).unwrap();
            }
        }
    }
    std::fs::write(path, s).unwrap();
}

fn import_file(path: &PathBuf, fmt: &str) -> Result<Map<String, Value>, String> {
    let store = BlobStore::open(scratch()).unwrap();
    import::import_geometry(&path.to_string_lossy(), fmt, &store)
}

fn dense_stl() -> &'static (PathBuf, usize) {
    static STL: OnceLock<(PathBuf, usize)> = OnceLock::new();
    STL.get_or_init(|| {
        let (v, t) = dense();
        let path = scratch().join("sphere.stl");
        write_stl(&path, &v, &t);
        (path, t.len())
    })
}

fn scan_feature(reply: &Map<String, Value>) -> Value {
    json!({"id": "scan", "type": "import", "format": "stl", "name": reply["name"], "geom": reply["geom"],
           "solid": false, "scan": true})
}

fn build(features: Vec<Value>) -> Rebuild {
    let doc = json!({"version": 1, "parameters": {}, "features": features});
    let typed: CadDocument = serde_json::from_value(doc.clone()).unwrap();
    builder::rebuild(&typed, &doc, &NoWatch).unwrap_or_else(|_| panic!("cancelled"))
}

fn payloads(r: &Rebuild) -> Vec<fundacad_protocol::FullBody> {
    let JobResult::Mesh(m) = reply::mesh_result(&r.bodies, 0.1, &Map::new(), &NoWatch) else { panic!("a mesh reply") };
    m.bodies
        .into_iter()
        .map(|b| match b {
            WireBody::Full(f) => f,
            WireBody::Stub(_) => panic!("a full body"),
        })
        .collect()
}

// A slanted block with a separate grid of triangles on each face.
fn gridded_block() -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    const N: u32 = 112;
    let mut vertices = Vec::new();
    let mut triangles = Vec::new();
    for axis in 0..3 {
        for high in [false, true] {
            let start = vertices.len() as u32;
            for j in 0..=N {
                for i in 0..=N {
                    let mut p = [0.0; 3];
                    p[axis] = if high { N as f32 } else { 0.0 };
                    p[(axis + 1) % 3] = i as f32;
                    p[(axis + 2) % 3] = j as f32;
                    let [x, y, z] = p;
                    vertices.push([12.5 + x / 4.0 + y / 8.0, -23.25 + y / 8.0, 41.0 + z / 16.0]);
                    if i < N && j < N {
                        let a = start + j * (N + 1) + i;
                        let b = a + 1;
                        let c = a + N + 1;
                        let d = c + 1;
                        triangles.extend(if high { [[a, b, d], [a, d, c]] } else { [[a, d, b], [a, c, d]] });
                    }
                }
            }
        }
    }
    assert!(triangles.len() as u64 > MAX_IMPORT_TRIANGLES);
    (vertices, triangles)
}

#[test]
fn dense_stl_and_obj_blocks_have_six_editable_faces_and_take_a_fillet() {
    let (vertices, triangles) = gridded_block();
    for fmt in ["stl", "obj"] {
        let path = scratch().join(format!("gridded.{fmt}"));
        if fmt == "stl" {
            write_stl(&path, &vertices, &triangles);
            // Binary and ASCII headers can begin with the same word.
            std::fs::OpenOptions::new().write(true).open(&path).unwrap().write_all(b"solid").unwrap();
        } else {
            write_text(&path, fmt, &vertices, &triangles);
        }
        let reply = import_file(&path, fmt).unwrap();
        assert_eq!(reply["solid"], json!(true), "{fmt}");
        assert_eq!(reply["faces"], json!(6), "{fmt}");
        assert!(!reply.contains_key("scan"));
        let part = json!({"id":"part", "type":"import", "format":fmt, "name":reply["name"], "geom":reply["geom"],
                          "solid":true});
        let plain = build(vec![part.clone()]);
        assert!(plain.errors.is_empty(), "{:?}", plain.errors);
        assert_eq!(plain.bodies.len(), 1);
        assert!(!plain.bodies[0].scan);
        let volume = fundacad_geom::kernel::volume(&plain.bodies[0].shape);
        assert!((volume - 28.0 * 14.0 * 7.0).abs() < 1e-5, "{volume}");
        let fillet = json!({"id":"round", "type":"fillet", "radius":0.4,
                            "edges":{"kind":"edge","by":"all","body":"body1"}});
        let rounded = build(vec![part, fillet]);
        assert!(rounded.errors.is_empty(), "{:?}", rounded.errors);
        assert_eq!(rounded.bodies.len(), 1);
        let reduced = fundacad_geom::kernel::volume(&rounded.bodies[0].shape);
        assert!((0.95 * volume..volume).contains(&reduced), "{reduced}");
    }
}

#[test]
fn mixed_obj_whitespace_counts_the_same_faces_before_import() {
    let path = scratch().join("indented.obj");
    let text = "v 0 0 0\nv\t1 0 0\n  v 1 1 0\n\tv 0 1 0\n  f 1 2 3\nf\t1 3 4\n";
    std::fs::write(&path, text).unwrap();
    assert_eq!(import::mesh::peek_triangle_count(&path, "obj").unwrap(), Some(2));
    let (_, indices) = import::mesh::obj_triangles(text).unwrap();
    assert_eq!(indices, [0, 1, 2, 0, 2, 3]);
}

#[test]
fn mixed_obj_whitespace_keeps_a_second_shell_beside_a_dense_block() {
    // An indented or tab-separated second object must prevent the single-shell
    // reconstruction, even when the first object would rebuild on its own.
    let (vertices, triangles) = gridded_block();
    let path = scratch().join("two-shells.obj");
    write_text(&path, "obj", &vertices, &triangles);
    let [a, b, c, d] = [1, 2, 3, 4].map(|i| vertices.len() + i);
    let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
    writeln!(file, "o tetrahedron\nv\t0 0 0\n  v 1 0 0\n\tv 0 1 0\nv 0 0 1").unwrap();
    writeln!(file, "f\t{a} {c} {b}\n  f {a} {b} {d}\n\tf {b} {c} {d}\nf\t{a} {d} {c}").unwrap();
    drop(file);
    let reply = import_file(&path, "obj").unwrap();
    assert_eq!(reply["scan"], true);
    assert_eq!(reply["triangles"], json!(triangles.len() + 4));
    let mut feature = scan_feature(&reply);
    feature["format"] = json!("obj");
    let r = build(vec![feature]);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(payloads(&r)[0].indices.len(), (triangles.len() + 4) * 3);
}

#[test]
fn a_dense_part_with_an_open_edge_or_an_extra_face_keeps_the_original_scan() {
    let (vertices, mut triangles) = gridded_block();
    let original = triangles.pop().unwrap();
    for name in ["open", "extra"] {
        if name == "extra" {
            triangles.extend([original, original]);
        }
        let path = scratch().join(format!("{name}.stl"));
        write_stl(&path, &vertices, &triangles);
        let reply = import_file(&path, "stl").unwrap();
        assert_eq!(reply["scan"], json!(true), "{name}");
        assert_eq!(reply["solid"], json!(false), "{name}");
        assert_eq!(reply["triangles"], json!(triangles.len()));
        let r = build(vec![scan_feature(&reply)]);
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(payloads(&r)[0].indices.len(), triangles.len() * 3);
    }
}

#[test]
fn a_mesh_over_the_cap_imports_as_one_scan_body() {
    let (path, ntri) = dense_stl();
    let t0 = std::time::Instant::now();
    let reply = import_file(path, "stl").expect("a scan, not a refusal");
    eprintln!("scan import of {ntri} triangles in {:?}", t0.elapsed());
    assert_eq!(reply["scan"], json!(true));
    assert_eq!(reply["faces"], json!(1));
    assert_eq!(reply["solid"], json!(false));
    assert_eq!(reply["triangles"], json!(*ntri));

    let t0 = std::time::Instant::now();
    let r = build(vec![scan_feature(&reply)]);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.bodies.len(), 1);
    assert!(r.bodies[0].scan);
    let bodies = payloads(&r);
    eprintln!("rebuild and mesh in {:?}", t0.elapsed());
    assert_eq!(bodies[0].fields["scan"], json!(true));
    assert_eq!(bodies[0].indices.len() / 3, *ntri, "every triangle of the file, none remeshed");
    assert!(bodies[0].edges.is_empty(), "a scan draws no edges");
}

#[test]
fn every_mesh_reader_routes_a_dense_file_to_a_scan() {
    let (v, t) = dense();
    for fmt in ["obj", "off", "ply"] {
        let path = scratch().join(format!("sphere.{fmt}"));
        write_text(&path, fmt, &v, &t);
        let reply = import_file(&path, fmt).unwrap_or_else(|e| panic!("{fmt}: {e}"));
        assert_eq!(reply["scan"], json!(true), "{fmt}");
        assert_eq!(reply["triangles"], json!(t.len()), "{fmt}");
        assert_eq!(reply["faces"], json!(1), "{fmt}");
    }
}

#[test]
fn a_curved_mesh_under_the_editable_limit_comes_in_as_a_scan_that_says_so() {
    let (v, t) = sphere(150, 300);
    assert!((t.len() as u64) < MAX_IMPORT_TRIANGLES);
    for fmt in ["stl", "obj", "off", "ply"] {
        let path = scratch().join(format!("curved.{fmt}"));
        if fmt == "stl" {
            write_stl(&path, &v, &t);
        } else {
            write_text(&path, fmt, &v, &t);
        }
        let reply = import_file(&path, fmt).unwrap_or_else(|e| panic!("{fmt}: {e}"));
        assert_eq!((&reply["scan"], &reply["solid"]), (&json!(true), &json!(false)), "{fmt}");
        assert_eq!(reply["triangles"], json!(t.len()), "{fmt}");
        assert_eq!(reply["notes"], json!([import::scan::REFERENCE_NOTE]), "{fmt}");
        let mut feature = scan_feature(&reply);
        feature["notes"] = reply["notes"].clone();
        let r = build(vec![feature]);
        assert!(r.errors.is_empty() && r.bodies[0].scan, "{fmt}: {:?}", r.errors);
        assert_eq!(payloads(&r)[0].indices.len(), t.len() * 3, "{fmt}");
        assert_eq!(r.diagnostics.len(), 1, "{fmt}");
    }
}

#[test]
fn a_file_past_the_scan_limit_is_refused_naming_it() {
    let path = scratch().join("huge.off");
    std::fs::write(&path, "OFF\n3 10000001 0\n0 0 0\n1 0 0\n0 1 0\n").unwrap();
    let err = import_file(&path, "off").expect_err("past the scan limit");
    assert!(err.contains("reference scan") && err.contains("10,000,000"), "{err}");
}

#[test]
fn a_join_or_cut_never_takes_a_scan() {
    let (path, ntri) = dense_stl();
    let reply = import_file(path, "stl").unwrap();
    let post = |extra: Value| {
        let mut f = json!({"id": "post", "type": "box", "length": 4, "width": 4, "height": 60, "operation": "join"});
        f.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        f
    };

    let r = build(vec![scan_feature(&reply), post(json!({}))]);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert_eq!(r.bodies.len(), 2, "the post is its own body, the scan is not fused");
    let bodies = payloads(&r);
    let scan = bodies.iter().find(|b| b.fields.get("scan") == Some(&json!(true))).expect("the scan");
    assert_eq!(scan.indices.len() / 3, *ntri);

    let r = build(vec![scan_feature(&reply), post(json!({"targets": ["body1"]}))]);
    let err = r.errors.iter().find(|e| e.wire()["feature_id"] == "post").expect("a named scan target fails");
    assert!(err.wire().to_string().contains("reference scan"), "{:?}", err.wire());

    let r = build(vec![
        scan_feature(&reply),
        json!({"id": "b", "type": "box", "length": 4, "width": 4, "height": 60}),
        json!({"id": "cut", "type": "boolean", "operation": "subtract", "target": "body1", "tools": ["body2"]}),
    ]);
    let err = r.errors.iter().find(|e| e.wire()["feature_id"] == "cut").expect("a scan target fails");
    assert!(err.wire().to_string().contains("reference scan"), "{:?}", err.wire());
}

#[test]
fn a_face_feature_on_a_scan_is_refused_naming_it() {
    let (path, ntri) = dense_stl();
    let reply = import_file(path, "stl").unwrap();
    let face = json!({"kind": "face", "by": "normal", "dir": [0, 0, 1], "body": "body1"});
    let cases = [
        json!({"type": "press-pull", "distance": 1, "body": "body1", "face": face}),
        json!({"type": "offsetFace", "distance": 1, "body": "body1", "faces": face}),
        json!({"type": "deleteFace", "body": "body1", "face": face}),
        json!({"type": "thicken", "thickness": 1, "body": "body1"}),
        json!({"type": "shell", "thickness": 1, "faces": face}),
        json!({"type": "draft", "angle": 2, "faces": face, "axis": "Z"}),
        json!({"type": "fillet", "radius": 1, "edges": {"kind": "edge", "by": "all", "body": "body1"}}),
        json!({"type": "split", "plane": "XY", "keep": "both", "body": "body1"}),
        json!({"type": "separate", "body": "body1"}),
    ];
    assert_each_refuses(&reply, *ntri, cases);
}

/// Every case is built on its own after the scan, and every one that does not refuse by name is listed.
fn assert_each_refuses(reply: &Map<String, Value>, ntri: usize, cases: impl IntoIterator<Item = Value>) {
    let mut failed = Vec::new();
    for mut f in cases {
        let kind = f["type"].as_str().unwrap().to_owned();
        f["id"] = json!("op");
        let r = build(vec![scan_feature(reply), f]);
        let err = r.errors.iter().find(|e| e.wire()["feature_id"] == "op");
        let text = err.map(|e| e.wire().to_string()).unwrap_or_default();
        let intact = r.bodies.len() == 1 && r.bodies[0].scan && payloads(&r)[0].indices.len() / 3 == ntri;
        if !text.contains("is a reference scan") || !intact {
            failed.push(format!("{kind}: bodies {}, error {text:?}", r.bodies.len()));
        }
    }
    assert!(
        failed.is_empty(),
        "not refused by name:
{}",
        failed.join(
            "
"
        )
    );
}

#[test]
fn a_pattern_mirror_or_mesh_cleanup_of_a_scan_is_refused_naming_it() {
    let (path, ntri) = dense_stl();
    let reply = import_file(path, "stl").unwrap();
    let cases = [
        json!({"type": "patternLinear", "count": 2, "spacing": 200, "axis": "X", "bodies": ["body1"]}),
        json!({"type": "patternLinear", "count": 2, "spacing": 200, "axis": "X"}),
        json!({"type": "patternRect", "countX": 2, "countY": 2, "spacingX": 200, "spacingY": 200, "bodies": ["body1"]}),
        json!({"type": "patternCircular", "count": 2, "angle": 360, "axis": "Z", "bodies": ["body1"]}),
        json!({"type": "mirror", "plane": {"name": "YZ"}, "bodies": ["body1"]}),
        json!({"type": "mirror", "plane": "YZ"}),
        json!({"type": "simplifyMesh", "tolerance": 1}),
        json!({"type": "cleanUp", "body": "body1"}),
    ];
    assert_each_refuses(&reply, *ntri, cases);
}

#[test]
fn a_mirror_naming_a_scan_beside_a_solid_leaves_the_solid_unmirrored() {
    let (path, _) = dense_stl();
    let reply = import_file(path, "stl").unwrap();
    let r = build(vec![
        scan_feature(&reply),
        json!({"id": "b", "type": "box", "length": 10, "width": 10, "height": 10}),
        json!({"id": "mv", "type": "move", "dx": 100, "dy": 0, "dz": 0, "rx": 0, "ry": 0, "rz": 0, "bodies": ["body2"]}),
        json!({"id": "op", "type": "mirror", "plane": {"name": "YZ"}, "bodies": ["body2", "body1"]}),
    ]);
    let err = r.errors.iter().find(|e| e.wire()["feature_id"] == "op").expect("the scan target refuses");
    assert!(err.wire().to_string().contains("is a reference scan"), "{:?}", err.wire());
    let bodies = payloads(&r);
    let solid = bodies.iter().find(|b| b.fields.get("scan") != Some(&json!(true))).expect("the box");
    let xs = solid.positions.chunks(3).map(|p| p[0]);
    let (lo, hi) = xs.fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)));
    assert!(hi - lo < 10.5, "the box was mirrored before the refusal: x {lo}..{hi}");
}

#[test]
fn an_unnamed_cleanup_passes_over_a_scan() {
    let (path, ntri) = dense_stl();
    let reply = import_file(path, "stl").unwrap();
    let r = build(vec![scan_feature(&reply), json!({"id": "op", "type": "cleanUp"})]);
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| e.wire()).collect::<Vec<_>>());
    assert!(r.bodies[0].scan);
    assert_eq!(payloads(&r)[0].indices.len() / 3, *ntri);
}

#[test]
fn a_copy_of_a_scan_is_a_scan() {
    let (path, ntri) = dense_stl();
    let reply = import_file(path, "stl").unwrap();
    let r =
        build(vec![scan_feature(&reply), json!({"id": "dup", "type": "duplicate", "dx": 300, "bodies": ["body1"]})]);
    assert!(r.errors.is_empty(), "{:?}", r.errors.iter().map(|e| e.wire()).collect::<Vec<_>>());
    assert_eq!(r.bodies.len(), 2);
    assert!(r.bodies.iter().all(|b| b.scan), "the copy keeps the scan flag");
    let bodies = payloads(&r);
    assert!(bodies.iter().all(|b| b.fields.get("scan") == Some(&json!(true)) && b.indices.len() / 3 == *ntri));

    let r = build(vec![
        scan_feature(&reply),
        json!({"id": "dup", "type": "duplicate", "dx": 300, "bodies": ["body1"]}),
        json!({"id": "op", "type": "press-pull", "distance": 1, "body": "body2",
               "face": {"kind": "face", "by": "normal", "dir": [0, 0, 1], "body": "body2"}}),
    ]);
    let err = r.errors.iter().find(|e| e.wire()["feature_id"] == "op").expect("press/pull on the copy fails");
    assert!(err.wire().to_string().contains("is a reference scan"), "{:?}", err.wire());
}

#[test]
fn step_leaves_a_scan_out_and_stl_keeps_its_triangles() {
    use fundacad_geom::export::export_built;
    let (path, ntri) = dense_stl();
    let reply = import_file(path, "stl").unwrap();
    let doc = json!({"version": 1, "parameters": {}});
    let r = build(vec![scan_feature(&reply), json!({"id": "b", "type": "box", "length": 4, "width": 4, "height": 4})]);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let out = |name: &str| scratch().join(name).to_string_lossy().into_owned();
    let export = |format: &str, file: &str, body: Option<&str>| {
        let mut req = Map::new();
        if let Some(b) = body {
            req.insert("body".into(), json!(b));
        }
        export_built(&req, &doc, format, &out(file), &r.bodies, &r.errors)
    };

    let m = export("step", "both.step", None);
    assert!(m.get("error").is_none(), "{m:?}");
    assert!(m["warnings"].to_string().contains("is a reference scan"), "{m:?}");

    let m = export("step", "scan.step", Some("body1"));
    assert!(m["error"].to_string().contains("is a reference scan"), "{m:?}");

    let m = export("stl", "scan.stl", Some("body1"));
    assert!(m.get("error").is_none(), "{m:?}");
    let len = std::fs::metadata(out("scan.stl")).unwrap().len() as usize;
    assert!(len >= 50 * ntri, "{len} bytes for {ntri} triangles");
}

#[test]
fn the_chunked_manifest_carries_the_scan_flag() {
    let (path, _) = dense_stl();
    let reply = import_file(path, "stl").unwrap();
    let r = build(vec![scan_feature(&reply)]);
    let JobResult::Mesh(m) = reply::mesh_result(&r.bodies, 0.1, &Map::new(), &NoWatch) else { panic!("a mesh reply") };
    assert_eq!(m.bodies[0].manifest_entry().get("scan"), Some(&json!(true)));
}

#[test]
fn an_import_without_the_flag_keeps_its_old_serialisation() {
    let f: fundacad_core::schema::Import =
        serde_json::from_value(json!({"id": "f1", "type": "import", "name": "part"})).unwrap();
    assert_eq!(f.scan, None);
    assert!(serde_json::to_value(&f).unwrap().get("scan").is_none());
}

/// `cargo test --test import_scan -- --ignored --nocapture`, the timings of a
/// two million triangle scan from file to viewport payload.
#[test]
#[ignore]
fn a_two_million_triangle_scan_measured() {
    let (v, t) = sphere(1000, 1000);
    let path = scratch().join("sphere2m.stl");
    write_stl(&path, &v, &t);
    let t0 = std::time::Instant::now();
    let reply = import_file(&path, "stl").unwrap();
    eprintln!("import {} triangles: {:?}", t.len(), t0.elapsed());
    let t0 = std::time::Instant::now();
    let r = build(vec![scan_feature(&reply)]);
    eprintln!("rebuild: {:?}", t0.elapsed());
    let t0 = std::time::Instant::now();
    let bodies = payloads(&r);
    eprintln!("payload: {:?}, {} triangles", t0.elapsed(), bodies[0].indices.len() / 3);
    let _ = std::fs::remove_file(&path);
}
