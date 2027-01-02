//! The packages whose logic.wasm runs: one instance per installed plugin that is on, its commands in the palette and
//! its settings section under its row in Preferences and its side panel, drawn from the trees it renders.

#[cfg(test)]
#[path = "running_tests.rs"]
pub(super) mod tests;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::{Map, Value};

use std::sync::{Arc, Mutex};

use super::calls::{self, CANCELLED};
use super::ledger::{self, lock};
use super::logic::{Broker, Event, Insert, Logic, Outbox, Reply, Save, Setup, UiEvent};
use super::sheet;
use super::ui_tree::{self, draw, Strings};
use super::{manifest, Found};
use crate::commands::keys::{Combo, OfPlugin, Shortcut};
use crate::commands::Group;
use crate::i18n::Label;

pub const SETTINGS_SURFACE: &str = "settings";

/// The workspace's viewport, whose document the plugins read and write.
pub struct HostViewport(pub WeakEntity<crate::viewport::Viewport>);

impl Global for HostViewport {}

fn tool_of(v: &crate::viewport::Viewport) -> Option<String> {
    let run = v.running().filter(|r| r.arm.is_none())?;
    let f = crate::tools::feature(v.doc()?, &run.feature)?;
    f.get("type")?.as_str().map(str::to_owned)
}

fn snapshot(v: &crate::viewport::Viewport, cx: &App) -> Snapshot {
    Snapshot {
        doc: v.doc().cloned(),
        selection: v.selection().picks.iter().filter_map(crate::selection::Pick::selector).collect(),
        placement: v.selected_placement().map(|p| p.json()),
        tool: tool_of(v),
        info: info(v, cx),
    }
}

pub(super) fn viewport(cx: &App) -> Option<Entity<crate::viewport::Viewport>> {
    cx.try_global::<HostViewport>()?.0.upgrade()
}

/// The open document and selection as they stood when the call began, what `doc.read`, `param.get` and
/// `selection.get` answer from inside it.
#[derive(Default)]
pub struct Snapshot {
    pub doc: Option<Map<String, Value>>,
    pub selection: Vec<Value>,
    /// Where a shape set on the selection stands, as the native insert on a face reads it.
    pub placement: Option<Value>,
    /// The feature type of the tool running in the view, picking nothing.
    pub tool: Option<String>,
    pub info: Info,
}

/// What doc.info tells of the open document.
#[derive(Clone, Default, serde::Serialize)]
pub struct Info {
    pub name: String,
    /// Another number once another document is open.
    pub open: u64,
    pub bodies: Vec<Body>,
}

#[derive(Clone, serde::Serialize)]
pub struct Body {
    pub id: String,
    pub hidden: bool,
}

fn info(v: &crate::viewport::Viewport, cx: &App) -> Info {
    use crate::viewport::visible;
    let body =
        |b: &Arc<crate::viewport::scene::Body>| Body { id: b.id.clone(), hidden: visible::hidden(v.doc(), &b.id) };
    Info {
        name: calls::export::document_name(v.doc(), cx),
        open: v.opened(),
        bodies: v.bodies().iter().map(body).collect(),
    }
}

pub struct OpenDocument(pub Arc<Mutex<Snapshot>>);

pub(super) const NO_DOCUMENT: &str = "no document is open";
/// Outlines kept for a plugin's sheet, the oldest dropped first.
const OUTLINES: usize = 16;
/// Where the document keeps what plugins store in it, by plugin id.
const PLUGIN_DATA: &str = "pluginData";

impl Broker for OpenDocument {
    fn doc_read(&mut self) -> Result<String, String> {
        let s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let doc = s.doc.as_ref().ok_or(NO_DOCUMENT)?;
        serde_json::to_string(doc).map_err(|e| e.to_string())
    }
    fn param_get(&mut self, name: &str) -> Result<String, String> {
        let s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let doc = s.doc.as_ref().ok_or(NO_DOCUMENT)?;
        let table = fundacad_core::params::edit::table(doc);
        let def = table.get(name).ok_or_else(|| format!("no parameter is named {name}"))?;
        serde_json::to_string(def).map_err(|e| e.to_string())
    }
    fn selection_get(&mut self) -> Result<String, String> {
        let s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        serde_json::to_string(&s.selection).map_err(|e| e.to_string())
    }
    fn tool(&mut self) -> Option<Option<String>> {
        Some(self.0.lock().unwrap_or_else(|e| e.into_inner()).tool.clone())
    }
    fn selection_placement(&mut self) -> Result<Option<String>, String> {
        let s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        Ok(s.placement.as_ref().map(Value::to_string))
    }
    fn doc_info(&mut self) -> Result<String, String> {
        let s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        s.doc.as_ref().ok_or(NO_DOCUMENT)?;
        serde_json::to_string(&s.info).map_err(|e| e.to_string())
    }
    fn doc_data(&mut self, id: &str) -> Result<Option<String>, String> {
        let s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let doc = s.doc.as_ref().ok_or(NO_DOCUMENT)?;
        Ok(doc.get(PLUGIN_DATA).and_then(|d| d.get(id)).map(Value::to_string))
    }
}

/// Puts what plugin `id` keeps into `doc`, None to drop it.
pub fn set_doc_data(doc: &mut Map<String, Value>, id: &str, value: Option<Value>) -> Result<(), String> {
    let all = doc.entry(PLUGIN_DATA).or_insert_with(|| Value::Object(Map::new()));
    let all = all.as_object_mut().ok_or("the document's plugin data is not an object")?;
    match value {
        Some(v) => all.insert(id.to_owned(), v),
        None => all.remove(id),
    };
    if all.is_empty() {
        doc.remove(PLUGIN_DATA);
    }
    Ok(())
}

/// `param.set` as the person's own edit: the expression must read and the parameter must be there.
pub fn set_param(doc: &mut Map<String, Value>, name: &str, value: &str) -> Result<(), String> {
    fundacad_core::params::edit::set_param_expr(doc, name, value).map(|_| ())
}

/// A plugin starts the tools of the feature types its manifest declares, no other.
pub fn may_start(own: &[String], ty: &str) -> bool {
    own.iter().any(|t| t == ty)
}

type Tree = Option<Rc<ui_tree::Node>>;

pub struct Running {
    pub id: String,
    feature_types: Vec<String>,
    doc: Arc<Mutex<Snapshot>>,
    /// None once the plugin is stopped, which frees its instance even while a command or timer still holds this.
    logic: RefCell<Option<Logic>>,
    dir: PathBuf,
    strings: RefCell<Strings>,
    name: RefCell<String>,
    /// The commands it registered, with the key of each one's label.
    labels: RefCell<Vec<(&'static str, String)>>,
    /// The key its manifest asks for on a command, by the command's full id.
    keys: BTreeMap<String, Combo>,
    values: RefCell<BTreeMap<String, Map<String, Value>>>,
    /// The generators its manifest names, the only ones a `shape` of its trees may show.
    generators: BTreeSet<String>,
    /// The shape its panel shows now, which a drag that began before a choice changed still finds.
    shape: RefCell<Option<super::shapes::Ask>>,
    /// The tree of each surface last rendered, a surface missing has to be rendered again.
    trees: RefCell<BTreeMap<String, Tree>>,
    /// The body menu rows already offered, by id.
    menus: RefCell<BTreeSet<String>>,
    mover: Cell<bool>,
    /// What the plugin last asked the view to draw while its tool runs.
    overlay: RefCell<Option<Rc<super::view_hook::Overlay>>>,
    outlines: RefCell<sheet::Outlines>,
    ledger: ledger::Shared,
    pub(super) calls: calls::Calls,
}

impl Running {
    #[cfg(test)]
    pub(super) fn logic(&self) -> std::cell::RefMut<'_, Option<Logic>> {
        self.logic.borrow_mut()
    }

    fn new(
        id: String,
        logic: Logic,
        dir: PathBuf,
        strings: Strings,
        doc: Arc<Mutex<Snapshot>>,
        ledger: ledger::Shared,
    ) -> Running {
        Running {
            name: RefCell::new(id_name(&id)),
            labels: RefCell::default(),
            keys: BTreeMap::new(),
            dir,
            id,
            feature_types: Vec::new(),
            doc,
            logic: RefCell::new(Some(logic)),
            strings: RefCell::new(strings),
            values: RefCell::default(),
            generators: BTreeSet::new(),
            shape: RefCell::default(),
            trees: RefCell::default(),
            menus: RefCell::default(),
            mover: Cell::new(false),
            overlay: RefCell::default(),
            outlines: RefCell::default(),
            ledger,
            calls: calls::Calls::default(),
        }
    }

    pub(super) fn ledger(&self) -> &ledger::Shared {
        &self.ledger
    }

    pub(super) fn calls(&self) -> &calls::Calls {
        &self.calls
    }

    pub(super) fn name(&self) -> String {
        self.name.borrow().clone()
    }

    /// Keeps the bytes of a reply until the plugin takes them.
    pub(super) fn keep_bytes(&self, request: u64, bytes: Vec<u8>) {
        if let Some(l) = self.logic.borrow_mut().as_mut() {
            l.keep_bytes(request, bytes);
        }
    }

    /// Takes the document as it stands, for the call about to run.
    fn see(&self, cx: &App) {
        let seen = viewport(cx).map(|v| snapshot(v.read(cx), cx)).unwrap_or_default();
        *self.doc.lock().unwrap_or_else(|e| e.into_inner()) = seen;
    }

    /// `see` from inside the view, which cannot be read through the app while it is being updated.
    pub(super) fn see_view(&self, v: &crate::viewport::Viewport, cx: &App) {
        *self.doc.lock().unwrap_or_else(|e| e.into_inner()) = snapshot(v, cx);
    }

    /// A view event, under the view's budget.
    pub(super) fn view_event(&self, event: &Event) -> Option<(Result<(), String>, Outbox)> {
        let mut logic = self.logic.borrow_mut();
        let l = logic.as_mut()?;
        let result = l.on_view(event).and(still_running(l));
        let out = l.take_outbox();
        self.trees.borrow_mut().clear();
        Some((result, out))
    }

    pub(super) fn overlay(&self) -> Option<Rc<super::view_hook::Overlay>> {
        self.overlay.borrow().clone()
    }

    pub(super) fn set_overlay(&self, o: super::view_hook::Overlay) {
        *self.overlay.borrow_mut() = Some(Rc::new(o));
    }

    pub(super) fn outlines(&self) -> sheet::Outlines {
        self.outlines.borrow().clone()
    }

    pub(super) fn text(&self, key: &str) -> String {
        self.strings.borrow().t(key).to_owned()
    }

    pub(super) fn filled(&self, key: &str, args: &[(String, String)]) -> String {
        self.strings.borrow().fill(key, args)
    }

    pub(super) fn stopped(&self) -> bool {
        self.logic.borrow().as_ref().is_none_or(|l| l.dead().is_some())
    }

    fn stop(&self) {
        self.calls.stop();
        let logic = self.logic.borrow_mut().take();
        if let Some(mut l) = logic {
            l.deactivate();
        }
        self.trees.borrow_mut().clear();
    }

    fn take_outbox(&self) -> Outbox {
        self.logic.borrow_mut().as_mut().map(Logic::take_outbox).unwrap_or_default()
    }

    /// Sends an event and takes what it asked of the app, None once the plugin is stopped.
    pub(super) fn event(&self, event: &Event) -> Option<(Result<(), String>, Outbox)> {
        let mut logic = self.logic.borrow_mut();
        let l = logic.as_mut()?;
        let result = l.on_event(event).and(still_running(l));
        let out = l.take_outbox();
        self.trees.borrow_mut().clear();
        Some((result, out))
    }

    fn settings_tree(&self) -> Tree {
        self.tree(SETTINGS_SURFACE)
    }

    /// The tree the plugin renders for `surface`, None when it renders nothing or something the host refuses.
    pub(super) fn tree(&self, surface: &str) -> Tree {
        if let Some(tree) = self.trees.borrow().get(surface) {
            return tree.clone();
        }
        let json = self.logic.borrow_mut().as_mut().and_then(|l| l.render(surface).ok());
        if self.stopped() {
            self.calls.stop();
        }
        let tree = json.filter(|j| !j.trim().is_empty()).and_then(|j| {
            ui_tree::parse(&j).map_err(|e| log::warn!("plugin {}: its {surface} tree is refused: {e}", self.id)).ok()
        });
        let tree = tree.map(Rc::new);
        self.trees.borrow_mut().insert(surface.to_owned(), tree.clone());
        tree
    }
}

/// Why the call that just answered was the plugin's last, past its time budgets.
fn still_running(l: &Logic) -> Result<(), String> {
    l.dead().map_or(Ok(()), |why| Err(why.to_owned()))
}

#[derive(Default)]
struct Packages(Vec<Rc<Running>>);

impl Global for Packages {}

/// Command ids live for the whole run, and a plugin started again names the same ones.
pub(super) fn interned(s: String) -> &'static str {
    static SEEN: std::sync::Mutex<BTreeSet<&'static str>> = std::sync::Mutex::new(BTreeSet::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = seen.get(s.as_str()) {
        return s;
    }
    let leaked: &'static str = Box::leak(s.into_boxed_str());
    seen.insert(leaked);
    leaked
}

/// The logic's bytes, from a user installed package only while its files are the ones its install agreed to.
fn logic_bytes(f: &Found) -> Result<Vec<u8>, String> {
    let (Some(dir), Some(path)) = (&f.dir, &f.manifest.logic) else { return Err("no logic.wasm".into()) };
    if !super::package::logic_path_ok(path) {
        return Err(format!("{path} is not a plain .wasm path"));
    }
    if !f.shipped {
        super::package::files_unchanged(dir, &f.manifest)?;
    }
    std::fs::read(dir.join(path)).map_err(|e| format!("{path}: {e}"))
}

/// Where a package keeps its settings, outside its own folder, so they last through an update.
fn settings_file(id: &str) -> Option<PathBuf> {
    crate::settings::config_dir().map(|c| c.join("plugin-data").join(id).join("settings.json"))
}

pub fn keeps_settings(id: &str) -> bool {
    settings_file(id).is_some_and(|f| f.is_file())
}

/// Deletes what package `id` keeps. It has to be stopped, a running one would write it again.
pub fn forget_settings(id: &str) -> Result<(), String> {
    let Some(file) = settings_file(id).filter(|_| manifest::id_ok(id)) else { return Ok(()) };
    match std::fs::remove_file(&file) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
        _ => {}
    }
    if let Some(dir) = file.parent() {
        // Only when nothing else is in it.
        let _ = std::fs::remove_dir(dir);
    }
    Ok(())
}

fn start_one(f: &Found, cx: &mut App) -> Result<Running, String> {
    let doc = Arc::new(Mutex::new(Snapshot::default()));
    if let Some(why) = f.manifest.host_api.as_deref().and_then(super::package::host_api_refusal) {
        return Err(why);
    }
    let bytes = logic_bytes(f)?;
    let Some(dir) = &f.dir else { return Err("no logic.wasm".into()) };
    let id = f.manifest.id.clone();
    let ledger = ledger::of(&id, cx);
    let setup = Setup {
        id: id.clone(),
        hosts: f.manifest.hosts.clone(),
        ledger: ledger.clone(),
        grants: f.manifest.grants.iter().cloned().collect(),
        assets: Some(dir.join("assets")).filter(|d| d.is_dir()),
        settings: settings_file(&id),
        broker: Box::new(OpenDocument(doc.clone())),
        generators: f.manifest.shape_generators.iter().cloned().collect(),
    };
    let mut logic = Logic::load(&bytes, setup)?;
    let lang = crate::i18n::language();
    logic.activate(&lang)?;
    let mut r = Running::new(id, logic, dir.clone(), Strings::read(dir, &lang), doc, ledger);
    r.generators = f.manifest.shape_generators.iter().cloned().collect();
    r.name = RefCell::new(f.manifest.name_in(&lang).to_owned());
    r.feature_types = f.manifest.feature_types.clone();
    r.keys = f.manifest.keys.iter().map(|(cmd, key)| (super::command_id(&r.id, cmd), key.clone())).collect();
    Ok(r)
}

/// The types whose forms the packages hold.
#[derive(Default)]
struct Described(BTreeSet<String>);

impl Global for Described {}

/// Holds the form of each type from the package the engine builds it with. One that is off describes a type only while
/// none that is on declares it, so a document keeps its words.
fn read_forms(found: &[Found], off: &BTreeSet<String>, cx: &mut App) {
    let lang = crate::i18n::language();
    let mut packages: Vec<(&Found, &PathBuf)> =
        found.iter().filter(|f| !f.native).filter_map(|f| Some((f, f.dir.as_ref()?))).collect();
    packages.sort_by_cached_key(|(f, dir)| {
        let place = if f.shipped { (false, 0) } else { super::package::precedence(dir) };
        (is_off(off, &f.manifest.id), place)
    });
    let (mut owned, mut described) = (BTreeSet::new(), BTreeSet::new());
    for (f, dir) in packages {
        let own: Vec<String> =
            f.manifest.feature_types.iter().filter(|t| owned.insert(t.to_string())).cloned().collect();
        for k in super::forms::read(dir, &own, &lang) {
            match k {
                Ok(k) => super::forms::register(k),
                Err(why) => log::warn!("plugin {}: a feature form is refused: {why}", f.manifest.id),
            }
        }
        described.extend(own.into_iter().filter(|ty| super::forms::describes(dir, ty)));
    }
    let before = std::mem::replace(&mut cx.default_global::<Described>().0, described.clone());
    before.difference(&described).for_each(|ty| super::forms::forget(ty));
}

/// Reads the packages' own texts in the language now in use, and tells each running one.
pub fn language_changed(found: &[Found], off: &BTreeSet<String>, cx: &mut App) {
    read_forms(found, off, cx);
    let lang = crate::i18n::language();
    let all = cx.try_global::<Packages>().map(|p| p.0.clone()).unwrap_or_default();
    for r in all.iter().filter(|r| !r.stopped()) {
        r.strings.replace(Strings::read(&r.dir, &lang));
        if let Some(f) = found.iter().find(|f| manifest::same_id(&f.manifest.id, &r.id)) {
            r.name.replace(f.manifest.name_in(&lang).to_owned());
        }
        for (id, key) in r.labels.borrow().iter() {
            crate::commands::relabel(cx, id, Label::Text(r.text(key).into()));
        }
        send(r, Event::LocaleChanged(lang.clone()), cx);
    }
    crate::commands::plugins_changed(cx);
}

/// Starts the packages that are on and not running, stops the ones switched off or gone. A package whose logic does
/// not start says why on its row.
pub fn sync(found: &mut [Found], off: &BTreeSet<String>, cx: &mut App) {
    let safe = crate::safe_mode::active().is_some();
    super::icons::mark_all(found);
    read_forms(found, off, cx);
    super::offers::sync(found, cx);
    let wanted = |f: &Found| runs(f, off, safe);
    let mut keep = Vec::new();
    for r in std::mem::take(&mut cx.default_global::<Packages>().0) {
        if found.iter().any(|f| wanted(f) && manifest::same_id(&f.manifest.id, &r.id)) {
            keep.push(r);
        } else {
            end(&r, cx);
        }
    }
    let mut started = Vec::new();
    for f in found.iter_mut().filter(|f| wanted(f)) {
        if keep.iter().any(|r| manifest::same_id(&r.id, &f.manifest.id)) {
            continue;
        }
        match start_one(f, cx) {
            Ok(r) => started.push(Rc::new(r)),
            Err(why) => {
                log::warn!("plugin {}: its logic did not start: {why}", f.manifest.id);
                f.problem = Some(crate::i18n::tr!("plugins.logicFailed", why = why));
            }
        }
    }
    keep.extend(started.iter().cloned());
    cx.set_global(Packages(keep));
    for r in started {
        let out = r.take_outbox();
        apply(&r, out, cx);
    }
    crate::commands::plugins_changed(cx);
}

/// A row for every command the running packages registered, in the order they did.
pub(super) fn key_rows(cx: &App) -> Vec<Shortcut> {
    let mut rows: Vec<Shortcut> = Vec::new();
    for r in cx.try_global::<Packages>().iter().flat_map(|p| &p.0).filter(|r| !r.stopped()) {
        for (action, label) in r.labels.borrow().iter() {
            let plugin =
                OfPlugin { id: r.id.clone(), name: r.name.borrow().clone(), wants: r.keys.get(*action).cloned() };
            let row = Shortcut::of_plugin(action, interned(r.text(label)), plugin);
            match rows.iter_mut().find(|o| o.action == *action) {
                Some(o) => *o = row,
                None => rows.push(row),
            }
        }
    }
    rows
}

fn end(r: &Running, cx: &mut App) {
    let_go_of(&r.id, cx);
    let open = &mut cx.default_global::<OpenPanel>().0;
    *open = open.take().filter(|(id, _)| !manifest::same_id(id, &r.id));
    sheet::host::drop_of(&r.id, cx);
    r.stop();
}

/// Ends one running package, the next `sync` starts it anew.
pub fn stop(id: &str, cx: &mut App) {
    let packages = &mut cx.default_global::<Packages>().0;
    let ended: Vec<_> = packages.extract_if(.., |r| manifest::same_id(&r.id, id)).collect();
    ended.iter().for_each(|r| end(r, cx));
    crate::commands::plugins_changed(cx);
}

fn is_off(off: &BTreeSet<String>, id: &str) -> bool {
    off.iter().any(|o| manifest::same_id(o, id))
}

/// Whether a found plugin's logic runs. A package whose id a native plugin carries lends that native its engine part
/// and never runs, so the two never both claim its commands.
pub fn runs(f: &Found, off: &BTreeSet<String>, safe: bool) -> bool {
    !safe && !f.native && f.manifest.logic.is_some() && !is_off(off, &f.manifest.id)
}

/// The palette ids package commands took, and which plugin took each.
#[derive(Default)]
struct Claimed(BTreeMap<&'static str, String>);

impl Global for Claimed {}

/// A package command takes a palette id nobody has, or one the same plugin took before. The app's and the native
/// plugins' commands are registered first and keep theirs.
pub fn may_claim(registered: bool, owner: Option<&str>, plugin: &str) -> bool {
    !registered || owner.is_some_and(|o| manifest::same_id(o, plugin))
}

pub(super) fn running(cx: &App, id: &str) -> Option<Rc<Running>> {
    cx.try_global::<Packages>()?.0.iter().find(|r| manifest::same_id(&r.id, id)).cloned()
}

/// Sends an event, then does what the call asked of the app.
pub fn send(r: &Rc<Running>, event: Event, cx: &mut App) {
    r.see(cx);
    let Some((result, out)) = r.event(&event) else { return };
    applied(r, result, out, cx);
}

/// Does what a call asked of the app, after saying why the plugin stopped when it did.
pub(super) fn applied(r: &Rc<Running>, result: Result<(), String>, out: Outbox, cx: &mut App) {
    if let Err(why) = result {
        crate::overlay::toast(cx, crate::overlay::Toast::info(crate::i18n::tr!("plugins.logicStopped", why = why)));
    }
    if r.stopped() {
        let_go_of(&r.id, cx);
    }
    apply(r, out, cx);
    if r.stopped() {
        r.calls.stop();
        sheet::host::drop_of(&r.id, cx);
        crate::commands::plugins_changed(cx);
        cx.refresh_windows();
    }
}

fn apply(r: &Rc<Running>, mut out: Outbox, cx: &mut App) {
    super::view_hook::outside(r, &mut out, cx);
    let plugin = interned(r.id.clone());
    let registered = !out.commands.is_empty();
    for (cmd, label) in out.commands {
        let full = interned(super::command_id(&r.id, &cmd));
        let owner = cx.try_global::<Claimed>().and_then(|c| c.0.get(full).cloned());
        if !may_claim(crate::commands::registered(cx, full), owner.as_deref(), &r.id) {
            log::warn!("plugin {}: the command {full} is the app's or another plugin's, refused", r.id);
            continue;
        }
        cx.default_global::<Claimed>().0.insert(full, r.id.clone());
        let text: SharedString = r.text(&label).into();
        r.labels.borrow_mut().push((full, label));
        let weak = Rc::downgrade(r);
        crate::commands::register(cx, full, Label::Text(text), Group::Tools, move |_, cx| {
            if let Some(r) = live(&weak).filter(|_| super::ready(cx, plugin)) {
                send(&r, Event::Command(cmd.clone()), cx);
            }
        });
        let weak = Rc::downgrade(r);
        crate::commands::set_enabled(cx, full, move |cx| super::ready(cx, plugin) && live(&weak).is_some());
    }
    if registered {
        crate::commands::plugins_changed(cx);
    }
    for note in out.notes {
        let text = r.filled(&note.key, &note.args);
        let toast = if note.error { crate::overlay::Toast::error(text) } else { crate::overlay::Toast::info(text) };
        crate::overlay::toast(cx, toast);
    }
    for ty in out.tools {
        start_tool(r, &ty, cx);
    }
    for (name, value) in out.param_sets {
        let Some(v) = viewport(cx) else {
            log::warn!("plugin {}: param.set({name}) with no workspace", r.id);
            continue;
        };
        let label = crate::i18n::tr!("extraParams.step.set", name = &name);
        let n = name.clone();
        let done = v.update(cx, |v, cx| v.edit_step(None, Some(label), move |d| set_param(d, &n, &value), cx));
        if let Err(why) = done {
            crate::overlay::toast(cx, crate::overlay::Toast::error(format!("{name}: {why}")));
        }
    }
    for (timer, ms) in out.timers {
        let weak = Rc::downgrade(r);
        cx.spawn(async move |cx| loop {
            cx.background_executor().timer(Duration::from_millis(ms as u64)).await;
            let Some(r) = live(&weak) else { break };
            cx.update(|cx| send(&r, Event::Timer(timer), cx));
        })
        .detach();
    }
    for (menu, label) in out.menus {
        add_menu(r, menu, label, cx);
    }
    if out.mover {
        add_mover(r, cx);
    }
    for (ty, hover) in out.views {
        if may_start(&r.feature_types, &ty) {
            super::view_hook::add(r, interned(ty), hover);
        } else {
            log::warn!("plugin {}: view.register({ty}) names a feature type it does not declare", r.id);
        }
    }
    if let Some(o) = out.overlay {
        r.set_overlay(o);
        cx.refresh_windows();
    }
    for ins in out.inserts {
        insert_shape(r, ins, cx);
    }
    if let Some((value, label)) = out.data {
        keep_data(r, value, &label, cx);
    }
    for (request, fields) in out.outlines {
        draw_outline(r, request, fields, cx);
    }
    for save in out.saves {
        save_file(r, save, cx);
    }
    for call in out.calls {
        calls::run(r, call, cx);
    }
    for request in out.cancels {
        calls::cancel(r, request, cx);
    }
    if let Some(sheet) = out.sheet {
        sheet::host::asked(&r.id, sheet, cx);
    }
    for surface in &out.invalidated {
        r.trees.borrow_mut().remove(surface);
    }
    let panel_moved = out.panel.is_some();
    if let Some(panel) = out.panel {
        let opens = panel.1;
        let open = &mut cx.default_global::<OpenPanel>().0;
        let was = open.take();
        *open = next_panel(was.clone(), &r.id, panel);
        // Also when the same panel is asked for again, since it then shows another part than the one in the hand.
        let changed = opens || was != *open;
        if let Some((of, gone)) = displaced(was, open.as_ref()) {
            cx.defer(move |cx| tell_closed(&of, gone, cx));
        }
        if changed {
            let_go(cx);
        }
    }
    if !out.invalidated.is_empty() || panel_moved {
        cx.refresh_windows();
    }
}

fn keep_data(r: &Running, value: Option<Value>, label: &str, cx: &mut App) {
    let Some(v) = viewport(cx) else { return };
    let (id, label) = (r.id.clone(), r.text(label));
    let kept = v.update(cx, |v, cx| v.edit_step(None, Some(label), move |d| set_doc_data(d, &id, value.clone()), cx));
    if let Err(why) = kept {
        crate::overlay::toast(cx, crate::overlay::Toast::error(why));
    }
}

pub(super) fn answer(weak: &Weak<Running>, request: u64, result: Result<String, String>, cx: &mut App) {
    let Some(r) = live(weak) else { return };
    let (ok, body) = match result {
        Ok(body) => (true, body),
        Err(why) => (false, why),
    };
    send(&r, Event::Reply(Reply { request, ok, body }), cx);
    cx.refresh_windows();
}

/// Has the engine draw the bodies flat, keeps the curves for the sheet and hands the plugin the same answer.
fn draw_outline(r: &Rc<Running>, request: u64, fields: Map<String, Value>, cx: &mut App) {
    let weak = Rc::downgrade(r);
    let link = viewport(cx).and_then(|v| Some((v.read(cx).session_link(None)?, v)));
    let Some((link, v)) = link else {
        return answer(&weak, request, Err(NO_DOCUMENT.into()), cx);
    };
    let opened = v.read(cx).opened();
    cx.spawn(async move |cx| {
        let drawn = cx.background_spawn(async move {
            let reply = link.client.request_built("bodyOutline", fields).map_err(|e| match e.cancelled {
                true => CANCELLED.into(),
                false => e.message,
            })?;
            let body = serde_json::to_string(&reply).map_err(|e| e.to_string())?;
            Ok((sheet::flats(&reply), body))
        });
        let drawn: Result<_, String> = drawn.await;
        cx.update(|cx| {
            if v.read(cx).opened() != opened {
                return answer(&weak, request, Err(NO_DOCUMENT.into()), cx);
            }
            let body = drawn.map(|(flats, body)| {
                if let Some(r) = live(&weak) {
                    let mut kept = r.outlines.borrow_mut();
                    kept.insert(request, Rc::new(flats));
                    while kept.len() > OUTLINES {
                        kept.pop_first();
                    }
                }
                body
            });
            answer(&weak, request, body, cx);
        });
    })
    .detach();
}

/// Asks where to save the file, writes it there and tells the plugin the name it got.
fn save_file(r: &Rc<Running>, save: Save, cx: &mut App) {
    let weak = Rc::downgrade(r);
    let window = cx.active_window().or_else(|| cx.windows().first().copied());
    let Save { request, name, bytes } = save;
    let (ledger, size) = (r.ledger.clone(), bytes.len() as u64);
    // The window is held by the click that led here, so the dialog waits for the next turn.
    cx.spawn(async move |cx| {
        let ext = name.rsplit('.').next().unwrap_or_default().to_owned();
        let dialog = window.and_then(|w| w.update(cx, |_, window, _| crate::files::dialog::file_dialog(window)).ok());
        let picked = match dialog {
            Some(d) => d.set_file_name(&name).add_filter(ext.to_uppercase(), &[ext]).save_file().await,
            None => None,
        };
        let result = match picked {
            None => Err(CANCELLED.to_owned()),
            Some(file) => {
                let path = file.path().to_path_buf();
                let saved = path.file_name().map_or(name, |n| n.to_string_lossy().into_owned());
                let write = cx.background_spawn(async move { crate::files::dialog::write_whole(&path, bytes) });
                let result = write.await.map(|()| saved.clone()).map_err(|e| e.to_string());
                if result.is_ok() {
                    lock(&ledger).did(ledger::DID_SAVE, &saved, true, 0, size);
                }
                result
            }
        };
        cx.update(|cx| answer(&weak, request, result, cx));
    })
    .detach();
}

/// The panel open after plugin `id` asked to open or close `surface`: it closes only its own surface.
pub fn next_panel(
    open: Option<(String, String)>,
    id: &str,
    (surface, opens): (String, bool),
) -> Option<(String, String)> {
    if opens {
        return Some((id.to_owned(), surface));
    }
    open.filter(|(owner, s)| !(manifest::same_id(owner, id) && *s == surface))
}

/// The panel or sheet that gave its place to another plugin's, while its own still takes it for open.
pub(super) fn displaced(was: Option<(String, String)>, now: Option<&(String, String)>) -> Option<(String, String)> {
    was.filter(|was| now.is_some_and(|now| !manifest::same_id(&now.0, &was.0)))
}

/// Tells a plugin that its panel or sheet went off the screen without it asking.
pub(super) fn tell_closed(id: &str, surface: String, cx: &mut App) {
    let Some(r) = running(cx, id) else { return };
    let e = UiEvent { surface, node: String::new(), action: "close".into(), value: "null".into() };
    send(&r, Event::Ui(e), cx);
    cx.refresh_windows();
}

/// The feature `plugin`'s shape inserts made that a body is, by the features that own its faces.
pub fn generated_by(doc: &Map<String, Value>, owners: &[String], plugin: &str) -> Option<String> {
    let features = doc.get("features")?.as_array()?;
    owners.iter().find_map(|o| {
        let f = features.iter().find(|f| f.get("id").and_then(Value::as_str) == Some(o.as_str()))?;
        let by = f.get("generatedBy").filter(|_| f.get("type").and_then(Value::as_str) == Some("import"))?;
        let made = by.get("plugin").and_then(Value::as_str).is_some_and(|p| manifest::same_id(p, plugin));
        made.then(|| o.clone())
    })
}

/// A body menu row for the bodies the plugin's shape inserts made, telling the plugin which feature on a click.
fn add_menu(r: &Rc<Running>, menu: String, label: String, cx: &mut App) {
    if !r.menus.borrow_mut().insert(menu.clone()) {
        return;
    }
    let weak = Rc::downgrade(r);
    super::add_body_menu(cx, interned(r.id.clone()), move |doc, owners, _| {
        let Some(r) = live(&weak) else { return Vec::new() };
        let Some(feature) = generated_by(doc, owners, &r.id) else { return Vec::new() };
        let (weak, node) = (weak.clone(), menu.clone());
        let run = move |_: &mut Window, cx: &mut App| {
            let Some(r) = live(&weak) else { return };
            let value = Value::from(feature.as_str()).to_string();
            let e = UiEvent { surface: String::new(), node: node.clone(), action: "menu".into(), value };
            send(&r, Event::Ui(e), cx);
            cx.refresh_windows();
        };
        vec![super::MenuRow { label: r.text(&label).into(), run: Rc::new(run) }]
    });
}

/// Lets the bodies the plugin's shape inserts made be dragged across the view, telling the plugin where one landed.
fn add_mover(r: &Rc<Running>, cx: &mut App) {
    if r.mover.replace(true) {
        return;
    }
    let weak = Rc::downgrade(r);
    crate::viewport::placing::add_mover(cx, move |doc, owners, cx| {
        let r = live(&weak).filter(|r| super::ready(cx, interned(r.id.clone())))?;
        let feature = generated_by(doc, owners, &r.id)?;
        let from = placed_at(doc, &feature);
        let weak = weak.clone();
        let land: crate::viewport::placing::Land = Rc::new(move |at, _, cx| {
            let Some(r) = live(&weak) else { return };
            let value = serde_json::json!({"feature": feature, "placement": at.map(|p| p.json())}).to_string();
            let e = UiEvent { surface: String::new(), node: String::new(), action: "move".into(), value };
            send(&r, Event::Ui(e), cx);
            cx.refresh_windows();
        });
        Some((land, from))
    });
}

/// Where the generated feature `id` stands, None when it kept no placement.
pub fn placed_at(doc: &Map<String, Value>, id: &str) -> Option<crate::viewport::placing::Placement> {
    let f = doc.get("features")?.as_array()?.iter().find(|f| f.get("id").and_then(Value::as_str) == Some(id))?;
    crate::viewport::placing::Placement::from_json(f.get("generatedBy")?.get("placement")?)
}

/// `doc` with the solid of feature `id`, one `plugin` generated, swapped for the one in `reply`, and its
/// generatedBy telling what made it now.
pub fn replace_generated(
    doc: &mut Map<String, Value>,
    plugin: &str,
    id: &str,
    ins: &Insert,
    reply: &Map<String, Value>,
) -> Result<String, String> {
    let geom = reply.get("geom").filter(|g| !g.is_null()).ok_or("the generator made no geometry")?;
    let features = doc.get_mut("features").and_then(Value::as_array_mut).ok_or("the document has no features")?;
    let f = features
        .iter_mut()
        .find(|f| f.get("id").and_then(Value::as_str) == Some(id))
        .and_then(Value::as_object_mut)
        .ok_or_else(|| format!("{id} is no longer in the document"))?;
    let own = f.get("type").and_then(Value::as_str) == Some("import")
        && f.get("generatedBy")
            .and_then(|b| b.get("plugin"))
            .and_then(Value::as_str)
            .is_some_and(|p| manifest::same_id(p, plugin));
    if !own {
        return Err(format!("{id} is not a shape this plugin made"));
    }
    f.insert("geom".into(), geom.clone());
    f.insert("solid".into(), reply.get("solid").cloned().unwrap_or(Value::Bool(true)));
    let mut by = Map::new();
    by.insert("plugin".into(), Value::from(plugin));
    by.insert("generator".into(), Value::from(ins.generator.as_str()));
    by.insert("spec".into(), ins.params.clone());
    if let Some(p) = &ins.placement {
        by.insert("placement".into(), p.clone());
    }
    f.insert("generatedBy".into(), Value::Object(by));
    Ok(id.to_owned())
}

/// The name of feature `id` in `doc`.
fn feature_name(doc: &Map<String, Value>, id: &str) -> Option<String> {
    let f = doc.get("features")?.as_array()?.iter().find(|f| f.get("id").and_then(Value::as_str) == Some(id))?;
    Some(f.get("name")?.as_str()?.to_owned())
}

fn id_name(id: &str) -> String {
    id.rsplit('.').next().unwrap_or(id).to_owned()
}

/// The import feature a generator's `reply` makes, put at the end of `doc`; its id.
pub fn insert_generated(
    doc: &mut Map<String, Value>,
    plugin: &str,
    name: &str,
    ins: &Insert,
    reply: &Map<String, Value>,
) -> Result<String, String> {
    let geom = reply.get("geom").filter(|g| !g.is_null()).ok_or("the generator made no geometry")?;
    let id = crate::tools::next_id(doc);
    let mut by = Map::new();
    by.insert("plugin".into(), Value::from(plugin));
    by.insert("generator".into(), Value::from(ins.generator.as_str()));
    by.insert("spec".into(), ins.params.clone());
    if let Some(p) = &ins.placement {
        by.insert("placement".into(), p.clone());
    }
    let f = serde_json::json!({
        "id": id,
        "type": "import",
        "format": "brep",
        "name": name,
        "geom": geom,
        "solid": reply.get("solid").cloned().unwrap_or(Value::Bool(true)),
        "generatedBy": by,
    });
    crate::tools::insert(doc, f)?;
    Ok(id)
}

/// The generateShape request of a shape.insert, stored in the engine so the feature carries a handle.
pub fn generate_request(ins: &Insert) -> Map<String, Value> {
    let mut fields = Map::new();
    fields.insert("generator".into(), Value::from(ins.generator.as_str()));
    fields.insert("params".into(), ins.params.clone());
    fields.insert("output".into(), Value::from("store"));
    if let Some(p) = &ins.placement {
        fields.insert("placement".into(), p.clone());
    }
    fields
}

/// Runs the generator in the engine, inserts its solid as one undo step, then tells the plugin how it went.
fn insert_shape(r: &Rc<Running>, ins: Insert, cx: &mut App) {
    let weak = Rc::downgrade(r);
    let asked = weak.clone();
    let reply = move |request: u64, result: Result<String, String>, cx: &mut App| {
        let Some(r) = live(&weak) else { return };
        let (ok, body) = match result {
            Ok(id) => (true, id),
            Err(why) => (false, why),
        };
        send(&r, Event::Reply(Reply { request, ok, body }), cx);
    };
    let name = if ins.label.is_empty() { ins.generator.clone() } else { r.text(&ins.label) };
    let link = viewport(cx).and_then(|v| Some((v.read(cx).session_link(None)?, v)));
    let Some((link, v)) = link else {
        return reply(ins.request, Err(NO_DOCUMENT.into()), cx);
    };
    let replaced = match &ins.replaces {
        None => None,
        Some(id) => {
            let doc = v.read(cx).doc();
            if doc.and_then(|d| generated_by(d, std::slice::from_ref(id), &r.id)).is_none() {
                v.update(cx, |v, cx| v.settle(cx));
                return reply(ins.request, Err(format!("{id} is not a shape this plugin made")), cx);
            }
            let fname = doc.and_then(|d| feature_name(d, id)).unwrap_or_else(|| id.clone());
            Some(r.filled(&ins.label, &[("name".to_owned(), fname)]))
        }
    };
    let fields = generate_request(&ins);
    let plugin = r.id.clone();
    let opened = v.read(cx).opened();
    let arriving = v.read(cx).arriving();
    cx.spawn(async move |cx| {
        let _arriving = arriving;
        let client = link.client.clone();
        let answer = cx.background_spawn(async move { client.request("generateShape", fields) }).await;
        let _ = cx.update(|cx| {
            let request = ins.request;
            if v.read(cx).opened() != opened {
                return reply(request, Err(NO_DOCUMENT.into()), cx);
            }
            if live(&asked).is_none() {
                return v.update(cx, |v, cx| v.settle(cx));
            }
            let made = match answer {
                Ok(m) => m,
                Err(e) => {
                    v.update(cx, |v, cx| v.settle(cx));
                    return reply(request, Err(if e.cancelled { CANCELLED.into() } else { e.message }), cx);
                }
            };
            let label = replaced.unwrap_or_else(|| crate::i18n::tr!("plugins.shape.step", name = &name));
            let made_id = Arc::new(Mutex::new(String::new()));
            let (got, n) = (made_id.clone(), name.clone());
            let edit = move |d: &mut Map<String, Value>| {
                let id = match &ins.replaces {
                    Some(id) => replace_generated(d, &plugin, id, &ins, &made)?,
                    None => insert_generated(d, &plugin, &n, &ins, &made)?,
                };
                *got.lock().unwrap_or_else(|e| e.into_inner()) = id;
                Ok(())
            };
            let edited = v.update(cx, |v, cx| v.edit_step(None, Some(label), edit, cx));
            match edited {
                Ok(_) => {
                    let id = made_id.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    reply(request, Ok(id), cx)
                }
                Err(why) => {
                    v.update(cx, |v, cx| v.settle(cx));
                    reply(request, Err(why), cx)
                }
            }
        });
    })
    .detach();
}

/// The panel on screen: the plugin's id and the surface its tree is rendered for.
#[derive(Default)]
pub struct OpenPanel(pub Option<(String, String)>);

impl Global for OpenPanel {}

pub(super) fn panel_shown(cx: &App) -> bool {
    cx.try_global::<OpenPanel>().is_some_and(|o| o.0.is_some())
}

/// Whether the open panel's plugin still runs, so there is something to draw.
pub(super) fn panel_drawn(cx: &App) -> bool {
    let id = cx.try_global::<OpenPanel>().and_then(|o| Some(o.0.as_ref()?.0.clone()));
    id.and_then(|id| running(cx, &id)).is_some_and(|r| !r.stopped() && super::ready(cx, interned(r.id.clone())))
}

/// Draws the open plugin panel over the workspace, beside the inspector.
pub struct PanelHost;

impl Render for PanelHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        panel(crate::shell::stage_w(window), window.viewport_size().height / px(1.), cx)
            .unwrap_or_else(|| div().into_any_element())
    }
}

/// The open panel's top, right, width and most width in a stage `stage_w` wide: under the view cube and left of the History
/// card, where the stress panel stands, nearer the edge when the window is too narrow for both. In the corner over a
/// `sheet`, which covers those.
pub fn panel_place(stage_w: f32, sheet: bool) -> (f32, f32, f32, f32) {
    use crate::shell::layout::{beside, width, zoom, Area, Part::Plugins};
    use crate::shell::view_cube::{MARGIN, SIZE};
    use crate::theme::FLOAT_GAP;
    if sheet {
        let most = (stage_w - 2. * FLOAT_GAP).max(200.);
        return (FLOAT_GAP, FLOAT_GAP, width(Plugins).min(most), most);
    }
    let (right, width, most) = beside(Plugins, stage_w);
    ((MARGIN + SIZE + FLOAT_GAP) / zoom(Area::Panels), right, width, most)
}

/// A press of a button that places: on the picked face at once, or else in the hand until the next click in the view.
/// Without a document it stays a `press`, which the plugin answers.
pub(super) fn place(
    carried: &crate::viewport::placing::Carried,
    press: &dyn Fn(&mut Window, &mut App),
    window: &mut Window,
    cx: &mut App,
) {
    let Some(v) = viewport(cx).filter(|v| v.read(cx).doc().is_some()) else { return press(window, cx) };
    if v.read(cx).armed() == Some(&carried.key) {
        v.update(cx, |v, cx| v.disarm_part(cx));
        return cx.refresh_windows();
    }
    if let Some(at) = v.read(cx).selected_placement() {
        sheet::host::dismiss(cx);
        return (carried.land)(Some(at), window, cx);
    }
    match v.update(cx, |v, cx| v.arm_part(carried.clone(), cx)) {
        Ok(()) => sheet::host::dismiss(cx),
        Err(why) => v.update(cx, |v, cx| v.say(why, cx)),
    }
    cx.refresh_windows();
}

/// Ends what a panel put in the hand, since its button to end it is gone.
fn let_go(cx: &mut App) {
    if let Some(v) = viewport(cx).filter(|v| v.read(cx).placing()) {
        v.update(cx, |v, cx| v.disarm_part(cx));
    }
}

fn let_go_of(id: &str, cx: &mut App) {
    let open = cx.try_global::<OpenPanel>().and_then(|o| o.0.as_ref());
    if open.is_some_and(|(of, _)| manifest::same_id(of, id)) {
        let_go(cx);
    }
}

/// The panel's X: takes it off the screen and tells its plugin.
pub(super) fn dismiss_panel(cx: &mut App) {
    let Some((id, surface)) = cx.default_global::<OpenPanel>().0.take() else { return };
    let_go(cx);
    tell_closed(&id, surface, cx);
    cx.refresh_windows();
}

/// A panel this tall keeps its head and scrolls only the part of its tree that says so.
const PIN_H: f32 = 600.;

fn panel(stage_w: f32, window_h: f32, cx: &mut App) -> Option<AnyElement> {
    use crate::shell::layout::{self, Edge, Part};
    use crate::theme::{ActiveTheme as _, FLOAT_GAP, FS_BODY, S_2, S_4, W_SEMIBOLD};
    let (id, surface) = cx.try_global::<OpenPanel>()?.0.clone()?;
    let r = running(cx, &id).filter(|r| !r.stopped() && super::ready(cx, interned(r.id.clone())))?;
    let t = cx.theme().clone();
    let tree = r.tree(&surface)?;
    let hosted = layout::hosted(Part::Plugins);
    let (top, right, width, most) = match hosted {
        true => (0., 0., layout::width(Part::Plugins), 0.),
        false => panel_place(stage_w, sheet::host::is_open(cx)),
    };
    let title = tree.label.as_deref().map_or_else(|| r.name.borrow().clone(), |k| r.text(k));
    let z = layout::zoom(layout::Area::Panels);
    let foot = (crate::shell::status::reach().as_f32() + layout::bar()) / z;
    let tall = !hosted && !crate::ui::compact::on() && window_h - top - foot >= PIN_H && scrolls(&tree);
    let body = surface_element(&r, &surface, &tree, (tall, crate::ui::compact::card_w(width)), &t, cx);
    let close = crate::ui::icon_button(
        &t,
        ElementId::Name(format!("plugin-panel:{id}:close").into()),
        "close",
        28.,
        14.,
        t.text_mute,
    )
    .on_click(move |_, _, cx| dismiss_panel(cx));
    let head = div()
        .flex()
        .items_center()
        .justify_between()
        .child(crate::ui::text(&t, FS_BODY).font_weight(W_SEMIBOLD).text_color(t.accent_hot).child(title))
        .child(close);
    let scroll = div()
        .id(ElementId::Name(format!("plugin-panel:{id}:body").into()))
        .flex()
        .flex_col()
        .min_h_0()
        .when(!tall, |d| d.overflow_y_scroll())
        .child(body);
    let place = match crate::ui::compact::on() {
        true => crate::shell::sheets::stand(div()),
        false => div()
            .absolute()
            .top(px(top))
            .right(px(right))
            .bottom(crate::shell::status::reach() / z + px(FLOAT_GAP))
            .w(px(width))
            .flex()
            .flex_col(),
    };
    // The rail's labels on a phone and a white page would show through the wash other cards have.
    let card = crate::ui::solid_card(&t).bg(t.float_bg_solid.opaque());
    let jobs = calls::show::jobs(&r, "panel", &t);
    let card = card.max_h_full().min_h_0().p(px(S_4)).gap(px(S_2));
    let card = card.child(layout::handle(Part::Plugins, head)).child(scroll).children(jobs);
    if hosted {
        let card = layout::fitted(Part::Plugins, card.w(px(width)));
        return Some(layout::frame(Part::Plugins, div().child(card)).into_any_element());
    }
    let card = match crate::ui::compact::on() {
        true => card,
        false => layout::wrap(card, layout::edge(Part::Plugins, Edge::Left, width, most, cx)),
    };
    Some(place.child(card).into_any_element())
}

/// The open panel's surface and tree, for tests.
#[cfg(test)]
pub(super) fn open_panel(cx: &App) -> Option<(String, Rc<ui_tree::Node>)> {
    let (id, surface) = cx.try_global::<OpenPanel>()?.0.clone()?;
    let tree = running(cx, &id)?.tree(&surface)?;
    Some((surface, tree))
}

/// Sends the package `id` a change of one of its settings, as its row in Preferences does.
#[cfg(test)]
pub(super) fn change_setting(id: &str, node: &str, value: Value, cx: &mut App) {
    let e = UiEvent {
        surface: SETTINGS_SURFACE.into(),
        node: node.into(),
        action: "change".into(),
        value: value.to_string(),
    };
    send(&running(cx, id).expect("it runs"), Event::Ui(e), cx);
}

fn start_tool(r: &Running, ty: &str, cx: &mut App) {
    // Standard Thread uses the host's measured round face and writes the portable thread feature.
    if super::manifest::same_id(&r.id, "FundaCAD.Screws") && ty == crate::tools::thread::standard::COMMAND {
        let Some(v) = viewport(cx) else { return };
        if v.read(cx).doc().is_some() && v.read(cx).body_count() == 0 {
            return crate::overlay::toast(cx, crate::overlay::Toast::info(r.text("thread.needsBody")));
        }
        return crate::shell::start_tool(&v, &crate::tools::thread::standard::TOOL, cx);
    }
    if !may_start(&r.feature_types, ty) {
        return log::warn!("plugin {}: tool.start({ty}) names a feature type it does not declare", r.id);
    }
    let Some(form) = super::forms::form(ty) else {
        return log::warn!("plugin {}: tool.start({ty}) has no ui/{ty}.json form", r.id);
    };
    let Some(v) = viewport(cx) else { return };
    if form.needs_body() && v.read(cx).doc().is_some() && v.read(cx).body_count() == 0 {
        let note = crate::i18n::tr!("plugins.form.needBody", name = form.tool.label);
        return crate::overlay::toast(cx, crate::overlay::Toast::info(note));
    }
    let up = v.read(cx).inspecting().shade.up;
    super::forms::set_build_direction(crate::inspect::overhang::DIRECTIONS[up.min(5)]);
    if form.at_once {
        crate::shell::start_tool_at_once(&v, &form.tool, cx);
    } else {
        crate::shell::start_tool(&v, &form.tool, cx);
    }
}

pub(super) fn live(weak: &Weak<Running>) -> Option<Rc<Running>> {
    weak.upgrade().filter(|r| !r.stopped())
}

pub fn has_settings(cx: &App, id: &str) -> bool {
    running(cx, id).is_some_and(|r| r.settings_tree().is_some())
}

pub fn settings(cx: &mut App, id: &str, t: &crate::theme::Theme) -> Option<AnyElement> {
    let r = running(cx, id)?;
    let tree = r.settings_tree()?;
    let width = crate::ui::compact::card_w(crate::ui::tokens::PLUGIN_PANEL_W);
    Some(surface_element(&r, SETTINGS_SURFACE, &tree, (false, width), t, cx))
}

/// A surface's tree drawn over the host's copy of its values, every change sent to the plugin. `tall` as in
/// `draw::Placing`, `width` as in `draw::Surface`.
fn surface_element(
    r: &Rc<Running>,
    surface: &str,
    tree: &ui_tree::Node,
    (tall, width): (bool, f32),
    t: &crate::theme::Theme,
    cx: &App,
) -> AnyElement {
    let mut values = r.values.borrow().get(surface).cloned().unwrap_or_default();
    tree.defaults(&mut values);
    tree.held(&mut values);
    r.values.borrow_mut().insert(surface.into(), values.clone());
    let fields: BTreeMap<String, String> =
        collect_fields(tree).into_iter().map(|(node, field)| (node.to_owned(), field.to_owned())).collect();
    let rr = r.clone();
    let sf = surface.to_owned();
    let emit: draw::Emit = Rc::new(move |a: draw::Action, _w, cx| {
        if let Some(field) = fields.get(&a.node).filter(|_| a.action == "change") {
            rr.values.borrow_mut().entry(sf.clone()).or_default().insert(field.clone(), a.value.clone());
        }
        let e = UiEvent { surface: sf.clone(), node: a.node, action: a.action.into(), value: a.value.to_string() };
        send(&rr, Event::Ui(e), cx);
        cx.refresh_windows();
    });
    let key = format!("{}:{surface}", r.id);
    let shown = tree.shape().filter(|a| r.generators.contains(&a.generator)).cloned();
    let part = shown.is_some().then(|| {
        let weak = Rc::downgrade(r);
        Rc::new(move |cx: &App| super::shapes::made(live(&weak)?.shape.borrow().as_ref()?, cx)) as super::shapes::Part
    });
    if shown.is_some() {
        *r.shape.borrow_mut() = shown;
    }
    let armed = viewport(cx).and_then(|v| v.read(cx).armed().cloned());
    let placing = draw::Placing { part, armed, tall };
    let strings = r.strings.borrow();
    let surface = draw::Surface { key: &key, strings: &strings, values: &values, emit, placing, width };
    draw::draw(t, tree, &surface)
}

fn scrolls(tree: &ui_tree::Node) -> bool {
    tree.children().iter().any(|c| matches!(c.kind, ui_tree::Kind::Scroll(_)))
}

fn collect_fields(n: &ui_tree::Node) -> Vec<(&str, &str)> {
    let mut out: Vec<(&str, &str)> = n.field().map(|f| (n.id.as_str(), f)).into_iter().collect();
    for c in n.children() {
        out.extend(collect_fields(c));
    }
    out
}
