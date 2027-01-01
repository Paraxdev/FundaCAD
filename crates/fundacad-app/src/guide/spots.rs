//! Where the controls a guide can point at were drawn this frame, and which of them a name like `pick:fillet` means.
//! Nothing is noted while no guide runs.

#[cfg(test)]
#[path = "spots_tests.rs"]
mod tests;

use std::cell::{Cell, RefCell};

use gpui::{canvas, prelude::*, App, Bounds, Canvas, ElementId, Pixels, SharedString, Window};

use super::place::Box;
use super::session::Found;
use super::wait::match_name;
use crate::shell::rail::model::{path_of, tool_names};

/// An open menu's card.
pub const MENU: &str = "#menu";
pub const DIALOG: &str = "#dialog";
pub const TIMELINE: &str = "#timeline";
pub const BROWSER: &str = "#browser";
const COMPACT_MENU: &str = "compact-menu";
const DESELECT: &str = "rail-tile:deselect";
/// Near misses named in an answer.
const NEAR: usize = 5;
const EXAMPLES: &str = "#browser, #timeline, action:undo, family:cat:MODIFY, pick:fillet, field:radius, prop:radius, \
                        feature:f1, item:body1, menu:File/Export..., workspace:render";

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub name: SharedString,
    /// The command a menu row runs.
    pub also: Option<SharedString>,
    pub at: Box,
}

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static SEEN: RefCell<Vec<Spot>> = const { RefCell::new(Vec::new()) };
}

pub fn begin(on: bool) {
    ON.set(on);
    SEEN.with_borrow_mut(Vec::clear);
}

fn note(name: SharedString, also: Option<SharedString>, bounds: Bounds<Pixels>, window: &Window) {
    let at = window.from_area(bounds.intersect(&window.content_mask().bounds));
    if at.size.width > Pixels::ZERO && at.size.height > Pixels::ZERO {
        SEEN.with_borrow_mut(|s| s.push(Spot { name, also, at }));
    }
}

/// A control drawn under its element id.
pub fn saw(id: &ElementId, bounds: Bounds<Pixels>, window: &Window) {
    if ON.get() {
        note(id.to_string().into(), None, bounds, window);
    }
}

/// Notes the element it is laid over, which needs a position of its own.
pub fn here(name: impl Into<SharedString>, also: Option<SharedString>) -> Option<Canvas<()>> {
    let name = name.into();
    ON.get().then(|| {
        canvas(move |b, window, _| note(name, also, b, window), |_, _, _, _| {}).absolute().top_0().left_0().size_full()
    })
}

pub fn seen() -> Vec<Spot> {
    SEEN.with_borrow(Clone::clone)
}

/// What the user does with the control the ring stands on instead of the one asked for.
#[derive(Clone, Debug, PartialEq)]
pub enum First {
    Open(SharedString),
    Press(SharedString),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub at: Option<Box>,
    pub found: Found,
    pub first: Option<First>,
}

fn no(missing: String, near: Vec<String>) -> Hit {
    Hit { at: None, found: Found::No { missing, near }, first: None }
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

fn at(spots: &[Spot], name: &str) -> Option<Box> {
    spots.iter().find(|s| same(&s.name, name)).map(|s| s.at)
}

/// A row's or title's words without case and the dots that end a row opening a dialog.
fn row_name(words: &str) -> String {
    words.trim().trim_end_matches(['.', '…']).trim_end().to_lowercase()
}

/// The names a control is drawn under for the name a guide gives it.
fn drawn_as(kind: &str, name: &str) -> Vec<String> {
    let of = |forms: &[&str]| forms.iter().map(|f| f.replace('*', name)).collect();
    match kind {
        "" | "action" | "pick" => of(&["rail-tile:*", "rail-row:*", "*", "view-bg-*"]),
        "family" => {
            let name = name.strip_prefix("cat:").unwrap_or(name);
            let forms = ["rail-tile:*", "rail-nest:*", "rail-tile:fam:*", "rail-nest:fam:*", "rail-tile:sketch:*"];
            forms.map(|f| f.replace('*', name)).to_vec()
        }
        "item" => of(&["row-bg-b:*", "row-bg-o:*", "row-bg-*"]),
        // A running tool shows its values in the box, a picked step in History.
        "field" => of(&["field:*", "prop:*"]),
        "prop" => of(&["prop:*", "field:*"]),
        "tab" | "workspace" => of(&["workspace-*"]),
        _ => Vec::new(),
    }
}

/// The name an assistant points at the control drawn as `raw` with, None for one that is no target of its own.
fn reference(raw: &str) -> Option<String> {
    let under = |p: &str| raw.strip_prefix(p);
    if let Some(tile) = under("rail-tile:") {
        let family = tile.starts_with("fam:") || tile.starts_with("sketch:");
        let category = tile.starts_with(char::is_uppercase);
        return Some(match (family, category) {
            (true, _) => format!("family:{tile}"),
            (_, true) => format!("family:cat:{}", tile.to_uppercase()),
            _ => format!("pick:{tile}"),
        });
    }
    let renamed = [
        ("rail-row:", "pick:"),
        ("rail-nest:", "family:"),
        ("row-bg-b:", "item:"),
        ("view-bg-", "action:"),
        ("workspace-", "workspace:"),
    ];
    if let Some((rest, to)) = renamed.iter().find_map(|(p, to)| Some((under(p)?, to))) {
        return Some(format!("{to}{rest}"));
    }
    let own = ["menu:", "feature:", "field:", "prop:", TIMELINE, BROWSER];
    match raw {
        "undo" | "redo" | "home" => Some(format!("action:{raw}")),
        _ => own.iter().any(|p| raw.starts_with(p)).then(|| raw.to_string()),
    }
}

/// Targets whose words are close to `id`.
fn near(id: &str, kind: &str, spots: &[Spot], tools: &[(SharedString, SharedString)]) -> Vec<String> {
    let words: Vec<String> =
        id.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).map(str::to_string).collect();
    let shown = spots.iter().filter_map(|s| reference(&s.name)).map(|r| (r.clone(), r));
    let tools = tools.iter().map(|(action, label)| (format!("pick:{action}"), format!("{action} {label}")));
    let mut out: Vec<(usize, String)> = Vec::new();
    for (name, text) in shown.chain(tools) {
        let text = text.to_lowercase();
        let hits = words.iter().filter(|w| **w != kind && text.contains(w.as_str())).count();
        let score = 2 * hits + usize::from(!kind.is_empty() && name.starts_with(&format!("{kind}:")));
        if score > 0 && !out.iter().any(|(_, n)| *n == name) {
            out.push((score, name));
        }
    }
    out.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    out.into_iter().take(NEAR).map(|(_, n)| n).collect()
}

/// The control `id` names, or the one that opens the menu, rail group or panel it is folded into.
pub fn find(id: &str, spots: &[Spot], sketching: bool, cx: &App) -> Hit {
    let id = id.trim();
    let known = ["action", "pick", "family", "feature", "item", "field", "prop", "menu", "tab", "workspace"];
    let (kind, name) = id.split_once(':').filter(|(k, _)| known.contains(k)).unwrap_or(("", id));
    let yes = |at: Box| Hit { at: Some(at), found: Found::Yes, first: None };
    let via = |at: Box, by: String, label: SharedString| Hit {
        at: Some(at),
        found: Found::Via(by),
        first: Some(First::Open(label)),
    };
    let asked = at(spots, id).or_else(|| drawn_as(kind, name).iter().find_map(|n| at(spots, n)));
    if let Some(at) = asked {
        return yes(at);
    }
    if kind == "menu" {
        return menu(name, spots, cx).unwrap_or_else(|| {
            no(
                format!("no menu row \"{name}\", menu targets look like menu:File/Export..."),
                near(id, kind, spots, &[]),
            )
        });
    }
    let panel = |names: &[&str], key: &str| {
        let by = names.iter().find(|n| at(spots, n).is_some())?;
        Some(via(at(spots, by)?, reference(by).unwrap_or_else(|| by.to_string()), crate::i18n::t(key).into()))
    };
    let folded = match kind {
        "feature" | "prop" => panel(&[TIMELINE, "view-bg-history", "sheet-side"], "history.title"),
        "item" => panel(&[BROWSER, "view-bg-items", "sheet-items"], "items.title"),
        _ if id == TIMELINE => panel(&["view-bg-history", "sheet-side"], "history.title"),
        _ if id == BROWSER => panel(&["view-bg-items", "sheet-items"], "items.title"),
        _ => None,
    };
    if let Some(hit) = folded {
        return hit;
    }
    let tools = tool_names(sketching);
    if matches!(kind, "" | "action" | "pick" | "family") {
        if let Some((action, families)) = path_of(sketching, name) {
            if let Some(at) = drawn_as("pick", &action).iter().find_map(|n| at(spots, n)) {
                return yes(at);
            }
            // The innermost open one, so a nested family's own row wins over its tile.
            for (family, label) in families.iter().rev() {
                let shown = [format!("rail-nest:{family}"), format!("rail-tile:{family}")];
                if let Some((raw, at)) = shown.iter().find_map(|n| Some((n, at(spots, n)?))) {
                    return via(at, reference(raw).unwrap_or_default(), label.clone());
                }
            }
            if let Some(at) = at(spots, DESELECT) {
                let label = crate::i18n::t("rail.deselectAll").into();
                let found = Found::Via("pick:deselect".into());
                return Hit { at: Some(at), found, first: Some(First::Press(label)) };
            }
        }
        if let Some(s) = spots.iter().find(|s| s.also.as_ref().is_some_and(|a| same(a, name))) {
            return yes(s.at);
        }
        if let Some(hit) = in_menus(name, spots, cx) {
            return hit;
        }
        if tools.iter().any(|(a, l)| same(a, name) || match_name(l) == match_name(name)) {
            return no(
                format!("the button for \"{name}\" is not shown now, finish or cancel what is open first"),
                Vec::new(),
            );
        }
    }
    no(format!("no control \"{id}\" on screen, ids look like {EXAMPLES}"), near(id, kind, spots, &tools))
}

/// The title of the menu that holds the command `id`, or the one button a narrow window has for all of them.
fn in_menus(id: &str, spots: &[Spot], cx: &App) -> Option<Hit> {
    let (i, title, _) = crate::overlay::menubar::rows_of(cx)
        .into_iter()
        .find(|(_, _, rows)| rows.iter().any(|(_, command)| command.as_ref().is_some_and(|c| same(c, id))))?;
    title_spot(i, &title, spots)
}

fn title_spot(i: usize, title: &crate::overlay::menubar::Title, spots: &[Spot]) -> Option<Hit> {
    let (label, english) = title;
    // The one menu of a narrow window lists the titles as rows once it is open.
    let shown = [format!("bar-lit-{i}"), format!("menu:/{label}")].iter().find_map(|n| at(spots, n));
    let (at, first) = match shown {
        Some(at) => (at, First::Open(label.clone())),
        None => (at(spots, COMPACT_MENU)?, First::Open(crate::i18n::t("menu.bar").into())),
    };
    Some(Hit { at: Some(at), found: Found::Via(format!("menu:{english}")), first: Some(first) })
}

/// `File/Export...`, by the words on screen, the English ones or the row's command.
fn menu(name: &str, spots: &[Spot], cx: &App) -> Option<Hit> {
    let (title, row) = name.split_once('/').map_or((name, None), |(t, r)| (t, Some(r)));
    let wanted = row_name(title);
    let menus = crate::overlay::menubar::rows_of(cx);
    let (i, title, rows) =
        menus.into_iter().find(|(_, (label, english), _)| [row_name(label), row_name(english)].contains(&wanted))?;
    let Some(row) = row else {
        let hit = title_spot(i, &title, spots)?;
        let found = if at(spots, &format!("bar-lit-{i}")).is_some() { Found::Yes } else { hit.found };
        return Some(Hit { first: hit.first.filter(|_| found != Found::Yes), found, ..hit });
    };
    let wanted = row_name(row);
    let (label, command) = rows.into_iter().find(|(label, command)| {
        row_name(label) == wanted
            || command
                .as_ref()
                .is_some_and(|c| same(c, &wanted) || row_name(&crate::commands::english(cx, c)) == wanted)
    })?;
    let on_screen = spots.iter().find(|s| {
        s.name.starts_with("menu:")
            && (s.name.ends_with(&format!("/{label}")) || command.is_some() && s.also == command)
    });
    match on_screen {
        Some(s) => Some(Hit { at: Some(s.at), found: Found::Yes, first: None }),
        None => title_spot(i, &title, spots),
    }
}
