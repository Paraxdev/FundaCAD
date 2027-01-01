//! The `import` op, with the STEP product tree walk over `opencascade::xcaf`.

pub mod amf;
mod blend;
pub mod blobstore;
pub mod canonical;
pub mod dxf;
pub mod fbx;
pub mod fcstd;
pub mod gltf;
pub mod heal2d;
pub mod ifc;
pub mod limits;
pub mod mesh;
pub mod obj;
pub mod off;
pub mod packed;
pub mod packed_mesh;
mod planar_solid;
pub mod ply;
pub mod rhino;
pub mod scan;
pub mod scene;
pub mod stage;
pub mod step_refs;
pub mod svg;
pub mod threeds;
mod threemf_place;
pub mod x3d;
pub mod xbf_header;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use fundacad_core::face_colors;
use fundacad_engine::error_result;
use fundacad_protocol::JobResult;
use opencascade::primitives::Shape;
use opencascade::xcaf::{self, StepAssembly, StepLeaf, StepNote};
use serde_json::{json, Map, Value};

use crate::kernel::{self, Kind};
use blobstore::BlobStore;
pub use packed::unpack_step;

pub const MAX_IMPORT_FILE_BYTES: u64 = 256 * 1024 * 1024;
pub const MAX_IMPORT_BREP_FILE_BYTES: u64 = 1024 * 1024 * 1024;

pub fn import_size_cap(fmt: &str) -> u64 {
    if matches!(fmt, "step" | "stp" | "stpz" | "xbf" | "brep" | "iges" | "igs" | "fcstd") {
        limits::current().brep_bytes()
    } else {
        limits::current().file_bytes
    }
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Control and format characters out, ends trimmed.
fn clean(name: &str) -> String {
    name.chars()
        .filter(|&c| {
            !c.is_control()
                && !matches!(c, '\u{ad}' | '\u{600}'..='\u{605}' | '\u{61c}' | '\u{6dd}' | '\u{70f}'
                    | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
                    | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206f}' | '\u{feff}'
                    | '\u{fff9}'..='\u{fffb}' | '\u{e000}'..='\u{f8ff}')
        })
        .collect::<String>()
        .trim()
        .to_string()
}

pub struct Imported {
    pub shape: Shape,
    pub fields: Map<String, Value>,
}

/// Each sentence is led by the name the build gives its body. `names` is empty for a
/// one body file, which the feature names.
fn repair_notes(asm: &StepAssembly, names: &[String], turned: &[StepNote]) -> Vec<Value> {
    let mut owned: HashMap<usize, usize> = HashMap::new();
    for leaf in &asm.leaves {
        *owned.entry(leaf.node).or_default() += 1;
    }
    let mut out: Vec<Value> = Vec::new();
    for note in asm.notes.iter().chain(turned) {
        let text = match names.get(note.node) {
            None => note.text.clone(),
            Some(name) => match note.leaf.filter(|_| owned.get(&note.node).is_some_and(|&n| n > 1)) {
                Some(leaf) => {
                    let nth =
                        asm.leaves[..=leaf.min(asm.leaves.len() - 1)].iter().filter(|l| l.node == note.node).count();
                    format!("{name} {nth}: {}", note.text)
                }
                None => format!("{name}: {}", note.text),
            },
        };
        // a product placed twice says its piece twice
        if !out.iter().any(|v| v.as_str() == Some(text.as_str())) {
            out.push(json!(text));
        }
    }
    out
}

fn turned_text(n: usize) -> String {
    if n == 1 {
        "1 solid was inside out, its faces pointed into the material, so it was turned outward".into()
    } else {
        format!("{n} solids were inside out, their faces pointed into the material, so they were turned outward")
    }
}

/// Mesh and BREP files only, the STEP reader turns solids outward itself in `reader_turned`.
/// A shape a document already stores is kept, a face selector saved on it carries its normal.
fn outward(imported: Imported) -> Imported {
    if imported.fields.get("scan").is_some_and(|v| v == true) {
        return imported;
    }
    stage::report(stage::BUILD, -1, -1);
    let (shape, n) = crate::bench::phase("turn_outward", || kernel::turned_outward_where_clean(&imported.shape));
    if n == 0 {
        return imported;
    }
    let mut fields = imported.fields;
    let notes = fields.entry("notes").or_insert_with(|| json!([]));
    if let Some(list) = notes.as_array_mut() {
        list.push(json!(turned_text(n)));
    }
    Imported { shape, fields }
}

/// The note for solids of `shape` the STEP reader turned outward, on the body `node` and `leaf` name.
fn reader_turned(shape: &Shape, node: usize, leaf: Option<usize>) -> Option<StepNote> {
    let n = kernel::reader_turned_solids(shape);
    (n > 0).then(|| StepNote { node, leaf, text: turned_text(n) })
}

/// The leaves' canonical shapes at the first leaf that shows each, a part placed two hundred times is
/// rewritten once. Shapes that share even an edge stay on one thread, the healing writes into it.
fn canonical_leaves(leaves: &[StepLeaf]) -> HashMap<usize, Shape> {
    let mut seen = HashSet::new();
    let work: Vec<(usize, &Shape)> = leaves
        .iter()
        .enumerate()
        .filter_map(|(i, leaf)| match &leaf.product {
            Some((key, local)) => seen.insert(key.as_str()).then_some((i, local)),
            None => (kernel::count(&leaf.shape, Kind::Solid) > 0).then_some((i, &leaf.shape)),
        })
        .collect();
    let shapes: Vec<&Shape> = work.iter().map(|(_, shape)| *shape).collect();
    let (beat, token) = (crate::heartbeat::current(), crate::cancel::token());
    let groups = crate::par::touch_groups(&shapes);
    let shared = crate::par::Shared(shapes);
    let done = crate::par::map_grouped(&groups, |k| {
        let _beat = crate::heartbeat::install(beat.clone());
        let _cancel = crate::cancel::install(token.clone());
        crate::heartbeat::beat();
        crate::bench::phase("canonicalize", || canonical::canonicalize(shared.get()[k]))
    });
    done.into_iter().filter_map(|(k, shape)| Some((work[k].0, shape?))).collect()
}

/// The leaves in order as one flat compound, their products as `nodes`, one `parts` row per leaf.
/// A one body file leaves its node unnamed, `store_imported` gives it the file's name.
pub fn assembly_payload(asm: &StepAssembly) -> Imported {
    let alone = !asm.is_assembly && asm.nodes.len() == 1;
    let names: Vec<String> = asm
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            if alone {
                return String::new();
            }
            Some(clean(&n.name))
                .filter(|s| !s.is_empty())
                .or_else(|| Some(clean(&n.instance_name)).filter(|s| !s.is_empty()))
                .unwrap_or_else(|| format!("Part {}", i + 1))
        })
        .collect();
    let nodes: Vec<Value> = asm
        .nodes
        .iter()
        .zip(&names)
        .map(|(n, name)| {
            let mut m = Map::new();
            m.insert("name".into(), json!(name));
            m.insert("parent".into(), n.parent.map_or(Value::Null, |p| json!(p)));
            if let Some(c) = n.color {
                m.insert("color".into(), json!(hex(c)));
            }
            Value::Object(m)
        })
        .collect();
    type Colors = Option<Vec<Option<[u8; 3]>>>;
    let mut canonical_of: HashMap<&str, Option<(Shape, Colors)>> = HashMap::new();
    let mut leaves: Vec<Option<Shape>> = Vec::with_capacity(asm.leaves.len());
    let mut parts = Vec::with_capacity(asm.leaves.len());
    let mut turned: Vec<StepNote> = Vec::new();
    let total = asm.leaves.len() as i64;
    stage::report(stage::BUILD, 0, total);
    let mut canonical = canonical_leaves(&asm.leaves);
    for (i, leaf) in asm.leaves.iter().enumerate() {
        stage::report(stage::BUILD, i as i64, total);
        turned.extend(reader_turned(&leaf.shape, leaf.node, Some(i)));
        let mut colors = leaf.face_colors.clone();
        let mut placed = None;
        match &leaf.product {
            Some((key, local)) => {
                let done = canonical_of.entry(key).or_insert_with(|| {
                    canonical.remove(&i).map(|result| {
                        let realigned = match &colors {
                            Some(c) => canonical::realign_face_colors(local, &result, c),
                            None => None,
                        };
                        (result, realigned)
                    })
                });
                if let Some((result, realigned)) = done {
                    if let Ok(moved) = asm.place(i, result) {
                        placed = Some(moved);
                        colors = realigned.clone();
                    }
                }
            }
            None => {
                if let Some(result) = canonical.remove(&i) {
                    if let Some(c) = &colors {
                        colors = canonical::realign_face_colors(&leaf.shape, &result, c);
                    }
                    placed = Some(result);
                }
            }
        }
        let shape = placed.as_ref().unwrap_or(&leaf.shape);
        let mut part = Map::new();
        part.insert("node".into(), json!(leaf.node));
        part.insert("faces".into(), json!(kernel::count(shape, Kind::Face)));
        if let Some(colors) = &colors {
            let hexed: Vec<Option<String>> = colors.iter().map(|c| c.map(hex)).collect();
            if let Some(packed) = face_colors::encode(&hexed) {
                part.insert("faceColors".into(), json!(packed));
            }
        }
        if let Some(c) = leaf.solid_color {
            part.insert("color".into(), json!(hex(c)));
        }
        parts.push(Value::Object(part));
        leaves.push(placed);
    }
    let shape = kernel::compound(asm.leaves.iter().zip(&leaves).map(|(l, p)| p.as_ref().unwrap_or(&l.shape)));
    let mut fields = Map::new();
    fields.insert("nodes".into(), Value::Array(nodes));
    fields.insert("parts".into(), Value::Array(parts));
    let notes = repair_notes(asm, if alone { &[] } else { &names }, &turned);
    if !notes.is_empty() {
        fields.insert("notes".into(), Value::Array(notes));
    }
    Imported { shape, fields }
}

pub fn read_step(path: &Path) -> Result<Imported, String> {
    crate::par::configure_occt();
    let scan = crate::bench::phase("step_refs", || step_refs::scan(path))?;
    let source = scan.repaired.as_ref().map_or(path, |r| r.path());
    // Its own indicator, a poll on `progress` says the transfer has begun.
    let reading = crate::cancel::progress_beating();
    let progress = crate::cancel::progress_beating();
    let asm = crate::bench::phase("step_read", || {
        stage::sampling_xcaf_read(&progress, || {
            xcaf::read_step_assembly_with(source, &reading.start(), &progress.start())
        })
    })
    .map_err(|e| occt_message(&e))?;
    let mut imported = from_assembly(asm);
    for note in [scan.documents_note(), scan.note()].into_iter().flatten() {
        push_note(&mut imported.fields, note);
    }
    if scan.faces > 0 && kernel::count(&imported.shape, Kind::Face) == 0 {
        let cause = match scan.bad {
            0 => String::new(),
            n => format!(", {n} of its edges name another entity where a vertex belongs"),
        };
        return Err(format!(
            "the STEP file was read but none of its {} faces could be built{cause}. It likely comes from a faulty exporter, export it again or import an STL or OBJ of the same model.",
            scan.faces
        ));
    }
    non_empty(imported)
}

/// A read that built nothing at all would otherwise land as an empty part.
fn non_empty(imported: Imported) -> Result<Imported, String> {
    if kernel::count(&imported.shape, Kind::Face) == 0 && kernel::count(&imported.shape, Kind::Edge) == 0 {
        return Err(
            "the file was read but held no shape FundaCAD could build, it may be empty or come from a faulty exporter."
                .into(),
        );
    }
    Ok(imported)
}

fn push_note(fields: &mut Map<String, Value>, text: String) {
    if let Some(list) = fields.entry("notes").or_insert_with(|| json!([])).as_array_mut() {
        list.push(json!(text));
    }
}

/// The objects of a scene file with what its reader had to say.
fn noted(objs: Vec<mesh::MeshObject>, notes: Vec<String>) -> Result<Imported, String> {
    let mut imported = mesh::finish_objects(objs)?;
    for n in notes {
        push_note(&mut imported.fields, n);
    }
    Ok(outward(imported))
}

/// The refusal of a file past its format's size cap, with the way through.
pub fn too_large_message(fmt: &str, size: u64) -> String {
    // Binary STL is about 50 bytes a triangle, smaller only than the text formats.
    let hint = match fmt {
        "obj" | "off" | "vrml" | "x3d" | "amf" => {
            " Export the model as binary STL, often several times smaller, or decimate the mesh first."
        }
        "stl" | "3mf" | "glb" | "gltf" | "ply" | "fbx" | "3ds" | "blend" => {
            " Decimate the mesh in the app that made it and export it again."
        }
        "step" | "stp" | "stpz" | "iges" | "igs" | "brep" | "xbf" | "fcstd" => {
            " Export the assembly as several smaller files, or export a binary STL of it and import that."
        }
        _ => "",
    };
    format!(
        "file is {:.0} MiB, too large to import (limit {} MiB).{hint}",
        size as f64 / (1024.0 * 1024.0),
        import_size_cap(fmt) / (1024 * 1024)
    )
}

/// IGES, read like STEP with each free root a product.
pub fn read_iges(path: &Path) -> Result<Imported, String> {
    let progress = crate::cancel::progress_beating();
    let asm = crate::bench::phase("iges_read", || {
        stage::sampling_xcaf_read(&progress, || xcaf::read_iges_assembly_with(path, &progress.start()))
    })
    .map_err(|e| occt_message(&e))?;
    non_empty(from_assembly(asm))
}

/// An OCCT binary XCAF document, read like STEP, in millimetres.
pub fn read_xbf(path: &Path) -> Result<Imported, String> {
    const UNREADABLE: &str = "could not read the XBF file (it may be truncated or not an OCCT XBF document)";
    let opened = std::fs::File::open(path).map_err(|e| e.to_string())?;
    match xbf_header::lists_references(std::io::BufReader::new(opened)) {
        None => return Err(UNREADABLE.into()),
        Some(true) => {
            return Err("this XBF document lists other documents to load with it, which FundaCAD does not import".into())
        }
        Some(false) => {}
    }
    let progress = crate::cancel::progress_beating();
    let asm = crate::bench::phase("xbf_read", || {
        stage::sampling_xcaf_read(&progress, || xcaf::read_xbf_assembly_with(path, &progress.start()))
    })
    .map_err(|e| {
        // OCCT can fail on a damaged file with something that is neither a
        // Standard_Failure nor a std::exception, which the bridge can only call unknown.
        match occt_message(&e) {
            m if m == "unknown C++ exception" => UNREADABLE.to_string(),
            m => m,
        }
    })?;
    non_empty(from_assembly(asm))
}

/// The reader names only the solids of a part that has some, the surfaces and wires beside them join here.
fn add_loose_geometry(asm: &mut StepAssembly) {
    for (node, root) in asm.roots.iter().enumerate() {
        let (solid, loose): (Vec<Shape>, Vec<Shape>) =
            kernel::children(root).into_iter().partition(|c| kernel::count(c, Kind::Solid) > 0);
        if !solid.is_empty() {
            asm.leaves.extend(loose.into_iter().map(|shape| StepLeaf {
                node,
                shape,
                face_colors: None,
                solid_color: None,
                product: None,
            }));
        }
    }
}

fn from_assembly(mut asm: StepAssembly) -> Imported {
    stage::report(stage::BUILD, -1, -1);
    if asm.is_assembly || asm.roots.len() > 1 || asm.leaves.iter().any(|l| l.face_colors.is_some()) {
        if !asm.is_assembly {
            add_loose_geometry(&mut asm);
        }
        return crate::bench::phase("assembly_payload", || assembly_payload(&asm));
    }
    let color = asm.leaves.first().and_then(|l| l.solid_color).or_else(|| asm.nodes.first().and_then(|n| n.color));
    let mut fields = Map::new();
    if let Some(c) = color {
        fields.insert("color".into(), json!(hex(c)));
    }
    let n: usize = asm.roots.iter().map(kernel::reader_turned_solids).sum();
    let turned: Vec<StepNote> =
        (n > 0).then(|| StepNote { node: 0, leaf: None, text: turned_text(n) }).into_iter().collect();
    let notes = repair_notes(&asm, &[], &turned);
    if !notes.is_empty() {
        fields.insert("notes".into(), Value::Array(notes));
    }
    let shape = if asm.roots.len() == 1 {
        let root = asm.roots.into_iter().next().unwrap_or_else(Shape::empty);
        canonical::canonicalize(&root).unwrap_or(root)
    } else {
        canonical::canonicalize_roots(&asm.roots)
    };
    Imported { shape, fields }
}

fn is_gzip(p: &Path) -> bool {
    let mut magic = [0u8; 2];
    std::fs::File::open(p).and_then(|mut f| std::io::Read::read_exact(&mut f, &mut magic)).is_ok()
        && magic == [0x1f, 0x8b]
}

/// Unpacked when it is gzip (.wrz, .x3dz), capped at the import size limit.
fn text_maybe_gzipped(data: Vec<u8>) -> Result<String, String> {
    use std::io::Read;
    if !data.starts_with(&[0x1f, 0x8b]) {
        return Ok(String::from_utf8_lossy(&data).into_owned());
    }
    let cap = limits::current().file_bytes;
    let mut out = Vec::new();
    flate2::read::GzDecoder::new(data.as_slice())
        .take(cap + 1)
        .read_to_end(&mut out)
        .map_err(|e| format!("couldn't unpack this gzip file ({e})"))?;
    if out.len() as u64 > cap {
        return Err(format!("the file unpacks past {} MiB, too large to import", cap / (1024 * 1024)));
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn occt_message(e: &opencascade::Error) -> String {
    match e {
        opencascade::Error::Occt(m) => m.clone(),
        other => other.to_string(),
    }
}

/// Stores the geometry and answers `{geom, solid, faces, name, color?, nodes?, parts?, notes?}`.
pub fn import_geometry(path: &str, fmt: &str, store: &BlobStore) -> Result<Map<String, Value>, String> {
    import_geometry_in(path, fmt, store, None)
}

/// `unit` is what the user said a glTF, VRML or X3D file is in: `mm`, `cm`, `m` or `inch`.
/// Without one those read as metres, the spec.
pub fn import_geometry_in(
    path: &str,
    fmt: &str,
    store: &BlobStore,
    unit: Option<&str>,
) -> Result<Map<String, Value>, String> {
    let mm_per_unit = unit.map(mesh::mm_per_unit_name).transpose()?;
    let fmt = fmt.to_lowercase();
    let p = Path::new(path);
    let size = std::fs::metadata(p).map_or(0, |m| m.len());
    let cap = import_size_cap(&fmt);
    if size > cap {
        return Err(too_large_message(&fmt, size));
    }
    fundacad_engine::sysmem::refuse_if_memory_is_short(size, None)?;
    stage::report(stage::READ, -1, -1);
    if !matches!(fmt.as_str(), "step" | "stp" | "stpz" | "vrml" | "x3d" | "blend") && is_gzip(p) {
        return Err(format!(
            "this {} file is gzip compressed, only STEP, VRML and X3D import compressed. Unpack it and import the file inside.",
            fmt.to_uppercase()
        ));
    }
    let imported = match fmt.as_str() {
        "step" | "stp" | "stpz" => match unpack_step(p, limits::current().brep_bytes())? {
            Some(unpacked) => {
                let size = std::fs::metadata(unpacked.path()).map_or(0, |m| m.len());
                fundacad_engine::sysmem::refuse_if_memory_is_short(size, None)?;
                read_step(unpacked.path())?
            }
            None => read_step(p)?,
        },
        "xbf" => read_xbf(p)?,
        "iges" | "igs" => read_iges(p)?,
        "fcstd" => fcstd::read_fcstd(p)?,
        "3dm" => outward(rhino::read_3dm(p)?),
        "ifc" => outward(ifc::import_ifc(&std::fs::read(p).map_err(|e| e.to_string())?)?),
        "brep" => outward(Imported { shape: Shape::read_brep_text(p).map_err(|e| e.to_string())?, fields: Map::new() }),
        "stl" | "3mf" | "obj" => {
            let peek = mesh::peek_triangle_count(p, &fmt)?.filter(|&n| n > limits::current().triangles);
            if let Some(ntri) = peek {
                scan::admit(ntri)?;
            }
            if fmt == "obj" {
                obj::read_obj(p, store)?
            } else if fmt == "stl" {
                outward(mesh::import_stl(p)?)
            } else if peek.is_some() {
                let (pos, idx) = mesh::read_triangles(p, &fmt)?;
                outward(mesh::sew_or_scan(&pos, &idx)?)
            } else {
                outward(mesh::read_3mf(p)?)
            }
        }
        "glb" => {
            let data = std::fs::read(p).map_err(|e| e.to_string())?;
            let (json, bin) = gltf::split_glb(&data)?;
            mesh::read_gltf(&json, &[std::borrow::Cow::Borrowed(bin)], mm_per_unit, p, store)?
        }
        "gltf" => {
            let (json, buffers) = gltf::load_gltf(p)?;
            mesh::read_gltf(&json, &buffers, mm_per_unit, p, store)?
        }
        "blend" => blend::read_blend(p, store)?,
        "ply" | "off" => {
            let data = std::fs::read(p).map_err(|e| e.to_string())?;
            let obj =
                if fmt == "ply" { ply::read_ply(&data)? } else { off::read_off(&String::from_utf8_lossy(&data))? };
            outward(mesh::finish_objects(vec![obj])?)
        }
        "vrml" | "x3d" => {
            let text = text_maybe_gzipped(std::fs::read(p).map_err(|e| e.to_string())?)?;
            let (objs, notes) =
                if fmt == "vrml" { x3d::read_vrml(&text, mm_per_unit)? } else { x3d::read_x3d(&text, mm_per_unit)? };
            noted(objs, notes)?
        }
        "amf" => {
            let (objs, notes) = amf::read_amf(std::fs::read(p).map_err(|e| e.to_string())?)?;
            noted(objs, notes)?
        }
        "fbx" => {
            let (objs, notes) = fbx::read_fbx(&std::fs::read(p).map_err(|e| e.to_string())?)?;
            noted(objs, notes)?
        }
        "3ds" => outward(mesh::finish_objects(threeds::read_3ds(&std::fs::read(p).map_err(|e| e.to_string())?)?)?),
        "dxf" => return import_dxf(p, store),
        "svg" => return import_svg(p),
        other => return Err(format!("unsupported import format: {other}")),
    };
    let mut out = store_imported(imported, p, store)?;
    if let (Some(u), "glb" | "gltf" | "vrml" | "x3d") = (unit, fmt.as_str()) {
        out.insert("unit".into(), json!(u));
    }
    Ok(out)
}

/// A DXF answers its lines and curves as `sketches`, one per layer, for the
/// caller to add as sketch features, and its 3D faces as stored geometry.
fn import_dxf(p: &Path, store: &BlobStore) -> Result<Map<String, Value>, String> {
    let read = dxf::read_dxf(&std::fs::read(p).map_err(|e| e.to_string())?)?;
    if read.sketches.is_empty() && read.objects.is_empty() {
        let mut msg = "this DXF has no lines, curves or 3D faces in model space".to_string();
        if let Some(n) = read.notes.iter().find(|n| n.contains("ACIS")) {
            msg.push_str(&format!(", and {n}"));
        }
        return Err(msg);
    }
    let mut out = if read.objects.is_empty() {
        let mut m = Map::new();
        m.insert("name".into(), json!(body_name(p)));
        m
    } else {
        store_imported(outward(mesh::finish_objects(read.objects)?), p, store)?
    };
    let mut notes: Vec<Value> = out.remove("notes").and_then(|v| v.as_array().cloned()).unwrap_or_default();
    notes.extend(read.notes.into_iter().map(Value::from));
    if !notes.is_empty() {
        out.insert("notes".into(), Value::Array(notes));
    }
    if !read.sketches.is_empty() {
        let sketches: Vec<Value> =
            read.sketches.into_iter().map(|(name, entities)| json!({"name": name, "entities": entities})).collect();
        out.insert("sketches".into(), Value::Array(sketches));
    }
    out.insert("unit".into(), json!(read.unit));
    Ok(out)
}

/// An SVG answers `sketches` only, each with `fillRule: "evenodd"` when its
/// outlines were healed into the boundary of the filled area.
fn import_svg(p: &Path) -> Result<Map<String, Value>, String> {
    let read = svg::read_svg(&std::fs::read(p).map_err(|e| e.to_string())?)?;
    if read.sketches.is_empty() {
        let mut msg = "this SVG has no paths or shapes to import".to_string();
        if let Some(n) = read.notes.first() {
            msg.push_str(&format!(", {n}"));
        }
        return Err(msg);
    }
    let name = body_name(p);
    let sketches: Vec<Value> = read
        .sketches
        .into_iter()
        .map(|s| {
            let mut v = json!({"name": s.name.unwrap_or_else(|| name.clone()), "entities": s.entities});
            if s.evenodd {
                v["fillRule"] = json!("evenodd");
            }
            v
        })
        .collect();
    let mut out = Map::new();
    out.insert("name".into(), json!(name));
    if !read.notes.is_empty() {
        out.insert("notes".into(), json!(read.notes));
    }
    out.insert("sketches".into(), Value::Array(sketches));
    out.insert("unit".into(), json!("mm"));
    Ok(out)
}

fn store_imported(mut imported: Imported, p: &Path, store: &BlobStore) -> Result<Map<String, Value>, String> {
    stage::report(stage::STORE, -1, -1);
    let scan = imported.fields.contains_key("scan");
    let packed = scan.then(|| crate::bench::phase("pack", || packed_mesh::pack(&imported.shape))).flatten();
    let stored = || crate::bench::phase("to_bin", || xcaf::to_bin_v3(&imported.shape));
    let bytes = packed.map_or_else(stored, Ok).map_err(|e| {
        format!(
            "could not store the imported geometry ({e}). Check free disk space and permissions on the FundaCAD data directory."
        )
    })?;
    let geom = crate::bench::phase("blob_put", || store.put_bytes(&bytes)).map_err(|e| {
        format!(
            "could not store the imported geometry ({e}). Check free disk space and permissions on the FundaCAD data directory."
        )
    })?;
    let name = body_name(p);
    if let Some([Value::Object(node)]) =
        imported.fields.get_mut("nodes").and_then(Value::as_array_mut).map(Vec::as_mut_slice)
    {
        if node.get("name") == Some(&json!("")) {
            node.insert("name".into(), json!(name));
        }
    }
    let mut out = Map::new();
    out.insert("geom".into(), json!(geom));
    out.insert("solid".into(), json!(kernel::count(&imported.shape, Kind::Solid) > 0));
    out.insert("faces".into(), json!(kernel::count(&imported.shape, Kind::Face)));
    out.insert("name".into(), json!(name));
    for (k, v) in imported.fields {
        out.insert(k, v);
    }
    Ok(out)
}

/// The file name without its extension, and without the inner one of a
/// gzip copy (part.step.gz, part.wrl.gz).
fn body_name(p: &Path) -> String {
    let file = p.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let mut stem = Path::new(&file).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if file.to_lowercase().ends_with(".gz") {
        if let Some(inner) = Path::new(&stem).file_stem().map(|s| s.to_string_lossy().into_owned()) {
            stem = inner;
        }
    }
    if stem.is_empty() {
        "Imported".into()
    } else {
        stem
    }
}

/// A request carries a `path` the engine reads, or the file as base64 `data` with its `name`
/// for a client that has bytes and no path, like a file dropped on a browser tab.
pub fn import_result(req: &Map<String, Value>) -> JobResult {
    let fmt = req.get("format").and_then(Value::as_str);
    let path = req.get("path").and_then(Value::as_str);
    let data = req.get("data").and_then(Value::as_str);
    let Some(fmt) = fmt.filter(|_| path.is_some() || data.is_some()) else {
        return error_result("import: a request needs a path or data, and a format");
    };
    let result = BlobStore::open(blobstore::default_root())
        .map_err(|e| {
            format!(
                "could not store the imported geometry ({e}). Check free disk space and permissions on the FundaCAD data directory."
            )
        })
        .and_then(|store| {
            let unit = req.get("unit").and_then(Value::as_str);
            match (path, data) {
                (Some(path), _) => import_geometry_in(path, fmt, &store, unit),
                (None, Some(data)) => {
                    let name = req.get("name").and_then(Value::as_str).unwrap_or("");
                    import_bytes(name, data, fmt, &store, unit)
                }
                (None, None) => unreachable!(),
            }
        });
    match result {
        Ok(m) => JobResult::Json(m),
        Err(message) => error_result(&message),
    }
}

/// A file name safe to create on any filesystem, keeping everything else so
/// the import is named after what the user dropped.
fn spool_name(name: &str, fmt: &str) -> String {
    let base = name.trim().rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String =
        base.chars().map(|c| if c.is_control() || r#"<>:"|?*"#.contains(c) { '_' } else { c }).collect();
    let cleaned = cleaned.trim_end_matches(['.', ' ']).to_string();
    if cleaned.trim_matches('.').is_empty() {
        format!("imported.{fmt}")
    } else if is_reserved_on_windows(&cleaned) {
        format!("_{cleaned}")
    } else {
        cleaned
    }
}

/// CON.stl and friends name a device on Windows whatever the extension.
fn is_reserved_on_windows(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit())
}

#[cfg(test)]
mod spool_tests {
    use super::spool_name;

    #[test]
    fn a_dropped_name_is_kept_unless_the_filesystem_cannot_hold_it() {
        assert_eq!(spool_name("part.step", "step"), "part.step");
        assert_eq!(spool_name(r"C:\in\a:b?.stl", "stl"), "a_b_.stl");
        assert_eq!(spool_name("...", "stl"), "imported.stl");
        for reserved in ["CON.stl", "con.STL", "nul.tar.step", "COM1.stl", "lpt9.3mf", "AUX"] {
            assert!(spool_name(reserved, "stl").starts_with('_'), "{reserved}");
        }
        for fine in ["CONSOLE.stl", "COMX.stl", "com10.stl", "my con.stl"] {
            assert_eq!(spool_name(fine, "stl"), fine);
        }
    }
}

fn import_bytes(
    name: &str,
    data: &str,
    fmt: &str,
    store: &BlobStore,
    unit: Option<&str>,
) -> Result<Map<String, Value>, String> {
    use base64::Engine as _;
    use std::io::Write as _;
    let file = spool_name(name, fmt);
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.as_bytes())
        .map_err(|e| format!("{file} arrived damaged ({e})"))?;
    let staging = |e: std::io::Error| format!("could not stage {file} for import ({e})");
    let dir = tempfile::Builder::new().prefix("fundacad-drop-").tempdir().map_err(staging)?;
    let path = dir.path().join(&file);
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .and_then(|mut f| f.write_all(&bytes))
        .map_err(staging)?;
    import_geometry_in(&path.to_string_lossy(), fmt, store, unit)
}

pub fn blob_result(op: &str, req: &Map<String, Value>) -> JobResult {
    let result = BlobStore::open(blobstore::default_root())
        .map_err(|e| format!("the geometry store cannot be opened ({e})"))
        .and_then(|store| blobstore::blob_op(op, req, &store));
    match result {
        Ok(m) => JobResult::Json(m),
        Err(message) => error_result(&message),
    }
}

/// The `migrateGeometry` op.
pub fn migrate_result(req: &Map<String, Value>) -> JobResult {
    let items = req.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
    match BlobStore::open(blobstore::default_root()) {
        Ok(store) => match crate::features::import::migrate_geometry(&items, &store) {
            Value::Object(m) => JobResult::Json(m),
            _ => error_result("migrateGeometry produced no result"),
        },
        Err(e) => error_result(&format!(
            "could not store the imported geometry ({e}). Check free disk space and permissions on the FundaCAD data directory."
        )),
    }
}
