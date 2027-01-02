//! Documents in both encodings, identified by their first bytes.
//! Geometry reaches the engine's store only once its bytes prove its hash.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use base64::Engine as _;
use blake2::digest::{Update, VariableOutput};
use fundacad_format::{container, fnda, json_doc, preview};
use serde_json::{Map, Value};

#[cfg(test)]
mod segmented_tests;

pub const EXTENSIONS: [&str; 3] = [json_doc::DOC_EXT, json_doc::BINARY_DOC_EXT, json_doc::TEXT_DOC_EXT];
use fnda::{KIND_DOCUMENT, KIND_GEOMETRY, KIND_PREVIEW, MAGIC, TAIL_MAGIC};
pub use json_doc::EMBEDDED_GEOMETRY_KEY as GEOMETRY_KEY;
use preview::PREVIEW_KEY;
const MAX_TOTAL: u64 = 8 << 30;
// serde_json refuses 128 containers nested in each other, so an item here sits inside at most 126 of them.
const MAX_CBOR_DEPTH: usize = 126;
pub use json_doc::MAX_DOC_TEXT;
/// Below the app's budget: this reader holds each geometry body in memory, the app streams it to disk.
const MAX_GEOMETRY: u64 = 2 << 30;

#[derive(Debug, Clone)]
pub struct DocumentFileError(pub String);

impl std::fmt::Display for DocumentFileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DocumentFileError {}

fn fail<T>(message: impl Into<String>) -> Result<T, DocumentFileError> {
    Err(DocumentFileError(message.into()))
}

/// The store the engine reads, as `link` hands it over.
pub fn blob_dir() -> PathBuf {
    crate::link::appenv("BLOB_DIR")
        .filter(|v| !v.is_empty())
        .map_or_else(|| crate::app_session::app_data_dir().join("blobs"), PathBuf::from)
}

#[derive(Clone, Default)]
pub struct Extras {
    pub binary: bool,
    pub sections: Vec<(fnda::Carried, Arc<[u8]>)>,
    pub dropped: Vec<String>,
    pub picture: Option<Arc<[u8]>>,
    pub pictured_doc: String,
}

pub fn hash(data: &[u8]) -> String {
    let mut h = blake2::Blake2bVar::new(16).expect("16 is a legal blake2b length");
    h.update(data);
    hex_digest(h)
}

fn hex_digest(h: blake2::Blake2bVar) -> String {
    let mut out = [0u8; 16];
    h.finalize_variable(&mut out).expect("16 byte digest");
    out.iter().map(|b| format!("{b:02x}")).collect()
}

/// The digest and length of what `r` yields, read in chunks so it is never held whole.
fn hash_stream(mut r: impl Read) -> Option<(String, u64)> {
    let mut h = blake2::Blake2bVar::new(16).expect("16 is a legal blake2b length");
    let mut buf = vec![0u8; 1 << 16];
    let mut len = 0u64;
    loop {
        match r.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                h.update(&buf[..n]);
                len += n as u64;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
    Some((hex_digest(h), len))
}

fn is_hash(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn wrong_geometry<T>() -> Result<T, DocumentFileError> {
    fail("this document's geometry does not match its hash, the file is damaged or was modified")
}

// Every reader below has already checked each blob against its hash.
fn publish(root: &Path, digest: &str, data: &[u8]) -> Result<(), DocumentFileError> {
    if std::fs::create_dir_all(root).is_err() {
        return fail(format!("cannot write the blob store at {}", root.display()));
    }
    let dest = root.join(format!("{digest}.bbrep"));
    if dest.exists() {
        return Ok(());
    }
    let tmp = root.join(format!("{digest}.bbrep.tmp-{}", std::process::id()));
    if std::fs::write(&tmp, data).is_err() || std::fs::rename(&tmp, &dest).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return fail(format!("cannot write {}", dest.display()));
    }
    Ok(())
}

/// The document object, and how many geometry blobs were published.
pub fn read(path: &Path, root: Option<&Path>) -> Result<(Map<String, Value>, usize), DocumentFileError> {
    let root = root.map_or_else(blob_dir, Path::to_path_buf);
    let (doc, blobs) = read_document(path)?;
    for (digest, data) in &blobs {
        publish(&root, digest, data)?;
    }
    Ok((doc, blobs.len()))
}

/// Each blob checked against its hash, and nothing written anywhere.
pub fn read_document(path: &Path) -> Result<(Map<String, Value>, Vec<(String, Vec<u8>)>), DocumentFileError> {
    read_document_full(path).map(|(doc, blobs, _)| (doc, blobs))
}

/// Also keep the validated preview and any sections a binary save can carry forward.
pub fn read_document_full(
    path: &Path,
) -> Result<(Map<String, Value>, Vec<(String, Vec<u8>)>, Extras), DocumentFileError> {
    let Ok(raw) = std::fs::read(path) else {
        return fail(format!("No such file: {}", path.display()));
    };
    let tail_is_magic = raw.len() >= 64 && &raw[raw.len() - 64..raw.len() - 56] == TAIL_MAGIC;
    let binary = raw.starts_with(MAGIC) || tail_is_magic || raw.starts_with(b"PK");
    let (doc, blobs, mut extras) = if raw.starts_with(MAGIC) || tail_is_magic {
        read_fnda(&raw)?
    } else if raw.starts_with(b"PK") {
        let (doc, blobs) = read_zip(path)?;
        (doc, blobs, Extras::default())
    } else {
        let (doc, blobs) = read_json(path, &raw)?;
        (doc, blobs, Extras::default())
    };
    let Value::Object(mut doc) = doc else {
        return fail(format!("{} is not a FundaCAD document (no `features`).", path.display()));
    };
    doc.shift_remove(PREVIEW_KEY);
    if !doc.contains_key("features") {
        return fail(format!("{} is not a FundaCAD document (no `features`).", path.display()));
    }
    if let Some(why) = crate::model::shape_problem(&doc) {
        return fail(format!("{} is not a FundaCAD document ({why}).", path.display()));
    }
    extras.binary = binary;
    extras.picture = preview::read(&mut std::io::Cursor::new(&raw)).map(Into::into);
    Ok((doc, blobs, extras))
}

/// Best effort: a store this process cannot write is no reason to refuse a
/// file whose geometry the engine took directly. Takes blobs as `read_document_full` returns them, already checked.
pub fn publish_all(root: &Path, blobs: &[(String, Vec<u8>)]) -> bool {
    blobs.iter().all(|(digest, data)| publish(root, digest, data).is_ok())
}

/// A blob from the local store, only when its bytes still hash to its name.
pub fn local_blob(root: &Path, digest: &str) -> Option<Vec<u8>> {
    std::fs::read(root.join(format!("{digest}.bbrep"))).ok().filter(|data| hash(data) == digest)
}

fn read_json(path: &Path, raw: &[u8]) -> Result<(Value, Vec<(String, Vec<u8>)>), DocumentFileError> {
    let text = match std::str::from_utf8(raw) {
        Ok(t) => t,
        Err(e) => return fail(format!("{} is not a FundaCAD document: {e}", path.display())),
    };
    let mut doc: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(e) => return fail(format!("{} is not a FundaCAD document: {e}", path.display())),
    };
    let mut blobs = Vec::new();
    if let Some(geometry) = doc.as_object_mut().and_then(|o| o.remove(GEOMETRY_KEY)).filter(Value::is_object) {
        let mut total: u64 = 0;
        for (digest, b64) in geometry.as_object().expect("checked") {
            let Some(b64) = b64.as_str().filter(|_| is_hash(digest)) else {
                return fail("this document's embedded geometry is damaged");
            };
            total += (b64.len() / 4 * 3) as u64;
            if total > MAX_TOTAL {
                return fail("this document expands to more than 8 GiB and was refused");
            }
            match base64::engine::general_purpose::STANDARD.decode(b64) {
                Ok(data) if hash(&data) == *digest => blobs.push((digest.clone(), data)),
                Ok(_) => return wrong_geometry(),
                Err(_) => return fail("this document's embedded geometry is damaged"),
            }
        }
    }
    Ok((doc, blobs))
}

pub fn referenced_geometry(doc: &Map<String, Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in doc.get("features").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
        if f.get("type").and_then(Value::as_str) != Some("import") {
            continue;
        }
        let Some(geom) = f.get("geom").and_then(Value::as_str).filter(|g| is_hash(g)) else {
            continue;
        };
        if !out.iter().any(|g| g == geom) {
            out.push(geom.to_string());
        }
    }
    for g in history_geometry(doc) {
        if !out.contains(&g) {
            out.push(g);
        }
    }
    out
}

// The version history keeps each feature as JSON text, and the app requires every import it names
// (src/document/versions.ts referencedGeometry).
fn history_geometry(doc: &Map<String, Value>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for text in history_texts(doc) {
        if !text.contains("\"geom\"") {
            continue;
        }
        let Ok(f) = serde_json::from_str::<Value>(text) else { continue };
        if f.get("type").and_then(Value::as_str) != Some("import") {
            continue;
        }
        if let Some(g) = f.get("geom").and_then(Value::as_str).filter(|g| is_hash(g)) {
            if !out.iter().any(|o| o == g) {
                out.push(g.to_string());
            }
        }
    }
    out
}

/// Every other hash shaped string in `doc`: an unknown feature type may name a blob in any field,
/// so such geometry is embedded when the store has it and skipped when it does not.
pub fn optional_geometry(doc: &Map<String, Value>) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::String(s) if is_hash(s) && !out.contains(s) => out.push(s.clone()),
            Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
            Value::Object(o) => o.values().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let strict = referenced_geometry(doc);
    let mut out = Vec::new();
    for (k, v) in doc {
        if k != GEOMETRY_KEY {
            walk(v, &mut out);
        }
    }
    // The settings of a saved version are JSON text.
    let seen: std::collections::HashSet<&str> =
        history_texts(doc).flat_map(|t| t.split('"')).filter(|s| is_hash(s)).collect();
    out.extend(seen.into_iter().map(str::to_string));
    out.sort();
    out.dedup();
    out.retain(|d| !strict.contains(d));
    out
}

/// The blobs `doc` names or may name that the store at `root` does not have.
pub fn lacking(doc: &Map<String, Value>, root: &Path) -> Vec<String> {
    // The history's own ids are hash shaped too, and no blob.
    let history = doc.get("versions").and_then(|v| v.get("objects")).and_then(Value::as_object);
    let mut out = referenced_geometry(doc);
    out.extend(optional_geometry(doc).into_iter().filter(|h| history.is_none_or(|o| !o.contains_key(h))));
    out.retain(|h| local_blob(root, h).is_none());
    out
}

fn history_texts(doc: &Map<String, Value>) -> impl Iterator<Item = &str> {
    let objects = doc.get("versions").and_then(|v| v.get("objects")).and_then(Value::as_object);
    objects.into_iter().flat_map(|o| o.values()).filter_map(Value::as_str)
}

/// The hash and a name of every picture `doc` or a saved version of it shows: its reference images, the environment
/// and those in materials.
pub fn pictures(doc: &Map<String, Value>) -> Vec<(String, String)> {
    fn nodes(v: &Value, name: &str, out: &mut Vec<(String, String)>) {
        match v {
            Value::Array(a) => a.iter().for_each(|v| nodes(v, name, out)),
            Value::Object(o) => {
                if o.get("type").and_then(Value::as_str) == Some("picture") {
                    let image = o.get("params").and_then(|p| p.get("image")).and_then(Value::as_str);
                    out.extend(image.map(|h| (h.to_string(), format!("a picture in the material '{name}'"))));
                }
                o.values().for_each(|v| nodes(v, name, out));
            }
            _ => {}
        }
    }
    let list = |key: &str| doc.get(key).and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let str_of = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string);
    let mut out = Vec::new();
    for r in list("referenceImages") {
        let name = str_of(r, "name").or_else(|| str_of(r, "id")).unwrap_or_else(|| "a reference image".into());
        out.extend(str_of(r, "image").map(|h| (h, name)));
    }
    let panorama = doc.get("environment").and_then(|e| e.get("hdr")).and_then(|h| str_of(h, "image"));
    out.extend(panorama.map(|h| (h, "the environment's panorama".to_string())));
    for m in list("materials") {
        nodes(m, &str_of(m, "name").unwrap_or_default(), &mut out);
    }
    for text in history_texts(doc).filter(|t| t.contains("\"image\"")) {
        out.extend(serde_json::from_str(text).map(|part| pictures(&part)).unwrap_or_default());
    }
    out.retain(|(h, _)| is_hash(h));
    let mut seen = std::collections::HashSet::new();
    out.retain(|(h, _)| seen.insert(h.clone()));
    out
}

fn importing_features(doc: &Map<String, Value>, digests: &[String]) -> String {
    doc.get("features")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice)
        .iter()
        .filter(|f| f.get("geom").and_then(Value::as_str).is_some_and(|g| digests.iter().any(|d| d == g)))
        .map(|f| {
            let id = f.get("id").and_then(Value::as_str).unwrap_or("?");
            match f.get("name").and_then(Value::as_str) {
                Some(n) => format!("{id} '{n}'"),
                None => id.to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Returns the number of geometry blobs embedded.
pub fn write(path: &Path, doc: &Map<String, Value>, root: Option<&Path>) -> Result<usize, DocumentFileError> {
    write_with(path, doc, root, &HashMap::new())
}

/// `fetched` holds geometry from somewhere other than the local store, the engine's socket as a rule.
pub fn write_with(
    path: &Path,
    doc: &Map<String, Value>,
    root: Option<&Path>,
    fetched: &HashMap<String, Vec<u8>>,
) -> Result<usize, DocumentFileError> {
    write_within(path, doc, root, fetched, MAX_DOC_TEXT)
}

/// [`write_with`] refusing a file longer than `max_text` bytes.
pub fn write_within(
    path: &Path,
    doc: &Map<String, Value>,
    root: Option<&Path>,
    fetched: &HashMap<String, Vec<u8>>,
    max_text: u64,
) -> Result<usize, DocumentFileError> {
    let extras = Extras { binary: container::binary_for_save(path), ..Default::default() };
    write_file(path, doc, root, fetched, &extras, max_text)
}

pub fn write_file(
    path: &Path,
    doc: &Map<String, Value>,
    root: Option<&Path>,
    fetched: &HashMap<String, Vec<u8>>,
    extras: &Extras,
    max_text: u64,
) -> Result<usize, DocumentFileError> {
    let root = root.map_or_else(blob_dir, Path::to_path_buf);
    let mut body = doc.clone();
    body.shift_remove(GEOMETRY_KEY);
    body.shift_remove(PREVIEW_KEY);
    let mut blobs = BTreeMap::new();
    let mut packed = false;
    let scratch = tempfile::tempdir().map_err(|e| DocumentFileError(e.to_string()))?;
    let mut include = |digest: String| -> Result<bool, DocumentFileError> {
        let path = if let Some(data) = fetched.get(&digest) {
            if hash(data) != digest {
                return wrong_geometry();
            }
            packed |= data.starts_with(fundacad_core::schema::PACKED_MESH_MAGIC);
            let path = scratch.path().join(format!("{digest}.bbrep"));
            std::fs::write(&path, data).map_err(|e| DocumentFileError(e.to_string()))?;
            path
        } else if let Some(data) = local_blob(&root, &digest) {
            packed |= data.starts_with(fundacad_core::schema::PACKED_MESH_MAGIC);
            root.join(format!("{digest}.bbrep"))
        } else {
            return Ok(false);
        };
        blobs.insert(digest, path);
        Ok(true)
    };
    let mut missing = Vec::new();
    for digest in referenced_geometry(&body) {
        if !include(digest.clone())? {
            missing.push(digest);
        }
    }
    if !missing.is_empty() {
        let mut names = importing_features(&body, &missing);
        if names.is_empty() {
            names = "used by an earlier version".into();
        }
        return fail(format!(
            "{} imported {} ({names}) {} no geometry left, neither in the engine nor in {}, so \
             nothing was written. doc_import the original file again (or doc_open the .funda \
             it was saved in), build, then save.",
            missing.len(),
            if missing.len() == 1 { "body" } else { "bodies" },
            if missing.len() == 1 { "has" } else { "have" },
            root.display()
        ));
    }
    for digest in optional_geometry(&body) {
        include(digest)?;
    }
    // Older documents still need the app's migrations.
    if packed && body.get("version").and_then(Value::as_i64) == Some(crate::model::FORMAT_VERSION) {
        body.insert("version".into(), Value::from(crate::model::READS_UP_TO));
    }
    let text = serde_json::to_string_pretty(&body).map_err(|e| DocumentFileError(e.to_string()))?;
    let picture = extras.picture.as_deref();
    if extras.binary {
        let mut carried = Vec::new();
        for (c, data) in &extras.sections {
            let file = scratch.path().join(format!("{}.bin", c.hash));
            std::fs::write(&file, data).map_err(|e| DocumentFileError(e.to_string()))?;
            carried.push((c.clone(), file));
        }
        container::write_container(path, &text, &blobs, &BTreeMap::new(), &carried, picture, "FundaCAD 2")
            .map_err(DocumentFileError)?;
    } else {
        json_doc::write_json_document_within(path, &text, &blobs, picture, max_text).map_err(DocumentFileError)?;
    }
    Ok(blobs.len())
}

// Format 2, read without repair: the data shards are the stored bytes, so joining them and checking
// each section's hash reads an undamaged file (FUNDA-FORMAT.md, "Reading"). The app repairs a damaged one.

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    let mut n = [0u8; 8];
    n.copy_from_slice(&b[at..at + 8]);
    u64::from_le_bytes(n)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn damaged<T>() -> Result<T, DocumentFileError> {
    fail("this binary document is damaged, open it in FundaCAD to repair it")
}

fn read_fnda(raw: &[u8]) -> Result<(Value, Vec<(String, Vec<u8>)>, Extras), DocumentFileError> {
    let mut table: Option<&[u8]> = None;
    let heads = [0usize, raw.len().saturating_sub(64)];
    for at in heads {
        if at + 64 > raw.len() {
            continue;
        }
        let head = &raw[at..at + 64];
        if &head[..8] != MAGIC && &head[..8] != TAIL_MAGIC {
            continue;
        }
        if crc32(&head[..56]) != u32_at(head, 56) {
            continue;
        }
        if u16_at(head, 8) > 2 {
            return fail("this document was written by a newer FundaCAD");
        }
        let (ta, tb, tl) = (u64_at(head, 16) as usize, u64_at(head, 24) as usize, u64_at(head, 32) as usize);
        let crc = u32_at(head, 40);
        for off in [ta, tb] {
            if off.checked_add(tl).is_none_or(|end| end > raw.len()) {
                continue;
            }
            let t = &raw[off..off + tl];
            if t.len() == tl && crc32(t) == crc && t.starts_with(b"FTBL") {
                table = Some(t);
                break;
            }
        }
        if table.is_some() {
            break;
        }
    }
    let Some(table) = table else {
        return damaged();
    };

    let rows = table_rows(table)?;
    let mut spans: Vec<(usize, usize)> =
        rows.iter().map(|r| (r.off, r.end)).filter(|(start, end)| end > start).collect();
    spans.sort_unstable();
    if spans.windows(2).any(|w| w[0].1 > w[1].0) {
        return damaged();
    }
    let mut read: Vec<&Row> = Vec::new();
    for r in &rows {
        if r.kind == KIND_DOCUMENT && r.rawlen as u64 > MAX_DOC_TEXT {
            return fail(format!("this document is larger than {} MiB and was refused", MAX_DOC_TEXT >> 20));
        }
        let repeat = r.kind == KIND_GEOMETRY && read.iter().any(|o| o.kind == KIND_GEOMETRY && o.name == r.name);
        if (r.kind == KIND_DOCUMENT || r.kind == KIND_GEOMETRY) && !repeat {
            if r.kind == KIND_GEOMETRY && r.rawlen as u64 > MAX_GEOMETRY {
                return fail(format!(
                    "this document has a geometry section larger than {} MiB and was refused",
                    MAX_GEOMETRY >> 20
                ));
            }
            read.push(r);
        }
    }
    let Some(mut remaining) = read.iter().try_fold(MAX_TOTAL, |left, r| left.checked_sub(r.rawlen as u64)) else {
        return fail("this document expands to more than 8 GiB and was refused");
    };

    let mut doc: Option<Value> = None;
    let mut blobs: Vec<(String, Vec<u8>)> = Vec::new();
    let mut extras = Extras::default();
    for r in read {
        let body = section(raw, r)?;
        if r.kind == KIND_DOCUMENT {
            doc = Some(cbor(&body)?);
        } else if r.name == r.digest {
            blobs.push((r.digest.clone(), body));
        }
    }
    // Optional sections never prevent opening the document, even when damaged.
    for r in rows.iter().filter(|r| r.kind > KIND_PREVIEW) {
        let data = remaining.checked_sub(r.rawlen as u64).and_then(|left| {
            remaining = left;
            section(raw, r).ok()
        });
        if let Some(data) = data {
            let carried = fnda::Carried { kind: r.kind, name: r.name.clone(), hash: r.digest.clone() };
            extras.sections.push((carried, data.into()));
        } else {
            extras.dropped.push(section_name(r.kind, &r.name));
        }
    }
    match doc {
        Some(doc) => Ok((doc, blobs, extras)),
        None => fail("this binary file has no document in it"),
    }
}

fn section(raw: &[u8], r: &Row) -> Result<Vec<u8>, DocumentFileError> {
    if !matches!(r.codec, fnda::CODEC_RAW | fnda::CODEC_DEFLATE) {
        return damaged();
    }
    let (Some(step), Some(stride)) = (r.shard.checked_mul(r.k), (r.k + r.m).checked_mul(r.shard)) else {
        return damaged();
    };
    if r.stored > raw.len() || r.off > raw.len() {
        return damaged();
    }
    let mut data = Vec::with_capacity(r.stored);
    let mut q = r.off;
    while q < r.end && q < raw.len() && data.len() < r.stored {
        data.extend_from_slice(&raw[q..q.saturating_add(step).min(raw.len())]);
        q = q.saturating_add(stride);
    }
    data.truncate(r.stored);
    // A deflated section is hashed as it streams before it is kept, so one that fails its digest is never held.
    let body = if r.codec == 1 {
        let streamed = hash_stream(flate2::read::DeflateDecoder::new(&data[..]).take(r.rawlen as u64 + 1));
        if streamed != Some((r.digest.clone(), r.rawlen as u64)) {
            return damaged();
        }
        inflate_raw(&data, r.rawlen).unwrap_or_default()
    } else {
        if hash(&data) != r.digest {
            return damaged();
        }
        data
    };
    if body.len() != r.rawlen {
        return damaged();
    }
    Ok(body)
}

struct Row {
    kind: u8,
    codec: u8,
    name: String,
    off: usize,
    /// Where the section's shards and CRC table end.
    end: usize,
    stored: usize,
    rawlen: usize,
    digest: String,
    shard: usize,
    k: usize,
    m: usize,
}

pub fn section_name(kind: u8, name: &str) -> String {
    if name.is_empty() {
        format!("kind {kind}")
    } else {
        name.to_owned()
    }
}

fn table_rows(table: &[u8]) -> Result<Vec<Row>, DocumentFileError> {
    let count = u32_at(table, 4) as usize;
    let mut rows = Vec::new();
    let mut p = 8usize;
    for _ in 0..count {
        if p + 4 > table.len() {
            return damaged();
        }
        let (kind, codec) = (table[p], table[p + 1]);
        let nl = u16_at(table, p + 2) as usize;
        p += 4;
        if p + nl + 24 + 16 + 8 > table.len() {
            return damaged();
        }
        let name = String::from_utf8_lossy(&table[p..p + nl]).into_owned();
        p += nl;
        let off = u64_at(table, p) as usize;
        let stored = u64_at(table, p + 8) as usize;
        let rawlen = u64_at(table, p + 16) as usize;
        p += 24;
        let digest: String = table[p..p + 16].iter().map(|b| format!("{b:02x}")).collect();
        p += 16;
        let shard = u32_at(table, p) as usize;
        let k = u16_at(table, p + 4) as usize;
        let m = u16_at(table, p + 6) as usize;
        p += 8;
        if shard == 0 || k == 0 {
            return damaged();
        }
        let len = stored.div_ceil(shard * k).checked_mul((k + m) * (shard + 4));
        let Some(end) = len.and_then(|len| off.checked_add(len)) else {
            return damaged();
        };
        rows.push(Row { kind, codec, name, off, end, stored, rawlen, digest, shard, k, m });
    }
    Ok(rows)
}

fn inflate_raw(data: &[u8], rawlen: usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    flate2::read::DeflateDecoder::new(data).take(rawlen as u64 + 1).read_to_end(&mut out).ok()?;
    (out.len() == rawlen).then_some(out)
}

fn read_zip(path: &Path) -> Result<(Value, Vec<(String, Vec<u8>)>), DocumentFileError> {
    let Ok(file) = std::fs::File::open(path) else {
        return fail(format!("No such file: {}", path.display()));
    };
    let Ok(mut z) = zip::ZipArchive::new(file) else {
        return fail(format!("{} is not a FundaCAD document.", path.display()));
    };
    // Local headers that disagree with the central directory, duplicate names or overlapping entries let another
    // reader see a different document in the same file.
    if z.validate_header_consistency().is_err() {
        return fail(format!("{} is damaged and cannot be opened.", path.display()));
    }
    let total: u64 = (0..z.len()).filter_map(|i| z.by_index_raw(i).ok().map(|e| e.size())).sum();
    if total > MAX_TOTAL {
        return fail("this document expands to more than 8 GiB and was refused");
    }
    let manifest: Value =
        read_entry(&mut z, "manifest.json").and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(Value::Null);
    let Some(doc) = read_entry(&mut z, "document.json").and_then(|b| serde_json::from_slice(&b).ok()) else {
        return fail(format!("{} is not a FundaCAD document (no `features`).", path.display()));
    };
    let mut blobs = Vec::new();
    for row in manifest.get("blobs").and_then(Value::as_array).map_or(&[][..], Vec::as_slice) {
        let (Some(h), Some(entry)) =
            (row.get("hash").and_then(Value::as_str), row.get("entry").and_then(Value::as_str))
        else {
            continue;
        };
        if !is_hash(h) {
            continue;
        }
        let Some((streamed, _)) = z.by_name(entry).ok().and_then(hash_stream) else {
            continue;
        };
        if streamed != h {
            return wrong_geometry();
        }
        if let Some(data) = read_entry(&mut z, entry) {
            blobs.push((h.to_string(), data));
        }
    }
    Ok((doc, blobs))
}

fn read_entry<R: Read + Seek>(z: &mut zip::ZipArchive<R>, name: &str) -> Option<Vec<u8>> {
    let mut entry = z.by_name(name).ok()?;
    let mut out = Vec::new();
    entry.read_to_end(&mut out).ok()?;
    Some(out)
}

// Just enough CBOR to read a document.

fn cbor(b: &[u8]) -> Result<Value, DocumentFileError> {
    let (value, _) = cbor_item(b, 0, 0)?;
    Ok(value)
}

fn bad_cbor<T>() -> Result<T, DocumentFileError> {
    fail("this binary file's document is not valid CBOR")
}

fn cbor_len(b: &[u8], p: usize, ai: u8) -> Result<(Option<u64>, usize), DocumentFileError> {
    Ok(match ai {
        0..=23 => (Some(u64::from(ai)), p),
        24 if p < b.len() => (Some(u64::from(b[p])), p + 1),
        25 if p + 2 <= b.len() => (Some(u64::from(u16::from_be_bytes([b[p], b[p + 1]]))), p + 2),
        26 if p + 4 <= b.len() => (Some(u64::from(u32::from_be_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]))), p + 4),
        27 if p + 8 <= b.len() => {
            let mut n = [0u8; 8];
            n.copy_from_slice(&b[p..p + 8]);
            (Some(u64::from_be_bytes(n)), p + 8)
        }
        31 => (None, p),
        _ => return bad_cbor(),
    })
}

fn cbor_item(b: &[u8], mut p: usize, depth: usize) -> Result<(Value, usize), DocumentFileError> {
    if p >= b.len() || depth > MAX_CBOR_DEPTH {
        return bad_cbor();
    }
    let ib = b[p];
    p += 1;
    let (major, ai) = (ib >> 5, ib & 31);
    if major == 7 {
        return Ok(match ai {
            20 => (Value::Bool(false), p),
            21 => (Value::Bool(true), p),
            22 | 23 => (Value::Null, p),
            25 if p + 2 <= b.len() => (number(f16(u16::from_be_bytes([b[p], b[p + 1]]))), p + 2),
            26 if p + 4 <= b.len() => {
                (number(f64::from(f32::from_be_bytes([b[p], b[p + 1], b[p + 2], b[p + 3]]))), p + 4)
            }
            27 if p + 8 <= b.len() => {
                let mut n = [0u8; 8];
                n.copy_from_slice(&b[p..p + 8]);
                (number(f64::from_be_bytes(n)), p + 8)
            }
            _ => return bad_cbor(),
        });
    }
    let (n, mut p) = cbor_len(b, p, ai)?;
    match major {
        0 => Ok((Value::from(n.unwrap_or(0)), p)),
        1 => Ok((Value::from(-1i64 - n.unwrap_or(0) as i64), p)),
        2 | 3 => {
            let mut parts: Vec<u8> = Vec::new();
            match n {
                None => {
                    while p < b.len() && b[p] != 0xFF {
                        let (part, next) = cbor_item(b, p, depth + 1)?;
                        p = next;
                        match part {
                            Value::String(s) => parts.extend_from_slice(s.as_bytes()),
                            _ => return bad_cbor(),
                        }
                    }
                    p += 1;
                }
                Some(n) => {
                    let Some(end) = usize::try_from(n).ok().and_then(|n| p.checked_add(n)).filter(|&e| e <= b.len())
                    else {
                        return bad_cbor();
                    };
                    parts.extend_from_slice(&b[p..end]);
                    p = end;
                }
            }
            Ok((Value::String(String::from_utf8_lossy(&parts).into_owned()), p))
        }
        4 => {
            let mut out = Vec::new();
            loop {
                match n {
                    Some(n) if out.len() as u64 >= n => break,
                    None if p < b.len() && b[p] == 0xFF => break,
                    None if p >= b.len() => return bad_cbor(),
                    _ => {}
                }
                let (item, next) = cbor_item(b, p, depth + 1)?;
                out.push(item);
                p = next;
            }
            Ok((Value::Array(out), if n.is_some() { p } else { p + 1 }))
        }
        5 => {
            let mut out = Map::new();
            let mut i = 0u64;
            loop {
                match n {
                    Some(n) if i >= n => break,
                    None if p < b.len() && b[p] == 0xFF => break,
                    None if p >= b.len() => return bad_cbor(),
                    _ => {}
                }
                let (key, next) = cbor_item(b, p, depth + 1)?;
                let (value, next) = cbor_item(b, next, depth + 1)?;
                let key = match key {
                    Value::String(s) => s,
                    other => other.to_string(),
                };
                out.insert(key, value);
                p = next;
                i += 1;
            }
            Ok((Value::Object(out), if n.is_some() { p } else { p + 1 }))
        }
        // A tag: the tagged value is what matters here.
        _ => cbor_item(b, p, depth + 1),
    }
}

fn number(v: f64) -> Value {
    serde_json::Number::from_f64(v).map_or(Value::Null, Value::Number)
}

fn f16(bits: u16) -> f64 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = ((bits >> 10) & 0x1F) as i32;
    let frac = f64::from(bits & 0x3FF);
    sign * match exp {
        0 => frac * 2f64.powi(-24),
        31 => {
            if frac == 0.0 {
                f64::INFINITY
            } else {
                f64::NAN
            }
        }
        _ => (frac / 1024.0 + 1.0) * 2f64.powi(exp - 15),
    }
}
