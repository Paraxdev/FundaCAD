//! FundaCAD 1's takeDroppedFiles and placeImport: what a drop or a later launch hands the window, once its plan is
//! made. The document opens first, the imports land in what is then open, and the panorama lights it.

use std::path::PathBuf;

use gpui::*;
use serde_json::Value;

use super::import::ImportInto;
use super::Shell;
use crate::files::drop::{self, Goes, Light, Plan, Says};
use crate::i18n::{t, tr};
use crate::overlay::{self, Choice, Toast};
use crate::viewport::Viewport;

/// The shell that takes the files handed to the window.
pub(super) struct DropTarget(pub(super) WeakEntity<Shell>);

impl Global for DropTarget {}

pub fn take_drop(plan: Plan, note: Option<String>, window: &mut Window, cx: &mut App) {
    let Some(shell) = cx.try_global::<DropTarget>().and_then(|d| d.0.upgrade()) else { return };
    shell.update(cx, |s, cx| s.take_drop(plan, note, window, cx));
}

/// Imports `path` into a new document, which takes the open one's place once the file is read.
pub fn import_as_new(path: PathBuf, window: &mut Window, cx: &mut App) {
    let Some(shell) = cx.try_global::<DropTarget>().and_then(|d| d.0.upgrade()) else { return };
    let paths = vec![path.to_string_lossy().into_owned()];
    shell.update(cx, |s, cx| s.import_paths(paths, ImportInto::New { light: None }, window, cx).detach());
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeImport {
    /// Into the open document, with no question.
    Here,
    Ask,
}

/// Parts dropped over Home may be meant for a new document, unless the one behind it is the blank first one.
pub fn home_import(home_shown: bool, opens_one: bool, imports: usize, blank: bool) -> HomeImport {
    if home_shown && !opens_one && imports > 0 && !blank {
        HomeImport::Ask
    } else {
        HomeImport::Here
    }
}

impl Shell {
    /// What dropping the files over the window will do, None while there are none.
    pub(in crate::shell) fn drop_says(&self, cx: &App) -> Option<Says> {
        let paths = drop::dragged(cx)?;
        let waits = self.transfer.modal.is_some() || self.transfer.dropping > 0;
        Some(drop::says(paths, waits, self.has_document(cx), |plan| self.imports_go(plan, cx)))
    }

    /// False beside a mesh opened only to look at.
    fn has_document(&self, cx: &App) -> bool {
        self.viewport.read(cx).session_link(self.bench.files.read(cx).path()).is_some()
    }

    fn imports_go(&self, plan: &Plan, cx: &App) -> Goes {
        if let Some(doc) = &plan.open {
            return Goes::Into(crate::files::shown_name(Some(doc)).to_string());
        }
        let f = self.bench.files.read(cx);
        let v = self.viewport.read(cx);
        if !self.has_document(cx) {
            return Goes::New;
        }
        let no_steps = |d: &fundacad_client::Doc| d.get("features").and_then(Value::as_array).is_none_or(Vec::is_empty);
        let blank = f.path().is_none() && !f.dirty() && v.doc().is_none_or(no_steps);
        match home_import(crate::home::is_shown(cx), false, plan.imports.len(), blank) {
            HomeImport::Ask => Goes::Ask,
            HomeImport::Here => Goes::Into(f.name().to_string()),
        }
    }

    pub(super) fn take_drop(&mut self, plan: Plan, note: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if self.transfer.modal.is_some() || self.transfer.dropping > 0 {
            overlay::toast(cx, Toast::info(t("files.drop.queued")));
        }
        self.transfer.dropping += 1;
        let before = self.transfer.drops.take();
        self.transfer.drops = Some(cx.spawn_in(window, async move |this, cx| {
            if let Some(before) = before {
                before.await;
            }
            land_drop(&this, plan, note, cx).await;
            let _ = this.update(cx, |s, _| s.transfer.dropping -= 1);
        }));
    }
}

/// Returns once everything the drop brought is in.
async fn land_drop(this: &WeakEntity<Shell>, plan: Plan, note: Option<String>, cx: &mut AsyncWindowContext) {
    while this.read_with(cx, |s, _| s.transfer.modal.is_some()).unwrap_or(false) {
        cx.background_executor().timer(std::time::Duration::from_millis(250)).await;
    }
    let Ok((files, viewport)) = this.read_with(cx, |s, _| (s.bench.files.clone(), s.viewport.clone())) else {
        return;
    };
    if let Some(doc) = plan.open.clone() {
        // Cancelled or unreadable drops the rest too: the imports were meant for that document.
        if !crate::files::open_guarded(&files, doc, cx).await {
            return;
        }
    }
    let imports: Vec<String> = plan.imports.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    let mut into = if imports.is_empty() {
        ImportInto::Open
    } else {
        match this.read_with(cx, |s, cx| s.imports_go(&plan, cx)) {
            Ok(Goes::Into(_)) => ImportInto::Open,
            Ok(Goes::Ask) => match ask_where(&files, &viewport, &plan.imports, cx).await {
                Some(answer) => answer,
                None => return,
            },
            Ok(Goes::New) if crate::files::may_start_new(&files, cx).await => ImportInto::New { light: None },
            _ => return,
        }
    };
    let landing = cx.update(|window, cx| {
        let Some(shell) = this.upgrade() else { return Vec::new() };
        let mut landing = Vec::new();
        let light = drop::light(&plan, shell.read(cx).has_document(cx));
        let env = match light {
            Some(Light::With(env)) => Some(env),
            Some(Light::NeedsDocument) => {
                overlay::toast(cx, Toast::error(t("files.openDocumentFirst")));
                None
            }
            None => None,
        };
        if let ImportInto::New { light } = &mut into {
            *light = env;
        } else {
            if !imports.is_empty() || env.is_some() {
                crate::home::set(cx, false);
            }
            if let Some(env) = env {
                landing.push(super::super::render_dock::custom_env::use_file(&viewport, env, cx));
            }
        }
        if !imports.is_empty() {
            landing.push(shell.update(cx, |s, cx| s.import_paths(imports, into, window, cx)));
        }
        if let Some(note) = note {
            overlay::toast(cx, Toast::warning(note));
        }
        landing
    });
    for task in landing.unwrap_or_default() {
        task.await;
    }
    for path in plan.materials {
        let read = this.update(cx, |s, cx| {
            if s.has_document(cx) {
                crate::home::set(cx, false);
                return Some(super::super::render_dock::import_materials(&s.viewport, path, cx));
            }
            overlay::toast(cx, Toast::error(t("files.openDocumentFirst")));
            None
        });
        let Ok(Some(read)) = read else { return };
        read.await;
    }
}

/// FundaCAD 1's importFromHome question, None when the imports may not go ahead.
async fn ask_where(
    files: &Entity<crate::files::Files>,
    viewport: &Entity<Viewport>,
    imports: &[PathBuf],
    cx: &mut AsyncWindowContext,
) -> Option<ImportInto> {
    let first =
        imports.first().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let Ok((asked, opened)) = cx.update(|window, cx| {
        let doc = files.read(cx).name().to_string();
        let question = tr!("document.import.ask", first = &first, more = imports.len() - 1, doc = &doc);
        let choices = vec![
            Choice::primary(tr!("document.import.addTo", doc = &doc)).icon("insertDocument"),
            Choice::plain(t("document.import.newDocument")).icon("plus"),
            Choice::plain(t("common.cancel")),
        ];
        (overlay::confirm(window, cx, question, choices), viewport.read(cx).opened())
    }) else {
        return None;
    };
    match asked.recv().await.ok().flatten() {
        Some(0) => {
            let same = cx.update(|_, cx| {
                let same = viewport.read(cx).opened() == opened;
                if !same {
                    overlay::toast(cx, Toast::info(t("import.stopped")));
                }
                same
            });
            same.unwrap_or(false).then_some(ImportInto::Open)
        }
        Some(1) => crate::files::may_start_new(files, cx).await.then_some(ImportInto::New { light: None }),
        _ => None,
    }
}
