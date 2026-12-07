//! The pictures over the node editor's cards: each node's program up to its output run by the GPU on a worker thread
//! over a flat square, kept per program so a node renders again only when something upstream of it changes.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use fundacad_tracer::graph_preview::GraphPreview;
use gpui::{App, Global, RenderImage};

use crate::viewport::shader_program::Program;

/// Pixels on a side, and the square's side in mm.
pub const SIDE: u32 = 96;
pub const SPAN: f32 = 20.0;
const CAP: usize = 256;

/// The program's identity: what it computes, not which node asked.
pub fn key(p: &Program) -> u64 {
    let mut h = DefaultHasher::new();
    for v in p.used().iter().flatten() {
        v.to_bits().hash(&mut h);
    }
    h.finish()
}

enum Out {
    Landed(u64, Vec<u8>),
    Dead(String),
}

#[derive(Default)]
struct Cache {
    images: HashMap<u64, Arc<RenderImage>>,
    asked: HashSet<u64>,
    /// The last picture each node showed, kept up while its new one renders so a drag does not flash.
    held: HashMap<String, u64>,
    dead: bool,
}

struct NodePreviews {
    cache: RefCell<Cache>,
    tx: Sender<(u64, Vec<[f32; 4]>)>,
}

impl Global for NodePreviews {}

fn init(cx: &mut App) {
    if cx.has_global::<NodePreviews>() {
        return;
    }
    let (out, rx) = async_channel::unbounded();
    let (tx, jobs) = mpsc::channel();
    if let Err(e) = std::thread::Builder::new().name("node previews".into()).spawn(move || run(jobs, out)) {
        log::warn!("node previews: no thread, {e}");
    }
    cx.set_global(NodePreviews { cache: RefCell::new(Cache::default()), tx });
    cx.spawn(async move |cx| {
        while let Ok(out) = rx.recv().await {
            let _ = cx.update(|cx| {
                let mut c = cx.global::<NodePreviews>().cache.borrow_mut();
                match out {
                    Out::Landed(k, rgba) => {
                        if c.images.len() >= CAP {
                            c.images.clear();
                            c.asked.clear();
                        }
                        c.images.insert(k, Arc::new(RenderImage::new(vec![frame(rgba)])));
                    }
                    Out::Dead(e) => {
                        log::warn!("node previews: {e}");
                        c.dead = true;
                    }
                }
                drop(c);
                cx.refresh_windows();
            });
        }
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

fn run(jobs: Receiver<(u64, Vec<[f32; 4]>)>, out: async_channel::Sender<Out>) {
    let gpu = match GraphPreview::new() {
        Ok(g) => g,
        Err(e) => {
            let _ = out.send_blocking(Out::Dead(e));
            return;
        }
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
            match gpu.render(&program, SIDE, SPAN) {
                Ok(rgba) => {
                    let _ = out.send_blocking(Out::Landed(k, rgba));
                }
                Err(e) => {
                    let _ = out.send_blocking(Out::Dead(e));
                    return;
                }
            }
        }
    }
}

/// The picture of `node` running `p`, asked of the GPU when not made yet; the node's last one meanwhile, else none.
pub fn picture(node: &str, p: &Program, cx: &mut App) -> Option<Arc<RenderImage>> {
    init(cx);
    let k = key(p);
    let np = cx.global::<NodePreviews>();
    let mut c = np.cache.borrow_mut();
    if let Some(i) = c.images.get(&k).cloned() {
        c.held.insert(node.to_string(), k);
        return Some(i);
    }
    if !c.dead && c.asked.insert(k) {
        let _ = np.tx.send((k, p.used().to_vec()));
    }
    c.held.get(node).and_then(|h| c.images.get(h)).cloned()
}
