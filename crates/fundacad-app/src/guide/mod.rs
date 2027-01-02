//! Guides that point at a control or a part of the model: the steps an assistant sends through the live session, and
//! the guided first bracket. Both draw through the one layer, the assistant's first.

mod layer;
mod place;
mod session;
pub mod spots;
mod tour;
pub mod wait;

use std::cell::Cell;
use std::time::Instant;

use gpui::{App, Entity, Global, MouseDownEvent, Pixels, Point, Window};
use serde_json::Value;

pub use layer::layer;
pub use tour::install;

use crate::selection::Pick;
use crate::viewport::point_at::Outline;
use crate::viewport::Viewport;
use session::{Session, Step};
use wait::Snapshot;

/// Ticks of the live session the answer to a step is held back for, until the window has looked for its target.
const HELD: u8 = 5;

#[derive(Default)]
struct Guide {
    agent: Session,
    /// The window's document `agent` guides in, as `Viewport::opened` counts them.
    opened: u64,
    tour: Option<tour::Tour>,
    /// The value box field last typed into and its text.
    typed: Option<(String, String)>,
    held: u8,
    outline: Outline,
    /// The step drawn last and when it came up.
    since: Option<((bool, i64), Instant)>,
}

impl Global for Guide {}

thread_local! {
    static BUBBLE: Cell<Option<place::Box>> = const { Cell::new(None) };
}

/// Whether the bubble covers `at`, where a press leaves an open menu open.
pub fn holds(at: Point<Pixels>) -> bool {
    BUBBLE.get().is_some_and(|b| b.contains(&at))
}

/// `close` for a press outside a popup, one on the bubble keeps it open.
pub fn outside(
    close: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    move |e, window, cx| {
        if !holds(e.position) {
            close(e, window, cx);
        }
    }
}

/// Whether anything is shown or waited for, so the controls note where they are.
pub fn on(cx: &App) -> bool {
    cx.try_global::<Guide>().is_some_and(|g| g.agent.active() || g.tour.is_some())
}

/// The step on screen, whether it is the tour's.
fn shown(cx: &App) -> Option<(Step, bool)> {
    let g = cx.try_global::<Guide>()?;
    let agent = g.agent.showing().map(|s| (s.clone(), false));
    agent.or_else(|| Some((g.tour.as_ref()?.step.clone(), true)).filter(|_| !crate::home::is_shown(cx)))
}

/// A step belongs to the document it was made for, and ends where another is opened in the window.
fn keep_to_document(viewport: &Entity<Viewport>, cx: &mut App) {
    let opened = viewport.read(cx).opened();
    let g = cx.default_global::<Guide>();
    if std::mem::replace(&mut g.opened, opened) != opened && g.agent.active() {
        g.agent.leave();
        cx.refresh_windows();
    }
}

/// Takes what an assistant sent.
pub fn apply(commands: &[Value], viewport: &Entity<Viewport>, cx: &mut App) {
    keep_to_document(viewport, cx);
    if commands.is_empty() {
        return;
    }
    let now = snapshot(viewport.read(cx), cx);
    let g = cx.default_global::<Guide>();
    g.agent.apply(commands, &now);
    let takes_over = g.agent.showing().is_some();
    if takes_over {
        tour::end(tour::End::Assistant, cx);
    }
    cx.refresh_windows();
}

/// What the assistant is told, None while the window has yet to look for a step's target.
pub fn state(cx: &mut App) -> Option<Value> {
    let g = cx.default_global::<Guide>();
    if g.agent.unlocated() && g.held < HELD {
        g.held += 1;
        return None;
    }
    g.held = 0;
    Some(g.agent.json())
}

/// Sharing ended, so the assistant's steps go with it.
pub fn forget_agent(cx: &mut App) {
    if let Some(g) = cx.has_global::<Guide>().then(|| cx.global_mut::<Guide>()) {
        g.agent = Session::default();
    }
}

fn next(tour: bool, cx: &mut App) {
    match tour {
        true => tour::next(cx),
        false => cx.global_mut::<Guide>().agent.next(),
    }
    cx.refresh_windows();
}

fn stop(tour: bool, cx: &mut App) {
    match tour {
        true => tour::end(tour::End::Stopped, cx),
        false => cx.global_mut::<Guide>().agent.stop(),
    }
    cx.refresh_windows();
}

/// Escape ends the guide on screen. The tour leaves it to what is at work in the view first.
pub fn escape(typing: bool, viewport: &Entity<Viewport>, cx: &mut App) -> bool {
    let Some((_, tour)) = shown(cx) else { return false };
    let v = viewport.read(cx);
    let at_work = typing
        || v.running().is_some()
        || v.edge_readout().is_some()
        || v.picking_plane()
        || v.sketch_rail().is_some_and(|(_, tool, _)| tool.is_some())
        || !v.selection().picks.is_empty();
    if tour && at_work {
        return false;
    }
    stop(tour, cx);
    true
}

/// A value field was typed into, `key` its shell field's.
pub fn typed(key: &str, text: &str, cx: &mut App) {
    if on(cx) {
        let field = key.rsplit(':').next().unwrap_or(key).to_string();
        cx.global_mut::<Guide>().typed = Some((field, text.to_string()));
    }
}

/// Reads the window for an open wait and for the tour, called as it is drawn.
pub fn look(viewport: &Entity<Viewport>, exporting: bool, cx: &mut App) {
    BUBBLE.set(None);
    if !on(cx) {
        return;
    }
    keep_to_document(viewport, cx);
    if cx.global::<Guide>().agent.waiting() {
        let now = snapshot(viewport.read(cx), cx);
        cx.global_mut::<Guide>().agent.observe(now);
    }
    tour::look(viewport, exporting, cx);
}

fn features(v: &Viewport) -> impl Iterator<Item = &Value> {
    v.doc().and_then(|d| d.get("features")).and_then(Value::as_array).into_iter().flatten()
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_string()
}

/// The running tool as its button reads and its id.
fn tool(v: &Viewport, cx: &App) -> Option<(String, String)> {
    if let Some(run) = v.running() {
        let kind = features(v).find(|f| f["id"].as_str() == Some(&run.feature)).map(|f| text(f, "type"));
        return Some((run.title.clone(), kind.unwrap_or_default()));
    }
    if let Some(edge) = v.edge_readout() {
        let id = if edge.fillet { "fillet" } else { "chamfer" };
        return Some((crate::commands::label(cx, id).to_string(), id.to_string()));
    }
    let armed = v.sketch_rail()?.1?;
    Some((crate::commands::label(cx, armed).to_string(), armed.to_string()))
}

fn snapshot(v: &Viewport, cx: &App) -> Snapshot {
    let mut now = Snapshot {
        tool: tool(v, cx),
        features: features(v).map(|f| (text(f, "id"), text(f, "type"))).collect(),
        value: cx.try_global::<Guide>().and_then(|g| g.typed.clone()),
        ..Snapshot::default()
    };
    if let Some((field, size)) = v.typed_size() {
        now.value = Some((field.to_string(), size));
    }
    for p in &v.selection().picks {
        match p {
            Pick::Face { .. } => now.faces += 1,
            Pick::Edge { .. } => now.edges += 1,
            Pick::Body { .. } => now.bodies += 1,
            _ => {}
        }
    }
    now
}

#[cfg(test)]
#[path = "guide_tests.rs"]
mod tests;
