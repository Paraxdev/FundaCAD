//! The Text tool in the view, sketchMode.ts's text placement: a click places text at the point or in the rectangle
//! around it, a drag draws its box, a click on a text edits it, and the form's values preview live.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use glam::DVec2;
use gpui::*;
use gpui_kit::component::input::{InputEvent, InputState};
use serde_json::{Map, Value};

use super::Viewport;
use crate::i18n::t;
use crate::shell::value_popup::{Act, Field, ValuePopup};
use crate::sketch::text::{self, Placement, Values, ALIGNS};
use crate::sketch::Tool;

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
            let _ = this.update(cx, |v, _| match families {
                Some(families) => {
                    v.sketch_text.backoff.ok(FONTS);
                    v.sketch_text.fonts = families;
                }
                None => {
                    v.sketch_text.fonts_asked = false;
                    v.sketch_text.backoff.fail(FONTS, Instant::now());
                }
            });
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

    /// The open form, TextToolPanel.vue as a value popup: text, size, angle and box width, then Bold, Italic, the
    /// aligns and the font.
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
        if self.sketch_text.inputs.as_ref().is_none_or(|(i, _)| *i != id) {
            let v = &f.values;
            let start = [v.text.clone(), field_text(v.height), field_text(v.angle), field_text(v.box_width)];
            let mut made = Vec::new();
            self.sketch_text.subs.clear();
            for (n, s) in start.into_iter().enumerate() {
                let input = cx.new(|cx| InputState::new(window, cx).default_value(s));
                let sub = cx.subscribe_in(&input, window, move |this, input, ev: &InputEvent, _, cx| {
                    if !matches!(ev, InputEvent::Change) {
                        return;
                    }
                    let s = input.read(cx).value().to_string();
                    let Some(v) = this.sketch_text.form.as_mut().map(|f| &mut f.values) else { return };
                    let num = s.trim().parse::<f64>().ok();
                    match (n, num) {
                        (0, _) => v.text = s,
                        (1, Some(x)) if x > 0. => v.height = x,
                        (2, Some(x)) => v.angle = x,
                        (3, Some(x)) if x >= 0. => v.box_width = x,
                        _ => return,
                    }
                    cx.notify();
                });
                self.sketch_text.subs.push(sub);
                made.push(input);
            }
            let first = made[0].clone();
            window.defer(cx, move |window, cx| {
                first.update(cx, |i, cx| {
                    i.focus(window, cx);
                    i.select_all(window, cx);
                })
            });
            self.sketch_text.inputs = Some((id.clone(), made));
        }
        let popup = self.text_popup_rows(cx.entity().downgrade())?;
        let t = crate::theme::ActiveTheme::theme(&**cx).clone();
        let (ok, cancel) = (cx.entity().downgrade(), cx.entity().downgrade());
        Some(popup.render(
            &t,
            window,
            cx,
            move |_, cx| {
                let _ = ok.update(cx, |v, cx| v.text_commit(cx));
            },
            move |_, cx| {
                let _ = cancel.update(cx, |v, cx| v.text_cancel(cx));
            },
        ))
    }

    fn text_popup_rows(&self, me: WeakEntity<Self>) -> Option<ValuePopup> {
        let f = self.sketch_text.form.as_ref()?;
        let (_, inputs) = self.sketch_text.inputs.as_ref()?;
        let v = &f.values;
        let labels =
            [("textTool.text", ""), ("textTool.size", "mm"), ("textTool.angle", ""), ("textTool.boxWidth", "")];
        let mut popup = ValuePopup::new(format!("text:{}", f.place.id)).at(Some(f.at));
        for ((label, unit), input) in labels.into_iter().zip(inputs) {
            popup = popup.field(Field::new(t(label), unit).input(input.clone()));
        }
        let set = move |change: fn(&mut Values, &[String])| {
            let me = me.clone();
            move |_: &mut Window, cx: &mut App| {
                let _ = me.update(cx, |v, cx| {
                    let fonts = v.sketch_text.fonts.clone();
                    if let Some(f) = v.sketch_text.form.as_mut() {
                        change(&mut f.values, &fonts);
                        cx.notify();
                    }
                });
            }
        };
        popup = popup.chip(t("textTool.bold"), v.bold, set(|v, _| v.bold = !v.bold)).chip(
            t("textTool.italic"),
            v.italic,
            set(|v, _| v.italic = !v.italic),
        );
        let aligns: [fn(&mut Values, &[String]); 3] =
            [|v, _| v.align = ALIGNS[0], |v, _| v.align = ALIGNS[1], |v, _| v.align = ALIGNS[2]];
        for (a, change) in ALIGNS.iter().zip(aligns) {
            popup = popup.chip(t(&format!("textTool.align.{a}")), v.align == *a, set(change));
        }
        let font = v.font.clone().unwrap_or_else(|| t("textTool.defaultFont"));
        Some(popup.chip(font, v.font.is_some(), set(|v, fonts| v.font = text::next_font(v.font.as_deref(), fonts))))
    }

    /// Tab, Enter and Esc for the open form, true when it took the key.
    pub(super) fn text_key(&mut self, ks: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.sketch_text.form.is_none() {
            return false;
        }
        let Some(popup) = self.text_popup_rows(cx.entity().downgrade()) else { return false };
        match popup.key(ks, window, cx) {
            Some(Act::Commit) => self.text_commit(cx),
            Some(Act::Cancel) => {
                self.text_cancel(cx);
            }
            Some(Act::Walked) => {}
            None => return false,
        }
        cx.stop_propagation();
        true
    }
}
