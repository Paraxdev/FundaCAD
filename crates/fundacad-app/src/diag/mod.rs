//! Diagnostics, FundaCAD 1's BugReportDialog.vue, ConsolePanel.vue and updates.ts: the log file and its console, the
//! crash report a panic leaves, the problem report that opens a filled GitHub issue, and the update check.

pub mod console;
pub mod crash;
pub mod entries;
mod facts;
#[cfg(any(windows, test))]
pub mod file_types;
pub mod logfile;
pub mod report;
mod scrub;
pub mod trail;
pub mod update;
mod update_android;
pub mod update_install;
pub mod update_sig;
pub mod updater;

use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{Textarea, TextareaState};

use crate::commands::{register, Group, Run};
use crate::i18n::{self, Label};
use crate::overlay::{self, Toast};
use crate::shell::modal::{action, button, modal_wide, note};
use crate::theme::{ActiveTheme as _, Theme, FS_MICRO, FS_SMALL, MONO_FONT, R_MD, S_2};
use crate::ui::controls::CHECK_R;
use crate::ui::text;

/// FundaCAD 1's LOG_TAIL.
const LOG_TAIL: u64 = 16 << 10;
const CRASH_CAP: usize = 8_000;
const LAUNCH_DELAY: Duration = Duration::from_secs(8);
/// Wide enough for the three buttons on one line in every language.
const REPORT_W: f32 = 520.;
const VERSION: &str = env!("FUNDACAD_VERSION");

/// Before anything else, so the first lines and any panic land in the log folder.
pub fn start() {
    logfile::start();
    crash::install(logfile::log_dir());
}

struct Form {
    input: Entity<TextareaState>,
    include_log: bool,
    include_crash: bool,
    /// These are read when the dialog opened, so typing does not move them.
    log: Option<String>,
    crash: Option<String>,
    facts: Vec<(&'static str, String)>,
    recent: Vec<String>,
    actions: Vec<String>,
    _changed: Subscription,
}

pub struct Diag {
    form: Option<Form>,
    console: console::Console,
    crash: Option<String>,
    focus: FocusHandle,
}

struct Handle(Entity<Diag>);

impl Global for Handle {}

pub fn init(cx: &mut App) {
    let crash = logfile::log_dir().and_then(|d| crash::take_pending(&d));
    let diag = cx.new(|cx| Diag {
        form: None,
        console: console::Console::default(),
        crash: crash.clone(),
        focus: cx.focus_handle(),
    });
    cx.set_global(Handle(diag.clone()));
    let d = diag.clone();
    register(cx, "report-problem", Label::Command("command.reportProblem"), Group::Help, move |window, cx| {
        d.update(cx, |d, cx| d.open_report(window, cx))
    });
    let d = diag.clone();
    register(cx, "console", Label::Key("console.title"), Group::Help, move |_, cx| {
        d.update(cx, |d, cx| d.toggle_console(cx))
    });
    register(cx, "check-updates", Label::Command("menu.help.checkUpdates"), Group::Help, |_, cx| {
        updater::check_now(cx)
    });
    cx.bind_keys([KeyBinding::new(crate::primary!("`"), Run::new("console"), None)]);

    let shot = std::env::var_os("FUNDA_SHOT").is_some();
    // Debug builds carry a version the feed is always ahead of, so only a fake feed turns the timer on there.
    if (!cfg!(debug_assertions) || update::local_feed().is_some()) && !shot {
        let going_on = update_android::go_on(cx);
        cx.background_executor().spawn(async move { update_install::clean_leftovers(going_on.as_deref()) }).detach();
        updater::schedule(cx, LAUNCH_DELAY);
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_secs(2)).await;
        if let Some(done) = crate::safe_mode::take_reset() {
            cx.update(|cx| overlay::toast(cx, crate::prefs::reset_toast(done)));
        }
        let limits = crate::safe_mode::take_limits();
        if !limits.is_empty() {
            let names = crate::engine::limits::names(&limits);
            let _ = cx.update(|cx| {
                overlay::toast(cx, Toast::warning(i18n::tr!("safeMode.limitsReset", limits = names.as_str())))
            });
        }
        if crate::viewport::trace_boot_fallback() {
            let _ = cx.update(|cx| overlay::toast(cx, Toast::warning(i18n::t("render.trace.bootFallback"))));
        }
        // The tracer answers on its own thread: its probe, faults and refusals reach the windows from here.
        let mut seen = crate::viewport::trace::avail::get();
        loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            let now = crate::viewport::trace::avail::get();
            let notices = crate::viewport::trace::avail::take_notices();
            if now == seen && notices.is_empty() {
                continue;
            }
            seen = now;
            cx.update(|cx| {
                for n in notices {
                    overlay::toast(cx, Toast::error(n));
                }
                cx.refresh_windows();
            });
        }
    })
    .detach();
    if crash.is_some() {
        cx.spawn(async move |cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            let _ = cx.update(|cx| {
                let toast = Toast::warning(i18n::t("diag.crashKept")).with_action(
                    "bug",
                    i18n::t("diag.report"),
                    |window, cx| crate::commands::run("report-problem", window, cx),
                );
                overlay::toast(cx, toast);
            });
        })
        .detach();
    }
}

// Only Windows measures real letters in a test, the stand-in ones elsewhere are too wide.
#[cfg(all(test, windows))]
#[path = "report_layout_tests.rs"]
mod report_layout_tests;

/// Drawn by the shell over everything but the toasts.
pub fn view(cx: &App) -> Option<Entity<Diag>> {
    cx.try_global::<Handle>().map(|h| h.0.clone())
}

impl Diag {
    fn open_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.form.is_none() {
            let input = cx.new(|cx| TextareaState::new(window, cx).placeholder(i18n::t("bugReport.placeholder")));
            let changed = cx.observe(&input, |_, _, cx| cx.notify());
            let names = facts::names(cx);
            let log = logfile::log_dir().and_then(|d| logfile::tail(&d, LOG_TAIL));
            self.form = Some(Form {
                input,
                include_log: true,
                include_crash: true,
                log: log.map(|l| scrub::scrub(&scrub::without_messages(&l), &names)),
                crash: self.crash.as_ref().map(|c| report::cut(&scrub::scrub(c, &names), CRASH_CAP)),
                facts: facts::lines(cx).into_iter().map(|(k, v)| (k, scrub::scrub(&v, &names))).collect(),
                recent: facts::recent(&names),
                actions: trail::lines(&names),
                _changed: changed,
            });
        }
        if let Some(f) = &self.form {
            window.focus(&f.input.focus_handle(cx), cx);
        }
        cx.notify();
    }

    fn close_report(&mut self, cx: &mut Context<Self>) {
        self.form = None;
        cx.notify();
    }

    fn input(&self, cx: &App) -> Option<report::Input> {
        let f = self.form.as_ref()?;
        let description = f.input.read(cx).value().to_string();
        let log = if f.include_log {
            Some(f.log.clone().unwrap_or_else(|| "No log file for this run.".into()))
        } else {
            None
        };
        Some(report::Input {
            version: format!("{VERSION} (FundaCAD 2)"),
            system: report::system_line(),
            safe_mode: crate::safe_mode::active().map(|r| r.describe()),
            description: report::redact(&description),
            facts: f.facts.clone(),
            recent: if f.include_log { f.recent.clone() } else { Vec::new() },
            actions: if f.include_log { f.actions.clone() } else { Vec::new() },
            crash: f.crash.clone().filter(|_| f.include_crash),
            log,
        })
    }

    fn send(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.input(cx) else { return };
        let built = report::build(&input, report::REPORT_CAP);
        let link = report::issue_url(&report::Fields {
            description: &input.description,
            version: &input.version,
            system: &input.system,
            report: &built.text,
        });
        cx.write_to_clipboard(ClipboardItem::new_string(built.text.clone()));
        cx.open_url(&link.url);
        let message = if link.report_in { i18n::t("diag.reportOpened") } else { i18n::t("diag.reportTooLong") };
        overlay::toast(cx, copied(message, built.text.into()).lasting(Duration::from_secs(15)));
        self.close_report(cx);
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.input(cx) else { return };
        copy_text(report::build(&input, report::REPORT_CAP).text.into(), cx);
    }

    fn report_view(&self, t: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let f = self.form.as_ref()?;
        let input = self.input(cx)?;
        let built = report::build(&input, report::REPORT_CAP);
        let has_text = !input.description.trim().is_empty();
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(S_2))
            .child(Textarea::new(&f.input).h(px(84.)))
            .child(self.check(t, "log", i18n::t("diag.includeLog"), f.include_log, cx));
        if self.crash.is_some() {
            body = body.child(self.check(t, "crash", i18n::t("diag.includeCrash"), f.include_crash, cx));
        }
        if built.log_cut {
            body = body.child(note(t, i18n::t("diag.logCut")));
        }
        body = body
            .child(text(t, FS_SMALL).text_color(t.text_dim).child(i18n::t("diag.preview")))
            .child(
                div()
                    .id("report-preview")
                    .max_h(px(200.))
                    .overflow_y_scroll()
                    .p(px(S_2))
                    .rounded(px(R_MD))
                    .squircle()
                    .bg(t.raised)
                    .font_family(MONO_FONT)
                    .text_size(px(FS_MICRO))
                    .text_color(t.text_dim)
                    .child(built.text),
            )
            .child(note(t, i18n::t("diag.nothingSent")));
        let buttons = vec![
            button(t, "report-cancel", i18n::t("common.cancel"), false, true)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_report(cx)))
                .into_any_element(),
            action(t, "report-copy", "copy", i18n::t("bugReport.copy"), false, true)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.copy(cx)))
                .into_any_element(),
            action(t, "report-open", "bug", i18n::t("diag.openIssue"), true, has_text)
                .when(has_text, |b| b.on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.send(cx))))
                .into_any_element(),
        ];
        let weak = cx.weak_entity();
        Some(modal_wide(
            t,
            REPORT_W,
            &self.focus,
            Label::Command("command.reportProblem").text(),
            body,
            buttons,
            move |_, cx| {
                let _ = weak.update(cx, |d, cx| d.close_report(cx));
            },
        ))
    }

    fn check(&self, t: &Theme, id: &'static str, label: String, on: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let mark = div()
            .size(px(14.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(CHECK_R))
            .squircle()
            .border_1()
            .border_color(if on { t.accent } else { t.control_edge })
            .when(on, |d| d.bg(t.accent).text_color(t.on_accent).text_size(px(FS_MICRO)).child("\u{2713}"));
        text(t, FS_SMALL).id(id).flex().items_center().gap(px(S_2)).cursor_pointer().child(mark).child(label).on_click(
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                if let Some(f) = this.form.as_mut() {
                    match id {
                        "log" => f.include_log = !f.include_log,
                        _ => f.include_crash = !f.include_crash,
                    }
                }
                cx.notify();
            }),
        )
    }
}

fn copy_text(text: SharedString, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
    overlay::toast(cx, copied(i18n::t("bugReport.copied"), text));
}

/// Offers the same report again, for when something else went to the clipboard before it was pasted.
fn copied(message: String, report: SharedString) -> Toast {
    Toast::info(message).with_action("copy", i18n::t("bugReport.copyAgain"), move |_, cx| copy_text(report.clone(), cx))
}

impl Render for Diag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let t = &t;
        if !self.console.open && self.form.is_none() {
            return div();
        }
        div().absolute().inset_0().children(self.console_view(t, cx)).children(self.report_view(t, cx))
    }
}
