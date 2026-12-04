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

use super::logic::{Event, Logic, NoDocument, Outbox, Setup, UiEvent};
use super::ui_tree::{self, draw, Strings};
use super::{manifest, Found};
use crate::commands::Group;
use crate::i18n::Label;

pub const SETTINGS_SURFACE: &str = "settings";

type Tree = Option<Rc<ui_tree::Node>>;

pub struct Running {
    pub id: String,
    /// None once the plugin is stopped, which frees its instance even while a command or timer still holds this.
    logic: RefCell<Option<Logic>>,
    strings: Strings,
    values: RefCell<BTreeMap<String, Map<String, Value>>>,
    /// The settings tree last rendered, None when it has to be rendered again.
    tree: RefCell<Option<Tree>>,
}

impl Running {
    fn new(id: String, logic: Logic, strings: Strings) -> Running {
        Running { id, logic: RefCell::new(Some(logic)), strings, values: RefCell::default(), tree: RefCell::default() }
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
fn interned(s: String) -> &'static str {
    static SEEN: std::sync::Mutex<BTreeSet<&'static str>> = std::sync::Mutex::new(BTreeSet::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(s) = seen.get(s.as_str()) {
        return s;
    }
    let leaked: &'static str = Box::leak(s.into_boxed_str());
    seen.insert(leaked);
    leaked
}

fn start_one(f: &Found) -> Result<Running, String> {
    let (Some(dir), Some(path)) = (&f.dir, &f.manifest.logic) else { return Err("no logic.wasm".into()) };
    if !super::package::logic_path_ok(path) {
        return Err(format!("{path} is not a plain .wasm path"));
    }
    super::package::files_unchanged(dir, &f.manifest)?;
    let bytes = std::fs::read(dir.join(path)).map_err(|e| format!("{path}: {e}"))?;
    let id = f.manifest.id.clone();
    let setup = Setup {
        id: id.clone(),
        grants: f.manifest.grants.iter().cloned().collect(),
        assets: Some(dir.join("assets")).filter(|d| d.is_dir()),
        settings: crate::settings::config_dir().map(|c| c.join("plugin-data").join(&id).join("settings.json")),
        broker: Box::new(NoDocument),
    };
    let mut logic = Logic::load(&bytes, setup)?;
    let lang = crate::i18n::language();
    logic.activate(&lang)?;
    Ok(Running::new(id, logic, Strings::read(dir, &lang)))
}

/// Starts the packages that are on and not running, stops the ones switched off or gone. A package whose logic does
/// not start says why on its row.
pub fn sync(found: &mut [Found], off: &BTreeSet<String>, cx: &mut App) {
    let safe = crate::safe_mode::active().is_some();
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
    let Some((result, out)) = r.event(&event) else { return };
    if let Err(why) = result {
        crate::overlay::toast(cx, crate::overlay::Toast::info(crate::i18n::tr!("plugins.logicStopped", why = why)));
    }
    apply(r, out, cx);
}

fn apply(r: &Rc<Running>, out: Outbox, cx: &mut App) {
    let plugin = interned(r.id.clone());
    for (cmd, label) in out.commands {
        let full = interned(format!("{}.{cmd}", r.id));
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
    // tool.start and param.set reach the document with feature forms (plugins-v2.md migration slice 6).
    for ty in out.tools {
        log::warn!("plugin {}: tool.start({ty}) is not hosted yet", r.id);
    }
    for (name, _) in out.param_sets {
        log::warn!("plugin {}: param.set({name}) is not hosted yet", r.id);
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
