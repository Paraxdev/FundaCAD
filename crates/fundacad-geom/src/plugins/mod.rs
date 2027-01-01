//! The plugin host. A bundle's geometry is a WebAssembly component (`wit/plugin.wit`), each call a fresh
//! instance under a time budget, a memory cap and WASI with no files, network or environment.

mod host;
mod kernel_api;
mod kernel_ext;

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use fundacad_engine::error_result;
use fundacad_protocol::{CancelToken, JobResult};
use serde_json::{json, Map, Value};

use crate::builder::{Ctx, FResult, Fail};

pub use crate::mesh::passes::FaceMesh;
pub use host::MeshData;
pub use kernel_ext::delaunay_2d as delaunay_planar;

pub const MANIFEST_WASM: &str = "geometryWasm";
pub const MANIFEST_TYPES: &str = "featureTypes";
pub const MANIFEST_EXPORTERS: &str = "exporters";
pub const MANIFEST_GENERATORS: &str = "shapeGenerators";

pub const FEATURE_BUDGET: Duration = Duration::from_secs(60);
pub const GENERATE_BUDGET: Duration = Duration::from_secs(180);
pub const EXPORT_BUDGET: Duration = Duration::from_secs(600);
pub const MESH_PASS_BUDGET: Duration = Duration::from_secs(60);
pub const MEMORY_LIMIT: usize = 1 << 30;

#[derive(PartialEq)]
struct Declared {
    id: String,
    dir: PathBuf,
    wasm: Option<String>,
    types: Vec<String>,
    exporters: Vec<String>,
    generators: Vec<String>,
    files_read: bool,
    official: bool,
    /// When it was installed, 0 without a record of it.
    installed: u64,
    /// Why it is not loaded when another plugin owns one of its names.
    clash: Option<String>,
    /// The manifest's and the component's size and time, so a bundle replaced
    /// on disk is read again and one left alone keeps its compiled component.
    stamp: Vec<(u64, Option<SystemTime>)>,
}

enum Loaded {
    NotYet,
    Ready(Arc<host::Component>),
    Broken(String),
}

struct Entry {
    declared: Declared,
    loaded: Loaded,
    identity: Option<String>,
}

#[derive(Default)]
struct Registry {
    entries: Vec<Entry>,
    discovered: bool,
    checked: Option<Instant>,
    /// The switch lists as they were at the last look.
    switches: Vec<(u64, Option<SystemTime>)>,
}

const RESCAN_EVERY: Duration = Duration::from_secs(1);
const RECORD: &str = "installed.json";
/// Written by src-tauri/src/plugins `write_disabled`, the ids switched off in the window.
const DISABLED: &str = "disabled_ids.json";
const LIST_TRIES: u32 = 10;

impl Registry {
    fn replace(&mut self, found: Vec<Declared>) {
        let mut old = std::mem::take(&mut self.entries);
        self.entries = found
            .into_iter()
            .map(|declared| {
                let (loaded, identity) =
                    old.iter().position(|e| e.declared == declared).map_or((Loaded::NotYet, None), |i| {
                        let e = old.swap_remove(i);
                        (e.loaded, e.identity)
                    });
                Entry { declared, loaded, identity }
            })
            .collect();
    }

    /// Reads the plugin directories again when the last look is stale, so a plugin installed while the
    /// engine runs is found without a restart.
    fn rescan(&mut self) {
        if !self.discovered || self.checked.is_some_and(|t| t.elapsed() < RESCAN_EVERY) {
            return;
        }
        self.checked = Some(Instant::now());
        self.switches = switch_stamps();
        let found = discover();
        let same = found.len() == self.entries.len() && found.iter().zip(&self.entries).all(|(a, b)| *a == b.declared);
        if !same {
            self.replace(found);
        }
    }
}

fn registry() -> MutexGuard<'static, Registry> {
    static REG: OnceLock<Mutex<Registry>> = OnceLock::new();
    REG.get_or_init(Mutex::default).lock().unwrap_or_else(|e| e.into_inner())
}

/// The registry, having looked for plugins installed or removed since.
fn current() -> MutexGuard<'static, Registry> {
    let mut reg = registry();
    reg.rescan();
    reg
}

/// Only server startup calls it: a bare `builder::rebuild` has no plugins, and a type nothing built in
/// owns is "unknown feature type". Idempotent.
pub fn load() {
    let mut reg = registry();
    if reg.discovered {
        return;
    }
    reg.discovered = true;
    reg.checked = Some(Instant::now());
    reg.switches = switch_stamps();
    let found = discover();
    reg.replace(found);
}

/// Drop everything loaded. Tests only.
pub fn reset_for_tests() {
    let mut reg = registry();
    reg.entries.clear();
    reg.discovered = false;
    reg.checked = None;
}

/// A directory plugins are read from. With `records`, a plugin counts only beside the app's consent record for it.
#[derive(Clone, Debug, PartialEq)]
pub struct PluginRoot {
    pub dir: PathBuf,
    pub records: bool,
}

fn checkout_plugins() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins")
}

/// Every root but a checkout's own plugins/, which has no records, needs them: the app's install dir is one.
pub fn plugin_root(dir: PathBuf) -> PluginRoot {
    PluginRoot { records: !same_dir(&dir, &checkout_plugins()), dir }
}

/// FUNDACAD_PLUGIN_DIR, then the app's shipped plugins, then a checkout's own plugins/. Set but empty, as the app's safe
/// mode sets it, means none.
pub fn plugin_roots() -> Vec<PluginRoot> {
    roots_from(
        std::env::var_os("FUNDACAD_PLUGIN_DIR"),
        std::env::var_os(SHIPPED_ENV),
        cfg!(debug_assertions).then(checkout_plugins),
    )
}

/// The plugins a `dev-plugins` app ships beside itself, which it names here. Like a checkout's, they hold only what
/// FundaCAD ships and need no records.
const SHIPPED_ENV: &str = "FUNDACAD_SHIPPED_PLUGIN_DIR";

fn roots_from(
    env: Option<std::ffi::OsString>,
    shipped: Option<std::ffi::OsString>,
    checkout: Option<PathBuf>,
) -> Vec<PluginRoot> {
    let mut out: Vec<PluginRoot> = Vec::new();
    match env {
        Some(dir) if dir.is_empty() => return out,
        Some(dir) => out.push(plugin_root(PathBuf::from(dir))),
        None => {}
    }
    for dir in shipped.filter(|d| !d.is_empty()).map(PathBuf::from).into_iter().chain(checkout) {
        if !out.iter().any(|p| same_dir(&p.dir, &dir)) {
            out.push(PluginRoot { dir, records: false });
        }
    }
    out.into_iter().filter(|r| r.dir.is_dir()).collect()
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

fn strings(man: &Value, key: &str) -> Vec<String> {
    man.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default()
}

fn file_stamp(path: &Path) -> (u64, Option<SystemTime>) {
    std::fs::metadata(path).map_or((0, None), |m| (m.len(), m.modified().ok()))
}

fn switch_stamps() -> Vec<(u64, Option<SystemTime>)> {
    plugin_roots().iter().filter(|r| r.records).map(|r| file_stamp(&r.dir.join(DISABLED))).collect()
}

/// The component inside the plugin dir that the manifest names, by the rule src-tauri's bundle.rs `safe_entry`
/// unpacks entries with, and still inside the dir once links are resolved. None when it would be anywhere else.
fn wasm_path(dir: &Path, rel: &str) -> Option<PathBuf> {
    let b = rel.as_bytes();
    if rel.is_empty() || rel.len() > 512 || rel.contains(['\\', '\0']) || b[0] == b'/' || b.get(1) == Some(&b':') {
        return None;
    }
    let mut path = dir.to_path_buf();
    for part in rel.split('/').filter(|p| !p.is_empty() && *p != ".") {
        let mut parts = Path::new(part).components();
        match (parts.next(), parts.next()) {
            (Some(std::path::Component::Normal(_)), None) => path.push(part),
            _ => return None,
        }
    }
    if path == dir {
        return None;
    }
    match (path.canonicalize(), dir.canonicalize()) {
        (Ok(real), Ok(base)) if !real.starts_with(&base) => None,
        _ => Some(path),
    }
}

fn outside(rel: &str) -> String {
    format!("its manifest names {rel:?} as its component, which is outside the installed copy, so it is not loaded")
}

fn discover() -> Vec<Declared> {
    discover_in(&plugin_roots())
}

/// The app's install record, src-tauri/src/plugins `Installed`. It covers the manifest when the grants the person agreed
/// to equal the ones asked for now, as sets.
fn consented(dir: &Path, man: &Value) -> bool {
    let Some(record) = std::fs::read(dir.join(RECORD)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    else {
        return false;
    };
    let Some(agreed) = record.pointer("/consented/grants").and_then(Value::as_array) else {
        return false;
    };
    let agreed: BTreeSet<&str> = agreed.iter().filter_map(Value::as_str).collect();
    let asked: BTreeSet<&str> =
        man.get("grants").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    agreed == asked
}

/// None when a list is missing or unreadable, which switches every plugin off: the window writes one at every start and
/// on every switch, renamed into place whole, so only a root an older version installed has none.
fn switched_off(roots: &[PluginRoot]) -> Option<BTreeSet<String>> {
    let mut off = BTreeSet::new();
    for root in roots.iter().filter(|r| r.records) {
        let bytes = read_list(&root.dir.join(DISABLED)).ok()?;
        off.extend(serde_json::from_slice::<Vec<String>>(&bytes).ok()?);
    }
    Some(off)
}

/// Windows refuses a read while another process holds the file unshared, which a scanner or a replace does for a moment.
fn read_list(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut tries = 0;
    loop {
        match std::fs::read(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound && tries < LIST_TRIES => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(25));
            }
            read => return read,
        }
    }
}

/// The ids discovery would register from these roots, official plugins first.
pub fn discovered_ids(roots: &[PluginRoot]) -> Vec<String> {
    discover_in(roots).into_iter().map(|d| d.id).collect()
}

fn discover_in(roots: &[PluginRoot]) -> Vec<Declared> {
    let mut out: Vec<Declared> = Vec::new();
    // From the app's root, and applied to every root, so a checkout's copy does not stand in for one switched off.
    let Some(off) = switched_off(roots) else {
        return out;
    };
    for root in roots {
        let Ok(rd) = std::fs::read_dir(&root.dir) else {
            continue;
        };
        let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs.into_iter().filter(|d| d.is_dir()) {
            // The app unpacks bundles nobody has agreed to yet into .inspect- and .staging- dirs of its root.
            if dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
                continue;
            }
            let Some(man) = read_manifest(&dir) else {
                continue;
            };
            if root.records && !consented(&dir, &man) {
                continue;
            }
            let id = man
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .unwrap_or_else(|| dir.file_name().unwrap_or_default().to_string_lossy().into_owned());
            // The window names an installed plugin by its directory, which a manifest's own id need not match.
            let named = dir.file_name().unwrap_or_default().to_string_lossy();
            // Case blind as in the app, since an update may spell its id in another case than the switch.
            let is_off = off.iter().any(|o| o.eq_ignore_ascii_case(&id) || o.eq_ignore_ascii_case(&named));
            if is_off || out.iter().any(|d| d.id.eq_ignore_ascii_case(&id)) {
                continue;
            }
            let (official, installed) = if root.records { recorded(&dir) } else { (true, 0) };
            let wasm = man.get(MANIFEST_WASM).and_then(Value::as_str).map(str::to_owned);
            let mut stamp = vec![file_stamp(&dir.join("manifest.json"))];
            if let Some(path) = wasm.as_deref().and_then(|rel| wasm_path(&dir, rel)) {
                stamp.push(file_stamp(&path));
            }
            out.push(Declared {
                wasm,
                stamp,
                types: strings(&man, MANIFEST_TYPES),
                exporters: strings(&man, MANIFEST_EXPORTERS),
                generators: strings(&man, MANIFEST_GENERATORS),
                files_read: strings(&man, "grants").iter().any(|g| g == "files.read"),
                // A checkout's plugins/ holds only the plugins FundaCAD ships.
                official,
                installed,
                clash: None,
                id,
                dir,
            });
        }
    }
    // A name stays with the plugin that was there first, whatever one installed later is called.
    out.sort_by_key(|d| (!d.official, d.installed));
    settle_owners(&mut out);
    out
}

/// None too for a manifest that does not read, which is said once, as every look at the disk comes by here.
fn read_manifest(dir: &Path) -> Option<Value> {
    static TOLD: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
    let path = dir.join("manifest.json");
    let bytes = std::fs::read(&path).ok()?;
    // Windows editors may save a byte order mark, which the app reads past too.
    match serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)) {
        Ok(man) => Some(man),
        Err(e) => {
            if TOLD.lock().unwrap_or_else(|e| e.into_inner()).insert(path.clone()) {
                eprintln!("[plugin-geometry] {} does not read, its plugin is left out: {e}", path.display());
            }
            None
        }
    }
}

/// Whether an installed plugin is by FundaCAD, and when it was installed.
fn recorded(dir: &Path) -> (bool, u64) {
    let record: Value =
        std::fs::read(dir.join(RECORD)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    (record["official"].as_bool().unwrap_or(false), record["installedAt"].as_u64().unwrap_or(0))
}

/// Each feature type, exporter and shape generator belongs to the first plugin in `found` that declares it, so a later
/// one declaring it too is not loaded. Mesh passes go to the first in this order that registers them.
fn settle_owners(found: &mut [Declared]) {
    let mut owners: HashMap<(&'static str, String), String> = HashMap::new();
    for d in found.iter_mut() {
        let names = [("feature type", &d.types), ("exporter", &d.exporters), ("shape generator", &d.generators)];
        let taken = names.iter().find_map(|(kind, list)| {
            list.iter().find_map(|n| {
                let owner = owners.get(&(*kind, n.clone()))?;
                Some(format!("its {kind} {n:?} is already provided by the {owner:?} plugin"))
            })
        });
        if taken.is_none() {
            for (kind, list) in names {
                for n in list {
                    owners.insert((kind, n.clone()), d.id.clone());
                }
            }
        }
        d.clash = taken;
    }
}

#[derive(Clone, Copy)]
enum Claim {
    Feature,
    Exporter,
    Generator,
}

fn declares(d: &Declared, claim: Claim, name: &str) -> bool {
    let list = match claim {
        Claim::Feature => &d.types,
        Claim::Exporter => &d.exporters,
        Claim::Generator => &d.generators,
    };
    list.iter().any(|t| t == name)
}

/// The loaded component that claims `name`, or why there is none.
fn component_for(reg: &mut Registry, claim: Claim, name: &str) -> Result<usize, Missing> {
    let Some(i) = reg.entries.iter().position(|e| declares(&e.declared, claim, name)) else {
        return Err(Missing::Unknown);
    };
    let entry = &mut reg.entries[i];
    if matches!(entry.loaded, Loaded::NotYet) {
        entry.loaded = compile(&entry.declared);
    }
    match &entry.loaded {
        Loaded::Ready(c) => {
            let claimed = match claim {
                Claim::Feature => c.registration.features.iter().any(|t| t == name),
                Claim::Exporter => c.registration.exporters.iter().any(|t| t == name),
                Claim::Generator => c.registration.shape_generators.iter().any(|t| t == name),
            };
            if claimed {
                Ok(i)
            } else {
                Err(Missing::NotRegistered(entry.declared.id.clone()))
            }
        }
        Loaded::Broken(why) => Err(Missing::Broken(entry.declared.id.clone(), why.clone())),
        Loaded::NotYet => Err(Missing::Unknown),
    }
}

/// `component_for`, looking at the disk again first when it fails, so a plugin
/// installed or repaired a moment ago is not refused for the rescan interval.
fn lookup(reg: &mut Registry, claim: Claim, name: &str) -> Result<usize, Missing> {
    match component_for(reg, claim, name) {
        Err(_) if reg.discovered => {
            reg.checked = None;
            reg.rescan();
            component_for(reg, claim, name)
        }
        found => found,
    }
}

enum Missing {
    Unknown,
    Broken(String, String),
    NotRegistered(String),
}

/// Why a bundle made for the Python engine will not run here. The app offers
/// such a bundle as an update whatever its version (src/plugins/updates.ts).
pub const NO_COMPONENT: &str = "the installed copy was made for the previous engine and has no component for FundaCAD 1.0, updating the plugin in Preferences, Plugins fixes it";

fn compile(d: &Declared) -> Loaded {
    if let Some(why) = &d.clash {
        return Loaded::Broken(why.clone());
    }
    let Some(rel) = &d.wasm else {
        return Loaded::Broken(NO_COMPONENT.into());
    };
    let Some(path) = wasm_path(&d.dir, rel) else {
        return Loaded::Broken(outside(rel));
    };
    if !path.is_file() {
        return Loaded::Broken(format!(
            "its manifest names {rel:?}, which is not in the installed copy, updating the plugin in Preferences, Plugins fixes it"
        ));
    }
    let started = Instant::now();
    match host::Component::load(&path, d.files_read) {
        Ok(c) => {
            let undeclared: Vec<&String> = c
                .registration
                .features
                .iter()
                .filter(|t| !d.types.contains(t))
                .chain(c.registration.exporters.iter().filter(|t| !d.exporters.contains(t)))
                .chain(c.registration.shape_generators.iter().filter(|t| !d.generators.contains(t)))
                .collect();
            if let Some(first) = undeclared.first() {
                return Loaded::Broken(format!("it registers {first:?}, which its manifest does not declare"));
            }
            eprintln!("[plugin-geometry] {}: loaded {} in {} ms", d.id, path.display(), started.elapsed().as_millis());
            Loaded::Ready(Arc::new(c))
        }
        Err(e) => {
            eprintln!("[plugin-geometry] {}: geometry did not load: {e}", d.id);
            Loaded::Broken(e)
        }
    }
}

/// For a feature type, a shape generator or an exporter. A plugin on disk that declares the name owns
/// it whether or not its component loads, so the sentence names the plugin.
fn missing(claim: Claim, name: &str, m: Missing) -> String {
    let subject = match claim {
        Claim::Feature => "this".to_owned(),
        Claim::Generator => format!("the shape {}", host::py_repr(name)),
        Claim::Exporter => format!("the {} export", host::py_repr(name)),
    };
    let why = match m {
        Missing::Unknown => {
            return match claim {
                Claim::Feature => format!("unknown feature type: {name}"),
                Claim::Generator => format!("no plugin that is running offers the shape {}", host::py_repr(name)),
                Claim::Exporter => format!("no installed plugin provides the {} export", host::py_repr(name)),
            }
        }
        Missing::Broken(owner, why) => (owner, why),
        Missing::NotRegistered(owner) => (owner, "its component does not register it".to_owned()),
    };
    format!("{subject} needs the \"{}\" plugin, which is installed but would not load: {}", why.0, why.1)
}

/// Whether a plugin on disk declares the feature type, running or not: exactly
/// when `run_feature` would answer `Some`.
pub fn declares_feature(type_name: &str) -> bool {
    let mut reg = current();
    match lookup(&mut reg, Claim::Feature, type_name) {
        Ok(i) => matches!(reg.entries[i].loaded, Loaded::Ready(_)),
        Err(Missing::Unknown) => false,
        Err(_) => true,
    }
}

/// The feature type's plugin handler, run against `ctx`. `None` when no
/// plugin on disk declares the type.
pub fn run_feature(ctx: &mut Ctx, type_name: &str, raw: &Value, cancel: Option<CancelToken>) -> Option<FResult> {
    let mut reg = current();
    let i = match lookup(&mut reg, Claim::Feature, type_name) {
        Ok(i) => i,
        Err(Missing::Unknown) => return None,
        Err(m) => return Some(Err(Fail::msg(missing(Claim::Feature, type_name, m)))),
    };
    let Loaded::Ready(c) = &reg.entries[i].loaded else {
        return None;
    };
    Some(c.run_feature(ctx, type_name, raw, cancel).map_err(|(message, code)| Fail::Value { message, code }))
}

pub fn generate_shape_result(req: &Map<String, Value>, cancel: Option<CancelToken>) -> JobResult {
    match generate_shape(req, cancel) {
        Ok(m) => JobResult::Json(m),
        Err(e) => error_result(&e),
    }
}

fn generate_shape(req: &Map<String, Value>, cancel: Option<CancelToken>) -> Result<Map<String, Value>, String> {
    let name = req.get("generator").and_then(Value::as_str).unwrap_or("");
    let output = req.get("output").and_then(Value::as_str).unwrap_or("mesh");
    let params = req.get("params").filter(|p| !p.is_null()).cloned().unwrap_or(json!({}));
    let placement = req.get("placement").filter(|p| !p.is_null());
    let mut reg = current();
    let i = lookup(&mut reg, Claim::Generator, name).map_err(|m| missing(Claim::Generator, name, m))?;
    if output != "mesh" && output != "store" {
        return Err(format!("unknown output {}, expected mesh or store", host::py_repr(output)));
    }
    let Loaded::Ready(c) = &reg.entries[i].loaded else {
        return Err(format!("no plugin that is running offers the shape {}", host::py_repr(name)));
    };
    let mut shape = c.generate_shape(name, &params, cancel)?;
    drop(reg);
    if let Some(p) = placement {
        shape = kernel_api::place_json(&shape, p)?;
    }
    kernel_api::generated_reply(&shape, output)
}

pub fn export_with_result(
    req: &Map<String, Value>,
    watch: &dyn crate::builder::Watch,
    cancel: Option<CancelToken>,
) -> JobResult {
    match kernel_api::export_with(req, watch, cancel) {
        Ok(m) => JobResult::Json(m),
        Err(e) => error_result(&e),
    }
}

fn exporter_call(
    exporter: &str,
    bodies: Vec<host::ExportMesh>,
    options: &Value,
    path: &Path,
    cancel: Option<CancelToken>,
) -> Result<Option<Value>, String> {
    let mut reg = current();
    let i = lookup(&mut reg, Claim::Exporter, exporter).map_err(|m| missing(Claim::Exporter, exporter, m))?;
    let Loaded::Ready(c) = &reg.entries[i].loaded else {
        return Err(format!("no installed plugin provides the {} export", host::py_repr(exporter)));
    };
    c.write_export(exporter, bodies, options, path, cancel).map_err(|e| format!("{exporter}: {e}"))
}

/// Whether an exporter is declared by any plugin on disk, before the rebuild.
fn exporter_declared(exporter: &str) -> Result<(), String> {
    let mut reg = current();
    lookup(&mut reg, Claim::Exporter, exporter).map(|_| ()).map_err(|m| missing(Claim::Exporter, exporter, m))
}

/// A bundle's identity for the rebuild caches: its manifest and component
/// bytes hashed, remembered until the files' stamp changes.
fn identity(entry: &mut Entry) -> String {
    if let Some(id) = &entry.identity {
        return id.clone();
    }
    let d = &entry.declared;
    let manifest = std::fs::read(d.dir.join("manifest.json")).unwrap_or_default();
    let wasm = d.wasm.as_deref().and_then(|rel| std::fs::read(wasm_path(&d.dir, rel)?).ok()).unwrap_or_default();
    let id = crate::cache::keys::hash_hex(&[d.id.as_bytes(), b"\0", &manifest, b"\0", &wasm]);
    entry.identity = Some(id.clone());
    id
}

/// Each declared feature type to its bundle's identity, so a cached build of a plugin feature is keyed
/// on the code that made it. A switch in the window rebuilds at once, so it is not left for the rescan interval.
pub fn feature_identities() -> HashMap<String, String> {
    let mut reg = registry();
    if reg.discovered && reg.switches != switch_stamps() {
        reg.checked = None;
    }
    reg.rescan();
    let mut out = HashMap::new();
    for e in reg.entries.iter_mut() {
        if e.declared.types.is_empty() || e.declared.clash.is_some() {
            continue;
        }
        let id = identity(e);
        for t in &e.declared.types {
            out.entry(t.clone()).or_insert_with(|| id.clone());
        }
    }
    out
}

/// Every pass on a body with its code version and bundle identity, `None` when it has none. A pass
/// whose plugin is not loaded keys as -1.
pub fn pass_cache_key(specs: &[Value]) -> Option<String> {
    if specs.is_empty() {
        return None;
    }
    let mut versions: std::collections::BTreeMap<String, Value> = std::collections::BTreeMap::new();
    let mut reg = current();
    for spec in specs {
        let name = spec.get("pass").and_then(Value::as_str).unwrap_or("").to_owned();
        let v = pass_owner(&mut reg, &name)
            .and_then(|i| {
                let Loaded::Ready(c) = &reg.entries[i].loaded else {
                    return None;
                };
                let version = c.registration.mesh_passes.iter().find(|p| p.name == name)?.code_version;
                Some(json!([version, identity(&mut reg.entries[i])]))
            })
            .unwrap_or(json!(-1));
        versions.insert(name, v);
    }
    Some(format!("{}:{}", json!(versions), Value::Array(specs.to_vec())))
}

fn pass_owner(reg: &mut Registry, pass: &str) -> Option<usize> {
    for i in 0..reg.entries.len() {
        if matches!(reg.entries[i].loaded, Loaded::NotYet) && reg.entries[i].declared.wasm.is_some() {
            let loaded = compile(&reg.entries[i].declared);
            reg.entries[i].loaded = loaded;
        }
        if let Loaded::Ready(c) = &reg.entries[i].loaded {
            if c.registration.mesh_passes.iter().any(|p| p.name == pass) {
                return Some(i);
            }
        }
    }
    None
}

/// One face a mesh pass claimed: the spec that claimed it and the pass's tag.
#[derive(Clone)]
pub struct PassClaim {
    pub spec: Value,
    pub tag: String,
}

/// A mesh pass that could not texture a face it claimed, for the feature's
/// error notice. The face is meshed plainly instead.
#[derive(Clone, Debug, PartialEq)]
pub struct PassFailure {
    pub feature_id: Option<String>,
    pub message: String,
}

impl PassFailure {
    fn of(spec: &Value, message: String) -> PassFailure {
        PassFailure { feature_id: spec.get("feature_id").and_then(Value::as_str).map(str::to_owned), message }
    }
}

/// Face index in `faces` order to its claim, and the specs that failed to resolve. A later spec wins a
/// face an earlier one also claimed, in timeline order whichever plugins they come from.
pub fn claim_faces(
    shape: &opencascade::primitives::Shape,
    faces: &[opencascade::primitives::Shape],
    specs: &[Value],
    cancel: Option<&CancelToken>,
) -> (HashMap<usize, PassClaim>, Vec<PassFailure>) {
    let mut out = HashMap::new();
    let mut failed = Vec::new();
    let mut reg = current();
    for spec in specs {
        let name = spec.get("pass").and_then(Value::as_str).unwrap_or("");
        let Some(i) = pass_owner(&mut reg, name) else {
            continue;
        };
        let Loaded::Ready(c) = &reg.entries[i].loaded else {
            continue;
        };
        match c.resolve_pass(name, shape, spec, cancel.cloned()) {
            Ok(hits) => {
                for (hit, tag) in hits {
                    if let Some(k) = faces.iter().position(|f| kernel_api::is_same(f, &hit)) {
                        out.insert(k, PassClaim { spec: spec.clone(), tag });
                    }
                }
            }
            Err(_) if cancel.is_some_and(CancelToken::is_cancelled) => break,
            Err(e) => {
                eprintln!("[plugin-geometry] resolving {name:?} failed: {e}");
                failed.push(PassFailure::of(spec, e));
            }
        }
    }
    (out, failed)
}

/// Or why it could not be, leaving the face as the kernel meshed it, None when `cancel` stopped it. The face
/// must be freshly meshed, as the pass reads its stored triangulation.
pub fn displace_face(
    face: &opencascade::primitives::Shape,
    claim: &PassClaim,
    density_cap: u32,
    split_creases: bool,
    cancel: Option<&CancelToken>,
) -> Result<FaceMesh, Option<PassFailure>> {
    let name = claim.spec.get("pass").and_then(Value::as_str).unwrap_or("");
    let fail = |e: String| {
        eprintln!("[{name}] a face fell back to flat: {e}");
        PassFailure::of(&claim.spec, e)
    };
    // Out of the lock, so the faces of a body displace on several threads.
    let c = {
        let mut reg = registry();
        let loaded = pass_owner(&mut reg, name).and_then(|i| match &reg.entries[i].loaded {
            Loaded::Ready(c) => Some(c.clone()),
            _ => None,
        });
        loaded.ok_or_else(|| Some(fail(format!("no loaded plugin serves the {name:?} mesh pass"))))?
    };
    c.displace(name, face, &claim.spec, &claim.tag, density_cap, split_creases, cancel.cloned())
        .map(|m| FaceMesh { positions: m.positions, indices: m.indices, normals: m.normals })
        .map_err(|e| (!cancel.is_some_and(CancelToken::is_cancelled)).then(|| fail(e)))
}

#[cfg(test)]
mod tests;
