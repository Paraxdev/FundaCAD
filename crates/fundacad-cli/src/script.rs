//! Build a new document from the same declarative edit list the MCP tool accepts.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use fundacad_core::schema::Feature;
use fundacad_engine::sandbox;
use fundacad_format::json_doc;
use fundacad_mcp::{edits, model};
use serde_json::Value;

pub fn run(args: &[String]) -> ExitCode {
    let [path] = args else {
        return super::usage("run needs one script path");
    };
    if path.starts_with('-') {
        return super::usage("run needs a script path");
    }
    // No writable directories are needed. Keep kernel diagnostics off the JSON stream.
    let entered = sandbox::enter(sandbox::Policy::Worker, &[]);
    sandbox::close_network(&entered);
    let mut out = match fundacad_engine::stdio::take_stdout() {
        Ok(f) => f,
        Err(e) => return super::fail(&format!("cannot take stdout: {e}")),
    };
    match build(Path::new(path)) {
        Ok(text) => match writeln!(out, "{text}") {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => super::fail(&format!("cannot write the document: {e}")),
        },
        Err(e) => {
            eprintln!("fundacad-engine: run: {path}: {e}");
            ExitCode::from(1)
        }
    }
}

fn build(path: &Path) -> Result<String, String> {
    let text = json_doc::read_text_capped(path, json_doc::MAX_DOC_TEXT)?;
    let script: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let ops = match &script {
        Value::Array(ops) => Some(ops),
        Value::Object(obj) if obj.len() == 1 => obj.get("ops").and_then(Value::as_array),
        _ => None,
    };
    let ops = ops.filter(|ops| !ops.is_empty()).ok_or("expected a nonempty edit array or an object with only ops")?;
    let mut doc = model::new_document();
    let mut notes = Vec::new();
    for (i, entry) in ops.iter().enumerate() {
        let refused = |why: &str| edits::refused(i + 1, ops.len(), entry, why);
        for source in ["feature", "patch"] {
            if let Some(kind) = entry[source]["type"].as_str() {
                if kind == "import" || !Feature::is_core_type(kind) {
                    return Err(refused(&format!("run does not support feature type {kind}")));
                }
            }
        }
        edits::apply(&mut doc, entry, &mut notes).map_err(|e| refused(&e))?;
    }
    if let Some(problem) = model::validate(&mut doc).first() {
        return Err(problem.clone());
    }
    let mut raw = Value::Object(doc);
    let built = super::export::rebuild_saved(&raw)?;
    if let Some(s) = built.skipped.first() {
        return Err(format!("feature {} was skipped: {}", s.feature_id, s.message()));
    }
    if let Some(doc) = raw.as_object_mut() {
        doc.insert("bodyIds".into(), serde_json::json!(built.body_ids));
        model::write_tracked_faces(doc, &built.tracked_faces.into_iter().collect());
    }
    for note in notes {
        eprintln!("note: {note}");
    }
    serde_json::to_string_pretty(&raw).map_err(|e| e.to_string())
}
