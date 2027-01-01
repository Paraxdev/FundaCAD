//! The Render dock's small pictures, of materials and of environments, cached on disk and in memory. A material is
//! drawn in realtime at once and again as the path traced picture lands in its place.

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

pub mod codec;
pub mod key;
pub mod lru;
pub mod store;
pub mod worker;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

use gpui::{App, Global, RenderImage};

use super::node_previews::drop_images;
use crate::viewport::material::Finish;
use crate::viewport::stage::Place;
use crate::viewport::trace::feed::page_material;

use lru::Lru;
use worker::Out;

/// The windows are drawn again for new pictures no more often than this.
const REFRESH: Duration = Duration::from_millis(30);

/// What a picture is of.
#[derive(Debug, Clone, PartialEq)]
pub enum Subject {
    Material(Arc<Finish>),
    Place(Place),
}

/// A picture's key and what it is of.
pub type Want = (String, Subject);

pub fn of_material(f: Finish) -> Want {
    (key::appearance_key(&page_material(Some(&f))), Subject::Material(Arc::new(f)))
}

pub fn of_place(place: Place) -> Want {
    (key::place_key(&place), Subject::Place(place))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shown<I> {
    Image(I),
    /// The last image of the same material while its new look renders, so a slider drag does not flash the dot.
    Held(I),
    Dot,
}

impl<I> Shown<I> {
    pub fn image(self) -> Option<I> {
        match self {
            Shown::Image(i) | Shown::Held(i) => Some(i),
            Shown::Dot => None,
        }
    }
}

/// A viewport and its document generation, so ids of a document opened later never reuse a held image.
pub type Scope = (u64, u64);

/// Who shows previews, each with its own list of wanted ones. The first is served first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Slot {
    Picker,
    Nodes,
    /// Before the materials, as they stay wanted while its tab shows.
    Environments,
    Tab,
}

pub struct Cache<I> {
    images: Lru<String, I>,
    last: HashMap<u64, (u64, HashMap<String, String>)>,
    sent: Option<Vec<String>>,
    /// The images a better one is still to come for.
    drafts: HashSet<String>,
    /// Who asked for a key that had no image yet. A drag asks for the next look before the last one is drawn, which
    /// is then shown all the same.
    asked: HashMap<String, Vec<(Scope, String)>>,
}

impl<I: Clone> Cache<I> {
    pub fn new(cap: usize) -> Self {
        Self { images: Lru::new(cap), last: HashMap::new(), sent: None, drafts: HashSet::new(), asked: HashMap::new() }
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
        if self.asked.len() > 2 * self.images.cap() {
            self.asked.clear();
        }
        let asking = self.asked.entry(key.to_string()).or_default();
        if !asking.iter().any(|(s, i)| *s == (view, opened) && i == id) {
            asking.push(((view, opened), id.to_string()));
        }
        match held.1.get(id).and_then(|k| self.images.get(k)) {
            Some(image) => Shown::Held(image.clone()),
            None => Shown::Dot,
        }
    }

    /// The keys of `list` still without their final image, first occurrence of each key in order, or None when that is what was sent last.
    /// Only the first `cap` distinct keys are wanted: a longer library would evict what it just rendered and never settle.
    pub fn want<'a>(&mut self, list: impl IntoIterator<Item = &'a Want>) -> Option<Vec<Want>> {
        let mut seen: Vec<String> = Vec::new();
        let mut misses: Vec<Want> = Vec::new();
        for (k, m) in list {
            if seen.contains(k) {
                continue;
            }
            if seen.len() == self.images.cap() {
                break;
            }
            seen.push(k.clone());
            if !self.images.contains(k) || self.drafts.contains(k) {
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

    /// Takes an image in, `draft` when a better one follows, and gives back those nothing shows any more.
    pub fn landed(&mut self, key: String, image: I, draft: bool) -> Vec<I> {
        if draft && self.images.contains(&key) && !self.drafts.contains(&key) {
            return vec![image];
        }
        for ((view, opened), id) in self.asked.remove(&key).unwrap_or_default() {
            if let Some((_, ids)) = self.last.get_mut(&view).filter(|(o, _)| *o == opened) {
                ids.insert(id, key.clone());
            }
        }
        let mut gone: Vec<I> = self.images.remove(&key).into_iter().collect();
        if draft {
            self.drafts.insert(key.clone());
        } else {
            self.drafts.remove(&key);
        }
        gone.extend(self.images.insert(key, image).map(|(old, i)| {
            self.drafts.remove(&old);
            i
        }));
        // A drag leaves a draft behind at every step.
        let shown: HashSet<&String> = self.last.values().flat_map(|(_, ids)| ids.values()).collect();
        let sent = self.sent.as_deref().unwrap_or_default();
        let stale: Vec<String> =
            self.drafts.iter().filter(|k| !shown.contains(k) && !sent.contains(k)).cloned().collect();
        for k in stale {
            self.drafts.remove(&k);
            gone.extend(self.images.remove(&k));
        }
        gone
    }
}

struct Previews {
    cache: RefCell<Cache<Arc<RenderImage>>>,
    wants: RefCell<BTreeMap<Slot, Vec<Want>>>,
    tx: Sender<Vec<Want>>,
    /// Nothing is drawn in realtime on this machine.
    undrawn: Cell<bool>,
}

impl Global for Previews {}

pub fn init(cx: &mut App) {
    if cx.has_global::<Previews>() {
        return;
    }
    let (out, rx) = async_channel::unbounded();
    let tx = worker::spawn(out);
    cx.set_global(Previews {
        cache: RefCell::new(Cache::new(lru::CAP)),
        wants: RefCell::default(),
        tx,
        undrawn: Cell::new(false),
    });
    cx.spawn(async move |cx| {
        while let Ok(out) = rx.recv().await {
            let all: Vec<Out> = std::iter::once(out).chain(std::iter::from_fn(|| rx.try_recv().ok())).collect();
            let _ = cx.update(|cx| {
                let p = cx.global::<Previews>();
                let mut gone = vec![];
                for out in all {
                    match out {
                        Out::Landed { key, frame, draft } => {
                            let image = Arc::new(RenderImage::new(vec![frame]));
                            gone.extend(p.cache.borrow_mut().landed(key, image, draft));
                        }
                        Out::NoStage => p.undrawn.set(true),
                        Out::Dead => {}
                    }
                }
                drop_images(gone, cx);
                cx.refresh_windows();
            });
            cx.background_executor().timer(REFRESH).await;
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

/// Whether nothing is drawn in realtime here, so an environment has no picture of its own light.
pub fn undrawn(cx: &App) -> bool {
    cx.try_global::<Previews>().is_none_or(|p| p.undrawn.get())
}

/// Puts `list` in the place of what `slot` wanted before.
pub fn want(slot: Slot, list: Vec<Want>, cx: &App) {
    let Some(p) = cx.try_global::<Previews>() else { return };
    let mut wants = p.wants.borrow_mut();
    wants.insert(slot, list);
    let Some(misses) = p.cache.borrow_mut().want(wants.values().flatten()) else { return };
    let _ = p.tx.send(misses);
}
