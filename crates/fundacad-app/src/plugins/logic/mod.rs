//! The host of a package's logic.wasm, world `fundacad:app@1` (wit/app.wit): one instance while the plugin is on,
//! every call under a time budget and a memory cap, every document call checked against the grants agreed to at
//! install. WASI gives it no files, network or environment.

#[cfg(test)]
#[path = "logic_tests.rs"]
pub(crate) mod tests;

mod clock;

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::thread::Thread;
use std::time::{Duration, Instant};

use wasmtime::component::{Component, HasSelf, Linker, ResourceTable};
use wasmtime::{Config, Engine, ResourceLimiter, Store, StoreLimits, StoreLimitsBuilder, UpdateDeadline};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

pub use clock::Clock;

mod wit {
    wasmtime::component::bindgen!({ world: "app", path: "wit" });
}

use crate::plugins::calls::{export, net, programs, Call, What};
use crate::plugins::ledger::{self, lock, Word};

pub use wit::fundacad::app::types::{Event, Failure, Reply, UiEvent};
use wit::App as World;

pub const EVENT_BUDGET: Duration = Duration::from_millis(50);
/// A pointer event on the view, half a frame at 60 Hz.
pub const VIEW_BUDGET: Duration = Duration::from_millis(8);
/// A call this many budgets long is stopped, one past its budget only warns.
const HARD_FACTOR: u32 = 10;
/// Budgets count the time the plugin's thread ran. A call is stopped after this long whatever it ran.
const WALL_LIMIT: Duration = Duration::from_secs(2);
/// Overruns in a row before the plugin is unloaded.
pub const MAX_OVERRUNS: u32 = 3;
/// What nobody at the window started, timers and replies and the renders after them, may keep its thread this long out
/// of the last [`BUSY_WINDOW`], half of it. Each call may be within its budget and the window still stand still.
const BUSY_LIMIT: Duration = Duration::from_millis(2500);
const BUSY_WINDOW: Duration = Duration::from_secs(5);
pub const MEMORY_LIMIT: usize = 256 << 20;
const MAX_ASSET: u64 = 64 << 20;
const MAX_SETTINGS: usize = 256;
const MAX_SETTING_BYTES: usize = 64 << 10;
pub const MAX_SETTINGS_TOTAL: usize = 1 << 20;
/// Settings changed in a call reach the disk at most this often, and when the plugin stops.
pub const SAVE_EVERY: Duration = Duration::from_secs(5);
pub const MAX_COMMANDS: usize = 64;
pub const MAX_TIMERS: usize = 16;
/// Entries of each kind one call may leave in the outbox, and the longest text of one entry.
pub const MAX_OUT: usize = 64;
pub const MAX_TEXT: usize = 4096;
pub const MIN_TIMER_MS: u32 = 16;
pub const MAX_SHAPE_PARAMS: usize = 64 << 10;
const MAX_PLACEMENT: usize = 1024;
const MAX_LABEL: usize = 256;
/// Shapes one call may ask for, each a round trip to the engine.
pub const MAX_INSERTS: usize = 8;
pub const MAX_MENUS: usize = 8;
/// Outlines, writes to the document and files one call may ask for.
pub const MAX_ASKED: usize = 4;
pub const MAX_DOC_DATA: usize = 1 << 20;
pub const MAX_FILE: usize = 64 << 20;
/// Bytes of replies kept for the plugin to take, the oldest dropped first.
const MAX_KEPT: usize = 2 * net::MAX_ANSWER;
const MAX_CANCELS: usize = 16;

/// What the plugin may read of the open document. The app's side answers from the document as it stands.
pub trait Broker: Send {
    fn doc_read(&mut self) -> Result<String, String>;
    fn param_get(&mut self, name: &str) -> Result<String, String>;
    fn selection_get(&mut self) -> Result<String, String>;
    fn selection_placement(&mut self) -> Result<Option<String>, String> {
        Ok(None)
    }
    fn doc_info(&mut self) -> Result<String, String> {
        Err("no document is open".into())
    }
    /// The JSON plugin `id` keeps in the document.
    fn doc_data(&mut self, _id: &str) -> Result<Option<String>, String> {
        Ok(None)
    }
    /// The feature type of the tool running in the view, None inside when none runs, None when this broker cannot
    /// tell.
    fn tool(&mut self) -> Option<Option<String>> {
        None
    }
}

/// No document open.
#[cfg(test)]
pub struct NoDocument;

#[cfg(test)]
impl Broker for NoDocument {
    fn doc_read(&mut self) -> Result<String, String> {
        Err("no document is open".into())
    }
    fn param_get(&mut self, _: &str) -> Result<String, String> {
        Err("no document is open".into())
    }
    fn selection_get(&mut self) -> Result<String, String> {
        Ok("[]".into())
    }
}

/// What a call asked of the app, applied by the app after the call returns.
#[derive(Debug, Default, PartialEq)]
pub struct Outbox {
    pub commands: Vec<(String, String)>,
    pub invalidated: BTreeSet<String>,
    pub notes: Vec<Note>,
    pub logs: Vec<String>,
    pub tools: Vec<String>,
    pub param_sets: Vec<(String, String)>,
    pub timers: Vec<(u64, u32)>,
    /// The last panel.open or panel.close of the call that counts: the surface, and whether it opens.
    pub panel: Option<(String, bool)>,
    pub inserts: Vec<Insert>,
    /// Body menu rows asked for: the id its event carries, and its label key.
    pub menus: Vec<(String, String)>,
    /// Whether the plugin asked to move the bodies its shape inserts made.
    pub mover: bool,
    /// Feature types whose tool hands the plugin the view, and whether it sees hovering.
    pub views: Vec<(String, bool)>,
    /// A down event's press is the plugin's.
    pub claim: bool,
    pub overlay: Option<crate::plugins::view_hook::Overlay>,
    pub tool_edit: Option<serde_json::Map<String, serde_json::Value>>,
    /// The value popup asked for, None inside to close it.
    pub popup: Option<Option<crate::plugins::view_hook::Popup>>,
    /// bodyOutline requests, by the id their reply carries.
    pub outlines: Vec<(u64, serde_json::Map<String, serde_json::Value>)>,
    /// What the document keeps for the plugin from now on, and the undo step's label key.
    pub data: Option<(Option<serde_json::Value>, String)>,
    /// The last sheet.open or sheet.close of the call that counts, as `panel`.
    pub sheet: Option<(String, bool)>,
    pub saves: Vec<Save>,
    /// What leaves the app, by the person's word.
    pub calls: Vec<Call>,
    pub cancels: Vec<u64>,
}

/// A file.save the app asks the person about once the call returns.
#[derive(Debug, PartialEq)]
pub struct Save {
    pub request: u64,
    pub name: String,
    pub bytes: Vec<u8>,
}

/// A file name to offer in the save dialog: one segment with an extension, nothing the system reads as a path.
pub fn file_name_ok(name: &str) -> bool {
    name.len() <= 200
        && !name.starts_with('.')
        && !name.ends_with(['.', ' '])
        && name.split_once('.').is_some_and(|(stem, _)| !stem.trim().is_empty() && !device_name(name))
        && !name.chars().any(|c| c.is_control() || r#"/\:*?"<>|"#.contains(c))
}

/// A notify: the message key, the values its {name} places take, and whether it reports a failure.
#[derive(Debug, Default, PartialEq)]
pub struct Note {
    pub key: String,
    pub args: Vec<(String, String)>,
    pub error: bool,
}

pub const MAX_NOTE_ARGS: usize = 8;

/// A shape.insert the app runs once the call returns.
#[derive(Debug, PartialEq)]
pub struct Insert {
    pub request: u64,
    pub generator: String,
    pub params: serde_json::Value,
    pub placement: Option<serde_json::Value>,
    pub label: String,
    /// The feature a shape.replace swaps the solid of, None for a new one.
    pub replaces: Option<String>,
}

/// A panel's surface name: plain, short, and not the settings section.
pub fn surface_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s != "settings"
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.'))
}

pub struct Setup {
    pub id: String,
    pub grants: BTreeSet<String>,
    /// The package's assets folder, read only.
    pub assets: Option<PathBuf>,
    /// `<config>/plugin-data/<Id>/settings.json`, None keeps settings in memory.
    pub settings: Option<PathBuf>,
    pub broker: Box<dyn Broker>,
    /// The manifest's shapeGenerators, the only ones shape.insert runs.
    pub generators: BTreeSet<String>,
    /// The manifest's hosts, the only ones a request over https reaches.
    pub hosts: Vec<String>,
    pub ledger: ledger::Shared,
}

/// StoreLimits caps each memory, this also caps the sum of all of them.
struct Limits {
    each: StoreLimits,
    memory: usize,
}

impl ResourceLimiter for Limits {
    fn memory_growing(&mut self, current: usize, desired: usize, maximum: Option<usize>) -> wasmtime::Result<bool> {
        let total = self.memory.saturating_sub(current).saturating_add(desired);
        if total > MEMORY_LIMIT {
            return Err(wasmtime::Error::msg(format!("the plugin asked for more than {} MB", MEMORY_LIMIT >> 20)));
        }
        let ok = self.each.memory_growing(current, desired, maximum)?;
        if ok {
            self.memory = total;
        }
        Ok(ok)
    }
    fn table_growing(&mut self, current: usize, desired: usize, maximum: Option<usize>) -> wasmtime::Result<bool> {
        self.each.table_growing(current, desired, maximum)
    }
    fn instances(&self) -> usize {
        self.each.instances()
    }
    fn tables(&self) -> usize {
        self.each.tables()
    }
    fn memories(&self) -> usize {
        self.each.memories()
    }
}

pub struct State {
    wasi: WasiCtx,
    table: ResourceTable,
    limits: Limits,
    clock: Clock,
    budget: Duration,
    #[cfg(test)]
    pretend: Option<Duration>,
    setup: Setup,
    settings: BTreeMap<String, String>,
    settings_bytes: usize,
    settings_dirty: bool,
    saved_at: Option<Instant>,
    /// The old value of each setting touched by this call.
    undo: BTreeMap<String, Option<String>>,
    /// The keys this call forgets once it returns.
    forget: Vec<String>,
    commands: BTreeSet<String>,
    next_timer: u64,
    next_request: u64,
    out: Outbox,
    /// Feature types whose tool hands the plugin the view.
    view_types: BTreeSet<String>,
    /// Inside a view event, where the plugin's tool runs by the event's own word.
    in_view: bool,
    /// What came with replies, until the plugin takes it.
    kept: BTreeMap<u64, Vec<u8>>,
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView { ctx: &mut self.wasi, table: &mut self.table }
    }
}

fn refused(grant: &str) -> Failure {
    Failure::Refused(grant.to_owned())
}

impl State {
    fn has(&self, grant: &str) -> bool {
        self.setup.grants.contains(grant)
    }

    /// A tool edit or popup from outside a view event lands only while one of the plugin's tools runs.
    fn tool_runs(&mut self) -> Result<(), Failure> {
        if self.in_view {
            return Ok(());
        }
        match self.setup.broker.tool() {
            Some(Some(ty)) if self.view_types.contains(&ty) => Ok(()),
            None => Ok(()),
            _ => Err(Failure::Failed("none of the plugin's tools is running".into())),
        }
    }

    /// Keeps the settings and forgets the keys the call asked for, or undoes both when it was stopped halfway.
    fn settle(&mut self, commit: bool, bytes_before: usize) {
        let undo = std::mem::take(&mut self.undo);
        let forget = std::mem::take(&mut self.forget);
        if !commit {
            self.settings_bytes = bytes_before;
            for (key, was) in undo {
                match was {
                    Some(v) => self.settings.insert(key, v),
                    None => self.settings.remove(&key),
                };
            }
            return;
        }
        self.settings_dirty |= !undo.is_empty();
        for name in forget {
            lock(&self.setup.ledger).keep_key(&name, None);
            let id = self.setup.id.clone();
            // The keychain may wait for the person, which a call must not.
            std::thread::spawn(move || {
                if let Err(e) = crate::plugins::onshape::keystore::erase(&id, &name) {
                    log::warn!("plugin {id}: its key {name} stays in the keychain: {e}");
                }
            });
        }
    }

    fn save_settings(&mut self) {
        self.settings_dirty = false;
        self.saved_at = Some(Instant::now());
        let Some(path) = &self.setup.settings else { return };
        if let Err(e) = write_settings(path, &self.settings) {
            log::warn!("plugin {}: its settings were not saved: {e}", self.setup.id);
        }
    }
}

fn write_settings(path: &std::path::Path, settings: &BTreeMap<String, String>) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let text = serde_json::to_string_pretty(settings).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// The saved settings, empty when there are none. A file that does not read is kept as settings.json.bad.
fn read_settings(path: Option<&std::path::Path>, id: &str) -> BTreeMap<String, String> {
    let Some(path) = path else { return BTreeMap::new() };
    let Ok(bytes) = std::fs::read(path) else { return BTreeMap::new() };
    let read = serde_json::from_slice::<BTreeMap<String, String>>(&bytes).ok().filter(|m| {
        m.len() <= MAX_SETTINGS && m.iter().map(|(k, v)| k.len() + v.len()).sum::<usize>() <= MAX_SETTINGS_TOTAL
    });
    read.unwrap_or_else(|| {
        let bad = path.with_extension("json.bad");
        log::warn!("plugin {id}: its settings do not read, kept as {}", bad.display());
        if let Err(e) = std::fs::rename(path, &bad) {
            log::warn!("plugin {id}: {e}");
        }
        BTreeMap::new()
    })
}

fn clip(mut s: String) -> String {
    if s.len() > MAX_TEXT {
        let mut end = MAX_TEXT;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s.truncate(end);
    }
    s
}

/// A plain relative name under assets/: segments of letters, digits, `.`, `_` and `-`, none starting with a dot and
/// none a Windows device name.
pub fn asset_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name.split('/').all(|s| {
            !s.is_empty()
                && !s.starts_with('.')
                && !device_name(s)
                && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        })
}

fn device_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(stem.as_str(), "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
        || (stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.as_bytes()[3].is_ascii_digit())
}

/// A command id the plugin names: lowercase letters, digits, `.` and `-`.
pub fn command_id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '-'))
}

impl wit::fundacad::app::types::Host for State {}

impl wit::fundacad::app::host::Host for State {
    fn log(&mut self, message: String) {
        if self.out.logs.len() < MAX_OUT {
            let message = clip(message);
            log::info!("plugin {}: {message}", self.setup.id);
            self.out.logs.push(message);
        }
    }

    fn invalidate(&mut self, surface: String) {
        if surface.len() <= 64 && self.out.invalidated.len() < MAX_OUT {
            self.out.invalidated.insert(surface);
        }
    }

    fn notify(&mut self, message: String) {
        self.notify_with(message, Vec::new(), wit::fundacad::app::host::NoteTone::Info);
    }

    fn notify_with(&mut self, message: String, args: Vec<(String, String)>, tone: wit::fundacad::app::host::NoteTone) {
        if self.out.notes.len() < MAX_OUT {
            let args = args.into_iter().take(MAX_NOTE_ARGS).map(|(k, v)| (clip(k), clip(v))).collect();
            let error = matches!(tone, wit::fundacad::app::host::NoteTone::Error);
            self.out.notes.push(Note { key: clip(message), args, error });
        }
    }

    fn command_register(&mut self, id: String, label: String) -> Result<(), Failure> {
        if !command_id_ok(&id) {
            return Err(Failure::Failed(format!("`{id}` is not a command id")));
        }
        if !self.commands.contains(&id) && self.commands.len() >= MAX_COMMANDS {
            return Err(Failure::Failed(format!("a plugin registers at most {MAX_COMMANDS} commands")));
        }
        self.commands.insert(id.clone());
        self.out.commands.retain(|(c, _)| *c != id);
        self.out.commands.push((id, clip(label)));
        Ok(())
    }

    fn tool_start(&mut self, feature_type: String) -> Result<(), Failure> {
        if feature_type == crate::tools::thread::standard::COMMAND
            && super::manifest::same_id(&self.setup.id, "FundaCAD.Screws")
        {
            for grant in ["document.read", "document.write"] {
                if !self.has(grant) {
                    return Err(refused(grant));
                }
            }
        }
        if feature_type.len() > 64 || self.out.tools.len() >= MAX_OUT {
            return Err(Failure::Failed("too many or too long tool requests in one call".into()));
        }
        self.out.tools.push(feature_type);
        Ok(())
    }

    fn settings_get(&mut self, key: String) -> Option<String> {
        self.settings.get(&key).cloned()
    }

    fn settings_set(&mut self, key: String, value: String) -> Result<(), Failure> {
        if key.len() + value.len() > MAX_SETTING_BYTES {
            return Err(Failure::Failed("the setting is larger than 64 KB".into()));
        }
        if serde_json::from_str::<serde_json::Value>(&value).is_err() {
            return Err(Failure::Failed("a setting's value is JSON".into()));
        }
        if !self.settings.contains_key(&key) && self.settings.len() >= MAX_SETTINGS {
            return Err(Failure::Failed(format!("a plugin keeps at most {MAX_SETTINGS} settings")));
        }
        let old = self.settings.get(&key).map_or(0, |v| key.len() + v.len());
        let total = self.settings_bytes - old + key.len() + value.len();
        if total > MAX_SETTINGS_TOTAL {
            return Err(Failure::Failed("a plugin keeps at most 1 MB of settings".into()));
        }
        self.settings_bytes = total;
        let was = self.settings.insert(key.clone(), value);
        self.undo.entry(key).or_insert(was);
        Ok(())
    }

    fn assets_read(&mut self, name: String) -> Result<Vec<u8>, Failure> {
        if !asset_name_ok(&name) {
            return Err(Failure::Failed(format!("`{name}` is not an asset name")));
        }
        let Some(dir) = &self.setup.assets else {
            return Err(Failure::Failed("the package has no assets".into()));
        };
        let missing = || Failure::Failed(format!("no asset `{name}`"));
        let root = dir.canonicalize().map_err(|_| missing())?;
        let path = dir.join(&name).canonicalize().map_err(|_| missing())?;
        if !path.starts_with(&root) {
            return Err(missing());
        }
        let meta = std::fs::metadata(&path).map_err(|_| missing())?;
        if !meta.is_file() || meta.len() > MAX_ASSET {
            return Err(Failure::Failed(format!("no asset `{name}`")));
        }
        std::fs::read(&path).map_err(|e| Failure::Failed(e.to_string()))
    }

    fn doc_read(&mut self) -> Result<String, Failure> {
        if !self.has("document.read") {
            return Err(refused("document.read"));
        }
        self.setup.broker.doc_read().map_err(Failure::Failed)
    }

    fn param_get(&mut self, name: String) -> Result<String, Failure> {
        if !self.has("document.read") {
            return Err(refused("document.read"));
        }
        self.setup.broker.param_get(&name).map_err(Failure::Failed)
    }

    fn selection_get(&mut self) -> Result<String, Failure> {
        if !self.has("document.read") {
            return Err(refused("document.read"));
        }
        self.setup.broker.selection_get().map_err(Failure::Failed)
    }

    fn selection_placement(&mut self) -> Result<Option<String>, Failure> {
        if !self.has("document.read") {
            return Err(refused("document.read"));
        }
        self.setup.broker.selection_placement().map_err(Failure::Failed)
    }

    fn menu_register(&mut self, id: String, label: String) -> Result<(), Failure> {
        if !self.has("document.read") {
            return Err(refused("document.read"));
        }
        if !command_id_ok(&id) {
            return Err(Failure::Failed(format!("`{}` is not a menu id", clip(id))));
        }
        if label.len() > MAX_LABEL {
            return Err(Failure::Failed(format!("the label is longer than {MAX_LABEL} bytes")));
        }
        if self.out.menus.len() >= MAX_MENUS {
            return Err(Failure::Failed(format!("a call registers at most {MAX_MENUS} menu rows")));
        }
        self.out.menus.push((id, label));
        Ok(())
    }

    fn param_set(&mut self, name: String, value: String) -> Result<(), Failure> {
        if !self.has("document.write") {
            return Err(refused("document.write"));
        }
        if name.len() > MAX_TEXT || value.len() > MAX_SETTING_BYTES || self.out.param_sets.len() >= MAX_OUT {
            return Err(Failure::Failed("too many or too long parameter writes in one call".into()));
        }
        self.out.param_sets.push((name, value));
        Ok(())
    }

    fn panel_open(&mut self, surface: String) -> Result<(), Failure> {
        if !surface_ok(&surface) {
            return Err(Failure::Failed(format!("`{}` is not a panel surface", clip(surface))));
        }
        self.out.panel = Some((surface, true));
        Ok(())
    }

    fn panel_close(&mut self, surface: String) {
        if self.out.panel.as_ref().is_none_or(|(s, open)| !open || *s == surface) {
            self.out.panel = Some((surface, false));
        }
    }

    fn shape_insert(
        &mut self,
        generator: String,
        params: String,
        placement: Option<String>,
        label: String,
    ) -> Result<u64, Failure> {
        self.queue(generator, params, placement, label, None)
    }

    fn view_register(&mut self, feature_type: String, hover: bool) -> Result<(), Failure> {
        if !self.has("document.read") {
            return Err(refused("document.read"));
        }
        if !crate::plugins::forms::type_ok(&feature_type) || self.out.views.len() >= MAX_OUT {
            return Err(Failure::Failed(format!("`{}` is not a feature type", clip(feature_type))));
        }
        self.out.views.retain(|(t, _)| *t != feature_type);
        self.view_types.insert(feature_type.clone());
        self.out.views.push((feature_type, hover));
        Ok(())
    }

    fn view_claim(&mut self) {
        self.out.claim = true;
    }

    fn view_overlay(&mut self, overlay: String) -> Result<(), Failure> {
        let o = crate::plugins::view_hook::parse(&overlay).map_err(|e| Failure::Failed(clip(e)))?;
        self.out.overlay = Some(o);
        Ok(())
    }

    fn tool_edit(&mut self, values: String) -> Result<(), Failure> {
        if !self.has("document.write") {
            return Err(refused("document.write"));
        }
        if values.len() > MAX_SHAPE_PARAMS {
            return Err(Failure::Failed(format!("the values are over {} KB", MAX_SHAPE_PARAMS >> 10)));
        }
        self.tool_runs()?;
        match serde_json::from_str(&values) {
            Ok(serde_json::Value::Object(m)) => {
                self.out.tool_edit = Some(m);
                Ok(())
            }
            _ => Err(Failure::Failed("the values are not a JSON object".into())),
        }
    }

    fn view_popup(&mut self, popup: Option<String>) -> Result<(), Failure> {
        if !self.has("document.read") {
            return Err(refused("document.read"));
        }
        if popup.is_some() {
            self.tool_runs()?;
        }
        let p = popup.map(|p| crate::plugins::view_hook::parse_popup(&p)).transpose();
        self.out.popup = Some(p.map_err(|e| Failure::Failed(clip(e)))?);
        Ok(())
    }

    fn body_outline(&mut self, request: String) -> Result<u64, Failure> {
        for grant in ["document.read", "geometry.build"] {
            if !self.has(grant) {
                return Err(refused(grant));
            }
        }
        if request.len() > MAX_SHAPE_PARAMS || self.out.outlines.len() >= MAX_ASKED {
            return Err(Failure::Failed("too many or too long outline requests in one call".into()));
        }
        let Ok(serde_json::Value::Object(mut fields)) = serde_json::from_str(&request) else {
            return Err(Failure::Failed("the outline request is not a JSON object".into()));
        };
        fields.retain(|k, _| matches!(k.as_str(), "views" | "bodies" | "hidden"));
        let id = self.next_id();
        self.out.outlines.push((id, fields));
        Ok(id)
    }

    fn doc_data_get(&mut self) -> Result<Option<String>, Failure> {
        if !self.has("document.read") {
            return Err(refused("document.read"));
        }
        self.setup.broker.doc_data(&self.setup.id).map_err(Failure::Failed)
    }

    fn doc_data_set(&mut self, value: Option<String>, label: String) -> Result<(), Failure> {
        if !self.has("document.write") {
            return Err(refused("document.write"));
        }
        if value.as_ref().is_some_and(|v| v.len() > MAX_DOC_DATA) || label.len() > MAX_LABEL {
            return Err(Failure::Failed("a plugin keeps at most 1 MB in a document".into()));
        }
        let value = value.map(|v| serde_json::from_str(&v)).transpose();
        let value = value.map_err(|e| Failure::Failed(format!("what the document keeps is JSON: {e}")))?;
        self.out.data = Some((value, label));
        Ok(())
    }

    fn sheet_open(&mut self, surface: String) -> Result<(), Failure> {
        if !surface_ok(&surface) {
            return Err(Failure::Failed(format!("`{}` is not a sheet surface", clip(surface))));
        }
        self.out.sheet = Some((surface, true));
        Ok(())
    }

    fn sheet_close(&mut self, surface: String) {
        if self.out.sheet.as_ref().is_none_or(|(s, open)| !open || *s == surface) {
            self.out.sheet = Some((surface, false));
        }
    }

    fn file_save(&mut self, name: String, bytes: Vec<u8>) -> Result<u64, Failure> {
        if !self.has("files.write") {
            return Err(refused("files.write"));
        }
        if !file_name_ok(&name) {
            return Err(Failure::Failed(format!("`{}` is not a file name", clip(name))));
        }
        if bytes.len() > MAX_FILE || self.out.saves.len() >= MAX_ASKED {
            return Err(Failure::Failed("too many or too large files in one call".into()));
        }
        let request = self.next_id();
        self.out.saves.push(Save { request, name, bytes });
        Ok(request)
    }

    fn http_send(&mut self, request: wit::fundacad::app::host::HttpRequest) -> Result<u64, Failure> {
        let wit::fundacad::app::host::HttpRequest { method, url, headers, body, timeout_ms } = request;
        let target = self.target(&url)?;
        let ask = net::Ask::new(target, method, url, headers, body, timeout_ms).map_err(Failure::Failed)?;
        for (_, value) in &ask.headers {
            for name in net::secrets_in(value).unwrap_or_default() {
                if !self.secret_has(name.to_owned()) {
                    return Err(Failure::Failed(format!("no key `{}` is kept", clip(name.to_owned()))));
                }
            }
        }
        self.call(What::Http(ask))
    }

    fn reply_bytes(&mut self, request: u64) -> Option<Vec<u8>> {
        self.kept.remove(&request)
    }

    fn job_cancel(&mut self, request: u64) {
        if self.out.cancels.len() < MAX_CANCELS {
            self.out.cancels.push(request);
        }
    }

    fn secret_ask(&mut self, name: String, label: String, origin: String) -> Result<u64, Failure> {
        if !self.has(ledger::SECRETS) {
            return Err(refused(ledger::SECRETS));
        }
        if !command_id_ok(&name) || label.is_empty() || label.len() > MAX_LABEL {
            return Err(Failure::Failed("the key's name or label is wrong".into()));
        }
        let origin = self.target(&origin)?.origin();
        let ledger = lock(&self.setup.ledger);
        let kept = ledger.keys().iter().filter(|(n, _)| !self.forget.contains(n)).count();
        if ledger.key(&name).is_none() && kept >= ledger::MAX_KEYS {
            return Err(Failure::Failed(format!("a plugin keeps at most {} keys", ledger::MAX_KEYS)));
        }
        drop(ledger);
        self.call(What::Key { name, label, origin })
    }

    fn secret_has(&mut self, name: String) -> bool {
        self.has(ledger::SECRETS) && !self.forget.contains(&name) && lock(&self.setup.ledger).key(&name).is_some()
    }

    fn secret_forget(&mut self, name: String) -> Result<(), Failure> {
        if !self.has(ledger::SECRETS) {
            return Err(refused(ledger::SECRETS));
        }
        if self.secret_has(name.clone()) {
            self.forget.push(name);
        }
        Ok(())
    }

    fn program_list(&mut self) -> Result<u64, Failure> {
        if !self.has(ledger::PROGRAM) {
            return Err(refused(ledger::PROGRAM));
        }
        self.call(What::List)
    }

    fn program_pick(&mut self) -> Result<u64, Failure> {
        if !self.has(ledger::PROGRAM) {
            return Err(refused(ledger::PROGRAM));
        }
        self.call(What::Pick)
    }

    fn program_start(
        &mut self,
        program: String,
        args: Vec<wit::fundacad::app::host::ProgramArg>,
        once: bool,
    ) -> Result<u64, Failure> {
        use wit::fundacad::app::host::ProgramArg;
        if !self.has(ledger::PROGRAM) {
            return Err(refused(ledger::PROGRAM));
        }
        let path = lock(&self.setup.ledger).programs.get(&program).cloned();
        let path = path.ok_or_else(|| Failure::Failed("the program is not one of program-list".into()))?;
        let word = lock(&self.setup.ledger).word(ledger::PROGRAM, &path.to_string_lossy());
        if word == Word::No {
            return Err(refused(ledger::PROGRAM));
        }
        let wrong = |s: &str| s.len() > programs::MAX_ARG || s.contains('\0');
        let text = |a: &ProgramArg| matches!(a, ProgramArg::Text(s) | ProgramArg::File(s) if wrong(s));
        if args.len() > programs::MAX_ARGS || args.iter().any(text) {
            return Err(Failure::Failed("too many or too long arguments".into()));
        }
        let args = args.into_iter().map(|a| match a {
            ProgramArg::Text(s) => programs::Arg::Text(s),
            ProgramArg::File(s) => programs::Arg::File(s),
        });
        let args = args.collect();
        self.call(What::Start { path, args, once })
    }

    fn doc_info(&mut self) -> Result<String, Failure> {
        if !self.has("document.read") {
            return Err(refused("document.read"));
        }
        self.setup.broker.doc_info().map_err(Failure::Failed)
    }

    fn doc_export(&mut self, request: String) -> Result<u64, Failure> {
        for grant in ["document.read", "files.write"] {
            if !self.has(grant) {
                return Err(refused(grant));
            }
        }
        if request.len() > MAX_SHAPE_PARAMS {
            return Err(Failure::Failed(format!("the export request is over {} KB", MAX_SHAPE_PARAMS >> 10)));
        }
        let ask = export::read(&request).map_err(|e| Failure::Failed(clip(e)))?;
        self.call(What::Export(ask))
    }

    fn mover_register(&mut self) -> Result<(), Failure> {
        if !self.has("document.write") {
            return Err(refused("document.write"));
        }
        self.out.mover = true;
        Ok(())
    }

    fn shape_replace(
        &mut self,
        feature: String,
        generator: String,
        params: String,
        placement: String,
        label: String,
    ) -> Result<u64, Failure> {
        if !self.has("document.write") {
            return Err(refused("document.write"));
        }
        if feature.is_empty() || feature.len() > 64 {
            return Err(Failure::Failed(format!("`{}` is not a feature id", clip(feature))));
        }
        self.queue(generator, params, Some(placement), label, Some(feature))
    }

    fn timer_every(&mut self, ms: u32) -> u64 {
        if self.next_timer >= MAX_TIMERS as u64 {
            return 0;
        }
        self.next_timer += 1;
        self.out.timers.push((self.next_timer, ms.max(MIN_TIMER_MS)));
        self.next_timer
    }
}

fn engine() -> &'static Engine {
    static ENGINE: OnceLock<Engine> = OnceLock::new();
    ENGINE.get_or_init(|| {
        let mut cfg = Config::new();
        cfg.wasm_component_model(true).epoch_interruption(true);
        // iOS runs no code made on the device, wasmtime's own interpreter takes its place there.
        #[cfg(target_os = "ios")]
        cfg.target("pulley64").expect("the interpreter is built in");
        Engine::new(&cfg).expect("the wasmtime configuration is valid")
    })
}

/// Advances the epoch every millisecond while any call runs, parked otherwise.
struct Ticker {
    active: AtomicUsize,
    thread: Thread,
}

fn ticker() -> &'static Ticker {
    static TICKER: OnceLock<Ticker> = OnceLock::new();
    TICKER.get_or_init(|| {
        let handle = std::thread::Builder::new()
            .name("plugin-epoch".into())
            .spawn(|| loop {
                if ticker().active.load(Ordering::Acquire) == 0 {
                    std::thread::park();
                    continue;
                }
                std::thread::sleep(Duration::from_millis(1));
                engine().increment_epoch();
            })
            .expect("the epoch thread starts");
        Ticker { active: AtomicUsize::new(0), thread: handle.thread().clone() }
    })
}

struct Ticking;

impl Ticking {
    fn start() -> Ticking {
        let t = ticker();
        t.active.fetch_add(1, Ordering::AcqRel);
        t.thread.unpark();
        Ticking
    }
}

impl Drop for Ticking {
    fn drop(&mut self) {
        ticker().active.fetch_sub(1, Ordering::AcqRel);
    }
}

fn text(e: impl std::fmt::Display) -> String {
    format!("{e:#}")
}

/// Checks the component compiles and asks only for what the host offers, before consent is asked for it.
pub fn check(bytes: &[u8]) -> Result<(), String> {
    let component = Component::new(engine(), bytes).map_err(text)?;
    linker()?.instantiate_pre(&component).map_err(text)?;
    Ok(())
}

fn linker() -> Result<Linker<State>, String> {
    let mut linker: Linker<State> = Linker::new(engine());
    wasmtime_wasi::p2::add_to_linker_sync(&mut linker).map_err(text)?;
    // A wait inside a host call is out of reach of epoch interruption and would freeze the app, so a plugin may not wait.
    linker.allow_shadowing(true);
    let mut poll = linker.instance("wasi:io/poll@0.2.12").map_err(text)?;
    for name in ["poll", "[method]pollable.block"] {
        poll.func_new(name, |_, _, _, _| {
            Err(wasmtime::Error::msg("a plugin may not wait, it is called again by events and timers"))
        })
        .map_err(text)?;
    }
    linker.allow_shadowing(false);
    World::add_to_linker::<_, HasSelf<_>>(&mut linker, |s| s).map_err(text)?;
    Ok(linker)
}

pub struct Logic {
    store: Store<State>,
    world: World,
    overruns: u32,
    /// Whether the last event was one nobody at the window started.
    unasked: bool,
    /// How long such calls ran and when each ended.
    busy: VecDeque<(Instant, Duration)>,
    dead: Option<String>,
}

impl Logic {
    pub fn load(bytes: &[u8], setup: Setup) -> Result<Logic, String> {
        let component = Component::new(engine(), bytes).map_err(text)?;
        let settings = read_settings(setup.settings.as_deref(), &setup.id);
        let settings_bytes = settings.iter().map(|(k, v)| k.len() + v.len()).sum();
        let wasi = WasiCtxBuilder::new().allow_tcp(false).allow_udp(false).allow_ip_name_lookup(false).build();
        let each = StoreLimitsBuilder::new()
            .memory_size(MEMORY_LIMIT)
            .instances(64)
            .tables(64)
            .memories(8)
            .table_elements(1 << 20)
            .trap_on_grow_failure(true)
            .build();
        let limits = Limits { each, memory: 0 };
        let state = State {
            wasi,
            table: ResourceTable::new(),
            limits,
            clock: Clock::start(),
            budget: EVENT_BUDGET,
            #[cfg(test)]
            pretend: None,
            setup,
            settings,
            settings_bytes,
            settings_dirty: false,
            saved_at: None,
            undo: BTreeMap::new(),
            forget: Vec::new(),
            commands: BTreeSet::new(),
            next_timer: 0,
            next_request: 0,
            out: Outbox::default(),
            view_types: BTreeSet::new(),
            in_view: false,
            kept: BTreeMap::new(),
        };
        let mut store = Store::new(engine(), state);
        store.limiter(|s| &mut s.limits);
        store.epoch_deadline_callback(|mut ctx| {
            let s = ctx.data_mut();
            let hard = s.budget * HARD_FACTOR;
            let limit = if s.clock.wall() > WALL_LIMIT {
                WALL_LIMIT
            } else if s.ran() > hard {
                hard
            } else {
                return Ok(UpdateDeadline::Continue(1));
            };
            Err(wasmtime::Error::msg(format!("the plugin ran past {} ms and was stopped", limit.as_millis())))
        });
        let linker = linker()?;
        let _t = Ticking::start();
        arm(&mut store, EVENT_BUDGET);
        let world = World::instantiate(&mut store, &component, &linker).map_err(text)?;
        Ok(Logic { store, world, overruns: 0, unasked: false, busy: VecDeque::new(), dead: None })
    }

    /// Why it stopped running, a trap or repeated overruns. A dead instance answers every call with this.
    pub fn dead(&self) -> Option<&str> {
        self.dead.as_deref()
    }

    #[cfg(test)]
    pub fn overruns(&self) -> u32 {
        self.overruns
    }

    /// Every later call counts as this long, whatever the machine is busy with.
    #[cfg(test)]
    pub fn pretend(&mut self, ran: Duration) {
        self.store.data_mut().pretend = Some(ran);
    }

    /// Keeps the bytes that came with a reply for reply.bytes.
    pub fn keep_bytes(&mut self, request: u64, bytes: Vec<u8>) {
        let kept = &mut self.store.data_mut().kept;
        kept.insert(request, bytes);
        while kept.len() > 1 && kept.values().map(Vec::len).sum::<usize>() > MAX_KEPT {
            kept.pop_first();
        }
    }

    pub fn take_outbox(&mut self) -> Outbox {
        std::mem::take(&mut self.store.data_mut().out)
    }

    fn call<R>(
        &mut self,
        budget: Duration,
        commit: impl FnOnce(&R) -> bool,
        f: impl FnOnce(&World, &mut Store<State>) -> wasmtime::Result<R>,
    ) -> Result<R, String> {
        if let Some(why) = &self.dead {
            return Err(why.clone());
        }
        let _t = Ticking::start();
        arm(&mut self.store, budget);
        let bytes_before = self.store.data().settings_bytes;
        let result = f(&self.world, &mut self.store);
        let ran = self.store.data().ran();
        let overran = ran > budget;
        let id = self.store.data().setup.id.clone();
        // Written once the call returns, so the disk's pace never counts against the plugin's budget.
        let s = self.store.data_mut();
        s.settle(result.as_ref().is_ok_and(commit), bytes_before);
        if s.settings_dirty && s.saved_at.is_none_or(|t| t.elapsed() >= SAVE_EVERY) {
            s.save_settings();
        }
        match result {
            Ok(r) => {
                if overran {
                    self.overruns += 1;
                    log::warn!("plugin {id} ran past its {} ms budget", budget.as_millis());
                    if self.overruns >= MAX_OVERRUNS {
                        let why = format!("the plugin ran past its time budget {MAX_OVERRUNS} times and was stopped");
                        log::warn!("plugin {id}: {why}");
                        self.dead = Some(why);
                    }
                } else {
                    self.overruns = 0;
                }
                if self.unasked {
                    self.busy.push_back((Instant::now(), ran));
                }
                Ok(r)
            }
            Err(e) => {
                // A component instance that trapped may not be entered again, and what it asked for is half a call.
                self.store.data_mut().out = Outbox::default();
                let why = text(e);
                log::warn!("plugin {id} stopped: {why}");
                self.dead = Some(why.clone());
                Err(why)
            }
        }
    }

    /// Looked at after an event, since a render has no one to tell why the plugin stopped.
    fn stop_when_too_busy(&mut self) {
        while self.busy.front().is_some_and(|(ended, _)| ended.elapsed() > BUSY_WINDOW) {
            self.busy.pop_front();
        }
        if self.dead.is_some() || self.busy.iter().map(|(_, ran)| *ran).sum::<Duration>() <= BUSY_LIMIT {
            return;
        }
        let why = format!(
            "the plugin ran past its time budget, its timers and replies kept the window busy for {} of {} s",
            BUSY_LIMIT.as_secs_f32(),
            BUSY_WINDOW.as_secs()
        );
        log::warn!("plugin {}: {why}", self.store.data().setup.id);
        self.dead = Some(why);
    }

    pub fn activate(&mut self, locale: &str) -> Result<(), String> {
        self.call(EVENT_BUDGET, Result::is_ok, |w, s| w.call_activate(s, locale))?
    }

    /// What the plugin asks of the app while it renders is dropped, a render only draws.
    pub fn render(&mut self, surface: &str) -> Result<String, String> {
        let pending = self.take_outbox();
        let tree = self.call(EVENT_BUDGET, |_| false, |w, s| w.call_render(s, surface));
        self.store.data_mut().out = pending;
        tree
    }

    pub fn on_event(&mut self, event: &Event) -> Result<(), String> {
        self.unasked = matches!(event, Event::Timer(_) | Event::Reply(_));
        let r = self.call(EVENT_BUDGET, |_| true, |w, s| w.call_on_event(s, event));
        if self.unasked {
            self.stop_when_too_busy();
        }
        r
    }

    pub fn on_view(&mut self, event: &Event) -> Result<(), String> {
        self.unasked = false;
        self.store.data_mut().in_view = true;
        let r = self.call(VIEW_BUDGET, |_| true, |w, s| w.call_on_event(s, event));
        self.store.data_mut().in_view = false;
        r
    }

    pub fn deactivate(&mut self) {
        let _ = self.call(EVENT_BUDGET, |_| true, |w, s| w.call_deactivate(s));
        self.flush();
    }

    /// Writes settings a throttled save left behind.
    pub fn flush(&mut self) {
        let s = self.store.data_mut();
        if s.settings_dirty {
            s.save_settings();
        }
    }
}

impl Drop for Logic {
    fn drop(&mut self) {
        self.flush();
    }
}

fn arm(store: &mut Store<State>, budget: Duration) {
    let s = store.data_mut();
    s.clock = Clock::start();
    s.budget = budget;
    store.set_epoch_deadline(1);
}

impl State {
    fn ran(&self) -> Duration {
        #[cfg(test)]
        if let Some(ran) = self.pretend {
            return ran;
        }
        self.clock.ran()
    }

    fn next_id(&mut self) -> u64 {
        self.next_request += 1;
        self.next_request
    }

    /// Where a url goes, refused unless its grant was agreed to at install and its host not taken back since.
    fn target(&self, url: &str) -> Result<net::Target, Failure> {
        let target = net::target(url, &self.setup.hosts).map_err(|e| Failure::Failed(clip(e)))?;
        let word = lock(&self.setup.ledger).word(target.grant, &target.item());
        if !self.has(target.grant) || word == Word::No {
            return Err(refused(target.grant));
        }
        Ok(target)
    }

    /// Leaves a call for the app, which asks the person where it has to.
    fn call(&mut self, what: What) -> Result<u64, Failure> {
        if self.out.calls.len() >= MAX_ASKED {
            return Err(Failure::Failed(format!("a call asks for at most {MAX_ASKED} things outside the app")));
        }
        let request = self.next_id();
        self.out.calls.push(Call { request, what });
        Ok(request)
    }

    /// The checks shape.insert and shape.replace share, then the request queued for the app.
    fn queue(
        &mut self,
        generator: String,
        params: String,
        placement: Option<String>,
        label: String,
        replaces: Option<String>,
    ) -> Result<u64, Failure> {
        if !self.has("document.write") {
            return Err(refused("document.write"));
        }
        let failed = |m: String| Err(Failure::Failed(m));
        if !self.setup.generators.contains(&generator) {
            return failed(format!("`{}` is not one of the plugin's shapeGenerators", clip(generator)));
        }
        if params.len() > MAX_SHAPE_PARAMS {
            return failed(format!("params are longer than {} KB", MAX_SHAPE_PARAMS >> 10));
        }
        let params: serde_json::Value =
            serde_json::from_str(&params).map_err(|e| Failure::Failed(format!("params: {e}")))?;
        if !params.is_object() {
            return failed("params are not a JSON object".into());
        }
        let placement = match placement {
            None => None,
            Some(p) => {
                let v = (p.len() <= MAX_PLACEMENT).then(|| serde_json::from_str(&p).ok()).flatten();
                match v.filter(|v| crate::viewport::placing::Placement::from_json(v).is_some()) {
                    Some(v) => Some(v),
                    None => return failed("the placement is not {\"origin\": [x, y, z], \"zAxis\": [x, y, z]}".into()),
                }
            }
        };
        if label.len() > MAX_LABEL {
            return failed(format!("the label is longer than {MAX_LABEL} bytes"));
        }
        if self.out.inserts.len() >= MAX_INSERTS {
            return failed(format!("a call inserts at most {MAX_INSERTS} shapes"));
        }
        let request = self.next_id();
        self.out.inserts.push(Insert { request, generator, params, placement, label, replaces });
        Ok(request)
    }
}
