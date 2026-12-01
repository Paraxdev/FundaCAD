//! The Text tool in the view, sketchMode.ts's text placement: a click places text at the point or in the rectangle
//! around it, a drag draws its box, a click on a text edits it, and the form's values preview live.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use glam::DVec2;
use gpui::*;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::Sizable as _;
use serde_json::{Map, Value};

use super::Viewport;
use crate::i18n::{self, tr};
use crate::prefs::checkbox_led;
use crate::shell::value_popup::walk;
use crate::shell::{menu_row, picker, popup};
use crate::sketch::text::{self, Placement, Values, ALIGNS};
use crate::sketch::Tool;
use crate::theme::{Rgb, Theme, FS_MICRO, FS_SMALL, R_MD, R_SM, S_0, S_1, S_2};
use crate::ui::{icon, text};

/// TextToolPanel.vue's width, gap between rows, number field width and how tall a dropdown grows before it scrolls.
const WIDTH: f32 = 300.;
const GAP: f32 = 6.;
const NUM_W: f32 = 56.;
const MENU_H: f32 = 320.;
/// TextToolPanel.vue's plain corner.
const RADIUS: f32 = 6.;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Font,
    Align,
}

struct Form {
    place: Placement,
    values: Values,
    at: Point<Pixels>,
}

#[derive(Default)]
pub(super) struct TextUi {
    start: Option<(DVec2, Point<Pixels>)>,
    end: Option<DVec2>,
    form: Option<Form>,
    inputs: Option<(String, Vec<Entity<InputState>>)>,
    subs: Vec<Subscription>,
    cache: HashMap<String, Vec<Vec<DVec2>>>,
    asked: HashSet<String>,
    fonts: Vec<String>,
    fonts_asked: bool,
    backoff: text::Backoff,
    menu: Option<(Menu, Point<Pixels>)>,
    bad: [bool; text::FIELDS],
}

const FONTS: &str = "listFonts";

fn field_text(v: f64) -> String {
    super::sketch_pattern::field_text(v)
}

impl Viewport {
    pub(super) fn texting(&self) -> bool {
        self.sketch.as_ref().is_some_and(|e| e.tool == Tool::Text)
    }

    pub(super) fn text_form_open(&self) -> bool {
        self.sketch_text.form.is_some()
    }

    /// The plane angle of screen-right, so text follows a turned view.
    fn view_right_angle(&self, at: Point<Pixels>) -> f64 {
        let (Some(a), Some(b)) = (self.sketch_point(at), self.sketch_point(point(at.x + px(100.), at.y))) else {
            return 0.;
        };
        let d = b - a;
        d.y.atan2(d.x)
    }

    /// The stored text whose outline box holds `p`.
    fn text_at(&self, p: DVec2) -> Option<Value> {
        let e = self.sketch.as_ref()?;
        e.entities
            .iter()
            .rev()
            .find(|x| {
                x["type"] == "text"
                    && self.sketch_text.cache.get(&text::cache_key(x)).is_some_and(|polys| {
                        let o = text::anchor(x);
                        let pts = polys.iter().flatten();
                        let (lo, hi) = pts.fold((DVec2::splat(f64::MAX), DVec2::splat(f64::MIN)), |(lo, hi), q| {
                            (lo.min(*q + o), hi.max(*q + o))
                        });
                        p.cmpge(lo).all() && p.cmple(hi).all()
                    })
            })
            .cloned()
    }

    /// A press with Text armed, true when it took it.
    pub(super) fn text_press(&mut self, position: Point<Pixels>, p: DVec2, cx: &mut Context<Self>) -> bool {
        if !self.texting() {
            return false;
        }
        if self.text_form_open() {
            self.text_commit(cx);
        }
        if let Some(found) = self.text_at(p) {
            let phi = self.view_right_angle(position).to_degrees();
            if let Some((place, values)) = Placement::edit(&found, phi) {
                self.text_open(place, values, point(position.x + px(16.), position.y + px(16.)), cx);
            }
            return true;
        }
        self.sketch_text.start = Some((p, position));
        self.sketch_text.end = None;
        true
    }

    pub(super) fn text_drag(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if self.sketch_text.start.is_none() {
            return false;
        }
        self.sketch_text.end = self.sketch_point(position);
        cx.notify();
        true
    }

    /// The box being dragged, its corners closed, for the construction preview.
    pub(super) fn text_drag_rect(&self) -> Option<Vec<DVec2>> {
        let ((a, _), b) = (self.sketch_text.start?, self.sketch_text.end?);
        Some(vec![a, DVec2::new(b.x, a.y), b, DVec2::new(a.x, b.y), a])
    }

    pub(super) fn text_release(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((s, screen)) = self.sketch_text.start.take() else { return false };
        let end = self.sketch_text.end.take();
        let phi = self.view_right_angle(screen);
        let dragged = end.and_then(|end| text::drag_box(s, end, phi));
        self.text_place(s, dragged, screen, phi, cx);
        true
    }

    /// Opens the form for a new text at `p`, in `dragged` or else in the smallest rectangle holding `p`.
    pub(super) fn text_place(
        &mut self,
        p: DVec2,
        dragged: Option<text::TextBox>,
        screen: Point<Pixels>,
        phi: f64,
        cx: &mut Context<Self>,
    ) {
        let Some(e) = self.sketch.as_ref() else { return };
        let rect = dragged.or_else(|| text::rect_containing(&e.solved.entities, p, phi));
        let (place, values) = Placement::new(e.text_id(), p, rect, e.construction, phi.to_degrees());
        let at = match rect {
            Some(_) => self.to_screen(e.plane.to_3d(place.anchor).as_vec3()).unwrap_or(screen),
            None => point(screen.x + px(16.), screen.y + px(16.)),
        };
        self.text_open(place, values, at, cx);
    }

    fn text_open(&mut self, place: Placement, values: Values, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.sketch_text.form = Some(Form { place, values, at });
        self.text_fonts(cx);
        cx.notify();
    }

    /// Fills the open form's text, for a shot with no keyboard.
    #[cfg(feature = "shot")]
    pub(super) fn text_fill(&mut self, s: &str, cx: &mut Context<Self>) {
        if let Some(f) = self.sketch_text.form.as_mut() {
            f.values.text = s.to_string();
            self.sketch_text.inputs = None;
            cx.notify();
        }
    }

    pub(super) fn text_commit(&mut self, cx: &mut Context<Self>) {
        let Some(f) = self.sketch_text.form.take() else { return };
        let entity = f.place.build(&f.values);
        self.sketch_do(cx, |e| e.text_commit(entity));
    }

    /// Drops the open form or a box being drawn, true when there was one.
    /// Esc with a dropdown open closes only the dropdown.
    pub(super) fn text_menu_close(&mut self, cx: &mut Context<Self>) -> bool {
        let had = self.sketch_text.menu.take().is_some();
        if had {
            cx.notify();
        }
        had
    }

    pub(super) fn text_cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let had = self.sketch_text.form.take().is_some() || self.sketch_text.start.take().is_some();
        self.sketch_text.end = None;
        if had {
            cx.notify();
        }
        had
    }

    fn text_fonts(&mut self, cx: &mut Context<Self>) {
        if self.sketch_text.fonts_asked || !self.sketch_text.backoff.ready(FONTS, Instant::now()) {
            return;
        }
        let Some(client) = self.session.as_ref().map(|s| s.client.clone()) else { return };
        self.sketch_text.fonts_asked = true;
        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { client.request("listFonts", Map::new()) }).await;
            let families: Option<Vec<String>> = answer.ok().and_then(|m| {
                let list = m.get("families")?.as_array()?;
                Some(list.iter().filter_map(|f| f.as_str().map(str::to_string)).collect())
            });
            let wait = this.update(cx, |v, cx| match families {
                Some(families) => {
                    v.sketch_text.backoff.ok(FONTS);
                    v.sketch_text.fonts = families;
                    cx.notify();
                    None
                }
                None => {
                    v.sketch_text.fonts_asked = false;
                    Some(v.sketch_text.backoff.fail(FONTS, Instant::now()))
                }
            });
            if let Ok(Some(wait)) = wait {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |v, cx| {
                    if v.sketch_text.form.is_some() {
                        v.text_fonts(cx);
                    }
                });
            }
        })
        .detach();
    }

    /// Each stored text and the form's preview, by id, as plane polylines. The text being edited shows as its preview.
    pub(super) fn text_shapes(&self) -> Vec<(String, bool, Vec<Vec<DVec2>>)> {
        let Some(e) = self.sketch.as_ref() else { return Vec::new() };
        let preview = self.sketch_text.form.as_ref().map(|f| f.place.build(&f.values));
        let editing = preview.as_ref().and_then(|p| p["id"].as_str());
        let stored = e.entities.iter().filter(|x| x["type"] == "text" && x["id"].as_str() != editing);
        let mut out = Vec::new();
        for (x, live) in stored.map(|x| (x, false)).chain(preview.iter().map(|p| (p, true))) {
            let Some(polys) = self.sketch_text.cache.get(&text::cache_key(x)) else { continue };
            let o = text::anchor(x);
            let id = x["id"].as_str().unwrap_or("").to_string();
            out.push((id, live, polys.iter().map(|p| p.iter().map(|q| *q + o).collect()).collect()));
        }
        out
    }

    /// Asks the engine for each outline not cached yet, as FC1's warmText does on paint.
    pub(super) fn text_warm(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.sketch.as_ref() else { return };
        let preview = self.sketch_text.form.as_ref().map(|f| f.place.build(&f.values));
        let wanted: Vec<Value> =
            e.entities.iter().filter(|x| x["type"] == "text").chain(preview.iter()).cloned().collect();
        let Some(client) = self.session.as_ref().map(|s| s.client.clone()) else { return };
        let now = Instant::now();
        for x in wanted {
            let key = text::cache_key(&x);
            if self.sketch_text.cache.contains_key(&key)
                || !self.sketch_text.backoff.ready(&key, now)
                || !self.sketch_text.asked.insert(key.clone())
            {
                continue;
            }
            let mut fields = Map::new();
            fields.insert("entity".into(), text::at_origin(&x));
            if let Some(path) = x["pathRef"].as_str().and_then(|r| e.entities.iter().find(|y| y["id"] == r)) {
                fields.insert("pathEntity".into(), path.clone());
            }
            let client = client.clone();
            cx.spawn(async move |this, cx| {
                let answer = cx.background_spawn(async move { client.request("tessellateText", fields) }).await;
                let polys = answer.map(|m| text::outlines(&Value::Object(m)));
                let wait = this.update(cx, |v, cx| {
                    v.sketch_text.asked.remove(&key);
                    match polys {
                        Ok(polys) => {
                            v.sketch_text.backoff.ok(&key);
                            v.sketch_text.cache.insert(key, polys);
                            cx.notify();
                            None
                        }
                        Err(_) => Some(v.sketch_text.backoff.fail(&key, Instant::now())),
                    }
                });
                if let Ok(Some(wait)) = wait {
                    cx.background_executor().timer(wait).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                }
            })
            .detach();
        }
    }

    /// The open form, TextToolPanel.vue: the text, the font, Size and Angle, Bold, Italic and the align, the box width,
    /// what was refused, then Add and Cancel.
    pub(super) fn text_popup(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.texting() && self.sketch_text.form.is_some() {
            self.sketch_text.form = None;
        }
        let Some(f) = self.sketch_text.form.as_ref() else {
            self.sketch_text.menu = None;
            if self.sketch_text.inputs.take().is_some() {
                self.sketch_text.subs.clear();
                let focus = self.sketch_focus(cx);
                window.focus(&focus, cx);
            }
            return None;
        };
        let id = f.place.id.clone();
        if self.sketch_text.inputs.as_ref().is_none_or(|(i, _)| *i != id) {
            let v = &f.values;
            let boxed = if v.box_width > 0. { field_text(v.box_width) } else { String::new() };
            let start = [v.text.clone(), field_text(v.height), field_text(v.angle), boxed];
            let hints = [Some("textTool.placeholder"), None, None, Some("textTool.noBox")];
            let mut made = Vec::new();
            self.sketch_text.subs.clear();
            self.sketch_text.bad = [false; text::FIELDS];
            self.sketch_text.menu = None;
            for (n, (s, hint)) in start.into_iter().zip(hints).enumerate() {
                let input = cx.new(|cx| {
                    let i = InputState::new(window, cx).default_value(s);
                    match hint {
                        Some(h) => i.placeholder(i18n::t(h)),
                        None => i,
                    }
                });
                let sub = cx.subscribe_in(&input, window, move |this, input, ev: &InputEvent, _, cx| {
                    if !matches!(ev, InputEvent::Change) {
                        return;
                    }
                    let s = input.read(cx).value().to_string();
                    let Some(f) = this.sketch_text.form.as_mut() else { return };
                    this.sketch_text.bad[n] = text::set_field(&mut f.values, n, &s).is_err();
                    cx.notify();
                });
                self.sketch_text.subs.push(sub);
                made.push(input);
            }
            let first = made[0].clone();
            window.defer(cx, move |window, cx| focus_all(&first, window, cx));
            self.sketch_text.inputs = Some((id, made));
        }
        let t = crate::theme::ActiveTheme::theme(&**cx).clone();
        let panel = self.text_panel(&t, window, cx)?;
        let at = self.sketch_text.form.as_ref()?.at;
        let menu = self.text_menu(&t, cx);
        let panel = deferred(anchored().position(at).snap_to_window_with_margin(px(S_2)).child(panel));
        Some(div().child(panel).children(menu).into_any_element())
    }

    fn text_panel(&self, t: &Theme, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let f = self.sketch_text.form.as_ref()?;
        let (_, inputs) = self.sketch_text.inputs.as_ref()?;
        let v = &f.values;
        let field = |n: usize| {
            let input = &inputs[n];
            let edge = match (self.sketch_text.bad[n], input.focus_handle(cx).is_focused(window)) {
                (true, _) => t.error,
                (false, true) => t.accent,
                (false, false) => t.control_edge,
            };
            div()
                .min_w_0()
                .px(px(S_1))
                .py(px(S_0))
                .rounded(px(R_SM))
                .bg(t.field_bg)
                .border_1()
                .border_color(edge)
                .child(
                    Input::new(input)
                        .appearance(false)
                        .bordered(false)
                        .focus_bordered(false)
                        .xsmall()
                        .text_size(px(FS_SMALL))
                        .p_0(),
                )
        };
        let label = |key: &str| div().flex_none().whitespace_nowrap().child(i18n::t(key));
        let row = || div().flex().items_center().gap(px(GAP));
        let open = |which: Menu| {
            cx.listener(move |this: &mut Self, ev: &ClickEvent, _, cx| {
                this.sketch_text.menu = match this.sketch_text.menu {
                    Some((m, _)) if m == which => None,
                    _ => Some((which, ev.position())),
                };
                cx.notify();
            })
        };
        let toggle = |flip: fn(&mut Values)| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                if let Some(f) = this.sketch_text.form.as_mut() {
                    flip(&mut f.values);
                    cx.notify();
                }
            })
        };
        let font = v.font.clone().unwrap_or_else(|| i18n::t("textTool.defaultFont"));
        let problems = (1..text::FIELDS).filter(|n| self.sketch_text.bad[*n]).map(|n| {
            let typed = inputs[n].read(cx).value().to_string();
            text(t, FS_MICRO).text_color(t.error).child(tr!("field.problem.invalidNumber", number = typed))
        });
        let button = |id: &'static str, bg: Rgb, ink: Rgb| {
            text(t, FS_SMALL)
                .id(id)
                .flex()
                .items_center()
                .gap(px(S_1))
                .px(px(S_2 + S_0))
                .py(px(S_1))
                .rounded(px(R_MD))
                .bg(bg)
                .text_color(ink)
                .cursor_pointer()
        };
        let add = button("text-add", t.ok, t.on_accent)
            .child(icon("check", 13., t.on_accent))
            .child(i18n::t("textTool.add"))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.text_commit(cx);
                }),
            );
        let cancel = button("text-cancel", t.raised_2, t.text).child(icon("close", 13., t.text)).on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.text_cancel(cx);
            }),
        );
        let panel = div()
            .flex()
            .flex_col()
            .overflow_hidden()
            .border_1()
            .shadow(t.float_shadow.clone())
            .occlude()
            .id("text-panel")
            .w(px(WIDTH))
            .p(px(S_2))
            .gap(px(GAP))
            .rounded(px(RADIUS))
            .bg(t.float_bg_solid)
            .border_color(t.line_strong)
            .text_size(px(FS_SMALL))
            .text_color(t.text)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(field(0).w_full().py(px(S_1)))
            .child(picker(t, "text-font", font).w_full().on_click(open(Menu::Font)))
            .child(
                row()
                    .child(label("textTool.size"))
                    .child(field(1).w(px(NUM_W)))
                    .child(label("textTool.angle"))
                    .child(field(2).w(px(NUM_W))),
            )
            .child(
                row()
                    .child(checkbox_led(t, "text-bold", "B", v.bold).on_click(toggle(|v| v.bold = !v.bold)))
                    .child(checkbox_led(t, "text-italic", "I", v.italic).on_click(toggle(|v| v.italic = !v.italic)))
                    .child(
                        picker(t, "text-align", i18n::t(&format!("textTool.align.{}", v.align)))
                            .flex_1()
                            .on_click(open(Menu::Align)),
                    ),
            )
            .child(row().child(label("textTool.boxWidth")).child(field(3).flex_1()))
            .children(problems)
            .child(row().justify_end().child(add).child(cancel));
        Some(panel)
    }

    /// The open font or align dropdown under its picker.
    fn text_menu(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (which, pos) = self.sketch_text.menu?;
        let v = &self.sketch_text.form.as_ref()?.values;
        let pick = |set: Box<dyn Fn(&mut Values)>| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                this.sketch_text.menu = None;
                if let Some(f) = this.sketch_text.form.as_mut() {
                    set(&mut f.values);
                }
                cx.notify();
            })
        };
        let rows: Vec<AnyElement> = match which {
            Menu::Font => text::font_menu(v.font.as_deref(), &self.sketch_text.fonts)
                .into_iter()
                .enumerate()
                .map(|(i, font)| {
                    let label = font.clone().unwrap_or_else(|| i18n::t("textTool.defaultFont"));
                    let on = font == v.font;
                    menu_row(t, ("text-font-menu", i), label, on)
                        .on_click(pick(Box::new(move |v| v.font = font.clone())))
                        .into_any_element()
                })
                .collect(),
            Menu::Align => ALIGNS
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    menu_row(t, ("text-align-menu", i), i18n::t(&format!("textTool.align.{a}")), v.align == *a)
                        .on_click(pick(Box::new(move |v| v.align = ALIGNS[i])))
                        .into_any_element()
                })
                .collect(),
        };
        let list = div().id("text-menu").flex().flex_col().max_h(px(MENU_H)).overflow_y_scroll().children(rows);
        let close = cx.listener(|this, _: &MouseDownEvent, _, cx| {
            this.sketch_text.menu = None;
            cx.notify();
        });
        Some(popup(t, pos, close, vec![list.into_any_element()]).into_any_element())
    }

    /// Tab, Enter and Esc for the open form, true when it took the key.
    pub(super) fn text_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.sketch_text.form.is_none() {
            return false;
        }
        let m = ks.modifiers;
        if m.control || m.alt || m.platform {
            return false;
        }
        match ks.key.as_str() {
            "tab" => {
                let Some((_, inputs)) = self.sketch_text.inputs.as_ref() else { return false };
                let from = inputs.iter().position(|i| i.focus_handle(cx).is_focused(window));
                let Some(next) = walk(inputs.len(), from, m.shift) else { return false };
                let input = inputs[next].clone();
                focus_all(&input, window, cx);
            }
            "enter" if !m.shift => {
                self.sketch_text.menu = None;
                self.text_commit(cx);
            }
            "escape" => {
                if !self.text_menu_close(cx) {
                    self.text_cancel(cx);
                }
            }
            _ => return false,
        }
        cx.stop_propagation();
        true
    }
}

fn focus_all(input: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    input.update(cx, |i, cx| {
        i.focus(window, cx);
        i.select_all(window, cx);
    });
}
