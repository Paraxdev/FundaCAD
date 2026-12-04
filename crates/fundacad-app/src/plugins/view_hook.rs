//! A package's hand in the view while its tool runs: the pointer sent to its logic as `view` ui events, and the
//! points, lines and labels it returns drawn over the model by the host.

#[cfg(test)]
#[path = "view_hook_tests.rs"]
mod tests;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use glam::Vec3;
use gpui::*;
use serde_json::{json, Map, Value};

use super::logic::{Event, UiEvent};
use super::running::{self, Running};
use crate::viewport::plugin_view::{Pointer, ViewHook};
use crate::viewport::Viewport;

pub const MAX_POINTS: usize = 512;
pub const MAX_LINES: usize = 128;
pub const MAX_LINE_POINTS: usize = 256;
pub const MAX_LABELS: usize = 64;
pub const MAX_LABEL_TEXT: usize = 256;
pub const MAX_OVERLAY_BYTES: usize = 256 << 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    Accent,
    Dim,
    Warn,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Dot {
    pub at: [f64; 3],
    /// Pixels.
    pub radius: f32,
    pub tone: Tone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub points: Vec<[f64; 3]>,
    pub dashed: bool,
    pub tone: Tone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub at: [f64; 3],
    /// A key into the package's locales, or data shown as it is.
    pub text: String,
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
        _ => return Err(format!("{at}.tone is not normal, accent, dim or warn")),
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
        keys(po, &["at", "radius", "tone"], &at)?;
        let radius = match po.get("radius") {
            None => 4.,
            Some(r) => {
                r.as_f64().filter(|r| (1. ..=32.).contains(r)).ok_or_else(|| format!("{at}.radius is not 1 to 32"))?
                    as f32
            }
        };
        out.points.push(Dot { at: point3(po.get("at"), &format!("{at}.at"))?, radius, tone: tone(po, &at)? });
    }
    for (i, l) in list(o, "lines", MAX_LINES)?.iter().enumerate() {
        let at = format!("lines[{i}]");
        let lo = l.as_object().ok_or_else(|| format!("{at} is not an object"))?;
        keys(lo, &["points", "dashed", "tone"], &at)?;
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
        out.lines.push(Line { points: points?, dashed, tone: tone(lo, &at)? });
    }
    for (i, t) in list(o, "labels", MAX_LABELS)?.iter().enumerate() {
        let at = format!("labels[{i}]");
        let to = t.as_object().ok_or_else(|| format!("{at} is not an object"))?;
        keys(to, &["at", "text"], &at)?;
        let text = to.get("text").and_then(Value::as_str).ok_or_else(|| format!("{at}.text is not a text"))?;
        if text.len() > MAX_LABEL_TEXT {
            return Err(format!("{at}.text is longer than {MAX_LABEL_TEXT} bytes"));
        }
        out.labels.push(Tag { at: point3(to.get("at"), &format!("{at}.at"))?, text: text.to_owned() });
    }
    Ok(out)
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
    .to_string()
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
            None => vs.push(Rc::new(PackageView::new(weak, ty, hover))),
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

    fn escape(&self, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        views().iter().any(|p| p.escape(v, cx))
    }

    fn open_step(&self, id: &str, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        views().iter().any(|p| p.open_step(id, v, cx))
    }
}

pub struct PackageView {
    pub run: Weak<Running>,
    pub ty: &'static str,
    pub hover: Cell<bool>,
    pressed: Cell<bool>,
}

impl PackageView {
    pub fn new(run: Weak<Running>, ty: &'static str, hover: bool) -> PackageView {
        PackageView { run, ty, hover: Cell::new(hover), pressed: Cell::new(false) }
    }

    /// The running tool's feature when it is of this view's type.
    fn feature(&self, v: &Viewport) -> Option<(String, Map<String, Value>)> {
        let run = v.running().filter(|r| r.arm.is_none())?;
        let f = crate::tools::feature(v.doc()?, &run.feature)?.as_object()?;
        (f.get("type").and_then(Value::as_str) == Some(self.ty)).then(|| (run.feature.clone(), f.clone()))
    }

    fn live(&self, v: &Viewport) -> Option<(Rc<Running>, String, Map<String, Value>)> {
        let r = self.run.upgrade().filter(|r| !r.stopped())?;
        let (id, f) = self.feature(v)?;
        Some((r, id, f))
    }
}

/// The view's own colours, as a compiled in plugin's handles: they sit over the model, not on a panel.
fn hsla(tone: Tone) -> Hsla {
    let (c, a) = match tone {
        Tone::Normal => (0x3fb6a8, 0.9),
        Tone::Accent => (0xffb347, 1.),
        Tone::Dim => (0x8a93a6, 0.7),
        Tone::Warn => (0xe5484d, 1.),
    };
    Hsla::from(rgb(c)).opacity(a)
}

impl ViewHook for PackageView {
    fn pointer(&self, e: Pointer, at: Point<Pixels>, v: &mut Viewport, cx: &mut Context<Viewport>) -> bool {
        let Some((r, id, values)) = self.live(v) else {
            self.pressed.set(false);
            return false;
        };
        let Some(phase) = phase(e, self.pressed.get(), self.hover.get()) else { return false };
        let (shift, alt) = match e {
            Pointer::Down { shift, alt } => (shift, alt),
            Pointer::Move { shift } => (shift, false),
            Pointer::Up => (false, false),
        };
        let ray = v.ray_through(at);
        let hit = v.surface_hit(at);
        let origin = v.view_origin();
        let local = [(at.x - origin.x).as_f32(), (at.y - origin.y).as_f32()];
        let value = value(phase, local, ray, hit, shift, alt, &v.view_camera(), &id, &values);
        r.see_view(v);
        let e = UiEvent { surface: "view".into(), node: String::new(), action: phase.into(), value };
        let Some((result, mut out)) = r.view_event(&Event::Ui(e)) else { return false };
        let mine = match phase {
            "down" => out.claim,
            "drag" | "up" => true,
            _ => false,
        };
        match phase {
            "down" => self.pressed.set(out.claim),
            "up" => self.pressed.set(false),
            _ => {}
        }
        if let Some(new) = out.tool_edit.take() {
            let new = edited(new, &id, self.ty);
            if let Err(why) = v.edit(move |d| crate::tools::replace(d, &id, new.clone()), cx) {
                log::warn!("plugin {}: tool.edit refused: {why}", r.id);
            }
        }
        if let Some(o) = out.overlay.take() {
            r.set_overlay(o);
        }
        cx.notify();
        cx.defer(move |cx| running::applied(&r, result, out, cx));
        mine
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
            let mut b = PathBuilder::stroke(px(1.5));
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
            for k in 0..16 {
                let a = k as f32 / 16. * std::f32::consts::TAU;
                let p = point(c.x + px(d.radius * a.cos()), c.y + px(d.radius * a.sin()));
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
                    .left(p.x - origin.x + px(6.))
                    .top(p.y - origin.y - px(8.))
                    .text_size(px(crate::theme::FS_MICRO))
                    .text_color(hsla(Tone::Normal))
                    .child(r.text(&l.text)),
            )
        });
        Some(div().absolute().size_full().children(tags).into_any_element())
    }

    fn escape(&self, v: &mut Viewport, _cx: &mut Context<Viewport>) -> bool {
        let pressed = self.pressed.replace(false);
        pressed && self.feature(v).is_some()
    }
}
