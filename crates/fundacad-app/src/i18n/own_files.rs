//! What Preferences does with the person's own language files: loads one, opens their folder, reads them again and
//! removes one.

use std::path::Path;

use gpui::App;

use super::overrides::{self, FileError};
use super::{changed, choose, english_table, language, languages, languages_dir, reload_language_files};

/// Why a picked file is not in use.
#[derive(Debug, PartialEq)]
pub enum PickError {
    /// Its name is no language code.
    BadName,
    File(FileError),
    /// The languages folder does not take it.
    Folder,
}

/// A language file read and found whole, before it is put in the folder.
#[derive(Debug, PartialEq)]
pub struct Picked {
    pub code: String,
    /// Another file for this language is there.
    pub replaces: bool,
    text: String,
}

pub fn read_picked(path: &Path) -> Result<Picked, PickError> {
    let dir = languages_dir().ok_or(PickError::Folder)?;
    pick(&dir, path)
}

pub(super) fn pick(dir: &Path, path: &Path) -> Result<Picked, PickError> {
    let code = path.file_name().and_then(|n| languages::code_of(n.to_str()?)).ok_or(PickError::BadName)?.to_owned();
    let text = languages::read_plain(path).map_err(|e| PickError::File(e.into()))?;
    let text = text.ok_or(PickError::File(FileError::NotRead))?;
    if let Some(e) = overrides::parse_overrides(&text, english_table()).error {
        return Err(PickError::File(e));
    }
    let there = languages::read(dir, &code);
    let replaces = !matches!(&there, Ok(None)) && there != Ok(Some(text.clone()));
    Ok(Picked { code, replaces, text })
}

/// Puts the file in the folder and turns to its language.
pub fn load(cx: &mut App, file: &Picked) -> Result<(), PickError> {
    let dir = languages_dir().ok_or(PickError::Folder)?;
    store(&dir, file)?;
    reload_language_files();
    if language() == file.code {
        changed(cx);
    } else {
        choose(cx, &file.code);
    }
    Ok(())
}

pub(super) fn store(dir: &Path, file: &Picked) -> Result<(), PickError> {
    languages::store(dir, &file.code, &file.text).map_err(folder)
}

fn folder(e: std::io::Error) -> PickError {
    log::warn!("the languages folder: {e}");
    PickError::Folder
}

/// Reads the folder again, after a file in it was edited.
pub fn reload(cx: &mut App) {
    reload_language_files();
    changed(cx);
}

pub fn remove(cx: &mut App, code: &str) -> Result<(), PickError> {
    let dir = languages_dir().ok_or(PickError::Folder)?;
    languages::remove(&dir, code).map_err(folder)?;
    reload(cx);
    Ok(())
}

pub fn open_languages_dir(cx: &App) -> Result<(), PickError> {
    let dir = languages_dir().ok_or(PickError::Folder)?;
    std::fs::create_dir_all(&dir).map_err(folder)?;
    cx.open_with_system(&dir);
    Ok(())
}
