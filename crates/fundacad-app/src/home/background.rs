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
    let mut head = [0u8; 8];
    let got = std::fs::File::open(src).and_then(|mut f| f.read(&mut head)).map_err(|_| StoreError::Unreadable)?;
    let kind = sniff(&head[..got]).ok_or(StoreError::Type)?;
    if meta.len() > MAX_IMAGE_BYTES {
        return Err(StoreError::TooLarge);
    }
    std::fs::create_dir_all(dir).map_err(|_| StoreError::NotSaved)?;
    let dest = dir.join(format!("{IMAGE_STEM}-{stamp}.{}", kind.ext()));
    let tmp = dir.join(format!("{IMAGE_STEM}.tmp"));
    std::fs::copy(src, &tmp).map_err(|_| StoreError::NotSaved)?;
    std::fs::rename(&tmp, &dest).map_err(|_| {
        let _ = std::fs::remove_file(&tmp);
        StoreError::NotSaved
    })?;
    for old in stored_images(dir).into_iter().filter(|p| p != &dest) {
        let _ = std::fs::remove_file(old);
    }
    Ok(dest)
}

/// The stored picture, None when there is none.
pub fn image_path() -> Option<PathBuf> {
    image_path_in(&crate::settings::config_dir()?)
}

pub fn image_path_in(dir: &Path) -> Option<PathBuf> {
    stored_images(dir).into_iter().max_by_key(|p| stamp_of(p))
}

fn stamp_of(path: &Path) -> u64 {
    path.file_stem()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix(IMAGE_STEM)?.strip_prefix('-')?.parse().ok())
        .unwrap_or(0)
}

fn stored_images(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    read.flatten()
        .map(|e| e.path())
        .filter(|p| {
            let named = p.file_stem().and_then(|s| s.to_str()).is_some_and(|s| s.starts_with(IMAGE_STEM));
            let ext = p.extension().and_then(|e| e.to_str()).is_some_and(|e| e == "png" || e == "jpg");
            named && ext
        })
        .collect()
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}
