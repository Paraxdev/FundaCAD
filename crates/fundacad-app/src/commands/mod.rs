//! The one way anything runs: a key, a menu row and a palette row all dispatch `Run` with a command id, and the id's
//! handler, registered here by whichever part of the app owns it, does the work.

mod builtin;
pub mod keymap;
pub mod keys;
#[cfg(test)]
mod rebind_tests;
#[cfg(test)]
mod sketch_keys_tests;
#[cfg(test)]
#[path = "keymap_tests.rs"]
mod tests;

use std::rc::Rc;

use gpui::*;

use crate::i18n::{tr, Label};
pub use builtin::install;
use keys::{Ctx, Shortcut};

/// Runs the command with this id.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = funda, no_json)]
pub struct Run(pub SharedString);

impl Run {
    pub fn new(id: impl Into<SharedString>) -> Self {
        Self(id.into())
    }
}

/// The key context every overlay that holds the keyboard sets, so the table's keys wait until it closes.
pub const MODAL: &str = "Modal";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[allow(dead_code, reason = "the sketch lane switches to Sketch")]
pub enum Mode {
    #[default]
    Model,
    Sketch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code, reason = "the tool and sketch lanes register into these")]
pub enum Group {
    File,
    Edit,
    View,
    Go,
    Help,
    Tools,
    Sketch,
}

impl Group {
    pub fn label(self) -> SharedString {
        match self {
            Group::File => tr!("menu.file").into(),
            Group::Edit => tr!("menu.edit").into(),
            Group::View => tr!("menu.view").into(),
            Group::Go => tr!("palette.group.go").into(),
            Group::Help => tr!("menu.help").into(),
            Group::Tools => tr!("rail.title").into(),
            Group::Sketch => tr!("tool.sketch").into(),
        }
    }
}

type Handler = Rc<dyn Fn(&mut Window, &mut App)>;
type Check = Rc<dyn Fn(&App) -> bool>;

#[derive(Clone)]
pub struct Command {
    pub id: &'static str,
    /// The label in the language in use, filled from `source` each time the registry hands the command out.
    pub label: SharedString,
    source: Label,
    pub group: Group,
    pub context: Ctx,
    run: Handler,
    enabled: Option<Check>,
}

#[derive(Default)]
struct Registry {
    commands: Vec<Command>,
    rows: Vec<Shortcut>,
    /// The plugins' rows `rows` was made with.
    plugins: Vec<Shortcut>,
    problems: Vec<keymap::Problem>,
    /// The keystroke and predicate of each binding `bind` made, so the next `bind` can switch them off.
    bound: Vec<(String, String)>,
    mode: Mode,
    last: Option<&'static str>,
}

impl Global for Registry {}

impl Command {
    pub fn english(&self) -> SharedString {
        self.source.english()
    }
}

fn registry(cx: &mut App) -> &mut Registry {
    cx.default_global::<Registry>()
}

/// Adds or replaces the handler of `id`.
pub fn register(
    cx: &mut App,
    id: &'static str,
    label: impl Into<Label>,
    group: Group,
    run: impl Fn(&mut Window, &mut App) + 'static,
) {
    register_in(cx, id, label, group, Ctx::Global, run);
}

pub fn register_in(
    cx: &mut App,
    id: &'static str,
    label: impl Into<Label>,
    group: Group,
    context: Ctx,
    run: impl Fn(&mut Window, &mut App) + 'static,
) {
    let source = label.into();
    let command = Command { id, label: source.text(), source, group, context, run: Rc::new(run), enabled: None };
    let commands = &mut registry(cx).commands;
    match commands.iter_mut().find(|c| c.id == id) {
        Some(c) => *c = command,
        None => commands.push(command),
    }
}

/// Gives a command another label, as when a plugin's own texts change language.
pub fn relabel(cx: &mut App, id: &str, label: Label) {
    if let Some(c) = registry(cx).commands.iter_mut().find(|c| c.id == id) {
        (c.label, c.source) = (label.text(), label);
    }
}

/// Greys the command in menus and leaves it out of the palette while `check` says no.
pub fn set_enabled(cx: &mut App, id: &str, check: impl Fn(&App) -> bool + 'static) {
    if let Some(c) = registry(cx).commands.iter_mut().find(|c| c.id == id) {
        c.enabled = Some(Rc::new(check));
    }
}

pub fn registered(cx: &App, id: &str) -> bool {
    cx.try_global::<Registry>().is_some_and(|r| r.commands.iter().any(|c| c.id == id))
}

/// A command this build does not have stays enabled, running it says so.
pub fn enabled(cx: &App, id: &str) -> bool {
    let Some(r) = cx.try_global::<Registry>() else { return true };
    r.commands.iter().find(|c| c.id == id).is_none_or(|c| c.enabled.as_ref().is_none_or(|f| f(cx)))
}

/// The label of a command, from its handler or the key table, else the id.
pub fn label(cx: &App, id: &str) -> SharedString {
    let r = cx.try_global::<Registry>();
    if let Some(c) = r.and_then(|r| r.commands.iter().find(|c| c.id == id)) {
        return c.source.text();
    }
    let table = r.map_or_else(keys::table, |r| if r.rows.is_empty() { keys::table() } else { r.rows.clone() });
    table
        .iter()
        .find(|s| s.action == id)
        .map_or_else(|| SharedString::from(id.to_string()), |s| keys::label_text(s.label).into())
}

/// The English label of a command, for a name an assistant writes whatever the window's language.
pub fn english(cx: &App, id: &str) -> SharedString {
    let r = cx.try_global::<Registry>();
    r.and_then(|r| r.commands.iter().find(|c| c.id == id)).map_or_else(|| label(cx, id), Command::english)
}

pub fn run(id: &str, window: &mut Window, cx: &mut App) {
    let found = cx.try_global::<Registry>().and_then(|r| r.commands.iter().find(|c| c.id == id).cloned());
    match found {
        Some(c) if c.enabled.as_ref().is_none_or(|f| f(cx)) => {
            if repeated(&c) {
                registry(cx).last = Some(c.id);
            }
            crate::diag::trail::command(c.id);
            (c.run)(window, cx)
        }
        Some(_) => {}
        None => {
            let label = label(cx, id);
            crate::overlay::toast(cx, crate::overlay::Toast::info(format!("{label} is not in FundaCAD 2 yet")));
        }
    }
}

/// For a caller inside an entity's update, whose command may update that same entity, as the File commands
/// update the shell. Running it there would panic on the re-entry.
pub fn run_later(id: impl Into<SharedString>, window: &Window, cx: &mut App) {
    let id = id.into();
    window.defer(cx, move |window, cx| run(&id, window, cx));
}

/// FC1 actionTables.ts NON_REPEATABLE plus FC2's own ids: file, view, navigation and step commands.
#[rustfmt::skip]
pub(crate) const NOT_REPEATED: &[&str] = &[
    "save-as", "about", "check-updates", "console", "escape", "home", "issues", "plugins",
    "new", "open", "save", "saveas", "export", "import", "insert-document", "welcome", "ta-publish", "undo", "redo",
    "compute-all", "shortcut-help", "preferences", "accessibility-settings", "interface-size-up",
    "interface-size-down", "interface-size-reset", "manual", "accessibility-manual", "report-problem", "suggest-idea", "finish", "palette",
    "construction", "fit", "reset-camera", "iso", "top", "front", "back", "left", "right", "bottom", "persp",
    "selmode", "selmode-auto", "selmode-faces", "selmode-bodies", "toggle-xray", "toggle-wireframe",
    "viewmode-matcap", "viewmode-realtime", "viewmode-pathtraced", "viewmode-cycle", "viewmode-cycle-back",
    "hide-selected", "show-all-bodies", "show-console", "show-last-message", "describe-model", "describe-selection",
    "clean-view", "region-next", "region-prev", "go-menubar", "go-tools", "go-items", "go-model", "go-panels",
    "go-history", "next-face", "previous-face", "next-edge", "previous-edge", "browse-geometry",
    "neighbor-face", "previous-neighbor-face", "select-other",
];

fn repeated(c: &Command) -> bool {
    !matches!(c.group, Group::File | Group::View | Group::Go | Group::Help) && !NOT_REPEATED.contains(&c.id)
}

/// The last command run that Repeat offers again.
pub fn last(cx: &App) -> Option<&'static str> {
    cx.try_global::<Registry>().and_then(|r| r.last)
}

thread_local! {
    static KEYED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the command running now came from its key, not a button, menu or palette row.
pub fn keyed() -> bool {
    KEYED.with(std::cell::Cell::get)
}

/// Runs `f` as a key's command, so `keyed` reads true inside it.
pub fn as_keyed<R>(f: impl FnOnce() -> R) -> R {
    let was = KEYED.with(|k| k.replace(true));
    let out = f();
    KEYED.with(|k| k.set(was));
    out
}

/// For the window root's `on_action`, which the key bindings and the macOS menu bar dispatch.
pub fn on_run(action: &Run, window: &mut Window, cx: &mut App) {
    if held_back(action, window, cx) {
        return;
    }
    crate::shell::numpad::drop_draft();
    as_keyed(|| run(&action.0, window, cx));
}

/// Whether an open dialog holds this command back. The macOS menu bar never asks the keymap, so its picks and their
/// keys come through where a binding's predicate would have stopped them.
pub(crate) fn held_back(action: &Run, window: &Window, cx: &App) -> bool {
    let stack = window.context_stack();
    let reaches = |b: &KeyBinding| b.predicate().is_none_or(|p| p.depth_of(&stack).is_some());
    stack.iter().any(|c| c.contains(MODAL)) && !cx.key_bindings().borrow().bindings_for_action(action).any(reaches)
}

pub fn mode(cx: &App) -> Mode {
    cx.try_global::<Registry>().map(|r| r.mode).unwrap_or_default()
}

/// The sketch editor switches to `Sketch` while a sketch is open, so the sketch keys apply.
#[allow(dead_code, reason = "the sketch lane calls it")]
pub fn set_mode(cx: &mut App, mode: Mode) {
    registry(cx).mode = mode;
    cx.refresh_windows();
}

/// In the workspace's key context while a plugin's sheet covers the model.
pub const COVERED: &str = "Covered";

/// The key context of the workspace root, which the table's predicates read.
pub fn key_context(cx: &App) -> KeyContext {
    let mut context = KeyContext::default();
    context.add("Workspace");
    // A plugin's sheet covers the model, so the keys that work on it wait.
    if crate::plugins::sheet::host::is_open(cx) {
        context.add(COVERED);
    } else {
        context.add(match mode(cx) {
            Mode::Model => "Model",
            Mode::Sketch => "Sketch",
        });
    }
    if crate::shell::render_dock::shader_editor::wants_keys(cx) {
        context.add("Input");
    }
    context
}

/// The predicate of a fixed key outside the table, which waits like the table's keys while an overlay is open.
pub fn workspace_predicate() -> &'static str {
    "Workspace && !Modal"
}

/// The key context of a focused list control, which answers the arrows and types ahead with letters.
pub const TYPES_AHEAD: &str = "TypesAhead";

/// The key context of the menu bar, which Enter, Space and Down open.
pub const MENU_BAR: &str = "RegionMenubar";

/// FundaCAD 1's widgetOwnsKey: chords, Esc, Delete and the F keys pass a list control.
fn typed_ahead(c: &keys::Combo) -> bool {
    let named = ["home", "end", "pageup", "pagedown", "enter", "space"].contains(&c.key.as_str());
    !c.ctrl && (named || c.key.starts_with("arrow") || c.key.chars().count() == 1)
}

fn predicate(row: &Shortcut) -> String {
    let ctx = match row.context {
        Ctx::Model => "Model",
        Ctx::Sketch => "Sketch",
        Ctx::Global => "Workspace",
    };
    let combo = row.combo.as_ref();
    // A focused field keeps every key but the fixed Ctrl ones (save, palette) and the Ctrl digit views, as in FundaCAD 1.
    let through = combo.is_some_and(|c| match row.action {
        // FundaCAD 1's regionStep: these leave a field too, unless their key is a character it would type.
        "region-next" | "region-prev" | "go-menubar" => c.ctrl || (c.key.chars().count() > 1 && c.key != "space"),
        _ => c.ctrl && (row.fixed || c.key.chars().all(|k| k.is_ascii_digit())),
    });
    let list = if combo.is_some_and(typed_ahead) { format!(" && !{TYPES_AHEAD}") } else { String::new() };
    let opens = combo.is_some_and(|c| !c.ctrl && !c.shift && ["enter", "space", "arrowdown"].contains(&c.key.as_str()));
    let bar = if opens { format!(" && !{MENU_BAR}") } else { String::new() };
    format!("{ctx}{}{list}{bar} && !{MODAL}", if through { "" } else { " && !Input" })
}

/// The settings key that turns single key shortcuts off, false for off (WCAG 2.1.4).
pub const SINGLE_KEYS: &str = "singleKeyShortcuts";

/// Whether a row is bound: with single key shortcuts off, a character key without Ctrl binds nothing.
fn live(row: &Shortcut, single_keys: bool) -> bool {
    single_keys || row.combo.as_ref().is_none_or(|c| c.ctrl || c.key.chars().count() != 1)
}

/// Binds the table with the person's keys from the settings, and toasts what clashes.
pub fn bind(cx: &mut App) {
    let (user, single) = (user_keys(cx), single_keys(cx));
    let mut table = keys::table();
    let plugins: Vec<Shortcut> =
        crate::plugins::key_rows(cx).into_iter().filter(|p| table.iter().all(|r| r.action != p.action)).collect();
    table.extend(plugins.iter().cloned());
    let (rows, problems) = keymap::apply(table, &user);
    let load = |keystroke: &str, action: Box<dyn Action>, pred: &str, cx: &App| {
        let context = KeyBindingContextPredicate::parse(pred).ok()?;
        KeyBinding::load(keystroke, action, Some(Rc::new(context)), false, None, cx)
            .map_err(|e| log::warn!("shortcuts: {keystroke} is not a key GPUI reads: {e:?}"))
            .ok()
    };
    // GPUI cannot take a binding back, so a rebind first puts NoAction over each earlier one, which outranks them.
    let old = std::mem::take(&mut registry(cx).bound);
    let mut bindings: Vec<KeyBinding> = old.iter().filter_map(|(k, p)| load(k, Box::new(NoAction), p, cx)).collect();
    let mut bound = Vec::new();
    // The latest binding wins a key GPUI finds twice, so the rows go in backwards and the first row wins.
    for r in rows.iter().rev().filter(|r| live(r, single)) {
        let Some(combo) = r.combo.as_ref() else { continue };
        let (keystroke, pred) = (combo.keystroke(), predicate(r));
        if let Some(b) = load(&keystroke, Box::new(Run::new(r.action)), &pred, cx) {
            bindings.push(b);
            bound.push((keystroke, pred));
        }
    }
    cx.bind_keys(bindings);
    for p in &problems {
        log::warn!("shortcuts: {}", p.describe());
    }
    let r = registry(cx);
    r.rows = rows;
    r.plugins = plugins;
    r.problems = problems;
    r.bound = bound;
    crate::shell::mac_menu::soon(cx);
}

/// Binds again once the plugins' commands, or their names, are not the ones bound.
pub fn plugins_changed(cx: &mut App) {
    let Some(r) = cx.try_global::<Registry>().filter(|r| !r.rows.is_empty()) else { return };
    let now = crate::plugins::key_rows(cx);
    let own = |p: &&Shortcut| r.rows.iter().all(|r| r.plugin.is_some() || r.action != p.action);
    if !now.iter().filter(own).eq(r.plugins.iter()) {
        bind(cx);
    }
}

/// The person's own keys as the settings hold them.
pub fn user_keys(cx: &App) -> Vec<keymap::UserKey> {
    crate::settings::get(cx, keymap::SETTING).unwrap_or_default()
}

/// Saves the person's keys and binds the table again with them.
pub fn set_user_keys(cx: &mut App, user: &[keymap::UserKey]) {
    crate::settings::set(cx, keymap::SETTING, &user);
    bind(cx);
}

pub fn single_keys(cx: &App) -> bool {
    crate::settings::get::<bool>(cx, SINGLE_KEYS).unwrap_or(true)
}

pub fn set_single_keys(cx: &mut App, on: bool) {
    crate::settings::set(cx, SINGLE_KEYS, &on);
    bind(cx);
}

/// One line for the problems binding found, None when there were none.
pub fn summary(problems: &[keymap::Problem]) -> Option<String> {
    let first = problems.first()?.describe();
    Some(match problems.len() - 1 {
        0 => first,
        more => tr!("shortcuts.problem.more", first = first, n = more),
    })
}

/// Toasts what binding found, once the overlay is up to show it.
pub fn report_problems(cx: &mut App) {
    let line = cx.try_global::<Registry>().and_then(|r| summary(&r.problems));
    if let Some(line) = line {
        crate::overlay::toast(cx, crate::overlay::Toast::warning(line));
    }
}

/// The key that runs `id` now, as "Ctrl+S", for menus and the palette.
pub fn hint(cx: &App, id: &str) -> Option<SharedString> {
    let r = cx.try_global::<Registry>()?;
    let ctx = match r.mode {
        Mode::Model => Ctx::Model,
        Mode::Sketch => Ctx::Sketch,
    };
    let row = r.rows.iter().find(|s| s.action == id && s.combo.is_some() && s.context.overlaps(ctx))?;
    row.combo.as_ref().map(|c| SharedString::from(keys::shown(&c.to_string())))
}

/// Whether every key of `id` works with a text field focused too, so the window always answers it before a native menu
/// showing it would.
pub fn keyed_everywhere(cx: &App, id: &str) -> bool {
    let Some(r) = cx.try_global::<Registry>() else { return false };
    let mut keys =
        r.rows.iter().filter(|s| s.action == id).filter_map(|s| Some((s.fixed, s.combo.as_ref()?))).peekable();
    keys.peek().is_some() && keys.all(|(fixed, combo)| fixed && combo.ctrl)
}

/// Every command the palette offers now: registered, enabled and live in the current mode.
pub fn available(cx: &App) -> Vec<Command> {
    let Some(r) = cx.try_global::<Registry>() else { return Vec::new() };
    let ctx = match r.mode {
        Mode::Model => Ctx::Model,
        Mode::Sketch => Ctx::Sketch,
    };
    r.commands
        .iter()
        .filter(|c| c.context.overlaps(ctx) && c.enabled.as_ref().is_none_or(|f| f(cx)))
        .map(|c| Command { label: c.source.text(), ..c.clone() })
        .collect()
}

/// The table as bound and the problems binding it found, for the shortcuts sheet.
pub fn rows(cx: &App) -> (Vec<Shortcut>, Vec<keymap::Problem>) {
    cx.try_global::<Registry>().map(|r| (r.rows.clone(), r.problems.clone())).unwrap_or_default()
}
