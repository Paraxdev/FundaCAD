//! What opening a document says about the steps this app cannot build, FundaCAD 1's document/openNotice.ts.

#[cfg(test)]
#[path = "open_notice_tests.rs"]
mod tests;

use std::collections::HashMap;
use std::rc::Rc;

use fundacad_client::Doc;
use fundacad_core::schema::Feature;
use gpui::*;
use serde_json::{json, Value};

use crate::i18n::{self, t, tr};
use crate::overlay::{self, Toast, ToastAction};
use crate::plugins::{self, Found};
use crate::theme::{ActiveTheme, FLOAT_CHIP_RADIUS};
use crate::tools::features;
use crate::ui::chip::{Chip, Tone};

const MOST_NAMES: usize = 3;

/// What a step of one type lacks here.
#[derive(Clone, PartialEq)]
enum Lack {
    Nothing,
    /// The plugin that owns the type, and whether it is only switched off.
    Plugin(String, bool),
    /// Nothing here knows the type.
    Unknown,
}

/// What keeps a plugin from running, None while it runs, true when it is only switched off.
type Off<'a> = &'a dyn Fn(&Found) -> Option<bool>;

fn lack(ty: &str, found: &[Found], off: Off) -> Lack {
    if let Some(f) = found.iter().find(|f| f.manifest.feature_types.iter().any(|t| t == ty)) {
        let Some(off) = off(f) else { return Lack::Nothing };
        return Lack::Plugin(f.manifest.name_in(&i18n::language()).to_owned(), off);
    }
    match serde_json::from_value(json!({ "id": "", "type": ty })) {
        Ok(Feature::Unknown(_)) => Lack::Unknown,
        _ => Lack::Nothing,
    }
}

fn names_of(names: &[String]) -> String {
    let shown = names[..names.len().min(MOST_NAMES)].join(", ");
    match names.len().saturating_sub(MOST_NAMES) {
        0 => shown,
        n => tr!("openNotice.andMore", names = shown, n = n),
    }
}

/// How many steps of `doc` are not built here and one sentence for all of them, None when all are.
fn missing(doc: &Doc, found: &[Found], off: Off) -> Option<(usize, String)> {
    let mut lacks: HashMap<&str, Lack> = HashMap::new();
    let (mut n, mut names, mut only) = (0, Vec::new(), Vec::new());
    for f in features(doc) {
        let Some(ty) = f.get("type").and_then(Value::as_str) else { continue };
        let lack = lacks.entry(ty).or_insert_with(|| lack(ty, found, off));
        let name = match lack {
            Lack::Nothing => continue,
            Lack::Plugin(name, _) => name.clone(),
            Lack::Unknown => {
                let named = f.get("name").and_then(Value::as_str).map(str::trim).filter(|n| !n.is_empty());
                named.unwrap_or(ty).to_owned()
            }
        };
        n += 1;
        if !names.contains(&name) {
            names.push(name);
        }
        if !only.contains(lack) {
            only.push(lack.clone());
        }
    }
    let text = match &only[..] {
        [] => return None,
        [Lack::Plugin(name, true)] => tr!("missingPlugins.turnOn", n = n, name = name.as_str()),
        _ => tr!("openNotice.needsPlugin", n = n, names = names_of(&names)),
    };
    Some((n, text))
}

fn missing_now(doc: &Doc, cx: &App) -> Option<(usize, String)> {
    let off = |f: &Found| {
        let id = &f.manifest.id;
        (!plugins::ready(cx, id)).then(|| f.runs() && !plugins::enabled(cx, id))
    };
    missing(doc, &plugins::found(cx), &off)
}

fn to_plugins() -> ToastAction {
    let run = |window: &mut Window, cx: &mut App| crate::prefs::open_at(crate::prefs::Page::Plugins, window, cx);
    ToastAction { label: t("plugins.command").into(), icon: "plugin", run: Rc::new(run) }
}

/// Says it once, with the way to the plugins.
pub fn say(doc: &Doc, cx: &mut App) {
    if let Some((_, text)) = missing_now(doc, cx) {
        overlay::toast(cx, Toast { action: Some(to_plugins()), ..Toast::warning(text) });
    }
}

impl super::Files {
    /// Works out what the title bar's chip counts, as the document or the plugins changed.
    pub(super) fn count_missing(&mut self, cx: &mut Context<Self>) {
        let missing = self.viewport.read(cx).doc().and_then(|d| missing_now(d, cx)).map_or(0, |(n, _)| n);
        if missing != self.missing {
            self.missing = missing;
            cx.notify();
        }
    }
}

/// While steps of the open document are not built: how many. Clicking it says the whole sentence again.
pub fn chip(cx: &App) -> Option<Stateful<Div>> {
    let n = super::current(cx)?.read(cx).missing;
    if n == 0 {
        return None;
    }
    let chip = Chip::badge(tr!("openNotice.chip", n = n)).icon("plugin").tone(Tone::Warn);
    let ring = crate::ui::tokens::focus_outline(cx.theme());
    let el = div()
        .id("not-built-chip")
        .debug_selector(|| "not-built-chip".into())
        .flex_none()
        .rounded(px(FLOAT_CHIP_RADIUS))
        .squircle()
        .tab_index(0)
        .focus_visible(|s| s.shadow(ring))
        .cursor_pointer()
        .child(chip)
        .on_click(|_, window, cx| {
            let doc = super::current(cx).and_then(|f| f.read(cx).viewport.read(cx).doc().cloned());
            if let Some((_, text)) = doc.and_then(|d| missing_now(&d, cx)) {
                overlay::say_whole(text, vec![to_plugins()], window, cx);
            }
        });
    Some(el)
}
