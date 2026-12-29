//! What opening a document says about the steps this app cannot build, FundaCAD 1's document/openNotice.ts.

#[cfg(test)]
#[path = "open_notice_tests.rs"]
mod tests;

use std::collections::HashMap;

use fundacad_client::Doc;
use fundacad_core::schema::Feature;
use gpui::App;
use serde_json::{json, Value};

use crate::i18n::{self, t, tr};
use crate::overlay::{self, Toast};
use crate::plugins::{self, Found};
use crate::tools::features;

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

/// One sentence for every step of `doc` that is not built here, None when all are.
pub fn text(doc: &Doc, found: &[Found], off: Off) -> Option<String> {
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
    match &only[..] {
        [] => None,
        [Lack::Plugin(name, true)] => Some(tr!("missingPlugins.turnOn", n = n, name = name.as_str())),
        _ => Some(tr!("openNotice.needsPlugin", n = n, names = names_of(&names))),
    }
}

/// Says it once, with the way to the plugins.
pub fn say(doc: &Doc, cx: &mut App) {
    let off = |f: &Found| {
        let id = &f.manifest.id;
        (!plugins::ready(cx, id)).then(|| f.runs() && !plugins::enabled(cx, id))
    };
    let Some(text) = text(doc, &plugins::found(cx), &off) else { return };
    let toast = Toast::warning(text).with_action("plugin", t("plugins.command"), |window, cx| {
        crate::prefs::open_at(crate::prefs::Page::Plugins, window, cx);
    });
    overlay::toast(cx, toast);
}
