//! The study saved to the document's `stress` key as it is edited, as FundaCAD 1's panels.ts `persist` does, and on
//! close. Edits close together are one save and one undo step, so typing a number is not a rebuild per key.

use std::time::Duration;

use gpui::Context;

use super::StressPanel;

const SAVE_AFTER: Duration = Duration::from_millis(400);

impl StressPanel {
    /// Through a drag of a spot's rim or a force's arrow the study waits, to be saved once as the drag ends.
    pub(super) fn schedule_save(&mut self, cx: &mut Context<Self>) {
        self.dirty = true;
        if self.rim.is_some() || self.arrow.is_some() {
            self.save_task = None;
            return;
        }
        self.save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;
            let _ = this.update(cx, |p, cx| p.save_now(false, cx));
        }));
    }

    /// Writes the setup when it was edited since it was read or saved, or with `force` whenever it differs from the
    /// document's. A setup read from another document than the open one is never written.
    pub(super) fn save_now(&mut self, force: bool, cx: &mut Context<Self>) {
        self.save_task = None;
        if !(self.dirty || force) || self.viewport.read(cx).opened() != self.opened {
            return;
        }
        let Some(study) = self.setup.as_ref().map(|s| s.to_study()) else { return };
        self.dirty = false;
        if self.loaded.as_ref() == Some(&study) {
            return;
        }
        let saved = study.clone();
        let edited = self.viewport.update(cx, |v, cx| {
            v.edit_step(
                Some("stress".into()),
                Some(crate::i18n::t("stress.undo.setup")),
                move |d| {
                    d.insert("stress".into(), saved.clone());
                    Ok(())
                },
                cx,
            )
        });
        match edited {
            Ok(_) => self.loaded = Some(study),
            Err(e) => {
                self.dirty = true;
                self.save_refused = self.viewport.read(cx).edits_held();
                log::warn!("stress: the study was not saved: {e}");
            }
        }
    }
}
