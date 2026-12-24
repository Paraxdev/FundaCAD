//! RenderEnvironment.vue's own environments: Import an .hdr or .exr panorama, turn it and set its exposure, and Save
//! as keeps the look as a tile for every document.

#[cfg(test)]
#[path = "custom_env_tests.rs"]
mod tests;

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use super::{chip, chips, hint, row, slider, slider_frac, slider_value, tile_wash, Shell};
use crate::i18n::{t as t_, tr};
use crate::motion::{self, Transition};
use crate::overlay::{self, Choice, Toast};
use crate::theme::{inner_radius, Theme, FLOAT_TILE_RADIUS, S_1, S_2};
use crate::ui::text;
use crate::ui::tokens::BORDER;
use crate::viewport::env_library::{self, Saved};
use crate::viewport::panorama::{self, shown_name, DocEnv, MAX_EXPOSURE, MIN_EXPOSURE};
use crate::viewport::Viewport;

const TURN_STEP: f32 = 5.;
/// A panorama is twice as wide as tall, a square ball would show only its middle.
const TILE_PICTURE: f32 = 72.;
const EXPOSURE_STEP: f32 = 0.25;

/// `.rd-tile` for a panorama: its picture, or its sky's colour over its ground's until that is read.
#[allow(clippy::too_many_arguments)]
pub(super) fn pano_tile(
    t: &Theme,
    id: SharedString,
    (lit, dark): (u32, u32),
    picture: Option<Arc<RenderImage>>,
    label: String,
    note: String,
    selected: bool,
) -> Transition<Stateful<Div>> {
    let fill = linear_gradient(180., linear_color_stop(rgb(lit), 0.), linear_color_stop(rgb(dark), 1.));
    let el = div()
        .id(id.clone())
        .flex()
        .flex_col()
        .gap(px(2.))
        .p(px(S_2))
        .border_1()
        .rounded(px(FLOAT_TILE_RADIUS))
        .squircle()
        .border_color(if selected { t.accent } else { t.line })
        .bg(t.panel_2)
        .cursor_pointer()
        .child(
            div()
                .w_full()
                .h(px(TILE_PICTURE))
                .rounded(px(inner_radius(FLOAT_TILE_RADIUS, S_2 + BORDER)))
                .squircle()
                .overflow_hidden()
                .bg(fill)
                .children(picture.map(|p| {
                    img(p)
                        .size_full()
                        .rounded(px(inner_radius(FLOAT_TILE_RADIUS, S_2 + BORDER)))
                        .squircle()
                        .object_fit(ObjectFit::Cover)
                })),
        )
        .child(text(t, 11.5).px(px(S_1)).truncate().child(label))
        .child(text(t, 10.).px(px(S_1)).truncate().text_color(t.text_mute).child(note));
    motion::hover_wash(id, el, tile_wash(t, selected))
}

pub fn turn_text(deg: f32) -> String {
    format!("{}°", deg.round() as i32)
}

pub fn exposure_text(stops: f32) -> String {
    let v = if stops > 0. { format!("+{stops}") } else { format!("{stops}") };
    tr!("render.exposure.value", value = v)
}

/// Asks for a panorama and lights the document with it.
pub(super) fn import(viewport: &Entity<Viewport>, cx: &mut App) {
    if viewport.read(cx).blob_dir().is_none() {
        overlay::toast(cx, Toast::error(t_("files.openDocumentFirst")));
        return;
    }
    let dialog = rfd::AsyncFileDialog::new()
        .set_title(t_("render.hdr.pick"))
        .add_filter(t_("render.hdr.filter"), &panorama::EXTENSIONS);
    let viewport = viewport.clone();
    let opened = viewport.read(cx).opened();
    cx.spawn(async move |cx| {
        let Some(picked) = dialog.pick_file().await else { return };
        let _ = cx.update(|cx| {
            if viewport.read(cx).opened() == opened {
                use_file(&viewport, picked.path().to_path_buf(), cx).detach();
            }
        });
    })
    .detach();
}

/// Lights the document with the .hdr or .exr at `path`, stored in the document.
pub(in crate::shell) fn use_file(viewport: &Entity<Viewport>, path: PathBuf, cx: &mut App) -> Task<()> {
    let Some(dir) = viewport.read(cx).blob_dir().map(PathBuf::from) else {
        overlay::toast(cx, Toast::error(t_("files.openDocumentFirst")));
        return Task::ready(());
    };
    let viewport = viewport.clone();
    let opened = viewport.read(cx).opened();
    #[cfg(test)]
    let gate = crate::shell::test_app::LIGHT_GATE.take();
    cx.spawn(async move |cx| {
        #[cfg(test)]
        if let Some(gate) = gate {
            let _ = gate.recv().await;
        }
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let got = cx
            .background_spawn(async move {
                let i = panorama::import(&path, &dir)?;
                let held = panorama::hold(panorama::id_of(&i.hash), i.pano);
                Ok::<_, panorama::Refusal>((i.hash, i.shrunk_from, (held.full.width, held.full.height)))
            })
            .await;
        let _ = cx.update(|cx| match got {
            _ if viewport.read(cx).opened() != opened => {}
            Ok((hash, shrunk, size)) => {
                let env = DocEnv { hash, name: name.clone(), turn: 0., exposure: 0., saved: None, behind: None };
                if let Err(why) = viewport.update(cx, |v, cx| v.set_env(Some(env), Some(size), None, cx)) {
                    overlay::toast(cx, Toast::error(why));
                } else if let Some((sw, sh)) = shrunk {
                    let note = tr!("render.hdr.keptSmaller", name = name, sw = sw, sh = sh, kw = size.0, kh = size.1);
                    overlay::toast(cx, Toast::info(note));
                }
            }
            Err(r) => {
                let why = r.message(&name);
                overlay::toast(cx, Toast::error(tr!("render.useFailed", name = name, message = why)))
            }
        });
    })
}

/// Lights the document with a saved look, its panorama copied into the document's blob store.
fn use_saved(viewport: &Entity<Viewport>, saved: Saved, cx: &mut App) {
    let (Some(dir), Some(lib)) = (viewport.read(cx).blob_dir().map(PathBuf::from), env_library::dir()) else {
        overlay::toast(cx, Toast::error(t_("files.openDocumentFirst")));
        return;
    };
    let viewport = viewport.clone();
    let opened = viewport.read(cx).opened();
    let name = saved.name.clone();
    cx.spawn(async move |cx| {
        let got = cx
            .background_spawn(async move {
                let bytes = std::fs::read(env_library::file_of(&lib, &saved.hash))
                    .map_err(|_| panorama::Refusal::Unreadable)?;
                let hash = crate::refimage::store_blob(&dir, &bytes).map_err(|_| panorama::Refusal::NotSaved)?;
                let id = panorama::id_of(&hash);
                let held = match panorama::held(id) {
                    Some(h) => h,
                    None => panorama::hold(id, panorama::decode(&bytes)?),
                };
                Ok::<_, panorama::Refusal>((DocEnv { hash, ..saved.env() }, (held.full.width, held.full.height)))
            })
            .await;
        let _ = cx.update(|cx| match got {
            _ if viewport.read(cx).opened() != opened => {}
            Ok((env, size)) => {
                if let Err(why) = viewport.update(cx, |v, cx| v.set_env(Some(env), Some(size), None, cx)) {
                    overlay::toast(cx, Toast::error(why));
                }
            }
            Err(r) => {
                let why = r.message(&name);
                overlay::toast(cx, Toast::error(tr!("render.useFailed", name = name, message = why)))
            }
        });
    })
    .detach();
}

/// Keeps the document's panorama, turned and exposed as it is, as a saved look under a fresh name.
fn save_as(viewport: &Entity<Viewport>, cx: &mut App) {
    let vp = viewport.read(cx);
    let (Some(env), Some(lib)) = (vp.doc_env(), env_library::dir()) else { return };
    let mut entry = fundacad_client::Doc::new();
    if let Some(e) = vp.doc().and_then(|d| d.get(panorama::KEY)) {
        entry.insert(panorama::KEY.into(), e.clone());
    }
    let dir = vp.blob_dir().map(PathBuf::from);
    let tint = panorama::held(env.look().id).map_or((0x8a8f98, 0x3a3d42), |h| h.tint);
    let viewport = viewport.clone();
    let opened = viewport.read(cx).opened();
    cx.spawn(async move |cx| {
        let keep = env.clone();
        let saved = cx
            .background_spawn(async move {
                let bytes =
                    panorama::bytes_of(&entry, dir.as_deref(), &keep.hash).ok_or_else(|| t_("render.saved.noImage"))?;
                env_library::save(&lib, &keep, &bytes, tint).map_err(|e| e.to_string())
            })
            .await;
        let _ = cx.update(|cx| {
            env_library::forget_shown();
            match saved {
                Ok(s) => {
                    let named = DocEnv { saved: Some(s.name.clone()), ..env };
                    if viewport.read(cx).opened() == opened {
                        let _ = viewport.update(cx, |v, cx| v.set_env(Some(named), None, None, cx));
                    }
                    overlay::toast(cx, Toast::info(tr!("render.saved.done", name = s.name)));
                }
                Err(why) => {
                    log::warn!("the environment was not saved: {why}");
                    overlay::toast(cx, Toast::error(tr!("render.saved.failedWhy", message = why)));
                }
            }
            cx.refresh_windows();
        });
    })
    .detach();
}

/// The library has no undo, so it asks first.
fn ask_delete(viewport: &Entity<Viewport>, name: String, window: &mut Window, cx: &mut App) {
    let choices = vec![
        Choice::danger(t_("render.delete.action")).hint(t_("render.delete.body")),
        Choice::plain(t_("common.cancel")),
    ];
    let answer = overlay::confirm(window, cx, tr!("render.delete.title", name = &name), choices);
    let viewport = viewport.clone();
    window
        .spawn(cx, async move |cx| {
            if answer.recv().await.ok().flatten() == Some(0) {
                let _ = cx.update(|_, cx| delete(&viewport, &name, cx));
            }
        })
        .detach();
}

fn delete(viewport: &Entity<Viewport>, name: &str, cx: &mut App) {
    let Some(lib) = env_library::dir() else { return };
    if env_library::remove(&lib, name).is_err() {
        overlay::toast(cx, Toast::error(t_("render.saved.failed")));
        return;
    }
    env_library::forget_shown();
    overlay::toast(cx, Toast::info(tr!("render.delete.done", name = name)));
    viewport.update(cx, |v, cx| {
        if let Some(d) = v.doc_env().filter(|d| d.saved.as_deref() == Some(name)) {
            let _ = v.set_env(Some(DocEnv { saved: None, ..d }), None, None, cx);
        }
    });
    cx.refresh_windows();
}

type Pictures = Vec<(String, Option<Arc<RenderImage>>)>;

/// The tiles' small pictures by panorama hash, None while one is read or could not be.
static PICTURES: Mutex<Pictures> = Mutex::new(Vec::new());

fn picture_of(hash: &str, file: Option<PathBuf>, cx: &App) -> Option<Arc<RenderImage>> {
    let mut all = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, p)) = all.iter().find(|(h, _)| h == hash) {
        return p.clone();
    }
    let held = panorama::held(panorama::id_of(hash));
    if held.is_none() && !file.as_ref().is_some_and(|f| f.is_file()) {
        return None;
    }
    all.push((hash.to_string(), None));
    drop(all);
    let hash = hash.to_string();
    cx.spawn(async move |cx| {
        let made = cx
            .background_spawn(async move {
                let rgba = match held {
                    Some(h) => panorama::thumbnail(&h.light),
                    None => panorama::thumbnail(&panorama::decode(&std::fs::read(file?).ok()?).ok()?),
                };
                Some(Arc::new(RenderImage::new(vec![image::Frame::new(rgba)])))
            })
            .await;
        cx.update(|cx| {
            let mut all = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((_, p)) = all.iter_mut().find(|(h, _)| *h == hash) {
                *p = made;
            }
            cx.refresh_windows();
        });
    })
    .detach();
    None
}

/// Turns what lights the model: a panorama in the document, a built in room in the settings.
fn set_turn(v: &mut Viewport, turn: f32, cx: &mut Context<Viewport>) {
    match v.doc_env().filter(|_| !v.env_missing()) {
        Some(d) => drop(v.set_env(Some(DocEnv { turn, ..d }), None, Some("turn"), cx)),
        None if v.display().trace.turn != turn => {
            let mut d = v.display().clone();
            d.trace.turn = turn;
            v.set_display(d, cx)
        }
        None => {}
    }
}

/// `track` with each press on it starting an undo step of its own, else a second drag folds into the first.
fn own_step(viewport: &Entity<Viewport>, track: Stateful<Div>) -> Stateful<Div> {
    let v = viewport.clone();
    track.capture_any_mouse_down(move |_, _, cx| v.update(cx, |v, _| v.close_step()))
}

fn exposure_row(viewport: &Entity<Viewport>, t: &Theme, exposure: f32) -> AnyElement {
    let v = viewport.clone();
    let set: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
        let exposure = slider_value(MIN_EXPOSURE, MAX_EXPOSURE, EXPOSURE_STEP, f);
        v.update(cx, |v, cx| {
            if let Some(d) = v.doc_env() {
                let _ = v.set_env(Some(DocEnv { exposure, ..d }), None, Some("exposure"), cx);
            }
        });
    });
    let track = slider(t, "rd-env-exposure", slider_frac(MIN_EXPOSURE, MAX_EXPOSURE, exposure), Some(set));
    row(t, t_("render.exposure"), own_step(viewport, track), Some(exposure_text(exposure)))
}

/// The Environment section's Rotation row, for the built in rooms and the imported panoramas alike.
pub(super) fn env_turn_row(viewport: &Entity<Viewport>, t: &Theme, cx: &App) -> AnyElement {
    let vp = viewport.read(cx);
    let turn = vp.doc_env().filter(|_| !vp.env_missing()).map_or(vp.display().trace.turn, |e| e.turn);
    let v = viewport.clone();
    let set: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
        let turn = slider_value(0., 360., TURN_STEP, f);
        v.update(cx, |v, cx| set_turn(v, turn, cx));
    });
    let track = slider(t, "rd-env-turn", slider_frac(0., 360., turn), Some(set));
    row(t, t_("render.rotation"), own_step(viewport, track), Some(turn_text(turn)))
}

impl Shell {
    /// The Your environments section's rows.
    pub(super) fn custom_env_rows(&self, t: &Theme, cx: &App) -> Vec<AnyElement> {
        let vp = self.viewport.read(cx);
        let env = vp.doc_env();
        let missing = vp.env_missing();
        let mut out = Vec::new();
        let library = env_library::shown();
        let active = env.as_ref().and_then(|e| library.iter().find(|s| s.is(e))).cloned();
        let mut tiles = Vec::new();
        let lib = env_library::dir();
        if let Some(env) = env.clone().filter(|_| active.is_none()) {
            let tint = panorama::held(env.look().id).map_or((0x8a8f98, 0x3a3d42), |h| h.tint);
            let note = if missing { t_("render.hdr.missing") } else { t_("render.hdr.imported") };
            let label = env.saved.clone().unwrap_or_else(|| shown_name(&env.name));
            let dir = vp.blob_dir().map(PathBuf::from);
            let picture = picture_of(&env.hash, dir.map(|d| crate::refimage::blob_path(&d, &env.hash)), cx);
            tiles.push(pano_tile(t, "rd-env-pano".into(), tint, picture, label, note, true));
        }
        for (i, saved) in library.into_iter().enumerate() {
            let on = active.as_ref() == Some(&saved);
            let v = self.viewport.clone();
            let tile = pano_tile(
                t,
                format!("rd-env-saved-{i}").into(),
                saved.tint,
                picture_of(&saved.hash, lib.as_ref().map(|l| env_library::file_of(l, &saved.hash)), cx),
                saved.name.clone(),
                t_("render.saved.note"),
                on,
            );
            tiles.push(tile.on_click(move |_, _, cx| use_saved(&v, saved.clone(), cx)));
        }
        if !tiles.is_empty() {
            out.push(div().grid().grid_cols(2).gap(px(S_2)).mb(px(S_2)).children(tiles).into_any_element());
        }
        let v = self.viewport.clone();
        let import =
            chip(t, "rd-env-import", t_("render.import"), false, true).on_click(move |_, _, cx| import(&v, cx));
        let can_save = env.is_some() && !missing;
        let v = self.viewport.clone();
        let save = chip(t, "rd-env-save", t_("render.saveAs"), false, can_save)
            .when(can_save, |c| c.on_click(move |_, _, cx| save_as(&v, cx)));
        let mut row_chips = vec![import, save];
        if let Some(saved) = active {
            let v = self.viewport.clone();
            row_chips.push(
                chip(t, "rd-env-delete", t_("render.delete.action"), false, true)
                    .map(|c| c.debug_selector(|| "rd-env-delete".into()))
                    .on_click(move |_, window, cx| ask_delete(&v, saved.name.clone(), window, cx)),
            );
        }
        out.push(chips(row_chips).into_any_element());
        let Some(env) = env.filter(|_| !missing) else { return out };
        out.push(exposure_row(&self.viewport, t, env.exposure));
        out.push(hint(t, t_("render.exposure.hint")).into_any_element());
        out
    }
}
