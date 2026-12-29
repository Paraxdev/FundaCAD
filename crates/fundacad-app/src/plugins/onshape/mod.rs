//! FundaCAD.Onshape: File, Import from Onshape link. It exports the part studios a link names as STEP, with the person's
//! own API keys, and imports each with the link as its source. Everything that knows Onshape is in `client`,
//! `translate`, `sign` and `url`, the app lends it HTTPS to the manifest's hosts (`web`) and the credential store
//! (`keystore`), as FundaCAD 1's web.rs and keystore.rs did.

mod client;
#[cfg(test)]
mod fake;
#[cfg(test)]
#[path = "import_tests.rs"]
mod import_tests;
mod keystore;
mod sign;
mod translate;
mod url;
mod web;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use fundacad_client::transfer::import::{import_features, import_fields};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::InputState;
use serde_json::Value;

use super::{Manifest, Native};
use crate::commands::Group;
use crate::i18n::{t, tr};
use crate::overlay::{self, Toast};
use crate::shell::modal::{action, button, danger, modal, note, row};
use crate::theme::{ActiveTheme as _, Theme, FS_SMALL, S_1, S_2, W_SEMIBOLD};
use crate::ui::controls::CHECK_R;
use crate::ui::text;
use crate::viewport::Viewport;
use client::{Client, Error, Keys, Transport, WebRequest, WebResponse};

pub const ID: &str = "FundaCAD.Onshape";
const MANIFEST: &str = include_str!("../../../../../plugins/FundaCAD.Onshape/manifest.json");

pub const NATIVE: Native = Native { manifest: MANIFEST, install, settings: None, reset: None };

struct Ask {
    /// No keys are stored, or the person chose other ones.
    ask_keys: bool,
    remember: bool,
    error: Option<String>,
    stored: Option<Keys>,
}

#[derive(Clone, PartialEq)]
enum KeysState {
    Unknown,
    Loading,
    Stored,
    None,
    Failed(String),
}

struct Busy {
    label: String,
    stop: Arc<AtomicBool>,
    /// The document it was started in, and that document's engine.
    opened: u64,
    engine: Weak<fundacad_client::Client>,
}

pub struct Onshape {
    viewport: WeakEntity<Viewport>,
    ask: Option<Ask>,
    busy: Option<Busy>,
    /// The key store is being read for the dialog, off the UI thread as a keychain may prompt or a bus may hang.
    loading: bool,
    keys: KeysState,
    focus: FocusHandle,
    link: Entity<InputState>,
    access: Entity<InputState>,
    secret: Entity<InputState>,
}

fn downloads_dir() -> Option<PathBuf> {
    crate::settings::config_dir().map(|d| d.join("plugin-data").join(ID).join("downloads"))
}

fn hosts() -> Vec<String> {
    Manifest::parse(MANIFEST).map(|m| m.hosts).unwrap_or_default()
}

/// Ends a request or a wait once Cancel is pressed. A request already sent finishes, and a file it saved is removed.
struct Stoppable<'a> {
    inner: &'a dyn Transport,
    stop: &'a AtomicBool,
}

impl Transport for Stoppable<'_> {
    fn send(&self, req: &WebRequest) -> Result<WebResponse, String> {
        if self.stop.load(Ordering::Relaxed) {
            return Err(t("onshape.error.cancelled"));
        }
        self.inner.send(req)
    }
}

fn with_client<R>(
    web: &dyn Transport,
    keys: &Keys,
    stop: &AtomicBool,
    f: impl FnOnce(&Client) -> Result<R, Error>,
) -> Result<R, Error> {
    let transport = Stoppable { inner: web, stop };
    let sleep = |ms: u64| {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            if stop.load(Ordering::Relaxed) {
                return Err(Error::Cancelled);
            }
            std::thread::sleep(Duration::from_millis(100).min(end - Instant::now()));
        }
        Ok(())
    };
    f(&Client { transport: &transport, keys, sleep: &sleep })
}

fn install(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut App) -> AnyView {
    let view = cx.new(|cx| Onshape::new(viewport, window, cx));
    let v = view.clone();
    super::command(cx, ID, "import-onshape", "onshape.command.import", Group::File, move |window, cx| {
        v.update(cx, |o, cx| o.start(window, cx))
    });
    let v = view.clone();
    super::add_settings(cx, ID, move |t, cx| keys_card(&v, t, cx));
    // FUNDA_PANEL=onshape opens the dialog at start, for captures, as if no keys were stored.
    if std::env::var("FUNDA_PANEL").is_ok_and(|p| p == "onshape") {
        let v = view.clone();
        window.defer(cx, move |window, cx| v.update(cx, |o, cx| o.open(None, window, cx)));
    }
    view.into()
}

impl Onshape {
    fn new(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(viewport, |o, vp, cx| o.end_with_document(vp.read(cx).opened(), cx)).detach();
        Onshape {
            viewport: viewport.downgrade(),
            ask: None,
            busy: None,
            loading: false,
            keys: KeysState::Unknown,
            focus: cx.focus_handle(),
            link: cx.new(|cx| InputState::new(window, cx).placeholder("https://cad.onshape.com/documents/...")),
            access: cx.new(|cx| InputState::new(window, cx)),
            secret: cx.new(|cx| InputState::new(window, cx).masked(true)),
        }
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.ask.is_some() || self.busy.is_some() || self.loading {
            return;
        }
        self.loading = true;
        cx.spawn_in(window, async move |this, cx| {
            // No credential store (a Linux desktop without a secret service): ask each time.
            let stored = cx.background_spawn(async move { keystore::load(ID).ok().flatten() }).await;
            let _ = this.update_in(cx, |o, window, cx| {
                o.loading = false;
                o.open(stored, window, cx);
            });
        })
        .detach();
    }

    fn open(&mut self, stored: Option<Keys>, window: &mut Window, cx: &mut Context<Self>) {
        for s in [&self.link, &self.access, &self.secret] {
            s.update(cx, |s, cx| s.set_value("", window, cx));
        }
        self.ask = Some(Ask { ask_keys: stored.is_none(), remember: true, error: None, stored });
        self.link.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ask) = &mut self.ask else { return };
        let link = match url::parse(&self.link.read(cx).value()) {
            Ok(l) => l,
            Err(bad) => {
                ask.error = Some(t(bad.key()));
                cx.notify();
                return;
            }
        };
        let typed = ask.ask_keys.then(|| Keys {
            access: self.access.read(cx).value().trim().to_owned(),
            secret: self.secret.read(cx).value().trim().to_owned(),
        });
        if typed.as_ref().is_some_and(|k| k.access.is_empty() || k.secret.is_empty()) {
            ask.error = Some(t("onshape.dialog.bothKeys"));
            cx.notify();
            return;
        }
        let Some(ask) = self.ask.take() else { return };
        self.secret.update(cx, |s, cx| s.set_value("", window, cx));
        self.access.update(cx, |s, cx| s.set_value("", window, cx));
        let keys = match typed {
            Some(k) => {
                if ask.remember {
                    self.save_keys(k.clone(), cx);
                }
                k
            }
            None => match ask.stored {
                Some(k) => k,
                None => return,
            },
        };
        self.run_import(link, keys, window, cx);
    }

    fn save_keys(&mut self, keys: Keys, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let saved = cx.background_spawn(async move { keystore::save(ID, &keys) }).await;
            let _ = this.update(cx, |o, cx| {
                match saved {
                    Ok(()) => o.keys = KeysState::Stored,
                    Err(e) => overlay::toast(cx, Toast::warning(tr!("onshape.keysNotSaved", error = e))),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(busy) = &self.busy {
            busy.stop.store(true, Ordering::Relaxed);
        }
        if self.ask.take().is_some() {
            for s in [&self.access, &self.secret] {
                s.update(cx, |s, cx| s.set_value("", window, cx));
            }
        }
        cx.notify();
    }

    fn end_with_document(&mut self, opened: u64, cx: &mut Context<Self>) {
        let Some(busy) = self.busy.take_if(|b| b.opened != opened) else { return };
        busy.stop.store(true, Ordering::Relaxed);
        if let Some(engine) = busy.engine.upgrade() {
            engine.cancel_requests();
        }
        overlay::toast(cx, Toast::info(t("import.stopped")));
        cx.notify();
    }

    fn run_import(&mut self, link: url::Link, keys: Keys, window: &mut Window, cx: &mut Context<Self>) {
        let Some(downloads) = downloads_dir() else { return };
        let web = Arc::new(web::Web { hosts: hosts(), downloads: downloads.clone() });
        self.import_over(web, downloads, link, keys, window, cx);
    }

    fn import_over(
        &mut self,
        web: Arc<dyn Transport + Send + Sync>,
        downloads: PathBuf,
        link: url::Link,
        keys: Keys,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(vp) = self.viewport.upgrade() else { return };
        let Some(engine) = vp.read(cx).session_link(None) else {
            overlay::toast(cx, Toast::error(t("field.problem.noDocument")));
            return;
        };
        let stop = Arc::new(AtomicBool::new(false));
        self.busy = Some(Busy {
            label: t("onshape.busy.reading"),
            stop: stop.clone(),
            opened: vp.read(cx).opened(),
            engine: Arc::downgrade(&engine.client),
        });
        let engine = Arc::downgrade(&engine.client);
        cx.notify();
        let keys = Arc::new(keys);
        cx.spawn_in(window, async move |this, cx| {
            let (w, k, s) = (web.clone(), keys.clone(), stop.clone());
            let studios =
                cx.background_spawn(async move { with_client(&*w, &k, &s, |c| translate::studios_of(c, &link)) }).await;
            let mut failed = studios.as_ref().err().cloned().map(|e| e.text());
            for studio in studios.unwrap_or_default() {
                let label = tr!("onshape.busy.exporting", name = &studio.name);
                if stop.load(Ordering::Relaxed) || this.update(cx, |o, cx| o.label(label, cx)).is_err() {
                    break;
                }
                let (w, k, s, st) = (web.clone(), keys.clone(), stop.clone(), studio.clone());
                let path = cx
                    .background_spawn(async move {
                        let t0 = Instant::now();
                        let now = || t0.elapsed().as_millis() as u64;
                        with_client(&*w, &k, &s, |c| translate::download_step(c, &st, &now, translate::POLL_TIMEOUT_MS))
                    })
                    .await;
                let path = match path {
                    Ok(p) => p,
                    Err(e) => {
                        failed = Some(e.text());
                        break;
                    }
                };
                let (client, file, s) = (engine.clone(), path.to_string_lossy().into_owned(), stop.clone());
                let reply = cx
                    .background_spawn(async move {
                        if s.load(Ordering::Relaxed) {
                            return None;
                        }
                        Some(client.upgrade()?.request("import", import_fields(&file, "step", None)))
                    })
                    .await;
                web::remove_download(&downloads, &path);
                let reply = match reply {
                    Some(Ok(r)) if !stop.load(Ordering::Relaxed) => r,
                    None | Some(Ok(_)) => break,
                    Some(Err(r)) => {
                        if !r.cancelled {
                            failed = Some(r.message);
                        }
                        break;
                    }
                };
                let source = url::source_of(&studio.link());
                let added = cx.update(|_, cx| add_import(&vp, &reply, &source, cx)).unwrap_or(Ok(()));
                if let Err(e) = added {
                    failed = Some(e);
                    break;
                }
            }
            let _ = this.update(cx, |o, cx| {
                o.busy.take_if(|b| Arc::ptr_eq(&b.stop, &stop));
                if let Some(e) = failed.filter(|_| !stop.load(Ordering::Relaxed)) {
                    overlay::toast(cx, Toast::error(tr!("onshape.failed", error = e)));
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn label(&mut self, label: String, cx: &mut Context<Self>) {
        if let Some(busy) = &mut self.busy {
            busy.label = label;
            cx.notify();
        }
    }

    fn refresh_keys(&mut self, cx: &mut Context<Self>) {
        self.keys = KeysState::Loading;
        cx.spawn(async move |this, cx| {
            let state = cx
                .background_spawn(async move {
                    match keystore::load(ID) {
                        Ok(Some(_)) => KeysState::Stored,
                        Ok(None) => KeysState::None,
                        Err(e) => KeysState::Failed(e),
                    }
                })
                .await;
            let _ = this.update(cx, |o, cx| {
                o.keys = state;
                cx.notify();
            });
        })
        .detach();
    }

    fn forget_keys(&mut self, cx: &mut Context<Self>) {
        self.keys = KeysState::Loading;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let forgot = cx.background_spawn(async move { keystore::forget(ID) }).await;
            let _ = this.update(cx, |o, cx| match forgot {
                Ok(()) => o.refresh_keys(cx),
                Err(e) => {
                    o.keys = KeysState::Failed(e);
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

fn add_import(
    vp: &Entity<Viewport>,
    reply: &serde_json::Map<String, Value>,
    source: &str,
    cx: &mut App,
) -> Result<(), String> {
    let features = {
        let doc = vp.read(cx).doc().ok_or_else(|| t("field.problem.noDocument"))?;
        import_features(reply, "step", source, &crate::tools::taken_ids(doc))
    };
    if features.is_empty() {
        return Err(t("import.noGeometry"));
    }
    vp.update(cx, |v, cx| {
        v.edit(
            move |d| {
                let list = d.entry("features").or_insert_with(|| Value::Array(Vec::new()));
                let list = list.as_array_mut().ok_or("the document's features are not a list")?;
                list.extend(features.iter().cloned());
                Ok(())
            },
            cx,
        )
    })
    .map(|_| ())
}

/// Preferences, Plugins: FundaCAD 1's KeysSection, the card that forgets the keys.
fn keys_card(view: &Entity<Onshape>, t_: &Theme, cx: &mut App) -> AnyElement {
    if view.read(cx).keys == KeysState::Unknown {
        view.update(cx, |o, cx| o.refresh_keys(cx));
    }
    let state = view.read(cx).keys.clone();
    let line = match &state {
        KeysState::Stored => t("onshape.keys.stored"),
        KeysState::None => t("onshape.keys.none"),
        KeysState::Failed(e) => e.clone(),
        KeysState::Unknown | KeysState::Loading => String::new(),
    };
    let v = view.clone();
    div()
        .flex()
        .flex_col()
        .gap(px(S_1))
        .mt(px(S_1))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(text(t_, FS_SMALL).font_weight(W_SEMIBOLD).child(t("onshape.keys.title")))
                .when(state == KeysState::Stored, |d| {
                    d.child(
                        danger(t_, "onshape-forget", "trash", t("onshape.keys.forget"), true)
                            .on_click(move |_, _, cx| v.update(cx, |o, cx| o.forget_keys(cx))),
                    )
                }),
        )
        .child(note(t_, line))
        .into_any_element()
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

impl Onshape {
    fn render_ask(&self, t_: &Theme, ask: &Ask, cx: &mut Context<Self>) -> Div {
        let field = |s: &Entity<InputState>| crate::ui::field::boxed(t_, s).text_size(px(FS_SMALL)).flex_1();
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(S_2))
            .child(row(t_, t("onshape.dialog.link"), field(&self.link)))
            .child(note(t_, t("onshape.dialog.linkNote")));
        if ask.ask_keys {
            let remember = ask.remember;
            body = body
                .child(row(t_, t("onshape.dialog.access"), field(&self.access)))
                .child(row(t_, t("onshape.dialog.secret"), field(&self.secret)))
                .child(
                    div()
                        .id("onshape-remember")
                        .flex()
                        .items_center()
                        .gap(px(S_2))
                        .cursor_pointer()
                        .child(check(t_, remember))
                        .child(text(t_, FS_SMALL).child(t("onshape.dialog.remember")))
                        .on_click(cx.listener(|o, _, _, cx| {
                            if let Some(a) = &mut o.ask {
                                a.remember = !a.remember;
                                cx.notify();
                            }
                        })),
                )
                .child(note(t_, t("onshape.dialog.keysNote")));
        } else {
            body = body.child(div().flex().child(
                button(t_, "onshape-other-keys", t("onshape.dialog.otherKeys"), false, true).on_click(cx.listener(
                    |o, _, _, cx| {
                        if let Some(a) = &mut o.ask {
                            a.ask_keys = true;
                            cx.notify();
                        }
                    },
                )),
            ));
        }
        if let Some(e) = &ask.error {
            body = body.child(text(t_, FS_SMALL).text_color(t_.error).child(e.clone()));
        }
        let buttons = vec![
            button(t_, "onshape-cancel", t("common.cancel"), false, true)
                .on_click(cx.listener(|o, _, window, cx| o.cancel(window, cx)))
                .into_any_element(),
            action(t_, "onshape-import", "import", t("onshape.dialog.import"), true, true)
                .on_click(cx.listener(|o, _, window, cx| o.confirm(window, cx)))
                .into_any_element(),
        ];
        let me = cx.entity().downgrade();
        modal(t_, &self.focus, t("onshape.dialog.title"), body, buttons, move |window, cx| {
            let _ = me.update(cx, |o, cx| o.cancel(window, cx));
        })
        .on_key_down(cx.listener(|o, e: &KeyDownEvent, window, cx| {
            if e.keystroke.key == "enter" {
                cx.stop_propagation();
                o.confirm(window, cx);
            }
        }))
    }

    fn render_busy(&self, t_: &Theme, label: &str, cx: &mut Context<Self>) -> Div {
        let buttons = vec![button(t_, "onshape-stop", t("common.cancel"), false, true)
            .on_click(cx.listener(|o, _, window, cx| o.cancel(window, cx)))
            .into_any_element()];
        let me = cx.entity().downgrade();
        modal(t_, &self.focus, t("onshape.dialog.title"), note(t_, label.to_owned()), buttons, move |window, cx| {
            let _ = me.update(cx, |o, cx| o.cancel(window, cx));
        })
    }
}

impl Render for Onshape {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !super::enabled(cx, ID) {
            return div();
        }
        let t_ = cx.theme().clone();
        let dialog = if let Some(busy) = &self.busy {
            let label = busy.label.clone();
            Some(self.render_busy(&t_, &label, cx))
        } else if let Some(ask) = self.ask.take() {
            let out = self.render_ask(&t_, &ask, cx);
            self.ask = Some(ask);
            Some(out)
        } else {
            None
        };
        div().absolute().inset_0().children(dialog)
    }
}
