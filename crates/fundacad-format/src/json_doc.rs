//! The readable `.funda.json` and older text documents. JSON has nowhere for an import's BREP, so the referenced geometry rides in one
//! top-level map of content hash to base64 BinTools bytes, written last so a person sees the feature tree first.
//! Opening publishes each blob only once its bytes prove the hash, as the binary and ZIP readers do.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use base64::Engine;
use blake2::digest::consts::U16;
use blake2::{Blake2b, Digest};

use crate::preview::PREVIEW_KEY;

pub const DOC_EXT: &str = "funda";
pub const TEXT_DOC_EXT: &str = "funda.json";
pub const BINARY_DOC_EXT: &str = "fundab";

/// Top-level key of a JSON document holding the geometry its imports reference.
pub const EMBEDDED_GEOMETRY_KEY: &str = "geometry";

const MAX_TOTAL: u64 = 8 << 30;
/// Opening parses the whole text, so this bounds the memory an open needs. A bigger model saves as a binary document.
pub const MAX_DOC_TEXT: u64 = 1 << 30;

const DAMAGED: &str = "This document's embedded geometry is damaged and cannot be opened.";

type Blake2b128 = Blake2b<U16>;

pub fn is_binary_doc_path(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(DOC_EXT) || e.eq_ignore_ascii_case(BINARY_DOC_EXT))
}

pub fn is_text_doc_path(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("json"))
        && path.file_stem().and_then(|s| Path::new(s).extension()).is_some_and(|e| e.eq_ignore_ascii_case(DOC_EXT))
}

pub(crate) fn is_hash(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn hash_hex(data: &[u8]) -> String {
    let mut h = Blake2b128::new();
    h.update(data);
    crate::fnda::hex(&h.finalize())
}

/// Hashes what is read through it.
struct Hashed<R>(R, Blake2b128);

impl<R: Read> Read for Hashed<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.0.read(buf)?;
        self.1.update(&buf[..n]);
        Ok(n)
    }
}

fn temp_sibling(target: &Path) -> PathBuf {
    let mut b = [0u8; 8];
    let _ = getrandom::getrandom(&mut b);
    let mut n = target.as_os_str().to_os_string();
    n.push(format!(".tmp-{}-{}", std::process::id(), u64::from_le_bytes(b)));
    PathBuf::from(n)
}

fn fsync_dir(dir: &Path) {
    if let Ok(f) = File::open(dir) {
        let _ = f.sync_all();
    }
}

/// Publish a document at `dest` as pretty JSON, atomically. The geometry map is spliced onto the frontend's own text
/// rather than reserialised, because serde_json sorts keys and the file is meant for a person to read. The JPEG `preview`
/// of the model stands before it.
pub fn write_json_document(
    dest: &Path,
    document_json: &str,
    blob_paths: &BTreeMap<String, PathBuf>,
    preview: Option<&[u8]>,
) -> Result<(), String> {
    write_json_document_within(dest, document_json, blob_paths, preview, MAX_DOC_TEXT)
}

pub fn write_json_document_within(
    dest: &Path,
    document_json: &str,
    blob_paths: &BTreeMap<String, PathBuf>,
    preview: Option<&[u8]>,
    limit: u64,
) -> Result<(), String> {
    let value: serde_json::Value =
        serde_json::from_str(document_json).map_err(|e| format!("the document is not valid JSON: {e}"))?;
    let obj = value.as_object().ok_or("the document is not a JSON object")?;
    if obj.contains_key(EMBEDDED_GEOMETRY_KEY) {
        return Err(format!("the document already has a `{EMBEDDED_GEOMETRY_KEY}` field"));
    }
    let trimmed = document_json.trim_end();
    let body = trimmed[..trimmed.len() - 1].trim_end();
    let preview = preview.filter(|p| crate::preview::fits(p) && body != "{" && !obj.contains_key(PREVIEW_KEY));
    let preview = preview.map(|p| format!(",\n  \"{PREVIEW_KEY}\": {}", crate::preview::value(body, p)));
    let mut text_len = body.len() as u64 + 64;
    for (hash, src) in blob_paths {
        if !is_hash(hash) {
            return Err(format!("not a geometry hash: {hash}"));
        }
        let meta = std::fs::metadata(src).map_err(|e| format!("could not read geometry {}: {e}", src.display()))?;
        text_len = text_len.saturating_add(meta.len().div_ceil(3) * 4 + 64);
    }
    if text_len > MAX_DOC_TEXT {
        return Err(format!(
            "This document is larger than the {} MiB a text file can hold. Save a new .funda file instead.",
            MAX_DOC_TEXT >> 20
        ));
    }
    let preview = preview.filter(|p| text_len + p.len() as u64 <= MAX_DOC_TEXT);

    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let tmp = temp_sibling(dest);
    let build = || -> Result<(), String> {
        let mut out = std::io::BufWriter::new(File::create(&tmp).map_err(|e| e.to_string())?);
        let w = |out: &mut std::io::BufWriter<File>, s: &str| out.write_all(s.as_bytes()).map_err(|e| e.to_string());
        w(&mut out, body)?;
        w(&mut out, preview.as_deref().unwrap_or_default())?;
        if !blob_paths.is_empty() {
            if body != "{" {
                w(&mut out, ",")?;
            }
            w(&mut out, &format!("\n  \"{EMBEDDED_GEOMETRY_KEY}\": {{"))?;
            for (i, (hash, src)) in blob_paths.iter().enumerate() {
                w(&mut out, &format!("{}\n    \"{hash}\": \"", if i == 0 { "" } else { "," }))?;
                let f = File::open(src).map_err(|e| format!("{}: {e}", src.display()))?;
                let mut f = Hashed(f, Blake2b128::new());
                {
                    let mut enc =
                        base64::write::EncoderWriter::new(&mut out, &base64::engine::general_purpose::STANDARD);
                    std::io::copy(&mut f, &mut enc).map_err(|e| e.to_string())?;
                    enc.finish().map_err(|e| e.to_string())?;
                }
                if crate::fnda::hex(&f.1.finalize()) != *hash {
                    return Err(crate::container::GEOMETRY_DAMAGED.into());
                }
                w(&mut out, "\"")?;
            }
            w(&mut out, "\n  }")?;
        }
        w(&mut out, "\n}\n")?;
        let file = out.into_inner().map_err(|e| e.to_string())?;
        if file.metadata().map_err(|e| e.to_string())?.len() > limit.min(MAX_DOC_TEXT) {
            return Err("This document is too large for a text file. Save a new .funda file instead.".into());
        }
        file.sync_all().map_err(|e| e.to_string())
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
    Ok(())
}

const NOT_TEXT: &str = "This document is not valid UTF-8 text.";

pub fn read_text_capped(path: &Path, cap: u64) -> Result<String, String> {
    String::from_utf8(read_capped(path, cap)?).map_err(|_| NOT_TEXT.to_string())
}

pub(crate) fn read_capped(path: &Path, cap: u64) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|e| e.to_string())?;
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    read_within(file, len, cap)
}

pub(crate) fn too_big(cap: u64) -> String {
    format!("This document is larger than {} MiB and was refused.", cap >> 20)
}

pub fn read_text_within(src: impl Read, len: u64, cap: u64) -> Result<String, String> {
    String::from_utf8(read_within(src, len, cap)?).map_err(|_| NOT_TEXT.to_string())
}

/// `len` is the size the file system reports. The read is capped too, as a file can grow after the check.
pub(crate) fn read_within(src: impl Read, len: u64, cap: u64) -> Result<Vec<u8>, String> {
    if len > cap {
        return Err(too_big(cap));
    }
    let mut bytes = Vec::new();
    src.take(cap.saturating_add(1)).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > cap {
        return Err(too_big(cap));
    }
    Ok(bytes)
}

/// Open a JSON document: publish its geometry into `blob_dir`, each blob verified against its hash, and return the
/// document without the map and without its picture. Text that is not a JSON object comes back untouched for the
/// frontend to report.
pub fn read_json_document(path: &Path, blob_dir: &Path) -> Result<String, String> {
    unpack(read_capped(path, MAX_DOC_TEXT)?, blob_dir)
}

pub(crate) fn unpack(bytes: Vec<u8>, blob_dir: &Path) -> Result<String, String> {
    let mut text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(e) => crate::preview::cut_broken(e.as_bytes()).ok_or(NOT_TEXT)?,
    };
    let names = |key: &str| text.contains(&format!("\"{key}\""));
    let (geometry, preview) = (names(EMBEDDED_GEOMETRY_KEY), names(PREVIEW_KEY));
    if !geometry && !preview {
        return Ok(text);
    }
    if let Some(document) = preview.then(|| crate::preview::cut(&text)).flatten() {
        return Ok(document);
    }
    let mut value: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => {
            let without = crate::preview::cut_broken(text.as_bytes());
            let Some((t, v)) = without.and_then(|t| serde_json::from_str(&t).ok().map(|v| (t, v))) else {
                return Ok(text);
            };
            text = t;
            v
        }
    };
    let Some(document) = value.as_object_mut() else { return Ok(text) };
    let preview = document.shift_remove(PREVIEW_KEY).is_some();
    let Some(geometry) = document.shift_remove(EMBEDDED_GEOMETRY_KEY) else {
        return if preview { serde_json::to_string(&value).map_err(|e| e.to_string()) } else { Ok(text) };
    };
    let map = geometry.as_object().ok_or(DAMAGED)?;
    std::fs::create_dir_all(blob_dir).map_err(|e| e.to_string())?;
    let mut total: u64 = 0;
    for (hash, data) in map {
        let b64 = data.as_str().filter(|_| is_hash(hash)).ok_or(DAMAGED)?;
        total = total.saturating_add(b64.len() as u64 / 4 * 3);
        if total > MAX_TOTAL {
            return Err(format!("This document expands to more than {} GiB and was refused.", MAX_TOTAL >> 30));
        }
        let final_path = blob_dir.join(format!("{hash}.bbrep"));
        if final_path.exists() {
            continue;
        }
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(|_| DAMAGED.to_string())?;
        if hash_hex(&bytes) != *hash {
            return Err("This document's geometry does not match its hash, the file is damaged \
                        or was modified. Opening it was refused rather than showing you the \
                        wrong shape."
                .to_string());
        }
        let tmp = temp_sibling(&final_path);
        let publish = || -> Result<(), String> {
            let mut out = File::create(&tmp).map_err(|e| e.to_string())?;
            out.write_all(&bytes).map_err(|e| e.to_string())?;
            out.sync_all().map_err(|e| e.to_string())?;
            std::fs::rename(&tmp, &final_path).map_err(|e| e.to_string())
        };
        if let Err(e) = publish() {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }
    fsync_dir(blob_dir);
    serde_json::to_string(&value).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_matches_the_blob_store() {
        assert_eq!(hash_hex(b"fundacad"), "5648909c8c0ccf6096c0e672255e68a0");
    }
}
