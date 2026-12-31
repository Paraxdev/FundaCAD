//! The `export` and `import` ops through the engine's request loop, the way a
//! client sends them: JSON text in, the reply envelope out.

use fundacad_engine::{Engine, Outbox};
use fundacad_geom::jobs::GeomJobs;
use fundacad_protocol::Message;
use serde_json::{json, Value};
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

struct Channel(Mutex<Sender<Message>>);

impl Outbox for Channel {
    fn send(&self, msgs: &mut dyn Iterator<Item = Message>) -> io::Result<()> {
        let tx = self.0.lock().unwrap();
        for m in msgs {
            let _ = tx.send(m);
        }
        Ok(())
    }
}

struct Client {
    engine: Engine,
    rx: Receiver<Message>,
}

impl Client {
    fn new() -> Client {
        let (tx, rx) = channel();
        Client { engine: Engine::start(GeomJobs, Arc::new(Channel(Mutex::new(tx)))), rx }
    }

    fn call(&self, req: Value) -> Value {
        self.engine.handle(Message::Text(req.to_string()));
        loop {
            let Message::Text(t) = self.rx.recv().unwrap() else { continue };
            let v: Value = serde_json::from_str(&t).unwrap();
            if v.get("ok").is_some() {
                return v;
            }
        }
    }
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fundacad-ops-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// One blob store for the whole binary: the variable is process wide and tests run in parallel, so a test
/// pointing it elsewhere pulls the store from under another between its import and its export.
fn blob_dir() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| std::env::set_var("FUNDACAD_BLOB_DIR", scratch("blobs")));
}

fn two_bodies() -> Value {
    json!({"features": [
        {"id": "a", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "b", "type": "sphere", "radius": 4},
        {"id": "m", "type": "move", "x": 30},
    ]})
}

fn p(dir: &PathBuf, file: &str) -> String {
    dir.join(file).to_string_lossy().into_owned()
}

fn glb_json(path: &str) -> Value {
    let raw = std::fs::read(path).unwrap();
    let len = u32::from_le_bytes(raw[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&raw[20..20 + len]).unwrap()
}

#[test]
fn export_writes_every_mesh_format() {
    let c = Client::new();
    let dir = scratch("formats");
    let stl = p(&dir, "part.stl");
    let r = c.call(json!({"id": 1, "op": "export", "document": two_bodies(), "format": "stl", "path": stl}));
    assert_eq!(r, json!({"id": 1, "ok": true, "result": {"path": stl}}));
    let raw = std::fs::read(&stl).unwrap();
    let ntri = u32::from_le_bytes(raw[80..84].try_into().unwrap()) as usize;
    assert!(ntri > 12 && raw.len() == 84 + 50 * ntri, "{ntri}");

    let ascii = p(&dir, "part_ascii.stl");
    let r = c.call(json!({"id": 2, "op": "export", "document": two_bodies(), "format": "stl", "path": ascii,
        "mesh": {"binary": false, "unit": "cm", "surfaceDeviation": 0.5}}));
    assert_eq!(r["ok"], true, "{r}");
    let text = std::fs::read_to_string(&ascii).unwrap();
    assert!(text.starts_with("solid FundaCAD\nfacet normal "));
    assert!(text.contains("vertex 5.000000e-01 "), "positions are in centimetres");

    let threemf = p(&dir, "part.3mf");
    let r = c.call(json!({"id": 3, "op": "export", "document": two_bodies(), "format": "3mf", "path": threemf,
        "mesh": {"unit": "in", "maxEdgeLength": 2}}));
    assert_eq!(r["ok"], true, "{r}");
    let mut z = zip::ZipArchive::new(std::fs::File::open(&threemf).unwrap()).unwrap();
    let mut model = String::new();
    io::Read::read_to_string(&mut z.by_name("3D/3dmodel.model").unwrap(), &mut model).unwrap();
    assert!(model.contains("<model unit=\"inch\""));

    let glb = p(&dir, "part.glb");
    let doc = two_bodies();
    let r = c.call(json!({"id": 4, "op": "export", "document": doc, "format": "glb", "path": glb,
        "palette": [{"color": "#ff0000"}, {"color": "00ff00"}], "bodyColors": {"body2": 1}}));
    assert_eq!(r["ok"], true, "{r}");
    let j = glb_json(&glb);
    let names: Vec<&str> = j["meshes"].as_array().unwrap().iter().map(|m| m["name"].as_str().unwrap()).collect();
    assert_eq!(names.len(), 2);
    let colors: Vec<&Value> =
        j["materials"].as_array().unwrap().iter().map(|m| &m["pbrMetallicRoughness"]["baseColorFactor"]).collect();
    assert_eq!(colors[0], &json!([1.0, 0.0, 0.0, 1.0]));
    assert_eq!(colors[1], &json!([0.0, 1.0, 0.0, 1.0]));
}

#[test]
fn export_one_body_separate_bodies_and_refusals() {
    let c = Client::new();
    let dir = scratch("separate");
    let base = p(&dir, "parts.step");
    let r = c.call(
        json!({"id": 1, "op": "export", "document": two_bodies(), "format": "step", "path": base, "separate": true}),
    );
    assert_eq!(r["ok"], true, "{r}");
    let folder = p(&dir, "parts");
    assert_eq!(r["result"]["path"], folder);
    let paths = r["result"]["paths"].as_array().unwrap();
    assert_eq!(paths.len(), 2);
    for f in paths {
        assert!(std::fs::metadata(f.as_str().unwrap()).unwrap().len() > 1000);
    }
    let again = c.call(
        json!({"id": 2, "op": "export", "document": two_bodies(), "format": "step", "path": base, "separate": true}),
    );
    assert_eq!(
        again,
        json!({"id": 2, "ok": false, "error": {"message":
            "parts already exists, the separate-bodies export writes a folder of that name. Choose another name, or move the existing folder."}})
    );

    let one = p(&dir, "one.stl");
    let r = c
        .call(json!({"id": 3, "op": "export", "document": two_bodies(), "format": "stl", "path": one, "body": "nope"}));
    assert_eq!(r["error"]["message"], "body 'nope' not found to export");

    let r = c.call(json!({"id": 4, "op": "export", "document": two_bodies(), "format": "obj", "path": one}));
    assert_eq!(r["error"]["message"], "unknown export format: obj");

    let broken = json!({"features": [{"id": "x", "type": "box", "length": 0, "width": 1, "height": 1}]});
    let r = c.call(json!({"id": 5, "op": "export", "document": broken, "format": "stl", "path": one}));
    assert_eq!(
        r,
        json!({"id": 5, "ok": false, "error": {"message": "Box: length must be greater than 0 (got 0)", "feature_id": "x"}})
    );

    let partly = json!({"features": [
        {"id": "a", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "s", "type": "shell", "thickness": 0},
    ]});
    let r = c.call(json!({"id": 6, "op": "export", "document": partly, "format": "stl", "path": one}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["result"]["warnings"][0]["feature_id"], "s");
}

/// A second name for the old file keeps its bytes only when the export writes another file and moves it over.
#[test]
fn an_export_over_a_file_leaves_the_old_bytes_alone_until_it_is_whole() {
    let c = Client::new();
    let dir = scratch("replace");
    for (n, format) in ["stl", "3mf", "3mf-project", "glb", "step"].iter().enumerate() {
        let (path, old) = (p(&dir, &format!("part.{n}")), p(&dir, &format!("old.{n}")));
        std::fs::write(&path, b"the old part").unwrap();
        std::fs::hard_link(&path, &old).unwrap();
        for body in [json!(null), json!("body1")] {
            let r = c.call(json!({"id": n, "op": "export", "document": two_bodies(), "format": format, "path": path,
                "body": body}));
            assert_eq!(r["ok"], true, "{r}");
            assert!(std::fs::metadata(&path).unwrap().len() > 100, "{format}");
        }
        assert_eq!(std::fs::read(&old).unwrap(), b"the old part", "{format}");
    }
    let r = c.call(json!({"id": 9, "op": "export", "document": two_bodies(), "format": "stl",
        "path": p(&dir, "none/part.stl")}));
    assert!(r["error"]["message"].as_str().unwrap().contains("part.stl"), "{r}");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 10, "a half written file is left");
}

#[test]
fn a_failed_export_of_separate_bodies_does_not_block_the_next_one() {
    let c = Client::new();
    let dir = scratch("separate-again");
    let path = p(&dir, "parts.stl");
    let export = |format: &str| {
        c.call(json!({"id": 1, "op": "export", "document": two_bodies(), "format": format, "path": path,
            "separate": true}))
    };
    assert_eq!(export("nope")["error"]["message"], "unknown export format: nope");
    let r = export("stl");
    assert_eq!(r["result"]["paths"].as_array().map(Vec::len), Some(2), "{r}");
}

#[test]
fn step_round_trips_through_export_and_import() {
    blob_dir();
    let c = Client::new();
    let dir = scratch("roundtrip");
    let path = p(&dir, "Model Two.step");
    let r = c.call(json!({"id": 1, "op": "export", "document": two_bodies(), "format": "step", "path": path}));
    assert_eq!(r["ok"], true, "{r}");
    let r = c.call(json!({"id": 2, "op": "import", "format": "step", "path": path}));
    assert_eq!(r["ok"], true, "{r}");
    let res = &r["result"];
    assert_eq!(res["name"], "Model Two");
    assert_eq!(res["solid"], true);
    assert_eq!(res["faces"], 7);
    assert_eq!(res["nodes"][0], json!({"name": "Model Two", "parent": null}));
    assert_eq!(res["nodes"].as_array().unwrap().len(), 3);
    assert_eq!(res["parts"].as_array().unwrap().len(), 2);
    let blob = std::env::var("FUNDACAD_BLOB_DIR").unwrap();
    let geom = res["geom"].as_str().unwrap();
    assert!(PathBuf::from(blob).join(format!("{geom}.bbrep")).exists());

    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/asm_colors.step");
    let r = c.call(json!({"id": 3, "op": "import", "format": "STEP", "path": fixture}));
    assert_eq!(r["result"]["parts"][0], json!({"node": 1, "faces": 6, "color": "#e51919"}));

    let r = c.call(json!({"id": 4, "op": "import", "format": "dwg", "path": fixture}));
    assert_eq!(r, json!({"id": 4, "ok": false, "error": {"message": "unsupported import format: dwg"}}));
}

#[test]
fn an_import_sent_as_bytes_reads_like_one_sent_by_path() {
    use base64::Engine as _;
    blob_dir();
    let c = Client::new();
    let dir = scratch("bytes");
    let path = p(&dir, "two.step");
    let r = c.call(json!({"id": 1, "op": "export", "document": two_bodies(), "format": "step", "path": path}));
    assert_eq!(r["ok"], true, "{r}");
    let data = base64::engine::general_purpose::STANDARD.encode(std::fs::read(&path).unwrap());
    let r = c.call(
        json!({"id": 2, "op": "import", "format": "step", "name": "Dropped \u{00dc}ber: part.step", "data": data}),
    );
    assert_eq!(r["ok"], true, "{r}");
    let res = &r["result"];
    assert_eq!(res["name"], "Dropped \u{00dc}ber_ part");
    assert_eq!(res["faces"], 7);
    assert_eq!(res["parts"].as_array().unwrap().len(), 2);
    let spool = format!("fundacad-drop-{}-", std::process::id());
    let left: Vec<_> = std::fs::read_dir(std::env::temp_dir())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(&spool))
        .collect();
    assert!(left.is_empty(), "spool left behind: {left:?}");

    let r = c.call(json!({"id": 3, "op": "import", "format": "stl", "name": "x.stl", "data": "not base64 !!"}));
    assert_eq!(r["ok"], false, "{r}");
    assert!(r["error"]["message"].as_str().unwrap().contains("x.stl"), "{r}");
    let r = c.call(json!({"id": 4, "op": "import", "format": "stl"}));
    assert_eq!(
        r,
        json!({"id": 4, "ok": false, "error": {"message": "import: a request needs a path or data, and a format"}})
    );

    let gz = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/asm_colors.step.gz");
    let data = base64::engine::general_purpose::STANDARD.encode(std::fs::read(gz).unwrap());
    let r = c.call(json!({"id": 5, "op": "import", "format": "step", "name": "asm_colors.step.gz", "data": data}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["result"]["name"], "asm_colors");

    let wrl = "#VRML V2.0 utf8\nShape { geometry IndexedFaceSet { coord Coordinate { point [ \
        0 0 0, 0.01 0 0, 0.01 0.01 0, 0 0.01 0, 0 0 0.01, 0.01 0 0.01, 0.01 0.01 0.01, 0 0.01 0.01 ] } \
        coordIndex [ 0 3 2 1 -1, 4 5 6 7 -1, 0 1 5 4 -1, 1 2 6 5 -1, 2 3 7 6 -1, 3 0 4 7 -1 ] } }\n";
    let data = base64::engine::general_purpose::STANDARD.encode(wrl);
    let r = c.call(json!({"id": 6, "op": "import", "format": "vrml", "name": "cube.wrl", "data": data, "unit": "cm"}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["result"]["unit"], "cm");
}

/// Every undirected edge of the model's triangles, with how many use it.
fn edge_uses(model: &str) -> std::collections::HashMap<(u32, u32), usize> {
    let mut uses = std::collections::HashMap::new();
    for tri in model.split("<triangle ").skip(1) {
        let v: Vec<u32> = ["v1=\"", "v2=\"", "v3=\""]
            .iter()
            .map(|k| {
                let at = tri.find(k).unwrap() + k.len();
                tri[at..at + tri[at..].find('"').unwrap()].parse().unwrap()
            })
            .collect();
        for (a, b) in [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] {
            *uses.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    uses
}

#[test]
fn a_3mf_body_is_one_closed_shell() {
    let c = Client::new();
    let dir = scratch("closed3mf");
    for (i, mesh) in [json!({}), json!({"maxEdgeLength": 2})].into_iter().enumerate() {
        let path = p(&dir, &format!("part{i}.3mf"));
        let r = c.call(
            json!({"id": i, "op": "export", "document": two_bodies(), "format": "3mf", "path": path, "mesh": mesh}),
        );
        assert_eq!(r["ok"], true, "{r}");
        let mut z = zip::ZipArchive::new(std::fs::File::open(&path).unwrap()).unwrap();
        let mut model = String::new();
        io::Read::read_to_string(&mut z.by_name("3D/3dmodel.model").unwrap(), &mut model).unwrap();
        let open: Vec<_> = edge_uses(&model).into_iter().filter(|(_, n)| *n != 2).collect();
        assert!(open.is_empty(), "{mesh}: {} edges not shared by exactly two triangles", open.len());
    }
}

/// A revolved spike: a base on the XY plane, a short wall, a flank and a
/// rounded tip arc closing on the Z axis at `tip_x`.
fn spike(tip_x: f64) -> Value {
    json!({"features": [
        {"id": "sk", "type": "sketch", "plane": "XZ", "entities": [
            {"type": "line", "id": "base", "x1": 0, "y1": 3, "x2": 19, "y2": 3},
            {"type": "line", "id": "foot", "x1": 19, "y1": 3, "x2": 19, "y2": 5},
            {"type": "line", "id": "flank", "x1": 19, "y1": 5, "x2": 0.4326, "y2": 43.324},
            {"type": "arc", "id": "tip", "x1": 0.4326, "y1": 43.324, "x2": tip_x, "y2": 43.65, "mx": 0.27082, "my": 43.55939},
            {"type": "line", "id": "axis", "x1": tip_x, "y1": 43.65, "x2": 0, "y2": 3}]},
        {"id": "rv", "type": "revolve", "sketch": "sk", "axis": "Z", "angle": 360, "operation": "new"},
    ]})
}

#[test]
fn a_revolved_tip_ending_on_the_axis_round_trips_as_a_closed_sphere() {
    blob_dir();
    let c = Client::new();
    let dir = scratch("tip");
    // An agent's profile rounded to five places puts the tip arc's centre 1.9e-6 mm off the axis. Ending
    // 1e-5 short of the axis revolved into a hair-thin tube that came back from STEP as a hole.
    for tip_x in [0.0, 1e-5] {
        let path = p(&dir, &format!("tip{tip_x}.step"));
        let r = c.call(json!({"id": 1, "op": "export", "document": spike(tip_x), "format": "step", "path": path}));
        assert_eq!(r["ok"], true, "{r}");
        let text = std::fs::read_to_string(&path).unwrap();
        let n = |k: &str| text.matches(k).count();
        assert_eq!(n("SURFACE_OF_REVOLUTION"), 0, "{tip_x}: the tip is still a generic surface of revolution");
        assert_eq!(
            [n("PLANE("), n("CYLINDRICAL_SURFACE"), n("CONICAL_SURFACE"), n("SPHERICAL_SURFACE")],
            [1, 1, 1, 1],
            "{tip_x}: base, foot, flank and tip"
        );

        let r = c.call(json!({"id": 2, "op": "import", "format": "step", "path": path}));
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(r["result"]["faces"], 4, "{tip_x}");
        let back = json!({"features": [{"id": "imp", "type": "import", "name": "tip", "geom": r["result"]["geom"]}]});
        let model_path = p(&dir, &format!("tip{tip_x}.3mf"));
        let r = c.call(json!({"id": 3, "op": "export", "document": back, "format": "3mf", "path": model_path}));
        assert_eq!(r["ok"], true, "{r}");
        let mut z = zip::ZipArchive::new(std::fs::File::open(&model_path).unwrap()).unwrap();
        let mut model = String::new();
        io::Read::read_to_string(&mut z.by_name("3D/3dmodel.model").unwrap(), &mut model).unwrap();
        let open = edge_uses(&model).into_iter().filter(|(_, n)| *n != 2).count();
        assert_eq!(open, 0, "{tip_x}: the STEP read back is not watertight");
    }
}

#[test]
fn a_stp_export_keeps_its_name_and_upper_case_names_import() {
    blob_dir();
    let c = Client::new();
    let dir = scratch("stp");
    let path = p(&dir, "Plate.STP");
    for (id, format) in [(1, "stp"), (2, "STP"), (3, "step")] {
        let _ = std::fs::remove_file(&path);
        let r = c.call(json!({"id": id, "op": "export", "document": two_bodies(), "format": format, "path": path}));
        assert_eq!(r["ok"], true, "{format}: {r}");
        assert!(PathBuf::from(&path).is_file(), "{format}: the typed name is kept");
    }
    for (id, format) in [(4, "STP"), (5, "Step"), (6, "stp")] {
        let r = c.call(json!({"id": id, "op": "import", "format": format, "path": path}));
        assert_eq!(r["ok"], true, "{format}: {r}");
        assert_eq!(r["result"]["name"], "Plate", "{format}");
        assert_eq!(r["result"]["faces"], 7, "{format}");
    }

    let gz = p(&dir, "Plate.STEP.GZ");
    let mut z = flate2::write::GzEncoder::new(std::fs::File::create(&gz).unwrap(), flate2::Compression::fast());
    std::io::Write::write_all(&mut z, &std::fs::read(&path).unwrap()).unwrap();
    z.finish().unwrap();
    let r = c.call(json!({"id": 7, "op": "import", "format": "STEP", "path": gz}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["result"]["name"], "Plate");
    assert_eq!(r["result"]["faces"], 7);
}

fn three_boxes() -> Value {
    json!({"features": [
        {"id": "a", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "b", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "mb", "type": "move", "dx": 30, "bodies": ["body2"]},
        {"id": "c", "type": "box", "length": 10, "width": 10, "height": 10},
        {"id": "mc", "type": "move", "dx": 60, "bodies": ["body3"]},
    ]})
}

fn stl_xs(path: &str) -> (usize, Vec<f32>) {
    let raw = std::fs::read(path).unwrap();
    let n = u32::from_le_bytes(raw[80..84].try_into().unwrap()) as usize;
    let mut xs = Vec::new();
    for t in 0..n {
        let rec = &raw[84 + 50 * t..84 + 50 * (t + 1)];
        for v in 0..3 {
            let o = 12 + 12 * v;
            xs.push(f32::from_le_bytes(rec[o..o + 4].try_into().unwrap()));
        }
    }
    (n, xs)
}

#[test]
fn a_bodies_list_exports_only_those_bodies_merged_or_separate() {
    let c = Client::new();
    let dir = scratch("bodies_list");
    let merged = p(&dir, "pick.stl");
    let r = c.call(json!({"id": 1, "op": "export", "document": three_boxes(), "format": "stl", "path": merged,
        "bodies": ["body1", "body3"]}));
    assert_eq!(r["ok"], true, "{r}");
    let (n, xs) = stl_xs(&merged);
    assert_eq!(n, 24);
    assert!(xs.iter().all(|x| !(20.0..40.0).contains(x)), "body2 sits at x 25..35");
    assert!(xs.iter().any(|x| *x < 0.0) && xs.iter().any(|x| *x > 60.0));

    let base = p(&dir, "parts.stl");
    let r = c.call(json!({"id": 2, "op": "export", "document": three_boxes(), "format": "stl", "path": base,
        "bodies": ["body3", "body1"], "separate": true}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["result"]["paths"].as_array().unwrap().len(), 2);

    let step = p(&dir, "pick.step");
    let r = c.call(json!({"id": 3, "op": "export", "document": three_boxes(), "format": "step", "path": step,
        "bodies": ["body2"]}));
    assert_eq!(r["ok"], true, "{r}");

    let r = c.call(json!({"id": 4, "op": "export", "document": three_boxes(), "format": "stl", "path": merged,
        "bodies": ["body1", "nope"]}));
    assert_eq!(r["error"]["message"], "body 'nope' not found to export");

    let all = p(&dir, "all.stl");
    let r =
        c.call(json!({"id": 5, "op": "export", "document": three_boxes(), "format": "stl", "path": all, "bodies": []}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(stl_xs(&all).0, 36, "an empty list is no filter");
}
