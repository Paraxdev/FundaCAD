//! Save a rebuilt parameter variant without overwriting an existing file.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use fundacad_core::params::edit;
use fundacad_format::{container, json_doc};
use fundacad_sketch::feature;
use serde_json::Value;

struct Args<'a> {
    doc: &'a Path,
    out: &'a Path,
    edits: Vec<(&'a str, &'a str)>,
}

pub fn run(args: &[String]) -> ExitCode {
    let args = match parse(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("fundacad-engine: params: {e}, see fundacad-engine --help");
            return ExitCode::from(2);
        }
    };
    match variant(&args) {
        Ok(()) => {
            println!("wrote {}", args.out.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("fundacad-engine: params: {e}");
            ExitCode::from(1)
        }
    }
}

fn parse(args: &[String]) -> Result<Args<'_>, String> {
    let (mut doc, mut out) = (None, None);
    let mut edits = Vec::new();
    let mut it = args.iter().map(String::as_str);
    while let Some(arg) = it.next() {
        match arg {
            "--out" | "-o" if out.is_none() => {
                let path = it.next().filter(|s| !s.starts_with('-')).ok_or("--out needs a file name")?;
                out = Some(Path::new(path));
            }
            "--set" => {
                let (name, expr) = it
                    .next()
                    .filter(|s| !s.starts_with('-'))
                    .and_then(|s| s.split_once('='))
                    .map(|(n, e)| (n.trim(), e.trim()))
                    .filter(|(n, e)| !n.is_empty() && !e.is_empty())
                    .ok_or("--set needs name=value")?;
                if edits.iter().any(|&(n, _)| n == name) {
                    return Err(format!("parameter {name} specified twice"));
                }
                edits.push((name, expr));
            }
            path if doc.is_none() && !path.starts_with('-') => doc = Some(Path::new(path)),
            _ => return Err(format!("unexpected argument {arg}")),
        }
    }
    let doc = doc.ok_or("params needs a document path")?;
    let out = out.ok_or("params needs --out <new file>")?;
    if edits.is_empty() {
        return Err("params needs at least one --set name=value".into());
    }
    let ext = out.extension().and_then(|s| s.to_str()).unwrap_or_default();
    if !json_doc::is_binary_doc_path(out) && !json_doc::is_text_doc_path(out) && !ext.eq_ignore_ascii_case("fundacad") {
        return Err("--out needs a .funda, .funda.json, .fundacad or .fundab file".into());
    }
    if out.exists() {
        return Err(format!("{} already exists, choose another file", out.display()));
    }
    Ok(Args { doc, out, edits })
}

fn variant(args: &Args<'_>) -> Result<(), String> {
    // Stage beside the destination so publication never needs to cross a filesystem.
    let parent = args.out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let scratch = tempfile::tempdir_in(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    let blobs = scratch.path().join("blobs");
    let carry = scratch.path().join("sections");
    fs::create_dir(&blobs).map_err(|e| e.to_string())?;
    std::env::set_var("FUNDACAD_BLOB_DIR", &blobs);
    let opened = container::open_document_full(args.doc, &blobs, Some(&carry))
        .map_err(|e| format!("{}: {e}", args.doc.display()))?;
    if opened.report.dropped_sections != 0 {
        return Err("the document has damaged sections that cannot be preserved".into());
    }
    if !opened.carried.is_empty() && !json_doc::is_binary_doc_path(args.out) {
        return Err("this document has extra binary sections, use --out with a binary .funda file".into());
    }
    let mut raw: Value = serde_json::from_str(&opened.document).map_err(|e| e.to_string())?;
    let model = if raw["document"].is_object() { &mut raw["document"] } else { &mut raw };
    let doc = model.as_object_mut().ok_or("expected a document object")?;
    fundacad_core::body_ids::settle_opened(doc);
    let mut changed_sketches = BTreeSet::new();
    for &(name, expr) in &args.edits {
        let changes = edit::set_param_expr(doc, name, expr).map_err(|e| format!("{name}: {e}"))?;
        if let Some((param, issue)) = changes.issues.first() {
            return Err(format!("{param}: {issue}"));
        }
        changed_sketches.extend(changes.sketches);
        if !doc["paramDefs"].get(name).is_some_and(Value::is_object) {
            return Err(format!("{name}: the parameter has no valid definition or target"));
        }
    }
    let params = doc.get("parameters").cloned().unwrap_or_default();
    for feature in doc.get_mut("features").and_then(Value::as_array_mut).into_iter().flatten() {
        let id = feature["id"].as_str().unwrap_or_default();
        if changed_sketches.contains(id) && feature["type"] == "sketch" {
            let name = id.to_owned();
            feature::solve(feature, &params).map_err(|why| format!("sketch {name}: {why}"))?;
        }
    }
    let built = super::export::rebuild_saved(model)?;
    if built.skipped.is_empty() {
        super::export::record_rebuild(model, built);
    } else {
        // A partial rebuild cannot replace the original body's reference map.
        for s in &built.skipped {
            eprintln!("warning: {}: {}", s.feature_id, s.message());
        }
    }

    let mut geometry = BTreeMap::new();
    for entry in fs::read_dir(&blobs).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if let Some(hash) = path.file_name().and_then(|s| s.to_str()).and_then(|s| s.strip_suffix(".bbrep")) {
            geometry.insert(hash.to_owned(), path);
        }
    }
    let carried: Vec<_> = opened
        .carried
        .into_iter()
        .map(|c| {
            let path = carry.join(format!("{}.bin", c.hash));
            (c, path)
        })
        .collect();
    let text = serde_json::to_string_pretty(&raw).map_err(|e| e.to_string())?;
    let staged = scratch.path().join(args.out.file_name().ok_or("missing output file name")?);
    container::write_document(&staged, &text, &geometry, &BTreeMap::new(), &carried, "FundaCAD 2")?;
    tempfile::TempPath::try_from_path(staged)
        .map_err(|e| e.to_string())?
        .persist_noclobber(args.out)
        .map_err(|e| format!("{}: {e}", args.out.display()))
}
