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

use super::previews::{self, Scope, Want};
use super::{action_chip, chips, env_names, hint, light_tile, row, slider, slider_frac, slider_value, Shell};
use crate::files::dialog::file_dialog;
use crate::i18n::{t as t_, tr};
use crate::motion::Transition;
use crate::overlay::{self, Choice, Toast};
use crate::theme::{Theme, S_2};
use crate::viewport::env_library::{self, Saved};
use crate::viewport::panorama::{self, shown_name, DocEnv, MAX_EXPOSURE, MIN_EXPOSURE};
use crate::viewport::stage::Place;
use crate::viewport::trace::rooms::Room;
use crate::viewport::Viewport;

const TURN_STEP: f32 = 5.;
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
    light_tile(t, id, fill, picture, (label, note), selected)
}

pub fn turn_text(deg: f32) -> String {
    format!("{}°", deg.round() as i32)
}

pub fn exposure_text(stops: f32) -> String {
    let v = if stops > 0. { format!("+{stops}") } else { format!("{stops}") };
    tr!("render.exposure.value", value = v)
}

/// Asks for a panorama and lights the document with it.
pub(super) fn import(viewport: &Entity<Viewport>, window: &mut Window, cx: &mut App) {
    if viewport.read(cx).blob_dir().is_none() {
        overlay::toast(cx, Toast::error(t_("files.openDocumentFirst")));
        return;
    }
    let dialog =
        file_dialog(window).set_title(t_("render.hdr.pick")).add_filter(t_("render.hdr.filter"), &panorama::EXTENSIONS);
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
pub(super) fn ask_delete(viewport: &Entity<Viewport>, name: String, window: &mut Window, cx: &mut App) {
    let choices = vec![
        Choice::danger(t_("render.delete.action")).icon("trash").hint(t_("render.delete.body")),
        Choice::plain(t_("common.cancel")),
    ];
    let answer = overlay::confirm(window, cx, tr!("render.delete.title", name = &name), choices);
    let viewport = viewport.clone();
    window
        .spawn(cx, async move |cx| {
            if answer.recv().await.ok().flatten() == Some(0) {
                let _ = cx.update(|window, cx| {
                    let next = env_names::beside(&name, window, cx);
                    delete(&viewport, &name, cx);
                    if let Some(next) = next {
                        window.focus(&next, cx);
                    }
                });
            }
        })
        .detach();
}

fn delete(viewport: &Entity<Viewport>, name: &str, cx: &mut App) {
    let Some(lib) = env_library::dir() else { return };
    let lit = viewport.read(cx).doc_env();
    let library = env_library::shown();
    let lit = lit.filter(|d| env_library::of(&library, d).is_some_and(|s| s.name == name));
    if env_library::remove(&lib, name).is_err() {
        overlay::toast(cx, Toast::error(t_("render.saved.failed")));
        return;
    }
    env_library::forget_shown();
    overlay::toast(cx, Toast::info(tr!("render.delete.done", name = name)));
    if let Some(d) = lit {
        let _ = viewport.update(cx, |v, cx| v.set_env(Some(DocEnv { saved: None, ..d }), None, None, cx));
    }
    cx.refresh_windows();
}

type Pictures = Vec<(String, Option<Arc<RenderImage>>)>;

/// The tiles' small pictures by panorama hash or room, None while one is read or could not be.
static PICTURES: Mutex<Pictures> = Mutex::new(Vec::new());

/// The small scene lit by `place`, asked for along with the rest of `wanted`.
pub(super) fn place_picture(scope: Scope, place: Place, wanted: &mut Vec<Want>, cx: &App) -> Option<Arc<RenderImage>> {
    if let (Place::Room(room), true) = (&place, previews::undrawn(cx)) {
        return room_picture(*room, cx);
    }
    let want = previews::of_place(place);
    let shown = previews::shown(scope, &want.0, &want.0, cx);
    wanted.push(want);
    shown.image()
}

/// A panorama's small scene, or its flat picture where none is drawn.
fn pano_picture(
    scope: Scope,
    hash: &str,
    file: Option<PathBuf>,
    wanted: &mut Vec<Want>,
    cx: &App,
) -> Option<Arc<RenderImage>> {
    if previews::undrawn(cx) {
        return picture_of(hash, file, cx);
    }
    let file = file.filter(|f| f.is_file());
    if file.is_none() && panorama::held(panorama::id_of(hash)).is_none() {
        return None;
    }
    place_picture(scope, Place::Pano { hash: hash.to_string(), file }, wanted, cx)
}

fn picture_of(hash: &str, file: Option<PathBuf>, cx: &App) -> Option<Arc<RenderImage>> {
    let held = panorama::held(panorama::id_of(hash));
    if held.is_none() && !file.as_ref().is_some_and(|f| f.is_file()) {
        return made(hash);
    }
    picture(hash, cx, move || match held {
        Some(h) => Some(panorama::thumbnail(&h.light)),
        None => Some(panorama::thumbnail(&panorama::decode(&std::fs::read(file?).ok()?).ok()?)),
    })
}

/// The flat picture of a built in room.
fn room_picture(room: Room, cx: &App) -> Option<Arc<RenderImage>> {
    picture(&format!("room:{}", room.id()), cx, move || Some(panorama::room_thumbnail(room)))
}

fn made(key: &str) -> Option<Arc<RenderImage>> {
    let all = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
    all.iter().find(|(k, _)| k == key).and_then(|(_, p)| p.clone())
}

/// The picture kept under `key`, made in the background the first time it is asked for.
fn picture(
    key: &str,
    cx: &App,
    draw: impl FnOnce() -> Option<image::RgbaImage> + Send + 'static,
) -> Option<Arc<RenderImage>> {
    let mut all = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, p)) = all.iter().find(|(k, _)| k == key) {
        return p.clone();
    }
    all.push((key.to_string(), None));
    drop(all);
    let key = key.to_string();
    cx.spawn(async move |cx| {
        let made = cx
            .background_spawn(async move { Some(Arc::new(RenderImage::new(vec![image::Frame::new(draw()?)]))) })
            .await;
        cx.update(|cx| {
            let mut all = PICTURES.lock().unwrap_or_else(|e| e.into_inner());
            if let Some((_, p)) = all.iter_mut().find(|(k, _)| *k == key) {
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
        None => v.turn_room(turn, cx),
    }
}

/// `track` with each press on it starting an undo step of its own, else a second drag folds into the first.
pub(super) fn own_step(viewport: &Entity<Viewport>, track: Stateful<Div>) -> Stateful<Div> {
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
    pub(super) fn custom_env_rows(&self, t: &Theme, scope: Scope, wanted: &mut Vec<Want>, cx: &App) -> Vec<AnyElement> {
        let vp = self.viewport.read(cx);
        let env = vp.doc_env();
        let missing = vp.env_missing();
        let mut out = Vec::new();
        let library = env_library::shown();
        let active = env.as_ref().and_then(|e| env_library::of(&library, e)).cloned();
        let mut tiles = Vec::new();
        let lib = env_library::dir();
        if let Some(env) = env.clone().filter(|_| active.is_none()) {
            let tint = panorama::held(env.look().id).map_or((0x8a8f98, 0x3a3d42), |h| h.tint);
            let note = if missing { t_("render.hdr.missing") } else { t_("render.hdr.imported") };
            let label = env.saved.clone().unwrap_or_else(|| shown_name(&env.name));
            let dir = vp.blob_dir().map(PathBuf::from);
            let file = dir.map(|d| crate::refimage::blob_path(&d, &env.hash));
            let picture = pano_picture(scope, &env.hash, file, wanted, cx);
            tiles.push(pano_tile(t, "rd-env-pano".into(), tint, picture, label, note, true));
        }
        for (i, saved) in library.into_iter().enumerate() {
            let on = active.as_ref() == Some(&saved);
            let v = self.viewport.clone();
            let file = lib.as_ref().map(|l| env_library::file_of(l, &saved.hash));
            let picture = pano_picture(scope, &saved.hash, file, wanted, cx);
            let tile = pano_tile(
                t,
                format!("rd-env-saved-{i}").into(),
                saved.tint,
                picture,
                saved.name.clone(),
                t_("render.saved.note"),
                on,
            );
            let tile = env_names::keyed(tile, t, &saved.name, cx);
            tiles.push(tile.on_click(move |_, _, cx| use_saved(&v, saved.clone(), cx)));
        }
        if !tiles.is_empty() {
            out.push(div().grid().grid_cols(2).gap(px(S_2)).children(tiles).into_any_element());
        }
        let v = self.viewport.clone();
        let import = action_chip(t, "rd-env-import", ("import", t.text_dim), t_("render.import"), true)
            .on_click(move |_, window, cx| import(&v, window, cx));
        let can_save = env.is_some() && !missing;
        let v = self.viewport.clone();
        let save = action_chip(t, "rd-env-save", ("save", t.text_dim), t_("render.saveAs"), can_save)
            .when(can_save, |c| c.on_click(move |_, _, cx| save_as(&v, cx)));
        let mut row_chips = vec![import, save];
        if let Some(saved) = active {
            let name = saved.name.clone();
            row_chips.push(
                action_chip(t, "rd-env-rename", ("pen", t.text_dim), t_("render.rename.action"), true)
                    .on_click(move |_, window, cx| env_names::start(&name, window, cx)),
            );
            let v = self.viewport.clone();
            row_chips.push(
                action_chip(t, "rd-env-delete", ("trash", t.error), t_("render.delete.action"), true)
                    .map(|c| c.debug_selector(|| "rd-env-delete".into()))
                    .on_click(move |_, window, cx| ask_delete(&v, saved.name.clone(), window, cx)),
            );
        }
        out.extend(env_names::field(t, cx));
        out.push(chips(row_chips).into_any_element());
        let Some(env) = env.filter(|_| !missing) else { return out };
        out.push(exposure_row(&self.viewport, t, env.exposure));
        out.push(hint(t, t_("render.exposure.hint")).into_any_element());
        out
    }
}
