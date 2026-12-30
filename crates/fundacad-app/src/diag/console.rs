//! The console, FundaCAD 1's ConsolePanel.vue: this run's errors, warnings and notes in full, by severity.

#[cfg(test)]
#[path = "console_tests.rs"]
mod tests;

use std::collections::HashSet;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::entries::{self, Entry};
use super::{logfile, Diag};
use crate::i18n::{t, tr};
use crate::theme::{Theme, FS_BODY, FS_MICRO, FS_SMALL, MONO_FONT, R_MD, S_1, S_2, S_3, W_SEMIBOLD};
use crate::ui::button::{Button, Size, Variant};
use crate::ui::icon_button::IconButton;
use crate::ui::look::Control as _;
use crate::ui::{icon, reach, solid_card, text};

const POLL: Duration = Duration::from_millis(400);
const COPIED: Duration = Duration::from_millis(1200);
/// This close to the end the list follows new entries, so reading further up is not pulled away.
const FOLLOWS: f32 = 40.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    const ALL: [Severity; 3] = [Severity::Error, Severity::Warning, Severity::Info];

    fn of(level: log::Level) -> Self {
        match level {
            log::Level::Error => Severity::Error,
            log::Level::Warn => Severity::Warning,
            _ => Severity::Info,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "dot",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Copied {
    All,
    One(u64),
}

#[derive(Default)]
pub(super) struct Console {
    pub open: bool,
    /// By [`Severity`], None until a filter is pressed: then what the log level in Preferences asks for.
    show: Option<[bool; 3]>,
    expanded: HashSet<u64>,
    /// The entry an error notice led to.
    revealed: Option<u64>,
    copied: Option<Copied>,
    scroll: ScrollHandle,
    _poll: Option<Task<()>>,
    _copied: Option<Task<()>>,
}

impl Console {
    fn shows(&self) -> [bool; 3] {
        self.show.unwrap_or_else(|| {
            let level = logfile::level();
            [true, level >= logfile::Level::Warning, level >= logfile::Level::Info]
        })
    }

    fn rows(&self, all: Vec<Entry>) -> Vec<Entry> {
        let shows = self.shows();
        all.into_iter().filter(|e| shows[Severity::of(e.level) as usize]).collect()
    }
}

fn counts(all: &[Entry]) -> [usize; 3] {
    Severity::ALL.map(|s| all.iter().filter(|e| Severity::of(e.level) == s).count())
}

/// Opens the console on `entry`, whole and whatever the filters, or as it was without one.
pub fn open(entry: Option<u64>, cx: &mut App) {
    let Some(d) = super::view(cx) else { return };
    d.update(cx, |d, cx| {
        if !d.console.open {
            d.toggle_console(cx);
        }
        if let Some(id) = entry {
            d.reveal(id, cx);
        }
    });
}

#[cfg(test)]
pub fn is_open(cx: &App) -> bool {
    super::view(cx).is_some_and(|d| d.read(cx).console.open)
}

impl Diag {
    pub(super) fn toggle_console(&mut self, cx: &mut Context<Self>) {
        self.console.open = !self.console.open;
        self.console.revealed = None;
        self.console.scroll.scroll_to_bottom();
        self.console._poll = self.console.open.then(|| {
            cx.spawn(async move |this, cx| {
                let mut seen = entries::changes();
                loop {
                    cx.background_executor().timer(POLL).await;
                    let now = entries::changes();
                    if now != std::mem::replace(&mut seen, now) && this.update(cx, |d, cx| d.follow(cx)).is_err() {
                        return;
                    }
                }
            })
        });
        cx.notify();
    }

    fn follow(&self, cx: &mut Context<Self>) {
        let scroll = &self.console.scroll;
        if scroll.max_offset().y + scroll.offset().y < px(FOLLOWS) {
            scroll.scroll_to_bottom();
        }
        cx.notify();
    }

    fn reveal(&mut self, id: u64, cx: &mut Context<Self>) {
        let all = entries::all();
        let Some(entry) = all.iter().find(|e| e.id == id) else { return };
        let c = &mut self.console;
        let mut shows = c.shows();
        if !shows[Severity::of(entry.level) as usize] {
            shows[Severity::of(entry.level) as usize] = true;
            c.show = Some(shows);
        }
        c.expanded.insert(id);
        c.revealed = Some(id);
        if let Some(at) = c.rows(all).iter().position(|e| e.id == id) {
            c.scroll.scroll_to_item(at);
        }
        cx.notify();
    }

    fn filter(&mut self, severity: Severity, cx: &mut Context<Self>) {
        let mut shows = self.console.shows();
        shows[severity as usize] = !shows[severity as usize];
        self.console.show = Some(shows);
        cx.notify();
    }

    fn expand(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.console.expanded.remove(&id) {
            self.console.expanded.insert(id);
        }
        cx.notify();
    }

    fn clear_console(&mut self, cx: &mut Context<Self>) {
        entries::clear();
        self.console.expanded.clear();
        self.console.revealed = None;
        cx.notify();
    }

    /// Everything the filters show, or one entry, as the log file has it.
    fn copy_console(&mut self, what: Copied, cx: &mut Context<Self>) {
        let rows = self.console.rows(entries::all());
        let lines: Vec<String> =
            rows.iter().filter(|e| what == Copied::All || what == Copied::One(e.id)).map(Entry::line).collect();
        cx.write_to_clipboard(ClipboardItem::new_string(lines.join("\n")));
        self.console.copied = Some(what);
        self.console._copied = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED).await;
            let _ = this.update(cx, |d, cx| {
                d.console.copied = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn console_view(&self, t_: &Theme, cx: &mut Context<Self>) -> Option<Div> {
        let c = &self.console;
        if !c.open {
            return None;
        }
        let all = entries::all();
        let (counts, shows) = (counts(&all), c.shows());
        let rows = c.rows(all);
        let copied_all = c.copied == Some(Copied::All);
        let bar = div().flex().flex_wrap().items_center().gap(px(S_2));
        let header = bar
            .child(text(t_, FS_BODY).font_weight(W_SEMIBOLD).flex_1().child(t("console.title")))
            .child(
                Button::new("console-copy", t(if copied_all { "console.copied" } else { "console.copyAll" }))
                    .size(Size::Pref)
                    .icon(if copied_all { "check" } else { "copy" })
                    .disabled(rows.is_empty())
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.copy_console(Copied::All, cx))),
            )
            .child(
                Button::new("console-clear", t("console.clear"))
                    .size(Size::Pref)
                    .icon("cleanUp")
                    .disabled(counts == [0; 3])
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.clear_console(cx))),
            )
            .child(Button::new("console-folder", t("diag.openLogFolder")).size(Size::Pref).icon("open").on_click(
                |_, _, cx| {
                    if let Some(dir) = logfile::log_dir() {
                        cx.reveal_path(&logfile::generation(&dir, 0));
                    }
                },
            ))
            .child(
                IconButton::new("console-close", "close")
                    .card()
                    .size(14.)
                    .title(t("common.close"))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.toggle_console(cx))),
            );
        let filters = Severity::ALL.map(|s| {
            Button::new(s.id(), tr!("console.filter", level = s.id(), n = counts[s as usize] as i64))
                .size(Size::Pref)
                .icon(s.icon())
                .selected(shows[s as usize])
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.filter(s, cx)))
        });
        let empty =
            rows.is_empty().then(|| text(t_, FS_SMALL).p(px(S_2)).text_color(t_.text_mute).child(t("console.empty")));
        let lines = div()
            .id("console-lines")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&c.scroll)
            .children(rows.iter().map(|e| self.entry_view(t_, e, cx)))
            .children(empty);
        let card = solid_card(t_)
            .w(px(760.))
            .max_w_full()
            .h(px(320.))
            .p(px(S_3))
            .gap(px(S_2))
            .bg(t_.float_bg_solid)
            .occlude()
            .child(header)
            .child(div().flex().flex_wrap().gap(px(S_2)).children(filters))
            .child(reach::pane(&c.scroll, lines));
        let at = div().absolute().left(px(S_3)).right(px(S_3)).bottom(px(S_3)).flex().justify_center();
        Some(at.child(reach::section(card)))
    }

    fn entry_view(&self, t_: &Theme, e: &Entry, cx: &mut Context<Self>) -> Stateful<Div> {
        let (id, whole) = (e.id, self.console.expanded.contains(&e.id));
        let severity = Severity::of(e.level);
        let color = match severity {
            Severity::Error => t_.error,
            Severity::Warning => t_.warn,
            Severity::Info => t_.text_dim,
        };
        let copied = self.console.copied == Some(Copied::One(id));
        let part = |name: &'static str| ElementId::NamedInteger(name.into(), id);
        let mono = || div().font_family(MONO_FONT).text_size(px(FS_MICRO));
        let message = if whole { e.text.clone() } else { e.text.lines().next().unwrap_or_default().to_owned() };
        let source = whole.then(|| mono().text_color(t_.text_mute).child(e.source.clone()));
        div()
            .id(part("console-entry"))
            .flex()
            .items_start()
            .gap(px(S_2))
            .px(px(S_1))
            .rounded(px(R_MD))
            .squircle()
            .when(self.console.revealed == Some(id), |d| d.bg(t_.accent_wash))
            .child(
                div()
                    .id(part("console-row"))
                    .flex_1()
                    .min_w_0()
                    .py(px(S_1))
                    .flex()
                    .items_start()
                    .gap(px(S_2))
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.expand(id, cx)))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(S_2))
                            .child(mono().text_color(t_.text_mute).child(clock(e.at)))
                            .child(icon(severity.icon(), 14., color)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(mono().text_color(color).when(!whole, |d| d.truncate()).child(message))
                            .children(source),
                    ),
            )
            .child(
                div().py(px(S_1)).child(
                    Button::new(part("console-more"), t(if whole { "console.less" } else { "console.more" }))
                        .variant(Variant::Link)
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.expand(id, cx))),
                ),
            )
            .child(
                IconButton::new(part("console-copy-one"), if copied { "check" } else { "copy" })
                    .card()
                    .size(14.)
                    .title(t(if copied { "console.copied" } else { "console.copyEntry" }))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.copy_console(Copied::One(id), cx))),
            )
    }
}

/// The time since the start, `1:02:03`.
fn clock(at: Duration) -> String {
    let s = at.as_secs();
    if s < 3600 {
        format!("{}:{:02}", s / 60, s % 60)
    } else {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    }
}
