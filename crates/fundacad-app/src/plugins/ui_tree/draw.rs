//! Draws a checked tree with the app's own kit, theme tokens and states. Field values come from the surface: the
//! feature's values for a feature form, the host's copy seeded from `default` for a logic panel.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::{json, Map, Value};

use super::entry::TextEntry;
use super::{ButtonStyle, ChoiceStyle, Kind, Node, Strings, Tone};
use crate::i18n::tr;
use crate::plugins::shapes::{Part, Preview};
use crate::theme::Theme;
use crate::ui::button::{Button, Variant};
use crate::ui::choice_list::Choice;
use crate::ui::controls::{Segmented, Slider, SEG_INSET, SEG_MIN_W, SLIDER_TRACK};
use crate::ui::look::Control as _;
use crate::ui::section::{FoldHeader, SectionHeader};
use crate::ui::select::Select;
use crate::ui::toggle::Toggle;
use crate::ui::tokens::*;
use crate::viewport::placing::{Carried, Land, Placement};

/// What the person did to a node, sent to the plugin as a `ui` event.
#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub node: String,
    pub action: &'static str,
    pub value: Value,
}

/// How a surface's nodes are put into the view.
#[derive(Clone, Default)]
pub struct Placing {
    /// The shape the surface shows, which a drag carries.
    pub part: Option<Part>,
    /// The key of what the next click in the view places, `Carried::key`.
    pub armed: Option<SharedString>,
    /// Whether a pinned head leaves the list below it enough room to scroll on its own.
    pub tall: bool,
}

/// Options a dropdown still shows side by side.
const ABREAST: usize = 4;
const ABREAST_IN_ROW: usize = 2;

pub type Emit = Rc<dyn Fn(Action, &mut Window, &mut App)>;

pub struct Surface<'a> {
    /// Prefixes element ids, so two surfaces of one plugin never share one.
    pub key: &'a str,
    pub strings: &'a Strings,
    pub values: &'a Map<String, Value>,
    pub emit: Emit,
    pub placing: Placing,
    /// The width of the card it stands in.
    pub width: f32,
}

impl Surface<'_> {
    /// The width its options have side by side.
    fn room(&self) -> f32 {
        self.width - 2. * (S_4 + SEG_INSET + BORDER)
    }
}

/// The number a field holds, its default, its min or zero.
pub fn number_of(node: &Node, values: &Map<String, Value>) -> f64 {
    let min = match node.kind {
        Kind::Number { min, .. } | Kind::Slider { min, .. } => min,
        _ => None,
    };
    node.field().and_then(|f| values.get(f)).or(node.default.as_ref()).and_then(Value::as_f64).or(min).unwrap_or(0.0)
}

/// One step up or down, kept within min and max.
pub fn stepped(v: f64, dir: f64, step: Option<f64>, min: Option<f64>, max: Option<f64>) -> f64 {
    let n = v + dir * step.unwrap_or(1.0);
    let n = min.map_or(n, |m| n.max(m));
    max.map_or(n, |m| n.min(m))
}

fn caption(t: &Theme, s: &str, tone: Tone) -> Div {
    let c = match tone {
        Tone::Normal => t.text,
        Tone::Dim => t.text_mute,
        Tone::Warn => t.warn,
        Tone::Error => t.error,
    };
    crate::ui::text(t, FS_12).text_color(c).child(SharedString::from(s.to_owned()))
}

fn eid(s: &Surface, node: &Node, part: &str) -> ElementId {
    ElementId::Name(format!("plugin-ui:{}:{}:{part}", s.key, node.id).into())
}

/// A section that opens and closes under its title, which stays as the person left it while the surface is up.
#[derive(IntoElement)]
struct Folding {
    id: ElementId,
    title: SharedString,
    closed: bool,
    kids: Vec<AnyElement>,
}

impl RenderOnce for Folding {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Folding { id, title, closed, kids } = self;
        let open = window.use_keyed_state(id.clone(), cx, |_, _| !closed);
        let now = *open.read(cx);
        let head = FoldHeader::new(id, title, now).on_click(move |_, _, cx| {
            open.update(cx, |v, cx| {
                *v = !*v;
                cx.notify();
            })
        });
        div().flex().flex_col().gap(px(S_2)).child(head).when(now, |d| d.children(kids))
    }
}

/// Whether the options stand side by side in `room` pixels, by a rough width of their labels.
pub(super) fn abreast(options: &[(Value, String)], most: usize, room: f32, strings: &Strings) -> bool {
    let wide = |s: &str| s.chars().map(|c| if c as u32 >= 0x2e80 { FS_13 } else { FS_13 * 0.56 }).sum::<f32>();
    let least = crate::ui::compact::press(SEG_MIN_W);
    let taken: f32 = options.iter().map(|(_, l)| (wide(strings.t(l)) + 2. * S_3).max(least) + SEG_INSET).sum();
    options.len() <= most && taken - SEG_INSET <= room
}

pub fn draw(t: &Theme, node: &Node, s: &Surface) -> AnyElement {
    if !node.shown(s.values) {
        return div().into_any_element();
    }
    let label = node.label_now(s.values).map(|k| s.strings.t(k).to_owned()).unwrap_or_default();
    let kids = |d: Div| d.children(node.children().iter().map(|c| draw(t, c, s)));
    let emit = s.emit.clone();
    let id = node.id.clone();
    let send = move |action: &'static str, value: Value| {
        let (emit, id) = (emit.clone(), id.clone());
        move |w: &mut Window, cx: &mut App| emit(Action { node: id.clone(), action, value: value.clone() }, w, cx)
    };
    let el: AnyElement = match &node.kind {
        // The root of a tall panel hands its height on, so a scrolling child takes what the others leave.
        Kind::Column(c) if s.placing.tall && c.iter().any(|c| matches!(c.kind, Kind::Scroll(_))) => {
            let pinned = |c: &Node| match c.kind {
                Kind::Scroll(_) => draw(t, c, s),
                _ => div().flex_none().child(draw(t, c, s)).into_any_element(),
            };
            let shown = c.iter().filter(|c| c.shown(s.values));
            div().flex().flex_col().gap(px(S_2)).flex_initial().min_h_0().children(shown.map(pinned)).into_any_element()
        }
        Kind::Scroll(_) if s.placing.tall => {
            let rows = kids(div().flex().flex_col().gap(px(S_2)));
            div().id(eid(s, node, "scroll")).flex_initial().min_h_0().overflow_y_scroll().child(rows).into_any_element()
        }
        Kind::Column(_) | Kind::Scroll(_) => kids(div().flex().flex_col().gap(px(S_2))).into_any_element(),
        // Fields side by side share the width, and what does not fit abreast in a part of it opens as a list.
        Kind::Row(c) => {
            let fields = c.iter().filter(|c| c.shown(s.values) && c.field().is_some()).count().max(1);
            let room = s.room() / fields as f32 - S_2;
            let part = |c: &Node| match &c.kind {
                Kind::Choice { options, style: ChoiceStyle::Dropdown, .. }
                    if !abreast(options, ABREAST_IN_ROW, room, s.strings) =>
                {
                    div().flex_1().min_w_0().child(dropdown(t, c, s))
                }
                _ if c.field().is_some() => div().flex_1().min_w_0().child(draw(t, c, s)),
                _ => div().min_w_0().child(draw(t, c, s)),
            };
            let shown = c.iter().filter(|c| c.shown(s.values)).map(part);
            div().flex().flex_row().items_center().gap(px(S_2)).children(shown).into_any_element()
        }
        Kind::Section { title, collapsed, .. } => {
            let head = title.as_deref().map(|k| SectionHeader::new(s.strings.t(k).to_owned()));
            if let (Some(title), Some(closed)) = (title, collapsed) {
                return Folding {
                    id: eid(s, node, "fold"),
                    title: s.strings.t(title).to_owned().into(),
                    closed: *closed,
                    kids: node.children().iter().map(|c| draw(t, c, s)).collect(),
                }
                .into_any_element();
            }
            div().flex().flex_col().gap(px(S_2)).when_some(head, |d, h| d.child(h)).map(kids).into_any_element()
        }
        Kind::Label { text, tone } => caption(t, &s.strings.fill(text, &node.label_args), *tone).into_any_element(),
        Kind::Help { text, tone } => {
            let tone = if *tone == Tone::Normal { Tone::Dim } else { *tone };
            caption(t, &s.strings.fill(text, &node.label_args), tone).text_size(px(FS_11)).into_any_element()
        }
        Kind::Toggle { field } => {
            let on = s.values.get(field).or(node.default.as_ref()).and_then(Value::as_bool).unwrap_or(false);
            let f = send("change", json!(!on));
            Toggle::new(eid(s, node, "toggle"), label, on)
                .states(tr!("ui.switch.on"), tr!("ui.switch.off"))
                .disabled(!node.enabled)
                .on_click(move |_, w, cx| f(w, cx))
                .into_any_element()
        }
        Kind::Choice { field, options, style: ChoiceStyle::Chips, caption: shown } => {
            let now = s.values.get(field).or(node.default.as_ref()).cloned().unwrap_or(Value::Null);
            let mut row = div().flex().flex_wrap().gap(px(S_1));
            for (i, (v, l)) in options.iter().enumerate() {
                let at = eid(s, node, &format!("chip-{i}"));
                let chip = crate::plugins::extra_params::pill(t, at.clone(), s.strings.t(l), *v == now);
                row = row.child(if node.enabled {
                    let f = send("change", v.clone());
                    crate::ui::reach::reached(at, chip.on_click(move |_, w, cx| f(w, cx))).into_any_element()
                } else {
                    chip.into_any_element()
                });
            }
            div()
                .flex()
                .flex_col()
                .gap(px(S_1_5))
                .when(*shown && !label.is_empty(), |d| d.child(caption(t, &label, Tone::Dim)))
                .child(row)
                .into_any_element()
        }
        Kind::Choice { options, style: ChoiceStyle::Dropdown, .. }
            if !abreast(options, ABREAST, s.room(), s.strings) =>
        {
            dropdown(t, node, s)
        }
        Kind::Choice { field, options, caption: shown, .. } => {
            let now = s.values.get(field).or(node.default.as_ref()).cloned().unwrap_or(Value::Null);
            let key = |v: &Value| SharedString::from(v.to_string());
            let mut seg = Segmented::new(eid(s, node, "choice"), key(&now)).disabled(!node.enabled);
            for (v, l) in options {
                seg = seg.option(key(v), s.strings.t(l).to_owned());
            }
            let (emit, id, opts) = (s.emit.clone(), node.id.clone(), options.clone());
            let seg = seg.on_change(move |picked, w, cx| {
                if let Some((v, _)) = opts.iter().find(|(v, _)| key(v) == *picked) {
                    emit(Action { node: id.clone(), action: "change", value: v.clone() }, w, cx);
                }
            });
            div()
                .flex()
                .flex_col()
                .gap(px(S_1_5))
                .when(*shown, |d| d.child(caption(t, &label, Tone::Dim)))
                .child(seg)
                .into_any_element()
        }
        Kind::Number { min, max, step, .. } | Kind::Slider { min, max, step, .. } => {
            let v = number_of(node, s.values);
            let (down, up) = (stepped(v, -1.0, *step, *min, *max), stepped(v, 1.0, *step, *min, *max));
            let (fd, fu) = (send("change", json!(down)), send("change", json!(up)));
            let row = div()
                .flex()
                .items_center()
                .gap(px(S_2))
                .child(caption(t, &label, Tone::Normal).flex_1())
                .child(
                    Button::new(eid(s, node, "down"), "\u{2212}")
                        .variant(Variant::Secondary)
                        .disabled(!node.enabled || down == v)
                        .on_click(move |_, w, cx| fd(w, cx)),
                )
                .child(caption(t, &format_number(v), Tone::Normal))
                .child(
                    Button::new(eid(s, node, "up"), "+")
                        .variant(Variant::Secondary)
                        .disabled(!node.enabled || up == v)
                        .on_click(move |_, w, cx| fu(w, cx)),
                );
            let slider = match (&node.kind, min, max) {
                (Kind::Slider { .. }, Some(a), Some(b)) if b > a => {
                    Some(Slider::new(eid(s, node, "slider"), ((v - a) / (b - a)) as f32).disabled(!node.enabled))
                }
                _ => None,
            };
            div().flex().flex_col().gap(px(S_1_5)).child(row).when_some(slider, |d, sl| d.child(sl)).into_any_element()
        }
        Kind::Button { style, drag, place, drag_label } => {
            let carried = carried(s, node, drag_label.clone().unwrap_or_else(|| label.clone()), None);
            let armed = *place && s.placing.armed.as_ref() == Some(&carried.key);
            let variant = match style {
                _ if armed => Variant::Secondary,
                ButtonStyle::Primary => Variant::Primary,
                ButtonStyle::Secondary => Variant::Secondary,
                ButtonStyle::Danger => Variant::Danger,
            };
            let f = send("press", Value::Null);
            let label = if armed { crate::i18n::t("plugins.shape.cancelPlacing") } else { label };
            let put = place.then(|| carried.clone());
            let button = Button::new(eid(s, node, "button"), label)
                .variant(variant)
                .disabled(!node.enabled)
                .on_click(move |_, w, cx| match &put {
                    Some(c) => crate::plugins::running::place(c, &f, w, cx),
                    None => f(w, cx),
                })
                .into_any_element();
            draggable(button, *drag && node.enabled, eid(s, node, "drag"), carried, None)
        }
        Kind::Shape { ask, drag, drag_label } => {
            let view = Preview::new(eid(s, node, "shape"), s.placing.part.is_some().then(|| ask.clone()));
            let carried = carried(s, node, drag_label.clone().unwrap_or(label), None);
            let drag = *drag && node.enabled;
            let view = div().when(drag, |d| d.cursor_grab()).child(view).into_any_element();
            draggable(view, drag, eid(s, node, "drag"), carried, None)
        }
        Kind::List { items, selected, drag, remove, .. } => div()
            .flex()
            .flex_col()
            .gap(px(S_1_5))
            .children(items.iter().map(|it| {
                let on = selected.as_deref() == Some(it.id.as_str());
                let f = send("select", json!(it.id));
                let text = s.strings.fill(&it.label, &it.label_args);
                let detail = it.detail.as_deref().map(|d| s.strings.fill(d, &it.label_args));
                let row = Button::new(eid(s, node, &format!("item-{}", it.id)), text.clone())
                    .variant(if on { Variant::Primary } else { Variant::Plain })
                    .full_width()
                    .disabled(!node.enabled)
                    .when_some(it.icon.clone(), |b, i| b.icon(i))
                    .when_some(detail, |b, d| b.trail(d))
                    .on_click(move |_, w, cx| f(w, cx))
                    .into_any_element();
                let at = eid(s, node, &format!("drag-{}", it.id));
                let tip = SharedString::from(tr!("ui.removeNamed", name = &text));
                let held = carried(s, node, text, Some(&it.id));
                let picked = (!on).then(|| send("select", json!(it.id)));
                let row = draggable(row, *drag && node.enabled, at, held, picked.map(|p| Rc::new(p) as Picked));
                if !*remove {
                    return row;
                }
                let gone = send("remove", json!(it.id));
                let x = crate::ui::icon_button(
                    t,
                    eid(s, node, &format!("remove-{}", it.id)),
                    "close",
                    20.,
                    12.,
                    t.text_mute,
                )
                .tooltip(crate::ui::tooltip::text(tip))
                .on_click(move |_, w, cx| {
                    cx.stop_propagation();
                    gone(w, cx)
                });
                div().flex().items_center().gap(px(S_1)).child(div().flex_1().child(row)).child(x).into_any_element()
            }))
            .into_any_element(),
        Kind::Progress { value } => {
            let bar =
                div().w_full().h(px(SLIDER_TRACK)).rounded(px(crate::theme::tokens::R_PILL)).bg(t.text_mute).child(
                    div().h_full().w(relative(*value as f32)).rounded(px(crate::theme::tokens::R_PILL)).bg(t.accent),
                );
            div()
                .flex()
                .flex_col()
                .gap(px(S_1_5))
                .when(!label.is_empty(), |d| d.child(caption(t, &label, Tone::Dim)))
                .child(bar)
                .into_any_element()
        }
        Kind::Summary { rows } => div()
            .flex()
            .flex_col()
            .gap(px(S_0))
            .children(rows.iter().map(|r| {
                div()
                    .flex()
                    .gap(px(S_3))
                    .child(caption(t, s.strings.t(&r.label), Tone::Dim).text_size(px(FS_11)).w(px(READOUT_LABEL_W)))
                    .child(caption(t, &r.value, Tone::Normal))
            }))
            .into_any_element(),
        Kind::Text { field, secret, search } => {
            let now = s.values.get(field).or(node.default.as_ref()).and_then(Value::as_str).unwrap_or_default();
            let (emit, id) = (s.emit.clone(), node.id.clone());
            let entry = TextEntry::new(eid(s, node, "text"), now.to_owned(), move |typed, w, cx| {
                emit(Action { node: id.clone(), action: "change", value: json!(typed) }, w, cx)
            });
            div()
                .flex()
                .flex_col()
                .gap(px(S_1_5))
                .when(!search, |d| d.child(caption(t, &label, Tone::Dim)))
                .child(entry.secret(*secret).search(search.then_some(label)).enabled(node.enabled))
                .into_any_element()
        }
        Kind::Sheet(_) => div().into_any_element(),
        // Picks, files and images reach the person in later slices; until then the row says what it is.
        Kind::Target { .. } | Kind::File { .. } | Kind::Image { .. } | Kind::Repeat { .. } => {
            caption(t, &label, Tone::Dim).into_any_element()
        }
    };
    el
}

/// A choice as a button that opens its options.
fn dropdown(t: &Theme, node: &Node, s: &Surface) -> AnyElement {
    let Kind::Choice { field, options, caption: shown, .. } = &node.kind else { return div().into_any_element() };
    let label = node.label_now(s.values).map(|k| s.strings.t(k).to_owned()).unwrap_or_default();
    let now = s.values.get(field).or(node.default.as_ref()).cloned().unwrap_or(Value::Null);
    let key = |v: &Value| SharedString::from(v.to_string());
    let rows = options.iter().map(|(v, l)| Choice::new(key(v), s.strings.t(l).to_owned())).collect();
    let (emit, id, opts) = (s.emit.clone(), node.id.clone(), options.clone());
    let select =
        Select::new(eid(s, node, "select"), rows, key(&now)).disabled(!node.enabled).on_change(move |picked, w, cx| {
            if let Some((v, _)) = opts.iter().find(|(v, _)| key(v) == *picked) {
                emit(Action { node: id.clone(), action: "change", value: v.clone() }, w, cx);
            }
        });
    div()
        .flex()
        .flex_col()
        .gap(px(S_1_5))
        .when(*shown, |d| d.child(caption(t, &label, Tone::Dim)))
        .child(select)
        .into_any_element()
}

/// The `drop` event's value: where the dragged node landed, null off a face, and which item of a list.
pub fn dropped(placement: Option<Placement>, item: Option<&str>) -> Value {
    let mut v = json!({"placement": placement.map(|p| p.json())});
    if let Some(item) = item {
        v["item"] = json!(item);
    }
    v
}

/// What a drag of `node`, or of its row `item`, brings to the view.
fn carried(s: &Surface, node: &Node, label: String, item: Option<&str>) -> Carried {
    let key = SharedString::from(format!("{}:{}", s.key, node.id));
    let (emit, node, item) = (s.emit.clone(), node.id.clone(), item.map(str::to_owned));
    let land: Land = Rc::new(move |at: Option<Placement>, w: &mut Window, cx: &mut App| {
        emit(Action { node: node.clone(), action: "drop", value: dropped(at, item.as_deref()) }, w, cx)
    });
    Carried { key, label: label.into(), land, part: s.placing.part.clone() }
}

type Picked = Rc<dyn Fn(&mut Window, &mut App)>;

/// `picked` runs as a drag starts, so a row not selected yet is what the surface shows and the drag carries.
fn draggable(el: AnyElement, drag: bool, id: ElementId, carried: Carried, picked: Option<Picked>) -> AnyElement {
    if !drag {
        return el;
    }
    div()
        .id(id)
        .child(el)
        .on_drag(carried, move |c, _, w, cx| {
            if let Some(picked) = picked.clone() {
                w.defer(cx, move |w, cx| picked(w, cx));
            }
            cx.new(|_| Ghost(c.label.clone()))
        })
        .into_any_element()
}

/// What a node dragged from a plugin's panel looks like on its way to the view, nothing once the view shows the part.
pub struct Ghost(pub SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::theme::ActiveTheme as _;
        if crate::plugins::running::viewport(cx).is_some_and(|v| v.read(cx).guest_shown()) {
            return div().into_any_element();
        }
        crate::plugins::extra_params::pill(cx.theme(), "plugin-ghost", &self.0, true).into_any_element()
    }
}

/// A number as the row shows it: whole numbers bare, others to three places without trailing zeros.
pub fn format_number(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}
