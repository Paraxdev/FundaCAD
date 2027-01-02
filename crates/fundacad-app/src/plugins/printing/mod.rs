//! FundaCAD.Printing: the printers on the local network, sending a sliced job to one, and its progress in a pill above
//! the status line. The Moonraker calls are in `client` and `net`, as printerClient.ts and the native localnet.rs were
//! in FundaCAD 1.

mod camera;
pub(super) mod client;
mod mapping;
pub(super) mod net;
pub(super) mod presets;
pub(crate) mod project;
pub(super) mod slicer;

#[cfg(test)]
#[path = "list_layout_tests.rs"]
mod list_layout_tests;
#[cfg(test)]
#[path = "package_tests.rs"]
mod package_tests;
#[cfg(test)]
#[path = "send_tests.rs"]
mod send_tests;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::InputState;

use super::Native;
use crate::commands::Group;
use crate::files::dialog::file_dialog;
use crate::i18n::{self, tr};
use crate::motion::{hover_wash, Wash};
use crate::overlay::{self, Toast};
use crate::shell::modal::{action, button, choice, danger, modal, note, row};
use crate::theme::{
    ActiveTheme as _, Theme, FS_MICRO, FS_SMALL, R_LG, R_MD, R_PILL, S_0, S_1, S_2, S_3, S_4, S_5, W_SEMIBOLD,
};
use crate::ui::controls::CHECK_R;
use crate::ui::{icon_button, solid_card, text, Checkbox, Choice, Control as _, Segmented, Select};
use crate::viewport::Viewport;
use client::{LogicalSlot, PrinterConfig, PrinterError, PrinterKind, StartOpts, ToolheadFilament};
use mapping::Mapping;
use net::Link;

pub const ID: &str = "FundaCAD.Printing";

pub const NATIVE: Native = Native {
    manifest: include_str!("../../../../../plugins/FundaCAD.Printing/manifest.json"),
    install,
    settings: None,
    reset: None,
};

/// FundaCAD 1's `fundacad.activePrinter`.
pub const ACTIVE_KEY: &str = "activePrinter";
const POLL: Duration = Duration::from_secs(2);
const MAX_POLL_FAILS: u32 = 3;

enum Dialog {
    List,
    Edit(Edit),
    Send(Box<SendJob>),
    Slicer(SlicerSend),
}

/// The Send to slicer dialog.
#[derive(Clone)]
struct SlicerSend {
    installs: Vec<slicer::Install>,
    /// Index into `installs`.
    pick: Option<usize>,
    prefs: slicer::Prefs,
    hidden: usize,
}

/// The last send to a slicer, which Update in slicer repeats without the dialog.
#[derive(Clone)]
struct LastSend {
    /// The engine session the send was made from, so another document opens the dialog instead.
    blob_dir: PathBuf,
    install: slicer::Install,
    prefs: slicer::Prefs,
    name: String,
}

#[derive(Clone)]
struct Edit {
    /// None while adding one.
    id: Option<String>,
    kind: PrinterKind,
    error: Option<String>,
    test: Option<Result<String, String>>,
    testing: bool,
}

struct SendJob {
    /// Which Send to Printer opened it, so a toolhead read for an older one is dropped.
    run: u64,
    printer: PrinterConfig,
    file: String,
    bytes: Vec<u8>,
    /// None while the printer is asked what it has loaded.
    toolheads: Option<Vec<ToolheadFilament>>,
    mapping: Mapping,
    opts: StartOpts,
    sending: bool,
}

impl SendJob {
    fn new(printer: PrinterConfig, file: String, bytes: Vec<u8>, slots: Vec<LogicalSlot>) -> SendJob {
        let plain = printer.kind == PrinterKind::Moonraker;
        SendJob {
            run: 0,
            printer,
            file,
            bytes,
            toolheads: plain.then(Vec::new),
            mapping: Mapping::new(slots, &[]),
            opts: StartOpts::default(),
            sending: false,
        }
    }

    fn loaded(&mut self, heads: Vec<ToolheadFilament>) {
        let slots = self.mapping.rows.drain(..).map(|(s, _)| s).collect();
        self.mapping = Mapping::new(slots, &heads);
        self.toolheads = Some(heads);
    }
}

/// The printer's toolheads land on the Send dialog of run `run`, or why the dialog closes. Anything else on screen,
/// a newer Send among them, is left alone.
fn land_heads(
    dialog: &mut Option<Dialog>,
    run: u64,
    heads: Result<Vec<ToolheadFilament>, PrinterError>,
) -> Option<PrinterError> {
    let Some(Dialog::Send(job)) = dialog else { return None };
    if job.run != run {
        return None;
    }
    match heads {
        Ok(h) => {
            job.loaded(h);
            None
        }
        Err(e) => {
            *dialog = None;
            Some(e)
        }
    }
}

/// The camera panel, open on one printer.
struct CameraView {
    printer: PrinterConfig,
    frame: Option<Arc<RenderImage>>,
    /// Why the last run ended, with a Retry beside it.
    offline: Option<String>,
}

pub struct Printing {
    viewport: WeakEntity<Viewport>,
    dir: Option<PathBuf>,
    printers: Vec<PrinterConfig>,
    /// Why the list on disk could not be read, shown instead of it.
    broken: Option<String>,
    active: String,
    dialog: Option<Dialog>,
    pill: Option<String>,
    /// Bumped by each new monitor, so an older one stops.
    monitor: u64,
    /// Bumped by each Send to Printer dialog.
    sends: u64,
    camera: camera::Poller,
    cam: Option<CameraView>,
    /// An export for the slicer is under way.
    slicing: bool,
    slicers: slicer::Sessions,
    last_send: Option<LastSend>,
    focus: FocusHandle,
    cam_focus: FocusHandle,
    name: Entity<InputState>,
    host: Entity<InputState>,
    port: Entity<InputState>,
    webcam_port: Entity<InputState>,
    file_name: Entity<InputState>,
}

fn install(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut App) -> AnyView {
    let active: String = crate::settings::get(cx, ACTIVE_KEY).unwrap_or_else(|| "u1".into());
    let view = cx.new(|cx| {
        let mut input = |cx: &mut Context<Printing>, hint: Option<String>| {
            cx.new(|cx| {
                let s = InputState::new(window, cx);
                match hint {
                    Some(h) => s.placeholder(h),
                    None => s,
                }
            })
        };
        let mut p = Printing {
            viewport: viewport.downgrade(),
            dir: crate::settings::config_dir().map(|d| client::data_dir(&d)),
            printers: Vec::new(),
            broken: None,
            active,
            dialog: None,
            pill: None,
            monitor: 0,
            sends: 0,
            camera: camera::Poller::default(),
            cam: None,
            slicing: false,
            slicers: slicer::Sessions::default(),
            last_send: None,
            focus: cx.focus_handle(),
            cam_focus: cx.focus_handle(),
            name: input(cx, None),
            host: input(cx, Some(i18n::t("printing.edit.hostHint"))),
            port: input(cx, None),
            webcam_port: input(cx, None),
            file_name: input(cx, None),
        };
        if std::env::var("FUNDA_PANEL").is_ok_and(|v| v == "print-status") {
            p.pill = client::status_line(&client::PrintStatus {
                state: "printing".into(),
                filename: "bracket.gcode".into(),
                progress: 0.42,
                print_duration: 0.,
                total_duration: 0.,
            });
        }
        p
    });
    let v = view.clone();
    super::command(cx, ID, "send-to-printer", "printing.command.send", Group::File, move |window, cx| {
        v.update(cx, |p, cx| p.start_send(window, cx))
    });
    let v = view.clone();
    super::command(cx, ID, "open-in-slicer", "printing.command.slicer", Group::File, move |window, cx| {
        v.update(cx, |p, cx| p.open_slicer_dialog(window, cx))
    });
    let v = view.clone();
    super::command(cx, ID, "update-in-slicer", "printing.command.resend", Group::File, move |window, cx| {
        v.update(cx, |p, cx| p.resend(window, cx))
    });
    let v = view.clone();
    super::command(cx, ID, "printer-camera", "printing.command.camera", Group::File, move |window, cx| {
        v.update(cx, |p, cx| p.show_camera(window, cx))
    });
    let v = view.clone();
    super::command(cx, ID, "printers", "printing.command.printers", Group::File, move |window, cx| {
        v.update(cx, |p, cx| {
            p.reload();
            p.open(Dialog::List, window, cx);
        })
    });
    // FUNDA_PANEL opens a part at start, for captures.
    let panel = std::env::var("FUNDA_PANEL").unwrap_or_default();
    if panel == "print-slicer" {
        let v = view.clone();
        window.defer(cx, move |window, cx| v.update(cx, |p, cx| p.open_slicer_dialog(window, cx)));
    }
    if panel == "print-map" {
        let v = view.clone();
        window.defer(cx, move |window, cx| v.update(cx, |p, cx| p.demo_send(window, cx)));
    }
    if matches!(panel.as_str(), "printers" | "printer-edit" | "printer-camera") {
        let v = view.clone();
        window.defer(cx, move |window, cx| {
            v.update(cx, |p, cx| {
                p.reload();
                match panel.as_str() {
                    "printers" => p.open(Dialog::List, window, cx),
                    "printer-camera" => p.show_camera(window, cx),
                    _ => p.open_edit(p.printers.first().map(|f| f.id.clone()), window, cx),
                }
            })
        });
    }
    view.into()
}

fn fail_toast(cx: &mut App, line: String) {
    log::warn!("printing: {line}");
    overlay::toast(cx, Toast::error(line));
}

fn port_of(state: &Entity<InputState>, field: &str, cx: &App) -> Result<u16, String> {
    let text = state.read(cx).value().trim().to_string();
    text.parse::<u16>().ok().filter(|p| *p > 0).ok_or_else(|| tr!("printing.edit.badPort", field = field))
}

impl Printing {
    /// The list from disk, the example written first on a fresh install.
    fn reload(&mut self) -> Option<PrinterError> {
        let Some(dir) = &self.dir else {
            return Some(client::fail(client::Code::Config, "the system names no settings folder"));
        };
        match client::load(dir) {
            Ok(list) => {
                self.printers = list;
                self.broken = None;
                None
            }
            Err(e) => {
                log::warn!("printing: {}", e.message);
                self.printers.clear();
                self.broken = Some(client::reach_failure(&e));
                Some(e)
            }
        }
    }

    fn store(
        &mut self,
        change: impl FnOnce(&mut Vec<PrinterConfig>) -> Result<(), PrinterError>,
    ) -> Result<(), PrinterError> {
        let dir = self.dir.as_ref().ok_or_else(|| client::fail(client::Code::Config, "no settings folder"))?;
        self.printers = client::edit(dir, change)?;
        Ok(())
    }

    fn set_active(&mut self, id: String, cx: &mut Context<Self>) {
        crate::settings::set(cx, ACTIVE_KEY, &id);
        if self.cam.as_ref().is_some_and(|c| c.printer.id != id) {
            match self.printers.iter().find(|p| p.id == id).cloned() {
                Some(next) => self.camera_on(next, cx),
                None => self.close_camera(cx),
            }
        }
        self.active = id;
        cx.notify();
    }

    /// main.ts showCamera: the panel on the active printer, polling until it closes.
    fn show_camera(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = self.reload() {
            return fail_toast(cx, client::reach_failure(&e));
        }
        let printer = match client::resolve(&self.printers, &self.active) {
            Ok(p) => p.clone(),
            Err(e) => return fail_toast(cx, client::reach_failure(&e)),
        };
        self.camera_on(printer, cx);
        window.focus(&self.cam_focus, cx);
    }

    fn camera_on(&mut self, printer: PrinterConfig, cx: &mut Context<Self>) {
        let old = self.cam.take().and_then(|c| c.frame);
        self.drop_frame(old, cx);
        self.cam = Some(CameraView { printer, frame: None, offline: None });
        self.poll_camera(cx);
    }

    fn poll_camera(&mut self, cx: &mut Context<Self>) {
        let Some(view) = &mut self.cam else { return };
        view.offline = None;
        let cfg = view.printer.clone();
        let run = self.camera.start(&cfg.id);
        cx.notify();
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(camera::EVERY).await;
            let live = this.update(cx, |p, cx| p.camera_live(run, cx).then(|| p.camera.probe()));
            let Some(probe) = live.ok().flatten() else { return };
            let c = cfg.clone();
            let got = cx.background_spawn(async move { camera::grab(Link::LOCAL, &c, probe) }).await;
            if !this.update(cx, |p, cx| p.camera_frame(run, got, cx)).unwrap_or(false) {
                return;
            }
        })
        .detach();
    }

    fn camera_live(&mut self, run: u64, cx: &mut Context<Self>) -> bool {
        if !super::enabled(cx, ID) {
            self.close_camera(cx);
            return false;
        }
        self.camera.live(run)
    }

    /// Whether run `run` goes on after this snapshot.
    fn camera_frame(&mut self, run: u64, got: Result<Arc<RenderImage>, String>, cx: &mut Context<Self>) -> bool {
        let step = self.camera.record(run, got.as_ref().map(|_| ()).map_err(String::as_str));
        let Some(view) = &mut self.cam else { return false };
        match step {
            camera::Step::Stale => false,
            camera::Step::Wait => true,
            camera::Step::Frame => {
                let old = std::mem::replace(&mut view.frame, got.ok());
                view.offline = None;
                self.drop_frame(old, cx);
                cx.notify();
                true
            }
            camera::Step::Offline(why) => {
                log::warn!("printing: printer camera {}: {why}", camera::url(&view.printer));
                view.offline = Some(why);
                cx.notify();
                false
            }
        }
    }

    fn close_camera(&mut self, cx: &mut Context<Self>) {
        self.camera.stop();
        let old = self.cam.take().and_then(|c| c.frame);
        self.drop_frame(old, cx);
        cx.notify();
    }

    /// A frame's texture stays in the atlas until it is dropped. Note: drop_image skips a window that is mid update,
    /// as it is under a click or key handler, so the drop waits until every window is back.
    fn drop_frame(&self, frame: Option<Arc<RenderImage>>, cx: &mut Context<Self>) {
        if let Some(f) = frame {
            cx.defer(move |cx| cx.drop_image(f, None));
        }
    }

    fn open(&mut self, d: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        self.dialog = Some(d);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        cx.notify();
    }

    fn open_edit(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let existing = id.as_ref().and_then(|id| self.printers.iter().find(|p| &p.id == id)).cloned();
        let fresh = || PrinterConfig {
            id: String::new(),
            name: tr!("printing.edit.newName", n = &(self.printers.len() + 1).to_string()),
            host: String::new(),
            port: 7125,
            kind: PrinterKind::MoonrakerU1,
            webcam_port: 80,
        };
        let cfg = existing.unwrap_or_else(fresh);
        let fill = [
            (&self.name, cfg.name.clone()),
            (&self.host, cfg.host.clone()),
            (&self.port, cfg.port.to_string()),
            (&self.webcam_port, cfg.webcam_port.to_string()),
        ];
        for (state, value) in fill {
            state.update(cx, |s, cx| s.set_value(value, window, cx));
        }
        let edit = Edit { id, kind: cfg.kind, error: None, test: None, testing: false };
        self.open(Dialog::Edit(edit), window, cx);
    }

    /// The printer the edit dialog's fields describe.
    fn edited(&self, cx: &App) -> Result<PrinterConfig, String> {
        let Some(Dialog::Edit(e)) = &self.dialog else { return Err(String::new()) };
        let host = self.host.read(cx).value().trim().to_string();
        if !client::valid_host(&host) {
            return Err(tr!("printing.edit.hostHint"));
        }
        Ok(PrinterConfig {
            id: e.id.clone().unwrap_or_else(|| client::fresh_id(&self.printers)),
            name: self.name.read(cx).value().trim().to_string(),
            host,
            port: port_of(&self.port, &i18n::t("printing.edit.port"), cx)?,
            kind: e.kind,
            webcam_port: port_of(&self.webcam_port, &i18n::t("printing.edit.webcamPort"), cx)?,
        })
    }

    fn save_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let saved = self.edited(cx).and_then(|cfg| self.store(|list| client::upsert(list, cfg)).map_err(|e| e.message));
        match saved {
            Ok(()) => {
                if !self.printers.iter().any(|p| p.id == self.active) {
                    if let Some(first) = self.printers.first().map(|p| p.id.clone()) {
                        self.set_active(first, cx);
                    }
                }
                self.open(Dialog::List, window, cx);
            }
            Err(why) => {
                if let Some(Dialog::Edit(e)) = &mut self.dialog {
                    log::warn!("printing: the printer was not saved: {why}");
                    e.error = Some(why);
                }
                cx.notify();
            }
        }
    }

    fn test_edit(&mut self, cx: &mut Context<Self>) {
        let cfg = self.edited(cx);
        let Some(Dialog::Edit(e)) = &mut self.dialog else { return };
        let cfg = match cfg {
            Ok(c) => c,
            Err(why) => {
                e.test = Some(Err(why));
                return cx.notify();
            }
        };
        (e.testing, e.test) = (true, None);
        cx.notify();
        let task = cx.background_spawn(async move { Link::LOCAL.probe(&cfg) });
        cx.spawn(async move |this, cx| {
            let out = task.await;
            let _ = this.update(cx, |this, cx| {
                let Some(Dialog::Edit(e)) = &mut this.dialog else { return };
                e.testing = false;
                e.test = Some(match out {
                    Ok(p) if p.online => {
                        Ok(tr!("printing.edit.online", version = &p.moonraker_version, state = &p.klippy_state))
                    }
                    Ok(p) => Err(tr!("printing.edit.klippyDown", state = &p.klippy_state)),
                    Err(err) => Err(client::reach_failure(&err)),
                });
                cx.notify();
            });
        })
        .detach();
    }

    fn remove(&mut self, id: String, cx: &mut Context<Self>) {
        let gone = id.clone();
        let removed = self.store(|list| {
            list.retain(|p| p.id != gone);
            Ok(())
        });
        if let Err(e) = removed {
            return fail_toast(cx, client::reach_failure(&e));
        }
        if self.active == id {
            let next = self.printers.first().map(|p| p.id.clone()).unwrap_or_default();
            self.set_active(next, cx);
        }
        if self.cam.as_ref().is_some_and(|c| c.printer.id == id) {
            self.close_camera(cx);
        }
        cx.notify();
    }

    /// The plugin's `slicer.json`, FundaCAD 1's slicer settings with the dialog's choices beside them.
    fn slicer_json(&self) -> Option<String> {
        self.dir.as_ref().and_then(|d| std::fs::read_to_string(d.join(slicer::SETTINGS)).ok())
    }

    /// Send to slicer: the installs found, the choices of the last send, the document's name as the file name.
    fn open_slicer_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.slicer_json();
        let prefs = slicer::prefs(text.as_deref());
        let installs =
            slicer::choices(slicer::detect(&slicer::SystemDirs::here(), &slicer::Disk), prefs.program.as_deref());
        let pick = slicer::pick(&installs, prefs.program.as_deref()).and_then(|p| installs.iter().position(|i| i == p));
        let (name, hidden) = match self.viewport.upgrade() {
            Some(vp) => {
                let vp = vp.read(cx);
                let blob = vp.session_link(None).map(|l| l.blob_dir);
                let last = self
                    .last_send
                    .as_ref()
                    .filter(|l| Some(&l.blob_dir) == blob.as_ref() && !l.name.trim().is_empty())
                    .map(|l| l.name.clone());
                let name = last.unwrap_or_else(|| self.default_name(cx));
                (name, vp.bodies().len().saturating_sub(vp.shown_bodies().len()))
            }
            None => (String::new(), 0),
        };
        self.file_name.update(cx, |s, cx| s.set_value(name, window, cx));
        self.open(Dialog::Slicer(SlicerSend { installs, pick, prefs, hidden }), window, cx);
    }

    /// The document's name, else its file's, else `part`.
    fn default_name(&self, cx: &App) -> String {
        let doc = self.viewport.upgrade().and_then(|vp| {
            let name = vp.read(cx).doc()?.get("name")?.as_str()?.trim().to_owned();
            (!name.is_empty()).then_some(name)
        });
        doc.or_else(|| crate::files::current(cx).and_then(|f| f.read(cx).path().map(crate::home::list::display_name)))
            .unwrap_or_else(|| "part".to_owned())
    }

    /// The dialog's Send: its choices remembered in `slicer.json`, then the export.
    fn confirm_slicer(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Slicer(d)) = &self.dialog else { return };
        let Some(install) = d.pick.and_then(|i| d.installs.get(i)).cloned() else { return };
        let prefs = slicer::Prefs { program: Some(install.path.clone()), ..d.prefs.clone() };
        let name = Some(self.file_name.read(cx).value().trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| self.default_name(cx));
        if let Some(dir) = &self.dir {
            let saved = match slicer::store_prefs(self.slicer_json().as_deref(), &prefs) {
                Some(text) => {
                    std::fs::create_dir_all(dir).and_then(|()| std::fs::write(dir.join(slicer::SETTINGS), text))
                }
                None => Err(std::io::Error::other(format!("{} is not a JSON object", slicer::SETTINGS))),
            };
            if let Err(e) = saved {
                log::warn!("printing: the slicer choices were not saved: {e}");
            }
        }
        self.close(cx);
        self.send_to_slicer(install, prefs, name, cx);
    }

    /// Update in slicer: the last send of this document again, straight to the same file, else the dialog.
    fn resend(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let blob = self.viewport.upgrade().and_then(|vp| vp.read(cx).session_link(None)).map(|l| l.blob_dir);
        match self.last_send.clone().filter(|l| Some(&l.blob_dir) == blob.as_ref()) {
            Some(l) => self.send_to_slicer(l.install, l.prefs, l.name, cx),
            None => self.open_slicer_dialog(window, cx),
        }
    }

    /// printFlow.ts openInOrca: the colour project 3MF in the plugin's staging folder, the user's OrcaSlicer machine
    /// preset flattened into it when it can be read, then the slicer started on it, or brought forward when it is
    /// still open on that file from the last send.
    fn send_to_slicer(&mut self, install: slicer::Install, prefs: slicer::Prefs, name: String, cx: &mut Context<Self>) {
        use fundacad_client::transfer::export::{
            export_fields, export_warnings, BodyScope, Colors, ExportFormat, ExportSettings, ExportStart,
        };
        if self.slicing {
            return;
        }
        let Some(vp) = self.viewport.upgrade() else { return };
        let vp = vp.read(cx);
        let files = crate::files::current(cx);
        let Some(link) = vp.session_link(files.as_ref().and_then(|f| f.read(cx).path())) else {
            return fail_toast(cx, i18n::t("files.openDocumentFirst"));
        };
        if vp.bodies().is_empty() {
            return fail_toast(cx, i18n::t("printing.slicer.nothing"));
        }
        let bodies = if prefs.include_hidden { vp.bodies().to_vec() } else { vp.shown_bodies() };
        if bodies.is_empty() {
            return fail_toast(cx, i18n::t("printing.slicer.allHidden"));
        }
        let ids: Vec<&str> = bodies.iter().map(|b| b.id.as_str()).collect();
        let (palette, body_colors) = project::filaments(vp.doc(), &ids);
        let scope = if bodies.len() == vp.bodies().len() { BodyScope::All } else { BodyScope::Selected };
        let selected = ids.iter().map(|s| (*s).to_owned()).collect();
        let start = ExportStart { scope: scope.clone(), selected, base: name.clone() };
        // One filament without a palette: asking for more makes Orca open a toolchanger preset on a one head printer.
        let filaments = palette.as_array().map_or(0, Vec::len).clamp(1, project::MAX_FILAMENTS);
        // The plugin's own folder, as in FundaCAD 1, since a shared temp folder lets another user plant the file.
        let plugin_dir = self.dir.clone();
        let dir =
            plugin_dir.as_ref().map_or_else(|| std::env::temp_dir().join("FundaCAD-slicer"), |d| d.join("staging"));
        let file = slicer::staging_name(&name, ExportFormat::ThreeMfProject.ext());
        let document = link.document().to_path_buf();
        let mut settings = ExportSettings { format: ExportFormat::ThreeMfProject, ..Default::default() };
        settings.pick_refinement(prefs.mesh);
        let orca = install.kind.takes_orca_presets();
        let mut running = serde_json::Map::new();
        vp.export_whole(&mut running);
        self.last_send = Some(LastSend { blob_dir: link.blob_dir.clone(), install: install.clone(), prefs, name });
        self.slicing = true;
        overlay::toast(cx, Toast::info(tr!("printing.slicer.exporting", program = &install.label)));
        let client = link.client.clone();
        let task = cx.background_spawn(async move {
            let staged = slicer::Staged::new(&dir, &document, &file)
                .map_err(|e| tr!("printing.slicer.exportFailed", reason = &e.to_string()))?;
            let presets = if orca {
                let datadir = slicer::datadir(plugin_dir.as_deref(), dirs::config_dir().as_deref()).unwrap_or_default();
                presets::project_settings(&datadir, filaments)
                    .inspect_err(|e| log::warn!("printing: slicer presets not flattened: {e}"))
                    .ok()
            } else {
                None
            };
            let colors = Some(Colors { palette: &palette, body_colors: &body_colors });
            let mut fields = export_fields(&settings, &scope, &start, None, &staged.path.to_string_lossy(), colors);
            if let Some(p) = &presets {
                fields.insert("settings".into(), serde_json::Value::Object(p.iter().cloned().collect()));
            }
            fields.extend(running);
            let result = client.export(fields).map_err(|r| tr!("printing.slicer.exportFailed", reason = &r.message))?;
            Ok::<_, String>((staged, presets.is_some(), export_warnings(&result)))
        });
        cx.spawn(async move |this, cx| {
            let out = task.await;
            if let Ok((_, _, missing)) = &out {
                if !slicer::accepted(missing, cx).await {
                    let _ = this.update(cx, |this, _| this.slicing = false);
                    return;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.slicing = false;
                let opened = out.and_then(|(staged, preset, _)| {
                    let model =
                        staged.publish().map_err(|e| tr!("printing.slicer.exportFailed", reason = &e.to_string()))?;
                    this.open_model(&install, &model, preset)
                });
                match opened {
                    Ok(line) => overlay::toast(cx, Toast::info(line)),
                    Err(line) => fail_toast(cx, line),
                }
            });
        })
        .detach();
    }

    /// The slicer on the exported model: the one started on it before brought forward while it is open, else a new
    /// one. What the toast says.
    fn open_model(
        &mut self,
        install: &slicer::Install,
        model: &std::path::Path,
        preset: bool,
    ) -> Result<String, String> {
        let file = model.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let program = install.label.as_str();
        if let slicer::Next::Focus(pid) = self.slicers.next(model, &install.path) {
            let focused = slicer::focus(pid, &install.path);
            let key = if focused { "printing.slicer.updated" } else { "printing.slicer.updatedSwitch" };
            log::info!("printing: rewrote {} for the open {}", model.display(), install.path.display());
            return Ok(tr!(key, file = &file, program = program));
        }
        let (bin, child) = slicer::launch(std::slice::from_ref(&install.path), model)
            .map_err(|why| tr!("printing.slicer.launchFailed", program = program, reason = &why))?;
        log::info!("printing: started {} on {}", bin.display(), model.display());
        self.slicers.started(model.to_path_buf(), bin, child);
        let key = if preset { "printing.slicer.openedPreset" } else { "printing.slicer.opened" };
        Ok(tr!(key, program = program))
    }

    /// The slots the open document prints, one when it has no palette.
    fn used_slots(&self, cx: &App) -> Vec<LogicalSlot> {
        let Some(vp) = self.viewport.upgrade() else { return mapping::used_slots(None, &[]) };
        let vp = vp.read(cx);
        let ids: Vec<&str> = vp.bodies().iter().map(|b| b.id.as_str()).collect();
        mapping::used_slots(vp.doc(), &ids)
    }

    /// FUNDA_PANEL=print-map: the mapping of a three colour job on a four head printer, for captures.
    fn demo_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let printer = client::seed().remove(0);
        let doc = serde_json::json!({
            "palette": [
                {"name": "Body", "color": "#E8E8E8", "material": "PLA"},
                {"name": "Accent", "color": "#E0482B", "material": "PLA"},
                {"name": "Gasket", "color": "#202020", "material": "TPU"},
            ],
            "bodyColors": {"a": 0, "b": 1, "c": 2},
        });
        let slots = mapping::used_slots(doc.as_object(), &["a", "b", "c"]);
        let head = |index, vendor: &str, material: &str, color: &str, present| ToolheadFilament {
            index,
            vendor: vendor.into(),
            material: material.into(),
            sub_type: String::new(),
            color: color.into(),
            present,
        };
        let mut job = SendJob::new(printer, "bracket.gcode".into(), Vec::new(), slots);
        job.loaded(vec![
            head(0, "Polymaker", "PLA", "#F2F2F2", true),
            head(1, "Bambu", "PLA", "#D03A22", true),
            head(2, "", "", "#808080", false),
            head(3, "Sunlu", "TPU", "#1A1A1A", true),
        ]);
        self.open(Dialog::Send(Box::new(job)), window, cx);
    }

    fn pick_head(&mut self, row: usize, head: usize, cx: &mut Context<Self>) {
        let Some(Dialog::Send(job)) = &mut self.dialog else { return };
        if job.sending {
            return;
        }
        let heads = job.toolheads.as_deref().unwrap_or_default();
        if job.mapping.pick(row, head, heads) {
            cx.notify();
        }
    }

    /// One FilamentMappingDialog.vue row: the slot, an arrow, and a select of the printer's toolheads.
    fn slot_row(
        &self,
        t: &Theme,
        r: usize,
        slot: &LogicalSlot,
        physical: usize,
        heads: &[ToolheadFilament],
        cx: &mut Context<Self>,
    ) -> Div {
        let chosen = heads.iter().find(|h| h.index == physical).map(client::toolhead_label).unwrap_or_default();
        let options: Vec<(usize, String)> = heads.iter().map(|h| (h.index, client::toolhead_label(h))).collect();
        let me = cx.entity().downgrade();
        let select = div()
            .id(SharedString::from(format!("print-map-{r}")))
            .flex_1()
            .min_w_0()
            .h(px(t.hit(28.)))
            .px(px(S_2))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(S_1))
            .rounded(px(R_LG))
            .squircle()
            .border_1()
            .border_color(t.field_edge)
            .bg(t.field_bg)
            .cursor_pointer()
            .child(text(t, FS_SMALL).min_w_0().truncate().child(chosen))
            .child(crate::ui::icon("caretDown", 10., t.text_dim))
            .on_click(move |e, window, cx| {
                let rows = options
                    .iter()
                    .map(|(head, label)| {
                        let (me, head) = (me.clone(), *head);
                        let mut item = overlay::MenuItem::call(label.clone(), move |_, cx| {
                            let _ = me.update(cx, |this, cx| this.pick_head(r, head, cx));
                        });
                        item.checked = Some(head == physical);
                        overlay::MenuRow::Item(item)
                    })
                    .collect();
                overlay::open_menu(window, cx, e.position(), rows);
            });
        div()
            .flex()
            .items_center()
            .gap(px(S_2))
            .py(px(S_1))
            .child(
                div()
                    .w(px(130.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(S_2))
                    .child(swatch(&slot.color))
                    .child(text(t, FS_SMALL).truncate().child(slot.name.clone())),
            )
            .child(text(t, FS_SMALL).text_color(t.text_mute).child("\u{2192}"))
            .child(select)
    }

    /// printFlow.ts sendToPrinter: pick a sliced .gcode, read what the printer has loaded, map, upload and start.
    fn start_send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if matches!(&self.dialog, Some(Dialog::Send(j)) if j.sending) {
            return;
        }
        if let Some(e) = self.reload() {
            return fail_toast(cx, client::reach_failure(&e));
        }
        let printer = match client::resolve(&self.printers, &self.active) {
            Ok(p) => p.clone(),
            Err(e) => return fail_toast(cx, client::reach_failure(&e)),
        };
        let slots = self.used_slots(cx);
        let dialog = file_dialog(window)
            .set_title(i18n::t("printing.pick.title"))
            .add_filter(i18n::t("printing.pick.filter"), &["gcode"]);
        cx.spawn_in(window, async move |this, cx| {
            let Some(picked) = dialog.pick_file().await else { return };
            let path = picked.path().to_path_buf();
            let file = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if !file.to_ascii_lowercase().ends_with(".gcode") {
                let _ = cx.update(|_, cx| fail_toast(cx, i18n::t("printing.pick.notGcode")));
                return;
            }
            let read = cx.background_spawn(async move { std::fs::read(&path) }).await;
            let bytes = match read {
                Ok(b) => b,
                Err(e) => {
                    let line = tr!("printing.pick.unreadable", reason = &e.to_string());
                    let _ = cx.update(|_, cx| fail_toast(cx, line));
                    return;
                }
            };
            let plain = printer.kind == PrinterKind::Moonraker;
            let mut job = SendJob::new(printer.clone(), file, bytes, slots);
            let opened = this.update_in(cx, |this, window, cx| {
                this.sends += 1;
                job.run = this.sends;
                this.open(Dialog::Send(Box::new(job)), window, cx);
                this.sends
            });
            let Ok(run) = opened else { return };
            if plain {
                return;
            }
            let heads = cx.background_spawn(async move { Link::LOCAL.filaments(&printer) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(e) = land_heads(&mut this.dialog, run, heads) {
                    fail_toast(cx, client::reach_failure(&e));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn confirm_send(&mut self, cx: &mut Context<Self>) {
        let Some(Dialog::Send(job)) = &mut self.dialog else { return };
        if job.sending || job.toolheads.is_none() {
            return;
        }
        job.sending = true;
        let (printer, file, bytes, map, opts) =
            (job.printer.clone(), job.file.clone(), std::mem::take(&mut job.bytes), job.mapping.map_table(), job.opts);
        cx.notify();
        let id = printer.id.clone();
        let task = cx.background_spawn(async move {
            let cfg = printer;
            Link::LOCAL.upload_and_print(&cfg, &file, bytes, &map, opts).map(|remote| (cfg, remote))
        });
        cx.spawn(async move |this, cx| {
            let out = task.await;
            let _ = this.update(cx, |this, cx| {
                this.dialog = None;
                match out {
                    Ok((cfg, remote)) => {
                        overlay::toast(cx, Toast::info(tr!("printing.sent", file = &remote)));
                        this.watch(cfg, cx);
                    }
                    Err(e) => {
                        log::warn!("printing: send to {id} failed: {}", e.message);
                        fail_toast(cx, client::send_failure(&e));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// printFlow.ts startMonitoring: the pill follows the job until it stops or the printer stops answering.
    fn watch(&mut self, cfg: PrinterConfig, cx: &mut Context<Self>) {
        self.monitor += 1;
        let run = self.monitor;
        cx.spawn(async move |this, cx| {
            let mut fails = 0;
            loop {
                cx.background_executor().timer(POLL).await;
                if !this.update(cx, |p, cx| p.polling(run, cx)).unwrap_or(false) {
                    return;
                }
                let c = cfg.clone();
                let got = cx.background_spawn(async move { Link::LOCAL.status(&c) }).await;
                let stop = this
                    .update(cx, |this, cx| {
                        if !this.polling(run, cx) {
                            return true;
                        }
                        let stop = match &got {
                            Ok(s) => {
                                fails = 0;
                                this.pill = client::status_line(s);
                                if !s.running() {
                                    if s.state == "complete" {
                                        overlay::toast(cx, Toast::info(tr!("printing.complete", file = &s.filename)));
                                    } else if s.state == "error" {
                                        fail_toast(cx, tr!("printing.failed", file = &s.filename));
                                    }
                                }
                                !s.running()
                            }
                            Err(e) => {
                                fails += 1;
                                if fails >= MAX_POLL_FAILS {
                                    this.pill = None;
                                    fail_toast(cx, tr!("printing.fail.offline", reason = &e.message));
                                }
                                fails >= MAX_POLL_FAILS
                            }
                        };
                        cx.notify();
                        stop
                    })
                    .unwrap_or(true);
                if stop {
                    return;
                }
            }
        })
        .detach();
    }

    /// Whether monitor `run` is still the one to follow, a newer print or the plugin switched off ends it.
    fn polling(&mut self, run: u64, cx: &mut Context<Self>) -> bool {
        if self.monitor != run {
            return false;
        }
        if !super::enabled(cx, ID) {
            self.monitor += 1;
            self.pill = None;
            cx.notify();
            return false;
        }
        true
    }

    fn render_pill(&self, t: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let line = self.pill.clone()?;
        let show = hover_wash("print-show-camera-wash", text(t, FS_SMALL).id("print-show-camera"), Wash::bg(t.raised))
            .px(px(S_2))
            .py(px(S_0))
            .rounded(px(R_MD))
            .squircle()
            .cursor_pointer()
            .text_color(t.accent)
            .child(i18n::t("printing.camera.show"))
            .on_click(cx.listener(|this, _, window, cx| this.show_camera(window, cx)));
        Some(
            div().absolute().left_0().right_0().bottom(crate::shell::status::reach()).flex().justify_center().child(
                text(t, FS_SMALL)
                    .occlude()
                    .flex()
                    .items_center()
                    .gap(px(S_3))
                    .px(px(S_5))
                    .py(px(S_3))
                    .rounded(px(R_PILL))
                    .bg(t.panel)
                    .border_1()
                    .border_color(t.accent)
                    .shadow(t.float_shadow.clone())
                    .child(line)
                    .child(show),
            ),
        )
    }

    fn render_list(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col();
        if let Some(why) = &self.broken {
            body = body.child(text(t, FS_SMALL).text_color(t.error).child(why.clone()));
        } else if self.printers.is_empty() {
            body = body.child(note(t, i18n::t("printing.list.empty")));
        }
        let n = self.printers.len();
        for (i, p) in self.printers.iter().enumerate() {
            let active = p.id == self.active;
            let kind = match p.kind {
                PrinterKind::MoonrakerU1 => i18n::t("printing.edit.kindU1"),
                PrinterKind::Moonraker => i18n::t("printing.edit.kindMoonraker"),
            };
            let (use_id, edit_id, remove_id) = (p.id.clone(), p.id.clone(), p.id.clone());
            let what = div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .debug_selector(move || format!("printer-name-{i}"))
                .child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).truncate().child(p.name.clone()))
                .child(text(t, FS_MICRO).text_color(t.text_dim).child(format!("{}:{} \u{b7} {kind}", p.host, p.port)));
            let in_use = active
                .then(|| text(t, FS_MICRO).flex_none().text_color(t.accent).child(i18n::t("printing.list.active")));
            let set_active = (!active).then(|| {
                action(t, ("printer-use", i), "check", i18n::t("printing.list.use"), false, true)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_active(use_id.clone(), cx)))
            });
            let edit = action(t, ("printer-edit", i), "pen", i18n::t("printing.list.edit"), false, true)
                .on_click(cx.listener(move |this, _, window, cx| this.open_edit(Some(edit_id.clone()), window, cx)));
            let remove = danger(t, ("printer-remove", i), "trash", i18n::t("printing.list.remove"), true)
                .on_click(cx.listener(move |this, _, _, cx| this.remove(remove_id.clone(), cx)));
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(S_2))
                    .py(px(S_2))
                    .when(i + 1 < n, |d| d.border_b_1().border_color(t.line))
                    .child(div().flex().items_center().gap(px(S_2)).child(what).children(in_use))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_end()
                            .gap(px(S_2))
                            .children(set_active)
                            .child(edit)
                            .child(remove),
                    ),
            );
        }
        if let Some(dir) = &self.dir {
            let path = dir.join(client::REGISTRY).display().to_string();
            body = body.child(
                text(t, FS_MICRO).pt(px(S_2)).text_color(t.text_mute).child(tr!("printing.list.where", path = &path)),
            );
        }
        let buttons = vec![
            action(t, "printer-add", "plus", i18n::t("printing.list.add"), false, true)
                .on_click(cx.listener(|this, _, window, cx| this.open_edit(None, window, cx)))
                .into_any_element(),
            button(t, "printers-done", i18n::t("common.done"), true, true)
                .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                .into_any_element(),
        ];
        self.modal(t, i18n::t("printing.list.title"), body, buttons, cx)
    }

    fn render_edit(&self, t: &Theme, e: &Edit, cx: &mut Context<Self>) -> Div {
        let field = |s: &Entity<InputState>| crate::ui::field::boxed(t, s).text_size(px(FS_SMALL)).flex_1();
        let kind = |k: PrinterKind, label: &str, cx: &mut Context<Self>| {
            choice(t, SharedString::from(format!("printer-kind-{k:?}")), i18n::t(label), e.kind == k, true).on_click(
                cx.listener(move |this, _, _, cx| {
                    if let Some(Dialog::Edit(e)) = &mut this.dialog {
                        e.kind = k;
                        cx.notify();
                    }
                }),
            )
        };
        let body = div()
            .flex()
            .flex_col()
            .gap(px(S_2))
            .child(row(t, i18n::t("printing.edit.name"), field(&self.name)))
            .child(row(t, i18n::t("printing.edit.host"), field(&self.host)))
            .child(row(t, i18n::t("printing.edit.port"), field(&self.port)))
            .child(row(t, i18n::t("printing.edit.webcamPort"), field(&self.webcam_port)))
            .child(row(
                t,
                i18n::t("printing.edit.kind"),
                div()
                    .flex()
                    .gap(px(S_1))
                    .child(kind(PrinterKind::MoonrakerU1, "printing.edit.kindU1", cx))
                    .child(kind(PrinterKind::Moonraker, "printing.edit.kindMoonraker", cx)),
            ))
            .when(e.testing, |d| d.child(note(t, i18n::t("printing.edit.testing"))))
            .when_some(e.test.clone(), |d, r| {
                d.child(match r {
                    Ok(line) => text(t, FS_SMALL).text_color(t.text_dim).child(line),
                    Err(line) => text(t, FS_SMALL).text_color(t.error).child(line),
                })
            })
            .when_some(e.error.clone(), |d, why| d.child(text(t, FS_SMALL).text_color(t.error).child(why)));
        let buttons = vec![
            action(t, "printer-test", "sync", i18n::t("printing.edit.test"), false, !e.testing)
                .on_click(cx.listener(|this, _, _, cx| this.test_edit(cx)))
                .into_any_element(),
            button(t, "printer-cancel", i18n::t("common.cancel"), false, true)
                .on_click(cx.listener(|this, _, window, cx| this.open(Dialog::List, window, cx)))
                .into_any_element(),
            action(t, "printer-save", "save", i18n::t("command.save"), true, true)
                .on_click(cx.listener(|this, _, window, cx| this.save_edit(window, cx)))
                .into_any_element(),
        ];
        let title = if e.id.is_some() { "printing.edit.title" } else { "printing.edit.titleNew" };
        self.modal(t, i18n::t(title), body, buttons, cx)
    }

    fn render_send(&self, t: &Theme, job: &SendJob, cx: &mut Context<Self>) -> Div {
        let mut body = div().flex().flex_col().gap(px(S_2));
        match &job.toolheads {
            None => body = body.child(note(t, i18n::t("printing.send.reading"))),
            Some(heads) if heads.is_empty() => body = body.child(note(t, i18n::t("printing.send.plain"))),
            Some(heads) => {
                for (r, (slot, physical)) in job.mapping.rows.iter().enumerate() {
                    body = body.child(self.slot_row(t, r, slot, *physical, heads, cx));
                }

                let opt = |key: &'static str, on: bool, set: fn(&mut StartOpts, bool), cx: &mut Context<Self>| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(S_2))
                        .id(SharedString::from(format!("print-opt-{key}")))
                        .cursor_pointer()
                        .child(check(t, on))
                        .child(text(t, FS_SMALL).child(i18n::t(key)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(Dialog::Send(job)) = &mut this.dialog {
                                set(&mut job.opts, !on);
                                cx.notify();
                            }
                        }))
                };
                let o = job.opts;
                body = body.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(S_1))
                        .pt(px(S_2))
                        .child(opt("printing.send.bedLevel", o.bed_level, |o, v| o.bed_level = v, cx))
                        .child(opt("printing.send.flowCalibrate", o.flow_calibrate, |o, v| o.flow_calibrate = v, cx))
                        .child(opt("printing.send.timeLapse", o.time_lapse_camera, |o, v| o.time_lapse_camera = v, cx)),
                );
            }
        }
        if job.sending {
            body = body.child(note(t, tr!("printing.send.sending", file = &job.file)));
        }
        let ready = job.toolheads.is_some() && !job.sending;
        let buttons = vec![
            button(t, "print-cancel", i18n::t("common.cancel"), false, !job.sending)
                .flex_1()
                .justify_center()
                .on_click(cx.listener(|this, _, _, cx| {
                    if !matches!(&this.dialog, Some(Dialog::Send(j)) if j.sending) {
                        this.close(cx)
                    }
                }))
                .into_any_element(),
            action(t, "print-go", "play", i18n::t("printing.send.go"), true, ready)
                .flex_1()
                .justify_center()
                .on_click(cx.listener(|this, _, _, cx| this.confirm_send(cx)))
                .into_any_element(),
        ];
        self.modal(t, i18n::t("printing.send.title"), body, buttons, cx)
    }

    fn render_slicer(&self, t: &Theme, d: &SlicerSend, cx: &mut Context<Self>) -> Div {
        let me = cx.entity().downgrade();
        let edit = move |f: Box<dyn Fn(&mut SlicerSend)>| {
            let me = me.clone();
            move |cx: &mut App| {
                let _ = me.update(cx, |this, cx| {
                    if let Some(Dialog::Slicer(d)) = &mut this.dialog {
                        f(d);
                        cx.notify();
                    }
                });
            }
        };
        let mut body = div().flex().flex_col().gap(px(S_2));
        if d.installs.is_empty() {
            let path = self.dir.as_ref().map(|p| p.join(slicer::SETTINGS).display().to_string()).unwrap_or_default();
            body = body.child(text(t, FS_SMALL).text_color(t.error).child(tr!("printing.orca.none", path = &path)));
        } else {
            let options = d
                .installs
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    let label = if s.label == s.kind.label() {
                        s.label.clone()
                    } else {
                        format!("{} ({})", s.label, s.kind.label())
                    };
                    Choice::new(i.to_string(), label).hint(s.path.display().to_string())
                })
                .collect();
            let set = edit.clone();
            let pick = Select::new("slicer-program", options, d.pick.map(|i| i.to_string()).unwrap_or_default())
                .on_change(move |v, _, cx| {
                    let i = v.parse::<usize>().ok();
                    set(Box::new(move |d| d.pick = i))(cx)
                });
            body = body.child(row(t, i18n::t("printing.orca.slicer"), div().flex_1().child(pick)));
        }
        let mesh = slicer::MESHES.iter().fold(Segmented::new("slicer-mesh", d.prefs.mesh.value()), |s, r| {
            s.option(r.value(), i18n::t(&format!("export.refinement.{}", r.value())))
        });
        let set = edit.clone();
        let mesh = mesh.on_change(move |v, _, cx| {
            if let Some(r) = slicer::MESHES.into_iter().find(|r| r.value() == v.as_ref()) {
                set(Box::new(move |d| d.prefs.mesh = r))(cx)
            }
        });
        let set = edit.clone();
        let on = d.prefs.include_hidden;
        let label = if d.hidden > 0 {
            tr!("printing.orca.hiddenCount", n = &d.hidden.to_string())
        } else {
            i18n::t("printing.orca.hidden")
        };
        let hidden = Checkbox::new("slicer-hidden", on)
            .label(label)
            .on_click(move |_, _, cx| set(Box::new(move |d| d.prefs.include_hidden = !on))(cx));
        let name = crate::ui::field::boxed(t, &self.file_name).text_size(px(FS_SMALL)).flex_1();
        body = body
            .child(row(t, i18n::t("printing.orca.name"), name))
            .child(row(t, i18n::t("printing.orca.mesh"), mesh))
            .child(hidden);
        let ready = d.pick.is_some() && !self.slicing;
        let buttons = vec![
            button(t, "slicer-cancel", i18n::t("common.cancel"), false, true)
                .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                .into_any_element(),
            action(t, "slicer-go", "export", i18n::t("printing.orca.go"), true, ready)
                .on_click(cx.listener(|this, _, _, cx| this.confirm_slicer(cx)))
                .into_any_element(),
        ];
        self.modal(t, i18n::t("printing.orca.title"), body, buttons, cx)
    }

    fn modal(&self, t: &Theme, title: String, body: Div, buttons: Vec<AnyElement>, cx: &mut Context<Self>) -> Div {
        let me = cx.entity().downgrade();
        modal(t, &self.focus, title, body, buttons, move |_, cx| {
            let _ = me.update(cx, |this, cx| {
                if !matches!(&this.dialog, Some(Dialog::Send(j)) if j.sending) {
                    this.close(cx)
                }
            });
        })
    }
}

/// FundaCAD 1's `.choice-check` box.
fn check(t: &Theme, on: bool) -> Div {
    div()
        .size(px(14.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(CHECK_R))
        .squircle()
        .border_1()
        .border_color(if on { t.accent } else { t.control_edge })
        .when(on, |d| d.bg(t.accent).child(crate::ui::icon("check", 10., t.on_accent)))
}

impl Printing {
    fn render_camera(&self, t: &Theme, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let view = self.cam.as_ref()?;
        let title = tr!("printing.camera.title", name = &view.printer.name);
        let picture = match &view.frame {
            Some(f) => img(f.clone()).size_full().object_fit(ObjectFit::Contain).into_any_element(),
            None => note(t, i18n::t("printing.camera.noFrame")).into_any_element(),
        };
        let frame = div()
            .w_full()
            .h(px(270.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(R_MD))
            .squircle()
            .overflow_hidden()
            .bg(gpui::rgb(0x111111))
            .child(picture);
        let offline = view.offline.as_ref().map(|why| {
            div()
                .flex()
                .items_center()
                .gap(px(S_3))
                .child(
                    text(t, FS_SMALL)
                        .flex_1()
                        .min_w_0()
                        .text_color(t.error)
                        .child(tr!("printing.camera.offline", reason = why)),
                )
                .child(
                    action(t, "camera-retry", "sync", i18n::t("printing.camera.retry"), false, true)
                        .on_click(cx.listener(|this, _, _, cx| this.poll_camera(cx))),
                )
        });
        let close = icon_button(t, "camera-close", "close", 24., 14., t.text_mute)
            .on_click(cx.listener(|this, _, _, cx| this.close_camera(cx)));
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .child(text(t, FS_SMALL).font_weight(W_SEMIBOLD).truncate().child(title))
            .child(close);
        let card = solid_card(t)
            .id("printer-camera")
            .occlude()
            .w(px(480.))
            .max_w_full()
            .bg(t.float_bg_solid)
            .p(px(S_3))
            .gap(px(S_2))
            .shadow(t.float_shadow.clone())
            .track_focus(&self.cam_focus)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.close_camera(cx);
                }
            }))
            .child(head)
            .child(frame)
            .children(offline)
            .child(text(t, FS_MICRO).text_color(t.text_mute).child(i18n::t("printing.camera.hint")));
        Some(div().absolute().top(px(S_4)).left_0().right_0().flex().justify_center().id("camera-slot").child(card))
    }
}

fn swatch(hex: &str) -> Div {
    let rgb = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0x808080);
    div().size(px(12.)).flex_none().rounded(px(R_PILL)).bg(gpui::rgb(rgb))
}

impl Render for Printing {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !super::enabled(cx, ID) {
            return div();
        }
        let t = cx.theme().clone();
        let dialog = match &self.dialog {
            None => None,
            Some(Dialog::List) => Some(self.render_list(&t, cx)),
            Some(Dialog::Edit(e)) => {
                let e = e.clone();
                Some(self.render_edit(&t, &e, cx))
            }
            Some(Dialog::Slicer(d)) => {
                let d = d.clone();
                Some(self.render_slicer(&t, &d, cx))
            }
            Some(Dialog::Send(_)) => {
                let Some(Dialog::Send(job)) = self.dialog.take() else { unreachable!() };
                let out = self.render_send(&t, &job, cx);
                self.dialog = Some(Dialog::Send(job));
                Some(out)
            }
        };
        let pill = self.render_pill(&t, cx);
        let camera = self.render_camera(&t, cx);
        div().absolute().inset_0().children(pill).children(camera).children(dialog)
    }
}
