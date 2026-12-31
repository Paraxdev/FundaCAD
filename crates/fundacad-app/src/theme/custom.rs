//! Theme files: a `:root` block of color tokens in CSS spelling, read as data and never run. Each is kept as
//! `<id>.css` in the `themes` folder beside the settings and read back at startup. FundaCAD 1's JSON palettes become
//! such files the first time they are read.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::palette::{self, Palette, LIGHT, NOIR};
use super::{Custom, Mode, Rgb, SYSTEM_ID};
use crate::i18n::{t, tr};

#[cfg(test)]
#[path = "custom_tests.rs"]
mod tests;

/// FundaCAD 1's MAX_CUSTOM.
pub const MAX: usize = 24;
/// A theme file is a few dozen tokens, anything this large is not one.
pub const MAX_BYTES: u64 = 256 * 1024;
const DIR: &str = "themes";
/// The most of a file's own words a message repeats.
const SAID: usize = 40;

/// What is wrong with a line of a theme file, with the words at fault.
#[derive(Debug, PartialEq)]
pub enum Fault {
    Outside(String),
    Statement(String),
    Semicolon(String),
    Unknown(String),
    NotColor(String),
    Scheme(String),
    OpenBlock,
    OpenComment,
}

#[derive(Debug, PartialEq)]
pub enum Problem {
    InvalidJson,
    NotTheme,
    Line(usize, Fault),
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
            Problem::Line(line, fault) => {
                let line = *line as i64;
                match fault {
                    Fault::Outside(said) => {
                        tr!("prefs.theme.line.outside", line = line, text = said.as_str(), block = ":root { }")
                    }
                    Fault::Statement(said) => {
                        tr!("prefs.theme.line.statement", line = line, text = said.as_str(), example = "--bg: #141414;")
                    }
                    Fault::Semicolon(name) => tr!("prefs.theme.line.semicolon", line = line, name = name.as_str()),
                    Fault::Unknown(name) => tr!("prefs.theme.line.unknown", line = line, name = name.as_str()),
                    Fault::NotColor(said) => tr!(
                        "prefs.theme.line.notColor",
                        line = line,
                        text = said.as_str(),
                        hex = "#3fa9f5",
                        rgb = "rgb(63, 169, 245)",
                    ),
                    Fault::Scheme(said) => tr!("prefs.theme.line.scheme", line = line, text = said.as_str()),
                    Fault::OpenBlock => tr!("prefs.theme.line.openBlock", line = line, brace = "}"),
                    Fault::OpenComment => tr!("prefs.theme.line.openComment", line = line, end = "*/"),
                }
            }
            Problem::NoColours => {
                tr!("prefs.theme.noColours", example = ":root { --bg: #141414; --accent: #f0982d; }")
            }
            Problem::Full => tr!("prefs.theme.libraryFull", max = MAX),
            Problem::TooLarge => t("prefs.theme.tooLarge"),
            Problem::Io(why) => tr!("prefs.theme.notSaved", reason = why.as_str()),
        }
    }
}

/// A file's words for a message, on one line and cut short.
fn said(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default().trim_end();
    match line.char_indices().nth(SAID) {
        Some((at, _)) => format!("{}\u{2026}", &line[..at]),
        None => line.to_string(),
    }
}

fn line_at(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
}

/// Where the first word of `part`, which starts at `from`, stands.
fn word_at(from: usize, part: &str) -> usize {
    from + part.len() - part.trim_start().len()
}

/// `text` with every comment blanked, its lines kept, and the name the first `/* name: ... */` gives.
fn without_comments(text: &str) -> Result<(String, Option<String>), Problem> {
    let (mut out, mut name, mut at) = (String::with_capacity(text.len()), None, 0);
    while let Some(open) = text[at..].find("/*").map(|i| at + i) {
        out.push_str(&text[at..open]);
        let Some(close) = text[open + 2..].find("*/").map(|i| open + 2 + i) else {
            return Err(Problem::Line(line_at(text, open), Fault::OpenComment));
        };
        let inside = &text[open + 2..close];
        out.push(' ');
        out.extend(inside.chars().filter(|c| *c == '\n'));
        if let Some((key, given)) = inside.split_once(':') {
            let given = given.split_whitespace().collect::<Vec<_>>().join(" ");
            if name.is_none() && key.trim().eq_ignore_ascii_case("name") && !given.is_empty() {
                name = Some(given);
            }
        }
        at = close + 2;
    }
    out.push_str(&text[at..]);
    Ok((out, name))
}

struct Sheet {
    name: Option<String>,
    mode: Mode,
    palette: Palette,
}

/// Reads a theme file. A line it does not know refuses the whole file, so a slip in a name does not pass unseen.
fn read_css(text: &str) -> Result<Sheet, Problem> {
    let (css, name) = without_comments(text.trim_start_matches('\u{feff}'))?;
    let bad = |at: usize, fault: Fault| Problem::Line(line_at(&css, at), fault);
    let mut scheme = None;
    let mut tokens: Vec<(String, &str)> = Vec::new();
    let mut at = 0;
    loop {
        let start = word_at(at, &css[at..]);
        if start == css.len() {
            break;
        }
        let head = css[start..].strip_prefix(":root").map(str::trim_start);
        let Some(body) = head.and_then(|h| h.strip_prefix('{')) else {
            return Err(bad(start, Fault::Outside(said(&css[start..]))));
        };
        let from = css.len() - body.len();
        let Some(end) = body.find('}').map(|i| from + i) else { return Err(bad(start, Fault::OpenBlock)) };
        let mut next = from;
        for part in css[from..end].split(';') {
            let here = word_at(next, part);
            next += part.len() + 1;
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let Some((key, value)) = part.split_once(':') else {
                return Err(bad(here, Fault::Statement(said(part))));
            };
            let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
            if key == "color-scheme" {
                scheme = Some(match value {
                    "light" => Mode::Light,
                    "dark" => Mode::Dark,
                    _ => return Err(bad(here, Fault::Scheme(said(value)))),
                });
            } else if !Palette::known(&key) {
                return Err(bad(here, Fault::Unknown(said(&key))));
            } else if Rgb::parse(value).is_some() {
                tokens.push((key, value));
            } else if value.contains('\n') {
                return Err(bad(here, Fault::Semicolon(key)));
            } else {
                return Err(bad(here, Fault::NotColor(said(value))));
            }
        }
        at = end + 1;
    }
    if tokens.is_empty() {
        return Err(Problem::NoColours);
    }
    let ground = tokens.iter().rev().find(|(k, _)| k == "--bg").and_then(|(_, v)| Rgb::parse(v));
    let mode = scheme.unwrap_or(match ground {
        Some(bg) if bg.luminance() > 0.4 => Mode::Light,
        _ => Mode::Dark,
    });
    let base = if mode == Mode::Light { LIGHT } else { NOIR };
    let (palette, _) = base.with_css(tokens.iter().map(|(k, v)| (k.as_str(), *v)));
    Ok(Sheet { name, mode, palette })
}

fn name_line(label: &str) -> String {
    format!("/* name: {} */\n", label.replace("*/", "").trim())
}

/// The heading a token starts under in a written file.
fn heading(token: &str) -> Option<&'static str> {
    Some(match token {
        "--bg" => "Window and panels",
        "--viewport-bg" => "Behind the model",
        "--line" => "Lines",
        "--text" => "Text",
        "--accent" => "Buttons and highlights",
        "--select" => "Picked in the 3D view",
        "--ok" => "Messages",
        "--pick-line" => "Marks and axes in the 3D view",
        "--sketch-free" => "Sketches",
        _ => return None,
    })
}

/// A palette as a theme file with every token in it.
pub fn write_css(label: &str, mode: Mode, palette: &Palette) -> String {
    let mut out = name_line(label);
    let _ = writeln!(out, ":root {{\n  color-scheme: {};", if mode == Mode::Light { "light" } else { "dark" });
    for (token, color) in palette.tokens() {
        if let Some(h) = heading(token) {
            let _ = writeln!(out, "\n  /* {h} */");
        }
        let _ = writeln!(out, "  {token}: {};", color.css());
    }
    out.push_str("}\n");
    out
}

/// The tokens a FundaCAD 1 palette sets that FundaCAD 2 knows, lower case and trimmed, in the file's order.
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

/// A FundaCAD 1 palette, which fell back to Noir for what it left out in either mode.
fn read_json(text: &str) -> Result<Sheet, Problem> {
    let value: Value = serde_json::from_str(text).map_err(|_| Problem::InvalidJson)?;
    let Value::Object(source) = value else { return Err(Problem::NotTheme) };
    let tokens = tokens(&source);
    if tokens.is_empty() {
        return Err(Problem::NoColours);
    }
    let named = |k: &str| source.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
    let light = source.get("mode").and_then(Value::as_str) == Some("light");
    let (palette, _) = NOIR.with_css(tokens.iter().map(|(k, v)| (k.as_str(), v.as_str())));
    Ok(Sheet {
        name: named("label").or_else(|| named("name")).map(str::to_string),
        mode: if light { Mode::Light } else { Mode::Dark },
        palette,
    })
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
    // Note: the files are `<id>.css` and Windows and macOS folders ignore case, so a taken id matches in any case.
    let used = |id: &str| reserved(id) || taken.iter().any(|t| t.eq_ignore_ascii_case(id));
    if !used(&base) {
        return base;
    }
    (2..).map(|n| format!("{base}-{n}")).find(|id| !used(id)).expect("an unused number")
}

/// A picked file and what of it goes on disk. `file_name` names it when the file gives no name, `taken` are the ids of
/// the themes already there.
pub fn parse(text: &str, file_name: &str, taken: &[String]) -> Result<(Custom, String), Problem> {
    let json = text.trim_start_matches('\u{feff}').trim_start().starts_with(['{', '[']);
    let sheet = if json { read_json(text)? } else { read_css(text)? };
    if taken.len() >= MAX {
        return Err(Problem::Full);
    }
    let stem = file_name.rsplit_once('.').map_or(file_name, |(s, _)| s).trim();
    let own_name = sheet.name.is_some() && !json;
    let label =
        sheet.name.or((!stem.is_empty()).then(|| stem.to_string())).unwrap_or_else(|| t("prefs.theme.customFallback"));
    let stored = match (json, own_name) {
        (true, _) => write_css(&label, sheet.mode, &sheet.palette),
        (_, true) => text.to_string(),
        _ => name_line(&label) + text.trim_start_matches('\u{feff}'),
    };
    let id = unique_id(&label, taken);
    Ok((Custom { id, label, mode: sheet.mode, palette: sheet.palette }, stored))
}

/// A stored theme, or why the file no longer reads as one.
pub fn read_stored(id: &str, text: &str) -> Result<Custom, Problem> {
    let sheet = read_css(text)?;
    Ok(Custom {
        id: id.into(),
        label: sheet.name.unwrap_or_else(|| id.into()),
        mode: sheet.mode,
        palette: sheet.palette,
    })
}

pub fn dir() -> Option<PathBuf> {
    crate::settings::user_dir().map(|d| d.join(DIR))
}

fn css_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.css"))
}

/// The `.json` a theme was kept in before, which stays beside the `.css` made of it for an older FundaCAD.
fn json_path(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.json"))
}

/// The ids of the theme files in `dir`, those that do not read too, so a new theme does not write over one.
pub fn stored_ids(dir: &Path) -> Vec<String> {
    let mut all = ids(dir, "css");
    all.extend(ids(dir, "json").into_iter().filter(|id| !css_path(dir, id).exists()));
    all
}

/// The ids of the files in `dir` with the ending `ext`, in order of name.
fn ids(dir: &Path, ext: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut ids: Vec<String> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == ext))
        .filter_map(|p| Some(p.file_stem()?.to_str()?.to_string()))
        .filter(|id| !reserved(id))
        .collect();
    ids.sort();
    ids
}

fn read_file(path: &Path) -> Option<String> {
    if std::fs::metadata(path).ok()?.len() > MAX_BYTES {
        log::warn!("skipped the stored theme {}, it is too large", path.display());
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// Writes a `.css` for every `.json` palette without one.
fn convert(dir: &Path) {
    for id in ids(dir, "json") {
        let (from, to) = (json_path(dir, &id), css_path(dir, &id));
        if to.exists() {
            continue;
        }
        let Some(sheet) = read_file(&from).and_then(|text| read_json(&text).ok()) else {
            log::warn!("the stored theme {} does not read as one", from.display());
            continue;
        };
        let label = sheet.name.unwrap_or_else(|| id.clone());
        if let Err(e) = std::fs::write(&to, write_css(&label, sheet.mode, &sheet.palette)) {
            log::warn!("the theme {} was not converted: {e}", from.display());
        }
    }
}

/// Every stored theme in `dir`, by file name.
pub fn load_from(dir: &Path) -> Vec<Custom> {
    convert(dir);
    let read = |id: String| {
        let path = css_path(dir, &id);
        read_stored(&id, &read_file(&path)?)
            .map_err(|e| log::warn!("skipped the stored theme {}: {}", path.display(), e.message()))
            .ok()
    };
    ids(dir, "css").into_iter().filter_map(read).take(MAX).collect()
}

pub fn load() -> Vec<Custom> {
    dir().map(|d| load_from(&d)).unwrap_or_default()
}

pub fn store_in(dir: &Path, id: &str, text: &str) -> Result<(), Problem> {
    std::fs::create_dir_all(dir).map_err(|e| Problem::Io(e.to_string()))?;
    std::fs::write(css_path(dir, id), text).map_err(|e| Problem::Io(e.to_string()))
}

pub fn remove_from(dir: &Path, id: &str) -> Result<(), String> {
    // The older file goes first, as it would come back as a theme once the newer one is gone.
    for path in [json_path(dir, id), css_path(dir, id)] {
        match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => {}
        }
    }
    Ok(())
}
