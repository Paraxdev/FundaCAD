//! Rendered material previews for the Render dock's library tiles, cached on disk and in memory.

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

pub mod codec;
pub mod key;
pub mod lru;
pub mod store;
pub mod worker;

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::Sender;
use std::sync::Arc;

use fundacad_tracer::PageMaterial;
use gpui::{App, Global, RenderImage};

use lru::Lru;
use worker::Out;

#[derive(Debug, Clone, PartialEq)]
pub enum Shown<I> {
    Image(I),
    /// The last image of the same material while its new look renders, so a slider drag does not flash the dot.
    Held(I),
    Dot,
}

/// A viewport and its document generation, so ids of a document opened later never reuse a held image.
pub type Scope = (u64, u64);

/// Who shows previews, each with its own list of wanted ones. The first is served first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Slot {
    Picker,
    Nodes,
    Tab,
}

pub struct Cache<I> {
    images: Lru<String, I>,
    last: HashMap<u64, (u64, HashMap<String, String>)>,
    sent: Option<Vec<String>>,
}

impl<I: Clone> Cache<I> {
    pub fn new(cap: usize) -> Self {
        Self { images: Lru::new(cap), last: HashMap::new(), sent: None }
    }

    pub fn shown(&mut self, (view, opened): Scope, id: &str, key: &str) -> Shown<I> {
        let held = self.last.entry(view).or_insert_with(|| (opened, HashMap::new()));
        if held.0 != opened {
            *held = (opened, HashMap::new());
        }
        if let Some(image) = self.images.get(&key.to_string()) {
            held.1.insert(id.to_string(), key.to_string());
            return Shown::Image(image.clone());
        }
        match held.1.get(id).and_then(|k| self.images.get(k)) {
            Some(image) => Shown::Held(image.clone()),
            None => Shown::Dot,
        }
    }

    /// The misses of `list`, first occurrence of each key in order, or None when that is what was sent last.
    /// Only the first `cap` distinct keys are wanted: a longer library would evict what it just rendered and never settle.
    pub fn want<'a>(
        &mut self,
        list: impl IntoIterator<Item = &'a (String, PageMaterial)>,
    ) -> Option<Vec<(String, PageMaterial)>> {
        let mut seen: Vec<String> = Vec::new();
        let mut misses: Vec<(String, PageMaterial)> = Vec::new();
        for (k, m) in list {
            if seen.contains(k) {
                continue;
            }
            if seen.len() == self.images.cap() {
                break;
            }
            seen.push(k.clone());
            if !self.images.contains(k) {
                misses.push((k.clone(), m.clone()));
            }
        }
        let keys: Vec<String> = misses.iter().map(|(k, _)| k.clone()).collect();
        if self.sent.as_ref() == Some(&keys) {
            return None;
        }
        self.sent = Some(keys);
        Some(misses)
    }

    pub fn landed(&mut self, key: String, image: I) {
        self.images.insert(key, image);
    }
}

struct Previews {
    cache: RefCell<Cache<Arc<RenderImage>>>,
    wants: RefCell<BTreeMap<Slot, Vec<(String, PageMaterial)>>>,
    tx: Sender<Vec<(String, PageMaterial)>>,
}

impl Global for Previews {}

pub fn init(cx: &mut App) {
    if cx.has_global::<Previews>() {
        return;
    }
    let (out, rx) = async_channel::unbounded();
    let tx = worker::spawn(out);
    cx.set_global(Previews { cache: RefCell::new(Cache::new(lru::CAP)), wants: RefCell::default(), tx });
    cx.spawn(async move |cx| {
        while let Ok(out) = rx.recv().await {
            let Out::Landed { key, frame } = out else { continue };
            let image = Arc::new(RenderImage::new(vec![frame]));
            let _ = cx.update(|cx| {
                cx.global::<Previews>().cache.borrow_mut().landed(key, image);
                cx.refresh_windows();
            });
        }
    })
    .detach();
}

pub fn shown(scope: Scope, id: &str, key: &str, cx: &App) -> Shown<Arc<RenderImage>> {
    match cx.try_global::<Previews>() {
        Some(p) => p.cache.borrow_mut().shown(scope, id, key),
        None => Shown::Dot,
    }
}

/// Puts `list` in the place of what `slot` wanted before.
pub fn want(slot: Slot, list: Vec<(String, PageMaterial)>, cx: &App) {
    let Some(p) = cx.try_global::<Previews>() else { return };
    let mut wants = p.wants.borrow_mut();
    wants.insert(slot, list);
    let Some(misses) = p.cache.borrow_mut().want(wants.values().flatten()) else { return };
    let _ = p.tx.send(misses);
}
