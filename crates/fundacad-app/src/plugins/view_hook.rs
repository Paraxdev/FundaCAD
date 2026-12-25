//! A package's hand in the view while its tool runs: the pointer sent to its logic as `view` ui events, and the
//! points, lines and labels it returns drawn over the model by the host.

#[cfg(test)]
#[path = "view_hook_tests.rs"]
mod tests;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use glam::Vec3;
use gpui::*;
use serde_json::{json, Map, Value};

use gpui_kit::component::input::{InputEvent, InputState};

use super::logic::{Event, Outbox, UiEvent};
use super::running::{self, Running};
use super::throttle::{Flush, Throttle};
use crate::inspector::{Kind, Rule};
use crate::shell::value_popup::{self, Field, ValuePopup};
use crate::theme::ActiveTheme as _;
use crate::viewport::plugin_view::{Pointer, ViewHook};
use crate::viewport::Viewport;

pub const MAX_POINTS: usize = 512;
pub const MAX_LINES: usize = 128;
pub const MAX_LINE_POINTS: usize = 256;
pub const MAX_LABELS: usize = 64;
pub const MAX_LABEL_TEXT: usize = 256;
pub const MAX_OVERLAY_BYTES: usize = 256 << 10;
const MAX_ISSUE: usize = 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Accent,
    Dim,
    Warn,
    /// The view's axis colours, a handle along X, Y or Z.
    X,
    Y,
    Z,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dot {
    pub at: [f64; 3],
    /// Pixels.
    pub radius: f32,
    pub tone: Tone,
    pub square: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub points: Vec<[f64; 3]>,
    pub dashed: bool,
    pub tone: Tone,
    /// Pixels.
    pub width: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub at: [f64; 3],
    /// A key into the package's locales, or data shown as it is.
    pub text: String,
    pub args: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub points: Vec<Dot>,
    pub lines: Vec<Line>,
    pub labels: Vec<Tag>,
}

fn keys(o: &Map<String, Value>, allowed: &[&str], at: &str) -> Result<(), String> {
    match o.keys().find(|k| !allowed.contains(&k.as_str())) {
        Some(k) => Err(format!("{at} has an unknown key `{k}`")),
        None => Ok(()),
    }
}

fn point3(v: Option<&Value>, at: &str) -> Result<[f64; 3], String> {
    let a = v.and_then(Value::as_array).filter(|a| a.len() == 3).ok_or_else(|| format!("{at} is not [x, y, z]"))?;
    let mut p = [0.; 3];
    for (i, x) in a.iter().enumerate() {
        p[i] = x.as_f64().filter(|x| x.is_finite()).ok_or_else(|| format!("{at} is not [x, y, z]"))?;
    }
    Ok(p)
}

fn tone(o: &Map<String, Value>, at: &str) -> Result<Tone, String> {
    Ok(match o.get("tone").map(Value::as_str) {
        None | Some(Some("normal")) => Tone::Normal,
        Some(Some("accent")) => Tone::Accent,
        Some(Some("dim")) => Tone::Dim,
        Some(Some("warn")) => Tone::Warn,
        Some(Some("x")) => Tone::X,
        Some(Some("y")) => Tone::Y,
        Some(Some("z")) => Tone::Z,
        _ => return Err(format!("{at}.tone is not normal, accent, dim, warn, x, y or z")),
    })
}

fn list<'a>(o: &'a Map<String, Value>, key: &str, max: usize) -> Result<&'a [Value], String> {
    match o.get(key) {
        None => Ok(&[]),
        Some(Value::Array(a)) if a.len() <= max => Ok(a),
        Some(_) => Err(format!("{key} is not a list of at most {max}")),
    }
}

/// Reads and checks an overlay; anything the host does not know refuses all of it.
pub fn parse(json: &str) -> Result<Overlay, String> {
    if json.len() > MAX_OVERLAY_BYTES {
        return Err(format!("the overlay is larger than {} KB", MAX_OVERLAY_BYTES >> 10));
    }
    let v: Value = serde_json::from_str(json).map_err(|e| format!("the overlay is not JSON: {e}"))?;
    let o = v.as_object().ok_or("the overlay is not an object")?;
    keys(o, &["points", "lines", "labels"], "the overlay")?;
    let mut out = Overlay::default();
    for (i, p) in list(o, "points", MAX_POINTS)?.iter().enumerate() {
        let at = format!("points[{i}]");
        let po = p.as_object().ok_or_else(|| format!("{at} is not an object"))?;
        keys(po, &["at", "radius", "tone", "shape"], &at)?;
        let square = match po.get("shape").map(Value::as_str) {
            None | Some(Some("dot")) => false,
            Some(Some("square")) => true,
            _ => return Err(format!("{at}.shape is not dot or square")),
        };
        let radius = match po.get("radius") {
            None => 4.,
            Some(r) => {
                r.as_f64().filter(|r| (1. ..=32.).contains(r)).ok_or_else(|| format!("{at}.radius is not 1 to 32"))?
                    as f32
            }
        };
        out.points.push(Dot { at: point3(po.get("at"), &format!("{at}.at"))?, radius, tone: tone(po, &at)?, square });
    }
    for (i, l) in list(o, "lines", MAX_LINES)?.iter().enumerate() {
        let at = format!("lines[{i}]");
        let lo = l.as_object().ok_or_else(|| format!("{at} is not an object"))?;
        keys(lo, &["points", "dashed", "tone", "width"], &at)?;
        let width = match lo.get("width") {
            None => 1.5,
            Some(w) => {
                w.as_f64().filter(|w| (0.5..=8.).contains(w)).ok_or_else(|| format!("{at}.width is not 0.5 to 8"))?
                    as f32
            }
        };
        let raw = list(lo, "points", MAX_LINE_POINTS).map_err(|e| format!("{at}.{e}"))?;
        if raw.len() < 2 {
            return Err(format!("{at} needs two points or more"));
        }
        let points: Result<Vec<_>, String> =
            raw.iter().enumerate().map(|(k, p)| point3(Some(p), &format!("{at}.points[{k}]"))).collect();
        let dashed = match lo.get("dashed") {
            None => false,
            Some(d) => d.as_bool().ok_or_else(|| format!("{at}.dashed is not true or false"))?,
        };
        out.lines.push(Line { points: points?, dashed, tone: tone(lo, &at)?, width });
    }
    for (i, t) in list(o, "labels", MAX_LABELS)?.iter().enumerate() {
        let at = format!("labels[{i}]");
        let to = t.as_object().ok_or_else(|| format!("{at} is not an object"))?;
        keys(to, &["at", "text", "labelArgs"], &at)?;
        let text = to.get("text").and_then(Value::as_str).ok_or_else(|| format!("{at}.text is not a text"))?;
        if text.len() > MAX_LABEL_TEXT {
            return Err(format!("{at}.text is longer than {MAX_LABEL_TEXT} bytes"));
        }
        let args = super::ui_tree::label_args(to, &at)?;
        out.labels.push(Tag { at: point3(to.get("at"), &format!("{at}.at"))?, text: text.to_owned(), args });
    }
    Ok(out)
}

pub const MAX_POPUP_FIELDS: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct PopupField {
    /// A key into the package's locales.
    pub label: String,
    pub unit: String,
    /// The value as stored, a point for the decimal mark.
    pub value: String,
    pub kind: Kind,
    pub positive: bool,
}

/// A value popup by a point of the view, as a compiled in tool shows after a handle's drag.
#[derive(Clone, Debug, PartialEq)]
pub struct Popup {
    pub at: [f64; 3],
    pub offset: [f32; 2],
    pub fields: Vec<PopupField>,
    pub focus: Option<usize>,
    pub problem: Option<String>,
}

fn short_text(o: &Map<String, Value>, key: &str, at: &str) -> Result<Option<String>, String> {
    match o.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(t)) if t.len() <= MAX_LABEL_TEXT => Ok(Some(t.clone())),
        _ => Err(format!("{at}.{key} is not a text of at most {MAX_LABEL_TEXT} bytes")),
    }
}

pub fn parse_popup(json: &str) -> Result<Popup, String> {
    if json.len() > 16 << 10 {
        return Err("the popup is larger than 16 KB".into());
    }
    let v: Value = serde_json::from_str(json).map_err(|e| format!("the popup is not JSON: {e}"))?;
    let o = v.as_object().ok_or("the popup is not an object")?;
    keys(o, &["at", "offset", "fields", "focus", "problem"], "the popup")?;
    let offset = match o.get("offset") {
        None => [0., 0.],
        Some(x) => {
            let a = x.as_array().filter(|a| a.len() == 2).ok_or("the popup's offset is not [dx, dy]")?;
            let d = |i: usize| a[i].as_f64().filter(|d| d.abs() <= 400.).ok_or("the popup's offset is out of reach");
            [d(0)? as f32, d(1)? as f32]
        }
    };
    let raw = list(o, "fields", MAX_POPUP_FIELDS)?;
    if raw.is_empty() {
        return Err("the popup has no field".into());
    }
    let mut fields = Vec::new();
    for (i, f) in raw.iter().enumerate() {
        let at = format!("fields[{i}]");
        let fo = f.as_object().ok_or_else(|| format!("{at} is not an object"))?;
        keys(fo, &["label", "unit", "value", "kind", "positive"], &at)?;
        let kind = match fo.get("kind").and_then(Value::as_str) {
            Some("length") => Kind::Length,
            Some("angle") => Kind::Angle,
            Some("count") => Kind::Count,
            _ => return Err(format!("{at}.kind is not length, angle or count")),
        };
        fields.push(PopupField {
            label: short_text(fo, "label", &at)?.ok_or_else(|| format!("{at}.label is missing"))?,
            unit: short_text(fo, "unit", &at)?.unwrap_or_default(),
            value: short_text(fo, "value", &at)?.unwrap_or_default(),
            kind,
            positive: fo.get("positive").and_then(Value::as_bool).unwrap_or(false),
        });
    }
    let focus = match o.get("focus") {
        None | Some(Value::Null) => None,
        Some(x) => Some(
            x.as_u64().map(|i| i as usize).filter(|i| *i < fields.len()).ok_or("the popup's focus is not a field")?,
        ),
    };
    Ok(Popup {
        at: point3(o.get("at"), "the popup's at")?,
        offset,
        fields,
        focus,
        problem: short_text(o, "problem", "the popup")?,
    })
}

/// A view event's phase from the pointer, None when it is not the plugin's to see.
pub fn phase(e: Pointer, pressed: bool, hover: bool) -> Option<&'static str> {
    match e {
        Pointer::Down { .. } => Some("down"),
        Pointer::Move { .. } if pressed => Some("drag"),
        Pointer::Move { .. } if hover => Some("hover"),
        Pointer::Up if pressed => Some("up"),
        _ => None,
    }
}

/// The camera of a view event. `clip` is column major; a point's view pixel is ((x/w + 1) / 2 * width,
/// (1 - y/w) / 2 * height) of `clip * [p, 1]`, the same pixels as `at`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewCamera {
    pub clip: [f32; 16],
    pub size: [f32; 2],
    pub eye: Vec3,
    pub target: Vec3,
}

/// What the plugin sees of one pointer event: where, the ray under it, what it hits, the camera and the running
/// feature.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn value(
    phase: &str,
    at: [f32; 2],
    ray: (Vec3, Vec3),
    hit: Option<(Vec3, Vec3, String)>,
    shift: bool,
    alt: bool,
    camera: &ViewCamera,
    feature: &str,
    values: &Map<String, Value>,
) -> String {
    value_json(phase, at, ray, hit, shift, alt, camera, feature, values).to_string()
}

#[allow(clippy::too_many_arguments)]
fn value_json(
    phase: &str,
    at: [f32; 2],
    ray: (Vec3, Vec3),
    hit: Option<(Vec3, Vec3, String)>,
    shift: bool,
    alt: bool,
    camera: &ViewCamera,
    feature: &str,
    values: &Map<String, Value>,
) -> Value {
    let v3 = |p: Vec3| json!([p.x, p.y, p.z]);
    let hit = hit.map(|(p, n, body)| json!({"point": v3(p), "normal": v3(n), "body": body}));
    json!({
        "phase": phase,
        "at": at,
        "ray": {"origin": v3(ray.0), "direction": v3(ray.1)},
        "hit": hit,
        "shift": shift,
        "alt": alt,
        "camera": {"clip": camera.clip, "size": camera.size, "eye": v3(camera.eye), "target": v3(camera.target)},
        "feature": {"id": feature, "values": values},
    })
}

/// The values a tool edit leaves the running feature with: the plugin's, with the feature's id and type kept.
pub fn edited(mut values: Map<String, Value>, id: &str, ty: &str) -> Value {
    values.insert("id".into(), json!(id));
    values.insert("type".into(), json!(ty));
    Value::Object(values)
}

thread_local! {
    static VIEWS: RefCell<Vec<Rc<PackageView>>> = const { RefCell::new(Vec::new()) };
}

/// Hands the view to plugin `run` while its tool for `ty` runs. Registering again only changes `hover`.
pub fn add(run: &Rc<Running>, ty: &'static str, hover: bool) {
    let weak = Rc::downgrade(run);
    VIEWS.with(|vs| {
        let mut vs = vs.borrow_mut();
        vs.retain(|p| p.run.strong_count() > 0);
        match vs.iter().find(|p| p.ty == ty && Weak::ptr_eq(&p.run, &weak)) {
            Some(p) => p.hover.set(hover),
            None => vs.push(PackageView::new(weak, ty, hover)),
        }
    });
}

/// Whether a running package holds the view for its tool of type `ty`.
pub fn handles(ty: &str) -> bool {
    views().iter().any(|p| p.ty == ty && p.run.upgrade().is_some_and(|r| !r.stopped()))
}

fn views() -> Vec<Rc<PackageView>> {
    VIEWS.with(|v| v.borrow().clone())
}

/// A tool edit or popup asked outside a view event, from the plugin's panel or a timer: it lands on the plugin's
/// running tool, if one runs.
pub(super) fn outside(r: &Rc<Running>, out: &mut Outbox, cx: &mut App) {
    let (edit, popup) = (out.tool_edit.take(), out.popup.take());
    if edit.is_none() && popup.is_none() {
        return;
    }
    let Some(vp) = running::viewport(cx) else { return };
    let weak = Rc::downgrade(r);
    vp.update(cx, |v, cx| {
        let Some((p, id)) = views()
            .into_iter()
            .filter(|p| Weak::ptr_eq(&p.run, &weak))
            .find_map(|p| p.feature(v).map(|(id, _)| (p, id)))
        else {
            warn_dropped(&r.id);
            return;
        };
        if let Some(new) = edit {
            p.pending.borrow_mut().take();
            p.throttle.borrow_mut().reset();
            p.put(id.clone(), edited(new, &id, p.ty), v, cx);
        }
        if let Some(popup) = popup {
            p.set_popup(popup, "");
        }
        cx.notify();
    });
}

/// The logic refuses a tool edit while no tool of the plugin runs, so this is only a tool that ended between the
/// call and now; said once in a while, not for every timer tick.
fn warn_dropped(id: &str) {
    thread_local! {
        static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    }
    let now = Instant::now();
    if LAST.with(|l| l.get()).is_some_and(|t| now.duration_since(t) < Duration::from_secs(5)) {
        return;
    }
    LAST.with(|l| l.set(Some(now)));
    log::warn!("plugin {id}: tool.edit or view.popup after its tool ended is ignored");
}

/// The one hook the view holds for every package's view.
pub struct Views;

impl ViewHook for Views {
    fn pointer(&self, e: Pointer, at: Point<Pixels>, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        views().iter().any(|p| p.pointer(e, at, v, cx))
    }

    fn paint(&self, v: &Viewport, window: &mut Window) {
        for p in views() {
            p.paint(v, window);
        }
    }

    fn layer(&self, v: &Viewport) -> Option<AnyElement> {
        let layers: Vec<AnyElement> = views().iter().filter_map(|p| p.layer(v)).collect();
        (!layers.is_empty()).then(|| div().absolute().size_full().children(layers).into_any_element())
    }

    fn popup(&self, v: &mut Viewport, window: &mut Window, cx: &mut Context<Viewport>) -> Option<AnyElement> {
        let popups: Vec<AnyElement> = views().iter().filter_map(|p| p.popup(v, window, cx)).collect();
        popups.into_iter().next()
    }

    fn key(&self, ks: &Keystroke, v: &mut Viewport, window: &mut Window, cx: &mut Context<Viewport>) -> bool {
        views().iter().any(|p| p.key(ks, v, window, cx))
    }

    fn escape(&self, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        views().iter().any(|p| p.escape(v, cx))
    }

    fn delete(&self, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        views().iter().any(|p| p.delete(v, cx))
    }

    fn open_step(&self, id: &str, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        views().iter().any(|p| p.open_step(id, v, cx))
    }

    fn finishing(&self, v: &mut Viewport, cx: &mut Context<Viewport>) {
        for p in views() {
            p.finishing(v, cx);
        }
    }
}

#[derive(Default)]
struct Typing {
    popup: Option<Popup>,
    fields: Vec<Entity<InputState>>,
    subs: Vec<Subscription>,
    /// Said by the host, a value it could not read.
    problem: Option<String>,
    /// Focus this field on the next frame.
    focus: Option<usize>,
    /// Rewrite even a focused field on the next frame.
    rewrite: bool,
    held: bool,
}

pub struct PackageView {
    pub run: Weak<Running>,
    pub ty: &'static str,
    pub hover: Cell<bool>,
    pressed: Cell<bool>,
    /// A drag's latest values, seen by the plugin at once and sent to the engine at the throttle's pace.
    pending: RefCell<Option<(String, Value)>>,
    throttle: RefCell<Throttle>,
    /// The running feature the plugin was last told of, so it hears when its tool starts and ends.
    seen: RefCell<Option<String>>,
    /// The camera of the last event, so a zoom or orbit without a pointer move still redraws the handles.
    camera: Cell<ViewCamera>,
    /// The running feature's build error as the plugin was last told it.
    issue: RefCell<Option<String>>,
    /// The running feature's values and the parameters as the plugin was last told them.
    told: RefCell<Option<Told>>,
    typing: RefCell<Typing>,
    me: Weak<PackageView>,
}

type Told = (Map<String, Value>, HashMap<String, f64>);

fn now_ms() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// The document's parameter values, what a driven field evaluates against.
fn issue_of(v: &Viewport, id: &str) -> Option<String> {
    let i = v.feature_issues().iter().find(|i| i.feature_id == id && !i.warning && !i.message.is_empty())?;
    Some(i.message.chars().take(MAX_ISSUE).collect())
}

fn params(v: &Viewport) -> HashMap<String, f64> {
    v.doc().map(crate::sketch::solve::params).unwrap_or_default()
}

impl PackageView {
    pub fn new(run: Weak<Running>, ty: &'static str, hover: bool) -> Rc<PackageView> {
        Rc::new_cyclic(|me| PackageView {
            run,
            ty,
            hover: Cell::new(hover),
            pressed: Cell::new(false),
            pending: RefCell::default(),
            throttle: RefCell::default(),
            seen: RefCell::default(),
            camera: Cell::default(),
            issue: RefCell::default(),
            told: RefCell::default(),
            typing: RefCell::default(),
            me: me.clone(),
        })
    }

    /// The running tool's feature as the document holds it, when it is of this view's type.
    fn saved(&self, v: &Viewport) -> Option<(String, Map<String, Value>)> {
        let run = v.running().filter(|r| r.arm.is_none())?;
        let f = crate::tools::feature(v.doc()?, &run.feature)?.as_object()?;
        (f.get("type").and_then(Value::as_str) == Some(self.ty)).then(|| (run.feature.clone(), f.clone()))
    }

    /// The running feature with a held drag's values in place.
    fn feature(&self, v: &Viewport) -> Option<(String, Map<String, Value>)> {
        let (id, mut f) = self.saved(v)?;
        if let Some((_, Value::Object(held))) = self.pending.borrow().as_ref().filter(|(p, _)| *p == id) {
            f = held.clone();
        }
        Some((id, f))
    }

    fn live(&self, v: &Viewport) -> Option<(Rc<Running>, String, Map<String, Value>)> {
        let r = self.run.upgrade().filter(|r| !r.stopped())?;
        let (id, f) = self.feature(v)?;
        Some((r, id, f))
    }

    fn put(&self, id: String, new: Value, v: &mut Viewport, cx: &mut Context<Viewport>) {
        if let Err(why) = v.edit(move |d| crate::tools::replace(d, &id, new.clone()), cx) {
            log::warn!("plugin view {}: tool.edit refused: {why}", self.ty);
        }
    }

    /// Holds a drag's edit, sending it now or once the gap since the last one has passed.
    fn stage(&self, id: String, new: Value, v: &mut Viewport, cx: &mut Context<Viewport>) {
        *self.pending.borrow_mut() = Some((id, new));
        let flush = self.throttle.borrow_mut().change(now_ms());
        match flush {
            Flush::Now => self.flush(v, cx),
            Flush::After(ms) => {
                let me = self.me.clone();
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(ms)).await;
                    let _ = this.update(cx, |v, cx| {
                        if let Some(me) = me.upgrade() {
                            me.flush(v, cx);
                        }
                    });
                })
                .detach();
            }
            Flush::Held => {}
        }
    }

    fn flush(&self, v: &mut Viewport, cx: &mut Context<Viewport>) {
        let Some((id, new)) = self.pending.borrow_mut().take() else {
            self.throttle.borrow_mut().reset();
            return;
        };
        self.throttle.borrow_mut().flushed(now_ms());
        if self.saved(v).is_some_and(|(now, _)| now == id) {
            self.put(id, new, v, cx);
        }
    }

    /// Sends one view event, `value` without its parameters yet, and does what the plugin answers. Whether it
    /// claimed the press.
    fn send(&self, phase: &str, mut value: Value, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        let Some(r) = self.run.upgrade().filter(|r| !r.stopped()) else { return false };
        if !matches!(phase, "hover" | "camera" | "end") {
            value["params"] = json!(params(v));
            value["decimalMark"] = json!(crate::i18n::decimal_mark());
            *self.told.borrow_mut() = self.feature(v).map(|(_, f)| (f, params(v)));
        }
        if phase != "end" {
            let issue = value["feature"]["id"].as_str().and_then(|id| issue_of(v, id));
            value["issue"] = json!(issue);
            *self.issue.borrow_mut() = issue;
        }
        if value.get("camera").is_some_and(|c| !c.is_null()) {
            self.camera.set(v.view_camera());
        }
        r.see_view(v);
        let e = UiEvent { surface: "view".into(), node: String::new(), action: phase.into(), value: value.to_string() };
        let Some((result, mut out)) = r.view_event(&Event::Ui(e)) else { return false };
        let id = value["feature"]["id"].as_str().unwrap_or_default().to_owned();
        let running = self.saved(v).is_some_and(|(now, _)| now == id);
        match out.tool_edit.take().filter(|_| running) {
            Some(new) if phase == "drag" => self.stage(id.clone(), edited(new, &id, self.ty), v, cx),
            Some(new) => {
                self.pending.borrow_mut().take();
                self.put(id.clone(), edited(new, &id, self.ty), v, cx);
            }
            None if phase != "drag" => self.flush(v, cx),
            None => {}
        }
        if phase != "drag" {
            self.throttle.borrow_mut().reset();
        }
        if let Some(o) = out.overlay.take() {
            r.set_overlay(o);
        }
        if let Some(p) = out.popup.take().filter(|p| running || p.is_none()) {
            self.set_popup(p, phase);
        }
        let claim = out.claim;
        cx.notify();
        cx.defer(move |cx| running::applied(&r, result, out, cx));
        claim
    }

    /// Focuses the popup's field when it first shows, when the plugin moves its focus or after a release, never
    /// again for the same popup refreshed by a timer or a drag.
    fn set_popup(&self, p: Option<Popup>, phase: &str) {
        let mut t = self.typing.borrow_mut();
        t.problem = None;
        t.rewrite = matches!(phase, "drag" | "typed" | "up");
        let want = p.as_ref().and_then(|p| p.focus);
        let had = t.popup.as_ref().map(|p| p.focus);
        if want.is_some() && (had != Some(want) || phase == "up") {
            t.focus = want;
        }
        t.popup = p;
    }

    fn event(&self, phase: &str, v: &Viewport) -> Option<Value> {
        let (_, id, values) = self.live(v)?;
        Some(value_json(phase, [0., 0.], (Vec3::ZERO, Vec3::ZERO), None, false, false, &v.view_camera(), &id, &values))
    }

    /// Tells the plugin when its tool started or ended since the last frame. A pick ends and starts it again within
    /// one run, only the first start of a run says so.
    fn lifecycle(&self, v: &mut Viewport, cx: &mut Context<Viewport>) {
        let now = self.live(v).map(|(_, id, _)| id);
        let was = self.seen.replace(now.clone());
        let first = now.is_some() && v.running().is_some_and(|r| !r.told.get());
        if now == was && !first {
            return;
        }
        self.flush(v, cx);
        self.pressed.set(false);
        self.typing.borrow_mut().popup = None;
        if let Some(old) = was {
            self.send("end", json!({"phase": "end", "feature": {"id": old}}), v, cx);
        }
        if let Some(mut e) = self.event("start", v) {
            if let Some(r) = v.running() {
                r.told.set(true);
                e["first"] = json!(first);
                e["new"] = json!(crate::tools::feature(&r.before, &r.feature).is_none());
            }
            self.send("start", e, v, cx);
        }
    }

    /// A zoom or orbit since the last event: the plugin redraws its handles at their pixel size for the new camera.
    fn refresh_camera(&self, v: &mut Viewport, cx: &mut Context<Viewport>) {
        if self.pressed.get() || self.camera.get() == v.view_camera() {
            return;
        }
        if let Some(e) = self.event("camera", v) {
            self.send("camera", e, v, cx);
        }
    }

    /// A rebuild since the last event failed the running feature or mended it: the plugin may show why.
    fn refresh_issue(&self, v: &mut Viewport, cx: &mut Context<Viewport>) {
        let Some((_, id, _)) = self.live(v) else { return };
        if self.pressed.get() || *self.issue.borrow() == issue_of(v, &id) {
            return;
        }
        if let Some(e) = self.event("issue", v) {
            self.send("issue", e, v, cx);
        }
    }

    /// A value typed in the card or a parameter changed since the last event. The plugin's own edits come back too,
    /// once they are in the document.
    fn refresh_values(&self, v: &mut Viewport, cx: &mut Context<Viewport>) {
        let Some((_, _, now)) = self.live(v) else { return };
        let same = self.told.borrow().as_ref().is_some_and(|(f, p)| *f == now && *p == params(v));
        if self.pressed.get() || same {
            return;
        }
        if let Some(e) = self.event("values", v) {
            self.send("values", e, v, cx);
        }
    }

    /// What popup field `i` holds goes to the plugin. False when it was refused, by the host or the plugin.
    fn enter(&self, i: usize, text: &str, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        let Some(field) = self.typing.borrow().popup.as_ref().and_then(|p| p.fields.get(i)).cloned() else {
            return false;
        };
        let Some(r) = self.run.upgrade() else { return false };
        let label = r.text(&field.label);
        let rule = Rule { positive: field.positive, ..Rule::default() };
        let x = crate::inspector::parse(field.kind, text)
            .and_then(|x| crate::inspector::value_problem(&label, rule, x).map_or(Ok(x), Err));
        let x = match x {
            Ok(x) => x,
            Err(why) => {
                self.typing.borrow_mut().problem = Some(why);
                cx.notify();
                return false;
            }
        };
        self.flush(v, cx);
        let Some(mut e) = self.event("typed", v) else { return false };
        e["field"] = json!(i);
        e["number"] = json!(x);
        self.send("typed", e, v, cx);
        self.typing.borrow().popup.as_ref().is_some_and(|p| p.problem.is_none())
    }

    /// Sends only the fields the person changed, read before the first goes: the plugin may answer one by
    /// recomputing another, whose box still shows the old value.
    fn enter_all(&self, v: &mut Viewport, cx: &mut Context<Viewport>) {
        let mark = crate::i18n::decimal_mark();
        let edited: Vec<(usize, String)> = {
            let t = self.typing.borrow();
            let Some(p) = t.popup.as_ref() else { return };
            p.fields
                .iter()
                .zip(&t.fields)
                .enumerate()
                .filter_map(|(i, (f, input))| {
                    let text = input.read(cx).value().trim().to_owned();
                    (text != crate::i18n::show_stored(&f.value, mark)).then_some((i, text))
                })
                .collect()
        };
        for (i, text) in edited {
            if !self.enter(i, &text, v, cx) {
                return;
            }
        }
    }

    fn dismiss(&self, v: &mut Viewport, cx: &mut Context<Viewport>) {
        self.typing.borrow_mut().popup = None;
        if let Some(e) = self.event("dismiss", v) {
            self.send("dismiss", e, v, cx);
        }
        cx.notify();
    }

    fn popup_fields(&self, n: usize, window: &mut Window, cx: &mut Context<Viewport>) -> Vec<Entity<InputState>> {
        let have = self.typing.borrow().fields.clone();
        if have.len() >= n {
            return have;
        }
        let fields: Vec<Entity<InputState>> = (0..n).map(|_| cx.new(|cx| InputState::new(window, cx))).collect();
        let mut subs = Vec::new();
        for (i, input) in fields.iter().enumerate() {
            let me = self.me.clone();
            subs.push(cx.subscribe_in(input, window, move |v, _, ev: &InputEvent, _, cx| {
                if let (InputEvent::PressEnter { .. }, Some(me)) = (ev, me.upgrade()) {
                    let text = me.typing.borrow().fields.get(i).map(|f| f.read(cx).value().to_string());
                    if let Some(text) = text {
                        me.enter(i, &text, v, cx);
                    }
                }
            }));
        }
        let mut t = self.typing.borrow_mut();
        t.subs = subs;
        t.fields = fields.clone();
        fields
    }
}

/// The view's own colours, as a compiled in plugin's handles: they sit over the model, not on a panel.
fn hsla(tone: Tone) -> Hsla {
    let (c, a) = match tone {
        Tone::Normal => (0x3fb6a8, 0.9),
        Tone::Accent => (0xffb347, 1.),
        Tone::Dim => (0x8a93a6, 0.7),
        Tone::Warn => (0xe5484d, 1.),
        Tone::X => (0xe5484d, 1.),
        Tone::Y => (0x30a46c, 1.),
        Tone::Z => (0x3e63dd, 1.),
    };
    Hsla::from(rgb(c)).opacity(a)
}

impl ViewHook for PackageView {
    fn pointer(&self, e: Pointer, at: Point<Pixels>, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        let Some((_, id, values)) = self.live(v) else {
            self.pressed.set(false);
            return false;
        };
        let Some(phase) = phase(e, self.pressed.get(), self.hover.get()) else { return false };
        self.lifecycle(v, cx);
        let (shift, alt) = match e {
            Pointer::Down { shift, alt } => (shift, alt),
            Pointer::Move { shift } => (shift, false),
            Pointer::Up => (false, false),
        };
        let ray = v.ray_through(at);
        let hit = v.surface_hit(at);
        let origin = v.view_origin();
        let local = [(at.x - origin.x).as_f32(), (at.y - origin.y).as_f32()];
        let value = value_json(phase, local, ray, hit, shift, alt, &v.view_camera(), &id, &values);
        let claim = self.send(phase, value, v, cx);
        match phase {
            "down" => self.pressed.set(claim),
            "up" => self.pressed.set(false),
            _ => {}
        }
        match phase {
            "down" => claim,
            "drag" | "up" => true,
            _ => false,
        }
    }

    fn paint(&self, v: &Viewport, window: &mut Window) {
        let Some((r, ..)) = self.live(v) else { return };
        let Some(o) = r.overlay() else { return };
        let at = |p: [f64; 3]| v.window_point(Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32));
        for l in &o.lines {
            let pts: Vec<_> = l.points.iter().filter_map(|p| at(*p)).collect();
            if pts.len() < 2 {
                continue;
            }
            let mut b = PathBuilder::stroke(px(l.width));
            if l.dashed {
                b = b.dash_array(&[px(6.), px(4.)]);
            }
            b.move_to(pts[0]);
            for p in &pts[1..] {
                b.line_to(*p);
            }
            if let Ok(path) = b.build() {
                window.paint_path(path, hsla(l.tone));
            }
        }
        for d in &o.points {
            let Some(c) = at(d.at) else { continue };
            let mut path = PathBuilder::fill();
            let corners = if d.square { 4 } else { 16 };
            for k in 0..corners {
                let p = if d.square {
                    let (sx, sy) = ([-1., 1., 1., -1.][k], [-1., -1., 1., 1.][k]);
                    point(c.x + px(d.radius * sx), c.y + px(d.radius * sy))
                } else {
                    let a = k as f32 / 16. * std::f32::consts::TAU;
                    point(c.x + px(d.radius * a.cos()), c.y + px(d.radius * a.sin()))
                };
                if k == 0 {
                    path.move_to(p);
                } else {
                    path.line_to(p);
                }
            }
            path.close();
            if let Ok(path) = path.build() {
                window.paint_path(path, hsla(d.tone));
            }
        }
    }

    fn open_step(&self, id: &str, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        let Some(form) = super::forms::form(self.ty).filter(|f| f.reopens) else { return false };
        if !self.run.upgrade().is_some_and(|r| !r.stopped()) {
            return false;
        }
        let Some(doc) = v.doc() else { return false };
        let saved = crate::tools::feature(doc, id).and_then(|f| f.get("type")?.as_str().map(str::to_owned));
        if saved.as_deref() != Some(self.ty) {
            return false;
        }
        let label = crate::i18n::tr!("step.label.editStep", step = crate::timeline::labels::name_of(doc, id));
        if let Err(why) = v.begin_tool(form.tool.label.to_owned(), label, id.to_owned(), Vec::new(), |_| Ok(()), cx) {
            v.say(why, cx);
            return true;
        }
        v.clear_selection(cx);
        v.set_arm(None, cx);
        cx.notify();
        true
    }

    fn layer(&self, v: &Viewport) -> Option<AnyElement> {
        let (r, ..) = self.live(v)?;
        let o = r.overlay()?;
        if o.labels.is_empty() {
            return None;
        }
        let origin = v.view_origin();
        let tags = o.labels.iter().filter_map(|l| {
            let p = v.window_point(Vec3::new(l.at[0] as f32, l.at[1] as f32, l.at[2] as f32))?;
            Some(
                div()
                    .absolute()
                    .left(p.x - origin.x + px(10.))
                    .top(p.y - origin.y - px(22.))
                    .px_1()
                    .rounded(px(crate::theme::R_SM))
                    .squircle()
                    .bg(rgba(0x15131cd9))
                    .text_size(px(12.))
                    .text_color(rgb(0xf2f0f7))
                    .whitespace_nowrap()
                    .child(r.filled(&l.text, &l.args)),
            )
        });
        Some(div().absolute().size_full().children(tags).into_any_element())
    }

    fn popup(&self, v: &mut Viewport, window: &mut Window, cx: &mut Context<Viewport>) -> Option<AnyElement> {
        self.lifecycle(v, cx);
        self.refresh_camera(v, cx);
        self.refresh_issue(v, cx);
        self.refresh_values(v, cx);
        let Some(p) = self.typing.borrow().popup.clone() else {
            let held = std::mem::take(&mut self.typing.borrow_mut().held);
            let fields = self.typing.borrow().fields.clone();
            if held && fields.iter().any(|i| i.focus_handle(cx).is_focused(window)) {
                window.blur(cx);
            }
            return None;
        };
        let (r, ..) = self.live(v)?;
        let fields = self.popup_fields(p.fields.len(), window, cx);
        let mark = crate::i18n::decimal_mark();
        let (rewrite, focus, problem) = {
            let mut t = self.typing.borrow_mut();
            let problem = t.problem.clone().or_else(|| p.problem.as_deref().map(|k| r.text(k)));
            (std::mem::take(&mut t.rewrite), t.focus.take(), problem)
        };
        for (input, f) in fields.iter().zip(&p.fields) {
            let text = crate::i18n::show_stored(&f.value, mark);
            let held = input.focus_handle(cx).is_focused(window);
            if (!held || rewrite) && input.read(cx).value() != text.as_str() {
                input.update(cx, |i, cx| i.set_value(text.clone(), window, cx));
            }
        }
        if let Some(input) = focus.and_then(|i| fields.get(i)).cloned() {
            window.defer(cx, move |window, cx| {
                input.update(cx, |i, cx| {
                    i.focus(window, cx);
                    i.select_all(window, cx);
                })
            });
        }
        self.typing.borrow_mut().held = fields.iter().any(|i| i.focus_handle(cx).is_focused(window));
        let c = v.window_point(Vec3::new(p.at[0] as f32, p.at[1] as f32, p.at[2] as f32))?;
        let mut popup = ValuePopup::new(format!("plugin:{}", self.ty))
            .at(Some(point(c.x + px(p.offset[0]), c.y + px(p.offset[1]))))
            .beside(Some((c.x.as_f32(), p.offset[0], v.view_left())));
        for (f, input) in p.fields.iter().zip(&fields) {
            popup = popup.field(Field::new(r.text(&f.label), f.unit.clone()).input(input.clone()));
        }
        let t = cx.theme().clone();
        let (ok, cancel) = (cx.entity().downgrade(), cx.entity().downgrade());
        let (me_ok, me_cancel) = (self.me.clone(), self.me.clone());
        Some(popup.problem(problem.map(SharedString::from)).render(
            &t,
            window,
            cx,
            move |_, cx| {
                let Some(me) = me_ok.upgrade() else { return };
                let _ = ok.update(cx, |v, cx| me.enter_all(v, cx));
            },
            move |_, cx| {
                let Some(me) = me_cancel.upgrade() else { return };
                let _ = cancel.update(cx, |v, cx| me.dismiss(v, cx));
            },
        ))
    }

    fn key(&self, ks: &Keystroke, _: &mut Viewport, window: &mut Window, cx: &mut Context<Viewport>) -> bool {
        let fields = self.typing.borrow().fields.clone();
        let n = self.typing.borrow().popup.as_ref().map_or(0, |p| p.fields.len());
        let at = fields.iter().take(n).position(|i| i.focus_handle(cx).is_focused(window));
        let m = ks.modifiers;
        if at.is_none() || ks.key != "tab" || m.control || m.alt || m.platform {
            return false;
        }
        let Some(next) = value_popup::walk(n, at, m.shift) else { return false };
        fields[next].update(cx, |i, cx| {
            i.focus(window, cx);
            i.select_all(window, cx);
        });
        cx.stop_propagation();
        true
    }

    fn delete(&self, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        if self.pressed.get() {
            return false;
        }
        let Some(mut e) = self.event("key", v) else { return false };
        e["key"] = json!("delete");
        self.send("key", e, v, cx)
    }

    fn finishing(&self, v: &mut Viewport, cx: &mut Context<Viewport>) {
        if self.live(v).is_some() {
            self.flush(v, cx);
        }
    }

    fn escape(&self, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        if self.typing.borrow().popup.is_some() && self.live(v).is_some() {
            self.pressed.set(false);
            self.pending.borrow_mut().take();
            self.throttle.borrow_mut().reset();
            self.dismiss(v, cx);
            return true;
        }
        let pressed = self.pressed.replace(false);
        pressed && self.feature(v).is_some()
    }
}
