//! The plugin tools that fit what is picked. A package lists them in its manifest's `contributes.tools`, by the
//! feature type whose form a command starts or by the picks the command takes.

#[cfg(test)]
#[path = "offers_tests.rs"]
mod tests;

use gpui::{App, Global, SharedString};
use serde_json::Value;

use super::{forms, icons, manifest, Found};
use crate::commands::Command;
use crate::i18n::tr;
use crate::selection::PickKind;
use crate::shell::rail::model::Counts;

const MAX_TOOLS: usize = 64;
const MAX_FITS: usize = 4;
const LIST: &str = "contributes.tools";

/// From `min` to `max` picks of one kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    pick: PickKind,
    min: usize,
    max: Option<usize>,
}

impl Fit {
    fn read(v: &Value) -> Option<Fit> {
        let pick = match v.get("pick")?.as_str()? {
            "faces" => PickKind::Face,
            "edges" => PickKind::Edge,
            "bodies" => PickKind::Body,
            _ => return None,
        };
        let count = |key: &str| match v.get(key) {
            None => Some(None),
            Some(n) => n.as_u64().filter(|n| *n > 0).map(|n| Some(n as usize)),
        };
        let (min, max) = (count("min")?.unwrap_or(1), count("max")?);
        max.is_none_or(|max| min <= max).then_some(Fit { pick, min, max })
    }

    fn takes(&self, kind: PickKind, n: usize) -> bool {
        self.pick == kind && n >= self.min && self.max.is_none_or(|max| n <= max)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shows {
    /// With the picks the form of this type takes, and its icon.
    Feature(String),
    Fits(Vec<Fit>, Option<String>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    command: String,
    shows: Shows,
}

impl Tool {
    fn read(at: usize, v: &Value, types: &[String]) -> Result<Tool, String> {
        let text = |key: &str| match v.get(key) {
            None => Ok(None),
            Some(Value::String(s)) if !s.is_empty() => Ok(Some(s.clone())),
            Some(_) => Err(tr!("plugins.manifest.notText", field = format!("{LIST}[{at}].{key}"))),
        };
        let command =
            text("command")?.ok_or_else(|| tr!("plugins.manifest.missing", field = format!("{LIST}[{at}].command")))?;
        let shows = match (text("feature")?, v.get("fits")) {
            (Some(ty), None) if types.contains(&ty) => Shows::Feature(ty),
            (Some(ty), None) => return Err(tr!("plugins.manifest.notFeatureType", value = ty)),
            (None, Some(fits)) => {
                let fits = fits.as_array().filter(|a| (1..=MAX_FITS).contains(&a.len()));
                let fits = fits.and_then(|a| a.iter().map(Fit::read).collect::<Option<Vec<Fit>>>());
                let fits = fits.ok_or_else(|| tr!("plugins.manifest.toolFits", command = &command, max = MAX_FITS))?;
                Shows::Fits(fits, text("icon")?)
            }
            _ => return Err(tr!("plugins.manifest.toolSource", command = &command)),
        };
        Ok(Tool { command, shows })
    }
}

/// The tools a manifest lists, None without a `contributes`, and what is wrong with the entries left out.
pub fn read(manifest: &Value, types: &[String]) -> (Option<Vec<Tool>>, Vec<String>) {
    let Some(contributes) = manifest.get("contributes") else { return (None, Vec::new()) };
    let (mut tools, mut faults) = (Vec::<Tool>::new(), Vec::new());
    let entries = match contributes.get("tools") {
        None if contributes.is_object() => &[][..],
        Some(Value::Array(a)) => a,
        _ => {
            faults.push(tr!("plugins.manifest.notList", field = LIST));
            &[]
        }
    };
    if entries.len() > MAX_TOOLS {
        faults.push(tr!("plugins.manifest.toolMany", max = MAX_TOOLS));
    }
    for (at, entry) in entries.iter().take(MAX_TOOLS).enumerate() {
        match Tool::read(at, entry, types) {
            Ok(t) if tools.iter().any(|o| o.command == t.command) => {
                faults.push(tr!("plugins.manifest.twice", field = LIST, value = t.command))
            }
            Ok(t) => tools.push(t),
            Err(why) => faults.push(why),
        }
    }
    (Some(tools), faults)
}

/// The tools of packages published before `contributes`, as (plugin, command, feature type).
const PUBLISHED: &[(&str, &str, &str)] = &[
    ("FundaCAD.PrintToolbox", "print-teardrop", "teardropHole"),
    ("FundaCAD.PrintToolbox", "print-roof-bridge", "roofBridge"),
    ("FundaCAD.PrintToolbox", "print-counterbore-bridge", "counterboreBridge"),
    ("FundaCAD.PrintToolbox", "print-sacrificial-layer", "sacrificialLayer"),
    ("FundaCAD.PrintToolbox", "print-thread-ribs", "threadRibs"),
    ("FundaCAD.PrintToolbox", "print-zip-tie-channel", "zipTieChannel"),
    ("FundaCAD.PrintToolbox", "print-elephant-foot-chamfer", "elephantFootChamfer"),
    ("FundaCAD.PrintToolbox", "print-vertical-fillet", "verticalFillet"),
    ("FundaCAD.PrintToolbox", "print-lip-groove", "lipGroove"),
    ("FundaCAD.PrintToolbox", "print-screw-boss", "screwBoss"),
    ("FundaCAD.PrintToolbox", "print-snap-hook", "snapHook"),
    ("FundaCAD.Texture", "texture", "texture"),
];

fn published(id: &str) -> Vec<Tool> {
    let own = PUBLISHED.iter().filter(|(plugin, ..)| manifest::same_id(plugin, id));
    own.map(|(_, command, ty)| Tool { command: (*command).into(), shows: Shows::Feature((*ty).into()) }).collect()
}

struct Rule {
    id: &'static str,
    shows: Shows,
    glyph: SharedString,
}

/// The listed tools of every package found, in the order of the packages and of each manifest.
#[derive(Default)]
struct Rules(Vec<Rule>);

impl Global for Rules {}

pub(super) fn sync(found: &[Found], cx: &mut App) {
    let mut rules = Vec::new();
    for f in found.iter().filter(|f| !f.native && f.manifest.logic.is_some()) {
        let id = &f.manifest.id;
        let tools = f.manifest.tools.clone().unwrap_or_else(|| published(id));
        let fits = |t: &Tool| matches!(t.shows, Shows::Fits(..));
        let own = f.dir.as_ref().filter(|_| tools.iter().any(fits)).map(|d| icons::Own::read(d)).unwrap_or_default();
        for t in tools {
            let glyph = match &t.shows {
                Shows::Fits(_, icon) => own.glyph(icon.as_deref(), &t.command),
                Shows::Feature(_) => None,
            };
            rules.push(Rule {
                id: super::running::interned(super::command_id(id, &t.command)),
                shows: t.shows,
                glyph: glyph.unwrap_or_else(|| icons::GENERIC.to_owned()).into(),
            });
        }
    }
    cx.set_global(Rules(rules));
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub id: &'static str,
    pub label: SharedString,
    pub glyph: SharedString,
}

/// The tools among the commands `live` that take `n` picks of `kind`. A form's own `min` and `max` are left to the
/// form, some of them take nothing at all.
pub fn tools_for(cx: &App, live: &[Command], kind: PickKind, n: usize) -> Vec<Offer> {
    let Some(rules) = cx.try_global::<Rules>().filter(|_| n > 0) else { return Vec::new() };
    let offer = |r: &Rule| {
        let glyph = match &r.shows {
            Shows::Fits(fits, _) => fits.iter().any(|f| f.takes(kind, n)).then(|| r.glyph.clone())?,
            Shows::Feature(ty) => {
                let form = forms::kind(ty).filter(|k| k.form.is_some_and(|f| f.picks(kind)))?;
                form.glyph.into()
            }
        };
        let command = live.iter().find(|c| c.id == r.id)?;
        Some(Offer { id: r.id, label: command.label.clone(), glyph })
    };
    rules.0.iter().filter_map(offer).collect()
}

/// The commands among `live` that take what is selected now.
pub fn for_selection(cx: &App, live: &[Command]) -> Vec<&'static str> {
    let Some(v) = super::running::viewport(cx) else { return Vec::new() };
    let Some((kind, n)) = Counts::of(v.read(cx).selection()).primary() else { return Vec::new() };
    tools_for(cx, live, kind.pick(), n).into_iter().map(|o| o.id).collect()
}

/// Registers `ids` as tools of a plugin that take any number of `pick`.
#[cfg(test)]
pub fn offer_for_test(cx: &mut App, ids: &[&'static str], pick: PickKind) {
    let fits = Shows::Fits(vec![Fit { pick, min: 1, max: None }], None);
    for id in ids {
        crate::commands::register(cx, id, *id, crate::commands::Group::Tools, |_, _| {});
    }
    let rule = |id: &&'static str| Rule { id, shows: fits.clone(), glyph: icons::GENERIC.into() };
    cx.set_global(Rules(ids.iter().map(rule).collect()));
}

#[cfg(test)]
pub fn look_at_for_test(cx: &mut App, v: &gpui::Entity<crate::viewport::Viewport>) {
    cx.set_global(super::running::HostViewport(v.downgrade()));
}
