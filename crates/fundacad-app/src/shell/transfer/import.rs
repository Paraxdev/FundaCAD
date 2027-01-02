//! Import, Insert FundaCAD document, and the linked files check.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use fundacad_client::transfer::export::export_warnings;
use fundacad_client::transfer::files::{base_name, import_format, DOC_EXTS, IMPORT_EXTS};
use fundacad_client::transfer::import::{asks_for_unit, free_ids, import_features, import_fields, unit_choices};
use fundacad_client::transfer::insert::{
    bake, insert_feature, refresh_link, same_path, stale_links, stat_file, unlink, InsertError, InsertMode, LinkStat,
    Source, StaleLinks,
};
use fundacad_client::{Client, Event, Refused};
use gpui::*;
use serde_json::{Map, Value};

use super::logic::{
    append_features, import_cancel, import_stage, insert_error_text, link_path, refreshable, stale_count,
    stale_summary, ImportCancel,
};
use super::{picker, prefs, Shell, Stop};
use crate::engine::{start_waiting, Waiting};
use crate::files::drop::Plan;
use crate::i18n::tr;
use crate::overlay::{self, Choice, Toast};
use crate::viewport::build_wait::{build_progress, BuildWait, Waited};
use crate::viewport::import_looks::Looks;

type Baked = (String, LinkStat, Map<String, Value>);

/// What is missing from the geometry of a document whose features did not all build, None for a whole one.
fn incomplete(name: &str, baked: &Map<String, Value>) -> Option<String> {
    let warnings = export_warnings(baked);
    let (_, first) = warnings.first()?;
    Some(tr!("insert.incomplete", n = warnings.len(), name = name, first = &crate::viewport::refusal::plain(first)))
}

fn stopped() -> InsertError {
    InsertError::Build(Refused { message: "cancelled".into(), cancelled: true })
}

/// Reads a source document and bakes its geometry, on a background thread.
fn read_and_bake(client: &Client, path: &str, blob_dir: &Path, stop: &Stop) -> Result<Baked, InsertError> {
    static N: AtomicU64 = AtomicU64::new(0);
    if stop.is_set() {
        return Err(stopped());
    }
    let stat = stat_file(path);
    let text = fundacad_format::read_document(Path::new(path), blob_dir).map_err(InsertError::Read)?;
    if stop.is_set() {
        return Err(stopped());
    }
    let n = N.fetch_add(1, Ordering::Relaxed);
    let temp = std::env::temp_dir().join(format!("fundacad-insert-{}-{n}.step", std::process::id()));
    let temp = temp.to_string_lossy().into_owned();
    let baked = bake(&client.of(stop.1), &Source { path, text: &text, stat }, &temp, || stop.is_set());
    let _ = std::fs::remove_file(&temp);
    baked.map(|b| (text, stat, b))
}

const BUILD_POLL: std::time::Duration = std::time::Duration::from_millis(100);

/// Where an import goes.
pub(super) enum ImportInto {
    Open,
    /// A new document, lit by `light`, which takes the open one's place only once a file was read.
    New {
        light: Option<PathBuf>,
    },
}

/// A file the engine read, not in a document yet.
pub(super) struct Read {
    pub reply: Map<String, Value>,
    pub format: &'static str,
    pub path: String,
}

#[derive(Default)]
pub(super) struct Landed {
    pub added: u64,
    failed: Vec<String>,
    /// The latest rebuild that holds an import.
    revision: Option<u64>,
    /// `own_changes` after the last of them, None once something else changed the document between two.
    pub changes_after: Option<u64>,
}

fn import_failed(path: &str, why: String) -> String {
    tr!("import.failed", name = base_name(path), error = why)
}

/// The latest `importing` frame of a session no view reads the events of.
fn waiting_stage(w: &Waiting) -> Option<(String, i64)> {
    let stages = w.session.events.try_iter().filter_map(|e| match e {
        Event::Stage { label, pct } => Some((label, pct)),
        _ => None,
    });
    stages.last()
}

impl Shell {
    /// True, with a word on it, when another document was opened since `opened`.
    fn left_behind(&self, opened: u64, why: String, cx: &mut Context<Self>) -> bool {
        let gone = self.viewport.read(cx).opened() != opened;
        if gone {
            overlay::toast(cx, Toast::info(why));
        }
        gone
    }

    pub(super) fn start_import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let fresh = self.nothing_to_import_into(cx);
        if !fresh && self.transfer_link(cx).is_none() {
            return;
        }
        let files = self.bench.files.clone();
        let opened = self.viewport.read(cx).opened();
        let pick = picker::pick_open_paths(window, &IMPORT_EXTS, true);
        cx.spawn_in(window, async move |this, cx| {
            let paths = pick.await;
            if paths.is_empty() || (fresh && !crate::files::may_start_new(&files, cx).await) {
                return;
            }
            let _ = this.update_in(cx, |s, window, cx| s.import_picked(paths, opened, fresh, window, cx));
        })
        .detach();
    }

    /// The picked files take the drop's route, which asks over Home whether they start a new document.
    pub(crate) fn import_picked(
        &mut self,
        paths: Vec<String>,
        opened: u64,
        fresh: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.left_behind(opened, tr!("import.stopped"), cx) {
            return;
        }
        if fresh {
            self.import_paths(paths, ImportInto::New { light: None }, window, cx).detach();
        } else {
            let imports = paths.into_iter().map(PathBuf::from).collect();
            let plan = Plan { imports, ..crate::files::drop::plan(&[]) };
            self.take_drop(plan, None, window, cx);
        }
    }

    /// Imports `paths` in order, after asking the unit of the formats that carry none.
    pub(super) fn import_paths(
        &mut self,
        paths: Vec<String>,
        into: ImportInto,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let ready = match into {
            _ if paths.is_empty() => false,
            ImportInto::Open => self.transfer_link(cx).is_some(),
            ImportInto::New { .. } => self.transfer_free(cx),
        };
        if !ready {
            return Task::ready(());
        }
        let opened = self.viewport.read(cx).opened();
        let agreed = crate::files::work(&self.bench.files, cx);
        let arriving = matches!(into, ImportInto::Open).then(|| self.viewport.read(cx).arriving());
        cx.spawn_in(window, async move |this, cx| {
            let _arriving = arriving;
            let asking: Vec<&str> =
                paths.iter().filter(|p| asks_for_unit(import_format(p))).map(|p| base_name(p)).collect();
            let unit = if asking.is_empty() {
                None
            } else {
                let units = unit_choices(prefs().import_unit);
                let question = tr!("import.unit.which", names = asking.join(", "));
                let choices = units
                    .iter()
                    .enumerate()
                    .map(|(i, u)| if i == 0 { Choice::primary(*u) } else { Choice::plain(*u) })
                    .chain([Choice::plain(tr!("common.cancel"))])
                    .collect();
                let Ok(asked) = cx.update(|window, cx| overlay::confirm(window, cx, question, choices)) else {
                    return;
                };
                let Some(&unit) = asked.recv().await.ok().flatten().and_then(|i| units.get(i)) else { return };
                prefs().import_unit = unit;
                Some(unit)
            };
            let run = this.update_in(cx, |s, window, cx| {
                let left = s.left_behind(opened, tr!("import.stopped"), cx);
                (!left).then(|| s.run_import(paths, unit, into, agreed, window, cx))
            });
            if let Ok(Some(run)) = run {
                run.await;
            }
        })
    }

    fn run_import(
        &mut self,
        paths: Vec<String>,
        unit: Option<&'static str>,
        into: ImportInto,
        agreed: (u64, u64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let (link, mut fresh) = match into {
            ImportInto::Open => {
                let Some(link) = self.transfer_link(cx) else { return Task::ready(()) };
                (link, None)
            }
            ImportInto::New { .. } if !self.transfer_free(cx) => return Task::ready(()),
            ImportInto::New { light } => match start_waiting(crate::files::new_document()) {
                Ok(w) => (w.session.link(None), Some((w, light))),
                Err(e) => {
                    overlay::toast(cx, Toast::error(tr!("files.newFailed", error = e)));
                    return Task::ready(());
                }
            },
        };
        let into_new = fresh.is_some();
        let label = match paths.as_slice() {
            [one] => tr!("import.busy", name = base_name(one)),
            many => tr!("import.busyMany", n = many.len()),
        };
        let (token, stop) = self.set_busy(label, link.client.clone(), window, cx);
        let opened = self.viewport.read(cx).opened();
        let files = self.bench.files.clone();
        cx.spawn_in(window, async move |this, cx| {
            let mut landed = Landed::default();
            let mut read = Vec::new();
            let names: Vec<String> = paths.iter().map(|p| base_name(p).to_owned()).collect();
            for path in paths {
                if stop.is_set() {
                    break;
                }
                crate::diag::trail::file("imported", std::path::Path::new(&path));
                let format = import_format(&path);
                let fields = import_fields(&path, format, unit);
                let (client, asked) = (link.client.clone(), stop.1);
                let (tx, rx) = std::sync::mpsc::channel();
                let _ = this.update(cx, |s, cx| s.viewport.update(cx, |v, _| v.forget_stage()));
                cx.background_spawn(async move { tx.send(client.of(asked).request("import", fields)) }).detach();
                // The request's `importing` frames reach the viewport's event queue, the dialog polls the latest.
                let answer = loop {
                    if let Ok(a) = rx.try_recv() {
                        break a;
                    }
                    let shown = this.update(cx, |s, cx| {
                        let stage = match &fresh {
                            Some((w, _)) => match waiting_stage(w) {
                                Some(stage) => Some(stage),
                                None => return,
                            },
                            None => s.viewport.read(cx).build_seen().stage.clone(),
                        };
                        s.busy_stage(token, stage.and_then(|(label, pct)| import_stage(&label, pct)), cx);
                    });
                    if shown.is_err() {
                        return;
                    }
                    cx.background_executor().timer(BUILD_POLL).await;
                };
                let reply = match answer {
                    Ok(_) if stop.is_set() => break,
                    Ok(reply) => reply,
                    Err(r) if r.cancelled => break,
                    Err(r) => {
                        landed.failed.push(import_failed(&path, r.message));
                        continue;
                    }
                };
                if !this.update(cx, |s, cx| s.viewport.read(cx).opened() == opened).unwrap_or(false) {
                    stop.set();
                    break;
                }
                let file = Read { reply, format, path };
                if !into_new {
                    if this.update(cx, |s, cx| s.land(&file, &mut landed, cx)).is_err() {
                        return;
                    }
                } else if import_features(&file.reply, format, &file.path, &[]).is_empty() {
                    landed.failed.push(import_failed(&file.path, tr!("import.noGeometry")));
                } else {
                    read.push(file);
                }
            }
            if into_new && !stop.is_set() && !read.is_empty() {
                let edited = cx.update(|_, cx| crate::files::work(&files, cx) != agreed && files.read(cx).dirty());
                if edited.unwrap_or(false) {
                    let _ = this.update_in(cx, |s, window, cx| s.end_busy(token, window, cx));
                }
                if !crate::files::may_still_go(&files, Some(agreed), tr!("document.discard.newDocument"), cx).await {
                    stop.set();
                }
            }
            if into_new && !this.update(cx, |s, cx| s.viewport.read(cx).opened() == opened).unwrap_or(false) {
                stop.set();
            }
            let mut lighting = None;
            if let Some((waiting, light)) = fresh.take().filter(|_| !stop.is_set() && !read.is_empty()) {
                let shown = this.update_in(cx, |s, window, cx| {
                    s.bench.files.clone().update(cx, |f, cx| f.show_new(waiting, window, cx));
                    let lit = light.map(|l| super::super::render_dock::custom_env::use_file(&s.viewport, l, cx));
                    read.iter().for_each(|file| s.land(file, &mut landed, cx));
                    lit
                });
                match shown {
                    Ok(lit) => lighting = lit,
                    Err(_) => return,
                }
            }
            let Landed { added, mut failed, revision, changes_after } = landed;
            let stopped = stop.is_set();
            // FundaCAD 1 kept an import busy until the rebuild holding it landed, or the view sat empty meanwhile.
            let wait = revision.filter(|_| !stopped).and_then(|revision| {
                this.update(cx, |s, cx| BuildWait { opened: s.viewport.read(cx).build_seen().opened, revision }).ok()
            });
            while let Some(wait) = wait.filter(|_| !stop.is_set()) {
                let state = this.update(cx, |s, cx| {
                    let v = s.viewport.read(cx);
                    let state = wait.state(v.build_seen());
                    let stage = match &state {
                        Waited::Building(report) => {
                            let (what, pct) = build_progress(report, &v.step_names());
                            Some((what, Some(pct)))
                        }
                        _ => None,
                    };
                    s.busy_stage(token, stage, cx);
                    state
                });
                match state {
                    Ok(Waited::Building(_)) => cx.background_executor().timer(BUILD_POLL).await,
                    Ok(Waited::Failed(message)) => {
                        failed.push(message);
                        break;
                    }
                    Ok(Waited::Built | Waited::Stopped | Waited::Gone) => break,
                    Err(_) => return,
                }
            }
            let cancelled_build = wait.is_some() && stop.is_set();
            let _ = this.update_in(cx, |s, w, cx| {
                s.end_busy(token, w, cx);
                if cancelled_build {
                    link.client.cancel_build();
                    let toast = match import_cancel(added, changes_after, s.viewport.read(cx).own_changes()) {
                        // The document it took the place of is gone, so the import stays rather than an empty one.
                        _ if into_new => tr!("import.rebuildCancelled"),
                        ImportCancel::Undo(n) => {
                            s.viewport.update(cx, |v, cx| (0..n).for_each(|_| v.undo(cx)));
                            tr!("import.cancelled", name = names.join(", "))
                        }
                        ImportCancel::RebuildOnly => tr!("import.rebuildCancelled"),
                    };
                    overlay::toast(cx, Toast::info(toast));
                    return;
                }
                if added > 0 {
                    overlay::toast(cx, Toast::info(tr!("import.doneFiles", n = added)));
                }
                if stopped {
                    overlay::toast(cx, Toast::info(tr!("import.stopped")));
                }
                for f in failed {
                    overlay::toast(cx, Toast::error(f));
                }
            });
            // The next drop waits for this one, or its panorama would be overwritten by this slower one.
            if let Some(lighting) = lighting {
                lighting.await;
            }
        })
    }

    /// Adds what one file gave to the open document.
    pub(super) fn land(&mut self, file: &Read, landed: &mut Landed, cx: &mut Context<Self>) {
        let alone = landed.added == 0 || landed.changes_after == Some(self.viewport.read(cx).own_changes());
        match self.add_imported(&file.reply, file.format, &file.path, cx) {
            Ok(r) => {
                landed.added += 1;
                landed.changes_after = alone.then(|| self.viewport.read(cx).own_changes());
                landed.revision = r.or(landed.revision);
            }
            Err(e) => landed.failed.push(import_failed(&file.path, e)),
        }
    }

    pub(super) fn add_imported(
        &mut self,
        reply: &Map<String, Value>,
        format: &str,
        path: &str,
        cx: &mut Context<Self>,
    ) -> Result<Option<u64>, String> {
        let features = {
            let doc = self.viewport.read(cx).doc().ok_or_else(|| tr!("field.problem.noDocument"))?;
            import_features(reply, format, path, &crate::tools::taken_ids(doc))
        };
        if features.is_empty() {
            return Err(tr!("import.noGeometry"));
        }
        let looks = Looks::of(reply);
        self.viewport.update(cx, |v, cx| v.add_imported(features, looks, cx))
    }

    pub(super) fn start_insert(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(link) = self.transfer_link(cx) else { return };
        let opened = self.viewport.read(cx).opened();
        let pick = picker::pick_open_paths(window, &DOC_EXTS, false);
        cx.spawn_in(window, async move |this, cx| {
            let Some(path) = pick.await.into_iter().next() else { return };
            if link.path.as_deref().is_some_and(|own| same_path(&path, &own.to_string_lossy())) {
                let _ = cx.update(|_, cx| overlay::toast(cx, Toast::error(tr!("insert.intoItself"))));
                return;
            }
            let question = tr!("insert.ask", name = base_name(&path));
            let choices = vec![
                Choice::primary(tr!("insert.append")).icon("insertDocument").hint(tr!("insert.appendHint")),
                Choice::plain(tr!("insert.link")).icon("link").hint(tr!("insert.linkHint")),
                Choice::plain(tr!("common.cancel")),
            ];
            let Ok(asked) = cx.update(|window, cx| overlay::confirm(window, cx, question, choices)) else { return };
            let mode = match asked.recv().await.ok().flatten() {
                Some(0) => InsertMode::Append,
                Some(1) => InsertMode::Link,
                _ => return,
            };
            let _ = this.update_in(cx, |s, window, cx| {
                if !s.left_behind(opened, tr!("insert.cancelled"), cx) {
                    s.run_insert(path, mode, window, cx);
                }
            });
        })
        .detach();
    }

    fn run_insert(&mut self, path: String, mode: InsertMode, window: &mut Window, cx: &mut Context<Self>) {
        let Some(link) = self.transfer_link(cx) else { return };
        let (token, stop) =
            self.set_busy(tr!("insert.busy.inserting", name = base_name(&path)), link.client.clone(), window, cx);
        let opened = self.viewport.read(cx).opened();
        let arriving = self.viewport.read(cx).arriving();
        cx.spawn_in(window, async move |this, cx| {
            let _arriving = arriving;
            let (client, blob_dir, read, task) =
                (link.client.clone(), link.blob_dir.clone(), path.clone(), stop.clone());
            let baked = cx.background_spawn(async move { read_and_bake(&client, &read, &blob_dir, &task) }).await;
            let _ = this.update_in(cx, |s, w, cx| {
                s.end_busy(token, w, cx);
                let gone = stop.is_set() || s.viewport.read(cx).opened() != opened;
                let baked = baked.and_then(|b| if gone { Err(stopped()) } else { Ok(b) });
                let missing = baked.as_ref().ok().and_then(|b| incomplete(base_name(&path), &b.2));
                let added = baked.map_err(|e| insert_error_text(&e)).and_then(|(text, stat, baked)| {
                    let feature = {
                        let doc = s.viewport.read(cx).doc().ok_or_else(|| Some(tr!("field.problem.noDocument")))?;
                        let id = free_ids(crate::tools::taken_ids(doc), 1).remove(0);
                        insert_feature(&id, &Source { path: &path, text: &text, stat }, mode, &baked)
                    };
                    s.viewport
                        .update(cx, |v, cx| v.edit(move |d| append_features(d, std::slice::from_ref(&feature)), cx))
                        .map_err(Some)
                });
                match added {
                    Ok(_) => {
                        let key = if mode == InsertMode::Link { "insert.linked" } else { "insert.appended" };
                        overlay::toast(cx, Toast::info(tr!(key, name = base_name(&path))));
                        if let Some(missing) = missing {
                            overlay::toast(cx, Toast::error(missing));
                        }
                    }
                    Err(Some(why)) => overlay::toast(cx, Toast::error(why)),
                    Err(None) => overlay::toast(cx, Toast::info(tr!("insert.cancelled"))),
                }
            });
        })
        .detach();
    }

    /// Linked bodies whose file changed. `quiet` says nothing when all are current, for the check on open.
    pub(in crate::shell) fn check_links(&mut self, quiet: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.transfer.modal.is_some() {
            return;
        }
        let Some(doc) = self.viewport.read(cx).doc() else { return };
        let stale = stale_links(doc, stat_file);
        if stale_count(&stale) == 0 {
            if !quiet {
                overlay::toast(cx, Toast::info(stale_summary(&stale)));
            }
            return;
        }
        let refresh = refreshable(&stale);
        let mut choices = Vec::new();
        if !refresh.is_empty() {
            choices.push(Choice::primary(tr!("insert.refresh")).icon("sync").hint(tr!("insert.refreshHint")));
        }
        choices.push(Choice::danger(tr!("history.menu.unlink")).icon("unlink").hint(tr!("insert.unlinkHint")));
        choices.push(Choice::plain(tr!("updates.later")));
        let unlink_at = choices.len() - 2;
        let asked = overlay::confirm(window, cx, stale_summary(&stale), choices);
        let opened = self.viewport.read(cx).opened();
        cx.spawn_in(window, async move |this, cx| {
            let pick = asked.recv().await.ok().flatten();
            let _ = this.update_in(cx, |s, window, cx| match pick {
                _ if s.viewport.read(cx).opened() != opened => {}
                Some(i) if i == unlink_at => s.unlink_links(stale, cx),
                Some(0) if !refresh.is_empty() => s.refresh_links(refresh, window, cx),
                _ => {}
            });
        })
        .detach();
    }

    fn unlink_links(&mut self, stale: StaleLinks, cx: &mut Context<Self>) {
        let ids: Vec<String> = stale.changed.into_iter().chain(stale.missing).chain(stale.unknown).collect();
        let edited = self.viewport.update(cx, |v, cx| {
            v.edit(
                move |d| {
                    ids.iter().for_each(|id| unlink(d, id));
                    Ok(())
                },
                cx,
            )
        });
        if let Err(e) = edited {
            overlay::toast(cx, Toast::error(e));
        }
    }

    pub(in crate::shell) fn refresh_links(&mut self, ids: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(link) = self.transfer_link(cx) else { return };
        let Some(doc) = self.viewport.read(cx).doc() else { return };
        let targets: Vec<(String, String)> =
            ids.into_iter().filter_map(|id| Some((link_path(doc, &id)?, id))).collect();
        let (token, stop) = self.set_busy(tr!("insert.busy.refreshing"), link.client.clone(), window, cx);
        let opened = self.viewport.read(cx).opened();
        let arriving = self.viewport.read(cx).arriving();
        cx.spawn_in(window, async move |this, cx| {
            let _arriving = arriving;
            let (mut done, mut failed, mut doubtful) = (0, Vec::new(), Vec::new());
            for (path, id) in targets {
                let name = base_name(&path).to_owned();
                let (client, blob_dir, read, task) =
                    (link.client.clone(), link.blob_dir.clone(), path.clone(), stop.clone());
                let baked = cx.background_spawn(async move { read_and_bake(&client, &read, &blob_dir, &task) }).await;
                let (text, stat, baked) = match baked {
                    Ok(_) if stop.is_set() => break,
                    Ok(b) => b,
                    Err(e) if e.cancelled() => break,
                    Err(e) => {
                        failed.push((name, insert_error_text(&e).unwrap_or_default()));
                        continue;
                    }
                };
                let missing = incomplete(&name, &baked);
                let edit = move |d: &mut fundacad_client::Doc| {
                    let source = Source { path: &path, text: &text, stat };
                    refresh_link(d, &id, &source, &baked).map_err(|e| insert_error_text(&e).unwrap_or_default())
                };
                if let Some(missing) = missing {
                    doubtful.push((name, missing, edit));
                    continue;
                }
                let edited = this.update(cx, |s, cx| {
                    s.viewport.update(cx, |v, cx| (v.opened() == opened).then(|| v.edit(edit, cx)))
                });
                match edited {
                    Ok(Some(Ok(_))) => done += 1,
                    Ok(Some(Err(e))) => failed.push((name, e)),
                    Ok(None) => {
                        stop.set();
                        break;
                    }
                    Err(_) => return,
                }
            }
            let said = this.update_in(cx, |s, w, cx| {
                s.end_busy(token, w, cx);
                if stop.is_set() {
                    overlay::toast(cx, Toast::info(tr!("insert.refreshCancelled")));
                    doubtful.clear();
                }
                if done > 0 {
                    overlay::toast(cx, Toast::info(tr!("insert.refreshed", n = done)));
                }
                for (name, error) in failed {
                    overlay::toast(cx, Toast::error(tr!("insert.updateFailed", name = name, error = error)));
                }
            });
            if said.is_err() {
                return;
            }
            for (name, missing, edit) in doubtful {
                if !this.read_with(cx, |s, cx| s.viewport.read(cx).opened() == opened).unwrap_or(false) {
                    return;
                }
                let question = format!("{missing}\n{}", tr!("insert.incompleteAsk"));
                let choices = vec![
                    Choice::primary(tr!("insert.incompleteKeep")).icon("check"),
                    Choice::danger(tr!("insert.update")).icon("sync"),
                ];
                let Ok(asked) = cx.update(|w, cx| overlay::confirm(w, cx, question, choices)) else { return };
                if asked.recv().await.ok().flatten() != Some(1) {
                    continue;
                }
                let _ = this.update(cx, |s, cx| {
                    let edited =
                        s.viewport.update(cx, |v, cx| (v.opened() == opened).then(|| v.edit(edit, cx).map(|_| ())));
                    match edited {
                        Some(Ok(())) => overlay::toast(cx, Toast::info(tr!("insert.refreshed", n = 1))),
                        Some(Err(error)) => {
                            let text = tr!("insert.updateFailed", name = name, error = error);
                            overlay::toast(cx, Toast::error(text));
                        }
                        None => {}
                    }
                });
            }
        })
        .detach();
    }
}
