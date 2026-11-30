//! Uploaded palettes, FundaCAD 1's addCustomTheme: a JSON object of colour tokens, flat or under `palette`. Each is
//! kept as `<id>.json` in the `themes` folder beside the settings and read back at startup.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::palette::{self, Palette, NOIR};
use super::{Custom, Mode, SYSTEM_ID};
use crate::i18n::{t, tr};

#[cfg(test)]
#[path = "custom_tests.rs"]
mod tests;

/// FundaCAD 1's MAX_CUSTOM.
pub const MAX: usize = 24;
/// A palette file is a few dozen tokens, anything this large is not one.
pub const MAX_BYTES: u64 = 256 * 1024;
const DIR: &str = "themes";

#[derive(Debug, PartialEq)]
pub enum Problem {
    InvalidJson,
    NotTheme,
    NoColours,
    Full,
    TooLarge,
    Io(String),
}

impl Problem {
    pub fn message(&self) -> String {
        match self {
            Problem::InvalidJson => t("prefs.theme.invalidJson"),
            Problem::NotTheme => t("prefs.theme.notTheme"),
            Problem::NoColours => {
                tr!("prefs.theme.noColours", example = r##"{ "--bg": "#141414", "--accent": "#f0982d" }"##)
            }
            Problem::Full => tr!("prefs.theme.libraryFull", max = MAX),
            Problem::TooLarge => t("prefs.theme.tooLarge"),
            Problem::Io(why) => tr!("prefs.theme.notSaved", reason = why.as_str()),
        }
    }
}

/// The tokens a palette file sets that FundaCAD 2 knows, lower case and trimmed, in the file's order.
fn tokens(source: &Map<String, Value>) -> Vec<(String, String)> {
    let raw = match source.get("palette") {
        Some(Value::Object(p)) => p,
        _ => source,
    };
    let mut probe = NOIR;
    raw.iter()
        .filter_map(|(k, v)| {
            let (k, v) = (k.trim().to_ascii_lowercase(), v.as_str()?.trim().to_string());
            probe.set_css(&k, &v).then_some((k, v))
        })
        .collect()
}

fn mode_of(source: &Map<String, Value>) -> Mode {
    if source.get("mode").and_then(Value::as_str) == Some("light") {
        Mode::Light
    } else {
        Mode::Dark
    }
}

fn build(id: String, label: String, mode: Mode, tokens: &[(String, String)]) -> Custom {
    let (palette, _) = Palette::from_css(tokens.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    Custom { id, label, mode, palette }
}

fn slug(label: &str) -> String {
    let mut out = String::new();
    for c in label.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let base = out.trim_matches('-');
    format!("custom-{}", if base.is_empty() { "theme" } else { base })
}

/// An id a stored palette may not take, as it would shadow System or a shipped theme.
fn reserved(id: &str) -> bool {
    id.eq_ignore_ascii_case(SYSTEM_ID) || palette::shipped(&id.to_ascii_lowercase()).is_some()
}

/// FundaCAD 1's uniqueId: the label's slug, numbered past any id already in use.
pub fn unique_id(label: &str, taken: &[String]) -> String {
    let base = slug(label);
    // Note: the files are `<id>.json` and Windows and macOS folders ignore case, so a taken id matches in any case.
    let used = |id: &str| reserved(id) || taken.iter().any(|t| t.eq_ignore_ascii_case(id));
    if !used(&base) {
        return base;
    }
    (2..).map(|n| format!("{base}-{n}")).find(|id| !used(id)).expect("an unused number")
}

/// An upload as FundaCAD 1 checks it. `file_name` names it when the file gives no `label` or `name`; `taken` are the
/// ids of the palettes already uploaded.
pub fn parse(text: &str, file_name: &str, taken: &[String]) -> Result<(Custom, String), Problem> {
    let value: Value = serde_json::from_str(text).map_err(|_| Problem::InvalidJson)?;
    let Value::Object(source) = value else { return Err(Problem::NotTheme) };
    let tokens = tokens(&source);
    if tokens.is_empty() {
        return Err(Problem::NoColours);
    }
    if taken.len() >= MAX {
        return Err(Problem::Full);
    }
    let named = |k: &str| source.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let stem = file_name.rsplit_once('.').map_or(file_name, |(s, _)| s).trim();
    let label = named("label")
        .or_else(|| named("name"))
        .or((!stem.is_empty()).then_some(stem))
        .map(str::to_string)
        .unwrap_or_else(|| t("prefs.theme.customFallback"));
    let mode = mode_of(&source);
    let id = unique_id(&label, taken);
    let stored = stored_text(&label, mode, &tokens);
    Ok((build(id, label, mode, &tokens), stored))
}

/// What goes on disk: FundaCAD 1's stored CustomTheme, only the tokens that were kept.
fn stored_text(label: &str, mode: Mode, tokens: &[(String, String)]) -> String {
    let palette: Map<String, Value> = tokens.iter().map(|(k, v)| (k.clone(), Value::String(v.clone()))).collect();
    let mode = if mode == Mode::Light { "light" } else { "dark" };
    let doc = serde_json::json!({ "label": label, "mode": mode, "palette": palette });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}

/// A stored palette, None when the file no longer reads as one.
pub fn read_stored(id: &str, text: &str) -> Option<Custom> {
    let Ok(Value::Object(source)) = serde_json::from_str::<Value>(text) else { return None };
    let tokens = tokens(&source);
    let label = source.get("label").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty())?;
    (!tokens.is_empty() && !id.is_empty()).then(|| build(id.to_string(), label.to_string(), mode_of(&source), &tokens))
}

pub fn dir() -> Option<PathBuf> {
    crate::settings::config_dir().map(|d| d.join(DIR))
}

/// Every stored palette in `dir`, by file name.
pub fn load_from(dir: &Path) -> Vec<Custom> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut paths: Vec<PathBuf> =
        entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    paths.sort();
    paths
        .iter()
        .filter_map(|p| {
            let id = p.file_stem()?.to_str()?;
            if reserved(id) || std::fs::metadata(p).ok()?.len() > MAX_BYTES {
                log::warn!("skipped the stored theme {}, its name or size is not a theme's", p.display());
                return None;
            }
            let text = std::fs::read_to_string(p).ok()?;
            let c = read_stored(id, &text);
            if c.is_none() {
                log::warn!("skipped the stored theme {}, it does not read as one", p.display());
            }
            c
        })
        .take(MAX)
        .collect()
}

pub fn load() -> Vec<Custom> {
    dir().map(|d| load_from(&d)).unwrap_or_default()
}

pub fn store_in(dir: &Path, id: &str, text: &str) -> Result<(), Problem> {
    std::fs::create_dir_all(dir).map_err(|e| Problem::Io(e.to_string()))?;
    std::fs::write(dir.join(format!("{id}.json")), text).map_err(|e| Problem::Io(e.to_string()))
}

pub fn remove_from(dir: &Path, id: &str) -> Result<(), String> {
    match std::fs::remove_file(dir.join(format!("{id}.json"))) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}
