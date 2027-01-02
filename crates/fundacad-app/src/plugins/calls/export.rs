//! The open document written into a folder the host keeps for the plugin, as FundaCAD's own export writes it.

#[cfg(test)]
#[path = "export_tests.rs"]
mod tests;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use gpui::App;
use serde_json::Value;

use fundacad_client::transfer::export::{
    export_fields, export_warnings, written_paths, BodyScope, Colors, ExportFormat, ExportSettings, ExportStart,
    Refinement,
};
use fundacad_client::{Client, Requests};

use super::CANCELLED;
use crate::plugins::ledger::{lock, STAGING};
use crate::plugins::printing::{presets, project, slicer};
use crate::plugins::running::{self, Running, NO_DOCUMENT};

pub const MAX_NAME: usize = 200;
/// What the reply says when there is nothing to write, for the plugin to put in its own words.
pub const EMPTY: &str = "no bodies";
pub const ALL_HIDDEN: &str = "all hidden";

#[derive(Debug, PartialEq)]
pub struct Ask {
    pub format: ExportFormat,
    pub name: String,
    /// None for all of them, hidden ones only with `hidden`.
    pub bodies: Option<Vec<String>>,
    pub hidden: bool,
    pub refinement: Refinement,
    pub preset: Option<String>,
}

pub fn read(json: &str) -> Result<Ask, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("the export request is not JSON: {e}"))?;
    let format = v.get("format").and_then(Value::as_str).and_then(ExportFormat::parse).filter(|f| {
        matches!(f, ExportFormat::ThreeMf | ExportFormat::ThreeMfProject | ExportFormat::Stl | ExportFormat::Step)
    });
    let name = v.get("name").and_then(Value::as_str).unwrap_or_default().trim().to_owned();
    if name.len() > MAX_NAME {
        return Err(format!("the name is longer than {MAX_NAME} bytes"));
    }
    let ids = |list: &Vec<Value>| list.iter().map(|b| b.as_str().map(str::to_owned)).collect::<Option<Vec<_>>>();
    let bodies = match v.get("bodies") {
        None | Some(Value::Null) => None,
        Some(b) => Some(b.as_array().and_then(ids).ok_or("bodies is not a list of body ids")?),
    };
    let refinement = match v.get("refinement").and_then(Value::as_str).unwrap_or("medium") {
        "low" => Refinement::Low,
        "medium" => Refinement::Medium,
        "high" => Refinement::High,
        _ => return Err("the refinement is not low, medium or high".into()),
    };
    Ok(Ask {
        format: format.ok_or("the format is not 3mf, 3mf-project, stl or step")?,
        name,
        bodies,
        hidden: v.get("hidden").and_then(Value::as_bool).unwrap_or(false),
        refinement,
        preset: v.get("preset").and_then(Value::as_str).map(str::to_owned),
    })
}

#[derive(Debug, PartialEq)]
pub struct Written {
    pub path: PathBuf,
    pub size: u64,
    /// Whether the program's own print settings went along.
    pub preset: bool,
    /// The features that failed, whose bodies are not in the file.
    pub missing: Vec<(Option<String>, String)>,
}

/// The document's name, else its file's.
pub fn document_name(doc: Option<&fundacad_client::Doc>, cx: &App) -> String {
    let named = doc.and_then(|d| d.get("name")?.as_str()).map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
    named
        .or_else(|| crate::files::current(cx).and_then(|f| f.read(cx).path().map(crate::home::list::display_name)))
        .unwrap_or_default()
}

pub type Work = Box<dyn FnOnce(&AtomicBool) -> Result<Written, String> + Send>;
/// The engine an export runs in and what cancels it there.
pub type Asked = (Weak<Client>, Requests);

/// The export of the document as it stands now, to run off the UI thread, and the request of the engine it makes.
pub fn prepare(r: &Running, ask: &Ask, cx: &App) -> Result<(Work, Asked), String> {
    let vp = running::viewport(cx).ok_or(NO_DOCUMENT)?;
    let vp = vp.read(cx);
    let files = crate::files::current(cx);
    let link = vp.session_link(files.as_ref().and_then(|f| f.read(cx).path())).ok_or(NO_DOCUMENT)?;
    if vp.bodies().is_empty() {
        return Err(EMPTY.into());
    }
    let bodies = match &ask.bodies {
        Some(ids) => {
            let picked: Vec<_> = vp.bodies().iter().filter(|b| ids.contains(&b.id)).cloned().collect();
            if picked.len() < ids.len() {
                return Err("a body asked for is no longer there".into());
            }
            picked
        }
        None if ask.hidden => vp.bodies().to_vec(),
        None => vp.shown_bodies(),
    };
    if bodies.is_empty() {
        return Err(ALL_HIDDEN.into());
    }
    let ids: Vec<&str> = bodies.iter().map(|b| b.id.as_str()).collect();
    let (palette, body_colors) = project::filaments(vp.doc(), &ids);
    let scope = if bodies.len() == vp.bodies().len() { BodyScope::All } else { BodyScope::Selected };
    let name = if ask.name.is_empty() { document_name(vp.doc(), cx) } else { ask.name.clone() };
    let start = ExportStart {
        scope: scope.clone(),
        selected: ids.iter().map(|s| (*s).to_owned()).collect(),
        base: name.clone(),
    };
    let filaments = palette.as_array().map_or(0, Vec::len).clamp(1, project::MAX_FILAMENTS);
    let mut settings = ExportSettings { format: ask.format, ..Default::default() };
    settings.pick_refinement(ask.refinement);
    let ledger = lock(r.ledger());
    let dir = ledger.dir().ok_or("the plugin has no folder for its files")?.join(STAGING);
    let preset = ask.preset.as_ref().and_then(|id| ledger.programs.get(id));
    let settled =
        ask.format == ExportFormat::ThreeMfProject && preset.is_some_and(|p| super::programs::takes_settings(p));
    drop(ledger);
    let file = slicer::staging_name(&name, ask.format.ext());
    let document = link.document().to_path_buf();
    let client = link.client.clone();
    let of = Requests::default();
    let asked = (Arc::downgrade(&client), of);
    let work: Work = Box::new(move |stop| {
        let path = slicer::staging_path(&dir, &document, &file).map_err(|e| e.to_string())?;
        let presets = settled.then(|| {
            let datadir = slicer::datadir(None, dirs::config_dir().as_deref()).unwrap_or_default();
            presets::project_settings(&datadir, filaments)
                .inspect_err(|e| log::warn!("plugins: slicer presets not flattened: {e}"))
                .ok()
        });
        let presets = presets.flatten();
        let colors = (settings.format == ExportFormat::ThreeMfProject)
            .then_some(Colors { palette: &palette, body_colors: &body_colors });
        let mut fields = export_fields(&settings, &scope, &start, None, &path.to_string_lossy(), colors);
        if let Some(p) = &presets {
            fields.insert("settings".into(), Value::Object(p.iter().cloned().collect()));
        }
        if stop.load(Ordering::Relaxed) {
            return Err(CANCELLED.into());
        }
        let result =
            client.of(of).export(fields).map_err(|r| if r.cancelled { CANCELLED.into() } else { r.message })?;
        let path = written_paths(&result).first().map_or(path, PathBuf::from);
        let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
        Ok(Written { path, size, preset: presets.is_some(), missing: export_warnings(&result) })
    });
    Ok((work, asked))
}
