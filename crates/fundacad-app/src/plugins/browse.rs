//! Preferences, Plugins, Get plugins: the published plugins from [`catalog`], searchable, each with what it asks for
//! and Install, Installed, Update or Incompatible. The list is fetched only when the tab opens or Refresh is pressed.
//! An install downloads off the UI thread, then goes through the same consent as an opened file.

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};

use super::catalog::{self, Entry, Fail, Index, State};
use super::icons;
use crate::i18n::{t, tr};
use crate::overlay::{self, Toast};
use crate::theme::{Theme, FS_MICRO, FS_SMALL, S_0, S_2, S_3, W_SEMIBOLD};
use crate::ui::button::Size;
use crate::ui::{follow_language, text, Button, Control as _, Field, PrefsCard, Variant};

#[derive(Default)]
struct Browse {
    showing: bool,
    fetched: bool,
    loading: bool,
    index: Option<Index>,
    /// The index shown is the cached copy.
    stale: bool,
    fail: Option<Fail>,
    downloading: Option<String>,
    search: Option<(Entity<InputState>, Subscription)>,
    /// The language the search field's placeholder reads in.
    search_language: String,
    address: Option<(Entity<InputState>, Subscription)>,
}

impl Global for Browse {}

pub fn showing(cx: &mut App) -> bool {
    cx.default_global::<Browse>().showing
}

/// Turns to Get plugins or back to the installed list. The list is fetched the first time it is drawn.
pub fn show(on: bool, cx: &mut App) {
    cx.default_global::<Browse>().showing = on;
    cx.refresh_windows();
}

fn refresh(_: &mut Window, cx: &mut App) {
    let b = cx.default_global::<Browse>();
    if b.loading {
        return;
    }
    b.loading = true;
    b.fetched = true;
    let url = catalog::index_url();
    let dir = crate::settings::config_dir();
    // Spawned on the app, not the window, so the flags are cleared whatever happens to the window meanwhile.
    cx.spawn(async move |cx| {
        let got = cx
            .background_spawn(async move {
                match catalog::fetch_index(&url, dir.as_deref()) {
                    Ok(i) => (Some(i), None, false),
                    Err(f) => (dir.as_deref().and_then(catalog::cached), Some(f), true),
                }
            })
            .await;
        cx.update(|cx| {
            let b = cx.default_global::<Browse>();
            b.loading = false;
            let (index, fail, stale) = got;
            if index.is_some() || b.index.is_none() {
                b.index = index;
                b.stale = stale;
            }
            b.fail = fail;
            cx.refresh_windows();
        });
    })
    .detach();
}

fn busy(cx: &mut App) {
    overlay::toast(cx, Toast::info(t("plugins.browse.busy")));
}

fn install(e: Entry, window: &mut Window, cx: &mut App) {
    let Some(config) = crate::settings::config_dir() else { return };
    if cx.default_global::<Browse>().downloading.is_some() {
        return;
    }
    if super::manager::pending(cx) {
        return busy(cx);
    }
    cx.default_global::<Browse>().downloading = Some(e.id.clone());
    cx.refresh_windows();
    let index = catalog::index_url();
    let handle = window.window_handle();
    cx.spawn(async move |cx| {
        let name = e.name.clone();
        let got = cx.background_spawn(async move { catalog::download(&e, &index, &config) }).await;
        cx.update(|cx| {
            cx.default_global::<Browse>().downloading = None;
            match got {
                Ok(_) if super::manager::pending(cx) => busy(cx),
                Ok(path) => {
                    if handle.update(cx, |_, w, cx| super::manager::open_package(&path, w, cx)).is_err() {
                        log::warn!("the window closed while a plugin was downloaded");
                    }
                }
                Err(d) => {
                    overlay::toast(cx, Toast::error(tr!("plugins.browse.downloadFailed", name = name, detail = d)))
                }
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

fn input(
    slot: fn(&mut Browse) -> &mut Option<(Entity<InputState>, Subscription)>,
    make: impl FnOnce(&mut Window, &mut Context<InputState>) -> InputState,
    on: impl Fn(&Entity<InputState>, &InputEvent, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    if let Some((i, _)) = slot(cx.default_global::<Browse>()) {
        return i.clone();
    }
    let i = cx.new(|cx| make(window, cx));
    let sub = cx.subscribe(&i, move |i, e: &InputEvent, cx| on(&i, e, cx));
    *slot(cx.default_global::<Browse>()) = Some((i.clone(), sub));
    i
}

fn search_input(window: &mut Window, cx: &mut App) -> Entity<InputState> {
    let search = input(
        |b| &mut b.search,
        |w, cx| InputState::new(w, cx).placeholder(t("plugins.browse.search")),
        |_, e, cx| {
            if matches!(e, InputEvent::Change) {
                cx.refresh_windows();
            }
        },
        window,
        cx,
    );
    let shown = cx.default_global::<Browse>().search_language.clone();
    if let Some(now) = follow_language(&search, &shown, "plugins.browse.search", window, cx) {
        cx.default_global::<Browse>().search_language = now;
    }
    search
}

fn address_input(window: &mut Window, cx: &mut App) -> Entity<InputState> {
    input(
        |b| &mut b.address,
        |w, cx| {
            let mut s = InputState::new(w, cx).placeholder(catalog::default_index());
            let stored = crate::settings::read::<String>(catalog::INDEX_KEY).unwrap_or_default();
            s.set_value(stored, w, cx);
            s
        },
        |i, e, cx| {
            if matches!(e, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                let v = i.read(cx).value().trim().to_string();
                if crate::settings::read::<String>(catalog::INDEX_KEY).unwrap_or_default() != v {
                    crate::settings::write(catalog::INDEX_KEY, &v);
                    cx.default_global::<Browse>().fetched = false;
                }
            }
        },
        window,
        cx,
    )
}

/// What an intent from the list lets a plugin do, in the consent's words.
pub fn intent(g: &str) -> String {
    match g {
        "input.remap" | "process.spawn" => t(&format!("plugins.grant.{g}")),
        // The list does not say whether a plugin has geometry, which may read any file.
        "files.read" => t("plugins.grant.files.read.any"),
        g if super::manifest::GRANTS.contains(&g) => t(&format!("plugins.grant.{g}.can")),
        g => g.to_owned(),
    }
}

fn caption(t_: &Theme, s: impl Into<SharedString>) -> Div {
    text(t_, FS_MICRO).text_color(t_.text_mute).child(s.into())
}

fn card(t_: &Theme, e: &Entry, state: State, busy: bool, last: bool) -> AnyElement {
    let id = |s: &str| SharedString::from(format!("browse-{s}-{}", e.id));
    let button = match state {
        _ if busy => Button::new(id("act"), t("plugins.browse.downloading")).variant(Variant::Secondary).disabled(true),
        State::Install => Button::new(id("act"), t("plugins.install")).icon("import").primary(),
        State::Update => Button::new(id("act"), t("plugins.browse.update")).icon("sync").primary(),
        State::Installed => Button::new(id("act"), t("plugins.browse.installed"))
            .icon("check")
            .variant(Variant::Secondary)
            .disabled(true),
        State::Incompatible => Button::new(id("act"), t("plugins.browse.incompatible"))
            .icon("warning")
            .variant(Variant::Secondary)
            .disabled(true),
    }
    .size(Size::Pref);
    let button = if matches!(state, State::Install | State::Update) && !busy {
        let e = e.clone();
        button.on_click(move |_, w, cx| install(e.clone(), w, cx))
    } else {
        button
    };
    let mut about = vec![tr!("plugins.version", version = e.version.clone())];
    about.extend(e.author.clone().map(|a| tr!("plugins.candidate.author", author = a)));
    if state == State::Incompatible {
        about.push(tr!("plugins.browse.needsApi", api = e.host_api.clone()));
    }
    let asks = (!e.intents.is_empty()).then(|| {
        div()
            .flex()
            .flex_col()
            .gap(px(S_0))
            .child(text(t_, FS_MICRO).font_weight(W_SEMIBOLD).text_color(t_.text_dim).child(t("plugins.browse.asks")))
            .children(
                e.intents
                    .iter()
                    .map(|g| text(t_, FS_MICRO).text_color(t_.text_dim).child(format!("\u{2022} {}", intent(g)))),
            )
    });
    div()
        .flex()
        .flex_col()
        .gap(px(S_2))
        .py(px(S_3))
        .when(!last, |d| d.border_b_1().border_color(t_.line))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(S_3))
                .child(icons::tile(t_, &icons::mark(&e.id), false))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(S_0))
                        .child(text(t_, FS_SMALL).font_weight(W_SEMIBOLD).child(e.name.clone()))
                        .child(text(t_, FS_MICRO).text_color(t_.text_dim).child(e.summary.clone()))
                        .child(caption(t_, about.join(" \u{b7} "))),
                )
                .child(button),
        )
        .children(asks)
        .into_any_element()
}

/// The installed version of each id, from what the host found.
fn installed(cx: &App) -> Vec<(String, String)> {
    super::found(cx).into_iter().map(|f| (f.manifest.id, f.manifest.version)).collect()
}

fn status(t_: &Theme, b: &Browse) -> Option<AnyElement> {
    let when = || b.index.as_ref().and_then(|i| i.generated.clone()).unwrap_or_default();
    let line = match (&b.fail, b.loading, b.stale && b.index.is_some()) {
        (_, true, _) => caption(t_, t("plugins.browse.loading")),
        (Some(Fail::Offline(_)), _, true) => {
            text(t_, FS_MICRO).text_color(t_.warn).child(tr!("plugins.browse.offlineCached", when = when()))
        }
        (Some(Fail::Offline(_)), _, false) => text(t_, FS_MICRO).text_color(t_.warn).child(t("plugins.browse.offline")),
        (Some(f), _, true) => text(t_, FS_MICRO).text_color(t_.warn).child(tr!(
            "plugins.browse.errorCached",
            detail = f.detail().to_owned(),
            when = when()
        )),
        (Some(f), _, false) => {
            text(t_, FS_MICRO).text_color(t_.error).child(tr!("plugins.browse.error", detail = f.detail().to_owned()))
        }
        (None, false, _) => return None,
    };
    Some(line.into_any_element())
}

/// The Get plugins cards: the list, then where it is read from.
pub fn view(t_: &Theme, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let search = search_input(window, cx);
    let address = address_input(window, cx);
    let query = search.read(cx).value().to_string();
    let b = cx.default_global::<Browse>();
    if b.showing && !b.fetched && !b.loading {
        window.defer(cx, refresh);
    }
    let have = installed(cx);
    let b = cx.default_global::<Browse>();
    let loading = b.loading;
    let refresh_btn = Button::new("plugins-browse-refresh", t("plugins.browse.refresh"))
        .icon("sync")
        .size(Size::Pref)
        .variant(Variant::Secondary)
        .disabled(loading)
        .on_click(|_, w, cx| refresh(w, cx));
    let bar = div()
        .flex()
        .items_center()
        .gap(px(S_2))
        .child(Field::new("plugins-browse-search").input(search))
        .child(refresh_btn);
    let entries: Vec<(Entry, State)> = b
        .index
        .iter()
        .flat_map(|i| i.plugins.iter())
        .filter(|e| catalog::matches(e, &query))
        .map(|e| {
            let at = have.iter().find(|(id, _)| super::manifest::same_id(id, &e.id)).map(|(_, v)| v.as_str());
            (e.clone(), catalog::state(e, at))
        })
        .collect();
    let empty = match &b.index {
        Some(i) if i.plugins.is_empty() => Some(t("plugins.browse.empty")),
        Some(_) if entries.is_empty() => Some(t("plugins.browse.noMatch")),
        _ => None,
    };
    let n = entries.len();
    let busy = b.downloading.clone();
    let rows: Vec<AnyElement> = entries
        .iter()
        .enumerate()
        .map(|(i, (e, s))| card(t_, e, *s, busy.as_deref() == Some(e.id.as_str()), i + 1 == n))
        .collect();
    let list = PrefsCard::new("pc-plugins-browse", t("plugins.browse.title"))
        .hint(t("plugins.browse.hint"))
        .child(bar)
        .children(status(t_, b))
        .children(empty.map(|s| text(t_, FS_SMALL).text_color(t_.text_dim).child(s)))
        .child(div().flex().flex_col().children(rows));
    let source = PrefsCard::new("pc-plugins-source", t("plugins.browse.source"))
        .hint(t("plugins.browse.sourceHint"))
        .child(div().flex().child(Field::new("plugins-browse-source").input(address)));
    vec![list.into_any_element(), source.into_any_element()]
}

#[cfg(test)]
#[path = "browse_tests.rs"]
mod tests;
