//! The `export` op, `_export_job` of server.py with the writers of mesh_writers.py, mesh_refine.py, exporters.py
//! and export_tree.py. Not ported yet: the export mesh cache tiers and plugin mesh passes.

pub mod flat;
pub mod glb;
pub mod names;
pub mod obj;
pub mod project3mf;
pub mod pyfmt;
pub mod refine;
pub mod step;
pub mod stl;
pub mod threemf;
pub mod worn;

use std::path::{Path, PathBuf};

use fundacad_core::CadDocument;
use fundacad_engine::error_result;
use fundacad_protocol::JobResult;
use opencascade::mesh_access::MeshAccess;
use opencascade::primitives::Shape;
use serde_json::{json, Map, Value};

use crate::builder::{self, BuiltBody, Watch};
use crate::import::scene::Material;
use crate::mesh::{self, MeshParams};

pub const EXPORT_TOL: f64 = 0.02;
pub const EXPORT_ANG_TOL: f64 = 0.3;
pub const EXPORT_DENSITY_CAP_PER_FACE: usize = 200_000;
pub const EXPORT_TRIANGLE_HARD_CAP: usize = 10_000_000;
pub const EXPORT_TRIANGLE_WARN: usize = 500_000;

/// Output unit: its key, millimetres per unit and its 3MF name.
pub const UNITS: [(&str, f64, &str); 5] = [
    ("mm", 1.0, "millimeter"),
    ("cm", 10.0, "centimeter"),
    ("m", 1000.0, "meter"),
    ("in", 25.4, "inch"),
    ("ft", 304.8, "foot"),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MeshOptions {
    pub tol: f64,
    pub ang: f64,
    pub max_edge: f64,
    pub mm_per_unit: f64,
    pub unit_name: &'static str,
    pub binary: bool,
}

/// `_mesh_options`: anything absent, mistyped or non finite takes its default,
/// anything out of range is clamped.
pub fn mesh_options(mesh: Option<&Value>) -> MeshOptions {
    let empty = Map::new();
    let mesh = mesh.and_then(Value::as_object).unwrap_or(&empty);
    let num = |key: &str, default: f64, lo: f64, hi: f64| match mesh.get(key).and_then(Value::as_f64) {
        Some(v) if v.is_finite() => v.max(lo).min(hi),
        _ => default,
    };
    let unit = UNITS.iter().find(|u| mesh.get("unit").and_then(Value::as_str) == Some(u.0)).unwrap_or(&UNITS[0]);
    MeshOptions {
        tol: num("surfaceDeviation", EXPORT_TOL, 1e-4, 10.0),
        ang: num("normalDeviation", EXPORT_ANG_TOL.to_degrees(), 0.5, 90.0).to_radians(),
        max_edge: num("maxEdgeLength", 0.0, 0.0, 1e6),
        mm_per_unit: unit.1,
        unit_name: unit.2,
        binary: mesh.get("binary") != Some(&Value::Bool(false)),
    }
}

pub fn budget_refusal(ntri: usize) -> Option<String> {
    (ntri > EXPORT_TRIANGLE_HARD_CAP).then(|| {
        format!(
            "export too dense ({}+ triangles), reduce texture scale or depth, or export fewer bodies",
            pyfmt::thousands(ntri)
        )
    })
}

pub fn budget_warning(ntri: usize) -> Option<String> {
    (ntri > EXPORT_TRIANGLE_WARN).then(|| format!("export is very dense ({} triangles)", pyfmt::thousands(ntri)))
}

/// Export grade triangles of one shape: absolute deflection, the kernel's own
/// winding with reversed faces flipped, faces never welded.
pub fn export_mesh(shape: &Shape, opts: &MeshOptions) -> (Vec<f64>, Vec<u32>) {
    export_mesh_with(shape, opts, &[])
}

/// `export_mesh` with the body's plugin mesh passes displacing the faces they
/// claim, under the export density cap.
pub fn export_mesh_with(shape: &Shape, opts: &MeshOptions, passes: &[Value]) -> (Vec<f64>, Vec<u32>) {
    let m = export_faceted(shape, opts, passes, false);
    (m.positions, m.indices)
}

/// The triangles of one body, `with` what a format that draws it can keep.
#[derive(Debug, Clone, Default)]
pub struct Faceted {
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
    pub with: refine::Carried,
}

pub fn export_faceted(shape: &Shape, opts: &MeshOptions, passes: &[Value], carry: bool) -> Faceted {
    let access = MeshAccess::new(shape);
    let claims = mesh::PassClaims::resolve(shape, passes);
    let of = |display: bool| {
        let params = MeshParams {
            linear: opts.tol,
            angular: opts.ang,
            interior: 1.0,
            relative: false,
            display,
            force_remesh: false,
        };
        claims.tessellate(shape, &access, params, EXPORT_DENSITY_CAP_PER_FACE as u32)
    };
    let mut t = of(false);
    // A mesh is cut open where its texture coordinates jump, only the normals it brought hide that.
    if carry && t.uvs.is_some() {
        t = of(true);
    }
    let mut with = refine::Carried::default();
    if carry {
        with.uvs = t.uvs.unwrap_or_default();
        with.normals = t.normals.unwrap_or_default().into_iter().map(|v| v as f32).collect();
        with.faces = t.face_ids;
    }
    let (positions, indices) = if opts.max_edge > 0.0 {
        refine::cap_carrying(&t.positions, &t.indices, opts.max_edge, EXPORT_TRIANGLE_HARD_CAP, &mut with)
    } else {
        (t.positions, t.indices)
    };
    Faceted { positions, indices, with }
}

/// Positions closer than this in every coordinate, in mm, are one vertex to `weld`.
const WELD_QUANTUM: f64 = 1e-6;

/// One vertex per position, since a 3MF reader connects triangles only through shared vertices and
/// `export_mesh` gives each face its own copy. Triangles the weld collapses are dropped.
pub fn weld(positions: &[f64], indices: &[u32]) -> (Vec<f64>, Vec<u32>) {
    let (out_pos, remap) = weld_vertices(positions);
    let mut out_idx = Vec::with_capacity(indices.len());
    for t in indices.chunks_exact(3) {
        if let Some(t) = welded_triangle(&remap, t) {
            out_idx.extend_from_slice(&t);
        }
    }
    (out_pos, out_idx)
}

/// The welded positions of `weld`, and the index among them of each input vertex.
pub fn weld_vertices(positions: &[f64]) -> (Vec<f64>, Vec<u32>) {
    let mut first: std::collections::HashMap<[i64; 3], u32> = std::collections::HashMap::new();
    let mut out_pos = Vec::with_capacity(positions.len());
    let remap: Vec<u32> = positions
        .chunks_exact(3)
        .map(|p| {
            let key = [0, 1, 2].map(|k| (p[k] / WELD_QUANTUM).round() as i64);
            *first.entry(key).or_insert_with(|| {
                out_pos.extend_from_slice(p);
                (out_pos.len() / 3 - 1) as u32
            })
        })
        .collect();
    (out_pos, remap)
}

/// Triangle `t` over the welded vertices, or None when the weld collapses it.
pub fn welded_triangle(remap: &[u32], t: &[u32]) -> Option<[u32; 3]> {
    let [a, b, c] = [0, 1, 2].map(|k| remap[t[k] as usize]);
    (a != b && b != c && a != c).then_some([a, b, c])
}

/// Which group each index belongs to, the inverse of `par::share_groups`.
fn group_index(groups: &[Vec<usize>], n: usize) -> Vec<usize> {
    let mut out = vec![0; n];
    for (g, members) in groups.iter().enumerate() {
        for &i in members {
            out[i] = g;
        }
    }
    out
}

struct Failure(String);

impl<E: std::fmt::Display> From<E> for Failure {
    fn from(e: E) -> Self {
        Failure(e.to_string())
    }
}

/// A body as the export sees it.
#[derive(Clone)]
pub struct ExportBody<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub shape: &'a Shape,
    /// `"<import feature id>/<manifest node index>"` for an imported part.
    pub node_ref: Option<&'a str>,
    /// The plugin mesh pass specs on the body, displaced into its mesh.
    pub mesh_passes: &'a [Value],
    pub scan: bool,
}

pub struct Exporter<'a> {
    pub format: String,
    pub opts: MeshOptions,
    pub palette: Vec<Value>,
    pub body_colors: Map<String, Value>,
    /// Keys a project 3MF carries over its base settings, slicer presets among them.
    pub settings: Map<String, Value>,
    pub warnings: Vec<Value>,
    pub document: &'a Value,
    /// Where a file written to a folder of its own first ends up.
    home: Option<PathBuf>,
}

impl Exporter<'_> {
    fn meshes<'b>(
        &mut self,
        bodies: &[ExportBody<'b>],
        mut each: impl FnMut(&ExportBody<'b>, Faceted),
    ) -> Result<(), Failure> {
        let mut ntri = 0;
        let shapes: Vec<&Shape> = bodies.iter().map(|b| b.shape).collect();
        let groups = crate::par::share_groups(&shapes);
        let of_group: Vec<usize> = group_index(&groups, bodies.len());
        // A batch at a time in body order: the triangle budget refuses at the body that passes it, and meshing the
        // whole document up front would hold the very mesh it refuses. The refusal names the same body and count.
        for batch in (0..bodies.len()).collect::<Vec<_>>().chunks(crate::par::threads().max(1)) {
            let mut sub: Vec<Vec<usize>> = vec![Vec::new(); groups.len()];
            for &i in batch {
                sub[of_group[i]].push(i);
            }
            sub.retain(|g| !g.is_empty());
            let opts = &self.opts;
            let carry = matches!(self.format.as_str(), "glb" | "obj");
            let work = crate::par::Shared((bodies, opts));
            let meshed = crate::par::map_grouped(&sub, move |i| {
                let (bodies, opts) = *work.get();
                export_faceted(bodies[i].shape, opts, bodies[i].mesh_passes, carry)
            });
            if crate::cancel::requested() {
                return Err(cancelled());
            }
            for (i, m) in meshed {
                ntri += m.indices.len() / 3;
                if let Some(refusal) = budget_refusal(ntri) {
                    return Err(Failure(refusal));
                }
                each(&bodies[i], m);
            }
        }
        if let Some(w) = budget_warning(ntri) {
            self.warnings.push(json!({ "message": w }));
        }
        Ok(())
    }

    /// `_mesh_export`: every body merged into one soup.
    fn merged(&mut self, bodies: &[ExportBody<'_>], path: &Path) -> Result<(), Failure> {
        let mut positions = Vec::new();
        let mut indices = Vec::new();
        // Per body, so two bodies that touch stay two shells.
        let welded = self.format == "3mf";
        self.meshes(bodies, |_, m| {
            let (pos, idx) = if welded { weld(&m.positions, &m.indices) } else { (m.positions, m.indices) };
            let base = (positions.len() / 3) as u32;
            positions.extend_from_slice(&pos);
            indices.extend(idx.iter().map(|i| i + base));
        })?;
        if self.opts.mm_per_unit != 1.0 {
            for p in &mut positions {
                *p /= self.opts.mm_per_unit;
            }
        }
        match self.format.as_str() {
            "stl" if self.opts.binary => stl::write_binary_file(&positions, &indices, path)?,
            "stl" => stl::write_ascii_file(&positions, &indices, path)?,
            "3mf" => threemf::write_file(&positions, &indices, self.opts.unit_name, path)?,
            other => return Err(Failure(format!("texture is not supported for {other} export"))),
        }
        Ok(())
    }

    /// One object per body, its palette slot as its extruder, in millimetres whatever the unit.
    fn project(&mut self, bodies: &[ExportBody<'_>], path: &Path) -> Result<(), Failure> {
        let palette = project3mf::sanitize_palette(&self.palette);
        let colors = std::mem::take(&mut self.body_colors);
        let mut meshes: Vec<Option<(String, usize, Vec<f64>, Vec<u32>)>> = vec![None; bodies.len()];
        let at = |id: &str| bodies.iter().position(|b| b.id == id);
        self.meshes(bodies, |b, m| {
            let (pos, idx) = weld(&m.positions, &m.indices);
            let slot = project3mf::slot_of(&colors, b.id, palette.len());
            if let Some(i) = at(b.id) {
                meshes[i] = Some((b.name.to_owned(), slot, pos, idx));
            }
        })?;
        self.body_colors = colors;
        let meshes: Vec<_> = meshes.into_iter().flatten().collect();
        let parts: Vec<project3mf::ProjectBody<'_>> = meshes
            .iter()
            .map(|(name, slot, pos, idx)| project3mf::ProjectBody { positions: pos, indices: idx, name, slot: *slot })
            .collect();
        let mut settings = project3mf::base_settings();
        for (k, v) in &self.settings {
            project3mf::set_setting(&mut settings, k, v.clone());
        }
        project3mf::write_project_file(&parts, &palette, &settings, path)?;
        Ok(())
    }

    /// The bodies as triangles that wear the materials of the document, one without any its slot of the palette.
    fn worn(&mut self, bodies: &[ExportBody<'_>]) -> Result<(Vec<worn::Part>, Vec<Material>), Failure> {
        let mut parts = Vec::new();
        let mut wardrobe = worn::Wardrobe::new(self.document);
        let palette = self.palette.clone();
        let slots = self.body_colors.clone();
        self.meshes(bodies, |b, mesh| {
            let slot = match slots.get(b.id) {
                None => Some(0),
                Some(Value::Number(n)) => n.as_i64(),
                Some(_) => None,
            };
            let entry = slot.and_then(|s| usize::try_from(s).ok()).and_then(|s| palette.get(s));
            let color = entry.map(|e| {
                glb::norm_color(&match e.get("color") {
                    Some(Value::String(s)) => s.clone(),
                    None | Some(Value::Null) => String::new(),
                    Some(other) => other.to_string(),
                })
            });
            let name = if b.name.is_empty() { b.id } else { b.name };
            let groups = wardrobe.groups(b.id, &mesh);
            parts.push(worn::Part { name: name.to_string(), mesh, color, groups });
        })?;
        Ok((parts, wardrobe.materials))
    }

    fn glb(&mut self, bodies: &[ExportBody<'_>], path: &Path) -> Result<(), Failure> {
        let (parts, materials) = self.worn(bodies)?;
        let meshes: Vec<glb::GlbMesh<'_>> = parts
            .iter()
            .map(|p| glb::GlbMesh {
                name: Some(p.name.clone()),
                positions: &p.mesh.positions,
                indices: &p.mesh.indices,
                color: p.color.clone(),
                uvs: &p.mesh.with.uvs,
                normals: &p.mesh.with.normals,
                groups: &p.groups,
            })
            .collect();
        let out = std::io::BufWriter::new(std::fs::File::create(path)?);
        glb::write_worn(&meshes, &materials, &worn::stored, out)?;
        Ok(())
    }

    fn obj(&mut self, bodies: &[ExportBody<'_>], path: &Path) -> Result<(), Failure> {
        let (parts, materials) = self.worn(bodies)?;
        let home = self.home.as_deref().unwrap_or(path);
        obj::write_file(&parts, &materials, self.opts.mm_per_unit, &worn::stored, path, home)?;
        Ok(())
    }

    fn all(&mut self, bodies: &[ExportBody<'_>], path: &Path) -> Result<(), Failure> {
        match self.format.as_str() {
            "glb" => self.glb(bodies, path)?,
            "obj" => self.obj(bodies, path)?,
            project3mf::FORMAT => self.project(bodies, path)?,
            "stl" | "3mf" => self.merged(bodies, path)?,
            "step" => {
                let stem = path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Model".into());
                if let Some(tree) = step::build_export_tree(self.document, bodies, &stem) {
                    step::write_tree(&tree, path)?;
                } else {
                    let all = crate::kernel::compound(bodies.iter().map(|b| b.shape));
                    step::write_shape(&all, path)?;
                }
            }
            other => return Err(Failure(format!("unknown export format: {other}"))),
        }
        Ok(())
    }

    fn one_body(&mut self, b: &ExportBody<'_>, path: &Path) -> Result<(), Failure> {
        match self.format.as_str() {
            "glb" => self.glb(std::slice::from_ref(b), path),
            "obj" => self.obj(std::slice::from_ref(b), path),
            project3mf::FORMAT => self.project(std::slice::from_ref(b), path),
            "stl" | "3mf" => self.merged(std::slice::from_ref(b), path),
            "step" => {
                step::write_body(self.document, b, path)?;
                Ok(())
            }
            other => Err(Failure(format!("unknown export format: {other}"))),
        }
    }
}

fn py_splitext(path: &str) -> (&str, &str) {
    let sep = path.rfind(['/', '\\']).map_or(0, |i| i + 1);
    let file = &path[sep..];
    let lead = file.len() - file.trim_start_matches('.').len();
    match file[lead..].rfind('.') {
        Some(dot) => path.split_at(sep + lead + dot),
        None => (path, ""),
    }
}

/// `_export_job` on bodies that already built.
pub fn export_bodies(
    exporter: &mut Exporter<'_>,
    bodies: &[ExportBody<'_>],
    path: &str,
    body: Option<&str>,
    separate: bool,
) -> Map<String, Value> {
    let kept: Vec<ExportBody<'_>>;
    let mut bodies = bodies;
    if exporter.format == "step" && bodies.iter().any(|b| b.scan) {
        let scan_msg = |b: &ExportBody<'_>, tail: &str| {
            format!("{} ({}) is a reference scan, STEP holds no mesh{tail}", b.name, b.id)
        };
        if let Some(b) = body.and_then(|id| bodies.iter().find(|b| b.id == id && b.scan)) {
            let mut m = Map::new();
            let msg = scan_msg(b, ". Export it as STL, 3MF, OBJ or GLB, or make it solid first.");
            m.insert("error".into(), json!({ "message": msg }));
            return m;
        }
        for b in bodies.iter().filter(|b| b.scan) {
            let msg = scan_msg(b, ", so it is left out. Export it as STL, 3MF, OBJ or GLB.");
            exporter.warnings.push(json!({ "message": msg }));
        }
        kept = bodies.iter().filter(|b| !b.scan).cloned().collect();
        if kept.is_empty() {
            let mut m = Map::new();
            let msg = "only reference scans to export, STEP holds no mesh. Export as STL, 3MF, OBJ or GLB, or make one solid first.";
            m.insert("error".into(), json!({ "message": msg }));
            return m;
        }
        bodies = &kept;
    }
    match export_inner(exporter, bodies, path, body, separate) {
        Ok(mut m) => {
            if !exporter.warnings.is_empty() {
                m.insert("warnings".into(), Value::Array(exporter.warnings.clone()));
            }
            m
        }
        Err(Failure(message)) => {
            let mut m = Map::new();
            m.insert("error".into(), json!({ "message": message }));
            m
        }
    }
}

fn folder_of(path: &Path) -> &Path {
    path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."))
}

fn stage_in(parent: &Path) -> std::io::Result<tempfile::TempDir> {
    tempfile::Builder::new().prefix(".fundacad-export-").tempdir_in(parent)
}

fn cancelled() -> Failure {
    Failure("cancelled".into())
}

/// `write` gets a path in a fresh folder beside `path`, and what it wrote there replaces the old file only once it is
/// whole, after the files a format puts beside it. The file name stays the same, a format may write it into the file.
fn whole(path: &Path, write: impl FnOnce(&Path) -> Result<(), Failure>) -> Result<(), Failure> {
    let failed = |e: &dyn std::fmt::Display| Failure(format!("could not write {}: {e}", path.display()));
    let name = path.file_name().ok_or_else(|| failed(&"the path names no file"))?;
    let parent = folder_of(path);
    let stage = stage_in(parent).map_err(|e| failed(&e))?;
    let staged = stage.path().join(name);
    write(&staged).map_err(|Failure(m)| Failure(m.replace(&*staged.to_string_lossy(), &path.to_string_lossy())))?;
    let mut files: Vec<_> = std::fs::read_dir(stage.path())
        .and_then(|d| d.map(|e| Ok(e?.file_name())).collect::<std::io::Result<_>>())
        .map_err(|e| failed(&e))?;
    files.sort_by_key(|f| f == name);
    let aside = tempfile::tempdir_in(stage.path()).map_err(|e| failed(&e))?;
    if !crate::cancel::commit() {
        return Err(cancelled());
    }
    let mut moved = Vec::new();
    for file in &files {
        let (to, old) = (parent.join(file), aside.path().join(file));
        // The file itself is replaced in one step, so it is never missing.
        let kept = file != name && to.is_file();
        let put = if kept { std::fs::rename(&to, &old) } else { Ok(()) };
        if kept && put.is_ok() {
            moved.push((to.clone(), Some(old)));
        }
        if let Err(e) = put.and_then(|()| std::fs::rename(stage.path().join(file), &to)) {
            for (to, old) in moved.iter().rev() {
                let _ = old.as_ref().map_or_else(|| std::fs::remove_file(to), |old| std::fs::rename(old, to));
            }
            return Err(Failure(format!("could not write {}: {e}", to.display())));
        }
        if !kept {
            moved.push((to, None));
        }
    }
    Ok(())
}

fn export_inner(
    ex: &mut Exporter<'_>,
    bodies: &[ExportBody<'_>],
    path: &str,
    body: Option<&str>,
    separate: bool,
) -> Result<Map<String, Value>, Failure> {
    let mut out = Map::new();
    if separate {
        if bodies.is_empty() {
            return Err(Failure("nothing to export, no bodies".into()));
        }
        let (base, ext) = py_splitext(path);
        let outdir = PathBuf::from(base);
        let taken = || {
            let shown = outdir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            Failure(format!(
                "{shown} already exists, the separate-bodies export writes a folder of that name. \
                 Choose another name, or move the existing folder."
            ))
        };
        let failed = |e: std::io::Error| match e.kind() {
            std::io::ErrorKind::AlreadyExists => taken(),
            _ => Failure(format!("could not create {base}: {e}")),
        };
        if outdir.symlink_metadata().is_ok() {
            return Err(taken());
        }
        let stage = stage_in(folder_of(&outdir)).map_err(failed)?;
        let mut written = Vec::new();
        let mut used = std::collections::HashSet::new();
        for b in bodies {
            let name = names::safe_part_filename(b.name, b.id);
            let mut cand = name.clone();
            let mut i = 2;
            while used.contains(&cand.to_lowercase()) {
                cand = format!("{name}_{i}");
                i += 1;
            }
            used.insert(cand.to_lowercase());
            let p = format!("{}{}{cand}{ext}", base, std::path::MAIN_SEPARATOR);
            let staged = stage.path().join(format!("{cand}{ext}"));
            ex.one_body(b, &staged).map_err(|Failure(m)| Failure(m.replace(&*staged.to_string_lossy(), &p)))?;
            written.push(Value::String(p));
        }
        if !crate::cancel::commit() {
            return Err(cancelled());
        }
        std::fs::create_dir(&outdir).map_err(failed)?;
        let publish = std::fs::read_dir(stage.path()).and_then(|mut files| {
            files.try_for_each(|f| f.and_then(|f| std::fs::rename(f.path(), outdir.join(f.file_name()))))
        });
        if let Err(e) = publish {
            let _ = std::fs::remove_dir_all(&outdir);
            return Err(Failure(format!("could not write {base}: {e}")));
        }
        out.insert("path".into(), Value::String(base.to_string()));
        out.insert("paths".into(), Value::Array(written));
        return Ok(out);
    }
    if let Some(id) = body {
        let Some(tgt) = bodies.iter().find(|b| b.id == id) else {
            return Err(Failure(format!("body '{id}' not found to export")));
        };
        ex.home = Some(path.into());
        whole(Path::new(path), |path| ex.one_body(tgt, path))?;
    } else {
        ex.home = Some(path.into());
        whole(Path::new(path), |path| ex.all(bodies, path))?;
    }
    out.insert("path".into(), Value::String(path.to_string()));
    Ok(out)
}

/// The `export` op: rebuild, then write what built.
pub fn export_result(req: &Map<String, Value>, watch: &dyn Watch) -> JobResult {
    let _cancel = crate::cancel::install(watch.cancel_token());
    let Some(doc) = req.get("document") else {
        return error_result("export: a request needs a document");
    };
    let (Some(format), Some(path)) =
        (req.get("format").and_then(Value::as_str), req.get("path").and_then(Value::as_str))
    else {
        return error_result("export: a request needs a format and a path");
    };
    let typed: CadDocument = match CadDocument::from_value_lenient(doc) {
        Ok(d) => d,
        Err(e) => return error_result(&format!("the document does not parse: {e}")),
    };
    if flat::is_flat_format(&export_format(format)) {
        return JobResult::Json(flat::export_flat(req, doc, &typed, &export_format(format), path, watch));
    }
    let Ok(r) = builder::rebuild(&typed, doc, watch) else {
        return error_result("cancelled");
    };
    JobResult::Json(export_built(req, doc, format, path, &r.bodies, &r.errors))
}

/// The format name an exporter dispatches on: lower case, and `stp` is STEP.
fn export_format(format: &str) -> String {
    match format.to_lowercase().as_str() {
        "stp" => "step".into(),
        other => other.into(),
    }
}

pub fn export_built(
    req: &Map<String, Value>,
    doc: &Value,
    format: &str,
    path: &str,
    built: &[BuiltBody],
    errors: &[builder::FeatureError],
) -> Map<String, Value> {
    if built.is_empty() {
        let mut m = Map::new();
        let err = errors.first().map_or_else(
            || json!({ "message": "nothing to export, no bodies built yet" }),
            builder::FeatureError::wire,
        );
        m.insert("error".into(), err);
        return m;
    }
    let mut exporter = Exporter {
        format: export_format(format),
        opts: mesh_options(req.get("mesh")),
        palette: req.get("palette").and_then(Value::as_array).cloned().unwrap_or_default(),
        body_colors: req.get("bodyColors").and_then(Value::as_object).cloned().unwrap_or_default(),
        settings: req.get("settings").and_then(Value::as_object).cloned().unwrap_or_default(),
        warnings: errors.iter().map(builder::FeatureError::wire).collect(),
        document: doc,
        home: None,
    };
    let names = doc.get("bodyNames").and_then(Value::as_object);
    let given = |id: &str| names.and_then(|n| n.get(id)).and_then(Value::as_str).filter(|s| !s.is_empty());
    let bodies: Vec<ExportBody<'_>> = built
        .iter()
        .map(|b| ExportBody {
            id: &b.id,
            name: given(&b.id).unwrap_or(&b.name),
            shape: &b.shape,
            node_ref: b.node_ref.as_deref(),
            mesh_passes: &b.mesh_passes,
            scan: b.scan,
        })
        .collect();
    if exporter.format == "step" && built.iter().any(|b| !b.mesh_passes.is_empty()) {
        // Generic on purpose: true for whichever plugin put the displacement there.
        exporter.warnings.push(json!({
            "message": "surface displacement from a plugin is not represented in STEP exports"
        }));
    }
    let mut body = req.get("body").and_then(Value::as_str).filter(|s| !s.is_empty());
    let separate = fundacad_protocol::pyjson::truthy(req.get("separate"));
    let mut wanted: Vec<&str> =
        req.get("bodies").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    if !wanted.is_empty() {
        wanted.extend(body.take());
        if let Some(miss) = wanted.iter().find(|id| !bodies.iter().any(|b| b.id == **id)) {
            let mut m = Map::new();
            m.insert("error".into(), json!({ "message": format!("body '{miss}' not found to export") }));
            return m;
        }
        let picked: Vec<ExportBody<'_>> = bodies.into_iter().filter(|b| wanted.contains(&b.id)).collect();
        return export_bodies(&mut exporter, &picked, path, None, separate);
    }
    export_bodies(&mut exporter, &bodies, path, body, separate)
}

#[cfg(test)]
#[path = "whole_tests.rs"]
mod whole_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitext_follows_python() {
        assert_eq!(py_splitext("C:/a/parts.step"), ("C:/a/parts", ".step"));
        assert_eq!(py_splitext("/a.b/parts"), ("/a.b/parts", ""));
        assert_eq!(py_splitext("/a/.hidden"), ("/a/.hidden", ""));
        assert_eq!(py_splitext("x.tar.gz"), ("x.tar", ".gz"));
    }
}
