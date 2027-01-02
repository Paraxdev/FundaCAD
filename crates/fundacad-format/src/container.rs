//! The ZIP document container, format 1: the document JSON plus the geometry it references by content hash. On the 356
//! MiB STEP reference, base64 BREP in JSON is 541.8 MiB; BinTools is 224.1 MiB, 83.5 deflated, and reloads in 1.9 s.
//! The app owns it, not the engine worker, so a save never depends on a restarting worker. Two rules: hash the STORED
//! bytes once at write time, since `write(read(x)) != x` for BREP, and never use an archive name as a path: blobs
//! publish under the verified hash, so zip-slip is impossible.
//!
//! ```text
//! manifest.json        STORED, first, readable without a decompressor
//! document.json        DEFLATE, the CadDocument, carrying its own `version`
//! geom/<hash>.bbrep    DEFLATE, binary OCCT BinTools; the NAME is the hash
//! mesh/<key>.bin       DEFLATE(1), packed f32/u32; optional, skippable
//! ```

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

use blake2::digest::consts::U16;
use blake2::{Blake2b, Digest};
use serde::{Deserialize, Serialize};
use zip::write::SimpleFileOptions;

/// Bumped only when the ZIP layout changes, apart from the document's own `version` (migrate.ts FORMAT_VERSION): a
/// document migration does not reshape the archive, and vice versa.
pub const CONTAINER_VERSION: u32 = 1;

pub const HASH_ALG: &str = "blake2b-128";

const MANIFEST_NAME: &str = "manifest.json";
const DOCUMENT_NAME: &str = "document.json";

/// Zip-bomb guard on the declared sizes in the central directory, refused before inflating a byte. Absolute, not a
/// ratio: sparse blobs and pretty JSON deflate ~1000x legitimately, and the expanded size is what makes a bomb harmful.
const MAX_TOTAL_UNCOMPRESSED: u64 = 8 << 30; // 8 GiB

/// A save that stored geometry under a hash it does not have would leave a file no open accepts.
pub(crate) const GEOMETRY_DAMAGED: &str =
    "The imported geometry of this document is damaged, so the file was not written.";

type Blake2b128 = Blake2b<U16>;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct BlobRow {
    pub entry: String,
    pub hash: String,
    pub bytes: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct MeshRow {
    pub entry: String,
    pub key: String,
    pub bytes: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Manifest {
    pub container: u32,
    #[serde(rename = "hashAlg")]
    pub hash_alg: String,
    #[serde(default)]
    pub app: String,
    #[serde(default)]
    pub blobs: Vec<BlobRow>,
    #[serde(default)]
    pub meshes: Vec<MeshRow>,
}

/// The content hash of a blob, taken once on the bytes as first produced. Production code only verifies hashes while
/// streaming; this pins the digest the format uses, checked by `hash_matches_python`.
#[allow(dead_code)]
pub fn hash_bytes(data: &[u8]) -> String {
    let mut h = Blake2b128::new();
    h.update(data);
    hex(&h.finalize())
}

/// `hash_bytes` of a file, read a piece at a time.
pub fn hash_file(path: &Path) -> std::io::Result<String> {
    hash_reader(&mut File::open(path)?)
}

fn hash_reader(file: &mut File) -> std::io::Result<String> {
    let mut h = Blake2b128::new();
    std::io::copy(file, &mut h)?;
    Ok(hex(&h.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// True if `path` is a packaged document, format 2 or the older ZIP, rather than
/// a legacy plain-JSON one. Cheap: reads the first bytes.
pub fn looks_like_container(path: &Path) -> bool {
    crate::fnda::looks_like_fnda(path) || looks_like_zip(path)
}

fn looks_like_zip(path: &Path) -> bool {
    let mut buf = [0u8; 2];
    File::open(path).and_then(|mut f| f.read_exact(&mut buf)).map(|_| &buf == b"PK").unwrap_or(false)
}

pub fn is_safe_key(key: &str) -> bool {
    !key.is_empty()
        && !key.contains("..")
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        && !names_a_device(key)
}

/// Windows maps these names to a device whatever extension follows; refused on every OS so a file stays portable.
fn names_a_device(key: &str) -> bool {
    let stem = key.split('.').next().unwrap_or("").to_ascii_uppercase();
    let numbered =
        |base: &str| stem.strip_prefix(base).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || numbered("COM") || numbered("LPT")
}

/// fsync a directory so a rename INTO it is durable across a crash. Tolerant of
/// filesystems that refuse the operation outright.
fn fsync_dir(dir: &Path) {
    if let Ok(f) = File::open(dir) {
        let _ = f.sync_all();
    }
}

/// A temp path that cannot collide, in the SAME directory as the target, a temp
/// dir on another filesystem would make the rename fail with EXDEV.
fn temp_sibling(target: &Path) -> PathBuf {
    let mut n = target.as_os_str().to_os_string();
    n.push(format!(".tmp-{}", uuid_hex()));
    PathBuf::from(n)
}

fn uuid_hex() -> String {
    let mut b = [0u8; 16];
    // Failure here would mean no entropy source at all; a timestamp is a fine
    // fallback for a name that only has to be unique within one directory.
    if getrandom::getrandom(&mut b).is_err() {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        b[..16].copy_from_slice(&t.to_le_bytes()[..16.min(16)]);
    }
    hex(&b)
}

/// Publish a document at `dest` in the current format (format 2, fnda.rs), with the JPEG `preview` of its model when
/// there is one that fits, atomically: built at a sibling temp path, fsynced, then renamed over the target.
pub fn write_container(
    dest: &Path,
    document_json: &str,
    blob_paths: &BTreeMap<String, PathBuf>,
    mesh_paths: &BTreeMap<String, PathBuf>,
    carried: &[(crate::fnda::Carried, PathBuf)],
    preview: Option<&[u8]>,
    app: &str,
) -> Result<Manifest, String> {
    let info = crate::fnda::json_to_cbor(&serde_json::json!({ "app": app, "hashAlg": HASH_ALG }).to_string())?;
    let document = crate::fnda::json_to_cbor(document_json)?;
    let meshes: BTreeMap<String, PathBuf> =
        mesh_paths.iter().filter(|(k, p)| is_safe_key(k) && p.exists()).map(|(k, p)| (k.clone(), p.clone())).collect();
    let carried: Vec<(crate::fnda::Carried, PathBuf)> = carried.iter().filter(|(_, p)| p.exists()).cloned().collect();
    crate::fnda::check_writable(&document, blob_paths)?;
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let picture = preview.filter(|p| crate::preview::fits(p)).map(|p| crate::preview::section(&document, p));
    let mut sections = crate::fnda::document_sections(&info, &document, blob_paths, &meshes, &carried);
    sections.extend(picture.as_deref().map(|bytes| crate::fnda::SectionSpec {
        kind: crate::fnda::KIND_PREVIEW,
        name: "preview".into(),
        source: crate::fnda::Source::Bytes(bytes),
        layout: crate::fnda::LARGE_LAYOUT,
    }));
    let tmp = temp_sibling(dest);
    let build = || -> Result<Vec<crate::fnda::Entry>, String> {
        let mut file = std::io::BufWriter::new(File::create(&tmp).map_err(|e| e.to_string())?);
        let entries = crate::fnda::write(&mut file, &sections)?;
        let file = file.into_inner().map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        if entries.iter().any(|e| e.kind == crate::fnda::KIND_GEOMETRY && e.name != hex(&e.raw_hash)) {
            return Err(GEOMETRY_DAMAGED.into());
        }
        Ok(entries)
    };
    let entries = match build() {
        Ok(e) => e,
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    };
    if let Err(e) = std::fs::rename(&tmp, dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    if let Some(parent) = dest.parent() {
        fsync_dir(parent);
    }
    Ok(manifest_of(&entries, app))
}

/// The manifest a format 2 file implies, for callers written against the ZIP one.
fn manifest_of(entries: &[crate::fnda::Entry], app: &str) -> Manifest {
    Manifest {
        container: CONTAINER_VERSION,
        hash_alg: HASH_ALG.to_string(),
        app: app.to_string(),
        blobs: entries
            .iter()
            .filter(|e| e.kind == crate::fnda::KIND_GEOMETRY)
            .map(|e| BlobRow { entry: format!("geom/{}.bbrep", e.name), hash: e.name.clone(), bytes: e.raw_len })
            .collect(),
        meshes: entries
            .iter()
            .filter(|e| e.kind == crate::fnda::KIND_MESH)
            .map(|e| MeshRow { entry: format!("mesh/{}.bin", e.name), key: e.name.clone(), bytes: e.raw_len })
            .collect(),
    }
}

/// Publish a ZIP container (format 1) at `dest`, atomically. The app no longer writes it; kept so the old file reader
/// stays tested against real ones. `blob_paths` maps hash to a path with exactly the hashed bytes; `mesh_paths` is an
/// optional reopen cache. Built at a sibling temp path, fsynced, then renamed, so a crash never leaves a torn file.
pub fn write_zip_container(
    dest: &Path,
    document_json: &str,
    blob_paths: &BTreeMap<String, PathBuf>,
    mesh_paths: &BTreeMap<String, PathBuf>,
    app: &str,
) -> Result<Manifest, String> {
    let mut manifest = Manifest {
        container: CONTAINER_VERSION,
        hash_alg: HASH_ALG.to_string(),
        app: app.to_string(),
        blobs: Vec::new(),
        meshes: Vec::new(),
    };
    for (h, src) in blob_paths {
        let bytes =
            std::fs::metadata(src).map_err(|e| format!("could not read geometry {}: {e}", src.display()))?.len();
        manifest.blobs.push(BlobRow { entry: format!("geom/{h}.bbrep"), hash: h.clone(), bytes });
    }
    for (k, src) in mesh_paths {
        let bytes = match std::fs::metadata(src) {
            Ok(m) => m.len(),
            Err(_) => continue, // a cache entry that vanished is not an error
        };
        manifest.meshes.push(MeshRow { entry: format!("mesh/{k}.bin"), key: k.clone(), bytes });
    }

    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let tmp = temp_sibling(dest);

    // Any failure past this point must not leave a temp file behind, and must
    // leave the previous file untouched.
    let build = || -> Result<(), String> {
        let file = File::create(&tmp).map_err(|e| e.to_string())?;
        let mut z = zip::ZipWriter::new(file);

        // STORED and first, so the manifest is readable by a hex dump or a
        // minimal reader with no decompressor in the loop.
        let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
        let deflated =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
        // Packed f32/u32 barely compresses; level 1 keeps the write fast.
        let deflated_fast = deflated.compression_level(Some(1));

        z.start_file(MANIFEST_NAME, stored).map_err(|e| e.to_string())?;
        let manifest_json = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
        z.write_all(manifest_json.as_bytes()).map_err(|e| e.to_string())?;

        z.start_file(DOCUMENT_NAME, deflated).map_err(|e| e.to_string())?;
        z.write_all(document_json.as_bytes()).map_err(|e| e.to_string())?;

        for row in &manifest.blobs {
            z.start_file(&row.entry, deflated).map_err(|e| e.to_string())?;
            copy_into(&mut z, &blob_paths[&row.hash])?;
        }
        for row in &manifest.meshes {
            z.start_file(&row.entry, deflated_fast).map_err(|e| e.to_string())?;
            copy_into(&mut z, &mesh_paths[&row.key])?;
        }

        let mut file = z.finish().map_err(|e| e.to_string())?;
        file.flush().map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        Ok(())
    };

    if let Err(e) = build() {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    if let Some(parent) = dest.parent() {
        fsync_dir(parent);
    }
    Ok(manifest)
}

/// A new file takes its format from its name. An existing document keeps its encoding, even after a rename.
pub fn binary_for_save(path: &Path) -> bool {
    if path.metadata().is_ok_and(|m| m.is_file() && m.len() > 0) {
        if looks_like_container(path) {
            return true;
        }
        if let Ok(file) = File::open(path) {
            let first = std::io::BufReader::new(file).bytes().find(|b| !matches!(b, Ok(c) if c.is_ascii_whitespace()));
            if matches!(first, Some(Ok(b'{'))) {
                return false;
            }
        }
    }
    crate::json_doc::is_binary_doc_path(path)
}

/// Write a document in the format selected by `binary_for_save`. A JSON file has no
/// sections, so `carried` is written to a binary one only.
pub fn write_document(
    dest: &Path,
    document_json: &str,
    blob_paths: &BTreeMap<String, PathBuf>,
    mesh_paths: &BTreeMap<String, PathBuf>,
    carried: &[(crate::fnda::Carried, PathBuf)],
    app: &str,
) -> Result<(), String> {
    if binary_for_save(dest) {
        write_container(dest, document_json, blob_paths, mesh_paths, carried, None, app).map(|_| ())
    } else {
        crate::json_doc::write_json_document(dest, document_json, blob_paths, None)
    }
}

/// Open any document, whatever its extension says: the format is read from the
/// bytes, so a binary file renamed to `.funda` still opens.
pub fn open_document_checked(path: &Path, blob_dir: &Path) -> Result<(String, crate::fnda::RepairReport), String> {
    open_document_full(path, blob_dir, None).map(|o| (o.document, o.report))
}

pub struct OpenedFile {
    pub document: String,
    pub report: crate::fnda::RepairReport,
    pub carried: Vec<crate::fnda::Carried>,
}

/// `open_document_checked`, also copying the sections of a kind this version
/// does not read into `carry_dir`, so a save can write them back.
pub fn open_document_full(path: &Path, blob_dir: &Path, carry_dir: Option<&Path>) -> Result<OpenedFile, String> {
    open_from(File::open(path).map_err(|e| e.to_string())?, blob_dir, carry_dir, None)
}

/// A rename during an open must not change the fingerprint of the document being read.
pub fn open_document_hashed(
    file: File,
    blob_dir: &Path,
    carry_dir: Option<&Path>,
) -> Result<(OpenedFile, String), String> {
    let mut hash = String::new();
    let opened = open_from(file, blob_dir, carry_dir, Some(&mut hash))?;
    Ok((opened, hash))
}

fn open_from(
    mut file: File,
    blob_dir: &Path,
    carry_dir: Option<&Path>,
    hash: Option<&mut String>,
) -> Result<OpenedFile, String> {
    use crate::json_doc;
    let binary = crate::fnda::has_header(&mut file);
    file.rewind().map_err(|e| e.to_string())?;
    let mut magic = [0; 2];
    let zip = !binary && file.read_exact(&mut magic).is_ok() && &magic == b"PK";
    file.rewind().map_err(|e| e.to_string())?;
    if !binary && !zip {
        let len = file.metadata().map_err(|e| e.to_string())?.len();
        let bytes = json_doc::read_within(file, len, json_doc::MAX_DOC_TEXT)?;
        if let Some(hash) = hash {
            *hash = hash_bytes(&bytes);
        }
        let document = json_doc::unpack(bytes, blob_dir)?;
        return Ok(OpenedFile { document, report: Default::default(), carried: Vec::new() });
    }
    if let Some(hash) = hash {
        *hash = hash_reader(&mut file).map_err(|e| e.to_string())?;
        file.rewind().map_err(|e| e.to_string())?;
    }
    if binary {
        let o = crate::fnda::read_from(file, blob_dir, carry_dir, &Default::default())?;
        return Ok(OpenedFile { document: o.document_json, report: o.report, carried: o.carried });
    }
    let (document, _) = read_zip_container(file, blob_dir)?;
    Ok(OpenedFile { document, report: Default::default(), carried: Vec::new() })
}

pub struct OpenedBytes {
    pub document: String,
    pub report: crate::fnda::RepairReport,
    pub carried: Vec<crate::fnda::Carried>,
    pub was_container: bool,
}

/// `open_document_checked` for a document held as bytes with no path, like a file dropped on a webview that does not
/// name its paths. The readers need a seekable file, so the bytes are staged in a temp file first.
pub fn open_document_bytes(bytes: &[u8], blob_dir: &Path, carry_dir: Option<&Path>) -> Result<OpenedBytes, String> {
    let staged = std::env::temp_dir().join(format!("fundacad-open-{}.tmp", uuid_hex()));
    std::fs::write(&staged, bytes).map_err(|e| format!("could not stage the document for opening ({e})"))?;
    let was_container = looks_like_container(&staged);
    let opened = open_document_full(&staged, blob_dir, carry_dir);
    let _ = std::fs::remove_file(&staged);
    opened.map(|o| OpenedBytes { document: o.document, report: o.report, carried: o.carried, was_container })
}

fn copy_into<W: Write + Seek>(z: &mut zip::ZipWriter<W>, src: &Path) -> Result<(), String> {
    let mut f = File::open(src).map_err(|e| format!("{}: {e}", src.display()))?;
    std::io::copy(&mut f, z).map_err(|e| e.to_string())?;
    Ok(())
}

fn open_archive(f: File) -> Result<zip::ZipArchive<File>, String> {
    let damaged = |_| "This document is damaged and cannot be opened.".to_string();
    let mut z = zip::ZipArchive::new(f).map_err(damaged)?;
    // Local headers that disagree with the central directory, duplicate names or overlapping entries let another
    // reader see a different document in the same file.
    z.validate_header_consistency().map_err(damaged)?;
    Ok(z)
}

/// Refuse a bomb BEFORE inflating anything.
fn guard(z: &mut zip::ZipArchive<File>) -> Result<(), String> {
    let mut total: u64 = 0;
    for i in 0..z.len() {
        total = total.saturating_add(z.by_index_raw(i).map_err(|e| e.to_string())?.size());
        if total > MAX_TOTAL_UNCOMPRESSED {
            return Err(format!(
                "This document expands to more than {} GiB and was refused.",
                MAX_TOTAL_UNCOMPRESSED >> 30
            ));
        }
    }
    Ok(())
}

/// A save may append versions and move branch heads, but every saved tree and its objects must survive.
pub fn keeps_versions(path: &Path, next: Option<&serde_json::Value>, in_place: bool) -> bool {
    use serde_json::Value;
    let old = match saved_versions(path) {
        Ok(Some(history)) => history.versions,
        Ok(None) => return true,
        Err(_) => return false,
    };
    let empty = |repo: &Value| {
        repo.is_null()
            || repo.as_object().is_some_and(|r| {
                r.iter().all(|(key, value)| match (key.as_str(), value) {
                    ("current", _) => true,
                    ("versions", Value::Array(rows)) => rows.is_empty(),
                    ("branches" | "objects", Value::Object(map)) => map.is_empty(),
                    _ => false,
                })
            })
    };
    let Some(old) = old.filter(|repo| !empty(repo)) else {
        return in_place || next.is_none_or(empty);
    };
    if Some(&old) == next {
        return true;
    }
    let Some(repo) = old.as_object() else { return false };
    let next = next.unwrap_or(&Value::Null);
    repo.iter().all(|(key, value)| match (key.as_str(), value) {
        ("current", _) => true,
        ("branches", Value::Object(branches)) => branches.keys().all(|name| next["branches"].get(name).is_some()),
        ("versions", Value::Array(rows)) => {
            rows.is_empty() || next[key].as_array().is_some_and(|new| new.starts_with(rows))
        }
        ("objects", Value::Object(objects)) => objects.iter().all(|(id, object)| next[key].get(id) == Some(object)),
        _ => next.get(key) == Some(value),
    })
}

#[derive(Deserialize)]
struct History {
    versions: Option<serde_json::Value>,
}

fn saved_versions(path: &Path) -> Result<Option<History>, String> {
    use std::io::BufReader;
    let mut file = match File::open(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        other => other.map_err(|e| e.to_string())?,
    };
    let history: History = if crate::fnda::looks_like_fnda(path) {
        let bytes = crate::fnda::read_section_of_kind(path, crate::fnda::KIND_DOCUMENT)?.ok_or("missing document")?;
        ciborium::from_reader(bytes.as_slice()).map_err(|e| e.to_string())?
    } else if looks_like_zip(path) {
        let mut archive = open_archive(file)?;
        guard(&mut archive)?;
        let doc = archive.by_name(DOCUMENT_NAME).map_err(|e| e.to_string())?;
        serde_json::from_reader(BufReader::new(doc)).map_err(|e| e.to_string())?
    } else {
        let mut magic = [0; 8];
        let n = file.read(&mut magic).map_err(|e| e.to_string())?;
        if n == 0 || magic[..n].iter().find(|c| !c.is_ascii_whitespace()).is_some_and(|c| *c != b'{') {
            return Ok(None);
        }
        file.rewind().map_err(|e| e.to_string())?;
        let cap = crate::json_doc::MAX_DOC_TEXT;
        match serde_json::from_reader(BufReader::new(file.take(cap))) {
            Ok(history) => history,
            Err(e) => {
                let bytes = crate::json_doc::read_capped(path, cap)?;
                if let Some(text) = crate::preview::cut_broken(&bytes) {
                    return serde_json::from_str(&text).map(Some).map_err(|e| e.to_string());
                }
                // An approved overwrite can replace a truncated geometry map if no history could be lost.
                let key = b"\"versions\"";
                if e.is_eof() && !bytes.windows(key.len()).any(|w| w == key) {
                    return Ok(None);
                }
                return Err(e.to_string());
            }
        }
    };
    Ok(Some(history))
}

/// The manifest alone, without inflating any geometry. The error strings are
/// user-facing.
pub fn read_manifest(path: &Path) -> Result<Manifest, String> {
    manifest_in(&mut open_archive(File::open(path).map_err(|e| e.to_string())?)?)
}

fn manifest_in(z: &mut zip::ZipArchive<File>) -> Result<Manifest, String> {
    guard(z)?;
    let mut raw = String::new();
    z.by_name(MANIFEST_NAME)
        .map_err(|_| "This document is missing its manifest and cannot be opened.".to_string())?
        .read_to_string(&mut raw)
        .map_err(|_| "This document has an unreadable manifest and cannot be opened.".to_string())?;
    let manifest: Manifest = serde_json::from_str(&raw)
        .map_err(|_| "This document has an unreadable manifest and cannot be opened.".to_string())?;

    if manifest.container > CONTAINER_VERSION {
        return Err(format!(
            "This document uses a newer FundaCAD container format (v{}). \
             Update FundaCAD to open it.",
            manifest.container
        ));
    }
    if manifest.hash_alg != HASH_ALG {
        return Err(format!("This document uses an unsupported hash ({}).", manifest.hash_alg));
    }
    Ok(manifest)
}

/// Open a container: extract its geometry into `blob_dir` and return `(document_json, manifest)`. Each blob streams to
/// a temp file while hashed and publishes under that hash only when it matches the manifest; a mismatch means
/// truncation or tampering and is a hard error.
pub fn read_container(path: &Path, blob_dir: &Path) -> Result<(String, Manifest), String> {
    read_container_checked(path, blob_dir).map(|(doc, manifest, _)| (doc, manifest))
}

/// As `read_container`, also saying what had to be repaired on the way in.
pub fn read_container_checked(
    path: &Path,
    blob_dir: &Path,
) -> Result<(String, Manifest, crate::fnda::RepairReport), String> {
    if crate::fnda::looks_like_fnda(path) {
        let opened = crate::fnda::read_file(path, blob_dir, None)?;
        let manifest = manifest_of(&opened.entries, "");
        return Ok((opened.document_json, manifest, opened.report));
    }
    read_zip_container(File::open(path).map_err(|e| e.to_string())?, blob_dir)
        .map(|(doc, manifest)| (doc, manifest, crate::fnda::RepairReport::default()))
}

fn read_zip_container(file: File, blob_dir: &Path) -> Result<(String, Manifest), String> {
    let mut z = open_archive(file)?;
    let manifest = manifest_in(&mut z)?;
    if !manifest.blobs.iter().all(|row| crate::json_doc::is_hash(&row.hash)) || rows_share_an_entry(&manifest.blobs) {
        return Err("This document is damaged and cannot be opened.".to_string());
    }
    std::fs::create_dir_all(blob_dir).map_err(|e| e.to_string())?;

    let mut document_json = String::new();
    z.by_name(DOCUMENT_NAME)
        .map_err(|_| "This document is missing its contents and cannot be opened.".to_string())?
        .read_to_string(&mut document_json)
        .map_err(|_| "This document is damaged and cannot be opened.".to_string())?;

    for row in &manifest.blobs {
        let final_path = blob_dir.join(format!("{}.bbrep", row.hash));
        if final_path.exists() {
            continue; // same hash => same bytes; nothing to do
        }
        extract_verified(&mut z, &row.entry, &row.hash, &final_path, blob_dir)?;
    }

    Ok((document_json, manifest))
}

/// One entry holds one set of bytes, so it matches one hash. With that and one extraction per hash, an open inflates
/// each archive entry at most once, so the declared total `guard` checked is the budget for the whole open.
fn rows_share_an_entry(rows: &[BlobRow]) -> bool {
    let mut hash_of: BTreeMap<&str, &str> = BTreeMap::new();
    rows.iter().any(|row| *hash_of.entry(&row.entry).or_insert(&row.hash) != row.hash)
}

fn extract_verified(
    z: &mut zip::ZipArchive<File>,
    entry: &str,
    want_hash: &str,
    final_path: &Path,
    dest_dir: &Path,
) -> Result<(), String> {
    let tmp = temp_sibling(final_path);
    let mut run = || -> Result<(), String> {
        let mut src =
            z.by_name(entry).map_err(|_| format!("This document is missing part of its geometry ({entry})."))?;
        let mut out = File::create(&tmp).map_err(|e| e.to_string())?;
        let mut h = Blake2b128::new();
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = src.read(&mut buf).map_err(|_| "This document is damaged and cannot be opened.".to_string())?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        }
        out.flush().map_err(|e| e.to_string())?;
        out.sync_all().map_err(|e| e.to_string())?;
        if hex(&h.finalize()) != want_hash {
            return Err("This document's geometry does not match its manifest, the file \
                        is damaged or was modified. Opening it was refused rather than \
                        showing you the wrong shape."
                .to_string());
        }
        Ok(())
    };
    if let Err(e) = run() {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, final_path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    fsync_dir(dest_dir);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fundacad_container_{tag}_{}", uuid_hex()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Zip-slip: an archive naming its blob `../../evil` must not write there.
    /// The destination comes from the hash WE computed, so the name is inert.
    #[test]
    fn entry_names_are_never_used_as_paths() {
        let dir = tmpdir("slip");
        let data = b"payload".repeat(100);
        let h = hash_bytes(&data);
        let evil = dir.join("evil.funda");
        {
            let mut z = zip::ZipWriter::new(File::create(&evil).unwrap());
            let opts = SimpleFileOptions::default();
            let manifest = Manifest {
                container: 1,
                hash_alg: HASH_ALG.to_string(),
                app: String::new(),
                blobs: vec![BlobRow {
                    entry: "../../../../tmp/pwned.bbrep".into(),
                    hash: h.clone(),
                    bytes: data.len() as u64,
                }],
                meshes: vec![MeshRow { entry: "m".into(), key: "../../pwned".into(), bytes: 1 }],
            };
            z.start_file(MANIFEST_NAME, opts).unwrap();
            z.write_all(serde_json::to_string(&manifest).unwrap().as_bytes()).unwrap();
            z.start_file(DOCUMENT_NAME, opts).unwrap();
            z.write_all(br#"{"version":5}"#).unwrap();
            z.start_file("../../../../tmp/pwned.bbrep", opts).unwrap();
            z.write_all(&data).unwrap();
            z.finish().unwrap();
        }

        let out = dir.join("blobs");
        read_container(&evil, &out).unwrap();
        let names: Vec<_> =
            std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
        assert_eq!(names, vec![format!("{h}.bbrep")], "nothing escaped the store");
        assert!(!is_safe_key("../../pwned"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
