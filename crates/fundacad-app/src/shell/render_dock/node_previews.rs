//! The pictures over the node editor's cards: each node's program up to its output run by the GPU on a worker thread
//! over a flat square, kept per program so a node renders again only when something upstream of it changes.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fundacad_tracer::graph_preview::{self, Failure, GraphPreview};
use gpui::{App, Global, RenderImage};
use serde_json::Value;

use crate::viewport::material::Finish;
use crate::viewport::shader_graph::{layout, Graph, Node, LIBRARY, MIX_MATERIALS};
use crate::viewport::shader_program::blend::Whole;
use crate::viewport::shader_program::{self, Program};
use crate::viewport::trace::avail;

#[cfg(test)]
#[path = "node_previews_tests.rs"]
mod tests;

/// Pixels on a side, and the least side of the square in mm.
pub const SIDE: u32 = 96;
pub const SPAN: f32 = 20.0;
const CAP: usize = 256;
/// How often a program the GPU was too busy for is asked again, and the wait before the first time, doubled each time.
const BUSY_TRIES: u32 = 6;
const BUSY_WAIT: Duration = Duration::from_secs(1);
/// The longest the device waits for the path trace probe, past the software adapter's kernel compile on a slow CPU.
const PROBE_WAIT: Duration = Duration::from_secs(600);

/// The program's identity: what it computes, not which node asked.
pub fn key(p: &Program) -> u64 {
    let mut h = DefaultHasher::new();
    for v in p.used().iter().flatten() {
        v.to_bits().hash(&mut h);
    }
    h.finish()
}

/// What decides the graph's programs: kinds, params, links and mutes, not where the cards sit.
pub(super) fn revision(g: &Graph) -> u64 {
    let mut h = DefaultHasher::new();
    crate::viewport::pictures::revision().hash(&mut h);
    for n in &g.nodes {
        (&n.id, &n.kind, &n.links, n.muted).hash(&mut h);
        n.params.len().hash(&mut h);
        for (k, v) in &n.params {
            k.hash(&mut h);
            hash_value(v, &mut h);
        }
    }
    h.finish()
}

fn hash_value(v: &serde_json::Value, h: &mut DefaultHasher) {
    std::mem::discriminant(v).hash(h);
    match v {
        Value::Null => {}
        Value::Bool(b) => b.hash(h),
        Value::Number(n) => n.hash(h),
        Value::String(s) => s.hash(h),
        Value::Array(a) => {
            a.len().hash(h);
            a.iter().for_each(|v| hash_value(v, h));
        }
        Value::Object(o) => {
            o.len().hash(h);
            for (k, v) in o {
                k.hash(h);
                hash_value(v, h);
            }
        }
    }
}

#[derive(Debug)]
enum Out {
    Landed(u64, Vec<u8>),
    Failed(u64, String),
    /// Not rendered as no node shows it any more, so it is asked again once one does.
    Dropped(u64),
    /// The GPU was too busy to finish it.
    Busy(u64),
    Dead(String),
}

/// A material's node, the place a held picture belongs to.
type At = (String, String);

#[derive(Default)]
struct Cache {
    images: HashMap<u64, Arc<RenderImage>>,
    /// Landing order, the oldest evicted first.
    order: VecDeque<u64>,
    asked: HashSet<u64>,
    /// Programs the device could not render, never asked again so one bad program does not end every preview.
    failed: HashSet<u64>,
    /// How often in a row the GPU was too busy for a program.
    busy: HashMap<u64, u32>,
    /// The last picture each node showed, kept up while its new one renders so a drag does not flash.
    held: HashMap<At, u64>,
    /// Each node's preview program and the graph revision it was compiled at.
    programs: HashMap<At, (u64, Option<Program>)>,
    dead: bool,
}

impl Cache {
    /// Keeps a landed picture, giving back the ones it put out of use so their atlas space can be freed.
    fn land(&mut self, k: u64, image: Arc<RenderImage>) -> Vec<Arc<RenderImage>> {
        self.asked.remove(&k);
        self.busy.remove(&k);
        let mut gone = vec![];
        match self.images.insert(k, image) {
            Some(old) => gone.push(old),
            None => self.order.push_back(k),
        }
        while self.images.len() > CAP {
            let Some(old) = self.order.pop_front() else { break };
            gone.extend(self.forget(old));
        }
        gone
    }

    fn fail(&mut self, k: u64) {
        self.asked.remove(&k);
        self.busy.remove(&k);
        self.failed.insert(k);
    }

    /// How long `k` stays unasked after the GPU was too busy for it, None once it has failed for good.
    fn wait(&mut self, k: u64) -> Option<Duration> {
        let n = self.busy.entry(k).or_default();
        *n += 1;
        if *n > BUSY_TRIES {
            self.fail(k);
            return None;
        }
        Some(BUSY_WAIT * 2u32.pow(*n - 1))
    }

    fn forget(&mut self, k: u64) -> Option<Arc<RenderImage>> {
        self.held.retain(|_, h| *h != k);
        self.order.retain(|o| *o != k);
        self.images.remove(&k)
    }

    /// The picture `at` shows for program `k`, whether to ask the GPU for it, and the pictures no node uses now.
    fn show(&mut self, at: At, k: u64) -> (Option<Arc<RenderImage>>, bool, Vec<Arc<RenderImage>>) {
        if let Some(i) = self.images.get(&k).cloned() {
            let before = self.held.insert(at, k);
            let gone = before.filter(|b| *b != k && !self.held.values().any(|h| h == b)).and_then(|b| self.forget(b));
            return (Some(i), false, gone.into_iter().collect());
        }
        if self.failed.contains(&k) {
            return (None, false, vec![]);
        }
        let ask = !self.dead && self.asked.insert(k);
        (self.held.get(&at).and_then(|h| self.images.get(h)).cloned(), ask, vec![])
    }
}

/// The programs the cards on screen show now, the only ones worth the GPU.
type Wanted = Arc<Mutex<HashMap<&'static str, HashSet<u64>>>>;

type Jobs = (Receiver<(u64, Vec<[f32; 4]>)>, async_channel::Sender<Out>);

struct NodePreviews {
    cache: RefCell<Cache>,
    tx: Sender<(u64, Vec<[f32; 4]>)>,
    wanted: Wanted,
    /// The worker's ends until the first picture is asked for, when its thread and device start.
    idle: RefCell<Option<Jobs>>,
}

impl Global for NodePreviews {}

impl NodePreviews {
    /// Sends a program to the worker, false when its thread could not start.
    fn ask(&self, k: u64, program: Vec<[f32; 4]>) -> bool {
        if let Some((jobs, out)) = self.idle.borrow_mut().take() {
            let wanted = self.wanted.clone();
            let make = || {
                let probed = after_probe(|| avail::get().starting(), PROBE_WAIT, Duration::from_millis(200));
                device(probed, || GraphPreview::new(avail::adapter().as_deref()))
            };
            let spawned =
                std::thread::Builder::new().name("node previews".into()).spawn(move || run(make, jobs, out, wanted));
            if let Err(e) = spawned {
                log::warn!("node previews: no thread, {e}");
                return false;
            }
        }
        let _ = self.tx.send((k, program));
        true
    }
}

/// Frees pictures from the atlas. Note: drop_image skips a window that is mid update, so it waits for every window.
pub(super) fn drop_images(gone: Vec<Arc<RenderImage>>, cx: &mut App) {
    if !gone.is_empty() {
        cx.defer(move |cx| {
            for i in gone {
                cx.drop_image(i, None);
            }
        });
    }
}

fn init(cx: &mut App) {
    if cx.has_global::<NodePreviews>() {
        return;
    }
    let (out, rx) = async_channel::unbounded();
    let (tx, jobs) = mpsc::channel();
    cx.set_global(NodePreviews {
        cache: RefCell::new(Cache::default()),
        tx,
        wanted: Wanted::default(),
        idle: RefCell::new(Some((jobs, out))),
    });
    cx.spawn(async move |cx| {
        while let Ok(out) = rx.recv().await {
            let _ = cx.update(|cx| {
                let mut c = cx.global::<NodePreviews>().cache.borrow_mut();
                let gone = match out {
                    Out::Landed(k, rgba) => c.land(k, Arc::new(RenderImage::new(vec![frame(rgba)]))),
                    Out::Failed(k, e) => {
                        log::info!("node previews: {e}");
                        c.fail(k);
                        vec![]
                    }
                    Out::Dropped(k) => {
                        c.asked.remove(&k);
                        vec![]
                    }
                    Out::Busy(k) => {
                        if let Some(wait) = c.wait(k) {
                            ask_again(k, wait, cx);
                        }
                        vec![]
                    }
                    Out::Dead(e) => {
                        log::warn!("node previews: {e}");
                        c.dead = true;
                        vec![]
                    }
                };
                drop(c);
                drop_images(gone, cx);
                cx.refresh_windows();
            });
        }
    })
    .detach();
}

fn ask_again(k: u64, wait: Duration, cx: &App) {
    cx.spawn(async move |cx| {
        cx.background_executor().timer(wait).await;
        cx.update(|cx| {
            cx.global::<NodePreviews>().cache.borrow_mut().asked.remove(&k);
            cx.refresh_windows();
        });
    })
    .detach();
}

fn frame(mut rgba: Vec<u8>) -> image::Frame {
    // gpui takes BGRA.
    for px in rgba.chunks_mut(4) {
        px.swap(0, 2);
    }
    let buf = image::RgbaImage::from_raw(SIDE, SIDE, rgba).unwrap_or_else(|| image::RgbaImage::new(SIDE, SIDE));
    image::Frame::new(buf)
}

/// Waits while the path trace probe runs, up to `limit`. Note: a second device made while the tracer makes its
/// own can stall or deadlock it in the driver, and the probe then never ends.
fn after_probe(probing: impl Fn() -> bool, limit: Duration, tick: Duration) -> bool {
    let start = Instant::now();
    while probing() {
        if start.elapsed() >= limit {
            return false;
        }
        std::thread::sleep(tick);
    }
    true
}

/// The worker's device, none while the probe still runs past its wait, as making one then risks the driver.
fn device<R>(probed: bool, create: impl FnOnce() -> Result<R, String>) -> Result<R, String> {
    if !probed {
        return Err("the path trace probe did not finish, no preview device is made".into());
    }
    create()
}

/// What draws a program, the GPU or a stand in under test.
trait Render {
    fn render(&self, program: &[[f32; 4]], side: u32, span: f32) -> Result<Vec<u8>, Failure>;
}

impl Render for GraphPreview {
    fn render(&self, program: &[[f32; 4]], side: u32, span: f32) -> Result<Vec<u8>, Failure> {
        self.set_pictures(&crate::viewport::pictures::atlas(std::iter::once(program)));
        GraphPreview::render(self, program, side, span)
    }
}

/// The worker. A panic in the device or driver ends it with Dead, never the app.
fn run<R: Render>(
    make: impl FnOnce() -> Result<R, String>,
    jobs: Receiver<(u64, Vec<[f32; 4]>)>,
    out: async_channel::Sender<Out>,
    wanted: Wanted,
) {
    let why = match panic::catch_unwind(AssertUnwindSafe(|| work(make, &jobs, &out, &wanted))) {
        Ok(None) => return,
        Ok(Some(e)) => e,
        Err(p) => {
            let msg = p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned());
            format!("the preview device failed: {}", msg.unwrap_or_default())
        }
    };
    let _ = out.send_blocking(Out::Dead(why));
}

fn work<R: Render>(
    make: impl FnOnce() -> Result<R, String>,
    jobs: &Receiver<(u64, Vec<[f32; 4]>)>,
    out: &async_channel::Sender<Out>,
    wanted: &Mutex<HashMap<&'static str, HashSet<u64>>>,
) -> Option<String> {
    let gpu = match make() {
        Ok(g) => g,
        Err(e) => return Some(e),
    };
    while let Ok(job) = jobs.recv() {
        // Only the newest ask per program counts, a drag sends many.
        let mut batch = vec![job];
        batch.extend(jobs.try_iter());
        let mut seen = HashSet::new();
        for (k, program) in batch.into_iter().rev() {
            if !seen.insert(k) {
                continue;
            }
            if !wanted.lock().unwrap_or_else(|p| p.into_inner()).values().any(|w| w.contains(&k)) {
                if out.send_blocking(Out::Dropped(k)).is_err() {
                    return None;
                }
                continue;
            }
            let span = graph_preview::span(&program, SPAN);
            let sent = match gpu.render(&program, SIDE, span) {
                Ok(rgba) => out.send_blocking(Out::Landed(k, rgba)),
                Err(Failure::Lost(e)) => return Some(e),
                Err(Failure::Busy) => out.send_blocking(Out::Busy(k)),
                Err(Failure::Failed(e)) => out.send_blocking(Out::Failed(k, e)),
            };
            if sent.is_err() {
                return None;
            }
        }
    }
    None
}

/// The graph with the materials it brings in, None for one without any.
fn whole(material: &str, g: &Graph, own: &Finish, lib: &[Value]) -> Option<(Whole, u64)> {
    g.nodes.iter().find(|n| n.kind == MIX_MATERIALS || n.kind == LIBRARY)?;
    let w = Whole::new(material, g, own, lib);
    let mut h = DefaultHasher::new();
    revision(w.graph()).hash(&mut h);
    w.fields().for_each(|f| format!("{f:?}").hash(&mut h));
    Some((w, h.finish()))
}

/// Each node's preview picture in `material`, asked of the GPU when not made yet, the node's last one meanwhile.
/// `view` is who shows them, each keeps its own list of what the worker may still render.
/// Programs compile again only when the graph's revision moves, and a node `visible` leaves out is not asked for.
pub fn pictures(
    view: &'static str,
    material: &str,
    (g, own, lib): (&Graph, &Finish, &[Value]),
    visible: impl Fn(&Node) -> bool,
    cx: &mut App,
) -> Vec<Option<Arc<RenderImage>>> {
    init(cx);
    let whole = whole(material, g, own, lib);
    let rev = whole.as_ref().map_or_else(|| revision(g), |w| w.1);
    let np = cx.global::<NodePreviews>();
    let mut c = np.cache.borrow_mut();
    let mut gone = vec![];
    let mut wanted = HashSet::new();
    let mut asks = vec![];
    let out = g
        .nodes
        .iter()
        .map(|n| {
            if !layout::preview_shown(n) || !visible(n) {
                return None;
            }
            let at = (material.to_string(), n.id.clone());
            let p = match c.programs.get(&at) {
                Some((r, p)) if *r == rev => p.clone(),
                _ => {
                    let p = match &whole {
                        Some((w, _)) => w.preview(&n.id),
                        None => shader_program::preview(g, &n.id),
                    };
                    c.programs.insert(at.clone(), (rev, p.clone()));
                    p
                }
            }?;
            let k = key(&p);
            let (pic, ask, dropped) = c.show(at, k);
            gone.extend(dropped);
            wanted.insert(k);
            if ask {
                asks.push((k, p.used().to_vec()));
            }
            pic
        })
        .collect();
    np.wanted.lock().unwrap_or_else(|p| p.into_inner()).insert(view, wanted);
    for (k, program) in asks {
        if !np.ask(k, program) {
            c.dead = true;
        }
    }
    drop(c);
    drop_images(gone, cx);
    out
}

/// Drops what views named after `view` asked for, so the worker renders none of it.
pub fn unwant(view: &str, cx: &App) {
    if let Some(np) = cx.try_global::<NodePreviews>() {
        np.wanted.lock().unwrap_or_else(|p| p.into_inner()).retain(|v, _| !v.starts_with(view));
    }
}
