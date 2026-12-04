//! The host of a package's logic.wasm, world `fundacad:app@1` (wit/app.wit): one instance while the plugin is on,
//! every call under a time budget and a memory cap, every document call checked against the grants agreed to at
//! install. WASI gives it no files, network or environment.

#[cfg(test)]
#[path = "logic_tests.rs"]
pub(crate) mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::thread::Thread;
use std::time::{Duration, Instant};

use wasmtime::component::{Component, HasSelf, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder, UpdateDeadline};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder, WasiCtxView, WasiView};

mod wit {
    wasmtime::component::bindgen!({ world: "app", path: "wit" });
}

pub use wit::fundacad::app::types::{Event, Failure, UiEvent};
use wit::App as World;

pub const EVENT_BUDGET: Duration = Duration::from_millis(50);
/// A call this many budgets long is stopped, one past its budget only warns.
const HARD_FACTOR: u32 = 10;
/// Overruns in a row before the plugin is unloaded.
pub const MAX_OVERRUNS: u32 = 3;
pub const MEMORY_LIMIT: usize = 256 << 20;
const MAX_ASSET: u64 = 64 << 20;
const MAX_SETTINGS: usize = 256;
const MAX_SETTING_BYTES: usize = 64 << 10;
const MAX_COMMANDS: usize = 64;
const MAX_TIMERS: usize = 16;
pub const MIN_TIMER_MS: u32 = 16;

/// What the plugin may read of the open document. The app's side answers from the document as it stands.
pub trait Broker: Send {
    fn doc_read(&mut self) -> Result<String, String>;
    fn param_get(&mut self, name: &str) -> Result<String, String>;
    fn selection_get(&mut self) -> Result<String, String>;
}

/// No document open.
pub struct NoDocument;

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
    pub notes: Vec<String>,
    pub logs: Vec<String>,
    pub tools: Vec<String>,
    pub param_sets: Vec<(String, String)>,
    pub timers: Vec<(u64, u32)>,
}

pub struct Setup {
    pub id: String,
    pub grants: BTreeSet<String>,
    /// The package's assets folder, read only.
    pub assets: Option<PathBuf>,
    /// `<config>/plugin-data/<Id>/settings.json`, None keeps settings in memory.
    pub settings: Option<PathBuf>,
    pub broker: Box<dyn Broker>,
}

pub struct State {
    wasi: WasiCtx,
    table: ResourceTable,
    limits: StoreLimits,
    started: Instant,
    budget: Duration,
    overran: bool,
    setup: Setup,
    settings: BTreeMap<String, String>,
    settings_dirty: bool,
    next_timer: u64,
    out: Outbox,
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

    fn save_settings(&self) -> Result<(), Failure> {
        let Some(path) = &self.setup.settings else { return Ok(()) };
        let fail = |e: std::io::Error| Failure::Failed(e.to_string());
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(fail)?;
        }
        let text = serde_json::to_string_pretty(&self.settings).map_err(|e| Failure::Failed(e.to_string()))?;
        std::fs::write(path, text).map_err(fail)
    }
}

/// A plain relative name under assets/: segments of letters, digits, `.`, `_` and `-`, none starting with a dot.
pub fn asset_name_ok(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name.split('/').all(|s| {
            !s.is_empty()
                && !s.starts_with('.')
                && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        })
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
        log::info!("plugin {}: {message}", self.setup.id);
        self.out.logs.push(message);
    }

    fn invalidate(&mut self, surface: String) {
        self.out.invalidated.insert(surface);
    }

    fn notify(&mut self, message: String) {
        self.out.notes.push(message);
    }

    fn command_register(&mut self, id: String, label: String) -> Result<(), Failure> {
        if !command_id_ok(&id) {
            return Err(Failure::Failed(format!("`{id}` is not a command id")));
        }
        if self.out.commands.len() >= MAX_COMMANDS {
            return Err(Failure::Failed(format!("a plugin registers at most {MAX_COMMANDS} commands")));
        }
        self.out.commands.push((id, label));
        Ok(())
    }

    fn tool_start(&mut self, feature_type: String) -> Result<(), Failure> {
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
        self.settings.insert(key, value);
        self.settings_dirty = true;
        Ok(())
    }

    fn assets_read(&mut self, name: String) -> Result<Vec<u8>, Failure> {
        if !asset_name_ok(&name) {
            return Err(Failure::Failed(format!("`{name}` is not an asset name")));
        }
        let Some(dir) = &self.setup.assets else {
            return Err(Failure::Failed("the package has no assets".into()));
        };
        let path = dir.join(&name);
        let meta = std::fs::symlink_metadata(&path).map_err(|_| Failure::Failed(format!("no asset `{name}`")))?;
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

    fn param_set(&mut self, name: String, value: String) -> Result<(), Failure> {
        if !self.has("document.write") {
            return Err(refused("document.write"));
        }
        self.out.param_sets.push((name, value));
        Ok(())
    }

    fn timer_every(&mut self, ms: u32) -> u64 {
        if self.out.timers.len() >= MAX_TIMERS {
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
    World::add_to_linker::<_, HasSelf<_>>(&mut linker, |s| s).map_err(text)?;
    Ok(linker)
}

pub struct Logic {
    store: Store<State>,
    world: World,
    overruns: u32,
    dead: Option<String>,
}

impl Logic {
    pub fn load(bytes: &[u8], setup: Setup) -> Result<Logic, String> {
        let component = Component::new(engine(), bytes).map_err(text)?;
        let settings = setup
            .settings
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let wasi = WasiCtxBuilder::new().allow_tcp(false).allow_udp(false).allow_ip_name_lookup(false).build();
        let limits = StoreLimitsBuilder::new()
            .memory_size(MEMORY_LIMIT)
            .instances(64)
            .tables(64)
            .memories(8)
            .table_elements(1 << 20)
            .trap_on_grow_failure(true)
            .build();
        let state = State {
            wasi,
            table: ResourceTable::new(),
            limits,
            started: Instant::now(),
            budget: EVENT_BUDGET,
            overran: false,
            setup,
            settings,
            settings_dirty: false,
            next_timer: 0,
            out: Outbox::default(),
        };
        let mut store = Store::new(engine(), state);
        store.limiter(|s| &mut s.limits);
        store.epoch_deadline_callback(|mut ctx| {
            let s = ctx.data_mut();
            let spent = s.started.elapsed();
            if spent > s.budget * HARD_FACTOR {
                return Err(wasmtime::Error::msg(format!(
                    "the plugin ran past {} ms and was stopped",
                    (s.budget * HARD_FACTOR).as_millis()
                )));
            }
            if spent > s.budget {
                s.overran = true;
            }
            Ok(UpdateDeadline::Continue(1))
        });
        let linker = linker()?;
        let _t = Ticking::start();
        arm(&mut store, EVENT_BUDGET);
        let world = World::instantiate(&mut store, &component, &linker).map_err(text)?;
        Ok(Logic { store, world, overruns: 0, dead: None })
    }

    /// Why it stopped running, a trap or repeated overruns. A dead instance answers every call with this.
    pub fn dead(&self) -> Option<&str> {
        self.dead.as_deref()
    }

    #[cfg(test)]
    pub fn overruns(&self) -> u32 {
        self.overruns
    }

    pub fn take_outbox(&mut self) -> Outbox {
        std::mem::take(&mut self.store.data_mut().out)
    }

    fn call<R>(
        &mut self,
        budget: Duration,
        f: impl FnOnce(&World, &mut Store<State>) -> wasmtime::Result<R>,
    ) -> Result<R, String> {
        if let Some(why) = &self.dead {
            return Err(why.clone());
        }
        let _t = Ticking::start();
        arm(&mut self.store, budget);
        let result = f(&self.world, &mut self.store);
        let id = self.store.data().setup.id.clone();
        // Written once the call returns, so the disk's pace never counts against the plugin's budget.
        if std::mem::take(&mut self.store.data_mut().settings_dirty) {
            if let Err(Failure::Failed(e) | Failure::Refused(e)) = self.store.data().save_settings() {
                log::warn!("plugin {id}: its settings were not saved: {e}");
            }
        }
        match result {
            Ok(r) => {
                if std::mem::take(&mut self.store.data_mut().overran) {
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
                Ok(r)
            }
            Err(e) => {
                // A component instance that trapped may not be entered again.
                let why = text(e);
                log::warn!("plugin {id} stopped: {why}");
                self.dead = Some(why.clone());
                Err(why)
            }
        }
    }

    pub fn activate(&mut self, locale: &str) -> Result<(), String> {
        self.call(EVENT_BUDGET, |w, s| w.call_activate(s, locale))?
    }

    pub fn render(&mut self, surface: &str) -> Result<String, String> {
        self.call(EVENT_BUDGET, |w, s| w.call_render(s, surface))
    }

    pub fn on_event(&mut self, event: &Event) -> Result<(), String> {
        self.call(EVENT_BUDGET, |w, s| w.call_on_event(s, event))
    }

    pub fn deactivate(&mut self) {
        let _ = self.call(EVENT_BUDGET, |w, s| w.call_deactivate(s));
    }
}

fn arm(store: &mut Store<State>, budget: Duration) {
    let s = store.data_mut();
    s.started = Instant::now();
    s.budget = budget;
    s.overran = false;
    store.set_epoch_deadline(1);
}
