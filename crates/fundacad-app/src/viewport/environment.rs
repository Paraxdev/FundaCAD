//! The open document's imported panorama: decoded off the UI thread once the document names it, then handed to the
//! light as the display's `trace.pano`.

use std::path::PathBuf;

use fundacad_client::Doc;
use gpui::*;

use super::panorama::{self, DocEnv};
use super::Viewport;
use crate::i18n::t;
use crate::prefs::{self, Background};

#[derive(Default)]
pub struct EnvState {
    loading: Option<u64>,
    /// Panoramas the document names whose pixels are nowhere, a file saved without them.
    missing: Vec<u64>,
}

impl Viewport {
    pub fn doc_env(&self) -> Option<DocEnv> {
        self.doc().and_then(panorama::read)
    }

    /// True when the document names a panorama this build could not find or read.
    pub fn env_missing(&self) -> bool {
        self.doc_env().is_some_and(|e| {
            let id = e.look().id;
            self.env_state.missing.contains(&id) && panorama::held(id).is_none()
        })
    }

    /// An imported panorama lights the model on its own, with no key light to aim.
    pub fn lit_by_panorama(&self) -> bool {
        self.win.display.trace.pano.is_some_and(|p| panorama::held(p.id).is_some())
    }

    /// What stands behind the model: a panorama's document says it for itself once it has a
    /// choice, a built in room goes by the setting.
    pub fn backdrop(&self) -> Background {
        match self.doc_env().filter(|_| !self.env_missing()).and_then(|e| e.behind) {
            Some(true) => Background::Environment,
            Some(false) => prefs::backdrop_colour(),
            None => prefs::background(),
        }
    }

    pub fn choose_backdrop(&mut self, b: Background, cx: &mut Context<Self>) {
        let behind = b == Background::Environment;
        let Some(env) = self.doc_env().filter(|_| !self.env_missing()) else {
            return prefs::set_background(b, cx);
        };
        if (self.backdrop() == Background::Environment) != behind {
            if let Err(why) = self.set_env(Some(DocEnv { behind: Some(behind), ..env }), None, None, cx) {
                log::info!("the backdrop was not changed: {why}");
                return;
            }
        }
        if !behind {
            prefs::set_backdrop_colour(b, cx);
        }
    }

    pub(super) fn env_load(&mut self, cx: &mut Context<Self>) {
        let env = self.doc_env();
        let want = env.as_ref().map(DocEnv::look).filter(|l| panorama::held(l.id).is_some());
        if self.win.display.trace.pano != want {
            self.win.display.trace.pano = want;
            if want.is_some() {
                self.cancel_key_aim(cx);
            }
            // This runs while the view paints, where a notice is lost and the panels would stay a frame behind.
            let view = cx.entity();
            cx.defer(move |cx| view.update(cx, |_, cx| cx.notify()));
        }
        self.env_state.missing.retain(|m| panorama::held(*m).is_none());
        let Some(env) = env else { return };
        let id = env.look().id;
        if want.is_some() || self.env_state.loading == Some(id) || self.env_state.missing.contains(&id) {
            return;
        }
        self.env_state.loading = Some(id);
        let mut entry = Doc::new();
        if let Some(e) = self.doc().and_then(|d| d.get(panorama::KEY)) {
            entry.insert(panorama::KEY.into(), e.clone());
        }
        let dir: Option<PathBuf> = self.blob_dir().map(Into::into);
        let opened = self.win.opened;
        cx.spawn(async move |this, cx| {
            let decoded = cx
                .background_spawn(async move {
                    let bytes = panorama::bytes_of(&entry, dir.as_deref(), &env.hash)?;
                    let pano = panorama::decode(&bytes).ok()?;
                    Some(panorama::hold(id, pano))
                })
                .await;
            Self::while_open(&this, opened, cx, |v, cx| {
                if v.env_state.loading == Some(id) {
                    v.env_state.loading = None;
                }
                if decoded.is_none() {
                    v.env_state.missing.push(id);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Lights the document with `env`, or with the built in room for None, as one undo step folding into the last of
    /// the same `key`.
    pub fn set_env(
        &mut self,
        env: Option<DocEnv>,
        size: Option<(u32, u32)>,
        key: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.doc_env() == env {
            return Ok(());
        }
        let label = Some(t("render.undo.environment"));
        let key = key.map(|k| format!("environment:{k}"));
        self.edit_step(key, label, move |d| Ok(panorama::write(d, env.as_ref(), size)), cx)?;
        Ok(())
    }

    /// Turns the built in room, as one undo step until the step is closed.
    pub fn turn_room(&mut self, turn: f32, cx: &mut Context<Self>) {
        let before = self.display().trace.turn;
        if before == turn {
            return;
        }
        // A running tool's own step takes in what happens during it.
        if let Some(session) = self.session.as_ref().filter(|_| self.tool.is_none()) {
            let doc = session.doc.clone();
            self.undo.record_turn(doc, before, "environment:room".into(), t("render.undo.environment"));
        }
        self.show_room_turn(turn, cx);
    }

    pub(super) fn show_room_turn(&mut self, turn: f32, cx: &mut Context<Self>) {
        let mut d = self.display().clone();
        d.trace.turn = turn;
        self.set_display(d, cx);
    }
}
