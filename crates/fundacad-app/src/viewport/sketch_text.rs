//! The Text tool in the view, sketchMode.ts's text placement: a click places text at the point or in the rectangle
//! around it, a drag draws its box, a click on a text edits it, and the form's values preview live.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use glam::DVec2;
use gpui::*;
use gpui_kit::component::input::{IndentInline, InputEvent, InputState, OutdentInline, Textarea, TextareaState};
use gpui_kit::component::Sizable as _;
use serde_json::{Map, Value};

use super::Viewport;
use crate::i18n::{self, tr};
use crate::shell::value_popup::walk;
use crate::sketch::text::{self, Placement, Values, ALIGNS};
use crate::sketch::Tool;
use crate::ui::field::{self, Check, Kind};
use crate::ui::tokens::{BORDER, FS_11, FS_12, S_1_5, S_3};
use crate::ui::{text, Button, Checkbox, Choice, Control as _, Field, IconButton, Popover, Select, Status};

/// TextToolPanel.vue's width and number field width.
const WIDTH: f32 = 300.;
const NUM_W: f32 = 56.;
/// TextToolPanel.vue's `<textarea rows="2">`.
const ROWS: usize = 2;
/// How far right of a point the view's right is sampled.
const PROBE: f32 = 100.;

/// The form's editors: the text, then Size, Angle and Box width.
struct Inputs {
    id: String,
    area: Entity<TextareaState>,
    nums: Vec<Entity<InputState>>,
}

impl Inputs {
    fn handles(&self, cx: &App) -> Vec<FocusHandle> {
        std::iter::once(self.area.focus_handle(cx)).chain(self.nums.iter().map(|i| i.focus_handle(cx))).collect()
    }

    fn focus(&self, n: usize, window: &mut Window, cx: &mut App) {
        match n {
            0 => self.area.update(cx, |i, cx| {
                i.focus(window, cx);
                i.select_all(window, cx);
            }),
            _ => self.nums[n - 1].update(cx, |i, cx| {
                i.focus(window, cx);
                i.select_all(window, cx);
            }),
        }
    }
}

struct Form {
    place: Placement,
    values: Values,
    at: Point<Pixels>,
}

/// The fonts the engine can draw with here, and the styles each has a face for.
#[derive(Default)]
pub struct Fonts {
    pub families: Vec<String>,
    pub styles: HashMap<String, Vec<String>>,
}

impl Fonts {
    fn read(m: &Map<String, Value>) -> Option<Self> {
        let words = |v: &Value| -> Option<Vec<String>> {
            Some(v.as_array()?.iter().filter_map(|f| f.as_str().map(str::to_string)).collect())
        };
        let styles = m.get("styles").and_then(Value::as_object).into_iter().flatten();
        Some(Self {
            families: words(m.get("families")?)?,
            styles: styles.filter_map(|(f, s)| Some((f.clone(), words(s)?))).collect(),
        })
    }

    /// Whether `font` has `style`, which one not known here keeps open.
    pub fn has(&self, font: &str, style: &str) -> bool {
        self.styles.get(font).is_none_or(|s| s.iter().any(|s| s == style))
    }
}

#[derive(Default)]
pub(super) struct TextUi {
    start: Option<(DVec2, Point<Pixels>)>,
    end: Option<DVec2>,
    form: Option<Form>,
    inputs: Option<Inputs>,
    subs: Vec<Subscription>,
    cache: Arc<text::Outlines>,
    asked: HashSet<String>,
    fonts: Fonts,
    fonts_asked: bool,
    backoff: text::Backoff,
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
        let (Some(a), Some(b)) = (self.sketch_point(at), self.sketch_point(point(at.x + px(PROBE), at.y))) else {
            return 0.;
        };
        let d = b - a;
        d.y.atan2(d.x)
    }

    /// A press with Text armed, true when it took it.
    pub(super) fn text_press(&mut self, position: Point<Pixels>, p: DVec2, cx: &mut Context<Self>) -> bool {
        if !self.texting() {
            return false;
        }
        if self.text_form_open() {
            self.text_commit(cx);
        }
        if let Some(found) = self.sketch.as_ref().and_then(|e| e.text_at(p, 0.)).cloned() {
            let phi = self.view_right_angle(position).to_degrees();
            if let Some((place, values)) = Placement::edit(&found, phi) {
                self.text_open(place, values, position, cx);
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

    /// Opens the form for a new text at `p`, in `dragged` or else in the smallest rectangle holding `p`, at the press
    /// `screen` as TextToolPanel does.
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
        self.text_open(place, values, screen, cx);
    }

    fn text_open(&mut self, place: Placement, values: Values, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.sketch_text.form = Some(Form { place, values, at });
        self.text_fonts(cx);
        cx.notify();
    }

    /// Fills the open form's text, for a shot with no keyboard, a written `\n` a new line.
    #[cfg(feature = "shot")]
    pub(super) fn text_fill(&mut self, s: &str, cx: &mut Context<Self>) {
        if let Some(f) = self.sketch_text.form.as_mut() {
            f.values.text = s.replace("\\n", "\n");
            self.sketch_text.inputs = None;
            cx.notify();
        }
    }

    pub(super) fn text_commit(&mut self, cx: &mut Context<Self>) {
        let Some(f) = self.sketch_text.form.take() else { return };
        let entity = f.place.build(&f.values);
        self.sketch_do(cx, |e| e.text_commit(entity));
    }

    fn text_blank(&self) -> bool {
        self.sketch_text.form.as_ref().is_some_and(|f| f.values.text.trim().is_empty())
    }

    /// Add and its keys: the form stays open until it holds words.
    fn text_add(&mut self, cx: &mut Context<Self>) {
        if !self.text_blank() {
            self.text_commit(cx);
        }
    }

    /// Drops the open form or a box being drawn, true when there was one.
    pub(super) fn text_cancel(&mut self, cx: &mut Context<Self>) -> bool {
        let had = self.sketch_text.form.take().is_some() || self.sketch_text.start.take().is_some();
        self.sketch_text.end = None;
        if had {
            cx.notify();
        }
        had
    }

    pub fn fonts(&self) -> &Fonts {
        &self.sketch_text.fonts
    }

    /// Asks the engine for its fonts, once.
    pub fn text_fonts(&mut self, cx: &mut Context<Self>) {
        if self.sketch_text.fonts_asked || !self.sketch_text.backoff.ready(FONTS, Instant::now()) {
            return;
        }
        let Some(client) = self.session.as_ref().map(|s| s.client.clone()) else { return };
        self.sketch_text.fonts_asked = true;
        let opened = self.win.opened;
        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { client.request("listFonts", Map::new()) }).await;
            let fonts = answer.ok().and_then(|m| Fonts::read(&m));
            let wait = Self::while_open(&this, opened, cx, |v, cx| match fonts {
                Some(fonts) => {
                    v.sketch_text.backoff.ok(FONTS);
                    v.sketch_text.fonts = fonts;
                    cx.notify();
                    None
                }
                None => {
                    v.sketch_text.fonts_asked = false;
                    Some(v.sketch_text.backoff.fail(FONTS, Instant::now()))
                }
            });
            if let Some(Some(wait)) = wait {
                cx.background_executor().timer(wait).await;
                Self::while_open(&this, opened, cx, |v, cx| {
                    if v.sketch_text.form.is_some() {
                        v.text_fonts(cx);
                    }
                    // An open Text on Face asks again as it draws.
                    cx.notify();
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
        let Some(e) = self.sketch.as_mut() else { return };
        e.texts = self.sketch_text.cache.clone();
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
            let opened = self.win.opened;
            cx.spawn(async move |this, cx| {
                let answer = cx.background_spawn(async move { client.request("tessellateText", fields) }).await;
                let polys = answer.map(|m| text::outlines(&Value::Object(m)));
                let wait = Self::while_open(&this, opened, cx, |v, cx| {
                    v.sketch_text.asked.remove(&key);
                    match polys {
                        Ok(polys) => {
                            v.sketch_text.backoff.ok(&key);
                            Arc::make_mut(&mut v.sketch_text.cache).insert(key, polys);
                            cx.notify();
                            None
                        }
                        Err(_) => Some(v.sketch_text.backoff.fail(&key, Instant::now())),
                    }
                });
                if let Some(Some(wait)) = wait {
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
            if self.sketch_text.inputs.take().is_some() {
                self.sketch_text.subs.clear();
                let focus = self.sketch_focus(cx);
                window.focus(&focus, cx);
            }
            return None;
        };
        let id = f.place.id.clone();
        if self.sketch_text.inputs.as_ref().is_none_or(|i| i.id != id) {
            let v = &f.values;
            let boxed = if v.box_width > 0. { field_text(v.box_width) } else { String::new() };
            let start = [field_text(v.height), field_text(v.angle), boxed];
            let hints = [None, None, Some("textTool.noBox")];
            let typed = v.text.clone();
            self.sketch_text.subs.clear();
            self.sketch_text.bad = [false; text::FIELDS];
            let area = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(ROWS)
                    .default_value(typed)
                    .placeholder(i18n::t("textTool.placeholder"))
            });
            let sub = cx.subscribe_in(&area, window, |this, area, ev: &InputEvent, _, cx| match ev {
                InputEvent::Change => {
                    let s = area.read(cx).value().to_string();
                    if let Some(f) = this.sketch_text.form.as_mut() {
                        let _ = text::set_field(&mut f.values, 0, &s);
                        cx.notify();
                    }
                }
                InputEvent::PressEnter { secondary: true, .. } => this.text_add(cx),
                _ => {}
            });
            self.sketch_text.subs.push(sub);
            let mut nums = Vec::new();
            for (k, (s, hint)) in start.into_iter().zip(hints).enumerate() {
                let n = k + 1;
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
                nums.push(input);
            }
            let first = area.clone();
            window.defer(cx, move |window, cx| {
                first.update(cx, |i, cx| {
                    i.focus(window, cx);
                    i.select_all(window, cx);
                });
                window.dismiss_virtual_keyboard();
            });
            self.sketch_text.inputs = Some(Inputs { id, area, nums });
        }
        let body = self.text_panel(window, cx)?;
        let at = self.sketch_text.form.as_ref()?.at;
        Some(Popover::new("text-panel").at(at).solid().child(body).into_any_element())
    }

    fn text_panel(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let t = crate::theme::ActiveTheme::theme(&**cx).clone();
        let f = self.sketch_text.form.as_ref()?;
        let inputs = self.sketch_text.inputs.as_ref()?;
        let v = &f.values;
        let area = {
            let focus = inputs.area.focus_handle(cx).is_focused(window);
            let l = field::look(&t, Kind::Text, Check::Fine, Status { focus, ..Status::REST });
            // The multiline input would indent on Tab.
            let next = cx.listener(|this: &mut Self, _: &IndentInline, w, cx| {
                this.text_walk(false, w, cx);
                cx.stop_propagation();
            });
            let previous = cx.listener(|this: &mut Self, _: &OutdentInline, w, cx| {
                this.text_walk(true, w, cx);
                cx.stop_propagation();
            });
            l.apply(div()).capture_action(next).capture_action(previous).child(
                Textarea::new(&inputs.area).appearance(false).bordered(false).xsmall().p_0().text_size(px(l.text)),
            )
        };
        let field = |n: usize| {
            let input = &inputs.nums[n - 1];
            let check = if self.sketch_text.bad[n] { Check::Error } else { Check::Fine };
            Field::new(("text-field", n))
                .input(input.clone())
                .check(check)
                .focused(input.focus_handle(cx).is_focused(window))
        };
        let label = |key: &str| div().flex_none().whitespace_nowrap().child(i18n::t(key));
        let row = || div().flex().items_center().gap(px(S_1_5));
        let this = cx.entity().downgrade();
        let set = move |apply: fn(&mut Values, &SharedString)| {
            let this = this.clone();
            move |picked: &SharedString, _: &mut Window, cx: &mut App| {
                let _ = this.update(cx, |vp, cx| {
                    if let Some(f) = vp.sketch_text.form.as_mut() {
                        apply(&mut f.values, picked);
                        cx.notify();
                    }
                });
            }
        };
        let toggle = |flip: fn(&mut Values)| {
            cx.listener(move |this: &mut Self, _: &ClickEvent, _, cx| {
                if let Some(f) = this.sketch_text.form.as_mut() {
                    flip(&mut f.values);
                    cx.notify();
                }
            })
        };
        let fonts = text::font_menu(v.font.as_deref(), &self.sketch_text.fonts.families)
            .into_iter()
            .map(|font| match font {
                Some(f) => Choice::new(f.clone(), f),
                None => Choice::new("", i18n::t("textTool.defaultFont")),
            })
            .collect();
        let font = Select::new("text-font", fonts, v.font.clone().unwrap_or_default())
            .on_change(set(|v, picked| v.font = (!picked.is_empty()).then(|| picked.to_string())));
        let aligns = ALIGNS.iter().map(|a| Choice::new(*a, i18n::t(&format!("textTool.align.{a}")))).collect();
        let align = Select::new("text-align", aligns, v.align).on_change(set(|v, picked| {
            if let Some(a) = ALIGNS.iter().find(|a| **a == picked.as_ref()) {
                v.align = a;
            }
        }));
        let problems = (1..text::FIELDS).filter(|n| self.sketch_text.bad[*n]).map(|n| {
            let typed = inputs.nums[n - 1].read(cx).value().to_string();
            text(&t, FS_11).text_color(t.error).child(tr!("field.problem.invalidNumber", number = typed))
        });
        let add = Button::new("text-add", i18n::t("textTool.add"))
            .primary()
            .icon("check")
            .disabled(self.text_blank())
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.text_add(cx)));
        let cancel = IconButton::new("text-cancel", "close").card().title(i18n::t("common.cancel")).on_click(
            cx.listener(|this, _: &ClickEvent, _, cx| {
                this.text_cancel(cx);
            }),
        );
        let panel = text(&t, FS_12)
            .flex()
            .flex_col()
            .w(px(WIDTH - 2. * (S_3 + BORDER)))
            .gap(px(S_1_5))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(area)
            .child(font)
            .child(
                row()
                    .child(label("textTool.size"))
                    .child(div().w(px(NUM_W)).child(field(1)))
                    .child(label("textTool.angle"))
                    .child(div().w(px(NUM_W)).child(field(2))),
            )
            .child(
                row()
                    .child(Checkbox::new("text-bold", v.bold).label("B").on_click(toggle(|v| v.bold = !v.bold)))
                    .child(Checkbox::new("text-italic", v.italic).label("I").on_click(toggle(|v| v.italic = !v.italic)))
                    .child(div().flex_1().child(align)),
            )
            .child(row().child(label("textTool.boxWidth")).child(field(3)))
            .children(problems)
            .child(row().justify_end().child(add).child(cancel));
        Some(panel)
    }

    /// Moves to the next field of the form, or the previous one.
    fn text_walk(&self, back: bool, window: &mut Window, cx: &mut App) -> bool {
        let Some(inputs) = self.sketch_text.inputs.as_ref() else { return false };
        let handles = inputs.handles(cx);
        let from = handles.iter().position(|h| h.is_focused(window));
        let Some(next) = walk(handles.len(), from, back) else { return false };
        inputs.focus(next, window, cx);
        true
    }

    /// Tab, Enter and Esc for the open form, true when it took the key.
    pub(super) fn text_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.sketch_text.form.is_none() {
            return false;
        }
        let m = ks.modifiers;
        let in_area = self.sketch_text.inputs.as_ref().is_some_and(|i| i.area.focus_handle(cx).is_focused(window));
        // TextToolPanel.vue: Enter is a new line in the text, Ctrl or Cmd with Enter adds.
        if ks.key == "enter" && (m.control || m.platform) && !m.alt {
            self.text_add(cx);
            cx.stop_propagation();
            return true;
        }
        if m.control || m.alt || m.platform {
            return false;
        }
        match ks.key.as_str() {
            "tab" => {
                if !self.text_walk(m.shift, window, cx) {
                    return false;
                }
            }
            "enter" if in_area => return false,
            "enter" if !m.shift => self.text_add(cx),
            "escape" => {
                if !crate::ui::select::close_open(cx) {
                    self.text_cancel(cx);
                }
            }
            _ => return false,
        }
        cx.stop_propagation();
        true
    }
}
