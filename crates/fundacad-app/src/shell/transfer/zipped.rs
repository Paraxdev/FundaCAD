//! An export of several files as a single zip, for phones, whose picker hands over one document to write.

#[cfg(test)]
#[path = "zipped_tests.rs"]
mod tests;

use std::fs::File;
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;
use zip::ZipWriter;

pub struct Zipped {
    into: PathBuf,
    parts: PathBuf,
}

impl Zipped {
    pub fn new(picked: &Path) -> Result<Self, String> {
        let mut into = picked.to_path_buf();
        if !picked.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) {
            let mut name = picked.file_name().unwrap_or_default().to_os_string();
            name.push(".zip");
            into.set_file_name(name);
        }
        // The picker can give us a path in the user's own folder. Only clean up a directory we made.
        let mut n = 0u64;
        loop {
            n += 1;
            let parts = into.with_file_name(format!(".fundacad-export-{n}"));
            match std::fs::create_dir(&parts) {
                Ok(()) => return Ok(Self { into, parts }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(format!("{}: {e}", parts.display())),
            }
        }
    }

    /// The path to export to, without an extension.
    pub fn path(&self) -> PathBuf {
        self.parts.join(self.into.file_stem().unwrap_or_default())
    }

    /// Puts the `written` files and what the export left beside them, as an OBJ's materials and pictures, into the zip
    /// and hands back its path.
    pub fn pack(self, written: &[String]) -> Result<String, String> {
        let mut files: Vec<PathBuf> = written.iter().map(PathBuf::from).collect();
        if let Some(dir) = files.first().and_then(|f| f.parent()) {
            let held = std::fs::read_dir(dir).and_then(Iterator::collect::<std::io::Result<Vec<_>>>);
            let held = held.map_err(|e| format!("{}: {e}", dir.display()))?;
            let mut beside: Vec<PathBuf> = held.iter().map(|f| f.path()).filter(|f| f.is_file()).collect();
            beside.retain(|f| !files.iter().any(|w| w.file_name() == f.file_name()));
            beside.sort();
            files.extend(beside);
        }
        // Moved into place whole, since the app sends the file on as soon as it is closed.
        let half = self.parts.join("half.zip");
        write(&half, &files)
            .and_then(|()| std::fs::rename(&half, &self.into))
            .map_err(|e| format!("{}: {e}", self.into.display()))?;
        Ok(self.into.to_string_lossy().into_owned())
    }
}

impl Drop for Zipped {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.parts);
    }
}

fn write(to: &Path, files: &[PathBuf]) -> std::io::Result<()> {
    let mut zip = ZipWriter::new(File::create(to)?);
    for file in files {
        zip.start_file(file.file_name().unwrap_or_default().to_string_lossy(), SimpleFileOptions::default())?;
        std::io::copy(&mut File::open(file)?, &mut zip)?;
    }
    zip.finish()?.sync_all()
}
