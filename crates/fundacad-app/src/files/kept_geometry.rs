//! The imported geometry and pictures of the open document sit in its session's temp folder, which a cleaner can empty
//! while the document is open. The file it was last saved to still has them.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use fundacad_client::Doc;
use fundacad_format::container::open_document_full;
use fundacad_format::fnda::Carried;
use serde_json::Value;

use crate::i18n::t;
use crate::refimage;
use crate::viewport::material::LIBRARY_KEY;
use crate::viewport::{panorama, pictures};

#[cfg(test)]
#[path = "kept_geometry_tests.rs"]
mod tests;

/// The geometry an import cannot be built without.
fn geometry(f: &Value) -> Option<String> {
    let geom = f.get("geom")?.as_str().filter(|_| f["type"] == "import")?;
    refimage::is_hash(geom).then(|| geom.to_owned())
}

fn material_pictures(doc: &Doc) -> BTreeSet<String> {
    let materials = doc.get(LIBRARY_KEY).and_then(Value::as_array);
    pictures::named(materials.into_iter().flatten())
}

/// The features and settings of the saved versions that can name a blob.
fn earlier(doc: &Doc) -> Vec<Doc> {
    let objects = doc.get("versions").and_then(|v| v["objects"].as_object());
    let texts = objects.into_iter().flat_map(|o| o.values()).filter_map(Value::as_str);
    let naming = texts.filter(|s| s.contains("\"geom\"") || s.contains("\"image\""));
    naming.filter_map(|s| serde_json::from_str(s).ok()).collect()
}

fn name_pictures(doc: &Doc, out: &mut BTreeMap<String, String>) {
    for r in refimage::list(doc) {
        out.entry(r.image).or_insert(r.name);
    }
    if let Some(hash) = doc.get(panorama::KEY).and_then(|e| e["hdr"]["image"].as_str()) {
        out.entry(hash.to_owned()).or_insert_with(|| t("render.environment.label"));
    }
    for hash in material_pictures(doc) {
        out.entry(hash).or_insert_with(|| t("shader.node.picture"));
    }
}

/// Every blob `doc` names, with the name of what needs it.
fn needed(doc: &Doc) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for f in crate::tools::features(doc) {
        if let (Some(hash), Some(id)) = (geometry(f), f["id"].as_str()) {
            out.entry(hash).or_insert_with(|| crate::timeline::labels::name_of(doc, id));
        }
    }
    name_pictures(doc, &mut out);
    for part in earlier(doc) {
        name_pictures(&part, &mut out);
        if let Some(hash) = geometry(&Value::Object(part)) {
            out.entry(hash).or_insert_with(|| t("files.browserSave.earlierImport"));
        }
    }
    out.retain(|hash, _| refimage::is_hash(hash));
    out
}

/// Copies what `doc` needs and `dir` lacks out of `store`, the blobs of another engine. The names of what is in
/// neither, but for what the document shown now was missing before and the pictures of materials, which draw without.
pub fn take_in(doc: &Doc, shown: Option<&Doc>, dir: &Path, store: Option<&Path>) -> Vec<String> {
    let known = shown.map(needed).unwrap_or_default();
    let mut drawn_without = material_pictures(doc);
    drawn_without.extend(earlier(doc).iter().flat_map(material_pictures));
    let copy = |hash: &str| {
        let from = store.map(|s| refimage::blob_path(s, hash)).filter(|p| p.is_file())?;
        let (tmp, to) = (dir.join(format!("{hash}.tmp")), refimage::blob_path(dir, hash));
        let done = std::fs::copy(from, &tmp).and_then(|_| std::fs::rename(&tmp, to));
        done.map_err(|e| log::warn!("a blob was not taken into {}: {e}", dir.display())).ok()
    };
    let lacks = |hash: &str| !refimage::blob_path(dir, hash).is_file() && copy(hash).is_none();
    let missing = needed(doc)
        .into_iter()
        .filter(|(hash, _)| lacks(hash) && !known.contains_key(hash) && !drawn_without.contains(hash));
    let mut names: Vec<String> = missing.map(|(_, name)| name).collect();
    names.sort();
    names.dedup();
    names
}

/// Puts what `doc` names and only its session folder `dir` holds into `store`, where the engine an assistant works
/// with looks. Linked where the disk can, so a large part is not there twice, and left alone once it is there.
pub fn hand_out(doc: &Doc, dir: &Path, store: &Path, stop: &AtomicBool) {
    let len = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    for (hash, from) in super::geometry_in(doc, dir) {
        let to = refimage::blob_path(store, &hash);
        if stop.load(Ordering::Relaxed) {
            return;
        }
        if len(&from) == len(&to) {
            continue;
        }
        let put = std::fs::create_dir_all(store)
            .and_then(|_| std::fs::hard_link(&from, &to).or_else(|_| copy_until(&from, &to, stop)));
        if let Err(e) = put {
            log::warn!(
                "assistants cannot read {hash} of the open document, it did not get to {}: {e}",
                store.display()
            );
        }
    }
}

/// A copy of gigabytes that lets go when `stop` is set, and leaves no half file under the name `to`.
fn copy_until(from: &Path, to: &Path, stop: &AtomicBool) -> std::io::Result<()> {
    let tmp = to.with_extension(format!("tmp-{}", std::process::id()));
    let copy = || {
        let (mut from, mut out) = (std::fs::File::open(from)?, std::fs::File::create(&tmp)?);
        let mut piece = vec![0; 1 << 20];
        loop {
            match from.read(&mut piece)? {
                _ if stop.load(Ordering::Relaxed) => return Err(std::io::Error::other("sharing stopped")),
                0 => return Ok(()),
                n => out.write_all(&piece[..n])?,
            }
        }
    };
    let done = copy().and_then(|_| std::fs::rename(&tmp, to));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

/// Unpacks what `doc` needs and `dir` lost from the file `from` again, before a save writes over it. The names of what
/// is in neither.
pub fn bring_back(doc: &Doc, dir: Option<&Path>, carried: &[(Carried, PathBuf)], from: Option<&Path>) -> Vec<String> {
    let Some(dir) = dir else { return Vec::new() };
    let mut needed = needed(doc);
    let mut gone = || {
        needed.retain(|hash, _| !refimage::blob_path(dir, hash).is_file());
        !needed.is_empty()
    };
    let missing = gone() || carried.iter().any(|(_, p)| !p.is_file());
    if let Some(from) = from.filter(|p| missing && p.is_file()) {
        if let Err(e) = open_document_full(from, dir, Some(&dir.join("sections"))) {
            log::warn!("the geometry lost from {} is not in {}: {e}", dir.display(), from.display());
        }
        gone();
    }
    let mut names: Vec<String> = needed.into_values().collect();
    names.sort();
    names.dedup();
    names
}
