//! The packages whose logic.wasm runs: one instance per installed plugin that is on, its commands in the palette and
//! its settings section under its row in Preferences, drawn from the tree it renders.

#[cfg(test)]
#[path = "running_tests.rs"]
mod tests;

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};
use std::time::Duration;

use gpui::*;
use serde_json::{Map, Value};

use std::sync::{Arc, Mutex};

use super::logic::{Broker, Event, Logic, Outbox, Setup, UiEvent};
use super::ui_tree::{self, draw, Strings};
use super::{manifest, Found};
use crate::commands::Group;
use crate::i18n::Label;

pub const SETTINGS_SURFACE: &str = "settings";

/// The workspace's viewport, whose document the plugins read and write.
pub struct HostViewport(pub WeakEntity<crate::viewport::Viewport>);

impl Global for HostViewport {}

fn viewport(cx: &App) -> Option<Entity<crate::viewport::Viewport>> {
    cx.try_global::<HostViewport>()?.0.upgrade()
}

/// The open document and selection as they stood when the call began, what `doc.read`, `param.get` and
/// `selection.get` answer from inside it.
#[derive(Default)]
pub struct Snapshot {
    pub doc: Option<Map<String, Value>>,
    pub selection: Vec<Value>,
}

pub struct OpenDocument(pub Arc<Mutex<Snapshot>>);

const NO_DOCUMENT: &str = "no document is open";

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
    strings: Strings,
    values: RefCell<BTreeMap<String, Map<String, Value>>>,
    /// The settings tree last rendered, None when it has to be rendered again.
    tree: RefCell<Option<Tree>>,
}

impl Running {
    fn new(id: String, logic: Logic, strings: Strings, doc: Arc<Mutex<Snapshot>>) -> Running {
        Running {
            id,
            feature_types: Vec::new(),
            doc,
            logic: RefCell::new(Some(logic)),
            strings,
            values: RefCell::default(),
            tree: RefCell::default(),
        }
    }

    /// Takes the document as it stands, for the call about to run.
    fn see(&self, cx: &App) {
        let (doc, selection) = viewport(cx).map_or((None, Vec::new()), |v| {
            let v = v.read(cx);
            (v.doc().cloned(), v.selection().picks.iter().filter_map(crate::selection::Pick::selector).collect())
        });
        *self.doc.lock().unwrap_or_else(|e| e.into_inner()) = Snapshot { doc, selection };
    }

    fn stopped(&self) -> bool {
        self.logic.borrow().as_ref().is_none_or(|l| l.dead().is_some())
    }

    fn stop(&self) {
        let logic = self.logic.borrow_mut().take();
        if let Some(mut l) = logic {
            l.deactivate();
        }
        self.tree.replace(None);
    }

    fn take_outbox(&self) -> Outbox {
        self.logic.borrow_mut().as_mut().map(Logic::take_outbox).unwrap_or_default()
    }

    /// Sends an event and takes what it asked of the app, None once the plugin is stopped.
    fn event(&self, event: &Event) -> Option<(Result<(), String>, Outbox)> {
        let mut logic = self.logic.borrow_mut();
        let l = logic.as_mut()?;
        let result = l.on_event(event);
        let out = l.take_outbox();
        self.tree.replace(None);
        Some((result, out))
    }

    /// The settings tree the plugin renders, None when it renders nothing or something the host refuses.
    fn settings_tree(&self) -> Tree {
        if let Some(tree) = self.tree.borrow().clone() {
            return tree;
        }
        let json = self.logic.borrow_mut().as_mut().and_then(|l| l.render(SETTINGS_SURFACE).ok());
        let tree = json.filter(|j| !j.trim().is_empty()).and_then(|j| {
            ui_tree::parse(&j).map_err(|e| log::warn!("plugin {}: its settings tree is refused: {e}", self.id)).ok()
        });
        let tree = tree.map(Rc::new);
        self.tree.replace(Some(tree.clone()));
        tree
    }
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

fn start_one(f: &Found) -> Result<Running, String> {
    let doc = Arc::new(Mutex::new(Snapshot::default()));
    let bytes = logic_bytes(f)?;
    let Some(dir) = &f.dir else { return Err("no logic.wasm".into()) };
    let id = f.manifest.id.clone();
    let setup = Setup {
        id: id.clone(),
        grants: f.manifest.grants.iter().cloned().collect(),
        assets: Some(dir.join("assets")).filter(|d| d.is_dir()),
        settings: crate::settings::config_dir().map(|c| c.join("plugin-data").join(&id).join("settings.json")),
        broker: Box::new(OpenDocument(doc.clone())),
    };
    let mut logic = Logic::load(&bytes, setup)?;
    let lang = crate::i18n::language();
    logic.activate(&lang)?;
    let mut r = Running::new(id, logic, Strings::read(dir, &lang), doc);
    r.feature_types = f.manifest.feature_types.clone();
    Ok(r)
}

/// Starts the packages that are on and not running, stops the ones switched off or gone. A package whose logic does
/// not start says why on its row.
pub fn sync(found: &mut [Found], off: &BTreeSet<String>, cx: &mut App) {
    let safe = crate::safe_mode::active().is_some();
    let lang = crate::i18n::language();
    for f in found.iter().filter(|f| !f.native) {
        let Some(dir) = &f.dir else { continue };
        for k in super::forms::read(dir, &f.manifest.feature_types, &lang) {
            if let Err(why) = k.and_then(super::forms::register) {
                log::warn!("plugin {}: a feature form is refused: {why}", f.manifest.id);
            }
        }
    }
    let wanted = |f: &Found| !safe && !f.native && f.manifest.logic.is_some() && !off.contains(&f.manifest.id);
    let mut keep = Vec::new();
    for r in std::mem::take(&mut cx.default_global::<Packages>().0) {
        if found.iter().any(|f| wanted(f) && manifest::same_id(&f.manifest.id, &r.id)) {
            keep.push(r);
        } else {
            r.stop();
        }
    }
    let mut started = Vec::new();
    for f in found.iter_mut().filter(|f| wanted(f)) {
        if keep.iter().any(|r| manifest::same_id(&r.id, &f.manifest.id)) {
            continue;
        }
        match start_one(f) {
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
}

fn running(cx: &App, id: &str) -> Option<Rc<Running>> {
    cx.try_global::<Packages>()?.0.iter().find(|r| manifest::same_id(&r.id, id)).cloned()
}

/// Sends an event, then does what the call asked of the app.
pub fn send(r: &Rc<Running>, event: Event, cx: &mut App) {
    r.see(cx);
    let Some((result, out)) = r.event(&event) else { return };
    if let Err(why) = result {
        crate::overlay::toast(cx, crate::overlay::Toast::info(crate::i18n::tr!("plugins.logicStopped", why = why)));
    }
    apply(r, out, cx);
}

fn apply(r: &Rc<Running>, out: Outbox, cx: &mut App) {
    let plugin = interned(r.id.clone());
    for (cmd, label) in out.commands {
        let full = interned(super::command_id(&r.id, &cmd));
        let text: SharedString = r.strings.t(&label).to_owned().into();
        let weak = Rc::downgrade(r);
        crate::commands::register(cx, full, Label::Text(text), Group::Tools, move |_, cx| {
            if let Some(r) = live(&weak).filter(|_| super::ready(cx, plugin)) {
                send(&r, Event::Command(cmd.clone()), cx);
            }
        });
        let weak = Rc::downgrade(r);
        crate::commands::set_enabled(cx, full, move |cx| super::ready(cx, plugin) && live(&weak).is_some());
    }
    for note in out.notes {
        crate::overlay::toast(cx, crate::overlay::Toast::info(r.strings.t(&note).to_owned()));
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
    if out.invalidated.contains(SETTINGS_SURFACE) {
        r.tree.replace(None);
    }
    if !out.invalidated.is_empty() {
        cx.refresh_windows();
    }
}

fn start_tool(r: &Running, ty: &str, cx: &mut App) {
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
    crate::shell::start_tool(&v, &form.tool, cx);
}

fn live(weak: &Weak<Running>) -> Option<Rc<Running>> {
    weak.upgrade().filter(|r| !r.stopped())
}

pub fn has_settings(cx: &App, id: &str) -> bool {
    running(cx, id).is_some_and(|r| r.settings_tree().is_some())
}

pub fn settings(cx: &mut App, id: &str, t: &crate::theme::Theme) -> Option<AnyElement> {
    let r = running(cx, id)?;
    let tree = r.settings_tree()?;
    let mut values = r.values.borrow().get(SETTINGS_SURFACE).cloned().unwrap_or_default();
    tree.defaults(&mut values);
    r.values.borrow_mut().insert(SETTINGS_SURFACE.into(), values.clone());
    let fields: BTreeMap<String, String> =
        collect_fields(&tree).into_iter().map(|(node, field)| (node.to_owned(), field.to_owned())).collect();
    let rr = r.clone();
    let emit: draw::Emit = Rc::new(move |a: draw::Action, _w, cx| {
        if let Some(field) = fields.get(&a.node).filter(|_| a.action == "change") {
            rr.values.borrow_mut().entry(SETTINGS_SURFACE.into()).or_default().insert(field.clone(), a.value.clone());
        }
        let e = UiEvent {
            surface: SETTINGS_SURFACE.into(),
            node: a.node,
            action: a.action.into(),
            value: a.value.to_string(),
        };
        send(&rr, Event::Ui(e), cx);
        cx.refresh_windows();
    });
    let surface = draw::Surface { key: &r.id, strings: &r.strings, values: &values, emit };
    Some(draw::draw(t, &tree, &surface))
}

fn collect_fields(n: &ui_tree::Node) -> Vec<(&str, &str)> {
    let mut out: Vec<(&str, &str)> = n.field().map(|f| (n.id.as_str(), f)).into_iter().collect();
    for c in n.children() {
        out.extend(collect_fields(c));
    }
    out
}
