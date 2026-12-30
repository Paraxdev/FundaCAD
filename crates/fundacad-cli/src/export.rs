//! `fundacad-engine export`: a saved document rebuilt and written as STEP, STL or 3MF by the app's own exporters.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use fundacad_core::{body_ids, CadDocument};
use fundacad_geom::builder::{self, NoWatch};
use fundacad_geom::export;
use serde_json::{json, Map, Value};

const FORMATS: [&str; 3] = ["step", "stl", "3mf"];

struct Args {
    doc: String,
    out: String,
    format: String,
    bodies: Vec<String>,
    tolerance: Option<f64>,
    blob_dir: Option<PathBuf>,
}

/// Exit 0 when the file is written, 1 when the document does not load, rebuild or export, 2 on a usage error.
pub fn run(args: &[String]) -> ExitCode {
    let args = match parse(args) {
        Ok(a) => a,
        Err(msg) => {
            eprintln!("fundacad-engine: export: {msg}, see fundacad-engine --help");
            return ExitCode::from(2);
        }
    };
    if same_file(&args.doc, &args.out) {
        eprintln!("fundacad-engine: export: --out {} is the input document, choose another file", args.out);
        return ExitCode::from(2);
    }
    match export(&args) {
        Ok(warnings) => {
            for w in warnings {
                eprintln!("warning: {w}");
            }
            println!("wrote {}", args.out);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("fundacad-engine: export: {e}");
            ExitCode::from(1)
        }
    }
}

fn parse(args: &[String]) -> Result<Args, String> {
    let (mut doc, mut out, mut format, mut tolerance, mut blob_dir) = (None, None, None, None, None);
    let mut bodies = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |flag: &str| {
            it.next().filter(|v| !v.starts_with('-')).cloned().ok_or_else(|| format!("{flag} needs a value"))
        };
        match a.as_str() {
            "--out" | "-o" => out = Some(value("--out")?),
            "--format" => format = Some(value("--format")?.to_lowercase()),
            "--bodies" => {
                let list = value("--bodies")?;
                bodies.extend(list.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from));
            }
            "--tolerance" => {
                let t = value("--tolerance")?;
                match t.parse::<f64>() {
                    Ok(t) if t.is_finite() && t > 0.0 => tolerance = Some(t),
                    _ => return Err(format!("--tolerance needs a positive number, got {t}")),
                }
            }
            "--blob-dir" => blob_dir = Some(PathBuf::from(value("--blob-dir")?)),
            other if doc.is_none() && !other.starts_with('-') => doc = Some(other.to_string()),
            other => return Err(format!("unexpected argument {other}")),
        }
    }
    let doc = doc.ok_or("export needs a document path")?;
    let out = out.ok_or("export needs --out <file>")?;
    let format = match format {
        Some(f) => f,
        None => Path::new(&out)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .ok_or_else(|| format!("cannot tell the format of {out}, pass --format step, stl or 3mf"))?,
    };
    let format = if format == "stp" { "step".to_string() } else { format };
    if !FORMATS.contains(&format.as_str()) {
        return Err(format!("unknown export format {format}, use step, stl or 3mf"));
    }
    Ok(Args { doc, out, format, bodies, tolerance, blob_dir })
}

fn same_file(doc: &str, out: &str) -> bool {
    match (std::fs::canonicalize(doc), std::fs::canonicalize(out)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

pub(super) fn rebuild_saved(raw: &Value) -> Result<builder::Rebuild, String> {
    let typed = CadDocument::from_value_lenient(raw).map_err(|e| format!("the document does not parse: {e}"))?;
    let built = builder::rebuild(&typed, raw, &NoWatch).map_err(|_| "the rebuild was canceled".to_string())?;
    if let Some(e) = built.errors.first() {
        let wire = e.wire();
        let feature = wire["feature_id"].as_str().unwrap_or("?");
        let msg = wire["message"].as_str().unwrap_or("unknown error");
        return Err(format!("rebuild failed at feature {feature}: {msg}"));
    }
    Ok(built)
}

/// Keep the same persistent body IDs and face extents as the app after a rebuild.
pub(super) fn record_rebuild(model: &mut Value, built: builder::Rebuild) {
    if let Some(doc) = model.as_object_mut() {
        doc.insert("bodyIds".into(), json!(built.body_ids));
        fundacad_mcp::model::write_tracked_faces(doc, &built.tracked_faces.into_iter().collect());
    }
}

fn export(args: &Args) -> Result<Vec<String>, String> {
    // Imported geometry resolves through the blob store, so the document's embedded blobs go where the rebuild reads.
    let mut _own_blobs = None;
    if let Some(dir) = &args.blob_dir {
        std::env::set_var("FUNDACAD_BLOB_DIR", dir);
    } else if std::env::var_os("FUNDACAD_BLOB_DIR").is_none_or(|d| d.is_empty()) {
        let dir = tempfile::tempdir().map_err(|e| format!("cannot create a temporary blob store: {e}"))?;
        std::env::set_var("FUNDACAD_BLOB_DIR", dir.path());
        _own_blobs = Some(dir);
    }
    let blob_dir = fundacad_geom::import::blobstore::default_root();
    std::fs::create_dir_all(&blob_dir).map_err(|e| format!("cannot create {}: {e}", blob_dir.display()))?;
    let text =
        fundacad_format::read_document(Path::new(&args.doc), &blob_dir).map_err(|e| format!("{}: {e}", args.doc))?;
    let mut raw: Value = serde_json::from_str(&text).map_err(|e| format!("{} is not a document: {e}", args.doc))?;
    if let Some(inner) = raw.get("document").filter(|d| d.is_object()) {
        raw = inner.clone();
    }
    raw.as_object_mut().into_iter().for_each(body_ids::settle_opened);
    let built = rebuild_saved(&raw)?;
    let mut warnings: Vec<String> =
        built.skipped.iter().map(|s| format!("{}: {}", s.feature_id, s.message())).collect();

    let names = raw.get("bodyNames").and_then(Value::as_object);
    let label = |b: &builder::BuiltBody| {
        names
            .and_then(|n| n.get(&b.id))
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or(&b.name)
            .to_string()
    };
    let mut ids = Vec::new();
    for want in &args.bodies {
        let hit = built.bodies.iter().find(|b| &b.id == want || label(b) == *want || b.name == *want);
        match hit {
            Some(b) => ids.push(Value::String(b.id.clone())),
            None => {
                let known: Vec<String> = built.bodies.iter().map(label).collect();
                return Err(format!("no body named {want}, the document has {}", known.join(", ")));
            }
        }
    }

    let mut req = Map::new();
    if !ids.is_empty() {
        req.insert("bodies".into(), Value::Array(ids));
    }
    if let Some(t) = args.tolerance {
        if args.format == "step" {
            warnings.push("--tolerance is ignored for STEP, which keeps exact geometry".into());
        } else if !(1e-4..=10.0).contains(&t) {
            warnings.push(format!("--tolerance {t} is outside 0.0001 to 10, it is clamped to that range"));
        }
        req.insert("mesh".into(), json!({ "surfaceDeviation": t }));
    }
    // Written beside --out under the same file name, since STEP names its root product after the file, then
    // renamed over it, so a failure partway leaves no truncated file and an earlier one intact.
    let out = Path::new(&args.out);
    let file_name = out.file_name().ok_or_else(|| format!("--out {} names no file", args.out))?;
    let parent = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent).map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    let stage = tempfile::Builder::new()
        .prefix(".fundacad-export-")
        .tempdir_in(parent)
        .map_err(|e| format!("cannot stage the export in {}: {e}", parent.display()))?;
    let staged = stage.path().join(file_name);
    let staged_str = staged.to_string_lossy();
    let reply = export::export_built(&req, &raw, &args.format, &staged_str, &built.bodies, &built.errors);
    if let Some(e) = reply.get("error") {
        return Err(e["message"].as_str().unwrap_or("the export failed").replace(&*staged_str, &args.out));
    }
    std::fs::rename(&staged, out).map_err(|e| format!("cannot write {}: {e}", args.out))?;
    warnings.extend(
        reply
            .get("warnings")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|w| w["message"].as_str())
            .map(String::from),
    );
    Ok(warnings)
}
