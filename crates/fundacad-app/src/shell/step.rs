//! The bracket keys on the 3D view, FundaCAD 1's canvasPick.ts and geometryCommands.ts: ] and [ step a light through
//! the faces, edges, vertices or planes on the Geometry tab, body after body, Enter and Space take the lit one.

#[cfg(test)]
#[path = "step_tests.rs"]
mod tests;

use std::sync::Arc;

use fundacad_client::Body;
use gpui::*;

use super::regions::Region;
use super::Shell;
use crate::commands::{register, Group};
use crate::i18n::{t, tr, Label};
use crate::items::geometry::{self as geo, GeomKind, GeomRow, KINDS};
use crate::overlay::{toast, Toast};
use crate::selection::Pick;
use crate::viewport::Viewport;

/// The row the brackets light.
struct Lit {
    row: GeomRow,
    body: Option<Arc<Body>>,
    /// Where the pointer rested when the light came on. A redraw can report a move of a pointer at rest.
    pointer: Point<Pixels>,
    /// The document it is in, as `Viewport::opened` counts them: every one has the same origin planes.
    opened: u64,
}

#[derive(Default)]
pub(super) struct Step {
    lit: Option<Lit>,
    /// The row a tool took last with its `Viewport::tool_run`, where the next bracket goes on from.
    last: Option<(String, u64)>,
    /// The face whose neighbors are stepped round, and the neighbor lit last.
    round: Option<(String, String)>,
    /// Whether the keystroke being dispatched was the stepping's. GPUI runs the first capture listener even after an
    /// interceptor stopped the key.
    spent: bool,
    /// The key that took a row, spent wherever the keyboard went since until it comes up, another key goes down or
    /// the window loses the keyboard. Note: X11 reports the repeats of a held key as presses of their own.
    claimed: Option<String>,
}

/// The bracket of a keystroke: next or previous, and whether Shift asks for the next kind instead.
fn bracket(k: &Keystroke) -> Option<(bool, bool)> {
    let m = k.modifiers;
    // Note: Windows reports AltGr as Ctrl+Alt, and a Mac types brackets with Option on many layouts.
    if m.platform || m.function || m.control != m.alt && !(m.alt && cfg!(target_os = "macos")) {
        return None;
    }
    match k.key.as_str() {
        "]" => Some((true, m.shift)),
        "[" => Some((false, m.shift)),
        "}" => Some((true, true)),
        "{" => Some((false, true)),
        _ => None,
    }
}

pub(super) fn install(shell: &WeakEntity<Shell>, cx: &mut App) {
    let steps = [
        ("next-face", "command.nextFace", GeomKind::Faces, true),
        ("previous-face", "command.previousFace", GeomKind::Faces, false),
        ("next-edge", "command.nextEdge", GeomKind::Edges, true),
        ("previous-edge", "command.previousEdge", GeomKind::Edges, false),
    ];
    for (id, label, kind, forward) in steps {
        let shell = shell.clone();
        register(cx, id, Label::Command(label), Group::Go, move |window, cx| {
            let _ = shell.update(cx, |s, cx| s.select_step(kind, forward, window, cx));
        });
    }
    let round = [
        ("neighbor-face", "command.neighborFace", true),
        ("previous-neighbor-face", "command.previousNeighborFace", false),
    ];
    for (id, label, forward) in round {
        let shell = shell.clone();
        register(cx, id, Label::Command(label), Group::Go, move |window, cx| {
            let _ = shell.update(cx, |s, cx| s.step_neighbor(forward, window, cx));
        });
    }
    let shell = shell.clone();
    register(cx, "browse-geometry", Label::Command("command.browseGeometry"), Group::Go, move |window, cx| {
        let _ = shell.update(cx, |s, cx| s.browse_geometry(window, cx));
    });
}

/// The row after `at` in the walk through every body's rows, round the ends. `rows` lists body `i`.
fn walk(
    at: Option<(usize, usize)>,
    first: usize,
    bodies: usize,
    forward: bool,
    mut count: impl FnMut(usize) -> usize,
) -> Option<(usize, usize)> {
    let (mut body, row) = match at {
        Some((body, row)) => (body, Some(row)),
        None => (first, None),
    };
    let n = count(body);
    match (row, forward) {
        (Some(r), true) if r + 1 < n => return Some((body, r + 1)),
        (Some(r), false) if r > 0 => return Some((body, r - 1)),
        (None, true) if n > 0 => return Some((body, 0)),
        (None, false) if n > 0 => return Some((body, n - 1)),
        _ => {}
    }
    for _ in 0..bodies {
        body = if forward { (body + 1) % bodies } else { (body + bodies - 1) % bodies };
        let n = count(body);
        if n > 0 {
            return Some((body, if forward { 0 } else { n - 1 }));
        }
    }
    None
}

impl Shell {
    /// Only with the keyboard on the model, or on nothing while single key shortcuts are on, as FundaCAD 1.
    fn on_view(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let on_canvas = self.viewport.update(cx, |v, cx| v.canvas_focus(cx)).is_focused(window);
        (on_canvas || (self.focus.is_focused(window) && crate::commands::single_keys(cx))) && !crate::home::is_shown(cx)
    }

    fn steps_heard(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        let on_view = self.on_view(window, cx);
        let v = self.viewport.read(cx);
        on_view && (v.picks_blocked().is_none() || v.takes_more())
    }

    /// Whether the stepping used up the key being dispatched.
    pub(super) fn step_spent(&self) -> bool {
        self.step.spent
    }

    /// `key` came up, or with None the window lost the keyboard and hears no key come up.
    pub(super) fn step_released(&mut self, key: Option<&str>) {
        self.step.claimed.take_if(|c| key.is_none_or(|k| k == c));
    }

    /// Enter and Space on a lit row, ahead of the running tool, whose own Enter would apply it.
    pub(super) fn step_take_key(
        &mut self,
        k: &Keystroke,
        repeats: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.step.claimed.take_if(|c| *c != k.key);
        self.step.spent = self.step.claimed.as_ref() == Some(&k.key) || self.take_lit(k, repeats, window, cx);
        if self.step.spent {
            self.step.claimed = Some(k.key.clone());
        }
        self.step.spent
    }

    fn take_lit(&mut self, k: &Keystroke, repeats: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let add = match k.key.as_str() {
            "enter" => false,
            "space" => true,
            _ => return false,
        };
        if k.modifiers.modified() || self.step.lit.is_none() || !self.steps_heard(window, cx) {
            return false;
        }
        if repeats {
            return true;
        }
        let Some(lit) = &self.step.lit else { return false };
        let v = self.viewport.read(cx);
        let run = v.tool_run();
        if v.point_picking() || lit.row.kind == GeomKind::Vertices {
            let spot = v.row_spot(lit.body.as_ref().map(|b| b.id.as_str()), &lit.row);
            let why = match (v.point_picking(), lit.row.kind == GeomKind::Vertices) {
                (false, _) => tr!(
                    "geometry.step.vertexTool",
                    point = t("tool.datumPoint"),
                    axis = t("tool.datumAxis"),
                    plane = t("tool.planePoints")
                ),
                (_, false) => t("geometry.commands.pickWaiting"),
                _ => t("geometry.browser.rowChanged"),
            };
            let Some(spot) = spot.filter(|_| v.point_picking()) else {
                toast(cx, Toast::info(why));
                return true;
            };
            self.step.last = run.map(|run| (lit.row.key.clone(), run));
            self.step_out(cx);
            self.viewport.update(cx, |v, cx| v.take_spot(spot, cx));
            return true;
        }
        let (waits, plane) = (v.waits_for_pick() || v.takes_more(), lit.row.kind == GeomKind::Planes);
        let Some(pick) = v.row_pick(lit.body.as_ref().map(|b| b.id.as_str()), &lit.row) else {
            toast(cx, Toast::info(t("geometry.browser.rowChanged")));
            return true;
        };
        if waits {
            self.step.last = run.map(|run| (lit.row.key.clone(), run));
        }
        if !add {
            self.step.round = None;
        }
        if waits || (plane && !add) {
            self.step_out(cx);
        }
        self.viewport.update(cx, |v, cx| v.take_step(pick, add, cx));
        true
    }

    /// The brackets, `typing` with the keyboard in a field. Esc puts the light out and goes on to do what it does.
    pub(super) fn step_key(
        &mut self,
        k: &Keystroke,
        typing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.step.spent = match typing {
            false => self.step_by(k, window, cx),
            true => self.step_from_box(k, window, cx),
        };
        self.step.spent
    }

    /// The value box has the keyboard once a tool has its first pick, a tool that takes more is stepped from there.
    fn step_from_box(&mut self, k: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if bracket(k).is_none() || !self.viewport.read(cx).takes_more() || !self.in_value_box(window, cx) {
            return false;
        }
        let canvas = self.viewport.update(cx, |v, cx| v.canvas_focus(cx));
        window.focus(&canvas, cx);
        self.step_by(k, window, cx)
    }

    fn step_by(&mut self, k: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if k.key == "escape" {
            self.step_out(cx);
            return false;
        }
        let Some((forward, switches)) = bracket(k) else { return false };
        if !self.steps_heard(window, cx) {
            let refused = self.on_view(window, cx) && self.viewport.update(cx, |v, cx| v.refuse_step(cx));
            return refused;
        }
        let points = self.viewport.read(cx).point_picking();
        if switches || points && self.items.geo.kind() != GeomKind::Vertices {
            self.step_out(cx);
            self.step.last = None;
            let n = KINDS.len();
            let at = KINDS.iter().position(|k| *k == self.items.geo.kind()).unwrap_or(0);
            let next = KINDS[(at + if forward { 1 } else { n - 1 }) % n];
            let kind = if points { GeomKind::Vertices } else { next };
            self.items.geo.set_kind(kind);
            cx.notify();
            if switches {
                self.viewport.update(cx, |v, cx| v.say(kind.label(), cx));
                return true;
            }
        }
        let run = self.viewport.read(cx).tool_run();
        self.step.last.take_if(|(_, at)| Some(*at) != run);
        let last = self.step.last.as_ref().map(|(key, _)| key.clone());
        let from = self.step.lit.as_ref().map(|l| l.row.key.clone()).or(last);
        match self.step_row(from, forward, cx) {
            Some((body, row, words)) => self.light_row(body, row, words, window, cx),
            None => {
                self.step_out(cx);
                let words = self.no_rows(cx);
                self.viewport.update(cx, |v, cx| v.say(words, cx));
            }
        }
        true
    }

    fn light_row(
        &mut self,
        body: Option<Arc<Body>>,
        row: GeomRow,
        words: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.viewport.update(cx, |v, cx| {
            let pick = v.row_pick(body.as_ref().map(|b| b.id.as_str()), &row);
            if let Some(Pick::Face { body, face, .. }) = &pick {
                v.bring_into_view(body, *face, cx);
            }
            v.light(pick, cx);
            v.light_spot(v.row_spot(body.as_ref().map(|b| b.id.as_str()), &row), cx);
            v.say(words, cx);
        });
        let opened = self.viewport.read(cx).opened();
        self.step.lit = Some(Lit { row, body, pointer: window.from_area_at(window.mouse_position()), opened });
    }

    /// Lights the next face round the lit one, else round the one a tool took last, else round the selected one. It
    /// stays with that face until Enter takes a neighbor or a bracket steps on.
    fn step_neighbor(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let v = self.viewport.read(cx);
        if let Some(why) = v.picks_blocked().filter(|_| !v.takes_more()) {
            return toast(cx, Toast::info(t(why)));
        }
        let run = v.tool_run();
        self.step.last.take_if(|(_, at)| Some(*at) != run);
        let last = self.step.last.as_ref().map(|(key, _)| key);
        let stepped = self.step.lit.as_ref().map(|l| &l.row.key).or(last).filter(|k| k.starts_with("f:")).cloned();
        let round = self.step.round.take().filter(|(_, at)| Some(at) == stepped.as_ref());
        let picked = || {
            v.selection().picks.iter().rev().find_map(|p| match p {
                Pick::Face { body, face, .. } => Some(format!("f:{body}:{face}")),
                _ => None,
            })
        };
        let (home, at) = match round {
            Some((home, at)) => (Some(home), Some(at)),
            None => (stepped.or_else(picked), None),
        };
        let bodies = v.shown_bodies();
        let found = home.as_deref().and_then(|key| {
            let (id, face) = key.strip_prefix("f:")?.rsplit_once(':')?;
            let body = bodies.iter().find(|b| b.id == id)?.clone();
            Some((v.face_neighbors(id, face.parse().ok()?), body))
        });
        let Some((faces, body)) = found else {
            return toast(cx, Toast::info(t("geometry.step.noFace")));
        };
        self.items.geo.set_kind(GeomKind::Faces);
        let filters = self.items.geo.filters();
        let rows = self.geo_rows(Some(&body));
        let rows = geo::filter_rows(&rows, &filters);
        let place = |f: &u32| rows.iter().position(|r| r.index as u32 == *f);
        let places: Vec<usize> = faces.iter().filter_map(place).collect();
        let n = places.len();
        if n == 0 {
            return toast(cx, Toast::info(t("geometry.step.noNeighbor")));
        }
        let next = match at.and_then(|at| places.iter().position(|&i| rows[i].key == at)) {
            Some(i) => (i + if forward { 1 } else { n - 1 }) % n,
            None if forward => 0,
            None => n - 1,
        };
        let (i, row) = (places[next], rows[places[next]].clone());
        self.items.geo.show_row(Some(&body.id), &row.key, i);
        let words = self.row_words(Some(&body.id), &row, bodies.len(), cx);
        self.step.round = home.map(|home| (home, row.key.clone()));
        if !self.on_view(window, cx) {
            let canvas = self.viewport.update(cx, |v, cx| v.canvas_focus(cx));
            window.focus(&canvas, cx);
        }
        self.light_row(Some(body), row, words, window, cx);
        cx.notify();
    }

    /// Next and Previous Face and Edge, which select where the brackets only light.
    fn select_step(&mut self, kind: GeomKind, forward: bool, _: &mut Window, cx: &mut Context<Self>) {
        let v = self.viewport.read(cx);
        let blocked = v.picks_blocked().or(v.waits_for_pick().then_some("geometry.commands.pickWaiting"));
        if let Some(why) = blocked {
            return toast(cx, Toast::info(t(why)));
        }
        let from = match (self.step.lit.as_ref(), v.selection().picks.as_slice()) {
            (Some(lit), _) if lit.row.kind == kind => Some(lit.row.key.clone()),
            (_, [Pick::Face { body, face, .. }]) if kind == GeomKind::Faces => Some(format!("f:{body}:{face}")),
            (_, [Pick::Edge { body, edge, .. }]) if kind == GeomKind::Edges => Some(format!("e:{body}:{edge}")),
            _ => None,
        };
        self.step_out(cx);
        self.items.geo.set_kind(kind);
        let Some((body, row, words)) = self.step_row(from, forward, cx) else {
            let words = self.no_rows(cx);
            return toast(cx, Toast::info(words));
        };
        self.viewport.update(cx, |v, cx| {
            if let Some(pick) = v.row_pick(body.as_ref().map(|b| b.id.as_str()), &row) {
                if let Pick::Face { body, face, .. } = &pick {
                    v.bring_into_view(body, *face, cx);
                }
                v.set_selection(vec![pick], cx);
            }
            v.say(words, cx);
        });
    }

    fn browse_geometry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.items.geo.kind() == GeomKind::Planes {
            self.items.geo.set_kind(GeomKind::Faces);
        }
        self.items_tab = 1;
        self.show_and_focus(Region::Items, window, cx);
    }

    /// The row after the one with key `from`, shown on the Geometry tab, and what to say of it.
    fn step_row(
        &mut self,
        from: Option<String>,
        forward: bool,
        cx: &mut Context<Self>,
    ) -> Option<(Option<Arc<Body>>, GeomRow, String)> {
        let kind = self.items.geo.kind();
        let filters = self.items.geo.filters();
        if kind == GeomKind::Planes {
            let rows = self.geo_rows(None);
            let rows = geo::filter_rows(&rows, &filters);
            let at = from.and_then(|key| rows.iter().position(|r| r.key == key)).map(|i| (0, i));
            let (_, i) = walk(at, 0, 1, forward, |_| rows.len())?;
            self.items.geo.show_row(None, &rows[i].key, i);
            let row = rows[i].clone();
            let words = self.row_words(None, &row, 0, cx);
            cx.notify();
            return Some((None, row, words));
        }
        let v = self.viewport.read(cx);
        let bodies = v.shown_bodies();
        if bodies.is_empty() {
            return None;
        }
        let index = |id: &str| bodies.iter().position(|b| b.id == id);
        let from_body = from.as_deref().and_then(|k| k.split_once(':')?.1.rsplit_once(':')).and_then(|(b, _)| index(b));
        let picked = v.selection().picks.iter().find_map(|p| p.body()).and_then(index);
        let first = from_body.or(picked).or(self.items.geo.body().and_then(index)).unwrap_or(0);
        let at = from.zip(from_body).and_then(|(key, b)| {
            let rows = self.geo_rows(Some(&bodies[b]));
            geo::filter_rows(&rows, &filters).iter().position(|r| r.key == key).map(|i| (b, i))
        });
        let (b, i) = walk(at, first, bodies.len(), forward, |b| {
            let rows = self.geo_rows(Some(&bodies[b]));
            geo::filter_rows(&rows, &filters).len()
        })?;
        let rows = self.geo_rows(Some(&bodies[b]));
        let row = (*geo::filter_rows(&rows, &filters).get(i)?).clone();
        self.items.geo.show_row(Some(&bodies[b].id), &row.key, i);
        let words = self.row_words(Some(&bodies[b].id), &row, bodies.len(), cx);
        cx.notify();
        Some((Some(bodies[b].clone()), row, words))
    }

    fn row_words(&self, body: Option<&str>, row: &GeomRow, bodies: usize, cx: &App) -> String {
        let mut words = tr!("describe.next", before = row.label.as_str(), after = row.hint.as_str());
        if let Some(id) = body.filter(|_| bodies > 1) {
            let names = super::describe::labels(self.viewport.read(cx));
            if let Some(name) = names.get(id) {
                words = tr!("describe.body.line", name = name.as_str(), parts = words);
            }
        }
        if self.items.geo.filters() != geo::Filters::default() {
            words = tr!("geometry.step.filtered", words = words);
        }
        words
    }

    fn no_rows(&mut self, cx: &mut Context<Self>) -> String {
        let kind = self.items.geo.kind();
        let bodies = self.viewport.read(cx).shown_bodies();
        if kind != GeomKind::Planes && bodies.is_empty() {
            return t("geometry.step.noBody");
        }
        match self.items.geo.filters() == geo::Filters::default() {
            true => tr!("geometry.step.noneOnBody", kind = kind.id()),
            false => tr!("geometry.step.noMatch", kind = kind.id()),
        }
    }

    pub(super) fn step_out(&mut self, cx: &mut Context<Self>) {
        if self.step.lit.take().is_some() {
            self.viewport.update(cx, |v, cx| {
                v.light(None, cx);
                v.light_spot(None, cx);
            });
        }
    }

    /// The pointer takes over the light once it moves or presses.
    pub(super) fn step_pointer(&mut self, at: Point<Pixels>, pressed: bool, cx: &mut Context<Self>) {
        if self.step.lit.as_ref().is_some_and(|l| pressed || l.pointer != at) {
            self.step_out(cx);
        }
    }

    /// The light goes out with its body, on a rebuild and on a new document, and when the keyboard leaves the model.
    pub(super) fn step_follow(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(lit) = &self.step.lit else { return };
        let v: &Viewport = self.viewport.read(cx);
        let alive = match &lit.body {
            Some(b) => v.shown_bodies().iter().any(|s| Arc::ptr_eq(s, b)),
            None => v.doc().is_some_and(|d| geo::plane_rows(d).iter().any(|r| r.key == lit.row.key)),
        };
        if !alive || lit.opened != v.opened() || !self.steps_heard(window, cx) {
            self.step_out(cx);
        }
    }
}
