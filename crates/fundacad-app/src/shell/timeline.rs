//! What the History rows hold between frames: the picked rows, the right click menu, the rename or note field, the
//! row being dragged over and the related filter. The edits themselves are in crate::timeline.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use fundacad_client::Doc;
use fundacad_core::step_uses::maker;
use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};

use super::Shell;
use crate::i18n::{t, tr};
use crate::inspector::{condition, parse_condition, set_condition};
use crate::selection::Pick;
use crate::timeline::rows::Rows;
use crate::timeline::{self as steps, deps, labels, ops};

const RELATED_KEY: &str = "history.related";

#[derive(Default)]
pub(super) struct Timeline {
    pub rows: Rows,
    pub tools: super::history_tools::Tools,
    pub menu: Option<Menu>,
    pub field: Option<RowField>,
    /// The related filter is on unless turned off, as in FundaCAD 1. It filters only while the viewport has a pick.
    pub related_off: bool,
    /// An explicit jump may show one unrelated step while that step and the original selection are still picked.
    jump: Option<(String, Vec<String>)>,
    /// Which failed step the error chip picks next.
    pub err_cycle: usize,
    pub list: ScrollHandle,
    /// The row the list scrolls to on its next draw.
    pub reveal: Cell<Option<String>>,
    /// The row last scrolled to, kept in view as the busy chip takes room from the list.
    pub revealed: RefCell<Option<String>>,
    pub chip_drawn: Cell<bool>,
    /// The document the rows were drawn from, shared with the drag callbacks.
    pub doc: Rc<Doc>,
    pub clicks: Clicks,
    /// Closes the edited row once the double click time has passed with no second click.
    pub closer: Option<Task<()>>,
    /// Opens or closes a step once the value the running edit holds is answered.
    pub waiting: Option<Subscription>,
    /// The last `related` worked out: the document, the seeds and the rows.
    pub related_memo: RefCell<Option<RelatedMemo>>,
    /// How long the running rebuild has taken, for the busy chip.
    pub build: crate::timeline::build_busy::BuildClock,
    /// A task redraws the chip while the rebuild runs, as no event comes during one long step.
    pub build_ticking: bool,
}

impl Timeline {
    pub fn restored() -> Self {
        Self { related_off: !crate::settings::read(RELATED_KEY).unwrap_or(true), ..Self::default() }
    }

    fn show_step(&mut self, id: String, seeds: Vec<String>) {
        self.rows = Rows { keys: vec![id.clone()], anchor: Some(id.clone()) };
        self.jump = (!self.related_off && !seeds.is_empty()).then(|| (id.clone(), seeds));
        if self.tools.picks().is_some() || !self.tools.query().is_empty() {
            let layout = steps::groups::layout(&self.doc, None, self.tools.query(), &self.tools.folded, false);
            if self.tools.picks().is_some() || !layout.shown.contains(&id) {
                self.tools.close();
            }
        }
        if !self.tools.folded.is_empty() {
            let layout = steps::groups::layout(&self.doc, None, "", &self.tools.folded, false);
            for header in layout.headers.values().filter(|h| h.members.contains(&id)) {
                self.tools.folded.remove(&header.members[0]);
            }
        }
        self.reveal.set(Some(id));
    }

    fn extra_step(&self, seeds: &[String]) -> Option<&str> {
        let (id, original) = self.jump.as_ref()?;
        (original == seeds && self.rows.sole() == Some(id.as_str())).then_some(id.as_str())
    }

    /// The drawn list and keyboard or menu actions share this filter. Keep the Related count and preference intact.
    pub(super) fn layout(&self, seeds: &[String], related: Option<&[String]>) -> steps::groups::Layout {
        let filter = related.filter(|_| !self.related_off);
        let mut expanded;
        let filter = match (filter, self.extra_step(seeds)) {
            (Some(near), Some(id)) if !near.iter().any(|key| key == id) => {
                expanded = near.to_vec();
                expanded.push(id.to_owned());
                Some(expanded.as_slice())
            }
            _ => filter,
        };
        steps::groups::layout(&self.doc, filter, self.tools.query(), &self.tools.folded, self.tools.picks().is_some())
    }

    pub fn toggle_related(&mut self) {
        self.jump = None;
        self.related_off = !self.related_off;
        crate::settings::write(RELATED_KEY, &!self.related_off);
    }

    /// Whether the list's child was in view when last drawn.
    pub fn in_view(&self, at: usize) -> bool {
        let (list, shift) = (self.list.bounds(), self.list.offset().y);
        // A row scrolled to sits flush with the edge, where rounding can put it a hair outside.
        let slack = px(0.5);
        self.list
            .bounds_for_item(at)
            .is_some_and(|row| row.top() + shift + slack >= list.top() && row.bottom() + shift <= list.bottom() + slack)
    }

    /// The related filter and the busy clock are the window's, the rest starts anew with a document.
    pub fn forget(&mut self) {
        *self = Self {
            related_off: self.related_off,
            list: self.list.clone(),
            build: std::mem::take(&mut self.build),
            build_ticking: self.build_ticking,
            ..Self::default()
        };
    }
}

type RelatedMemo = (Rc<Doc>, Vec<String>, Option<Vec<String>>);

pub(super) struct Menu {
    pub at: Point<Pixels>,
    pub targets: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum FieldKind {
    Rename,
    Note,
    Condition,
}

pub(super) struct RowField {
    pub id: String,
    pub kind: FieldKind,
    pub input: Entity<InputState>,
    _events: Subscription,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Act {
    Repick,
    Edit,
    Rename,
    UpdateLink,
    Unlink,
    ResetName,
    Suppress(bool),
    Condition,
    RemoveCondition,
    RollBefore,
    RollHere,
    Note,
    RemoveNote,
    Delete,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Entry {
    /// `act` None draws the item off.
    Item {
        act: Option<Act>,
        label: String,
        keys: &'static str,
        danger: bool,
    },
    Separator,
}

fn item(act: Act, label: impl Into<String>) -> Entry {
    Entry::Item { act: Some(act), label: label.into(), keys: "", danger: false }
}

fn off(label: &str) -> Entry {
    Entry::Item { act: None, label: label.into(), keys: "", danger: false }
}

/// The right click menu over `targets`, as openMenu and openMultiMenu in TimelineBar.vue. `edits` says
/// whether a plugin's step type can be edited, `lost` that the last build could not place a face of the step, or an
/// edge when true.
pub(super) fn menu(doc: &Doc, targets: &[String], edits: impl Fn(&str) -> bool, lost: Option<bool>) -> Vec<Entry> {
    let suppressed = |id: &String| {
        doc.get("suppressed").and_then(|s| s.as_array()).is_some_and(|s| s.iter().any(|v| v.as_str() == Some(id)))
    };
    let delete = |label: String| Entry::Item { act: Some(Act::Delete), label, keys: "Del", danger: true };
    match targets {
        [] => Vec::new(),
        [id] => {
            let step = steps::features(doc).into_iter().find(|f| steps::id_of(f) == id);
            let named = step.and_then(labels::own_name);
            let note = ops::note(doc, id);
            let mut out = Vec::new();
            if let Some(edge) = lost {
                out.push(item(Act::Repick, t(if edge { "history.menu.repickEdge" } else { "history.menu.repick" })));
            }
            let editable = |f: &crate::timeline::Feature| {
                crate::document::built_in(f).is_some() || f.get("type").and_then(|t| t.as_str()).is_some_and(&edits)
            };
            if step.is_some_and(editable) {
                out.push(item(Act::Edit, t("history.menu.edit")));
            }
            out.push(Entry::Item {
                act: Some(Act::Rename),
                label: t("history.menu.rename"),
                keys: "F2",
                danger: false,
            });
            if super::transfer::logic::link_path(doc, id).is_some() {
                out.push(item(Act::UpdateLink, t("history.menu.updateLink")));
                out.push(item(Act::Unlink, t("history.menu.unlink")));
            }
            if named.is_some() {
                out.push(item(Act::ResetName, t("history.menu.resetName")));
            }
            let on = suppressed(id);
            out.push(item(Act::Suppress(!on), t(if on { "history.menu.unsuppress" } else { "history.menu.suppress" })));
            // A sketch builds nothing to switch off, so it is not offered one.
            if step.is_some_and(|f| f.contains_key(ops::CONDITION)) {
                out.push(item(Act::Condition, t("history.menu.editCondition")));
                out.push(item(Act::RemoveCondition, t("history.menu.removeCondition")));
            } else if step.is_some_and(|f| f.get("type").and_then(|t| t.as_str()) != Some("sketch")) {
                out.push(item(Act::Condition, t("history.menu.addCondition")));
            }
            out.push(item(Act::RollBefore, t("history.menu.rollBefore")));
            out.push(item(Act::RollHere, t("history.menu.rollHere")));
            out.push(item(Act::Note, t(if note.is_some() { "history.menu.editNote" } else { "history.menu.addNote" })));
            if note.is_some() {
                out.push(item(Act::RemoveNote, t("history.menu.removeNote")));
            }
            out.push(Entry::Separator);
            out.push(delete(t("history.menu.delete")));
            out
        }
        many => {
            let n = many.len();
            let all_off = many.iter().all(suppressed);
            vec![
                off(&t("history.menu.renameOne")),
                item(
                    Act::Suppress(!all_off),
                    tr!("history.menu.suppressMany", off = if all_off { "yes" } else { "no" }, n = n),
                ),
                off(&t("history.menu.rollBeforeOne")),
                Entry::Separator,
                delete(tr!("history.menu.deleteMany", n = n)),
            ]
        }
    }
}

/// A click on a row. A plain click on the one open row folds it, as onChipClick does.
pub(super) fn pick(rows: &Rows, order: &[String], id: &str, toggle: bool, range: bool) -> Rows {
    if !toggle && !range && rows.sole() == Some(id) {
        return Rows::default();
    }
    rows.click(order, id, toggle, range)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RowClick {
    /// The second click of a pair, which the press already handled.
    Ignore,
    Pick,
    /// Closes the edit running on the row unless a second click follows.
    CloseLater,
}

/// The History card's clicks, kept so the second click of a pair goes to the row the first one landed on, whatever
/// moved under the pointer between them.
#[derive(Default)]
pub(super) struct Clicks {
    pressed: Option<String>,
    pub closing: Option<String>,
}

impl Clicks {
    /// A left press anywhere on the card, before the element under it hears it: the row to open when it is the second
    /// click of a pair begun on a row, and the press then goes no further.
    pub fn down(&mut self, clicks: usize) -> Option<String> {
        if clicks < 2 {
            self.pressed = None;
            self.closing = None;
            return None;
        }
        let id = self.pressed.take()?;
        self.closing = None;
        Some(id)
    }

    /// A click released on row `id` while the edit of `editing` runs.
    pub fn up(&mut self, clicks: usize, modified: bool, id: &str, editing: Option<&str>) -> RowClick {
        if clicks >= 2 {
            return RowClick::Ignore;
        }
        self.pressed = Some(id.to_owned());
        if !modified && editing == Some(id) {
            self.closing = Some(id.to_owned());
            return RowClick::CloseLater;
        }
        RowClick::Pick
    }
}

#[cfg(windows)]
fn double_click_time() -> std::time::Duration {
    let ms = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime() };
    std::time::Duration::from_millis(ms.into())
}

#[cfg(not(windows))]
fn double_click_time() -> std::time::Duration {
    std::time::Duration::from_millis(500)
}

/// The rows drawn: all of them, or what the steps behind the viewport pick relate to while the filter is on. Picked
/// rows never seed it, so picking rows hides none.
pub(super) fn shown(doc: &Doc, seeds: &[String], related_off: bool) -> Vec<String> {
    shown_from(doc, related(doc, seeds), related_off)
}

fn shown_from(doc: &Doc, related: Option<Vec<String>>, related_off: bool) -> Vec<String> {
    match related {
        Some(near) if !related_off => near,
        _ => steps::ids(doc),
    }
}

/// What the seed steps use and are used by, themselves included, None while no seed is in the document.
pub(super) fn related(doc: &Doc, seeds: &[String]) -> Option<Vec<String>> {
    let seeds = steps::in_order(doc, seeds);
    (!seeds.is_empty()).then(|| deps::related(doc, &seeds))
}

/// The steps behind the selection: `own` the steps selected themselves, a sketch, a datum plane, an Items row of a
/// step or the step that made a picked body, `near` the steps that made the picked faces and edges and the later
/// steps a picked body went through.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Seeds {
    pub own: Vec<String>,
    pub near: Vec<String>,
}

impl Seeds {
    pub fn all(&self) -> Vec<String> {
        self.own.iter().chain(&self.near).cloned().collect()
    }
}

/// `owner` names the step that made a body's face, `edge_faces` the two faces an edge parts, None while unknown. It
/// runs on every shell frame, so each lookup is built once per call and only when the selection needs it.
pub(super) fn seeds<'b>(
    doc: &Doc,
    picks: &[Pick],
    items: &[String],
    owner: impl Fn(&str, u32) -> Option<&'b str>,
    edge_faces: impl Fn(&str, u32) -> Option<(u32, u32)>,
) -> Seeds {
    if picks.is_empty() && items.is_empty() {
        return Seeds::default();
    }
    let features = steps::features(doc);
    let at: HashMap<&str, usize> = features.iter().enumerate().map(|(i, f)| (steps::id_of(f), i)).collect();
    let wants_bodies =
        picks.iter().any(|p| matches!(p, Pick::Body { .. })) || items.iter().any(|k| k.starts_with("b:"));
    let mut makers: HashMap<&str, Vec<usize>> = HashMap::new();
    if wants_bodies {
        for (key, body) in doc.get("bodyIds").and_then(|m| m.as_object()).into_iter().flatten() {
            let (Some(body), Some(f)) = (body.as_str(), maker(key)) else { continue };
            if let Some(&i) = at.get(f) {
                makers.entry(body).or_default().push(i);
            }
        }
        for made in makers.values_mut() {
            made.sort_unstable();
            made.dedup();
        }
    }
    let made = |body: &str| makers.get(body).map_or(&[][..], Vec::as_slice);
    let mut own: BTreeSet<usize> = BTreeSet::new();
    let mut near: BTreeSet<usize> = BTreeSet::new();
    for p in picks {
        match p {
            Pick::Face { body, face, .. } => near.extend(owner(body, *face).and_then(|o| at.get(o))),
            Pick::Edge { body, edge, .. } => {
                if let Some((a, b)) = edge_faces(body, *edge) {
                    near.extend([a, b].into_iter().filter_map(|f| at.get(owner(body, f)?)));
                }
            }
            Pick::Body { body } => {
                if let Some((first, later)) = made(body).split_first() {
                    own.insert(*first);
                    near.extend(later);
                }
            }
            Pick::Sketch { feature: id } | Pick::Plane { id } | Pick::Area { sketch: id, .. } => {
                own.extend(at.get(id.as_str()))
            }
        }
    }
    for key in items {
        match key.split_once(':') {
            Some(("b", body)) => own.extend(made(body).first()),
            Some((_, id)) => own.extend(at.get(id)),
            None => {}
        }
    }
    let name = |i: &usize| steps::id_of(features[*i]).to_owned();
    Seeds { own: own.iter().map(name).collect(), near: near.difference(&own).map(name).collect() }
}

/// What the field opens with: the name as the row shows it, unnumbered, or the note.
pub(super) fn field_text(doc: &Doc, kind: FieldKind, id: &str) -> String {
    match kind {
        FieldKind::Rename => steps::features(doc)
            .into_iter()
            .find(|f| steps::id_of(f) == id)
            .map_or_else(|| id.to_owned(), labels::row_name),
        FieldKind::Note => ops::note(doc, id).unwrap_or_default(),
        FieldKind::Condition => condition(doc, id).unwrap_or_default(),
    }
}

/// What a finished field writes, None when it would change nothing: a rename left as the shown name, or a note left
/// as it was.
pub(super) fn typed_edit(doc: &Doc, kind: FieldKind, id: &str, typed: &str) -> Option<String> {
    let was = field_text(doc, kind, id);
    (typed.trim() != was.trim()).then(|| typed.trim().to_owned())
}

impl Shell {
    /// The row ids as drawn, `#i` for the sample document that has none.
    pub(super) fn row_ids(&self) -> Vec<String> {
        if self.source.is_some() {
            steps::ids(&self.timeline.doc)
        } else {
            (0..self.doc.features.len()).map(|i| format!("#{i}")).collect()
        }
    }

    /// The steps behind the viewport picks and the Items rows selected, as TimelineBar.vue seeds the related filter.
    pub(super) fn selection_seeds(&self, cx: &App) -> Seeds {
        if self.source.is_none() {
            return Seeds::default();
        }
        let v = self.viewport.read(cx);
        let picks = &v.selection().picks;
        let by_id: HashMap<&str, &fundacad_client::Body> =
            if picks.iter().any(|p| matches!(p, Pick::Face { .. } | Pick::Edge { .. })) {
                v.bodies().iter().map(|b| (b.id.as_str(), &**b)).collect()
            } else {
                HashMap::new()
            };
        let owner = |body: &str, face: u32| by_id.get(body).copied()?.face_owners.get(face as usize)?.as_deref();
        seeds(&self.timeline.doc, picks, &self.items.selection.keys, owner, |b, e| v.edge_faces(b, e))
    }

    /// `related` over the History document, kept while the document and the seeds stay, as the shell draws on every
    /// viewport frame and the dependency walk is quadratic in the steps.
    pub(super) fn related_rows(&self, seeds: &[String]) -> Option<Vec<String>> {
        let mut memo = self.timeline.related_memo.borrow_mut();
        if let Some((doc, was, near)) = memo.as_ref() {
            if Rc::ptr_eq(doc, &self.timeline.doc) && was == seeds {
                return near.clone();
            }
        }
        let near = related(&self.timeline.doc, seeds);
        *memo = Some((self.timeline.doc.clone(), seeds.to_vec(), near.clone()));
        near
    }

    /// The rows available for selection, including any search or collapsed folders.
    pub(super) fn shown_rows(&self, seeds: &[String]) -> Vec<String> {
        let related = self.related_rows(seeds);
        if self.timeline.tools.query().is_empty()
            && self.timeline.tools.folded.is_empty()
            && self.timeline.extra_step(seeds).is_none()
        {
            return shown_from(&self.timeline.doc, related, self.timeline.related_off);
        }
        let layout = self.timeline.layout(seeds, related.as_deref());
        steps::ids(&self.timeline.doc).into_iter().filter(|id| layout.shown.contains(id)).collect()
    }

    /// `ids` without the steps the related filter hides, which no key or menu may change unseen.
    fn only_drawn(&self, mut ids: Vec<String>, cx: &App) -> Vec<String> {
        if !ids.is_empty() {
            let drawn = self.shown_rows(&self.selection_seeds(cx).all());
            ids.retain(|id| drawn.contains(id));
        }
        ids
    }

    /// The picked steps History draws.
    pub(super) fn picked_steps(&self, cx: &App) -> Vec<String> {
        if self.timeline.tools.picks().is_some() {
            return Vec::new();
        }
        self.only_drawn(self.timeline.rows.keys.clone(), cx)
    }

    /// Called from sync once the document changed.
    pub(super) fn timeline_synced(&mut self, doc: &Doc, same_document: bool) {
        let have = steps::ids(doc);
        if same_document {
            let had: std::collections::HashSet<String> = steps::ids(&self.timeline.doc).into_iter().collect();
            if let Some(added) = have.iter().rev().find(|id| !had.contains(*id)) {
                self.timeline.reveal.set(Some(added.clone()));
            }
        }
        self.timeline.doc = Rc::new(doc.clone());
        self.timeline.rows.keep(&have);
        self.timeline.tools.sync(&have);
        if self.timeline.menu.as_ref().is_some_and(|m| m.targets.iter().any(|id| !have.contains(id))) {
            self.timeline.menu = None;
        }
        if self.timeline.field.as_ref().is_some_and(|f| !have.contains(&f.id)) {
            self.timeline.field = None;
        }
    }

    /// Ends the running edit as Enter would before a History edit, when a tool runs or the edit would delete or move
    /// the step being edited: a tool's edits fold into one step that a cancel wipes, and a tool or sketch left on a
    /// step that is gone edits nothing. False, said in the status, while the edit stays.
    pub(super) fn end_edit_for(&mut self, touched: &[String], cx: &mut Context<Self>) -> bool {
        let v = self.viewport.read(cx);
        let Some(editing) = v.editing_step().map(str::to_owned) else { return true };
        if v.running().is_none() && !touched.contains(&editing) {
            return true;
        }
        if self.viewport.update(cx, |v, cx| v.end_editing(cx)) {
            return true;
        }
        let line = tr!("history.editStays", name = labels::name_of(&self.timeline.doc, &editing));
        self.viewport.update(cx, |v, cx| v.say(line, cx));
        false
    }

    /// The document as it stands now, which an edit just ended may have changed before History has synced.
    fn doc_now(&self, cx: &App) -> Rc<Doc> {
        match self.viewport.read(cx).doc() {
            Some(d) if d != &*self.timeline.doc => Rc::new(d.clone()),
            _ => self.timeline.doc.clone(),
        }
    }

    /// One History edit as an undo step, its refusal said in the status.
    pub(super) fn timeline_edit(
        &mut self,
        key: Option<&str>,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        self.timeline_edit_touching(&[], key, f, cx)
    }

    /// `timeline_edit` of an edit that changes the steps `touched`, which ends their running edit first.
    fn timeline_edit_touching(
        &mut self,
        touched: &[String],
        key: Option<&str>,
        f: impl Fn(&mut Doc) -> Result<(), String> + Send + Sync + 'static,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.end_edit_for(touched, cx) {
            return false;
        }
        let key = key.map(str::to_owned);
        self.viewport.update(cx, |v, cx| match v.edit_step(key, None, f, cx) {
            Ok(_) => true,
            Err(why) => {
                v.say(why, cx);
                false
            }
        })
    }

    /// A left press on the History card: the second click of a pair opens the row the first one landed on.
    pub(super) fn history_press(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if ev.button != MouseButton::Left || self.timeline.tools.picks().is_some() {
            return;
        }
        let Some(id) = self.timeline.clicks.down(ev.click_count) else { return };
        cx.stop_propagation();
        self.timeline.closer = None;
        self.timeline.menu = None;
        let editing = self.viewport.read(cx).editing_step().map(str::to_owned);
        // Before the open, so a value box it opens keeps the keys.
        window.focus(&self.focus, cx);
        // The edit that stays keeps its row open, the first click of the pair having picked the other one.
        let open = match self.open_step_after_edit(&id, window, cx) {
            Some(_) => Some(id).filter(|id| !self.timeline.rows.keys.contains(id)),
            None => {
                self.viewport.update(cx, |v, cx| v.focus_value_box(window, cx));
                editing
            }
        };
        if let Some(id) = open {
            self.timeline.rows = Rows { keys: vec![id.clone()], anchor: Some(id) };
        }
        cx.notify();
    }

    /// A double click in the view on what step `id` made opens it as a double click on its History row would, the
    /// row picked alone and scrolled to. While another edit stays, its row stays picked.
    pub(super) fn canvas_open(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.timeline.closer = None;
        self.timeline.menu = None;
        let editing = self.viewport.read(cx).editing_step().map(str::to_owned);
        // Some(false), a step with no edit of its own, still picks its row: as on History that shows its values for
        // editing, FC1's editFeature for every step.
        let open = match self.open_step_after_edit(id, window, cx) {
            Some(_) => Some(id.to_owned()),
            None => editing,
        };
        if let Some(id) = open {
            self.pick_opened(id, cx);
        }
        cx.notify();
    }

    /// Picks the History row of the step an edit opened. Esc puts back what its fields held through that row.
    pub(super) fn pick_opened(&mut self, id: String, cx: &App) {
        let seeds = self.selection_seeds(cx).all();
        self.timeline.show_step(id, seeds);
    }

    pub(super) fn click_row(&mut self, id: &str, ev: &ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = ev.modifiers();
        let (toggle, range) = (m.control || m.platform, m.shift);
        if self.timeline.tools.picks().is_some() {
            let order = self.shown_rows(&self.selection_seeds(cx).all());
            self.timeline.tools.pick(&order, id, range);
            cx.notify();
            return;
        }
        let step = self.viewport.read(cx).step_pick(id);
        if self.sketch_takes(step.as_ref(), ev.click_count(), cx) {
            return cx.notify();
        }
        let editing = self.viewport.read(cx).editing_step().map(str::to_owned);
        match self.timeline.clicks.up(ev.click_count(), toggle || range, id, editing.as_deref()) {
            RowClick::Ignore => return,
            RowClick::CloseLater => {
                self.timeline.closer = Some(cx.spawn_in(window, async move |this, cx| {
                    cx.background_executor().timer(double_click_time()).await;
                    let _ = this.update_in(cx, |s, window, cx| s.close_edited(window, cx));
                }));
            }
            RowClick::Pick => {
                self.timeline.closer = None;
                let order = self.shown_rows(&self.selection_seeds(cx).all());
                let order = if self.source.is_some() { order } else { self.row_ids() };
                self.timeline.rows = pick(&self.timeline.rows, &order, id, toggle, range);
                if self.timeline.jump.as_ref().is_some_and(|(key, _)| self.timeline.rows.sole() != Some(key.as_str())) {
                    self.timeline.jump = None;
                }
                // Delete takes a selected light before the rows, so the light must be the later pick of the two.
                self.viewport.update(cx, |v, cx| {
                    if v.selected_light().is_some() {
                        v.select_light(None, cx);
                    }
                });
            }
        }
        self.timeline.menu = None;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// A single click on the edited row ends its edit as Enter would and folds it.
    fn close_edited(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.timeline.closer = None;
        let Some(id) = self.timeline.clicks.closing.take() else { return };
        if self.viewport.read(cx).editing_step() != Some(id.as_str()) || !self.popup_enter_fields(window, cx) {
            return cx.notify();
        }
        if self.viewport.update(cx, |v, cx| v.end_editing(cx)) {
            self.timeline.rows = Rows::default();
        } else if self.viewport.read(cx).commit_waits() {
            self.once_answered(window, cx, |s, _, _| s.timeline.rows = Rows::default());
        }
        cx.notify();
    }

    /// Opens step `id` for editing once another running edit has ended as Enter would. None while that edit stays,
    /// as when a value was refused, or while its value waits on the engine, which opens the step once answered.
    pub(super) fn open_step_after_edit(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<bool> {
        self.timeline.waiting = None;
        let editing = self.viewport.read(cx).editing_step().map(str::to_owned);
        if editing.as_deref().is_some_and(|e| e != id) {
            if !self.popup_enter_fields(window, cx) {
                return None;
            }
            if !self.viewport.update(cx, |v, cx| v.end_editing(cx)) {
                if self.viewport.read(cx).commit_waits() {
                    let id = id.to_owned();
                    self.once_answered(window, cx, move |s, window, cx| s.canvas_open(&id, window, cx));
                }
                return None;
            }
        }
        Some(self.viewport.update(cx, |v, cx| v.open_step(id, window, cx)))
    }

    /// Runs `then` once the engine has answered the value the running edit holds and that edit has ended.
    fn once_answered(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let viewport = self.viewport.clone();
        self.timeline.waiting = Some(cx.observe_in(&viewport, window, move |s, v, window, cx| {
            if v.read(cx).commit_waits() || s.timeline.waiting.take().is_none() {
                return;
            }
            // Still editing means the engine refused the value.
            if v.read(cx).editing_step().is_none() {
                then(s, window, cx);
                cx.notify();
            }
        }));
    }

    pub(super) fn open_menu(&mut self, id: &str, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.source.is_none() || self.timeline.field.is_some() {
            return;
        }
        let targets = self.only_drawn(self.timeline.rows.act_on(id), cx);
        let targets = steps::in_order(&self.timeline.doc, &targets);
        self.timeline.menu = Some(Menu { at, targets });
        cx.notify();
    }

    /// Edit > Suppress / Unsuppress on the History rows picked: all of them back on when every one is off.
    pub(super) fn suppress_picked(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let targets = steps::in_order(&self.timeline.doc, &self.picked_steps(cx));
        if self.source.is_none() || targets.is_empty() {
            return;
        }
        let all_off = targets.iter().all(|id| crate::items::suppressed(&self.timeline.doc, id));
        self.run(Act::Suppress(!all_off), targets, window, cx);
    }

    pub(super) fn run(&mut self, act: Act, targets: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.timeline.menu = None;
        let doc = self.timeline.doc.clone();
        let Some(first) = targets.first().cloned() else { return };
        let at = steps::ids(&doc).iter().position(|id| *id == first).unwrap_or(0);
        match act {
            Act::Repick => {
                if self.end_edit_for(&targets, cx) {
                    window.focus(&self.focus, cx);
                    self.viewport.update(cx, |v, cx| v.repick(&first, cx));
                }
            }
            Act::RemoveCondition => {
                let id = first.clone();
                self.timeline_edit_touching(&targets, None, move |d| set_condition(d, &id, None), cx);
            }
            Act::Edit => {
                window.focus(&self.focus, cx);
                self.canvas_open(&first, window, cx);
            }
            Act::Rename => self.open_field(first, FieldKind::Rename, window, cx),
            Act::Note => self.open_field(first, FieldKind::Note, window, cx),
            Act::Condition => self.open_field(first, FieldKind::Condition, window, cx),
            Act::UpdateLink => {
                if self.end_edit_for(&targets, cx) {
                    self.refresh_links(targets, window, cx);
                }
            }
            Act::Unlink => {
                let id = first.clone();
                let cut = move |d: &mut Doc| {
                    fundacad_client::transfer::insert::unlink(d, &id);
                    Ok(())
                };
                self.timeline_edit_touching(&targets, None, cut, cx);
            }
            Act::ResetName => {
                self.timeline_edit(None, move |d| ops::rename(d, &first, ""), cx);
            }
            Act::RemoveNote => {
                self.timeline_edit(None, move |d| ops::set_note(d, &first, ""), cx);
            }
            Act::Suppress(on) => {
                let touched = targets.clone();
                self.timeline_edit_touching(&touched, None, move |d| ops::set_suppressed(d, &targets, on), cx);
            }
            Act::RollBefore => self.roll_to(at, cx),
            Act::RollHere => self.roll_to(at + 1, cx),
            Act::Delete => self.ask_delete_rows(targets, window, cx),
        }
        cx.notify();
    }

    /// Moves the rollback marker, a run of moves being one undo step. The sample document only moves it on screen.
    pub(super) fn roll_to(&mut self, at: usize, cx: &mut Context<Self>) {
        if self.source.is_none() {
            self.doc.set_marker(at);
            cx.notify();
            return;
        }
        let rolled: Vec<String> = steps::ids(&self.timeline.doc).into_iter().skip(at).collect();
        if !self.end_edit_for(&rolled, cx) {
            return;
        }
        // A tool ended by cancelling takes its step out, so the marker lands before the same step it was aimed at.
        let now = steps::ids(&self.doc_now(cx));
        let at = rolled.iter().find_map(|id| now.iter().position(|n| n == id)).unwrap_or(now.len());
        self.timeline_edit(
            Some("rollback"),
            move |d| {
                ops::set_rollback(d, at);
                Ok(())
            },
            cx,
        );
    }

    /// Deletes the steps as one undo step, the status naming what used them.
    pub(super) fn delete_rows(&mut self, targets: Vec<String>, cx: &mut Context<Self>) {
        if !self.end_edit_for(&targets, cx) {
            return;
        }
        let doc = self.doc_now(cx);
        let gone = steps::in_order(&doc, &targets);
        if gone.is_empty() {
            return;
        }
        let line = labels::deleted_line(&doc, &gone, &deps::dependents(&doc, &gone));
        let rows = self.timeline.rows.after_delete(&gone);
        if self.timeline_edit(None, move |d| ops::delete(d, &gone), cx) {
            self.timeline.rows = rows;
            self.viewport.update(cx, |v, cx| v.say(line, cx));
        }
    }

    pub(super) fn move_row(&mut self, id: String, to: usize, cx: &mut Context<Self>) {
        let over = steps::ids(&self.timeline.doc).get(to).cloned();
        if !self.end_edit_for(std::slice::from_ref(&id), cx) {
            return;
        }
        // A tool ended by cancelling takes its step out, so the drop lands by the row it was over.
        let now = steps::ids(&self.doc_now(cx));
        let Some(to) = over.and_then(|o| now.iter().position(|n| *n == o)).filter(|_| now.contains(&id)) else {
            return;
        };
        if let Err(why) = deps::can_move(&self.doc_now(cx), &id, to) {
            self.viewport.update(cx, |v, cx| v.say(why, cx));
            return;
        }
        self.timeline_edit(None, move |d| ops::move_to(d, &id, to), cx);
    }

    fn open_field(&mut self, id: String, kind: FieldKind, window: &mut Window, cx: &mut Context<Self>) {
        let text = field_text(&self.timeline.doc, kind, &id);
        let placeholder = t(match kind {
            FieldKind::Rename => "history.field.name",
            FieldKind::Note => "history.field.note",
            FieldKind::Condition => "history.field.condition",
        });
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).default_value(text));
        let events = cx.subscribe_in(&input, window, |this, _, event: &InputEvent, window, cx| match event {
            InputEvent::PressEnter { .. } | InputEvent::Blur => this.close_field(true, window, cx),
            _ => {}
        });
        input.update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        self.timeline.field = Some(RowField { id, kind, input, _events: events });
        cx.notify();
    }

    /// Ends the rename or note field, writing what was typed when `keep`.
    pub(super) fn close_field(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.timeline.field.take() else { return };
        // A blur arrives after what was clicked has the focus, which it keeps.
        let held = field.input.focus_handle(cx).is_focused(window);
        let typed = field.input.read(cx).value().to_string();
        let edit = typed_edit(&self.timeline.doc, field.kind, &field.id, &typed).filter(|_| keep);
        if let Some(text) = edit {
            let id = field.id.clone();
            let done = match field.kind {
                FieldKind::Rename => self.timeline_edit(None, move |d| ops::rename(d, &id, &text), cx),
                FieldKind::Note => self.timeline_edit(None, move |d| ops::set_note(d, &id, &text), cx),
                FieldKind::Condition => match parse_condition(&text) {
                    Ok(edit) => {
                        let touched = [id.clone()];
                        self.timeline_edit_touching(&touched, None, move |d| set_condition(d, &id, edit.as_ref()), cx)
                    }
                    Err(why) => {
                        self.viewport.update(cx, |v, cx| v.say(why, cx));
                        false
                    }
                },
            };
            // Refused, as while the running edit stays: the field keeps what was typed for another try.
            if !done {
                field.input.update(cx, |i, cx| i.focus(window, cx));
                self.timeline.field = Some(field);
                return cx.notify();
            }
        }
        if held {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Escape in the rename or note field, and F2 on the History selection.
    pub(super) fn history_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        if self.timeline.field.is_some() {
            if key == "escape" {
                self.close_field(false, window, cx);
                cx.stop_propagation();
            }
            return;
        }
        let ours = self.focus.is_focused(window) || super::regions::on(super::regions::Region::History, window, cx);
        if !ours || self.source.is_none() || !self.view_ctl.history_shown() {
            return;
        }
        // The sketch palette takes History's place.
        if key != "f2" || self.viewport.read(cx).sketching() {
            return;
        }
        let Ok([id]) = <[String; 1]>::try_from(self.picked_steps(cx)) else { return };
        self.open_field(id, FieldKind::Rename, window, cx);
        cx.stop_propagation();
        cx.notify();
    }
}

#[cfg(test)]
#[path = "history_click_tests.rs"]
mod click_tests;
#[cfg(test)]
#[path = "sketch_row_tests.rs"]
mod sketch_row_tests;
#[cfg(test)]
#[path = "timeline_state_tests.rs"]
mod tests;
