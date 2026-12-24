//! Import, export and insert: the File commands, the dialogs they ask through, and the requests they send off the UI
//! thread. The decisions are fundacad_client::transfer's.

mod busy;
mod dropped;
mod export;
mod export_rows;
mod export_view;
mod import;
pub(super) mod logic;
mod picker;

#[cfg(test)]
mod busy_tests;
#[cfg(test)]
#[path = "dialog_tests.rs"]
mod dialog_tests;
#[cfg(test)]
mod dropped_tests;
#[cfg(test)]
mod export_view_tests;
#[cfg(test)]
mod logic_tests;
#[cfg(test)]
mod picker_tests;
#[cfg(test)]
mod prefs_tests;

use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fundacad_client::transfer::export::ExportSettings;
use fundacad_client::transfer::import::{as_import_unit, SPEC_UNIT};
use fundacad_client::Client;
use gpui::*;

use super::modal::{self, button, note};
use super::Shell;
use crate::commands::{register, Group};
use crate::engine::Link;
use crate::i18n::{tr, Label};
use crate::overlay::{self, Toast};
use crate::settings;
use crate::theme::Theme;
use busy::Stop;
pub use dropped::{import_as_new, take_drop};

/// What the transfer dialogs remember between uses.
#[derive(Clone, Debug, PartialEq)]
pub struct TransferPrefs {
    pub export: ExportSettings,
    /// Where the last export went, the next save dialog opens there.
    pub export_dir: Option<String>,
    pub import_unit: &'static str,
}

const EXPORT_KEY: &str = "exportSettings";
const EXPORT_DIR_KEY: &str = "lastExportFolder";
const IMPORT_UNIT_KEY: &str = "lastImportUnit";

impl TransferPrefs {
    /// What the settings hold, anything unreadable at its default.
    pub fn from_stored(export: Option<&str>, export_dir: Option<String>, import_unit: Option<&str>) -> Self {
        Self {
            export: ExportSettings::parse(export),
            export_dir: export_dir.filter(|d| !d.trim().is_empty()),
            import_unit: import_unit.and_then(as_import_unit).unwrap_or(SPEC_UNIT),
        }
    }

    fn load() -> Self {
        let export: Option<String> = settings::read(EXPORT_KEY);
        let unit: Option<String> = settings::read(IMPORT_UNIT_KEY);
        Self::from_stored(export.as_deref(), settings::read(EXPORT_DIR_KEY), unit.as_deref())
    }

    fn save_changes(&self, before: &Self) {
        if self.export != before.export {
            settings::write(EXPORT_KEY, &self.export.to_json());
        }
        if self.export_dir != before.export_dir {
            settings::write(EXPORT_DIR_KEY, &self.export_dir);
        }
        if self.import_unit != before.import_unit {
            settings::write(IMPORT_UNIT_KEY, &self.import_unit);
        }
    }
}

/// The remembered values, read from the settings on first use. A change made through the guard is saved when it drops.
pub struct PrefsGuard {
    held: MutexGuard<'static, TransferPrefs>,
    before: TransferPrefs,
}

impl Deref for PrefsGuard {
    type Target = TransferPrefs;
    fn deref(&self) -> &TransferPrefs {
        &self.held
    }
}

impl DerefMut for PrefsGuard {
    fn deref_mut(&mut self) -> &mut TransferPrefs {
        &mut self.held
    }
}

impl Drop for PrefsGuard {
    fn drop(&mut self) {
        self.held.save_changes(&self.before);
    }
}

pub fn prefs() -> PrefsGuard {
    #[cfg(not(test))]
    static PREFS: std::sync::LazyLock<Mutex<TransferPrefs>> =
        std::sync::LazyLock::new(|| Mutex::new(TransferPrefs::load()));
    #[cfg(not(test))]
    let prefs: &'static Mutex<TransferPrefs> = &PREFS;
    // The settings store is per thread under test, so these are too.
    #[cfg(test)]
    thread_local!(static PREFS: &'static Mutex<TransferPrefs> = Box::leak(Box::new(Mutex::new(TransferPrefs::load()))));
    #[cfg(test)]
    let prefs: &'static Mutex<TransferPrefs> = PREFS.with(|p| *p);
    let held = prefs.lock().unwrap_or_else(PoisonError::into_inner);
    let before = held.clone();
    PrefsGuard { held, before }
}

/// What the overlay's question cannot hold: the export form and the busy dialog with its Cancel.
enum Modal {
    Export(Box<export::ExportDialog>),
    /// `stage` is what the rebuild after an import is doing and its percent, as FundaCAD 1's busyLine.
    Busy {
        label: String,
        stage: Option<(String, Option<u8>)>,
        client: Arc<Client>,
        cancelling: bool,
        stop: Stop,
        token: u64,
    },
}

pub struct Transfer {
    modal: Option<Modal>,
    focus: FocusHandle,
    tokens: busy::Tokens,
    /// The newest drop, which holds the ones before it so they land in order.
    drops: Option<Task<()>>,
    dropping: usize,
}

impl Transfer {
    pub fn new(cx: &mut App) -> Self {
        Self { modal: None, focus: cx.focus_handle(), tokens: busy::Tokens::default(), drops: None, dropping: 0 }
    }

    /// Closes the Export dialog, whose list is of the last document's bodies. A task under way keeps its own.
    pub(super) fn forget(&mut self) -> bool {
        let export = matches!(self.modal, Some(Modal::Export(_)));
        if export {
            self.modal = None;
        }
        export
    }

    #[cfg(test)]
    pub(super) fn is_busy(&self) -> bool {
        matches!(self.modal, Some(Modal::Busy { .. }))
    }
}

type Start = fn(&mut Shell, &mut Window, &mut Context<Shell>);

/// The File commands that go through the shell.
pub fn install(shell: WeakEntity<Shell>, cx: &mut App) {
    cx.set_global(dropped::DropTarget(shell.clone()));
    let commands: [(&'static str, Label, Start); 4] = [
        ("import", Label::Key("feature.import"), Shell::start_import),
        ("insert-document", Label::Key("tool.insertDocument"), Shell::start_insert),
        ("export", Label::Command("command.export"), Shell::open_export),
        ("check-links", Label::Key("insert.checkLinks"), |s, w, cx| s.check_links(false, w, cx)),
    ];
    for (id, label, start) in commands {
        let shell = shell.clone();
        register(cx, id, label, Group::File, move |w, cx| {
            let _ = shell.update(cx, |s, cx| start(s, w, cx));
        });
    }
}

impl Shell {
    /// The open dialog, over everything but the overlay.
    pub(super) fn transfer_modal(&mut self, t: &Theme, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let close = {
            let this = cx.entity().downgrade();
            move |window: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |s, cx| s.close_modal(window, cx));
            }
        };
        let (title, body, buttons): (SharedString, AnyElement, Vec<AnyElement>) = match self.transfer.modal.as_ref()? {
            Modal::Export(d) => {
                let (body, buttons) = self.export_view(d, t, window, cx);
                let title = tr!("export.title");
                let card = modal::modal_wide(t, export_view::WIDTH, &self.transfer.focus, title, body, buttons, close);
                return Some(card.on_key_down(cx.listener(Self::modal_key)));
            }
            Modal::Busy { label, stage, cancelling, .. } => {
                let body = match stage {
                    Some((what, Some(pct))) if !*cancelling => div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(note(t, format!("{what} {pct}%")))
                        .child(busy_bar(t, *pct)),
                    Some((what, None)) if !*cancelling => note(t, what.clone()),
                    _ => note(t, tr!(if *cancelling { "files.busy.cancelling" } else { "files.busy.working" })),
                };
                let cancel = button(t, "busy-cancel", tr!("common.cancel"), false, true)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| this.close_modal(window, cx)));
                (label.clone().into(), body.into_any_element(), vec![cancel.into_any_element()])
            }
        };
        let card = modal::modal(t, &self.transfer.focus, title, body, buttons, close);
        Some(card.on_key_down(cx.listener(Self::modal_key)))
    }

    /// Enter runs Export from anywhere in the dialog, its text fields included. Tab stays inside it.
    fn modal_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        if k.key == "tab" && self.export_dialog().is_some() && !(k.modifiers.control || k.modifiers.alt) {
            cx.stop_propagation();
            if k.modifiers.shift {
                window.focus_prev(cx);
            } else {
                window.focus_next(cx);
            }
            if !self.transfer.focus.contains_focused(window, cx) {
                window.focus(&self.transfer.focus, cx);
            }
            return;
        }
        let ready = matches!(&self.transfer.modal, Some(Modal::Export(d)) if d.ready());
        if ready && k.key == "enter" && !k.modifiers.modified() && !e.is_held {
            cx.stop_propagation();
            self.run_export(window, cx);
        }
    }

    fn open_modal(&mut self, m: Modal, window: &mut Window, cx: &mut Context<Self>) {
        self.transfer.modal = Some(m);
        window.focus(&self.transfer.focus, cx);
        cx.notify();
    }

    /// Escape or Cancel. While a request runs it asks the engine to stop, the reply then closes the dialog.
    fn close_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Modal::Busy { client, cancelling, stop, .. }) = &mut self.transfer.modal {
            stop.set();
            client.cancel_requests();
            *cancelling = true;
        } else {
            self.transfer.modal = None;
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    pub(super) fn importing(&self) -> bool {
        matches!(self.transfer.modal, Some(Modal::Busy { .. }))
    }

    /// Opens the busy dialog, the task keeps its token to end it and the stop to see Cancel.
    fn set_busy(
        &mut self,
        label: impl Into<String>,
        client: Arc<Client>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> (u64, Stop) {
        let (token, stop) = (self.transfer.tokens.next(), Stop::default());
        let busy =
            Modal::Busy { label: label.into(), stage: None, client, cancelling: false, stop: stop.clone(), token };
        self.open_modal(busy, window, cx);
        (token, stop)
    }

    fn busy_stage(&mut self, token: u64, now: Option<(String, Option<u8>)>, cx: &mut Context<Self>) {
        if let Some(Modal::Busy { token: open, stage, .. }) = &mut self.transfer.modal {
            if *open == token && *stage != now {
                *stage = now;
                cx.notify();
            }
        }
    }

    fn end_busy(&mut self, token: u64, window: &mut Window, cx: &mut Context<Self>) {
        let open = match &self.transfer.modal {
            Some(Modal::Busy { token, .. }) => Some(*token),
            _ => None,
        };
        if busy::ends(open, token) {
            self.transfer.modal = None;
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Whether an import has no document to land in, as with a mesh opened only to look at.
    fn nothing_to_import_into(&self, cx: &App) -> bool {
        let path = self.bench.files.read(cx).path();
        self.transfer.modal.is_none() && self.viewport.read(cx).session_link(path).is_none()
    }

    /// Nothing starts while a dialog is open, a toast says so.
    fn transfer_free(&self, cx: &mut Context<Self>) -> bool {
        let free = self.transfer.modal.is_none();
        if !free {
            overlay::toast(cx, Toast::warning(tr!("files.drop.busy")));
        }
        free
    }

    /// The open document's engine link, or a toast saying there is none.
    fn transfer_link(&mut self, cx: &mut Context<Self>) -> Option<Link> {
        if !self.transfer_free(cx) {
            return None;
        }
        let path = self.bench.files.read(cx).path().map(std::path::Path::to_path_buf);
        let link = self.viewport.read(cx).session_link(path.as_deref());
        if link.is_none() {
            overlay::toast(cx, Toast::error(tr!("files.openDocumentFirst")));
        }
        link
    }
}

/// FundaCAD 1's .busy-bar: a 3px pill on the line colour, filled with the accent up to `pct`.
pub(super) fn busy_bar(t: &Theme, pct: u8) -> Div {
    let fill = div().h_full().rounded_full().bg(t.accent).w(relative(f32::from(pct.min(100)) / 100.0));
    div().w_full().h(px(3.0)).rounded_full().overflow_hidden().bg(t.line).child(fill)
}
