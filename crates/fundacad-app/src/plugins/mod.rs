//! The plugin host. A plugin is a folder with FundaCAD 1's manifest.json. Its geometry, a WebAssembly component, runs
//! in the engine as before; its window side, Vue in FundaCAD 1, is a native module here behind the same manifest, so
//! the bundled ones are ported to Rust and a third party plugin's manifest and geometry still load.

pub mod browse;
mod calls;
pub mod catalog;
#[cfg_attr(not(feature = "dev-plugins"), allow(dead_code))]
mod device_tick;
pub(crate) mod extra_params;
pub mod features;
pub mod forms;
#[cfg_attr(not(feature = "dev-plugins"), allow(dead_code))]
pub mod gamepad;
#[cfg(test)]
mod gears;
pub mod icons;
mod ledger;
pub mod logic;
pub mod manager;
pub mod manifest;
pub mod navigation;
pub mod offers;
#[cfg_attr(not(feature = "dev-plugins"), allow(dead_code))]
mod onshape;
#[cfg(test)]
mod organic;
mod own_keys;
pub mod package;
#[cfg_attr(not(feature = "dev-plugins"), allow(dead_code))]
pub mod printing;
pub(crate) use printing::project;
#[cfg(test)]
#[path = "reset_tests.rs"]
mod reset_tests;
mod running;
#[cfg_attr(not(feature = "dev-plugins"), allow(dead_code))]
#[cfg(test)]
mod screws;
pub mod shapes;
pub mod sheet;
#[cfg_attr(not(feature = "dev-plugins"), allow(dead_code))]
pub mod spacemouse;
#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
#[cfg(test)]
mod texture;
mod throttle;
#[cfg(test)]
#[allow(dead_code, reason = "the native as it was, which the package forms are held to")]
mod toolbox;
pub mod ui_tree;
pub mod view_hook;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use fundacad_client::{Doc, WorkerCommand};
use gpui::*;

use crate::commands::Group;
use crate::viewport::Viewport;
pub use manager::open_package;
pub use manifest::Manifest;

/// The ids switched off, FundaCAD 1's `fundacad.plugins`.
pub const DISABLED_KEY: &str = "plugins";
/// Every id the host has met, so one that is off by default is switched off once and the person's choice then holds.
pub const SEEN_KEY: &str = "pluginsSeen";
/// The engine reads these two beside each plugin of a root that keeps records (fundacad-geom plugins/mod.rs).
const DISABLED_FILE: &str = "disabled_ids.json";
const RECORD_FILE: &str = "installed.json";
const PLUGIN_DIR_ENV: &str = "FUNDACAD_PLUGIN_DIR";
/// Where the engine reads the plugins shipped beside the exe, records free (fundacad-geom plugins/mod.rs).
const SHIPPED_ENV: &str = "FUNDACAD_SHIPPED_PLUGIN_DIR";
/// Set once the Navigation plugin's switch was carried over to Preferences, Navigation.
pub const NAVIGATION_MOVED_KEY: &str = "navigationMoved";
const NAVIGATION_ID: &str = "FundaCAD.Navigation";

/// Mouse and keys was the FundaCAD.Navigation plugin, and off it meant the right button preset with no radial menu.
/// Those who had it off keep that once it is core: the preset and the ring, None when nothing is to write.
pub fn navigation_moved(disabled: &[String], migrated: bool) -> Option<(navigation::table::Preset, bool)> {
    (!migrated && disabled.iter().any(|d| manifest::same_id(d, NAVIGATION_ID)))
        .then_some((navigation::table::Preset::Right, false))
}

/// A folder plugins are read from. With `records`, a plugin counts only beside the consent record the install wrote.
#[derive(Clone, Debug, PartialEq)]
pub struct Root {
    pub dir: PathBuf,
    pub records: bool,
}

/// A plugin whose window side is compiled in. `install` registers its commands and contributions and returns the view
/// it draws over the workspace.
pub struct Native {
    pub manifest: &'static str,
    pub install: fn(&Entity<Viewport>, &mut Window, &mut App) -> AnyView,
    /// Drawn under its row in Preferences, Plugins, while it is on.
    pub settings: Option<fn(&crate::theme::Theme, &App) -> AnyElement>,
    /// Sets them back to their defaults.
    pub reset: Option<fn(&mut App)>,
}

/// Extra Parameters is core and the only one a release build carries. The rest wait for the package host to run their
/// window side, and until then are compiled in with the `dev-plugins` feature only.
const NATIVES: &[Native] = &[
    extra_params::NATIVE,
    #[cfg(feature = "dev-plugins")]
    onshape::NATIVE,
    #[cfg(feature = "dev-plugins")]
    printing::NATIVE,
    #[cfg(feature = "dev-plugins")]
    spacemouse::NATIVE,
    #[cfg(feature = "dev-plugins")]
    gamepad::NATIVE,
];

/// The rail tools plugins add to the application's groups, hidden while their plugin is off.
pub const RAIL_TOOLS: &[&str] =
    &["texture", "node-body", "fasteners", "standard-thread", "gear", "belt-pulley", "printed-bearing", "drawing"];

/// A package command that keeps the id a rail tool or a native command had, so the rail, palette and shortcuts
/// find it: (plugin id, its command, that id).
pub const RAIL_ALIASES: &[(&str, &str, &str)] = &[
    ("FundaCAD.Drawings", "drawing", "drawing"),
    ("FundaCAD.Texture", "texture", "texture"),
    ("FundaCAD.Screws", "fasteners", "fasteners"),
    ("FundaCAD.Screws", "standard-thread", "standard-thread"),
    ("FundaCAD.Organic", "node-body", "node-body"),
    ("FundaCAD.Gears", "gear", "gear"),
    ("FundaCAD.Gears", "belt-pulley", "belt-pulley"),
    ("FundaCAD.Gears", "printed-bearing", "printed-bearing"),
    ("FundaCAD.Printing", "open-in-slicer", "open-in-slicer"),
    ("FundaCAD.Printing", "update-in-slicer", "update-in-slicer"),
    ("FundaCAD.PrintToolbox", "print-teardrop", "print-teardrop"),
    ("FundaCAD.PrintToolbox", "print-roof-bridge", "print-roof-bridge"),
    ("FundaCAD.PrintToolbox", "print-counterbore-bridge", "print-counterbore-bridge"),
    ("FundaCAD.PrintToolbox", "print-sacrificial-layer", "print-sacrificial-layer"),
    ("FundaCAD.PrintToolbox", "print-thread-ribs", "print-thread-ribs"),
    ("FundaCAD.PrintToolbox", "print-zip-tie-channel", "print-zip-tie-channel"),
    ("FundaCAD.PrintToolbox", "print-elephant-foot-chamfer", "print-elephant-foot-chamfer"),
    ("FundaCAD.PrintToolbox", "print-vertical-fillet", "print-vertical-fillet"),
    ("FundaCAD.PrintToolbox", "print-lip-groove", "print-lip-groove"),
    ("FundaCAD.PrintToolbox", "print-screw-boss", "print-screw-boss"),
    ("FundaCAD.PrintToolbox", "print-snap-hook", "print-snap-hook"),
];

/// The palette id of a package's command, the rail tool's own id when it stands in for one.
pub fn command_id(plugin: &str, cmd: &str) -> String {
    RAIL_ALIASES
        .iter()
        .find(|(p, c, _)| manifest::same_id(p, plugin) && *c == cmd)
        .map_or_else(|| format!("{plugin}.{cmd}"), |(_, _, rail)| (*rail).to_owned())
}

fn native(id: &str) -> Option<&'static Native> {
    NATIVES.iter().find(|n| Manifest::parse(n.manifest).is_ok_and(|m| manifest::same_id(&m.id, id)))
}

/// The settings a native plugin draws under its row.
pub fn settings_of(id: &str) -> Option<fn(&crate::theme::Theme, &App) -> AnyElement> {
    native(id).and_then(|n| n.settings)
}

/// Whether [`reset_settings`] has something to do for `id`.
pub fn resets(id: &str) -> bool {
    native(id).is_none_or(|n| n.reset.is_some())
}

/// Sets a plugin's settings back to its defaults. A package starts again without them, as it did after its install.
pub fn reset_settings(cx: &mut App, id: &str) -> Result<(), String> {
    if let Some(reset) = native(id).and_then(|n| n.reset) {
        reset(cx);
        return Ok(());
    }
    running::stop(id, cx);
    let gone = running::forget_settings(id);
    let host = cx.default_global::<Host>();
    let (off, mut found) = (host.off.clone(), std::mem::take(&mut host.found));
    running::sync(&mut found, &off, cx);
    cx.default_global::<Host>().found = found;
    cx.refresh_windows();
    gone
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub manifest: Manifest,
    /// Its folder on disk, where the engine finds its geometry. None for a native one shipped without a folder.
    pub dir: Option<PathBuf>,
    pub native: bool,
    /// Why it does not load, shown in the list.
    pub problem: Option<String>,
    /// From a root without records, so part of the app's own install: its logic runs without an install record.
    pub shipped: bool,
}

impl Found {
    /// Whether what it adds can run: its geometry component is on disk when the manifest names one, and it has a
    /// window side, compiled in, when it has no geometry.
    pub fn runs(&self) -> bool {
        match (&self.manifest.geometry_wasm, &self.dir) {
            (Some(wasm), Some(dir)) => dir.join(wasm).is_file(),
            (Some(_), None) => false,
            (None, Some(dir)) if !self.native => self.manifest.logic.as_ref().is_some_and(|l| dir.join(l).is_file()),
            (None, _) => self.native,
        }
    }

    /// What it adds to the engine, for the list.
    pub fn engine_part(&self) -> Option<String> {
        let m = &self.manifest;
        let mut parts = Vec::new();
        if !m.feature_types.is_empty() {
            parts.push(crate::i18n::tr!("plugins.engine.features", list = m.feature_types.join(", ")));
        }
        if !m.shape_generators.is_empty() {
            parts.push(crate::i18n::tr!("plugins.engine.shapes", list = m.shape_generators.join(", ")));
        }
        if !m.exporters.is_empty() {
            parts.push(crate::i18n::tr!("plugins.engine.exports", list = m.exporters.join(", ")));
        }
        (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
    }
}

/// The user's own plugins, beside the settings.
pub fn user_root() -> Option<PathBuf> {
    crate::settings::config_dir().map(|d| d.join("plugins"))
}

fn checkout_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins")
}

/// The engine's order: FUNDACAD_PLUGIN_DIR, the user's folder, a `dev-plugins` build's plugins/ beside its exe, then a
/// debug build's checkout plugins/. The last two hold only what FundaCAD ships and so need no records.
pub fn roots() -> Vec<Root> {
    let env = std::env::var_os(PLUGIN_DIR_ENV).filter(|d| !d.is_empty()).map(PathBuf::from);
    let checkout = cfg!(debug_assertions).then(checkout_root);
    roots_from(env.into_iter().chain(user_root()), shipped_root(), checkout)
}

fn roots_from(
    dirs: impl IntoIterator<Item = PathBuf>,
    shipped: Option<PathBuf>,
    checkout: Option<PathBuf>,
) -> Vec<Root> {
    let mut out: Vec<Root> = Vec::new();
    let repo = checkout_root();
    for dir in dirs {
        if !out.iter().any(|r| same_dir(&r.dir, &dir)) {
            // The engine never reads the checkout's switches, its plugins/ holds only what FundaCAD ships.
            let records = !same_dir(&dir, &repo);
            out.push(Root { dir, records });
        }
    }
    for dir in shipped.into_iter().chain(checkout) {
        if !out.iter().any(|r| same_dir(&r.dir, &dir)) {
            out.push(Root { dir, records: false });
        }
    }
    out
}

/// The plugins/ folder beside the exe, which only a `dev-plugins` build reads.
fn shipped_root() -> Option<PathBuf> {
    shipped_beside(&std::env::current_exe().ok()?, cfg!(feature = "dev-plugins"))
}

fn shipped_beside(exe: &Path, compiled: bool) -> Option<PathBuf> {
    let dir = exe.parent()?.join("plugins");
    (compiled && dir.is_dir()).then_some(dir)
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// The install record covers the manifest when the grants agreed to equal the ones asked for now, as sets.
fn consented(dir: &Path, m: &Manifest) -> bool {
    let Some(record) =
        std::fs::read(dir.join(RECORD_FILE)).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
    else {
        return false;
    };
    let Some(agreed) = record.pointer("/consented/grants").and_then(serde_json::Value::as_array) else {
        return false;
    };
    let agreed: BTreeSet<&str> = agreed.iter().filter_map(serde_json::Value::as_str).collect();
    agreed == m.grants.iter().map(String::as_str).collect()
}

/// The natives first, then every folder of every root. The first plugin with an id wins; a folder with a native's id
/// lends it its geometry.
pub fn discover(roots: &[Root], natives: &[&str]) -> Vec<Found> {
    let mut out: Vec<Found> = natives
        .iter()
        .filter_map(|m| {
            Manifest::parse(m).map_err(|e| log::warn!("a native plugin's manifest does not read: {e}")).ok()
        })
        .map(|manifest| Found { manifest, dir: None, native: true, problem: None, shipped: false })
        .collect();
    for root in roots {
        let Ok(rd) = std::fs::read_dir(&root.dir) else { continue };
        let mut dirs: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.is_dir()).collect();
        dirs.sort();
        for dir in dirs {
            let folder = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
            // Bundles nobody has agreed to yet are unpacked into .inspect- and .staging- folders.
            if folder.starts_with('.') {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(dir.join("manifest.json")) else { continue };
            let manifest = match Manifest::parse(&text) {
                Ok(m) => m,
                Err(why) => {
                    let id = if manifest::id_ok(&folder) { folder.clone() } else { "Unknown.Plugin".to_owned() };
                    let m = Manifest {
                        id,
                        name: folder.clone(),
                        version: "0".into(),
                        kind: "panel".into(),
                        enabled_by_default: true,
                        ..Default::default()
                    };
                    out.push(Found {
                        manifest: m,
                        dir: Some(dir),
                        native: false,
                        problem: Some(why),
                        shipped: !root.records,
                    });
                    continue;
                }
            };
            if root.records && !consented(&dir, &manifest) {
                continue;
            }
            for why in &manifest.faults {
                log::warn!("plugin {}: {why}", manifest.id);
            }
            match out.iter_mut().find(|f| manifest::same_id(&f.manifest.id, &manifest.id)) {
                Some(f) if f.native && f.dir.is_none() => {
                    f.dir = Some(dir);
                    f.manifest.geometry_wasm = manifest.geometry_wasm;
                    f.manifest.feature_types = manifest.feature_types;
                    f.manifest.shape_generators = manifest.shape_generators;
                    f.manifest.exporters = manifest.exporters;
                }
                Some(_) => {}
                None => {
                    let problem = if manifest.kind == "package" {
                        None
                    } else {
                        manifest.geometry_wasm.is_none().then(|| crate::i18n::t("plugins.engine.fc1Only"))
                    };
                    out.push(Found { manifest, dir: Some(dir), native: false, problem, shipped: !root.records });
                }
            }
        }
    }
    out
}

/// The ids switched off: the person's list, plus every plugin met for the first time that is off by default.
pub fn settle_disabled(found: &[Found], disabled: &[String], seen: &[String]) -> (BTreeSet<String>, Vec<String>) {
    let mut off: BTreeSet<String> = disabled.iter().cloned().collect();
    let mut seen: Vec<String> = seen.to_vec();
    for f in found {
        let id = &f.manifest.id;
        if !seen.iter().any(|s| manifest::same_id(s, id)) {
            if !f.manifest.enabled_by_default {
                off.insert(id.clone());
            }
            seen.push(id.clone());
        }
    }
    (off, seen)
}

/// Written whole and renamed into place, as the engine reads a missing list as every plugin off.
pub fn write_disabled(dir: &Path, off: &BTreeSet<String>) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let ids: Vec<&String> = off.iter().collect();
    let text = serde_json::to_string(&ids).map_err(|e| e.to_string())?;
    let tmp = dir.join(format!("{DISABLED_FILE}.tmp"));
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, dir.join(DISABLED_FILE)).map_err(|e| format!("{}: {e}", dir.display()))
}

/// A row a plugin adds to a body's menu.
#[derive(Clone)]
#[allow(dead_code, reason = "the items menu of fc2/commands reads it")]
pub struct MenuRow {
    pub label: SharedString,
    pub run: Rc<dyn Fn(&mut Window, &mut App)>,
}

/// What a body is made of, by the features that own its faces, to the rows a plugin offers for it.
type BodyMenu = Rc<dyn Fn(&Doc, &[String], &mut App) -> Vec<MenuRow>>;

/// What a plugin shows under its row in Preferences, Plugins, as FundaCAD 1's contributed settings.
type Settings = Rc<dyn Fn(&crate::theme::Theme, &mut App) -> AnyElement>;

#[derive(Default)]
pub(crate) struct Host {
    found: Vec<Found>,
    off: BTreeSet<String>,
    views: Vec<AnyView>,
    panel: Option<AnyView>,
    body_menus: Vec<(&'static str, BodyMenu)>,
    settings: Vec<(&'static str, Settings)>,
}

impl Global for Host {}

/// Whether History's Edit does something for a plugin's step of type `ty`: the package runs, and its logic holds the
/// view when the step reopens in the package's own tool. Any other step shows its values.
pub fn edits(cx: &App, ty: &str) -> bool {
    if forms::form(ty).is_some_and(|f| f.reopens) {
        return view_hook::handles(ty);
    }
    let Some(h) = cx.try_global::<Host>() else { return false };
    h.found.iter().any(|f| f.manifest.feature_types.iter().any(|t| t == ty) && ready(cx, &f.manifest.id))
}

/// Whether a step is a plugin tool's body still waiting for its first input, whose build error History leaves
/// unmarked while that tool runs.
pub fn waiting(f: &serde_json::Map<String, serde_json::Value>) -> bool {
    f.get("type").and_then(serde_json::Value::as_str).and_then(forms::form).is_some_and(|form| form.waiting(f))
}

/// Whether `field` of a plugin's step holds fewer picks than its form needs.
pub fn lacks(f: &serde_json::Map<String, serde_json::Value>, field: &str) -> bool {
    f.get("type").and_then(serde_json::Value::as_str).and_then(forms::form).is_some_and(|form| form.lacks(f, field))
}

/// Whether a plugin tool's clicks in the view now place things, so its filled pick has to let go of them.
pub fn placing(f: &serde_json::Map<String, serde_json::Value>) -> bool {
    f.get("type").and_then(serde_json::Value::as_str).and_then(forms::form).is_some_and(|form| form.placing(f))
}

/// Found and switched on. One that is not installed is off.
pub fn enabled(cx: &App, id: &str) -> bool {
    cx.try_global::<Host>().is_none_or(|h| {
        h.found.iter().any(|f| manifest::same_id(&f.manifest.id, id)) && !h.off.iter().any(|o| manifest::same_id(o, id))
    })
}

/// On, and its engine side is there when it has one, so nothing it offers fails as unknown to the engine.
pub fn ready(cx: &App, id: &str) -> bool {
    let Some(h) = cx.try_global::<Host>() else { return true };
    enabled(cx, id) && h.found.iter().find(|f| manifest::same_id(&f.manifest.id, id)).is_some_and(Found::runs)
}

pub fn found(cx: &App) -> Vec<Found> {
    cx.try_global::<Host>().map(|h| h.found.clone()).unwrap_or_default()
}

pub fn set_enabled(cx: &mut App, id: &str, on: bool) {
    let host = cx.default_global::<Host>();
    let before = host.off.clone();
    if on {
        host.off.retain(|o| !manifest::same_id(o, id));
    } else {
        host.off.insert(id.to_owned());
    }
    let off = host.off.clone();
    let changed = off != before;
    let mut found = std::mem::take(&mut host.found);
    running::sync(&mut found, &off, cx);
    cx.default_global::<Host>().found = found;
    crate::settings::set(cx, DISABLED_KEY, &off);
    tell_engine(&off);
    if changed {
        rebuild_steps(&feature_types(id, cx), cx);
    }
    cx.refresh_windows();
}

/// The packages' panels, forms and commands follow the app's language.
pub fn language_changed(cx: &mut App) {
    let found = found(cx);
    let off = cx.default_global::<Host>().off.clone();
    running::language_changed(&found, &off, cx);
}

/// The feature types plugin `id` declares, none once it is gone.
fn feature_types(id: &str, cx: &App) -> Vec<String> {
    let found = cx.try_global::<Host>().and_then(|h| h.found.iter().find(|f| manifest::same_id(&f.manifest.id, id)));
    found.map(|f| f.manifest.feature_types.clone()).unwrap_or_default()
}

/// Rebuilds a document with a step of one of `types`. The engine looks at the plugins and switches only when it builds.
fn rebuild_steps(types: &[String], cx: &mut App) {
    let Some(v) = running::viewport(cx) else { return };
    let has = v
        .read(cx)
        .doc()
        .and_then(|d| d.get("features")?.as_array())
        .is_some_and(|all| all.iter().any(|f| f["type"].as_str().is_some_and(|ty| types.iter().any(|t| t == ty))));
    if has {
        cx.defer(move |cx| v.read(cx).build_again());
    }
}

fn tell_engine(off: &BTreeSet<String>) {
    for root in roots().into_iter().filter(|r| r.records) {
        if let Err(e) = write_disabled(&root.dir, off) {
            log::warn!("the plugin switches did not reach the engine: {e}");
        }
    }
}

#[cfg(test)]
pub(crate) use running::tests::run_probe;

/// The rows of the shortcut sheet for the commands of the running packages.
pub fn key_rows(cx: &App) -> Vec<crate::commands::keys::Shortcut> {
    running::key_rows(cx)
}

/// A command of a plugin, greyed and out of the palette while the plugin is off.
pub fn command(
    cx: &mut App,
    plugin: &'static str,
    id: &'static str,
    label: &'static str,
    group: Group,
    run: impl Fn(&mut Window, &mut App) + 'static,
) {
    crate::commands::register(cx, id, crate::i18n::Label::Command(label), group, move |window, cx| {
        if ready(cx, plugin) {
            run(window, cx)
        }
    });
    crate::commands::set_enabled(cx, id, move |cx| ready(cx, plugin));
}

pub fn add_body_menu(
    cx: &mut App,
    plugin: &'static str,
    f: impl Fn(&Doc, &[String], &mut App) -> Vec<MenuRow> + 'static,
) {
    cx.default_global::<Host>().body_menus.push((plugin, Rc::new(f)));
}

pub fn add_settings(
    cx: &mut App,
    plugin: &'static str,
    f: impl Fn(&crate::theme::Theme, &mut App) -> AnyElement + 'static,
) {
    cx.default_global::<Host>().settings.push((plugin, Rc::new(f)));
}

pub fn has_settings(cx: &App, plugin: &str) -> bool {
    cx.try_global::<Host>().is_some_and(|h| h.settings.iter().any(|(p, _)| manifest::same_id(p, plugin)))
        || running::has_settings(cx, plugin)
}

/// The settings `plugin` adds under its row, while it is on.
pub fn settings(cx: &mut App, plugin: &str, t: &crate::theme::Theme) -> Option<AnyElement> {
    if !enabled(cx, plugin) {
        return None;
    }
    let native =
        cx.try_global::<Host>()?.settings.iter().find(|(p, _)| manifest::same_id(p, plugin)).map(|s| s.1.clone());
    match native {
        Some(f) => Some(f(t, cx)),
        None => running::settings(cx, plugin, t),
    }
}

/// The rows the running plugins add to the menu of a body whose faces `owners` made.
#[allow(dead_code, reason = "the items menu of fc2/commands calls it")]
pub fn body_menu(cx: &mut App, doc: &Doc, owners: &[String]) -> Vec<MenuRow> {
    let menus: Vec<(&'static str, BodyMenu)> =
        cx.try_global::<Host>().map(|h| h.body_menus.clone()).unwrap_or_default();
    let on: Vec<BodyMenu> = menus.into_iter().filter(|(p, _)| enabled(cx, p)).map(|(_, f)| f).collect();
    on.into_iter().flat_map(|f| f(doc, owners, cx)).collect()
}

/// Finds the plugins, settles what is on, tells the engine and installs every native one.
pub fn install(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    let natives: Vec<&str> = NATIVES.iter().map(|n| n.manifest).collect();
    if crate::safe_mode::active().is_some() {
        // Off rather than missing, so the rail tools and commands they would add stay hidden.
        let off = discover(&[], &natives).into_iter().map(|f| f.manifest.id).collect();
        cx.set_global(Host { off, ..Default::default() });
        manager::install(window, cx);
        return;
    }
    viewport.update(cx, |v, _| v.add_hook(std::rc::Rc::new(view_hook::Views)));
    let found = discover(&roots(), &natives);
    let disabled: Vec<String> = crate::settings::get(cx, DISABLED_KEY).unwrap_or_default();
    let migrated = crate::settings::get::<bool>(cx, NAVIGATION_MOVED_KEY).unwrap_or(false);
    if let Some((preset, radial)) = navigation_moved(&disabled, migrated) {
        navigation::keep_behaviour(preset, radial);
    }
    if !migrated {
        crate::settings::set(cx, NAVIGATION_MOVED_KEY, &true);
    }
    let seen: Vec<String> = crate::settings::get(cx, SEEN_KEY).unwrap_or_default();
    let (off, seen_now) = settle_disabled(&found, &disabled, &seen);
    if seen_now.len() != seen.len() {
        crate::settings::set(cx, SEEN_KEY, &seen_now);
        crate::settings::set(cx, DISABLED_KEY, &off);
    }
    tell_engine(&off);
    cx.set_global(running::HostViewport(viewport.downgrade()));
    cx.set_global(Host { found: found.clone(), off: off.clone(), ..Default::default() });
    manager::install(window, cx);
    let mut views = Vec::new();
    for n in NATIVES {
        views.push((n.install)(viewport, window, cx));
    }
    views.push(cx.new(|cx| sheet::host::SheetHost::new(viewport, cx)).into());
    let panel: AnyView = cx.new(|_| running::PanelHost).into();
    // After the natives, so no package command takes an id one of them registered.
    let mut found = found;
    running::sync(&mut found, &off, cx);
    let host = cx.global_mut::<Host>();
    (host.found, host.views, host.panel) = (found, views, Some(panel));
}

/// Finds the plugins again after an install or an uninstall. The engine sees the change on its own next look. The
/// switches of plugins not found stay, so one on another root or back later keeps them; only `removed` is forgotten.
pub fn rescan(cx: &mut App, removed: Option<&str>) {
    let natives: Vec<&str> = NATIVES.iter().map(|n| n.manifest).collect();
    let found = discover(&roots(), &natives);
    let mut disabled: Vec<String> = cx.default_global::<Host>().off.iter().cloned().collect();
    let mut seen: Vec<String> = crate::settings::get(cx, SEEN_KEY).unwrap_or_default();
    if let Some(id) = removed {
        disabled.retain(|o| !manifest::same_id(o, id));
        seen.retain(|s| !manifest::same_id(s, id));
    }
    let (off, seen) = settle_disabled(&found, &disabled, &seen);
    let mut found = found;
    running::sync(&mut found, &off, cx);
    let host = cx.default_global::<Host>();
    host.off = off.clone();
    host.found = found.clone();
    crate::settings::set(cx, SEEN_KEY, &seen);
    crate::settings::set(cx, DISABLED_KEY, &off);
    tell_engine(&off);
    cx.refresh_windows();
}

/// The ids compiled in, which no package may take.
pub fn native_ids() -> Vec<String> {
    NATIVES.iter().filter_map(|n| Manifest::parse(n.manifest).ok()).map(|m| m.id).collect()
}

/// The views the plugins draw over the workspace.
pub fn views(cx: &App) -> Vec<AnyView> {
    cx.try_global::<Host>().map(|h| h.views.clone()).unwrap_or_default()
}

/// The view that draws the panel a plugin opened, None without one.
pub fn panel(cx: &App) -> Option<AnyView> {
    cx.try_global::<Host>().filter(|_| running::panel_drawn(cx))?.panel.clone()
}

/// Points a release engine at the user's plugins when nothing else names a folder, as the debug one reads the checkout,
/// and at the plugins shipped beside the exe.
pub fn worker(cmd: WorkerCommand) -> WorkerCommand {
    if crate::safe_mode::active().is_some() {
        // Empty rather than unset: one inherited from the shell would load them.
        return cmd.env(PLUGIN_DIR_ENV, "");
    }
    let cmd = match shipped_root() {
        Some(dir) => cmd.env(SHIPPED_ENV, dir),
        None => cmd,
    };
    if std::env::var_os(PLUGIN_DIR_ENV).is_some_and(|d| !d.is_empty()) {
        return cmd;
    }
    let Some(dir) = user_root() else { return cmd };
    // The engine starts before `install` writes the switches, and a debug engine given no folder reads the checkout
    // with nothing switched off, so the folder and its list are made here first.
    if !dir.join(DISABLED_FILE).is_file() {
        let off: BTreeSet<String> = crate::settings::Store::load(crate::settings::config_dir().as_deref())
            .get(DISABLED_KEY)
            .unwrap_or_default();
        if let Err(e) = write_disabled(&dir, &off) {
            log::warn!("the plugin switches did not reach the engine: {e}");
            return cmd;
        }
    }
    cmd.env(PLUGIN_DIR_ENV, dir)
}
