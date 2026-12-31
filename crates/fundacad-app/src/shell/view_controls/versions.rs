//! The Versions button's popover, FundaCAD 1's VersionsPanel: save a version, see what changed, go back to one, open
//! it as a copy, or branch off it. The versions live in the document, so its file keeps them.

#[cfg(test)]
#[path = "versions_tests.rs"]
mod tests;

use gpui::*;

use super::screenshot::{inset, problem};
use super::widgets::{choice, note, rule, section, wide};
use super::Pop;
use crate::home::versions::{self, Diff, Summary};
use crate::i18n::{t as words, tr};
use crate::shell::Shell;
use crate::theme::{Theme, FS_SMALL, S_1, S_2, S_5};
use crate::ui::button::{Button, Variant};
use crate::ui::field::{Check, Field};
use crate::ui::look::Control as _;
use crate::ui::text;

pub(in crate::shell) const MESSAGE: &str = "version:message";
pub(in crate::shell) const BRANCH: &str = "version:branch";
/// How many versions and how many changed steps are listed before a press asks for the rest.
const SHOWN: usize = 20;

type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Debug)]
struct Row {
    id: String,
    message: String,
    time: u64,
    diff: String,
}

/// What the popover lists, worked out again only when the document changed.
#[derive(Debug)]
struct Model {
    at: (u64, u64, usize),
    summary: Summary,
    unread: bool,
    pending: Option<Diff>,
    rows: Vec<Row>,
    total: usize,
}

#[derive(Debug, Default)]
pub(super) struct State {
    model: Option<Model>,
    /// The version whose changes and buttons show, and the names of those changes.
    open: Option<(String, Vec<String>)>,
    branching: bool,
    wrong: Option<String>,
    shown: usize,
}

fn told(message: &str) -> String {
    match message.trim() {
        "" => words("home.versions.untitled"),
        m => m.to_string(),
    }
}

/// "2 added, 1 changed, settings".
fn short(d: &Diff) -> String {
    let n = |key: &'static str, n: usize| (n > 0).then(|| tr!(key, n = n));
    let parts = [
        n("versions.summary.added", d.added.len()),
        n("versions.summary.changed", d.changed.len()),
        n("versions.summary.removed", d.removed.len()),
        d.order.then(|| tr!("versions.summary.order")),
        d.settings.then(|| tr!("versions.summary.settings")),
    ];
    match parts.into_iter().flatten().collect::<Vec<_>>() {
        p if p.is_empty() => tr!("versions.summary.none"),
        p => p.join(", "),
    }
}

fn steps(d: &Diff, was: &fundacad_client::Doc, now: &fundacad_client::Doc) -> Vec<String> {
    use crate::timeline::labels::name_of;
    let line =
        |kind: &'static str, doc| move |id: &String| tr!("versions.change", kind = kind, name = name_of(doc, id));
    let added = d.added.iter().map(line("added", now));
    let changed = d.changed.iter().map(line("changed", now));
    let removed = d.removed.iter().map(line("removed", was));
    added.chain(changed).chain(removed).collect()
}

impl Shell {
    /// Reads the history while the popover is open, and forgets it and what was typed once it closes.
    pub(in crate::shell) fn ensure_versions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.view_ctl.is_open(Pop::Versions) {
            self.fields.retain(|k, _| !k.starts_with("version:"));
            self.view_ctl.versions = State::default();
            return;
        }
        for (key, hint) in [(MESSAGE, "versions.message.placeholder"), (BRANCH, "versions.branchName")] {
            if !self.fields.contains_key(key) {
                let field = self.field(key, "", window, cx);
                field.update(cx, |i, cx| i.set_placeholder(tr!(hint), window, cx));
            }
        }
        let ui = &mut self.view_ctl.versions;
        ui.shown = ui.shown.max(SHOWN);
        let v = self.viewport.read(cx);
        let at = (v.opened(), v.changes(), ui.shown);
        if ui.model.as_ref().is_some_and(|m| m.at == at) {
            return;
        }
        let empty = fundacad_client::Doc::new();
        let doc = v.doc().unwrap_or(&empty);
        let summary = versions::live_summary(doc);
        let log = versions::branch_log(&summary, &summary.current);
        let total = log.len();
        let row = |r: &&versions::VersionRow| Row {
            id: r.id.clone(),
            message: told(&r.message),
            time: r.time.max(0.) as u64,
            diff: short(&versions::changes_in(doc, &r.id, r.parent.as_deref()).0),
        };
        let rows: Vec<Row> = log.iter().take(ui.shown).map(row).collect();
        if ui.open.as_ref().is_some_and(|(id, _)| !rows.iter().any(|r| r.id == *id)) {
            ui.open = None;
        }
        let (unread, pending) = (versions::unread(doc), versions::changes_since(doc));
        ui.model = Some(Model { at, unread, pending, rows, total, summary });
    }

    pub(in crate::shell) fn version_entered(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        match key {
            BRANCH => self.start_branch(window, cx),
            _ => self.save_version(window, cx),
        }
    }

    fn version_text(&self, key: &str, cx: &App) -> String {
        self.fields.get(key).map(|f| f.input.read(cx).value().to_string()).unwrap_or_default()
    }

    fn save_version(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(files) = crate::files::current(cx) else { return };
        let message = self.version_text(MESSAGE, cx);
        if files.update(cx, |f, cx| f.save_version(message.trim(), cx)) {
            if let Some(f) = self.fields.get(MESSAGE) {
                f.input.update(cx, |i, cx| i.set_value("", window, cx));
            }
        }
        cx.notify();
    }

    fn start_branch(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let ui = &self.view_ctl.versions;
        let (Some(m), Some((from, _))) = (&ui.model, &ui.open) else { return };
        let (name, from) = (versions::branch_name(&m.summary, &self.version_text(BRANCH, cx)), from.clone());
        let Some(files) = crate::files::current(cx) else { return };
        match name {
            Err(why) => self.view_ctl.versions.wrong = Some(why),
            Ok(name) => {
                if files.update(cx, |f, cx| f.start_branch(&name, &from, cx)) {
                    let ui = &mut self.view_ctl.versions;
                    (ui.open, ui.branching, ui.wrong) = (None, false, None);
                    if let Some(f) = self.fields.get(BRANCH) {
                        f.input.update(cx, |i, cx| i.set_value("", window, cx));
                    }
                }
            }
        }
    }

    fn open_version(&mut self, id: &str, cx: &mut Context<Self>) {
        let names = self.viewport.read(cx).doc().map(|doc| {
            let s = versions::live_summary(doc);
            let parent = s.versions.iter().find(|v| v.id == id).and_then(|v| v.parent.as_deref());
            let (d, was, now) = versions::changes_in(doc, id, parent);
            steps(&d, &was, &now)
        });
        let ui = &mut self.view_ctl.versions;
        let was = ui.open.take();
        (ui.branching, ui.wrong) = (false, None);
        if was.is_none_or(|(open, _)| open != id) {
            ui.open = names.map(|n| (id.to_string(), n));
        }
        cx.notify();
    }

    pub(super) fn version_rows(&self, t: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = vec![section(t, &tr!("versions.title"))];
        let ui = &self.view_ctl.versions;
        let Some(m) = &ui.model else { return rows };
        if m.unread {
            rows.push(note(t, tr!("versions.note.newer")));
            return rows;
        }
        let changes = m.pending.as_ref().map(Diff::count);
        let name = m.rows.first().map(|r| r.message.clone()).unwrap_or_default();
        rows.push(note(
            t,
            match changes {
                None => tr!("viewControls.versions.none"),
                Some(0) => tr!("versions.note.unchanged", name = name),
                Some(n) => tr!("versions.note.changes", n = n, name = name),
            },
        ));
        rows.push(inset(self.version_field("version-message", MESSAGE, false)));
        let save = wide(t, "version-save", Some("commit"), &tr!("versions.save"), false);
        rows.push(match changes {
            Some(0) => save.opacity(0.45).cursor_default().into_any_element(),
            _ => save.on_click(cx.listener(|this, _, window, cx| this.save_version(window, cx))).into_any_element(),
        });
        let branches = versions::branch_names(&m.summary);
        if branches.len() > 1 {
            rows.push(rule(t));
            rows.push(section(t, &tr!("home.versions.branches")));
            rows.extend(branches.into_iter().enumerate().map(|(i, b)| {
                let on = b == m.summary.current;
                choice(t, ("version-branch", i), None, &b, None, on, true)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Some(files) = crate::files::current(cx) {
                            files.update(cx, |f, cx| f.pick_branch(&b, cx));
                        }
                    }))
                    .into_any_element()
            }));
        }
        if m.rows.is_empty() {
            return rows;
        }
        rows.push(rule(t));
        rows.push(section(t, &tr!("home.versions.on", branch = m.summary.current.clone())));
        let now = crate::recovery::store::now_ms();
        for (i, r) in m.rows.iter().enumerate() {
            let hint = format!("{}, {}", crate::home::when(now, r.time), r.diff);
            let (id, here) = (r.id.clone(), i == 0 && changes == Some(0));
            let row = choice(t, ("version", i), None, &r.message, Some(&hint), here, true)
                .on_click(cx.listener(move |this, _, _, cx| this.open_version(&id, cx)));
            rows.push(div().debug_selector(move || format!("version-{i}")).child(row).into_any_element());
            if let Some((_, names)) = ui.open.as_ref().filter(|(id, _)| *id == r.id) {
                rows.push(self.version_detail(t, &r.id, names, cx));
            }
        }
        if m.total > m.rows.len() {
            rows.push(
                wide(t, "version-more", None, &tr!("history.deleteAsk.more", n = m.total - m.rows.len()), true)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.view_ctl.versions.shown = usize::MAX;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        rows
    }

    fn version_field(&self, id: &'static str, key: &str, wrong: bool) -> Field {
        let field = Field::new(id).check(if wrong { Check::Error } else { Check::Fine });
        match self.fields.get(key) {
            Some(f) => field.input(f.input.clone()),
            None => field,
        }
    }

    fn version_detail(&self, t: &Theme, id: &str, names: &[String], cx: &mut Context<Self>) -> AnyElement {
        let me = cx.entity();
        let act = |tag: &'static str, glyph: &'static str, label: &'static str, tip: &'static str, run: Press| {
            let button = Button::new(tag, tr!(label)).icon(glyph).variant(Variant::Ghost).full_width();
            let tip = crate::ui::tooltip::text(tr!(tip));
            div().id((tag, 0usize)).child(button.on_click(run)).tooltip(tip)
        };
        let go = |copy: bool| {
            let id = id.to_string();
            let run: Press = Box::new(move |_, window, cx| {
                if let Some(files) = crate::files::current(cx) {
                    crate::files::open_shown_at_version(files, id.clone(), copy, window, cx);
                }
            });
            run
        };
        let list = names.iter().take(SHOWN).cloned();
        let rest = names.len().saturating_sub(SHOWN);
        let list = list.chain((rest > 0).then(|| tr!("history.deleteAsk.more", n = rest)));
        let ui = &self.view_ctl.versions;
        let name = self.version_text(BRANCH, cx);
        let taken = ui.model.as_ref().and_then(|m| versions::branch_name(&m.summary, &name).err());
        let wrong = taken.filter(|_| !name.trim().is_empty()).or_else(|| ui.wrong.clone().filter(|_| name.is_empty()));
        let form = ui.branching.then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(S_1))
                .child(self.version_field("version-branch-name", BRANCH, wrong.is_some()))
                .children(wrong.map(|why| problem(t, &why)))
                .child(
                    Button::new("version-branch-create", tr!("versions.create")).icon("check").full_width().on_click({
                        let me = me.clone();
                        move |_, window, cx| me.update(cx, |s, cx| s.start_branch(window, cx))
                    }),
                )
        });
        let branch: Press = Box::new(move |_, window, cx| {
            me.update(cx, |s, cx| {
                let ui = &mut s.view_ctl.versions;
                (ui.branching, ui.wrong) = (!ui.branching, None);
                if let Some(f) = s.fields.get(BRANCH).filter(|_| ui.branching) {
                    f.input.update(cx, |i, cx| i.focus(window, cx));
                }
                cx.notify();
            })
        });
        div()
            .ml(px(S_5))
            .mr(px(S_2))
            .pb(px(S_2))
            .flex()
            .flex_col()
            .gap(px(S_1))
            .children(list.map(|line| text(t, FS_SMALL).text_color(t.text_dim).child(line)))
            .child(act("version-restore", "stepBack", "versions.restore", "home.versions.restoreTip", go(false)))
            .child(act("version-copy", "copy", "home.versions.copy", "home.versions.copyTip", go(true)))
            .child(act("version-branch-off", "split", "versions.branchFrom", "versions.branchFromTip", branch))
            .children(form)
            .into_any_element()
    }
}
