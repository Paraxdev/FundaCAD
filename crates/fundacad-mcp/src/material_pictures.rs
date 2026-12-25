//! The files of a material's picture nodes: `material_set` takes a node's `path` and the graph keeps the file by its
//! hash, as the app does.

use std::path::PathBuf;

use serde_json::{Map, Value};

/// The largest file the app takes.
const MAX_BYTES: u64 = 32 * 1024 * 1024;

fn nodes_mut(args: &mut Map<String, Value>) -> impl Iterator<Item = &mut Value> {
    let nodes = args.get_mut("surfaceGraph").and_then(|g| g.get_mut("nodes")).and_then(Value::as_array_mut);
    nodes.into_iter().flatten().filter(|n| n["type"] == "picture")
}

/// The path each picture node names a file by, in the order [`fill`] takes the files.
pub fn paths(args: &Map<String, Value>) -> Result<Vec<String>, String> {
    let nodes = args.get("surfaceGraph").and_then(|g| g.get("nodes")).and_then(Value::as_array);
    let mut out = vec![];
    for n in nodes.into_iter().flatten().filter(|n| n["type"] == "picture") {
        match n.get("params").and_then(|p| p.get("path")) {
            None => {}
            Some(Value::String(s)) if !s.trim().is_empty() => out.push(s.clone()),
            Some(other) => {
                return Err(format!("a picture node takes `path` as the path of a picture file, got {other}"))
            }
        }
    }
    Ok(out)
}

/// The file's bytes when it is a picture the app draws.
pub fn read(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let shown = path.display();
    let size = std::fs::metadata(path).map_err(|e| format!("cannot read {shown}: {e}"))?.len();
    if size > MAX_BYTES {
        return Err(format!("{shown} is larger than {} MB", MAX_BYTES >> 20));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("cannot read {shown}: {e}"))?;
    let known = bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        || bytes.starts_with(&[0xff, 0xd8, 0xff])
        || bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP");
    known.then_some(bytes).ok_or_else(|| format!("{shown} is not a PNG, a JPEG or a WebP"))
}

/// Writes each file's hash and name to the node that named it, in place of its path.
pub fn fill(args: &mut Map<String, Value>, files: &[(PathBuf, String)]) {
    let mut files = files.iter();
    for n in nodes_mut(args) {
        let Some(params) = n.get_mut("params").and_then(Value::as_object_mut) else { continue };
        if params.remove("path").is_none() {
            continue;
        }
        let Some((path, hash)) = files.next() else { return };
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        params.insert("image".into(), Value::from(hash.as_str()));
        params.insert("name".into(), Value::from(name));
    }
}
