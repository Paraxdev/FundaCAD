//! RenderEnvironment.vue's own environments: Import an .hdr or .exr panorama, turn it and set its exposure.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::*;

use super::{chip, chips, hint, row, slider, slider_frac, slider_value, Shell};
use crate::i18n::{t as t_, tr};
use crate::overlay::{self, Toast};
use crate::theme::{Theme, FLOAT_TILE_RADIUS, S_1, S_2};
use crate::ui::text;
use crate::viewport::panorama::{self, shown_name, DocEnv, MAX_EXPOSURE, MIN_EXPOSURE};
use crate::viewport::Viewport;

const TURN_STEP: f32 = 5.;
const EXPOSURE_STEP: f32 = 0.25;

/// `.rd-tile` for a panorama, its ball the picture's sky over its ground.
pub(super) fn pano_tile(
    t: &Theme,
    id: SharedString,
    (lit, dark): (u32, u32),
    label: String,
    note: String,
    selected: bool,
) -> Stateful<Div> {
    let fill = linear_gradient(180., linear_color_stop(rgb(lit), 0.), linear_color_stop(rgb(dark), 1.));
    div()
        .id(id)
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
        .child(div().w_full().aspect_square().rounded(px(FLOAT_TILE_RADIUS - S_2)).squircle().bg(fill))
        .child(text(t, 11.5).px(px(S_1)).truncate().child(label))
        .child(text(t, 10.).px(px(S_1)).truncate().text_color(t.text_mute).child(note))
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
    let Some(dir) = viewport.read(cx).blob_dir().map(PathBuf::from) else {
        overlay::toast(cx, Toast::error(t_("files.openDocumentFirst")));
        return;
    };
    let dialog = rfd::AsyncFileDialog::new()
        .set_title(t_("render.hdr.pick"))
        .add_filter(t_("render.hdr.filter"), &panorama::EXTENSIONS);
    let viewport = viewport.clone();
    cx.spawn(async move |cx| {
        let Some(picked) = dialog.pick_file().await else { return };
        let path = picked.path().to_path_buf();
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let shown = shown_name(&name);
        let got = cx
            .background_spawn(async move {
                let i = panorama::import(&path, &dir)?;
                let held = panorama::hold(panorama::id_of(&i.hash), &shown, i.pano);
                Ok::<_, panorama::Refusal>((i.hash, i.shrunk_from, (held.full.width, held.full.height)))
            })
            .await;
        let _ = cx.update(|cx| match got {
            Ok((hash, shrunk, size)) => {
                let env = DocEnv { hash, name: name.clone(), turn: 0., exposure: 0., saved: None };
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
    .detach();
}

impl Shell {
    /// The Your environments section's rows.
    pub(super) fn custom_env_rows(&self, t: &Theme, cx: &App) -> Vec<AnyElement> {
        let vp = self.viewport.read(cx);
        let env = vp.doc_env();
        let missing = vp.env_missing();
        let mut out = Vec::new();
        if let Some(env) = env.clone() {
            let tint = panorama::held(env.look().id).map_or((0x8a8f98, 0x3a3d42), |h| h.tint);
            let note = if missing { t_("render.hdr.missing") } else { t_("render.hdr.imported") };
            let label = env.saved.clone().unwrap_or_else(|| shown_name(&env.name));
            let tile = pano_tile(t, "rd-env-pano".into(), tint, label, note, true);
            out.push(div().grid().grid_cols(2).gap(px(S_2)).mb(px(S_2)).child(tile).into_any_element());
        }
        let v = self.viewport.clone();
        let import =
            chip(t, "rd-env-import", t_("render.import"), false, true).on_click(move |_, _, cx| import(&v, cx));
        out.push(chips([import, chip(t, "rd-env-save", t_("render.saveAs"), false, false)]).into_any_element());
        let Some(env) = env.filter(|_| !missing) else { return out };
        let v = self.viewport.clone();
        let set_turn: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
            let turn = slider_value(0., 360., TURN_STEP, f) % 360.;
            v.update(cx, |v, cx| {
                if let Some(d) = v.doc_env() {
                    let _ = v.set_env(Some(DocEnv { turn, ..d }), None, Some("turn"), cx);
                }
            });
        });
        let v = self.viewport.clone();
        let set_exposure: Rc<dyn Fn(f32, &mut App)> = Rc::new(move |f, cx| {
            let exposure = slider_value(MIN_EXPOSURE, MAX_EXPOSURE, EXPOSURE_STEP, f);
            v.update(cx, |v, cx| {
                if let Some(d) = v.doc_env() {
                    let _ = v.set_env(Some(DocEnv { exposure, ..d }), None, Some("exposure"), cx);
                }
            });
        });
        out.push(row(
            t,
            t_("render.rotation"),
            slider(t, "rd-env-turn", slider_frac(0., 360., env.turn), Some(set_turn)),
            Some(turn_text(env.turn)),
        ));
        out.push(row(
            t,
            t_("render.exposure"),
            slider(t, "rd-env-exposure", slider_frac(MIN_EXPOSURE, MAX_EXPOSURE, env.exposure), Some(set_exposure)),
            Some(exposure_text(env.exposure)),
        ));
        out.push(hint(t, t_("render.exposure.hint")).into_any_element());
        out
    }
}
