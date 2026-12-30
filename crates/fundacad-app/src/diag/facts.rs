//! What a problem report says about this run by itself, in English as the log is: counts, versions and settings, never
//! what the document holds or is called.

use gpui::App;

use super::entries::{self, Entry};
use super::{report, scrub};
use crate::plugins::Found;
use crate::viewport::trace::avail::{self, Avail};
use crate::viewport::Viewport;

/// The newest errors and warnings quoted.
const RECENT: usize = 20;
/// Of one of them, the log has the rest.
const RECENT_CAP: usize = 400;

/// The names a report hides: of the open document and what is in it, and of the files opened lately.
pub fn names(cx: &App) -> Vec<String> {
    let mut names: Vec<String> = crate::files::recent::list(cx)
        .iter()
        .filter_map(|r| Some(r.path.file_stem()?.to_string_lossy().into_owned()))
        .collect();
    if let Some(files) = crate::files::current(cx) {
        let files = files.read(cx);
        let untitled = crate::files::shown_name(None);
        names.extend(Some(files.name()).filter(|n| *n != untitled).map(|n| n.to_string()));
        if let Some(doc) = files.viewport().read(cx).doc() {
            scrub::written_map(doc, &mut names);
        }
    }
    scrub::sorted(names)
}

/// Heading and value, one line of the report each.
pub fn lines(cx: &App) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let files = crate::files::current(cx);
    if let Some(v) = files.as_ref().map(|f| f.read(cx).viewport().read(cx)) {
        out.extend(view_lines(v));
    }
    out.push(("path tracing", tracing(&avail::get(), avail::adapter())));
    out.push(("accessibility", accessibility(cx)));
    out.push(("plugins", plugins(&crate::plugins::found(cx), |id| !crate::plugins::enabled(cx, id))));
    out
}

fn view_lines(v: &Viewport) -> Vec<(&'static str, String)> {
    let d = v.display();
    let (bodies, triangles) = v.scene_size();
    let rebuilds: Vec<&str> = v.rebuilds().collect();
    vec![
        ("graphics", v.backend().unwrap_or("no device yet").to_owned()),
        (
            "render mode",
            format!("{:?}, {} performance", d.view_mode, crate::prefs::render_mode::current().id()).to_lowercase(),
        ),
        ("scene", format!("{bodies} bodies, {triangles} triangles")),
        ("last rebuilds", if rebuilds.is_empty() { "none".into() } else { rebuilds.join("\n  ") }),
    ]
}

fn tracing(avail: &Avail, adapter: Option<String>) -> String {
    let state = match avail {
        Avail::Refused { class, text, .. } => format!("refused, {}: {text}", class.unwrap_or("device")),
        other => format!("{other:?}").to_lowercase(),
    };
    adapter.map_or(state.clone(), |a| format!("{state}, on {a}"))
}

fn accessibility(cx: &App) -> String {
    let on = |v: bool| if v { "on" } else { "off" };
    let state = crate::theme::state(cx);
    let s = state.settings();
    let contrast = match s.contrast {
        crate::theme::Contrast::System => format!("system, now {:?}", state.contrast()),
        set => format!("{set:?}"),
    };
    format!(
        "interface size {} %, contrast {}, solid panels {}, animations {}, larger targets {}, messages stay {}, language {}",
        crate::prefs::size(),
        contrast.to_lowercase(),
        on(s.solid),
        on(s.motion),
        on(s.large_targets),
        crate::overlay::NoticeTime::saved().id(),
        crate::i18n::current().code(),
    )
}

fn plugins(found: &[Found], off: impl Fn(&str) -> bool) -> String {
    let said: Vec<String> = found
        .iter()
        .map(|f| {
            let m = &f.manifest;
            let state = match (&f.problem, off(&m.id)) {
                (Some(_), _) => " (does not load)",
                (None, true) => " (off)",
                (None, false) => "",
            };
            format!("{} {}{state}", m.id, m.version)
        })
        .collect();
    if said.is_empty() {
        "none".into()
    } else {
        said.join(", ")
    }
}

/// What went wrong, oldest first.
pub fn recent(names: &[String]) -> Vec<String> {
    let all = entries::all();
    let wrong = all.iter().filter(|e| e.level <= log::Level::Warn);
    let mut newest: Vec<&Entry> = wrong.rev().take(RECENT).collect();
    newest.reverse();
    newest.iter().map(|e| report::cut(&scrub::scrub(&e.line(), names), RECENT_CAP)).collect()
}
