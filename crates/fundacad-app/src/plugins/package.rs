//! `.fplugin` packages, docs/fc2/plugin-api.md: a zip with a manifest, wasm, assets and an optional signature. Reading
//! one never runs it; it is unpacked into a staging folder of the root and only renamed into place on consent.

#[cfg(test)]
#[path = "package_tests.rs"]
mod tests;

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::manifest::{self, Manifest};

pub const EXT: &str = "fplugin";
pub const FORMAT: u64 = 1;
/// The host API this build offers, `major.minor`. A package built against another major or a newer minor is refused.
pub const HOST_API: (u64, u64) = (1, 0);
const MAX_FILE: u64 = 64 << 20;
const MAX_UNPACKED: u64 = 256 << 20;
const MAX_ENTRIES: usize = 4096;
const SIGNATURE: &str = "signature.json";
const RECORD: &str = "installed.json";
/// FundaCAD's publisher keys, base64 ed25519. Empty until the maintainer mints one.
const OFFICIAL_KEYS: &[&str] = &[];

#[derive(Clone, Debug, PartialEq)]
pub enum Trust {
    Official,
    /// Signed by the key this id was installed with before.
    Known {
        signer: String,
    },
    NewKey {
        signer: String,
        fingerprint: String,
    },
    Unsigned,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub manifest: Manifest,
    pub root: PathBuf,
    pub staging: PathBuf,
    pub digest: String,
    pub trust: Trust,
    pub key: Option<String>,
    pub file_name: String,
    pub size: u64,
    /// The version installed now, when this replaces it.
    pub replaces: Option<String>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// SHA-256 over the sorted lines `<path>\0<sha256 of entry>\n` of every entry but the signature, so a zip tool that
/// reorders entries or touches timestamps leaves it alone.
pub fn digest(entries: &BTreeMap<String, Vec<u8>>) -> [u8; 32] {
    let mut h = Sha256::new();
    for (path, bytes) in entries.iter().filter(|(p, _)| p.as_str() != SIGNATURE) {
        h.update(path.as_bytes());
        h.update([0]);
        h.update(hex(&Sha256::digest(bytes)).as_bytes());
        h.update(b"\n");
    }
    h.finalize().into()
}

/// The first 16 hex digits in groups of four, as the consent shows it.
pub fn short_digest(d: &str) -> String {
    d.as_bytes().chunks(4).take(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join(" ")
}

fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains(['\\', ':', '\0'])
        && name.split('/').all(|s| !s.is_empty() && s != "." && s != "..")
}

/// Every file entry by its path, refusing what FundaCAD 1's extractor refused.
pub fn read_entries(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut zip =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| format!("not a plugin package: {e}"))?;
    if zip.len() > MAX_ENTRIES {
        return Err(format!("it holds more than {MAX_ENTRIES} files"));
    }
    let mut out = BTreeMap::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().map_err(|e| e.to_string())?.into_owned();
        if f.is_symlink() {
            return Err(format!("{name} is a link"));
        }
        if f.is_dir() {
            continue;
        }
        if !name_ok(&name) {
            return Err(format!("{name:?} is not a safe path"));
        }
        total += f.size();
        if total > MAX_UNPACKED {
            return Err("it unpacks to more than 256 MB".into());
        }
        let mut buf = Vec::with_capacity(f.size().min(MAX_UNPACKED) as usize);
        (&mut f).take(MAX_UNPACKED + 1).read_to_end(&mut buf).map_err(|e| format!("{name}: {e}"))?;
        if out.insert(name.clone(), buf).is_some() {
            return Err(format!("{name} is in it twice"));
        }
    }
    Ok(out)
}

fn host_api_ok(v: &str) -> bool {
    let mut parts = v.split('.').map(str::parse::<u64>);
    match (parts.next(), parts.next()) {
        (Some(Ok(major)), Some(Ok(minor))) => major == HOST_API.0 && minor <= HOST_API.1,
        (Some(Ok(major)), None) => major == HOST_API.0,
        _ => false,
    }
}

/// The manifest, with the package's own rules on top of the plugin's.
pub fn check_manifest(entries: &BTreeMap<String, Vec<u8>>) -> Result<Manifest, String> {
    let bytes = entries.get("manifest.json").ok_or("it has no manifest.json")?;
    let text = std::str::from_utf8(bytes).map_err(|_| "manifest.json is not UTF-8".to_owned())?;
    let m = Manifest::parse(text)?;
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    match v.get("format").and_then(Value::as_u64) {
        Some(FORMAT) => {}
        Some(n) => return Err(format!("package format {n} is newer than this FundaCAD reads")),
        None => return Err("manifest.json has no format".into()),
    }
    let api = v.get("hostApi").and_then(Value::as_str).ok_or("manifest.json has no hostApi")?;
    if !host_api_ok(api) {
        return Err(format!("it needs host API {api}, this FundaCAD offers {}.{}", HOST_API.0, HOST_API.1));
    }
    for (key, path) in [("geometryWasm", m.geometry_wasm.as_deref()), ("logic", m.logic.as_deref())] {
        let Some(path) = path else { continue };
        let wasm = entries.get(path).ok_or(format!("{key} names {path}, which is not in the package"))?;
        if !wasm.starts_with(b"\0asm") {
            return Err(format!("{path} is not WebAssembly"));
        }
    }
    Ok(m)
}

fn b64(s: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD.decode(s.trim()).map_err(|e| e.to_string())
}

/// The key that signed it and its signer name, None when unsigned. A signature that does not verify refuses it.
pub fn check_signature(
    entries: &BTreeMap<String, Vec<u8>>,
    digest: &[u8; 32],
) -> Result<Option<(String, String)>, String> {
    let Some(bytes) = entries.get(SIGNATURE) else { return Ok(None) };
    let v: Value = serde_json::from_slice(bytes).map_err(|e| format!("{SIGNATURE}: {e}"))?;
    if v.get("alg").and_then(Value::as_str) != Some("ed25519") {
        return Err(format!("{SIGNATURE} names an unknown algorithm"));
    }
    let field = |k: &str| v.get(k).and_then(Value::as_str).ok_or(format!("{SIGNATURE} has no {k}"));
    let key = field("publicKey")?.to_owned();
    let key_bytes: [u8; 32] = b64(&key)?.try_into().map_err(|_| "the public key is not 32 bytes".to_owned())?;
    let sig: [u8; 64] = b64(field("signature")?)?.try_into().map_err(|_| "the signature is not 64 bytes".to_owned())?;
    let vk = ed25519_dalek::VerifyingKey::from_bytes(&key_bytes).map_err(|e| e.to_string())?;
    vk.verify_strict(digest, &ed25519_dalek::Signature::from_bytes(&sig))
        .map_err(|_| "its signature does not match, the file was changed after signing".to_owned())?;
    let signer = v.get("signer").and_then(Value::as_str).unwrap_or_default().to_owned();
    Ok(Some((key, signer)))
}

/// The first 16 hex digits of the key's SHA-256, grouped.
pub fn fingerprint(key: &str) -> String {
    short_digest(&hex(&Sha256::digest(key.as_bytes())))
}

fn record(dir: &Path) -> Option<Value> {
    std::fs::read(dir.join(RECORD)).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

/// The folder an id is installed in under `root`, if any.
pub fn installed_dir(root: &Path, id: &str) -> Option<PathBuf> {
    let rd = std::fs::read_dir(root).ok()?;
    rd.filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.is_dir() && p.file_name().is_some_and(|n| manifest::same_id(&n.to_string_lossy(), id)))
}

fn staging_name() -> String {
    let mut b = [0u8; 6];
    if getrandom::fill(&mut b).is_err() {
        b = (std::process::id() as u64 ^ now()).to_le_bytes()[..6].try_into().unwrap_or_default();
    }
    format!(".staging-{}", hex(&b))
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Reads `file` and unpacks it into a staging folder of `root`. Nothing is installed or run.
pub fn inspect(file: &Path, root: &Path) -> Result<Candidate, String> {
    let size = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    if size > MAX_FILE {
        return Err("the file is larger than 64 MB".into());
    }
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let entries = read_entries(&bytes)?;
    let manifest = check_manifest(&entries)?;
    let d = digest(&entries);
    let signed = check_signature(&entries, &d)?;
    let before = installed_dir(root, &manifest.id).and_then(|dir| record(&dir));
    let before_key = before.as_ref().and_then(|r| r.pointer("/signer/key")).and_then(Value::as_str);
    let key = signed.as_ref().map(|(k, _)| k.clone());
    if before.is_some() && before_key != key.as_deref() {
        return Err("it is signed by another key than the installed copy, remove that first".into());
    }
    let trust = match signed {
        None => Trust::Unsigned,
        Some((k, _)) if OFFICIAL_KEYS.contains(&k.as_str()) => Trust::Official,
        Some((_, signer)) if before_key.is_some() => Trust::Known { signer },
        Some((k, signer)) => Trust::NewKey { signer, fingerprint: fingerprint(&k) },
    };
    let staging = root.join(staging_name());
    let unpack = || -> Result<(), String> {
        for (path, data) in &entries {
            let to = staging.join(path);
            if let Some(dir) = to.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            std::fs::write(&to, data).map_err(|e| format!("{path}: {e}"))?;
        }
        Ok(())
    };
    if let Err(e) = unpack() {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    Ok(Candidate {
        replaces: before.as_ref().and_then(|r| r.get("version")).and_then(Value::as_str).map(str::to_owned),
        manifest,
        root: root.to_owned(),
        staging,
        digest: hex(&d),
        trust,
        key,
        file_name: file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        size,
    })
}

/// Drops a candidate nobody agreed to.
pub fn discard(c: &Candidate) {
    let _ = std::fs::remove_dir_all(&c.staging);
}

/// Writes the consent record into the staging folder and renames it into place. What was installed before stays
/// untouched until the new copy is in.
pub fn install(c: &Candidate) -> Result<PathBuf, String> {
    let m = &c.manifest;
    let rec = json!({
        "id": m.id,
        "version": m.version,
        "format": FORMAT,
        "digest": c.digest,
        "signer": c.key.as_ref().map(|k| json!({"key": k, "name": match &c.trust {
            Trust::Known { signer } | Trust::NewKey { signer, .. } => signer.clone(),
            Trust::Official => "FundaCAD".into(),
            Trust::Unsigned => String::new(),
        }})),
        "official": c.trust == Trust::Official,
        "consented": {"grants": m.grants, "hosts": m.hosts},
        "installedAt": now(),
        "source": c.file_name,
    });
    let text = serde_json::to_string_pretty(&rec).map_err(|e| e.to_string())?;
    std::fs::write(c.staging.join(RECORD), text).map_err(|e| e.to_string())?;
    let to = c.root.join(&m.id);
    let old = installed_dir(&c.root, &m.id);
    let previous = c.root.join(format!(".previous-{}", m.id));
    if let Some(old) = &old {
        let _ = std::fs::remove_dir_all(&previous);
        std::fs::rename(old, &previous).map_err(|e| format!("{}: {e}", old.display()))?;
    }
    if let Err(e) = std::fs::rename(&c.staging, &to) {
        if let Some(old) = &old {
            let _ = std::fs::rename(&previous, old);
        }
        discard(c);
        return Err(format!("{}: {e}", to.display()));
    }
    let _ = std::fs::remove_dir_all(&previous);
    Ok(to)
}

/// Deletes an installed plugin's folder. Only a folder an install wrote a record into can go, never a checkout's.
pub fn uninstall(dir: &Path) -> Result<(), String> {
    if !dir.join(RECORD).is_file() {
        return Err("it was not installed from a package".into());
    }
    std::fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

/// Whether a path names a package by its extension.
pub fn is_package(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(EXT))
}

/// Leftover staging folders from a run that quit before the consent was answered.
pub fn sweep(root: &Path) {
    let Ok(rd) = std::fs::read_dir(root) else { return };
    for e in rd.filter_map(|e| e.ok()) {
        if e.file_name().to_string_lossy().starts_with(".staging-") {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}
