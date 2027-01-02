//! FundaCAD 1's reference image plugin in the shell: the Insert Reference Image command, the selected image's panel
//! (Width, Height, Angle, Opacity, Flip X, Flip Y, Lock) and the Reference images folder of the Items list.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_kit::component::input::Input;
use serde_json::{json, Map, Value};

use super::Shell;
use crate::commands::{register, Group};
use crate::files::dialog::file_dialog;
use crate::i18n::{t, Label};
use crate::motion::{hover_bg, row_bg};
use crate::overlay::{self, Toast};
use crate::refimage::{self, decode, RefImage, Refusal};
use crate::theme::{
    Rgb, Theme, FLOAT_CHIP_RADIUS, FLOAT_TILE_RADIUS, FS_BODY, FS_MICRO, FS_SMALL, R_LG, R_PILL, S_1, S_2, S_3,
    W_SEMIBOLD,
};
use crate::ui::controls::CHECK_R;
use crate::ui::{chip, compact, icon, text};
use crate::viewport::{Calibrating, Viewport};

const FOLDER: &str = "refImages";
const CALIB: &str = "calib";
const ROW: f32 = 33.;

/// The opacity slider's track as last painted, and whether a drag on it is running.
#[derive(Default)]
pub(super) struct RefUi {
    track: Rc<Cell<Option<Bounds<Pixels>>>>,
    dragging: bool,
}

struct Loaded {
    hash: String,
    mime: &'static str,
    px: [u32; 2],
    pixels: decode::Rgba,
}

/// Reads, checks and decodes the picked file and puts its bytes in the blob store.
fn load(path: &Path, blob_dir: &Path) -> Result<Loaded, Refusal> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path).map_err(|_| Refusal::Unreadable)?;
    let mut bytes = Vec::new();
    file.by_ref().take(refimage::MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|_| Refusal::Unreadable)?;
    let mime = refimage::check(&bytes)?;
    let px = decode::photo_size(&bytes)?;
    let pixels = decode::photo(&bytes, true, px)?;
    let hash = refimage::store_blob(blob_dir, &bytes)?;
    Ok(Loaded { hash, mime, px, pixels })
}

#[cfg(feature = "shot")]
thread_local! {
    static VIEWPORT: std::cell::RefCell<Option<WeakEntity<Viewport>>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn install(viewport: &Entity<Viewport>, cx: &mut App) {
    #[cfg(feature = "shot")]
    VIEWPORT.set(Some(viewport.downgrade()));
    let v = viewport.downgrade();
    register(cx, "insert-reference-image", Label::Key("tool.insertReferenceImage"), Group::File, move |window, cx| {
        insert(v.clone(), None, window, cx)
    });
}

/// Inserts the picture at `path` as the Insert command would, without its file dialog, for shots.
#[cfg(feature = "shot")]
pub fn insert_path(path: PathBuf, window: &mut Window, cx: &mut App) {
    let Some(v) = VIEWPORT.with_borrow(Clone::clone) else { return };
    insert(v, Some(path), window, cx);
}

/// `path` None asks for the file.
fn insert(v: WeakEntity<Viewport>, path: Option<PathBuf>, window: &mut Window, cx: &mut App) {
    let Some(viewport) = v.upgrade() else { return };
    let (dir, anchor, document) = {
        let vp = viewport.read(cx);
        (vp.blob_dir().map(Path::to_path_buf), vp.ref_anchor(), vp.document_identity())
    };
    let Some(dir) = dir else {
        overlay::toast(cx, Toast::error(t("files.openDocumentFirst")));
        return;
    };
    let dialog =
        file_dialog(window).set_title(t("refImage.pick")).add_filter(t("refImage.filter"), &["png", "jpg", "jpeg"]);
    cx.spawn(async move |cx| {
        let path: PathBuf = match path {
            Some(p) => p,
            None => match dialog.pick_file().await {
                Some(picked) => picked.path().to_path_buf(),
                None => return,
            },
        };
        let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let read = path.clone();
        let loaded = cx.background_spawn(async move { load(&read, &dir) }).await;
        let _ = cx.update(|cx| match loaded {
            _ if viewport.read(cx).document_identity() != document => {}
            Ok(l) => {
                let px = l.px;
                let pixels = Some(std::sync::Arc::new(l.pixels));
                let added = viewport.update(cx, |v, cx| v.add_ref_image(name, l.hash, l.mime, px, anchor, pixels, cx));
                if let Err(why) = added {
                    overlay::toast(cx, Toast::error(why));
                }
            }
            Err(r) => overlay::toast(cx, Toast::error(r.message(&name))),
        });
    })
    .detach();
}

fn field_key(id: &str, what: &str) -> String {
    format!("ri:{id}:{what}")
}

fn change(k: &str, v: Value) -> Map<String, Value> {
    let mut m = Map::new();
    m.insert(k.into(), v);
    m
}

/// Whether `key` is the box asking for the calibrated distance.
pub(super) fn calibrates(key: &str) -> bool {
    key.starts_with("ri:") && key.ends_with(CALIB)
}

/// The opacity under `x` on a track spanning `left` to `left + width`.
pub(super) fn opacity_at(x: f32, left: f32, width: f32) -> f64 {
    let f = ((x - left) / width.max(1.)).clamp(0., 1.) as f64;
    refimage::MIN_OPACITY + f * (1. - refimage::MIN_OPACITY)
}

impl Shell {
    fn set_ref(&mut self, id: &str, change: Map<String, Value>, key: Option<&str>, cx: &mut Context<Self>) {
        let edited = self.viewport.update(cx, |v, cx| v.set_ref_image(id, change, key.map(str::to_string), cx));
        if let Err(why) = edited {
            log::info!("the reference image change was not applied: {why}");
        }
    }

    /// The texts of the selected image's typed fields, by key.
    pub(super) fn ref_texts(&self, cx: &App) -> Vec<(String, String)> {
        let Some(r) = self.viewport.read(cx).ref_selected() else { return Vec::new() };
        vec![
            (field_key(&r.id, "width"), super::history::format_value(r.width)),
            (field_key(&r.id, "angle"), super::history::format_value(r.angle)),
        ]
    }

    pub(super) fn ensure_ref_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (key, text) in self.ref_texts(cx) {
            self.field(&key, &text, window, cx);
        }
        let asking = match self.viewport.read(cx).ref_calibrating() {
            Some((id, Calibrating::Distance(..))) => Some(field_key(&id, CALIB)),
            _ => None,
        };
        self.fields.retain(|k, _| !calibrates(k) || Some(k) == asking.as_ref());
        if let Some(key) = asking.filter(|k| !self.fields.contains_key(k)) {
            let input = self.field(&key, "", window, cx);
            input.update(cx, |i, cx| i.focus(window, cx));
        }
    }

    /// Applies a typed Width or Angle, true when `key` is one of them.
    pub(super) fn ref_commit(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(rest) = key.strip_prefix("ri:") else { return false };
        let Some((id, what)) = rest.rsplit_once(':') else { return true };
        let Some(r) = self.viewport.read(cx).ref_images().into_iter().find(|r| r.id == id) else { return true };
        let Some(field) = self.fields.get(key) else { return true };
        if what == CALIB {
            let text = field.input.read(cx).value().to_string();
            if !text.trim().is_empty() {
                if let Err(why) = self.viewport.update(cx, |v, cx| v.finish_calibrate(&text, cx)) {
                    self.viewport.update(cx, |v, cx| v.say(why, cx));
                }
            }
            return true;
        }
        let typed = crate::document::parse_value(&field.input.read(cx).value());
        let next = match what {
            "width" => {
                typed.and_then(refimage::checked_width).filter(|w| *w != r.width).map(|w| change("width", json!(w)))
            }
            _ => typed.filter(|a| *a != r.angle).map(|a| change("angle", json!(a))),
        };
        if let Some(next) = next.filter(|_| !r.locked) {
            self.set_ref(id, next, None, cx);
        }
        let shown = if what == "width" { r.width } else { r.angle };
        let now = self.viewport.read(cx).ref_selected().filter(|s| s.id == id).map_or(shown, |s| {
            if what == "width" {
                s.width
            } else {
                s.angle
            }
        });
        if let Some(field) = self.fields.get(key) {
            field.input.update(cx, |i, cx| i.set_value(super::history::format_value(now), window, cx));
        }
        true
    }

    fn ref_field(&self, t: &Theme, label: String, key: &str, locked: bool, unit: &str) -> Div {
        let input = self.fields.get(key).map(|f| f.input.clone());
        let boxed = div()
            .flex_1()
            .min_w_0()
            .h(px(compact::press(26.)))
            .px(px(S_2))
            .flex()
            .items_center()
            .gap(px(S_1))
            .rounded(px(R_LG))
            .squircle()
            .bg(t.field_bg)
            .border_1()
            .border_color(t.field_edge)
            .when(locked, |d| d.opacity(0.5))
            .children(input.map(|i| {
                super::numpad::bind(div(), &i, super::numpad::kind(unit)).flex_1().min_w_0().child(
                    Input::new(&i)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .text_size(px(FS_SMALL))
                        .p_0(),
                )
            }))
            .child(text(t, FS_MICRO).flex_none().text_color(t.text_mute).child(unit.to_string()));
        ref_row(t, label).child(boxed)
    }

    fn ref_check(&self, t: &Theme, id: &'static str, label: String, on: bool, enabled: bool) -> Stateful<Div> {
        let mark = div()
            .size(px(16.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(CHECK_R))
            .squircle()
            .border_1()
            .map(|d| match on {
                true => d.bg(t.accent).border_color(t.accent).child(icon("check", 12., t.on_accent)),
                false => d.border_color(t.control_edge),
            });
        text(t, FS_SMALL)
            .id(id)
            .flex()
            .items_center()
            .gap(px(6.))
            .when(enabled, |d| d.cursor_pointer())
            .when(!enabled, |d| d.opacity(0.5))
            .child(mark)
            .child(label)
    }

    fn opacity_slider(&self, t: &Theme, r: &RefImage, cx: &mut Context<Self>) -> AnyElement {
        let track = self.ref_ui.track.clone();
        let paint = track.clone();
        let f = ((r.opacity - refimage::MIN_OPACITY) / (1. - refimage::MIN_OPACITY)).clamp(0., 1.) as f32;
        let id = r.id.clone();
        let (down_id, move_id) = (id.clone(), id.clone());
        let set = move |this: &mut Shell, x: Pixels, id: &str, cx: &mut Context<Shell>| {
            let Some(b) = this.ref_ui.track.get() else { return };
            let o = opacity_at(x / px(1.), b.origin.x / px(1.), b.size.width / px(1.));
            this.set_ref(
                id,
                change("opacity", json!(refimage::clamp_opacity((o * 100.).round() / 100.))),
                Some("opacity"),
                cx,
            );
        };
        div()
            .id("ref-opacity")
            .flex_1()
            .h(px(20.))
            .relative()
            .flex()
            .items_center()
            .cursor_pointer()
            .child(canvas(move |b, _, _| paint.set(Some(b)), |_, _, _, _| {}).absolute().size_full())
            .child(
                div()
                    .w_full()
                    .h(px(4.))
                    .rounded(px(R_PILL))
                    .bg(t.raised)
                    .child(div().h_full().w(relative(f)).rounded(px(R_PILL)).bg(t.accent)),
            )
            .child(
                div()
                    .absolute()
                    .top(px(3.))
                    .left(relative(f))
                    .ml(px(-7.))
                    .size(px(14.))
                    .rounded_full()
                    .bg(t.text)
                    .border_2()
                    .border_color(t.accent),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.ref_ui.dragging = true;
                    set(this, ev.position.x, &down_id, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, _, cx| {
                if this.ref_ui.dragging && ev.pressed_button == Some(MouseButton::Left) {
                    set(this, ev.position.x, &move_id, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    this.ref_ui.dragging = false;
                    this.viewport.update(cx, |v, _| v.end_ref_gesture());
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                    if std::mem::take(&mut this.ref_ui.dragging) {
                        this.viewport.update(cx, |v, _| v.end_ref_gesture());
                    }
                }),
            )
            .into_any_element()
    }

    /// FundaCAD 1's ImagePanel for the image the Items row selected.
    pub(super) fn ref_image_card(&mut self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let r = self.viewport.read(cx).ref_selected()?;
        let locked = r.locked;
        let title = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(S_2))
            .child(text(t, FS_BODY).font_weight(W_SEMIBOLD).min_w_0().truncate().child(r.name.clone()))
            .child(
                div()
                    .id("ref-image-close")
                    .size(px(24.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(FLOAT_TILE_RADIUS))
                    .squircle()
                    .cursor_pointer()
                    .child(icon("close", 14., t.text_mute))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.viewport.update(cx, |v, cx| v.select_ref_image(None, cx));
                    })),
            );
        let height = ref_row(t, t_("refImage.height")).child(
            text(t, FS_SMALL)
                .text_color(t.text_dim)
                .child(format!("{} mm", super::history::format_value(refimage::height_of(&r)))),
        );
        let (fx, fy, lock_id) = (r.id.clone(), r.id.clone(), r.id.clone());
        let (flip_x, flip_y) = (r.flip_x, r.flip_y);
        let flips = ref_row(t, t_("refImage.flip")).child(
            div()
                .flex()
                .gap(px(S_3))
                .child(self.ref_check(t, "ref-flip-x", "X".into(), flip_x, !locked).when(!locked, |d| {
                    d.on_click(
                        cx.listener(move |this, _, _, cx| this.set_ref(&fx, change("flipX", json!(!flip_x)), None, cx)),
                    )
                }))
                .child(self.ref_check(t, "ref-flip-y", "Y".into(), flip_y, !locked).when(!locked, |d| {
                    d.on_click(
                        cx.listener(move |this, _, _, cx| this.set_ref(&fy, change("flipY", json!(!flip_y)), None, cx)),
                    )
                })),
        );
        let lock =
            ref_row(t, t_("refImage.lock")).child(self.ref_check(t, "ref-lock", String::new(), locked, true).on_click(
                cx.listener(move |this, _, _, cx| this.set_ref(&lock_id, change("locked", json!(!locked)), None, cx)),
            ));
        let opacity = ref_row(t, t_("refImage.opacity")).child(self.opacity_slider(t, &r, cx));
        let calibrating = self.viewport.read(cx).ref_calibrating().filter(|(id, _)| *id == r.id).map(|(_, s)| s);
        let calibrate = self.ref_calibrate(t, &r, calibrating, cx);
        let card = chip(t)
            .id("ref-image-card")
            .w(px(crate::ui::compact::card_w(super::layout::width(super::layout::Part::Items))))
            .flex_none()
            .p(px(S_3))
            .flex()
            .flex_col()
            .gap(px(6.))
            .squircle()
            .occlude()
            .child(title)
            .child(self.ref_field(t, t_("refImage.width"), &field_key(&r.id, "width"), locked, "mm"))
            .child(height)
            .child(self.ref_field(t, t_("refImage.angle"), &field_key(&r.id, "angle"), locked, "°"))
            .child(opacity)
            .child(flips)
            .child(lock)
            .child(calibrate);
        Some(crate::motion::glass_in("ref-image-card-in", card).into_any_element())
    }

    /// The Calibrate button, or while calibrating its prompt, the distance box once both points are in, and Cancel.
    fn ref_calibrate(&self, t: &Theme, r: &RefImage, step: Option<Calibrating>, cx: &mut Context<Self>) -> Div {
        let id = r.id.clone();
        let Some(step) = step else {
            let enabled = !r.locked;
            let button = super::modal::action(t, "ref-calibrate", "measure", t_("refImage.calibrate"), false, enabled)
                .when(enabled, |b| {
                    b.on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(why) = this.viewport.update(cx, |v, cx| v.start_calibrate(&id, cx)) {
                            overlay::toast(cx, Toast::error(why));
                        }
                    }))
                });
            return div().pt(px(S_1)).flex().justify_end().child(button);
        };
        let prompt = match step {
            Calibrating::First => "refImage.calibrate.first",
            Calibrating::Second(_) => "refImage.calibrate.second",
            Calibrating::Distance(..) => "refImage.calibrate.type",
        };
        let cancel = super::modal::button(t, "ref-calibrate-cancel", t_("common.cancel"), false, true)
            .on_click(cx.listener(|this, _, _, cx| this.viewport.update(cx, |v, cx| v.cancel_calibrate(cx))));
        let key = field_key(&r.id, CALIB);
        let distance = matches!(step, Calibrating::Distance(..)).then(|| {
            let unit = crate::prefs::units::current().id();
            self.ref_field(t, t_("refImage.calibrate.distance"), &key, false, unit).capture_key_down(cx.listener(
                |this, ev: &KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.viewport.update(cx, |v, cx| v.cancel_calibrate(cx));
                    }
                },
            ))
        });
        div()
            .pt(px(S_1))
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(text(t, FS_SMALL).text_color(t.accent).child(t_(prompt)))
            .children(distance)
            .child(div().flex().justify_end().child(cancel))
    }

    /// The Reference images folder of the Items list, nothing while the document has none.
    pub(super) fn ref_image_rows(&mut self, t: &Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (list, selected) = {
            let v = self.viewport.read(cx);
            (v.ref_images(), v.ref_selected().map(|r| r.id))
        };
        if list.is_empty() {
            return Vec::new();
        }
        let collapsed = self.items.collapse.is_collapsed(FOLDER);
        let folder = div()
            .id("ref-images-folder")
            .flex_none()
            .h(px(compact::press(ROW)))
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(crate::items::folder_indent(0)))
            .pr(px(6.))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.items.collapse.toggle(FOLDER);
                cx.notify();
            }))
            .child(icon(if collapsed { "caretRight" } else { "caretDown" }, 12., t.text_mute))
            .child(icon("refImage", 14., t.text_dim))
            .child(text(t, FS_BODY).flex_1().min_w_0().truncate().font_weight(W_SEMIBOLD).child(t_("refImage.folder")))
            .child(
                text(t, FS_MICRO)
                    .font_weight(W_SEMIBOLD)
                    .flex_none()
                    .min_w(px(20.))
                    .h(px(16.))
                    .px(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(R_PILL))
                    .bg(t.raised)
                    .text_color(t.text_dim)
                    .child(list.len().to_string()),
            );
        let mut out = vec![folder.into_any_element()];
        if collapsed {
            return out;
        }
        let missing: Vec<bool> = {
            let v = self.viewport.read(cx);
            list.iter().map(|r| v.ref_missing(r)).collect()
        };
        for (r, missing) in list.into_iter().zip(missing) {
            out.push(self.ref_image_row(t, r, missing, selected.as_deref(), cx));
        }
        out
    }

    fn ref_image_row(
        &mut self,
        t: &Theme,
        r: RefImage,
        missing: bool,
        selected: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let raised = t.raised;
        let button = |id: String, name: &'static str, tip: String| {
            let b = div()
                .id(SharedString::from(id.clone()))
                .size(px(20.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(FLOAT_CHIP_RADIUS))
                .squircle()
                .cursor_pointer()
                .tooltip(crate::ui::tooltip::text(tip))
                .child(icon(name, 13., t.text_mute));
            hover_bg(SharedString::from(format!("{id}-bg")), b, Rgb::TRANSPARENT, raised)
        };
        let (lock_id, del_id, eye_id, row_id) = (r.id.clone(), r.id.clone(), r.id.clone(), r.id.clone());
        let (locked, hidden) = (r.locked, r.hidden);
        let lock = button(
            format!("ref-lock-{}", r.id),
            if locked { "refLocked" } else { "refUnlocked" },
            t_(if locked { "refImage.locked" } else { "refImage.unlocked" }),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            this.set_ref(&lock_id, change("locked", json!(!locked)), None, cx);
        }));
        let delete = button(format!("ref-delete-{}", r.id), "close", t_("refImage.delete")).on_click(cx.listener(
            move |this, _, _, cx| {
                cx.stop_propagation();
                if let Err(why) = this.viewport.update(cx, |v, cx| v.remove_ref_image(&del_id, cx)) {
                    log::info!("the reference image was not deleted: {why}");
                }
            },
        ));
        let eye =
            button(format!("ref-eye-{}", r.id), if hidden { "hidden" } else { "visible" }, t_("refImage.showHide"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.set_ref(&eye_id, change("hidden", json!(!hidden)), None, cx);
                }));
        let on = selected == Some(r.id.as_str());
        let name = r.name.clone();
        let label = self.rename_box(t, &rename_key(&r.id), cx).unwrap_or_else(|| {
            text(t, FS_BODY)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(if hidden { t.text_mute } else { t.text_dim })
                .child(r.name.clone())
                .into_any_element()
        });
        let row = div()
            .id(SharedString::from(format!("ref-row-{}", r.id)))
            .flex_none()
            .h(px(compact::press(ROW)))
            .flex()
            .items_center()
            .pl(px(crate::items::row_indent(1)))
            .pr(px(6.))
            .gap(px(6.))
            .rounded(px(FLOAT_CHIP_RADIUS))
            .squircle()
            .when(missing, |d| {
                let tip = t_("refImage.missingTip");
                d.tooltip(crate::ui::tooltip::text(tip))
            })
            .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                if ev.click_count() >= 2 {
                    this.viewport.update(cx, |v, cx| v.select_ref_image(Some(row_id.clone()), cx));
                    let target = crate::items::Rename::RefImage(row_id.clone());
                    this.begin_rename(&rename_key(&row_id), target, name.clone(), window, cx);
                    return;
                }
                let next = (!on).then(|| row_id.clone());
                this.viewport.update(cx, |v, cx| v.select_ref_image(next, cx));
            }))
            .child(icon("refImage", 14., t.text_dim))
            .child(label)
            .when(missing, |d| {
                d.child(text(t, FS_MICRO).flex_none().text_color(t.text_mute).child(t_("refImage.missing")))
            })
            .child(lock)
            .child(delete)
            .child(eye);
        row_bg(SharedString::from(format!("ref-row-bg-{}", r.id)), row, on, t.hover_wash, t.accent_wash)
            .into_any_element()
    }
}

fn rename_key(id: &str) -> String {
    format!("refImage:{id}")
}

fn t_(key: &str) -> String {
    t(key)
}

fn ref_row(t: &Theme, label: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .min_h(px(compact::press(26.)))
        .child(text(t, FS_SMALL).w(px(72.)).flex_none().text_color(t.text_dim).child(label))
}

#[cfg(test)]
#[path = "ref_image_tests.rs"]
mod tests;
