//! What a screen reader hears without looking for it: results, prompts and errors, as live elements at the end of the
//! window. Nothing is worked out while no screen reader runs.

#[cfg(test)]
#[path = "announce_tests.rs"]
mod tests;

use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::accesskit::Live;
use gpui::*;

use super::describe;
use super::tool_chrome::{self, ToolChrome};
use crate::i18n::{t, tr};
use crate::overlay::{Toast, ToastKind};
use crate::prefs::announcements::{self, Level};
use crate::prefs::units;
use crate::selection::Pick;
use crate::sketch::hold::Hold;
use crate::ui::tokens::BORDER;
use crate::viewport::Viewport;

/// What comes within this time is said as one line.
const JOIN: Duration = Duration::from_millis(150);
/// A change that may go on, as a held arrow key, is said once it rests.
const REST: Duration = Duration::from_millis(300);
/// A line still in the window after this would be found by someone walking through it.
const STAY: Duration = Duration::from_secs(5);
/// The same words through the other door within this time are the same news.
const SAME: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Weight {
    Error,
    Result,
    Detail,
}

impl Weight {
    fn told_at(self, level: Level) -> bool {
        match level {
            Level::Off => false,
            Level::Errors => self == Weight::Error,
            Level::Normal => self <= Weight::Result,
            Level::Verbose => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Door {
    Message,
    View,
}

/// One thing to say. `of` names what it is about, a later detail of the same takes its place.
#[derive(Clone, Debug, PartialEq)]
struct Said {
    weight: Weight,
    of: &'static str,
    text: String,
}

struct Waiting {
    said: Said,
    due: Instant,
}

struct Line {
    /// A new one makes a new node, so a wanted repeat is heard again.
    seq: u64,
    text: SharedString,
    urgent: bool,
    until: Instant,
}

/// The lines without their timer.
#[derive(Default)]
struct Lines {
    shown: Vec<Line>,
    waiting: Vec<Waiting>,
    heard: VecDeque<(String, Door, Instant)>,
    made: u64,
}

/// "A. B", as one line. The dots between the clauses of a prompt read badly.
fn sentence(parts: impl IntoIterator<Item = String>) -> String {
    let words = |s: String| s.trim().trim_end_matches(['.', '。']).to_owned();
    let parts = parts.into_iter().flat_map(|p| p.split(" · ").map(str::to_owned).collect::<Vec<_>>());
    let mut parts = parts.filter(|p| !p.trim().is_empty()).peekable();
    let mut out = String::new();
    while let Some(part) = parts.next() {
        let part = if parts.peek().is_some() { words(part) } else { part };
        out = if out.is_empty() { part } else { tr!("announce.join", before = out, after = part) };
    }
    out
}

impl Lines {
    fn say(&mut self, said: Said, door: Door, level: Level, now: Instant) {
        if said.text.is_empty() || !said.weight.told_at(level) {
            return;
        }
        self.heard.retain(|(.., at)| now.saturating_duration_since(*at) < SAME);
        if self.heard.iter().any(|(text, from, _)| *text == said.text && *from != door) {
            return;
        }
        self.heard.push_back((said.text.clone(), door, now));
        match said.weight {
            Weight::Error => self.show(said.text, true, now),
            Weight::Result => self.waiting.push(Waiting { said, due: now + JOIN }),
            Weight::Detail => {
                self.waiting.retain(|w| w.said.weight != Weight::Detail || w.said.of != said.of);
                self.waiting.push(Waiting { said, due: now + REST });
            }
        }
    }

    fn show(&mut self, text: String, urgent: bool, now: Instant) {
        self.made += 1;
        self.shown.push(Line { seq: self.made, text: text.into(), urgent, until: now + STAY });
    }

    /// Shows what is due and takes away what stood long enough. True when the lines changed.
    fn tick(&mut self, now: Instant) -> bool {
        let before = (self.made, self.shown.len());
        self.shown.retain(|l| l.until > now);
        if self.waiting.iter().any(|w| w.due <= now) {
            let text = sentence(self.waiting.drain(..).map(|w| w.said.text));
            self.show(text, false, now);
        }
        before != (self.made, self.shown.len())
    }

    fn next(&self) -> Option<Instant> {
        self.waiting.iter().map(|w| w.due).chain(self.shown.iter().map(|l| l.until)).min()
    }
}

/// The sketch cursor while the keys move it.
#[derive(Clone, Debug, PartialEq)]
struct Cursor {
    coords: String,
    snap: Option<String>,
    /// Tab came past the last snap.
    past: bool,
}

impl Cursor {
    fn words(&self, was: Option<&Cursor>) -> String {
        let coords = self.coords.as_str();
        match &self.snap {
            _ if self.past => tr!("sketch.speech.walkEnd", coords = coords),
            Some(snap) => {
                let at = tr!("sketch.speech.cursorAt", coords = coords);
                tr!("sketch.speech.snapped", at = at, target = snap.as_str())
            }
            None if was.is_some_and(|w| w.snap.is_some()) => tr!("sketch.speech.noSnap", coords = coords),
            None => tr!("sketch.speech.cursorAt", coords = coords),
        }
    }
}

/// What a change from `was` to `now` did to the selection, None when the same things are in it. Names are asked only
/// for a single thing, each costs a walk over every body.
fn picked(was: &[Pick], now: &[Pick], v: &Viewport) -> Option<String> {
    let first = was.iter().zip(now).position(|(a, b)| !a.same(b)).unwrap_or(was.len().min(now.len()));
    let same = |a: &[Pick], b: &[Pick]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same(b));
    if same(&was[first..], &now[first..]) {
        return None;
    }
    let added = |p| tr!("selection.said.added", name = describe::pick_name(v, p), n = now.len());
    let took = |more: &[Pick], less: &[Pick]| more.len() == less.len() + 1 && same(&more[first + 1..], &less[first..]);
    Some(if now.is_empty() {
        t("selection.said.none")
    } else if took(was, now) {
        tr!("selection.said.removed", name = describe::pick_name(v, &was[first]), n = now.len())
    } else if took(now, was) {
        added(&now[first])
    } else if let [one] = now {
        added(one)
    } else {
        tr!("selection.said.many", items = v.selection().describe().unwrap_or_default())
    })
}

/// What the view stood at when it was last looked at.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    opened: u64,
    undos: u64,
    refused: Option<String>,
    told: Option<String>,
    /// The running tool's name and what it wants next.
    asks: Option<(SharedString, String)>,
    failed: Vec<(String, String)>,
    /// A tool runs. Its step and its picks are told by its prompt until it ends.
    busy: bool,
    steps: u64,
    picks: Rc<Vec<Pick>>,
    picks_at: u64,
    /// The open sketch and what is left to hold in it.
    sketch: Option<(String, Option<Hold>)>,
    cursor: Option<Cursor>,
}

impl Seen {
    /// `was` lends what did not change since.
    fn of(v: &Viewport, was: &Seen, cx: &App) -> Self {
        let named = |c: ToolChrome| (c.name, c.prompt.line().to_string());
        let asks = tool_chrome::current(v, cx).map(named);
        let busy = v.running().is_some();
        let picks_at = v.selection_revision() + v.dropped_revision();
        let kept = (was.opened, was.picks_at, was.picks.len()) == (v.opened(), picks_at, v.selection().picks.len());
        let sketch = v.sketch_editor();
        let cursor = sketch.and_then(|e| e.walked()).map(|(p, snap, past)| {
            let [x, y, _] = describe::numbers(units::current(), p.extend(0.)).map(describe::spoken);
            Cursor { coords: format!("{x}, {y}"), snap, past }
        });
        let issues = v.feature_issues().iter().filter(|i| !i.warning && !i.note);
        Seen {
            opened: v.opened(),
            undos: v.undos(),
            refused: v.refused().map(str::to_owned),
            told: v.told().map(str::to_owned),
            asks: asks.or_else(|| v.pick_prompt().map(|line| (SharedString::default(), line))),
            failed: issues.map(|i| (i.feature_id.clone(), i.message.clone())).collect(),
            busy,
            steps: if busy && was.opened == v.opened() { was.steps } else { v.steps() },
            picks: if kept { was.picks.clone() } else { Rc::new(v.selection().picks.clone()) },
            picks_at,
            sketch: sketch.map(|e| (e.feature.clone(), e.hold())),
            cursor,
        }
    }

    /// What there is to say of the way from `self` to `now`.
    fn news(&self, now: &Seen, v: &Viewport) -> Vec<Said> {
        let mut out = Vec::new();
        if self.opened != now.opened {
            return out;
        }
        let mut say = |weight, of, text| out.push(Said { weight, of, text });
        let fresh = now.failed.iter().find(|f| !self.failed.contains(f));
        // A rebuild that failed shows the reason of its step over the view as well.
        let own = now.refused.as_ref().filter(|line| fresh.is_none_or(|(_, why)| why != *line));
        if let Some(line) = own.filter(|_| now.refused != self.refused) {
            say(Weight::Error, "refused", line.clone());
        }
        if let Some((id, why)) = fresh {
            let name = v.doc().map_or_else(|| id.clone(), |d| crate::timeline::labels::name_of(d, id));
            let state = tr!("history.state.failed", message = why.as_str());
            say(Weight::Error, "failed", tr!("describe.next", before = name, after = state));
        }
        // Undoing two steps of one name says the same words twice. An edit that leaves the line standing is not that.
        if let Some(line) = now.told.as_ref().filter(|_| now.told != self.told || now.undos != self.undos) {
            say(Weight::Result, "told", line.clone());
        }
        if let Some(step) = (self.steps != now.steps).then(|| v.step_since(self.steps)).flatten() {
            say(if now.sketch.is_some() { Weight::Detail } else { Weight::Result }, "step", step);
        }
        if let Some(line) = (!self.busy && !now.busy).then(|| picked(&self.picks, &now.picks, v)).flatten() {
            say(Weight::Result, "picks", line);
        }
        if let Some((name, line)) = now.asks.as_ref().filter(|_| now.asks != self.asks) {
            let same = self.asks.as_ref().is_some_and(|(was, _)| was == name);
            let name = Some(name.to_string()).filter(|_| !same);
            say(Weight::Result, "asks", sentence(name.into_iter().chain([line.clone()])));
        }
        if let (Some((was, held)), Some((is, hold))) = (&self.sketch, &now.sketch) {
            if let Some(hold) = hold.as_ref().filter(|_| was == is && held != hold) {
                let settled = matches!(hold, Hold::Conflict | Hold::Held);
                say(if settled { Weight::Result } else { Weight::Detail }, "hold", hold.words());
            }
        }
        if let Some(cursor) = now.cursor.as_ref().filter(|_| now.cursor != self.cursor) {
            say(Weight::Detail, "cursor", cursor.words(self.cursor.as_ref()));
        }
        out
    }
}

#[derive(Default)]
pub struct Announcer {
    /// A screen reader runs.
    on: bool,
    lines: Lines,
    seen: Seen,
    /// The long rebuild History shows its chip for.
    building: bool,
    /// Its Cancel was pressed, which has its own words.
    stopped: bool,
    _clock: Option<Task<()>>,
}

struct Handle(WeakEntity<Announcer>);

impl Global for Handle {}

pub(super) fn install(cx: &mut App) -> Entity<Announcer> {
    let announcer = cx.new(|_| Announcer::default());
    cx.set_global(Handle(announcer.downgrade()));
    announcer
}

/// For tests, which have no screen reader.
#[cfg(test)]
struct Listening;

#[cfg(test)]
impl Global for Listening {}

fn listening(window: &Window, #[allow(unused)] cx: &App) -> bool {
    #[cfg(test)]
    if cx.has_global::<Listening>() {
        return true;
    }
    window.is_a11y_active()
}

fn say(weight: Weight, text: String, cx: &mut App) {
    let Some(me) = cx.try_global::<Handle>().and_then(|h| h.0.upgrade()) else { return };
    if me.read(cx).on {
        me.update(cx, |a, cx| a.say(Said { weight, of: "message", text }, Door::Message, cx));
    }
}

/// A message that came up, with the button it has.
pub fn toast(toast: &Toast, cx: &mut App) {
    let weight = if toast.kind == ToastKind::Error { Weight::Error } else { Weight::Result };
    let button = toast.action.as_ref().map(|a| tr!("toast.spokenAction", action = a.label.as_ref()));
    say(weight, sentence([toast.message.to_string()].into_iter().chain(button)), cx);
}

/// A question that is now the one on screen.
pub fn question(question: &str, cx: &mut App) {
    say(Weight::Error, question.to_owned(), cx);
}

impl Announcer {
    fn say(&mut self, mut said: Said, door: Door, cx: &mut Context<Self>) {
        said.text = crate::prefs::spoken_units::say(&said.text);
        self.lines.say(said, door, announcements::current(), cx.background_executor().now());
        self.arm(cx);
        cx.notify();
    }

    fn arm(&mut self, cx: &mut Context<Self>) {
        let wait = self.lines.next().map(|at| at.saturating_duration_since(cx.background_executor().now()));
        self._clock = wait.map(|wait| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |a, cx| {
                    if a.lines.tick(cx.background_executor().now()) {
                        cx.notify();
                    }
                    a.arm(cx);
                });
            })
        });
    }

    /// Follows a screen reader that starts or ends. What stands already is not news to one that starts.
    pub(super) fn follow(me: &Entity<Self>, v: &Entity<Viewport>, window: &Window, cx: &mut App) {
        let on = listening(window, cx);
        if me.read(cx).on == on {
            return;
        }
        let seen = if on { Seen::of(v.read(cx), &Seen::default(), cx) } else { Seen::default() };
        me.update(cx, |a, _| *a = Announcer { on, seen, ..Default::default() });
    }

    /// Takes what stands now as known, for words that changed with the language alone.
    pub(super) fn anew(me: &Entity<Self>, v: &Entity<Viewport>, cx: &mut App) {
        if me.read(cx).on {
            let seen = Seen::of(v.read(cx), &me.read(cx).seen, cx);
            me.update(cx, |a, _| a.seen = seen);
        }
    }

    /// Says what changed in the view since the last look.
    pub(super) fn compare(me: &Entity<Self>, v: &Entity<Viewport>, cx: &mut App) {
        if !me.read(cx).on || v.read(cx).dragging() {
            return;
        }
        let seen = &me.read(cx).seen;
        let now = Seen::of(v.read(cx), seen, cx);
        if *seen == now {
            return;
        }
        let news = seen.news(&now, v.read(cx));
        me.update(cx, |a, cx| {
            a.seen = now;
            news.into_iter().for_each(|said| a.say(said, Door::View, cx));
        });
    }

    /// `long` while History shows its chip for the rebuild. One that was quicker is answered by the step alone.
    pub(super) fn build(me: &Entity<Self>, long: bool, stopping: bool, opened: u64, cx: &mut App) {
        let a = me.read(cx);
        if !a.on || a.building == long && a.stopped == (long && stopping) {
            return;
        }
        me.update(cx, |a, cx| {
            let was = std::mem::replace(&mut a.building, long);
            let stopped = std::mem::replace(&mut a.stopped, long && stopping);
            let key = if long { "history.build.building" } else { "announce.built" };
            if was != long && !stopped && !stopping && a.seen.opened == opened {
                a.say(Said { weight: Weight::Result, of: "build", text: t(key) }, Door::View, cx);
            }
        });
    }
}

// Note: the text is the value and not the label, macOS reads only that. Nor may it be clipped or hidden, the adapters
// leave such nodes out.
fn element(l: &Line) -> Stateful<Div> {
    div()
        .id(("announce", l.seq))
        .absolute()
        .size_full()
        .role(Role::Label)
        .aria_value(l.text.clone())
        .aria_live(if l.urgent { Live::Assertive } else { Live::Polite })
}

impl Render for Announcer {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().absolute().top_0().left_0().size(px(BORDER)).children(self.lines.shown.iter().map(element))
    }
}
