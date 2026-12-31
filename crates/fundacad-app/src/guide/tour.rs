//! The guided first bracket, the manual page's fourteen steps. A step ends when the window shows what it asked for or
//! on Next, and undoing takes no step back.

#[cfg(test)]
#[path = "tour_tests.rs"]
mod tests;

use std::time::{Duration, Instant};

use gpui::{App, Entity};
use serde_json::Value;

use super::session::{Step, Target};
use super::Guide;
use crate::i18n::{t, tr, Label};
use crate::overlay::{self, Toast};
use crate::viewport::Viewport;

const HINT: Duration = Duration::from_secs(6);
/// An L is closed by six lines, so six without an area inside miss their first corner.
const LINES: usize = 6;

pub struct Tour {
    pub step: Step,
    at: usize,
    /// Which document it runs in, by the view's count of opened ones.
    opened: u64,
    /// The extrude's distance as the step came up.
    distance: Option<Value>,
    hint: Option<String>,
    since: Instant,
    /// Next was pressed, taken at the next look.
    skipped: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Finished,
    Stopped,
    Opened,
    Assistant,
}

/// What the steps look at.
#[derive(Clone, Debug, Default)]
struct Facts {
    picking_plane: bool,
    sketching: bool,
    tool: String,
    lines: usize,
    regions: usize,
    /// Id, type and distance of each step no tool is at work on.
    kept: Vec<(String, String, Value)>,
    building: bool,
    bodies: usize,
    exporting: bool,
}

impl Facts {
    fn read(v: &Viewport, exporting: bool, cx: &App) -> Facts {
        let sketch = v.sketch_facts();
        let kept = super::features(v).filter(|f| v.editing_step() != f["id"].as_str());
        Facts {
            picking_plane: v.picking_plane(),
            sketching: v.sketching(),
            tool: super::tool(v, cx).map(|(_, id)| id).unwrap_or_default(),
            lines: sketch.as_ref().map_or(0, |s| s.lines),
            regions: sketch.as_ref().map_or(0, |s| s.regions),
            kept: kept.map(|f| (super::text(f, "id"), super::text(f, "type"), f["distance"].clone())).collect(),
            building: v.building(),
            bodies: v.body_count(),
            exporting,
        }
    }

    fn latest(&self, kind: &str) -> Option<&(String, String, Value)> {
        self.kept.iter().rev().find(|(_, k, _)| k == kind)
    }

    fn has(&self, kind: &str) -> bool {
        self.latest(kind).is_some()
    }

    fn distance(&self) -> Option<Value> {
        self.latest("extrude").map(|(_, _, d)| d.clone())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Sketch,
    Plane,
    Line,
    Draw,
    Finish,
    Extrude,
    Depth,
    Fillet,
    Edge,
    Hole,
    Place,
    Edit,
    Export,
    Done,
}

const STEPS: [At; 14] = [
    At::Sketch,
    At::Plane,
    At::Line,
    At::Draw,
    At::Finish,
    At::Extrude,
    At::Depth,
    At::Fillet,
    At::Edge,
    At::Hole,
    At::Place,
    At::Edit,
    At::Export,
    At::Done,
];

/// The key `id` runs by now, none on a phone, when it has none or is a single key while those are off.
fn key(id: &str, cx: &App) -> Option<String> {
    if crate::ui::compact::on() {
        return None;
    }
    let key = crate::commands::hint(cx, id)?.to_string();
    let single = key.trim_start_matches("Shift+").chars().count() == 1;
    (!single || crate::commands::single_keys(cx)).then_some(key)
}

impl At {
    fn target(self, now: &Facts) -> Target {
        let ui = |id: &str| Target::Ui(id.to_string());
        match self {
            At::Sketch => ui("action:sketch"),
            At::Line => ui("action:line"),
            At::Finish => ui("action:finish"),
            At::Extrude => ui("pick:extrude"),
            At::Fillet => ui("pick:fillet"),
            At::Hole => ui("pick:hole"),
            At::Edit => match now.latest("extrude") {
                Some((id, _, _)) => Target::Ui(format!("feature:{id}")),
                None => ui(super::spots::TIMELINE),
            },
            At::Export => ui("menu:File/Export..."),
            At::Plane | At::Draw | At::Depth | At::Edge | At::Place | At::Done => Target::None,
        }
    }

    fn caption(self, cx: &App) -> String {
        let press = |line: &'static str, tool: &'static str, id: &str| {
            let key = key(id, cx);
            let has = if key.is_some() { "yes" } else { "no" };
            tr!(line, tool = t(tool), has = has, key = key.unwrap_or_default())
        };
        match self {
            At::Sketch => press("tour.bracket.sketch", "tool.sketch", "sketch"),
            At::Plane => t("tour.bracket.plane"),
            At::Line => press("tour.bracket.line", "tool.line", "line"),
            At::Draw => t("tour.bracket.draw"),
            At::Finish => tr!("tour.bracket.finish", tool = t("rail.exitSketching")),
            At::Extrude => press("tour.bracket.extrude", "tool.extrude", "extrude"),
            At::Depth => t("tour.bracket.depth"),
            At::Fillet => press("tour.bracket.fillet", "tool.fillet", "fillet"),
            At::Edge => t("tour.bracket.edge"),
            At::Hole => press("tour.bracket.hole", "tool.hole", "hole"),
            At::Place => t("tour.bracket.place"),
            At::Edit => tr!("tour.bracket.edit", history = t("history.title"), tool = t("tool.extrude")),
            At::Export => {
                let key = key("save", cx);
                let has = if key.is_some() { "yes" } else { "no" };
                let (file, export) = (t("menu.file"), t("menu.file.export"));
                tr!("tour.bracket.export", has = has, key = key.unwrap_or_default(), file = file, export = export)
            }
            At::Done => {
                tr!("tour.bracket.done", home = t("menu.file.home"), help = t("menu.help"))
            }
        }
    }

    /// `was` is the extrude's distance as the step came up. The last step ends on Next only.
    fn done(self, now: &Facts, was: Option<&Value>) -> bool {
        match self {
            At::Sketch => now.picking_plane || now.sketching,
            At::Plane => now.sketching,
            At::Line => now.sketching && (now.tool == "line" || now.lines > 0),
            At::Draw => now.regions > 0,
            At::Finish => !now.sketching && now.has("sketch"),
            At::Extrude => now.tool == "extrude" || now.has("extrude"),
            At::Depth => now.has("extrude") && !now.building && now.bodies > 0,
            At::Fillet => now.tool == "fillet" || now.has("fillet"),
            At::Edge => now.has("fillet"),
            At::Hole => now.tool == "hole" || now.has("hole"),
            At::Place => now.has("hole"),
            At::Edit => was.is_some() && now.distance().is_some_and(|d| Some(&d) != was),
            At::Export => now.exporting,
            At::Done => false,
        }
    }
}

impl Tour {
    /// The first step from `at` on that is still to do.
    fn at(mut at: usize, opened: u64, now: &Facts, cx: &mut App) -> Tour {
        let distance = now.distance();
        while at + 1 < STEPS.len() && STEPS[at].done(now, distance.as_ref()) {
            at += 1;
        }
        let n = at as i64 + 1;
        let step = Step {
            seq: n,
            step: n,
            of: STEPS.len() as i64,
            caption: STEPS[at].caption(cx),
            keys: None,
            target: STEPS[at].target(now),
            found: None,
            next: false,
        };
        // The hint is due without anything else drawing the window.
        cx.spawn(async move |cx| {
            cx.background_executor().timer(HINT).await;
            cx.update(|cx| cx.refresh_windows());
        })
        .detach();
        Tour { step, at, opened, distance, hint: None, since: cx.background_executor().now(), skipped: false }
    }
}

pub fn install(cx: &mut App) {
    use crate::commands::{register, Group};
    register(cx, "first-bracket", Label::Command("command.firstBracket"), Group::Help, |window, cx| {
        if cx.default_global::<Guide>().agent.active() {
            overlay::toast(cx, Toast::warning(t("tour.bracket.refused")));
            return;
        }
        let Some(files) = crate::files::current(cx) else { return };
        crate::files::new_named(files, t("tour.bracket.document"), window, cx, start);
    });
}

fn start(viewport: &Entity<Viewport>, cx: &mut App) {
    let v = viewport.read(cx);
    let (opened, now) = (v.opened(), Facts::read(v, false, cx));
    let tour = Tour::at(0, opened, &now, cx);
    cx.default_global::<Guide>().tour = Some(tour);
    cx.refresh_windows();
}

pub fn look(viewport: &Entity<Viewport>, exporting: bool, cx: &mut App) {
    let Some(tour) = &cx.global::<Guide>().tour else { return };
    let v = viewport.read(cx);
    if v.opened() != tour.opened {
        return end(End::Opened, cx);
    }
    let now = Facts::read(v, exporting, cx);
    let step = STEPS[tour.at];
    let (at, opened) = (tour.at, tour.opened);
    if tour.skipped || step.done(&now, tour.distance.as_ref()) {
        let tour = Tour::at(at + 1, opened, &now, cx);
        cx.global_mut::<Guide>().tour = Some(tour);
        return;
    }
    let late = cx.background_executor().now().duration_since(tour.since) >= HINT;
    let open = late && step == At::Draw && now.lines >= LINES && now.regions == 0;
    // Read each time, as undoing may have taken the row it stands on, and the language or a key may have changed.
    let (target, caption) = (step.target(&now), step.caption(cx));
    if let Some(tour) = &mut cx.global_mut::<Guide>().tour {
        tour.hint = open.then(|| t("tour.bracket.drawOpen"));
        (tour.step.target, tour.step.caption) = (target, caption);
    }
}

pub fn next(cx: &mut App) {
    let Some(tour) = &mut cx.global_mut::<Guide>().tour else { return };
    if tour.at + 1 >= STEPS.len() {
        return end(End::Finished, cx);
    }
    tour.skipped = true;
}

pub fn end(why: End, cx: &mut App) {
    if cx.default_global::<Guide>().tour.take().is_none() {
        return;
    }
    let line = match why {
        End::Finished => tr!("tour.bracket.finished", keys = key("save", cx).unwrap_or_else(|| "Ctrl+S".into())),
        End::Opened => t("tour.bracket.opened"),
        End::Assistant => t("tour.bracket.assistant"),
        End::Stopped => return,
    };
    cx.defer(move |cx| overlay::toast(cx, Toast::info(line)));
}

pub fn hint(tour: bool, cx: &App) -> Option<String> {
    cx.try_global::<Guide>()?.tour.as_ref().filter(|_| tour)?.hint.clone()
}
