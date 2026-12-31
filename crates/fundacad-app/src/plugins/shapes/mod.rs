//! The shapes a package's own generator makes, before they are in the document: the still in its panel and the part a
//! drag carries over the view. The engine makes the mesh, once for each generator and set of parameters.

mod mesh;
pub(crate) mod picture;

#[cfg(test)]
#[path = "shapes_tests.rs"]
pub(crate) mod tests;

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use serde_json::{Map, Value};

use crate::i18n;
use crate::theme::ActiveTheme as _;
use crate::ui::tokens::*;
pub use mesh::Mesh;
pub use picture::Thread;

/// Shapes kept at most, the one asked for longest ago dropped first.
const KEPT: usize = 24;
/// How long a shape that failed stays failed, since the engine may have been restarting.
const RETRY: Duration = Duration::from_secs(5);
const PICTURE: (usize, usize) = (736, 352);

/// What a shape is made from, `threads` drawn on it since a plain body has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    pub generator: String,
    pub params: Value,
    pub threads: Vec<Thread>,
}

pub struct Shape {
    pub mesh: Mesh,
    pub threads: Vec<Thread>,
    image: Arc<RenderImage>,
}

#[derive(Clone)]
pub enum Look {
    Making,
    Made(Arc<Shape>),
    Failed,
    /// No document is open, so there is no engine to ask.
    NoEngine,
}

enum State {
    Making,
    Made(Arc<Shape>),
    Failed(Instant),
}

#[derive(Default)]
struct Shapes {
    kept: VecDeque<(Ask, State)>,
    busy: bool,
}

impl Global for Shapes {}

/// The shape a panel shows now, looked up again while a drag is on since the choice in the panel may change.
pub type Part = Rc<dyn Fn(&App) -> Option<Arc<Shape>>>;

impl Shape {
    pub(crate) fn new(mesh: Mesh, threads: Vec<Thread>) -> Shape {
        let (w, h) = PICTURE;
        let image = still(picture::draw(&mesh, &threads, w, h), w, h);
        Shape { mesh, threads, image }
    }
}

/// Straight RGBA as an image to paint.
pub(crate) fn still(mut rgba: Vec<u8>, w: usize, h: usize) -> Arc<RenderImage> {
    // gpui takes BGRA.
    rgba.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    let buf = image::RgbaImage::from_raw(w as u32, h as u32, rgba).unwrap_or_default();
    Arc::new(RenderImage::new(vec![image::Frame::new(buf)]))
}

/// `ask` as it stands, asking the engine for it when nothing else is being made.
pub fn look(ask: &Ask, cx: &mut App) -> Look {
    let all = cx.default_global::<Shapes>();
    if let Some(i) = all.kept.iter().position(|k| k.0 == *ask) {
        let kept = all.kept.remove(i).expect("it was just found");
        let now = match &kept.1 {
            State::Making => Some(Look::Making),
            State::Made(s) => Some(Look::Made(s.clone())),
            State::Failed(at) => (at.elapsed() < RETRY).then_some(Look::Failed),
        };
        if let Some(now) = now {
            all.kept.push_back(kept);
            return now;
        }
    }
    let busy = all.busy;
    let link = super::running::viewport(cx).and_then(|v| v.read(cx).session_link(None));
    let Some(link) = link else { return Look::NoEngine };
    if !busy {
        let (client, asked) = (link.client.clone(), ask.clone());
        put(ask.clone(), State::Making, cx);
        cx.default_global::<Shapes>().busy = true;
        let made = cx.background_spawn(async move {
            let mut fields = Map::new();
            fields.insert("generator".into(), Value::from(asked.generator.as_str()));
            fields.insert("params".into(), asked.params);
            fields.insert("output".into(), Value::from("mesh"));
            let reply = client.request("generateShape", fields).map_err(|e| (e.message, e.cancelled))?;
            let mesh = Mesh::read(&reply).ok_or(("the generator's mesh does not read".to_owned(), false))?;
            Ok::<_, (String, bool)>(Arc::new(Shape::new(mesh, asked.threads)))
        });
        let ask = ask.clone();
        cx.spawn(async move |cx| {
            let made = made.await;
            cx.update(|cx| {
                cx.default_global::<Shapes>().busy = false;
                settle(ask, made, cx);
                cx.refresh_windows();
            });
        })
        .detach();
    }
    Look::Making
}

/// Keeps what came of `ask`. One that was cancelled along with an export or a stress run is forgotten, so the panel
/// asks for it again.
fn settle(ask: Ask, made: Result<Arc<Shape>, (String, bool)>, cx: &mut App) {
    let state = match made {
        Ok(s) => State::Made(s),
        Err((_, true)) => return cx.default_global::<Shapes>().kept.retain(|k| k.0 != ask),
        Err((why, false)) => {
            log::warn!("{} made no preview: {why}", ask.generator);
            State::Failed(Instant::now())
        }
    };
    put(ask, state, cx);
}

fn put(ask: Ask, state: State, cx: &mut App) {
    let all = cx.default_global::<Shapes>();
    all.kept.retain(|k| k.0 != ask);
    all.kept.push_back((ask, state));
    let over = all.kept.len().saturating_sub(KEPT);
    let gone: Vec<_> = all.kept.drain(..over).collect();
    for (_, state) in gone {
        if let State::Made(s) = state {
            cx.defer(move |cx| cx.drop_image(s.image.clone(), None));
        }
    }
}

/// The shape of `ask` when it is made already.
pub fn made(ask: &Ask, cx: &App) -> Option<Arc<Shape>> {
    cx.try_global::<Shapes>()?.kept.iter().find(|k| k.0 == *ask).and_then(|k| match &k.1 {
        State::Made(s) => Some(s.clone()),
        _ => None,
    })
}

#[cfg(test)]
pub(crate) fn keep(ask: Ask, shape: Shape, cx: &mut App) {
    put(ask, State::Made(Arc::new(shape)), cx);
}

/// The still of a shape. While the next one is being made it keeps the last, so a changed choice does not blink.
#[derive(IntoElement)]
pub struct Preview {
    id: ElementId,
    /// None for a generator that is not the plugin's own.
    ask: Option<Ask>,
}

impl Preview {
    pub fn new(id: ElementId, ask: Option<Ask>) -> Self {
        Preview { id, ask }
    }
}

impl RenderOnce for Preview {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.theme().clone();
        let now = self.ask.as_ref().map_or(Look::Failed, |a| look(a, cx));
        let last = window.use_keyed_state(self.id, cx, |_, _| None::<Arc<Shape>>);
        if let Look::Made(s) = &now {
            last.update(cx, |l, _| *l = Some(s.clone()));
        }
        let (shape, words) = match &now {
            Look::Made(s) => (Some(s.clone()), None),
            Look::Making => match last.read(cx).clone() {
                Some(s) => (Some(s), None),
                None => (None, Some("plugins.shape.making")),
            },
            Look::Failed => (None, Some("plugins.shape.failed")),
            Look::NoEngine => (None, Some("plugins.shape.noEngine")),
        };
        div()
            .w_full()
            .h(px(if crate::ui::compact::on() { SHAPE_H_COMPACT } else { SHAPE_H }))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(R_LG))
            .squircle()
            .bg(t.field_bg)
            .border_1()
            .border_color(t.field_edge)
            .when_some(shape, |d, s| {
                d.child(img(ImageSource::Render(s.image.clone())).size_full().object_fit(ObjectFit::Contain))
            })
            .when_some(words, |d, k| {
                d.px(px(S_4)).child(crate::ui::text(&t, FS_12).text_color(t.text_mute).child(i18n::t(k)))
            })
    }
}
