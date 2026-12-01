//! Home's card pictures, cached in the config folder as FundaCAD 1's thumbs.rs: a JPEG and a sidecar per document,
//! keyed by its path's hash. A picture is served only while the document keeps the edit time and size it had when the
//! picture was stored, so an outside edit shows the placeholder.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::viewport::Picture;

/// Pictures kept, the most recently stored.
pub const KEEP: usize = 1000;
pub const MAX_BYTES: usize = 512 * 1024;
const QUALITY: u8 = 85;
const MIME: &str = "image/jpeg";

#[derive(Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
struct Sidecar {
    path: String,
    mtime_ms: Option<u64>,
    size: Option<u64>,
    mime: String,
}

/// What a picture is checked against: the document's edit time in ms and its size in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub mtime_ms: Option<u64>,
    pub size: Option<u64>,
}

/// The document's stamp, None when it is not on disk.
pub fn stamp(path: &Path) -> Option<Stamp> {
    let meta = std::fs::metadata(path).ok().filter(|m| m.is_file())?;
    let mtime_ms = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_millis() as u64);
    Some(Stamp { mtime_ms, size: Some(meta.len()) })
}

pub fn dir() -> Option<PathBuf> {
    crate::settings::config_dir().map(|d| d.join("thumbs"))
}

/// The path as the recent files store it, so `C:/a.funda` and `C:\a.funda` share one picture.
pub fn spelled(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn key(path: &Path) -> String {
    fundacad_format::container::hash_bytes(spelled(path).to_string_lossy().as_bytes())
}

/// The picture as a JPEG at FundaCAD 1's quality.
pub fn encode(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    let rgb: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    if rgb.len() != width as usize * height as usize * 3 {
        return Err("the picture is not the size it says".into());
    }
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, QUALITY)
        .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
        .map_err(|e| e.to_string())?;
    Ok(out)
}

pub fn put(dir: &Path, path: &Path, jpeg: &[u8]) -> Result<(), String> {
    if jpeg.len() > MAX_BYTES {
        return Err("the preview is too large".into());
    }
    let st = stamp(path).ok_or("the document is not on disk")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let k = key(path);
    let side = Sidecar {
        path: spelled(path).to_string_lossy().into_owned(),
        mtime_ms: st.mtime_ms,
        size: st.size,
        mime: MIME.into(),
    };
    write_atomic(&dir.join(format!("{k}.img")), jpeg)?;
    write_atomic(&dir.join(format!("{k}.json")), serde_json::to_string(&side).map_err(|e| e.to_string())?.as_bytes())?;
    prune(dir, KEEP);
    Ok(())
}

/// A save and the picture after an open can store one document's at once, so every write has a temporary file of
/// its own.
pub fn tmp_path(target: &Path) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = target.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    target.with_file_name(format!("{name}.{}.{n}.tmp", std::process::id()))
}

fn write_atomic(target: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = tmp_path(target);
    let done = std::fs::write(&tmp, bytes).and_then(|_| std::fs::rename(&tmp, target));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done.map_err(|e| e.to_string())
}

fn sidecar(dir: &Path, path: &Path) -> Option<Sidecar> {
    serde_json::from_slice(&std::fs::read(dir.join(format!("{}.json", key(path)))).ok()?).ok()
}

/// Whether the stored picture was taken of the document as it is now.
fn fresh(side: &Sidecar, path: &Path) -> bool {
    stamp(path).is_some_and(|st| {
        side.path == spelled(path).to_string_lossy() && side.mtime_ms == st.mtime_ms && side.size == st.size
    })
}

pub fn has(dir: &Path, path: &Path) -> bool {
    sidecar(dir, path).is_some_and(|s| fresh(&s, path))
}

/// The JPEG of the document as it is now, None when there is none or the document changed since.
pub fn get(dir: &Path, path: &Path) -> Option<Vec<u8>> {
    sidecar(dir, path).filter(|s| fresh(s, path) && s.mime == MIME)?;
    std::fs::read(dir.join(format!("{}.img", key(path)))).ok()
}

/// Keeps the `keep` most recently stored pictures.
pub fn prune(dir: &Path, keep: usize) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut sides: Vec<(std::time::SystemTime, PathBuf)> = read
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    if sides.len() <= keep {
        return;
    }
    sides.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, side) in sides.into_iter().skip(keep) {
        let _ = std::fs::remove_file(side.with_extension("img"));
        let _ = std::fs::remove_file(&side);
    }
}

/// Reads the picture back from the GPU, encodes and stores it for `path`. Blocks, so it runs off the UI thread.
pub fn store(path: &Path, picture: Picture) -> Result<(), String> {
    let dir = dir().ok_or("no config folder")?;
    let (w, h) = (picture.width, picture.height);
    let rgba = picture.read().ok_or("the GPU did not return the picture")?;
    put(&dir, path, &encode(&rgba, w, h)?)
}
