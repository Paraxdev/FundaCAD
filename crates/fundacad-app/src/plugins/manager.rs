//! Preferences, Plugins, FundaCAD 1's PluginsSection on the kit: each plugin with its switch, Remove and what it uses,
//! then Add a plugin, where an opened or dropped `.fplugin` waits for consent. The `plugins` command opens the page.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::package::{self, Candidate, Trust};
use super::{calls, icons, ledger, Found, Manifest};
use crate::commands::Group;
use crate::files::dialog::file_dialog;
use crate::i18n::{self, t, tr, Label};
use crate::motion::{self, mix, Transition};
use crate::overlay::{self, Choice, Toast};
use crate::theme::{Theme, FS_MICRO, FS_SMALL, R_MD, R_PILL, S_2, S_3, W_SEMIBOLD};
use crate::ui::button::Size;
use crate::ui::compact::{self, TARGET};
use crate::ui::{text, Button, Checkbox, Control as _, Variant};

/// The `.fplugin` files the app was started with, opened once the window is up.
static AT_START: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

pub fn open_at_start(paths: Vec<PathBuf>) {
    *AT_START.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = paths;
}

#[cfg(test)]
#[path = "manager_tests.rs"]
mod tests;

#[derive(Default)]
struct Page {
    candidate: Option<Candidate>,
    /// Packages to be read and asked about after `candidate`.
    waiting: VecDeque<PathBuf>,
    /// The package being read off the UI thread, then the one asked about.
    asking: Option<PathBuf>,
    /// The id whose list of what it uses is open.
    showing: Option<String>,
    /// The ids whose settings are open.
    expanded: Vec<String>,
}

impl Global for Page {}

pub fn install(window: &mut Window, cx: &mut App) {
    crate::commands::register(cx, "plugins", Label::Key("plugins.command"), Group::Tools, |w, cx| {
        crate::prefs::open_at(crate::prefs::Page::Plugins, w, cx)
    });
    if let Some(root) = super::user_root() {
        package::sweep(&root);
    }
    // FUNDA_PANEL=plugins opens it at start, plugins-browse on Get plugins, for captures.
    let panel = std::env::var("FUNDA_PANEL").unwrap_or_default();
    if panel == "plugins" || panel == "plugins-browse" {
        super::browse::show(panel == "plugins-browse", cx);
        window.defer(cx, |w, cx| crate::prefs::open_at(crate::prefs::Page::Plugins, w, cx));
    }
    let start = std::mem::take(&mut *AT_START.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    if !start.is_empty() {
        window.defer(cx, move |w, cx| open_packages(start, w, cx));
    }
}

/// The `plugin:` step of a shot.
#[cfg(feature = "shot")]
pub fn for_shot(spec: &str, window: &mut Window, cx: &mut App) {
    let parts: Vec<&str> = spec.split(',').collect();
    let [id, surface, node] = parts[..] else {
        cx.default_global::<Page>().showing = Some(parts[0].to_owned());
        crate::prefs::open_at(crate::prefs::Page::Plugins, window, cx);
        let down = parts.get(1).and_then(|d| d.parse().ok()).unwrap_or(0.);
        return crate::prefs::scroll_for_shot(down, cx);
    };
    let Some(r) = super::running::running(cx, id) else { return log::error!("shot: {id} is not running") };
    let (surface, node) = (surface.to_owned(), node.to_owned());
    let press = super::logic::UiEvent { surface, node, action: "press".into(), value: "null".into() };
    super::running::send(&r, super::logic::Event::Ui(press), cx);
}

pub fn open_package(path: &Path, window: &mut Window, cx: &mut App) {
    open_packages(vec![path.to_owned()], window, cx);
}

/// Shows the consent of each package on Preferences, Plugins, one after the other. Nothing is installed or run.
pub fn open_packages(paths: Vec<PathBuf>, window: &mut Window, cx: &mut App) {
    let page = cx.default_global::<Page>();
    for path in paths {
        if page.asking.as_ref() != Some(&path) && !page.waiting.contains(&path) {
            page.waiting.push_back(path);
        }
    }
    crate::prefs::open_at(crate::prefs::Page::Plugins, window, cx);
    read_next(cx);
}

/// Reads the next package off the UI thread once the one before is answered.
fn read_next(cx: &mut App) {
    cx.refresh_windows();
    let Some(root) = super::user_root() else { return };
    let page = cx.default_global::<Page>();
    if page.asking.is_some() {
        return;
    }
    let Some(path) = page.waiting.pop_front() else { return };
    page.asking = Some(path.clone());
    let name = crate::files::drop::file_name(&path);
    let natives = super::native_ids();
    cx.spawn(async move |cx| {
        let read = cx
            .background_spawn(async move {
                std::fs::create_dir_all(&root)
                    .map_err(|e| e.to_string())
                    .and_then(|_| package::inspect(&path, &root, &natives))
            })
            .await;
        cx.update(|cx| {
            match read {
                Ok(c) => {
                    let taken = package::taken(&c.manifest, &super::found(cx));
                    cx.default_global::<Page>().candidate = Some(Candidate { taken, ..c });
                }
                Err(e) => {
                    cx.default_global::<Page>().asking = None;
                    let detail = format!("{name}: {e}");
                    overlay::toast(cx, Toast::error(tr!("plugins.toast.readFailed", detail = detail)));
                }
            }
            read_next(cx);
        });
    })
    .detach();
}

fn choose_file(window: &mut Window, cx: &mut App) {
    let dialog = file_dialog(window).add_filter(t("plugins.bundleFilter"), &[package::EXT]);
    window
        .spawn(cx, async move |cx| {
            let Some(picked) = dialog.pick_file().await else { return };
            let path = picked.path().to_path_buf();
            let _ = cx.update(|w, cx| open_package(&path, w, cx));
        })
        .detach();
}

/// The package asked about, which makes room for the next.
fn answered(cx: &mut App) -> Option<Candidate> {
    let page = cx.default_global::<Page>();
    let candidate = page.candidate.take()?;
    page.asking = None;
    Some(candidate)
}

fn accept(cx: &mut App) {
    let Some(c) = answered(cx) else { return };
    let name = display_name(&c.manifest);
    match package::install(&c) {
        Ok(_) => {
            // Nothing says that this one is by the author of the one the person trusted before.
            if c.replaces.is_some() && !matches!(c.trust, Trust::Official | Trust::Known { .. }) {
                let ledger = ledger::of(&c.manifest.id, cx);
                ledger::lock(&ledger).ask_again();
            }
            // One that runs keeps the logic and the grants it was started with.
            super::running::stop(&c.manifest.id, cx);
            let mut types = super::feature_types(&c.manifest.id, cx);
            types.extend(c.manifest.feature_types.iter().cloned());
            super::rescan(cx, None);
            super::rebuild_steps(&types, cx);
            let key = if c.replaces.is_some() { "plugins.toast.updated" } else { "plugins.toast.installed" };
            overlay::toast(cx, Toast::info(tr!(key, name = name)));
        }
        Err(e) => overlay::toast(cx, Toast::error(tr!("plugins.toast.installFailed", name = name, detail = e))),
    }
    read_next(cx);
}

fn cancel(cx: &mut App) {
    if let Some(c) = answered(cx) {
        package::discard(&c);
    }
    read_next(cx);
}

pub(super) fn remove(dir: PathBuf, id: String, name: String, window: &mut Window, cx: &mut App) {
    let mut choices = if super::running::keeps_settings(&id) {
        vec![
            Choice::danger(t("plugins.remove")).icon("trash").hint(t("plugins.remove.bodyKeep")),
            Choice::danger(t("plugins.remove.forget")).icon("trash").hint(t("plugins.remove.bodyForget")),
        ]
    } else {
        vec![Choice::danger(t("plugins.remove")).icon("trash").hint(t("plugins.remove.body"))]
    };
    let cancel = choices.len();
    choices.push(Choice::plain(t("plugins.cancel")));
    let rx = overlay::confirm(window, cx, tr!("plugins.remove.title", name = name.clone()), choices);
    window
        .spawn(cx, async move |cx| {
            let Some(picked) = rx.recv().await.ok().flatten().filter(|&i| i < cancel) else { return };
            let _ = cx.update(|_, cx| match package::uninstall(&dir) {
                Ok(()) => {
                    let types = super::feature_types(&id, cx);
                    super::rescan(cx, Some(&id));
                    super::rebuild_steps(&types, cx);
                    ledger::forget(&id, cx);
                    if picked == 1 {
                        if let Err(e) = super::reset_settings(cx, &id) {
                            overlay::toast(
                                cx,
                                Toast::error(tr!("plugins.reset.failed", name = name.clone(), detail = e)),
                            );
                        }
                    }
                    overlay::toast(cx, Toast::info(tr!("plugins.toast.removed", name = name)));
                }
                Err(e) => overlay::toast(cx, Toast::error(tr!("plugins.toast.removeFailed", name = name, detail = e))),
            });
        })
        .detach();
}

fn ask_reset(id: String, name: String, window: &mut Window, cx: &mut App) {
    let choices = vec![
        Choice::danger(t("plugins.reset.action")).icon("history").hint(t("plugins.reset.body")),
        Choice::plain(t("plugins.cancel")),
    ];
    let rx = overlay::confirm(window, cx, tr!("plugins.reset.title", name = name.clone()), choices);
    window
        .spawn(cx, async move |cx| {
            if rx.recv().await.ok().flatten() != Some(0) {
                return;
            }
            let _ = cx.update(|_, cx| {
                let toast = match super::reset_settings(cx, &id) {
                    Ok(()) => Toast::info(tr!("plugins.reset.done", name = name)),
                    Err(e) => Toast::error(tr!("plugins.reset.failed", name = name, detail = e)),
                };
                overlay::toast(cx, toast);
            });
        })
        .detach();
}

fn display_name(m: &Manifest) -> String {
    m.name_in(&i18n::language()).to_owned()
}

fn summary(m: &Manifest) -> String {
    m.translations.get(&i18n::language()).and_then(|t| t.summary.clone()).unwrap_or_else(|| m.summary.clone())
}

/// What a plugin can and cannot reach, FundaCAD 1's describeGrants.
pub fn describe(m: &Manifest) -> (Vec<String>, Vec<String>) {
    let (mut can, mut cannot) = (Vec::new(), Vec::new());
    for g in super::manifest::GRANTS {
        let held = m.grants.iter().any(|h| h == g);
        match (g, held) {
            // The engine opens any path a geometry component names, picked or not.
            ("files.read", true) if m.geometry_wasm.is_some() => can.push(t("plugins.grant.files.read.any")),
            ("network", true) => can.push(tr!("plugins.grant.network.hosts", hosts = m.hosts.join(", "))),
            ("input.remap" | "process.spawn", true) => can.push(t(&format!("plugins.grant.{g}"))),
            (_, true) => can.push(t(&format!("plugins.grant.{g}.can"))),
            ("device.input" | "document.write" | "network" | "network.local", false) => {
                cannot.push(t(&format!("plugins.grant.{g}.cannot")))
            }
            _ => {}
        }
    }
    (can, cannot)
}

fn trust_line(c: &Candidate) -> (String, bool) {
    match &c.trust {
        Trust::Official => (t("plugins.trust.official"), false),
        Trust::Known { fingerprint } => (tr!("plugins.trust.known", key = fingerprint.clone()), false),
        Trust::NewKey { fingerprint } => (tr!("plugins.trust.newKey", key = fingerprint.clone()), true),
        Trust::Unsigned => (t("plugins.trust.unsigned"), true),
    }
}

fn caption(t_: &Theme, s: impl Into<SharedString>) -> Div {
    text(t_, FS_MICRO).text_color(t_.text_mute).child(s.into())
}

fn bullets(t_: &Theme, head: String, lines: Vec<String>) -> Option<AnyElement> {
    (!lines.is_empty()).then(|| {
        let rows = lines.into_iter().map(|l| text(t_, FS_SMALL).text_color(t_.text_dim).child(format!("\u{2022} {l}")));
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(text(t_, FS_SMALL).font_weight(W_SEMIBOLD).child(head))
            .children(rows)
            .into_any_element()
    })
}

/// It can, it cannot and the sandbox note, the body of a consent and of What it uses.
fn uses(t_: &Theme, m: &Manifest, can_head: String, core: bool) -> Div {
    let (can, cannot) = describe(m);
    let note = if core { t("plugins.sandbox.core") } else { t("plugins.sandbox.package") };
    div()
        .flex()
        .flex_col()
        .gap(px(S_2))
        .p(px(S_3))
        .rounded(px(R_MD))
        .squircle()
        .bg(t_.raised)
        .children(bullets(t_, can_head, can))
        .children(bullets(t_, t("plugins.itCannot"), cannot))
        .child(caption(t_, note))
        .when(!core && ledger::asks(m), |d| d.child(caption(t_, t("plugins.sandbox.asks"))))
}

/// A pill switch, on to the right.
pub fn switch(t: &Theme, id: impl Into<ElementId>, on: bool) -> Transition<Stateful<Div>> {
    let (track_off, track_on, knob_off, knob_on) = (t.raised_2, t.accent, t.text_dim, t.on_accent);
    let id = id.into();
    let el =
        div().id(id.clone()).w(px(30.)).h(px(16.)).flex_none().flex().items_center().px(px(2.)).rounded(px(R_PILL));
    // `.ui-switch-knob`: a 14px slide on --t-fast, the track and knob colours with it.
    motion::toggle(id, on, el, move |d, m| {
        d.bg(mix(track_off, track_on, m.on)).child(
            div().size(px(12.)).rounded(px(R_PILL)).squircle().left(px(14. * m.on)).bg(mix(knob_off, knob_on, m.on)),
        )
    })
}

/// The folder Remove deletes: only a package's, never core code or a checkout's.
fn removable(f: &Found) -> Option<PathBuf> {
    f.dir.clone().filter(|d| !f.native && d.join("installed.json").is_file())
}

fn toggle_in(list: &mut Vec<String>, id: &str) {
    match list.iter().position(|s| s == id) {
        Some(i) => {
            list.remove(i);
        }
        None => list.push(id.to_owned()),
    }
}

fn row(t_: &Theme, f: &Found, last: bool, cx: &mut App) -> AnyElement {
    let m = &f.manifest;
    let id = m.id.clone();
    let name = display_name(m);
    let on = super::enabled(cx, &id);
    let page = cx.default_global::<Page>();
    let showing = page.showing.as_deref().is_some_and(|s| super::manifest::same_id(s, &id));
    let open = page.expanded.iter().any(|s| super::manifest::same_id(s, &id));
    let has_settings = super::settings_of(&id).is_some() || super::has_settings(cx, &id);
    let settings = if open && on {
        match super::settings_of(&id) {
            Some(draw) => Some(draw(t_, cx)),
            None => super::settings(cx, &id, t_),
        }
    } else {
        None
    };
    let rid = |s: &str| SharedString::from(format!("plugin-{s}-{id}"));
    let reset = (settings.is_some() && super::resets(&id)).then(|| {
        let (id, name) = (id.clone(), name.clone());
        div().flex().child(
            Button::new(rid("reset"), t("plugins.reset"))
                .icon("history")
                .size(Size::Pref)
                .variant(Variant::Secondary)
                .on_click(move |_, w, cx| ask_reset(id.clone(), name.clone(), w, cx)),
        )
    });
    let mut controls = div().flex().items_center().gap(px(S_2)).flex_none();
    if has_settings {
        let id = id.clone();
        controls = controls.child(
            Button::new(rid("settings"), t("plugins.settings"))
                .icon("settings")
                .size(Size::Pref)
                .variant(Variant::Secondary)
                .selected(open)
                .on_click(move |_, _, cx| {
                    toggle_in(&mut cx.default_global::<Page>().expanded, &id);
                    cx.refresh_windows();
                }),
        );
    }
    let flip = id.clone();
    controls =
        controls.child(Checkbox::new(rid("on"), on).on_click(move |_, _, cx| super::set_enabled(cx, &flip, !on)));
    if let Some(dir) = removable(f) {
        let name = name.clone();
        let id = id.clone();
        controls = controls.child(
            Button::new(rid("remove"), t("plugins.remove"))
                .icon("trash")
                .size(Size::Pref)
                .variant(Variant::Danger)
                .on_click(move |_, w, cx| remove(dir.clone(), id.clone(), name.clone(), w, cx)),
        );
    }
    let fingers = |d: Div| d.when(compact::on(), |d| d.min_h(px(TARGET)).items_center());
    let head = fingers(div().flex().items_start())
        .gap(px(S_3))
        .child(icons::tile(t_, &icons::mark(&id), !on))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(2.))
                .child(text(t_, FS_SMALL).font_weight(W_SEMIBOLD).child(name))
                .child(text(t_, FS_MICRO).text_color(t_.text_dim).child(summary(m))),
        )
        .child(controls);
    let origin = if f.native { t("plugins.origin.core") } else { t("plugins.origin.package") };
    let state = [tr!("plugins.version", version = m.version.clone()), origin];
    let uses_label = if showing { t("plugins.uses.hide") } else { t("plugins.uses.show") };
    let flip = id.clone();
    let access = (showing && !f.native).then(|| calls::show::access(m, t_, cx)).flatten();
    let jobs = super::running::running(cx, &id).and_then(|r| calls::show::jobs(&r, "prefs", t_));
    let toggle_uses = Button::new(rid("uses"), uses_label).variant(Variant::Link).on_click(move |_, _, cx| {
        let p = cx.default_global::<Page>();
        p.showing = if showing { None } else { Some(flip.clone()) };
        cx.refresh_windows();
    });
    let state = fingers(div().flex().flex_wrap().items_center())
        .gap(px(S_2))
        .child(div().flex_1().min_w(px(0.)).child(caption(t_, state.join(" \u{b7} "))))
        .child(toggle_uses);
    div()
        .flex()
        .flex_col()
        .gap(px(S_2))
        .py(px(S_3))
        .when(!last, |d| d.border_b_1().border_color(t_.line))
        .child(head)
        .child(state)
        .children(f.problem.clone().map(|p| text(t_, FS_MICRO).text_color(t_.warn).child(p)))
        .children(jobs)
        .when(showing, |d| {
            d.child(uses(t_, m, t("plugins.itCan"), f.native).children(f.engine_part().map(|p| caption(t_, p))))
        })
        .children(access)
        .children(settings)
        .children(reset)
        .into_any_element()
}

pub fn pending(cx: &mut App) -> bool {
    let page = cx.default_global::<Page>();
    page.asking.is_some()
}

/// The installed plugins, core first, or the line saying there are none.
pub fn list(t_: &Theme, cx: &mut App) -> AnyElement {
    let mut found = super::found(cx);
    found.sort_by_key(|f| (!f.native, display_name(&f.manifest).to_lowercase()));
    if found.is_empty() {
        return text(t_, FS_SMALL).text_color(t_.text_dim).child(t("plugins.none")).into_any_element();
    }
    let n = found.len();
    div()
        .flex()
        .flex_col()
        .children(found.iter().enumerate().map(|(i, f)| row(t_, f, i + 1 == n, cx)).collect::<Vec<_>>())
        .into_any_element()
}

/// The file button, then the package waiting for consent. Cancel comes first, as FundaCAD 1 asked.
pub fn add(t_: &Theme, cx: &mut App) -> AnyElement {
    let pick = Button::new("plugins-add-file", t("plugins.add.file"))
        .icon("open")
        .size(Size::Pref)
        .variant(Variant::Secondary)
        .on_click(|_, w, cx| choose_file(w, cx));
    let page = cx.default_global::<Page>();
    let checking = page.asking.is_some() && page.candidate.is_none();
    let waiting: Vec<PathBuf> = page.waiting.iter().cloned().collect();
    let more =
        (!waiting.is_empty()).then(|| tr!("plugins.candidate.more", names = crate::files::drop::names(&waiting)));
    let Some(c) = page.candidate.clone() else {
        return div()
            .flex()
            .items_center()
            .gap(px(S_3))
            .child(pick)
            .when(checking, |d| d.child(caption(t_, t("plugins.checking"))))
            .into_any_element();
    };
    let m = &c.manifest;
    let name = display_name(m);
    let (trust, warn) = trust_line(&c);
    let mut about = vec![tr!("plugins.version", version = m.version.clone())];
    about.extend(m.author.clone().map(|a| tr!("plugins.candidate.author", author = a)));
    about.extend(c.replaces.clone().map(|v| tr!("plugins.candidate.replaces", version = v)));
    let size = format!("{:.1} MB", c.size as f64 / 1_048_576.);
    let digest = package::short_digest(&c.digest);
    let file = tr!("plugins.candidate.file", file = c.file_name.clone(), size = size, digest = digest);
    let buttons = div()
        .flex()
        .justify_end()
        .gap(px(S_2))
        .child(
            Button::new("plugins-candidate-cancel", t("plugins.cancel"))
                .size(Size::Pref)
                .variant(Variant::Secondary)
                .on_click(|_, _, cx| cancel(cx)),
        )
        .child(
            Button::new("plugins-candidate-install", t("plugins.install"))
                .icon("import")
                .size(Size::Pref)
                .primary()
                .on_click(|_, _, cx| accept(cx)),
        );
    let block = div()
        .flex()
        .flex_col()
        .gap(px(S_2))
        .pt(px(S_3))
        .border_t_1()
        .border_color(t_.line)
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(S_3))
                .child(icons::tile(t_, c.mark.as_deref().unwrap_or(icons::GENERIC), false))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(2.))
                        .child(text(t_, FS_SMALL).font_weight(W_SEMIBOLD).child(name.clone()))
                        .child(text(t_, FS_MICRO).text_color(t_.text_dim).child(summary(m)))
                        .child(caption(t_, about.join(" \u{b7} "))),
                ),
        )
        .child(text(t_, FS_SMALL).text_color(if warn { t_.warn } else { t_.text_dim }).child(trust))
        .children(c.taken.iter().map(|(other, names)| {
            let line = tr!("plugins.candidate.taken", other = other.clone(), names = names.join(", "));
            text(t_, FS_SMALL).text_color(t_.warn).child(line)
        }))
        .child(uses(t_, m, tr!("plugins.willCan", name = name), false))
        .child(caption(t_, file))
        .children(more.map(|m| caption(t_, m).debug_selector(|| "plugins-more".into())))
        .child(buttons);
    div().flex().flex_col().gap(px(S_3)).child(div().flex().child(pick)).child(block).into_any_element()
}
