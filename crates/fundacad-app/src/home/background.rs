//! Home's backdrop: the theme's paper, the dimmed workspace, or the person's own picture, which is copied into the
//! settings folder so it outlives the file it came from.
#![allow(dead_code, reason = "the Preferences row that picks the background and its picture is still to come")]

use std::io::Read as _;
use std::path::{Path, PathBuf};

pub const KEY: &str = "homeBackground";
pub const MAX_IMAGE_BYTES: u64 = 25 * 1024 * 1024;
const IMAGE_STEM: &str = "home-image";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Background {
    #[default]
    Paper,
    Workspace,
    Image,
}

impl Background {
    pub const ALL: [Background; 3] = [Background::Paper, Background::Workspace, Background::Image];

    pub fn id(self) -> &'static str {
        match self {
            Background::Paper => "paper",
            Background::Workspace => "workspace",
            Background::Image => "image",
        }
    }

    pub fn parse(s: Option<&str>) -> Background {
        Background::ALL.into_iter().find(|b| Some(b.id()) == s).unwrap_or_default()
    }

    /// Its name in the catalog, for the Preferences row.
    pub fn label(self) -> String {
        crate::i18n::t(match self {
            Background::Paper => "home.background.paper",
            Background::Workspace => "home.background.workspace",
            Background::Image => "home.background.image",
        })
    }
}

pub fn get() -> Background {
    Background::parse(crate::settings::read::<String>(KEY).as_deref())
}

pub fn set(b: Background) {
    crate::settings::write(KEY, &b.id());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
}

impl ImageKind {
    fn ext(self) -> &'static str {
        match self {
            ImageKind::Png => "png",
            ImageKind::Jpeg => "jpg",
        }
    }
}

/// The picture's kind from its first bytes, None for anything but PNG and JPEG.
pub fn sniff(head: &[u8]) -> Option<ImageKind> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageKind::Png)
    } else if head.starts_with(&[0xff, 0xd8, 0xff]) {
        Some(ImageKind::Jpeg)
    } else {
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// Not a PNG or JPEG.
    Type,
    TooLarge,
    Unreadable,
    NotSaved,
}

impl StoreError {
    pub fn message(&self) -> String {
        use crate::i18n::{t, tr};
        match self {
            StoreError::Type => t("home.background.error.type"),
            StoreError::TooLarge => tr!("home.background.error.size", mb = MAX_IMAGE_BYTES / (1024 * 1024)),
            StoreError::Unreadable => t("home.background.error.unreadable"),
            StoreError::NotSaved => t("home.background.error.notSaved"),
        }
    }
}

/// Copies the picture into the settings folder, see `store_image_in`.
pub fn store_image(src: &Path) -> Result<PathBuf, StoreError> {
    let dir = crate::settings::config_dir().ok_or(StoreError::NotSaved)?;
    store_image_in(&dir, src, now())
}

/// Each picture gets a new name, so the image cache, which keys on the path, never shows the one it replaced. The
/// older pictures are removed once the new one is in place.
pub fn store_image_in(dir: &Path, src: &Path, stamp: u64) -> Result<PathBuf, StoreError> {
    let meta = std::fs::metadata(src).map_err(|_| StoreError::Unreadable)?;
    let mut file = std::fs::File::open(src).map_err(|_| StoreError::Unreadable)?;
    let mut head = [0u8; 8];
    let got = file.read(&mut head).map_err(|_| StoreError::Unreadable)?;
    let kind = sniff(&head[..got]).ok_or(StoreError::Type)?;
    if meta.len() > MAX_IMAGE_BYTES {
        return Err(StoreError::TooLarge);
    }
    std::fs::create_dir_all(dir).map_err(|_| StoreError::NotSaved)?;
    let stamp = stored_images(dir).iter().map(|p| stamp_of(p).saturating_add(1)).fold(stamp, u64::max);
    let dest = dir.join(format!("{IMAGE_STEM}-{stamp}.{}", kind.ext()));
    let tmp = dir.join(format!("{IMAGE_STEM}-{stamp}.tmp"));
    let copied = copy_capped(&head[..got], &mut file, &tmp);
    if let Err(e) = copied.and_then(|()| std::fs::rename(&tmp, &dest).map_err(|_| StoreError::NotSaved)) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    for old in stored_images(dir).into_iter().filter(|p| p != &dest) {
        let _ = std::fs::remove_file(old);
    }
    Ok(dest)
}

/// The file may have grown since it was measured, so the cap holds while it is copied too.
fn copy_capped(head: &[u8], rest: &mut std::fs::File, to: &Path) -> Result<(), StoreError> {
    let mut out = std::fs::File::create(to).map_err(|_| StoreError::NotSaved)?;
    std::io::Write::write_all(&mut out, head).map_err(|_| StoreError::NotSaved)?;
    let room = MAX_IMAGE_BYTES + 1 - head.len() as u64;
    let n = std::io::copy(&mut rest.take(room), &mut out).map_err(|_| StoreError::Unreadable)?;
    if head.len() as u64 + n > MAX_IMAGE_BYTES {
        return Err(StoreError::TooLarge);
    }
    out.sync_all().map_err(|_| StoreError::NotSaved)
}

/// The stored picture, None when there is none.
pub fn image_path() -> Option<PathBuf> {
    image_path_in(&crate::settings::config_dir()?)
}

pub fn image_path_in(dir: &Path) -> Option<PathBuf> {
    stored_images(dir).into_iter().max_by_key(|p| stamp_of(p))
}

fn stamp_of(path: &Path) -> u64 {
    stamp_in(path).unwrap_or(0)
}

/// The stamp of a picture this module stored, None for any other file, which is never touched.
fn stamp_in(path: &Path) -> Option<u64> {
    let ext = path.extension()?.to_str()?;
    if ext != "png" && ext != "jpg" {
        return None;
    }
    let digits = path.file_stem()?.to_str()?.strip_prefix(IMAGE_STEM)?.strip_prefix('-')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

fn stored_images(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    read.flatten()
        .filter(|e| e.file_type().is_ok_and(|k| k.is_file()))
        .map(|e| e.path())
        .filter(|p| stamp_in(p).is_some())
        .collect()
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}
