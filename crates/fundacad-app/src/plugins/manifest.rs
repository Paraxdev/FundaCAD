//! A plugin's manifest.json, FundaCAD 1's format (src/plugins/manifest.ts): what it is, what it may touch and what the
//! engine runs for it.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use crate::i18n::{t, tr};

pub const KINDS: [&str; 4] = ["builtin", "process", "panel", "compute"];
pub const GRANTS: [&str; 13] = [
    "document.read",
    "document.write",
    "document.history",
    "geometry.build",
    "files.read",
    "files.write",
    "network",
    "network.local",
    "device.input",
    "input.remap",
    "ui.panel",
    "process.spawn",
    "secrets",
];
const MAX_TRANSLATIONS: usize = 64;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Translation {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The host API a package was built against, a plugin that is not one has none.
    pub host_api: Option<String>,
    pub kind: String,
    pub summary: String,
    pub enabled_by_default: bool,
    pub grants: Vec<String>,
    pub hosts: Vec<String>,
    pub former_ids: Vec<String>,
    pub feature_types: Vec<String>,
    pub shape_generators: Vec<String>,
    pub exporters: Vec<String>,
    pub geometry_wasm: Option<String>,
    /// The app side component of a package, run by the logic host.
    pub logic: Option<String>,
    /// The tools it lists for what is picked, None when it says nothing of them.
    pub tools: Option<Vec<super::offers::Tool>>,
    /// The key it asks for on a command of its own.
    pub keys: Vec<(String, crate::commands::keys::Combo)>,
    /// What is wrong with entries that were left out. An install refuses them, a package already there runs on.
    pub faults: Vec<String>,
    pub author: Option<String>,
    pub homepage: Option<String>,
    pub translations: BTreeMap<String, Translation>,
}

fn segment_ok(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && s.len() <= 31
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// `Publisher.Name`: it is a directory name, so every segment starts with a letter and `.`, `..` cannot be spelled.
pub fn id_ok(id: &str) -> bool {
    let parts: Vec<&str> = id.split('.').collect();
    (1..=2).contains(&parts.len()) && parts.iter().all(|p| segment_ok(p) && !reserved_device(p))
}

/// A name Windows takes for a device whatever its extension, `NUL` and `nul.txt` alike.
pub fn reserved_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end_matches(' ').to_ascii_uppercase();
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.len() == 4
            && matches!(stem.as_bytes()[3], b'1'..=b'9'))
}

/// Case blind, as an id is a directory and Windows gives `A.B` and `a.b` the same one.
pub fn same_id(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

fn strings(v: &Value, key: &str) -> Result<Vec<String>, String> {
    match v.get(key) {
        None => Ok(Vec::new()),
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| x.as_str().map(str::to_owned).ok_or_else(|| tr!("plugins.manifest.notText", field = key)))
            .collect(),
        Some(_) => Err(tr!("plugins.manifest.notList", field = key)),
    }
}

/// A list of distinct texts that are not empty.
fn tokens(v: &Value, key: &str) -> Result<Vec<String>, String> {
    let list = strings(v, key)?;
    for (i, t) in list.iter().enumerate() {
        if t.is_empty() {
            return Err(tr!("plugins.manifest.emptyEntry", field = key));
        }
        if list[..i].contains(t) {
            return Err(match key {
                "grants" => tr!("plugins.manifest.grantTwice", grant = t),
                "featureTypes" => tr!("plugins.manifest.typeTwice", value = t),
                _ => tr!("plugins.manifest.twice", field = key, value = t),
            });
        }
    }
    Ok(list)
}

fn host_ok(h: &str) -> bool {
    let labels: Vec<&str> = h.strip_prefix('.').unwrap_or(h).split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| {
            let b = l.as_bytes();
            !b.is_empty()
                && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
                && b[0] != b'-'
                && b[b.len() - 1] != b'-'
        })
}

/// A bad entry is dropped, as FundaCAD 1 did, rather than refusing the plugin over its wording.
fn translations(v: Option<&Value>) -> BTreeMap<String, Translation> {
    let mut out = BTreeMap::new();
    let Some(Value::Object(m)) = v else { return out };
    for (code, entry) in m {
        if out.len() >= MAX_TRANSLATIONS {
            break;
        }
        let ok_code =
            !code.is_empty() && code.len() <= 16 && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
        let line = |k: &str| {
            entry
                .get(k)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty() && !s.contains(['\n', '\r']))
                .map(str::to_owned)
        };
        let t = Translation { name: line("name"), summary: line("summary") };
        if ok_code && (t.name.is_some() || t.summary.is_some()) {
            out.insert(code.clone(), t);
        }
    }
    out
}

fn text(v: &Value, key: &str) -> Result<String, String> {
    match v.get(key) {
        Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.clone()),
        Some(Value::String(_)) if key == "name" => Err(t("plugins.manifest.emptyName")),
        Some(Value::String(_)) => Err(tr!("plugins.manifest.emptyEntry", field = key)),
        Some(_) => Err(tr!("plugins.manifest.notText", field = key)),
        None => Err(match key {
            "name" => t("plugins.manifest.noName"),
            "version" => t("plugins.manifest.noVersion"),
            _ => tr!("plugins.manifest.missing", field = key),
        }),
    }
}

pub fn unreadable(e: serde_json::Error) -> String {
    tr!("plugins.manifest.notJson", line = e.line(), column = e.column())
}

impl Manifest {
    pub fn parse(json: &str) -> Result<Manifest, String> {
        let v: Value = serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(unreadable)?;
        if !v.is_object() {
            return Err(t("plugins.manifest.notObject"));
        }
        let id = text(&v, "id")?;
        if !id_ok(&id) {
            return Err(tr!("plugins.manifest.notId", value = id));
        }
        // A package has no kind, every plugin of one runs in the sandbox.
        let kind =
            if v.get("kind").is_none() && v.get("format").is_some() { "package".to_owned() } else { text(&v, "kind")? };
        if kind != "package" && !KINDS.contains(&kind.as_str()) {
            return Err(tr!("plugins.manifest.notKind", value = kind));
        }
        if !v.get("grants").is_some_and(Value::is_array) {
            return Err(tr!("plugins.manifest.notList", field = "grants"));
        }
        let grants = tokens(&v, "grants")?;
        if let Some(g) = grants.iter().find(|g| !GRANTS.contains(&g.as_str())) {
            return Err(tr!("plugins.manifest.unknownGrant", value = g));
        }
        let enabled_by_default = match v.get("enabledByDefault") {
            None => true,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err(tr!("plugins.manifest.notBoolean", field = "enabledByDefault")),
        };
        let former_ids = tokens(&v, "formerIds")?;
        if former_ids.contains(&id) {
            return Err(t("plugins.manifest.formerIsCurrent"));
        }
        let hosts = strings(&v, "hosts")?;
        if let Some(h) = hosts.iter().find(|h| !host_ok(h)) {
            return Err(tr!("plugins.manifest.notHost", value = h));
        }
        let network = grants.iter().any(|g| g == "network");
        if network && hosts.is_empty() {
            return Err(t("plugins.manifest.networkNoHosts"));
        }
        if !network && !hosts.is_empty() {
            return Err(t("plugins.manifest.hostsNoNetwork"));
        }
        let feature_types = tokens(&v, "featureTypes")?;
        let (tools, mut faults) = super::offers::read(&v, &feature_types);
        let keys = super::own_keys::read(&v, &mut faults);
        Ok(Manifest {
            name: text(&v, "name")?,
            version: text(&v, "version")?,
            host_api: v.get("hostApi").and_then(Value::as_str).map(str::to_owned),
            summary: v.get("summary").and_then(Value::as_str).unwrap_or_default().to_owned(),
            enabled_by_default,
            grants,
            hosts,
            former_ids,
            feature_types,
            tools,
            keys,
            faults,
            shape_generators: strings(&v, "shapeGenerators")?,
            exporters: strings(&v, "exporters")?,
            geometry_wasm: v.get("geometryWasm").and_then(Value::as_str).map(str::to_owned),
            logic: v.get("logic").and_then(Value::as_str).map(str::to_owned),
            author: v.pointer("/author/name").and_then(Value::as_str).map(str::to_owned),
            homepage: v.get("homepage").and_then(Value::as_str).map(str::to_owned),
            translations: translations(v.get("translations")),
            kind,
            id,
        })
    }

    /// The name in `lang`, English when it has none.
    #[allow(dead_code, reason = "the interface language of fc2/prefs picks it")]
    pub fn name_in(&self, lang: &str) -> &str {
        self.translations.get(lang).and_then(|t| t.name.as_deref()).unwrap_or(&self.name)
    }
}
