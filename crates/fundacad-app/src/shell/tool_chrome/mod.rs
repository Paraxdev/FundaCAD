//! FundaCAD 1's chrome of a running tool: the prompt pill at the bottom middle of the view (PromptBanner.vue) and
//! the chip at the head of the rail with the tool's name and Esc. A feature tool gets it from its
//! run, any other tool, as the sketch tools, sets its own with `show` and takes it down with `clear`.

pub mod chip;
pub mod pill;
mod prompt;

use gpui::{App, Div, Global, ParentElement as _, SharedString, Styled as _};
use serde_json::Value;

pub use prompt::Prompt;
// Note: Prompt::segments is public, so a tool that builds or reads one can name its pieces.
#[allow(unused_imports)]
pub use prompt::Segment;

use crate::theme::{Theme, FS_SMALL};
use crate::ui::{for_fingers, text};
use crate::viewport::Viewport;

/// What the chip and the pill show for the tool that holds the view.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolChrome {
    /// "Extrude", bold in the pill and the chip's label.
    pub name: SharedString,
    /// The key that starts the tool, "E", as a cap beside the name.
    pub key: Option<SharedString>,
    pub prompt: Prompt,
}

impl ToolChrome {
    pub fn new(name: impl Into<SharedString>) -> Self {
        ToolChrome { name: name.into(), ..Default::default() }
    }

    pub fn key(mut self, key: Option<impl Into<SharedString>>) -> Self {
        self.key = key.map(Into::into);
        self
    }

    /// A `Prompt` or an FC1 style line, "Click a profile · Enter".
    pub fn prompt(mut self, prompt: impl Into<Prompt>) -> Self {
        self.prompt = prompt.into();
        self
    }
}

#[derive(Default)]
pub(super) struct Shown(Option<ToolChrome>);

impl Global for Shown {}

/// Puts up a tool's chrome over whatever a running feature tool shows, until `clear` or another document opens.
pub fn show(cx: &mut App, chrome: ToolChrome) {
    if shown(cx) != Some(&chrome) {
        cx.set_global(Shown(Some(chrome)));
        cx.refresh_windows();
    }
}

pub fn clear(cx: &mut App) {
    if shown(cx).is_some() {
        cx.set_global(Shown(None));
        cx.refresh_windows();
    }
}

pub fn shown(cx: &App) -> Option<&ToolChrome> {
    cx.try_global::<Shown>().and_then(|s| s.0.as_ref())
}

/// The key that starts the tool which makes a feature of this type, as the key table has it now.
pub fn start_key(kind: &str, cx: &App) -> Option<SharedString> {
    super::rail::model::ribbon_tool(kind).and_then(|t| crate::commands::hint(cx, t.action))
}

/// The chrome of the running feature tool: its name and start key, and what it wants next, the armed target or the
/// move gizmo's line, and Enter and Esc when it waits on neither.
pub fn of_run(v: &Viewport, cx: &App) -> Option<ToolChrome> {
    let run = v.running()?;
    let f = v.doc().and_then(|d| crate::tools::feature(d, &run.feature));
    let kind = f.and_then(|f| f.get("type").and_then(Value::as_str)).unwrap_or_default();
    // One command starts both treatments in FundaCAD 1, its key stays F across a Tab to chamfer.
    let kind = if kind == "chamfer" { "fillet" } else { kind };
    let missing = v.doc().and_then(|d| run.missing(d)).is_some();
    let edited = f.filter(|f| super::value_popup::popup_type(f).is_some()).and_then(|f| match run.arm.as_ref() {
        Some(arm) if missing => super::value_popup::tools::pick_prompt(f, arm),
        _ if v.gizmo_prompt().is_some() => None,
        _ => match v.radial_size() {
            Some(s) => Some(super::value_popup::tools::round_prompt(s.full)),
            None => super::value_popup::tools::carry_prompt(f, run.pinned, v.carries_on()),
        },
    });
    let follows = f.zip(run.arm.as_ref()).filter(|(f, arm)| crate::tools::datum::follows(f, arm.field));
    let datum = follows.and_then(|(f, arm)| crate::tools::datum::ask(f, arm)).map(crate::i18n::t);
    let own = crate::viewport::repick::prompt(run).or(datum).or(edited);
    let prompt = match (own, run.arm.as_ref(), v.gizmo_prompt()) {
        (Some(line), _, _) => Prompt::parse(&line),
        (None, Some(arm), _) => {
            let line = f.and_then(|f| crate::tools::build::pick_prompt(f, arm));
            Prompt::parse(&line.unwrap_or_else(|| super::tool_card::prompt(arm)))
        }
        (None, None, Some(line)) => Prompt::parse(&line),
        (None, None, None) => Prompt::default().key("Enter").key("Esc"),
    };
    Some(ToolChrome::new(run.title.clone()).key(start_key(kind, cx)).prompt(prompt))
}

/// The chrome on screen: one a tool put up, else the running feature tool's. Without keys on a phone or tablet.
pub fn current(v: &Viewport, cx: &App) -> Option<ToolChrome> {
    let c = shown(cx).cloned().or_else(|| of_run(v, cx))?;
    Some(if for_fingers(cx) { ToolChrome { key: None, prompt: c.prompt.without_keys(), ..c } } else { c })
}

/// A line of help as `current` words its prompt, None when it was about keys alone.
fn for_reader(line: String) -> Option<String> {
    if !crate::ui::fingers() {
        return Some(line);
    }
    let kept = Prompt::parse(&line).without_keys();
    (!kept.is_empty()).then(|| kept.line().to_string())
}

/// The status line. Beside the pill it is the sketch's alone, on a phone the news alone, over whatever is open.
pub(super) fn said_line(v: &Viewport, compact: bool, hints: bool, pill: bool) -> Option<String> {
    let news = || match v.news_is_hint() {
        true => v.news().and_then(for_reader),
        false => v.news(),
    };
    if compact {
        return news().or_else(|| v.asks().filter(|_| hints && !pill).and_then(for_reader));
    }
    let shown = hints && (!pill || v.sketch_rail().is_some());
    let parts: Vec<_> = v.asks().and_then(for_reader).into_iter().chain(news()).filter(|_| shown).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// "Esc to cancel" at the head of a tool's card, where there is a key for it.
pub(super) fn esc_note(t: &Theme, cx: &App) -> Option<Div> {
    (!for_fingers(cx)).then(|| text(t, FS_SMALL).text_color(t.text_mute).child(crate::i18n::t("mirror.escCancel")))
}

#[cfg(test)]
#[path = "chrome_tests.rs"]
mod tests;
