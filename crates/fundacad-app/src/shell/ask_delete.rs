//! Asking before a delete that takes away what later steps need.

#[cfg(test)]
#[path = "ask_delete_tests.rs"]
mod tests;

use gpui::{Context, Window};

use super::Shell;
use crate::i18n::{t, tr};
use crate::overlay::{self, Choice};
use crate::timeline::labels::{name_of, named};
use crate::timeline::{deps, in_order};

/// The most steps the question names one by one.
const NAMED: usize = 8;

/// What deleting `gone` asks, None when no step left needs any of them.
fn question(doc: &fundacad_client::Doc, gone: &[String]) -> Option<String> {
    let lost = deps::affected(doc, gone);
    if lost.is_empty() {
        return None;
    }
    let step = gone.first().map(|g| name_of(doc, g)).unwrap_or_default();
    let mut names: Vec<String> = lost.iter().map(|id| name_of(doc, id)).collect();
    if names.len() > NAMED {
        names.truncate(NAMED - 1);
        names.push(tr!("history.deleteAsk.more", n = lost.len() - names.len()));
    }
    let ask = tr!("history.deleteAsk", n = gone.len(), step = step);
    Some(format!("{ask}\n{}", tr!("history.deleteAsk.fails", n = lost.len(), steps = named(&names))))
}

impl Shell {
    /// `delete` at once when no step left needs one of the `steps`, else once the person has agreed to what it takes
    /// along.
    fn ask_delete(
        &mut self,
        steps: &[String],
        delete: impl FnOnce(&mut Shell, &mut Context<Shell>) + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let v = self.viewport.read(cx);
        let opened = v.opened();
        let Some(ask) = v.doc().and_then(|d| question(d, &in_order(d, steps))) else { return delete(self, cx) };
        let choices =
            vec![Choice::danger(t("history.deleteAsk.anyway")).icon("trash"), Choice::plain(t("common.cancel"))];
        let answer = overlay::confirm(window, cx, ask, choices);
        cx.spawn_in(window, async move |this, cx| {
            if answer.recv().await.ok().flatten() == Some(0) {
                // Another document opened meanwhile may have steps with the same ids.
                let _ = this.update(cx, |s, cx| {
                    if s.viewport.read(cx).opened() == opened {
                        delete(s, cx);
                    }
                });
            }
        })
        .detach();
    }

    pub(super) fn ask_delete_rows(&mut self, targets: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        self.ask_delete(&targets.clone(), move |s, cx| s.delete_rows(targets, cx), window, cx);
    }

    pub(super) fn ask_delete_items(
        &mut self,
        keys: Vec<String>,
        lights: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (steps, ..) = crate::items::delete_targets(&keys);
        self.ask_delete(&steps, move |s, cx| s.delete_rows_of_items(keys, lights, cx), window, cx);
    }
}
