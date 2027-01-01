//! `.fplugin` packages, docs/fc2/plugin-api.md: a zip with a manifest, wasm, assets and an optional signature. Reading
//! one never runs it; it is unpacked into a staging folder of the root and only renamed into place on consent.

#[cfg(test)]
#[path = "package_tests.rs"]
pub(super) mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use super::manifest::{self, Manifest};
use crate::i18n::{t, tr};

pub const EXT: &str = "fplugin";
pub const FORMAT: u64 = 1;
/// The host API this build offers, `major.minor`. A package built against another major or a newer minor is refused.
pub const HOST_API: (u64, u64) = (1, 7);
const MAX_FILE: u64 = 64 << 20;
const MAX_UNPACKED: u64 = 256 << 20;
const MAX_ENTRIES: usize = 4096;
const MAX_PATH: usize = 160;
const MAX_DEPTH: usize = 8;
const MAX_SIGNER: usize = 64;
const SIGNATURE: &str = "signature.json";
const RECORD: &str = "installed.json";
const PREVIOUS: &str = ".previous-";
/// FundaCAD's publisher keys, base64 ed25519. Empty until the maintainer mints one.
const OFFICIAL_KEYS: &[&str] = &[];

#[derive(Clone, Debug, PartialEq)]
pub enum Trust {
    Official,
    /// Signed by the key this id was installed with before. The signer name is not covered by the signature, so only
    /// the key's fingerprint is shown.
    Known {
        fingerprint: String,
    },
    NewKey {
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
    /// The name signature.json claims, kept in the record only.
    pub signer: Option<String>,
    pub file_name: String,
    pub size: u64,
    /// The version installed now, when this replaces it.
    pub replaces: Option<String>,
    /// The package's own icon, shown before it is agreed to.
    pub mark: Option<String>,
    /// The plugins that already provide something it declares, and what.
    pub taken: Vec<(String, Vec<String>)>,
}

/// The other plugins that provide a feature type, exporter or shape `m` declares, and which. A name the installed copy
/// of `m` had before is settled and not among them.
pub fn taken(m: &Manifest, found: &[super::Found]) -> Vec<(String, Vec<String>)> {
    let names = |m: &Manifest| -> BTreeSet<(u8, String)> {
        let lists = [&m.feature_types, &m.exporters, &m.shape_generators];
        (0..).zip(lists).flat_map(|(kind, list)| list.iter().map(move |n| (kind, n.clone()))).collect()
    };
    let own = found.iter().find(|f| manifest::same_id(&f.manifest.id, &m.id));
    let had = own.map(|f| names(&f.manifest)).unwrap_or_default();
    let new: BTreeSet<_> = names(m).difference(&had).cloned().collect();
    found
        .iter()
        .filter(|f| f.dir.is_some() && !manifest::same_id(&f.manifest.id, &m.id))
        .filter_map(|f| {
            let both: Vec<String> = names(&f.manifest).intersection(&new).map(|(_, n)| n.clone()).collect();
            (!both.is_empty()).then(|| (f.manifest.name_in(&crate::i18n::language()).to_owned(), both))
        })
        .collect()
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

fn segment_ok(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && !s.ends_with(['.', ' '])
        && !s.contains(['<', '>', '"', '|', '?', '*'])
        && !s.chars().any(char::is_control)
        && !manifest::reserved_device(s)
}

/// A relative path every OS can write as is.
fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_PATH
        && name.split('/').count() <= MAX_DEPTH
        && !name.starts_with('/')
        && !name.contains(['\\', ':', '\0'])
        && name.split('/').all(segment_ok)
}

/// Every file entry by its path, refusing what FundaCAD 1's extractor refused.
pub fn read_entries(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    read_within(bytes, MAX_UNPACKED)
}

/// The sizes a zip declares are not trusted: what is read counts against `max`, and an entry that unpacks to another
/// size than it declares is refused.
fn read_within(bytes: &[u8], max: u64) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let too_big = || tr!("plugins.package.tooBig", mb = max >> 20);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|_| t("plugins.package.notPackage"))?;
    if zip.len() > MAX_ENTRIES {
        return Err(tr!("plugins.package.tooMany", count = MAX_ENTRIES));
    }
    let mut out = BTreeMap::new();
    let mut folded = std::collections::BTreeSet::new();
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = f.name().map_err(|e| e.to_string())?.into_owned();
        if f.is_symlink() {
            return Err(tr!("plugins.package.isLink", name = name));
        }
        if f.is_dir() {
            continue;
        }
        if !name_ok(&name) {
            return Err(tr!("plugins.package.unsafePath", name = format!("{name:?}")));
        }
        if !folded.insert(name.to_lowercase()) {
            return Err(tr!("plugins.package.entryTwice", name = name));
        }
        let declared = f.size();
        let left = max - total;
        if declared > left {
            return Err(too_big());
        }
        let mut buf = Vec::with_capacity(declared as usize);
        (&mut f).take(left + 1).read_to_end(&mut buf).map_err(|e| format!("{name}: {e}"))?;
        let got = buf.len() as u64;
        if got > left {
            return Err(too_big());
        }
        if got != declared {
            return Err(tr!("plugins.package.wrongSize", name = name));
        }
        total += got;
        out.insert(name, buf);
    }
    Ok(out)
}

fn host_api(v: &str) -> Option<(u64, u64)> {
    let mut parts = v.split('.').map(str::parse::<u64>);
    Some((parts.next()?.ok()?, parts.next().unwrap_or(Ok(0)).ok()?))
}

pub fn host_api_ok(v: &str) -> bool {
    host_api(v).is_some_and(|(major, minor)| major == HOST_API.0 && minor <= HOST_API.1)
}

/// Why the logic of a package on disk may not start here, for one an older FundaCAD finds after a newer one took it.
pub fn host_api_refusal(v: &str) -> Option<String> {
    if host_api_ok(v) {
        return None;
    }
    let offered = format!("{}.{}", HOST_API.0, HOST_API.1);
    Some(match host_api(v) {
        Some(api) if api > HOST_API => tr!("plugins.logicNewer", api = v, offered = offered),
        _ => tr!("plugins.manifest.hostApi", api = v, offered = offered),
    })
}

/// The manifest, with the package's own rules on top of the plugin's.
pub fn check_manifest(entries: &BTreeMap<String, Vec<u8>>) -> Result<Manifest, String> {
    let bytes = entries.get("manifest.json").ok_or_else(|| t("plugins.manifest.none"))?;
    let text = std::str::from_utf8(bytes).map_err(|_| tr!("plugins.manifest.notText", field = "manifest.json"))?;
    let m = Manifest::parse(text)?;
    if let Some(why) = m.faults.first() {
        return Err(why.clone());
    }
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(super::manifest::unreadable)?;
    match v.get("format").and_then(Value::as_u64) {
        Some(FORMAT) => {}
        Some(n) => return Err(tr!("plugins.manifest.newerFormat", format = n)),
        None => return Err(tr!("plugins.manifest.missing", field = "format")),
    }
    let api =
        v.get("hostApi").and_then(Value::as_str).ok_or_else(|| tr!("plugins.manifest.missing", field = "hostApi"))?;
    if !host_api_ok(api) {
        let offered = format!("{}.{}", HOST_API.0, HOST_API.1);
        return Err(tr!("plugins.manifest.hostApi", api = api, offered = offered));
    }
    for (key, path) in [("geometryWasm", m.geometry_wasm.as_deref()), ("logic", m.logic.as_deref())] {
        let Some(path) = path else { continue };
        let wasm = entries.get(path).ok_or_else(|| tr!("plugins.manifest.fileMissing", field = key, path = path))?;
        if !wasm.starts_with(b"\0asm") {
            return Err(tr!("plugins.manifest.notWasm", path = path));
        }
    }
    if let Some(path) = m.logic.as_deref() {
        if !logic_path_ok(path) {
            return Err(tr!("plugins.package.logicPath", path = path));
        }
        super::logic::check(&entries[path])
            .map_err(|e| tr!("plugins.package.logicLoad", path = path, why = e.to_string()))?;
    }
    Ok(m)
}

fn b64(s: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(s.trim()).ok()
}

/// The key that signed it and its signer name, None when unsigned. A signature that does not verify refuses it.
pub fn check_signature(
    entries: &BTreeMap<String, Vec<u8>>,
    digest: &[u8; 32],
) -> Result<Option<(String, String)>, String> {
    let Some(bytes) = entries.get(SIGNATURE) else { return Ok(None) };
    let unread = || t("plugins.package.signatureUnread");
    let v: Value = serde_json::from_slice(bytes).map_err(|_| unread())?;
    if v.get("alg").and_then(Value::as_str) != Some("ed25519") {
        return Err(unread());
    }
    let field = |k: &str| v.get(k).and_then(Value::as_str).ok_or_else(unread);
    let key = field("publicKey")?.to_owned();
    let key_bytes: [u8; 32] = b64(&key).and_then(|b| b.try_into().ok()).ok_or_else(unread)?;
    let sig: [u8; 64] = b64(field("signature")?).and_then(|b| b.try_into().ok()).ok_or_else(unread)?;
    let vk = ed25519_dalek::VerifyingKey::from_bytes(&key_bytes).map_err(|_| unread())?;
    vk.verify_strict(digest, &ed25519_dalek::Signature::from_bytes(&sig))
        .map_err(|_| t("plugins.package.signatureWrong"))?;
    let signer = v.get("signer").and_then(Value::as_str).unwrap_or_default();
    if signer.chars().count() > MAX_SIGNER || signer.chars().any(char::is_control) {
        return Err(t("plugins.package.signerLong"));
    }
    Ok(Some((key, signer.to_owned())))
}

/// The first 16 hex digits of the key's SHA-256, grouped.
pub fn fingerprint(key: &str) -> String {
    short_digest(&hex(&Sha256::digest(key.as_bytes())))
}

fn record(dir: &Path) -> Option<Value> {
    std::fs::read(dir.join(RECORD)).ok().and_then(|b| serde_json::from_slice(&b).ok())
}

fn installed_at(dir: &Path) -> u64 {
    record(dir).and_then(|r| r.get("installedAt")?.as_u64()).unwrap_or(0)
}

/// The place of an installed package among those the engine gives a name two of them declare, the first owns it.
pub fn precedence(dir: &Path) -> (bool, u64) {
    let official = record(dir).and_then(|r| r.get("official")?.as_bool()).unwrap_or(false);
    (!official, installed_at(dir))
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

/// A dotted part of a prerelease, where semver puts numbers under words.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Pre {
    Number(u64),
    Word(String),
}

/// The numeric parts of `major.minor.patch`, then whether it is a release, so `1.0.0-rc` sorts under `1.0.0`, then
/// the parts of its prerelease.
fn version_key(v: &str) -> (Vec<u64>, bool, Vec<Pre>) {
    let core = v.split('+').next().unwrap_or_default();
    let (nums, pre) = match core.split_once('-') {
        Some((n, pre)) => (n, Some(pre)),
        None => (core, None),
    };
    let of = |p: &str| p.parse().map_or_else(|_| Pre::Word(p.to_owned()), Pre::Number);
    let pre: Vec<Pre> = pre.map(|p| p.split('.').map(of).collect()).unwrap_or_default();
    let mut parts: Vec<u64> = nums
        .split('.')
        .map(|p| p.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0))
        .collect();
    while parts.last() == Some(&0) {
        parts.pop();
    }
    (parts, pre.is_empty(), pre)
}

/// Whether `new` is an older version than `old`.
pub fn older(new: &str, old: &str) -> bool {
    version_key(new) < version_key(old)
}

/// Reads `file` and unpacks it into a staging folder of `root`. Nothing is installed or run. `natives` are the ids
/// compiled in, which a package can never take.
pub fn inspect(file: &Path, root: &Path, natives: &[String]) -> Result<Candidate, String> {
    let size = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    if size > MAX_FILE {
        return Err(tr!("plugins.package.fileBig", mb = MAX_FILE >> 20));
    }
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let entries = read_entries(&bytes)?;
    let manifest = check_manifest(&entries)?;
    if natives.iter().any(|n| manifest::same_id(n, &manifest.id)) {
        return Err(tr!("plugins.refuse.core", id = manifest.id.clone()));
    }
    let d = digest(&entries);
    let signed = check_signature(&entries, &d)?;
    let before = match installed_dir(root, &manifest.id) {
        Some(dir) => Some(record(&dir).ok_or_else(|| tr!("plugins.refuse.byHand", id = manifest.id.clone()))?),
        None => None,
    };
    let before_key = before.as_ref().and_then(|r| r.pointer("/signer/key")).and_then(Value::as_str);
    let key = signed.as_ref().map(|(k, _)| k.clone());
    if before.is_some() {
        match (before_key, key.as_deref()) {
            (None, Some(_)) => return Err(t("plugins.refuse.signedOverUnsigned")),
            (Some(_), None) => return Err(t("plugins.refuse.unsignedOverSigned")),
            (Some(a), Some(b)) if a != b => return Err(t("plugins.refuse.otherKey")),
            _ => {}
        }
    }
    let replaces = before.as_ref().and_then(|r| r.get("version")).and_then(Value::as_str).map(str::to_owned);
    if let Some(old) = &replaces {
        if older(&manifest.version, old) {
            return Err(tr!("plugins.refuse.older", version = manifest.version.clone(), installed = old.clone()));
        }
    }
    let (trust, signer) = match signed {
        None => (Trust::Unsigned, None),
        Some((k, s)) if OFFICIAL_KEYS.contains(&k.as_str()) => (Trust::Official, Some(s)),
        Some((k, s)) if before_key.is_some() => (Trust::Known { fingerprint: fingerprint(&k) }, Some(s)),
        Some((k, s)) => (Trust::NewKey { fingerprint: fingerprint(&k) }, Some(s)),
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
        mark: super::icons::Own::read(&staging).icon("icon").or_else(|| {
            let vouched = matches!(trust, Trust::Official | Trust::Known { .. });
            vouched.then(|| super::icons::bundled(&manifest.id)).flatten().map(str::to_owned)
        }),
        replaces,
        taken: Vec::new(),
        manifest,
        root: root.to_owned(),
        staging,
        digest: hex(&d),
        trust,
        key,
        signer,
        file_name: file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        size,
    })
}

/// Drops a candidate nobody agreed to.
pub fn discard(c: &Candidate) {
    let _ = std::fs::remove_dir_all(&c.staging);
}

/// Every file under `dir` by its path with `/`, refusing links.
fn read_tree(dir: &Path) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut out = BTreeMap::new();
    let mut todo = vec![dir.to_owned()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).map_err(|e| e.to_string())? {
            let e = e.map_err(|e| e.to_string())?;
            let ty = e.file_type().map_err(|e| e.to_string())?;
            let path = e.path();
            if ty.is_symlink() {
                return Err(tr!("plugins.package.isLink", name = path.display().to_string()));
            }
            if ty.is_dir() {
                todo.push(path);
                continue;
            }
            let rel = path.strip_prefix(dir).map_err(|e| e.to_string())?;
            let name = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
            out.insert(name, std::fs::read(&path).map_err(|e| e.to_string())?);
        }
    }
    Ok(out)
}

pub fn logic_path_ok(path: &str) -> bool {
    super::logic::asset_name_ok(path) && path.ends_with(".wasm")
}

/// The digests of the files the app runs, as the consent record keeps them.
fn files_record(dir: &Path, m: &Manifest) -> Result<Value, String> {
    let sum = |name: &str| -> Result<String, String> {
        std::fs::read(dir.join(name)).map(|b| hex(&Sha256::digest(b))).map_err(|e| format!("{name}: {e}"))
    };
    let mut files = serde_json::Map::new();
    files.insert("manifest.json".into(), sum("manifest.json")?.into());
    if let Some(logic) = &m.logic {
        files.insert(logic.clone(), sum(logic)?.into());
    }
    Ok(Value::Object(files))
}

/// Refuses an installed package whose manifest or logic changed since the install recorded them.
pub fn files_unchanged(dir: &Path, m: &Manifest) -> Result<(), String> {
    let record = std::fs::read(dir.join(RECORD)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let agreed = record.as_ref().and_then(|r| r.get("files")).ok_or_else(|| t("plugins.package.noDigests"))?;
    if *agreed != files_record(dir, m)? {
        return Err(t("plugins.package.changedSince"));
    }
    Ok(())
}

/// Checks the staged files are still the ones consented to, writes the consent record into the staging folder and
/// renames it into place. What was installed before stays untouched until the new copy is in.
pub fn install(c: &Candidate) -> Result<PathBuf, String> {
    let m = &c.manifest;
    if read_tree(&c.staging).map(|t| hex(&digest(&t))).as_deref() != Ok(c.digest.as_str()) {
        discard(c);
        return Err(t("plugins.refuse.changed"));
    }
    let old = installed_dir(&c.root, &m.id);
    if old.as_ref().is_some_and(|d| !d.join(RECORD).is_file()) {
        discard(c);
        return Err(tr!("plugins.refuse.byHand", id = m.id.clone()));
    }
    // The engine gives a name two plugins declare to the one installed first, so an update keeps its place, unless it
    // now asks for a name of another one.
    let since = old.as_deref().filter(|_| c.taken.is_empty()).map(installed_at).filter(|at| *at > 0);
    let rec = json!({
        "id": m.id,
        "version": m.version,
        "format": FORMAT,
        "digest": c.digest,
        "signer": c.key.as_ref().map(|k| json!({"key": k, "name": match &c.trust {
            Trust::Official => "FundaCAD".to_owned(),
            _ => c.signer.clone().unwrap_or_default(),
        }})),
        "official": c.trust == Trust::Official,
        "consented": {"grants": m.grants, "hosts": m.hosts},
        "files": files_record(&c.staging, m)?,
        "installedAt": since.unwrap_or_else(now),
        "source": c.file_name,
    });
    let text = serde_json::to_string_pretty(&rec).map_err(|e| e.to_string())?;
    std::fs::write(c.staging.join(RECORD), text).map_err(|e| e.to_string())?;
    let to = c.root.join(&m.id);
    let previous = c.root.join(format!("{PREVIOUS}{}", m.id));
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
        return Err(t("plugins.package.notFromPackage"));
    }
    std::fs::remove_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))
}

/// Whether a path names a package by its extension.
pub fn is_package(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(EXT))
}

/// Leftovers of a run that quit before the consent was answered or in the middle of an update.
pub fn sweep(root: &Path) {
    let Ok(rd) = std::fs::read_dir(root) else { return };
    for e in rd.filter_map(|e| e.ok()) {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with(".staging-") {
            let _ = std::fs::remove_dir_all(e.path());
        } else if let Some(id) = name.strip_prefix(PREVIOUS) {
            // Quit between the two renames of an update: the old copy is the only one.
            if installed_dir(root, id).is_none() && manifest::id_ok(id) {
                let _ = std::fs::rename(e.path(), root.join(id));
            } else {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
}
