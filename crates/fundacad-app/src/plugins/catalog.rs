//! The plugin list Preferences, Plugins, Get plugins browses: an index of `.fplugin` downloads, read from a URL or a
//! local file, cached in the config folder for offline display. A download is checked against the index's size and
//! SHA-256 before it goes to the same consent as an opened file.

use std::cmp::Ordering;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{manifest, package};
use crate::diag::update::Channel;

const STABLE_INDEX: &str = "https://github.com/Paraxdev/FundaCAD/releases/latest/download/fundacad-2-plugins.json";
const RC_INDEX: &str = "https://github.com/Paraxdev/FundaCAD/releases/download/v2-rc/fundacad-2-plugins.json";
const DEVELOP_INDEX: &str =
    "https://github.com/Paraxdev/FundaCAD/releases/download/v2-experimental/fundacad-2-plugins.json";
pub const INDEX_KEY: &str = "pluginIndexUrl";
pub const SCHEMA: u64 = 1;
const CACHE: &str = "plugin-index.json";
const DOWNLOADS: &str = "plugin-downloads";
const MAX_INDEX: u64 = 4 << 20;
const MAX_PACKAGE: u64 = 64 << 20;
const TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(rename = "hostApi")]
    pub host_api: String,
    pub file: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    #[serde(default)]
    pub intents: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Index {
    pub generated: Option<String>,
    pub plugins: Vec<Entry>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fail {
    /// No connection: the cached list is shown when there is one.
    Offline(String),
    Error(String),
}

impl Fail {
    pub fn detail(&self) -> &str {
        match self {
            Fail::Offline(s) | Fail::Error(s) => s,
        }
    }
}

fn entry_ok(e: &Entry) -> bool {
    manifest::id_ok(&e.id)
        && !e.name.trim().is_empty()
        && !e.version.trim().is_empty()
        && e.sha256.len() == 64
        && e.sha256.bytes().all(|b| b.is_ascii_hexdigit())
        && e.size > 0
        && e.size <= MAX_PACKAGE
        && !e.url.trim().is_empty()
}

/// Reads an index. Unknown fields are ignored and an entry that does not read is skipped, so one bad entry never
/// hides the rest. A later entry with an id already listed is skipped too.
pub fn parse(text: &str) -> Result<Index, String> {
    let v: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    match v.get("schema").and_then(Value::as_u64) {
        Some(SCHEMA) => {}
        Some(n) => return Err(format!("the plugin list is schema {n}, newer than this FundaCAD reads")),
        None => return Err("the plugin list has no schema".into()),
    }
    let list = v.get("plugins").and_then(Value::as_array).ok_or("the plugin list has no plugins")?;
    let mut plugins: Vec<Entry> = Vec::new();
    for item in list {
        match serde_json::from_value::<Entry>(item.clone()) {
            Ok(e) if entry_ok(&e) && !plugins.iter().any(|p| manifest::same_id(&p.id, &e.id)) => plugins.push(e),
            _ => log::warn!("plugin list: an entry was skipped: {item}"),
        }
    }
    let generated = v.get("generated").and_then(Value::as_str).map(str::to_owned);
    Ok(Index { generated, plugins })
}

/// `a` against `b` as versions: numbers part by part, a prerelease before its release.
pub fn compare(a: &str, b: &str) -> Ordering {
    if package::older(a, b) {
        Ordering::Less
    } else if package::older(b, a) {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Install,
    Installed,
    Update,
    Incompatible,
}

/// What a card offers, given the version installed now, if any.
pub fn state(e: &Entry, installed: Option<&str>) -> State {
    let fits = package::host_api_ok(&e.host_api);
    match installed {
        Some(v) if compare(&e.version, v) != Ordering::Greater => State::Installed,
        _ if !fits => State::Incompatible,
        Some(_) => State::Update,
        None => State::Install,
    }
}

/// Whether the name, summary, author or id holds every word of `query`, case blind.
pub fn matches(e: &Entry, query: &str) -> bool {
    let hay = format!("{} {} {} {}", e.name, e.summary, e.author.as_deref().unwrap_or_default(), e.id).to_lowercase();
    query.to_lowercase().split_whitespace().all(|w| hay.contains(w))
}

/// The list of the release a build of `version` came from, so it names plugins that build can run.
fn index_for(version: &str) -> &'static str {
    match Channel::of_version(version) {
        Channel::Stable => STABLE_INDEX,
        Channel::Rc => RC_INDEX,
        Channel::Develop => DEVELOP_INDEX,
    }
}

pub fn default_index() -> &'static str {
    index_for(crate::diag::updater::VERSION)
}

fn index_or(own: Option<String>, default: &str) -> String {
    own.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| default.into())
}

pub fn index_url() -> String {
    index_or(crate::settings::read::<String>(INDEX_KEY), default_index())
}

/// A local path for `file://` addresses and plain paths, None for http and https.
fn local(url: &str) -> Option<PathBuf> {
    if remote(url) {
        return None;
    }
    let path = url.strip_prefix("file:///").or_else(|| url.strip_prefix("file://")).unwrap_or(url);
    // file:///C:/x reads as C:/x on Windows and /x elsewhere.
    let path = if cfg!(windows) || url == path { path.to_owned() } else { format!("/{path}") };
    Some(PathBuf::from(path))
}

fn remote(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

/// Where a package is read from. A web list may only name web packages. A local list may name either, and a relative
/// path is read beside it, never above it.
pub fn resolve(index: &str, url: &str) -> Result<String, String> {
    let refused = || format!("the list names a package at {url}, which it may not");
    if remote(url) {
        return Ok(url.to_owned());
    }
    let Some(list) = local(index) else { return Err(refused()) };
    let path = local(url).ok_or_else(refused)?;
    if path.is_absolute() {
        return Ok(path.to_string_lossy().into_owned());
    }
    if path.components().any(|c| !matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir)) {
        return Err(refused());
    }
    let dir = list.parent().ok_or_else(refused)?;
    Ok(dir.join(path).to_string_lossy().into_owned())
}

fn fetch(url: &str, max: u64) -> Result<Vec<u8>, Fail> {
    let read = |r: &mut dyn Read| {
        let mut buf = Vec::new();
        r.take(max + 1).read_to_end(&mut buf).map_err(|e| Fail::Offline(e.to_string()))?;
        if buf.len() as u64 > max {
            return Err(Fail::Error(format!("it is larger than {max} bytes")));
        }
        Ok(buf)
    };
    if let Some(path) = local(url) {
        let mut f = std::fs::File::open(&path).map_err(|e| Fail::Error(format!("{}: {e}", path.display())))?;
        return read(&mut f);
    }
    let config = ureq::Agent::config_builder().timeout_global(Some(TIMEOUT)).build();
    let agent: ureq::Agent = config.into();
    let resp = agent.get(url).call().map_err(|e| match e {
        ureq::Error::StatusCode(code) => Fail::Error(format!("the server answered {code}")),
        ureq::Error::Io(_) | ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Timeout(_) => {
            Fail::Offline(e.to_string())
        }
        other => Fail::Error(other.to_string()),
    })?;
    read(&mut resp.into_body().into_reader())
}

/// Fetches the list, blocking, and keeps a copy for offline display.
pub fn fetch_index(url: &str, cache_dir: Option<&Path>) -> Result<Index, Fail> {
    let bytes = fetch(url, MAX_INDEX)?;
    let text = String::from_utf8(bytes).map_err(|_| Fail::Error("the plugin list is not UTF-8".into()))?;
    let index = parse(&text).map_err(Fail::Error)?;
    if let Some(dir) = cache_dir {
        if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(dir.join(CACHE), &text)) {
            log::warn!("the plugin list was not cached: {e}");
        }
    }
    Ok(index)
}

pub fn cached(dir: &Path) -> Option<Index> {
    std::fs::read_to_string(dir.join(CACHE)).ok().and_then(|t| parse(&t).ok())
}

pub fn hex_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Refuses bytes that are not the size and digest the list names.
pub fn verify(e: &Entry, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 != e.size {
        return Err(format!("the download is {} bytes, the list says {}", bytes.len(), e.size));
    }
    if !hex_sha256(bytes).eq_ignore_ascii_case(&e.sha256) {
        return Err("the download does not match the checksum the list gives".into());
    }
    Ok(())
}

/// A file name from the list that cannot leave the downloads folder.
fn file_name(e: &Entry) -> String {
    let base = Path::new(&e.file).file_name().and_then(|n| n.to_str()).unwrap_or_default();
    let clean: String = base.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')).collect();
    let stem = clean.trim_start_matches('.');
    let suffix = format!(".{}", package::EXT);
    let name = match stem {
        "" => format!("{}{suffix}", e.id),
        s if s.to_ascii_lowercase().ends_with(&suffix) => s.to_owned(),
        s => format!("{s}{suffix}"),
    };
    if manifest::reserved_device(&name) {
        format!("plugin-{name}")
    } else {
        name
    }
}

/// Downloads and checks a package into the config folder's downloads, the previous download removed first.
pub fn download(e: &Entry, index: &str, config: &Path) -> Result<PathBuf, String> {
    let url = resolve(index, &e.url)?;
    let bytes = fetch(&url, e.size.min(MAX_PACKAGE)).map_err(|f| f.detail().to_owned())?;
    verify(e, &bytes)?;
    let dir = config.join(DOWNLOADS);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(file_name(e));
    std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod tests;
