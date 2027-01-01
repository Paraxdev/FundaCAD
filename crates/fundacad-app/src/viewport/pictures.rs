//! The pictures the Picture node names, kept in the blob store by hash: each is decoded once off the UI thread and
//! packed for the GPU with the others in use. A program names a picture only once it is ready, so what the renderers
//! hold follows from the programs, and [`revision`] moves when one lands.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use fundacad_tracer::pictures::{pack, Atlas, Level, Picture};
use gpui::{AppContext as _, Context};
use serde_json::Value;

use super::shader_program;
use super::Viewport;
use crate::refimage::{self, decode, Refusal};

#[cfg(test)]
#[path = "pictures_tests.rs"]
mod tests;

/// What a picture's pixels hold: a color, averaged in linear light, or plain numbers such as a normal map's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    Color,
    Data,
}

/// How a picture stands, for the node that shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Ready {
        /// The file's size in pixels.
        size: [u32; 2],
        /// It is drawn smaller than that, to fit the graphics memory set aside for pictures.
        smaller: bool,
    },
    /// The document names it but its file is not in the store.
    Missing,
    Broken,
}

enum Load {
    Asked,
    Loading,
    Ready(Arc<Picture>, [u32; 2]),
    Missing,
    Broken,
}

struct Slot {
    hash: String,
    how: Use,
    load: Load,
}

/// The atlas kept from the last asks, one for the studio view, the tracer, the node previews and the material
/// swatches each.
const KEPT: usize = 4;

#[derive(Default)]
struct Book {
    /// A picture's number is its place here from 1.
    slots: Vec<Slot>,
    revision: u64,
    packed: Vec<(Vec<u32>, Arc<Atlas>)>,
}

impl Book {
    /// The picture's place, asked for when it has none yet.
    fn slot(&mut self, hash: &str, how: Use) -> usize {
        self.slots.iter().position(|s| s.hash == hash && s.how == how).unwrap_or_else(|| {
            self.slots.push(Slot { hash: hash.into(), how, load: Load::Asked });
            self.slots.len() - 1
        })
    }
}

static BOOK: Mutex<Book> = Mutex::new(Book { slots: vec![], revision: 0, packed: vec![] });

fn book() -> MutexGuard<'static, Book> {
    BOOK.lock().unwrap_or_else(|p| p.into_inner())
}

/// Moves each time a picture lands or turns out missing.
pub fn revision() -> u64 {
    book().revision
}

/// The number a program names the picture by, 0 until it is ready. The first ask has it loaded.
pub fn number(hash: &str, how: Use) -> u32 {
    if !refimage::is_hash(hash) {
        return 0;
    }
    let mut b = book();
    let i = b.slot(hash, how);
    match b.slots[i].load {
        Load::Ready(..) => i as u32 + 1,
        _ => 0,
    }
}

/// The hashes of the pictures with these numbers, which say what a program draws in any session.
pub fn hashes(numbers: &[u32]) -> Vec<String> {
    let b = book();
    numbers.iter().filter_map(|n| Some(b.slots.get((*n as usize).checked_sub(1)?)?.hash.clone())).collect()
}

/// How the picture stands. The first ask has it loaded, so a node wired to nothing tells of a missing file too.
pub fn status(hash: &str, how: Use) -> Status {
    if !refimage::is_hash(hash) {
        return Status::Broken;
    }
    let mut b = book();
    let i = b.slot(hash, how);
    match &b.slots[i].load {
        Load::Asked | Load::Loading => Status::Loading,
        Load::Missing => Status::Missing,
        Load::Broken => Status::Broken,
        Load::Ready(p, size) => {
            let cut = p.levels[0].width < size[0] || p.levels[0].height < size[1];
            let smaller = cut || b.packed.iter().any(|(_, a)| a.shrunk.contains(&(i as u32 + 1)));
            Status::Ready { size: *size, smaller }
        }
    }
}

/// The pictures these programs name, packed. The same set gives the same atlas.
pub fn atlas<'a>(programs: impl Iterator<Item = &'a [[f32; 4]]>) -> Arc<Atlas> {
    let ids: BTreeSet<u32> = programs.flat_map(shader_program::pictures_in).collect();
    if ids.is_empty() {
        return Arc::default();
    }
    let ids: Vec<u32> = ids.into_iter().collect();
    let mut b = book();
    if let Some(i) = b.packed.iter().position(|(k, _)| *k == ids) {
        let hit = b.packed.remove(i);
        b.packed.push(hit);
    } else {
        let held: Vec<(u32, Arc<Picture>)> = ids
            .iter()
            .filter_map(|id| match &b.slots.get(*id as usize - 1)?.load {
                Load::Ready(p, _) => Some((*id, p.clone())),
                _ => None,
            })
            .collect();
        b.packed.push((ids, Arc::new(pack(&held))));
        if b.packed.len() > KEPT {
            b.packed.remove(0);
        }
    }
    b.packed.last().map(|p| p.1.clone()).unwrap_or_default()
}

fn half(l: &Level) -> Level {
    let (w, h) = (l.width as usize, l.height as usize);
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut data = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            for c in 0..4 {
                let at = |sx: usize, sy: usize| u32::from(l.data[(sy.min(h - 1) * w + sx.min(w - 1)) * 4 + c]);
                let (x, y) = (2 * x, 2 * y);
                data.push(((at(x, y) + at(x + 1, y) + at(x, y + 1) + at(x + 1, y + 1) + 2) / 4) as u8);
            }
        }
    }
    Level { width: nw as u32, height: nh as u32, data }
}

/// The file's pixels with their smaller copies, and its size before it was cut to the largest texture.
fn decoded(bytes: &[u8], how: Use) -> Result<(Picture, [u32; 2]), Refusal> {
    let size = decode::size(bytes)?;
    let mut base = decode::pixels(bytes)?;
    let mips = std::mem::take(&mut base.mips);
    let level = |r: decode::Rgba| Level { width: r.width, height: r.height, data: r.data };
    let mut levels = vec![level(base)];
    match how {
        Use::Color => levels.extend(mips.into_iter().map(level)),
        Use::Data => {
            while let Some(next) = levels.last().filter(|l| l.width > 1 || l.height > 1).map(half) {
                levels.push(next);
            }
        }
    }
    Ok((Picture { levels }, size))
}

fn load(path: &Path, how: Use) -> Load {
    match std::fs::read(path) {
        Err(_) => Load::Missing,
        Ok(bytes) => decoded(&bytes, how).map_or(Load::Broken, |(p, size)| Load::Ready(Arc::new(p), size)),
    }
}

fn land(hash: &str, how: Use, load: Load) {
    let mut b = book();
    if let Some(s) = b.slots.iter_mut().find(|s| s.hash == hash && s.how == how) {
        s.load = load;
        b.revision += 1;
    }
}

/// The pictures asked for and not loaded yet. A missing one is looked for again when `again`, as another document's
/// store may hold it.
fn asked(again: bool) -> Vec<(String, Use)> {
    let mut out = vec![];
    for s in &mut book().slots {
        if matches!(s.load, Load::Asked) || again && matches!(s.load, Load::Missing) {
            s.load = Load::Loading;
            out.push((s.hash.clone(), s.how));
        }
    }
    out
}

/// A file put in the blob store.
#[derive(Debug)]
pub struct Stored {
    pub hash: String,
    /// It is past the largest texture and so drawn smaller.
    pub smaller: bool,
}

/// Reads and checks a file the user picked and puts it in the blob store.
pub fn store(path: &Path, blob_dir: &Path) -> Result<Stored, Refusal> {
    use std::io::Read as _;
    let file = std::fs::File::open(path).map_err(|_| Refusal::Unreadable)?;
    let mut bytes = Vec::new();
    file.take(refimage::MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|_| Refusal::Unreadable)?;
    refimage::sniff(&bytes).ok_or(Refusal::Type)?;
    if bytes.len() as u64 > refimage::MAX_BYTES {
        return Err(Refusal::TooLarge);
    }
    let [w, h] = decode::size(&bytes)?;
    let bytes = decode::turned(&bytes)?.unwrap_or(bytes);
    let hash = refimage::store_blob(blob_dir, &bytes)?;
    look_again();
    Ok(Stored { hash, smaller: decode::fit(w, h) != (w, h) })
}

/// Every picture the graphs of `materials` name.
pub fn named<'a>(materials: impl Iterator<Item = &'a Value>) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut next: Vec<&Value> = materials.collect();
    while let Some(m) = next.pop() {
        let nodes = m.get(super::shader_graph::GRAPH_KEY).and_then(|g| g.get("nodes")).and_then(Value::as_array);
        for n in nodes.into_iter().flatten() {
            if n["type"] == "picture" {
                out.extend(n["params"]["image"].as_str().filter(|h| refimage::is_hash(h)).map(str::to_string));
            } else if n["type"] == super::shader_graph::LIBRARY {
                // A deleted material's last look is kept in the node.
                next.extend(n["params"].get("last"));
            }
        }
    }
    out
}

const FILES: &str = "pictures";

/// The library file `text` with the files of the pictures its materials name, so it is whole on another computer.
/// A picture not in the store is left out.
pub fn with_files(text: String, blob_dir: &Path) -> String {
    let Ok(mut file) = serde_json::from_str::<Value>(&text) else { return text };
    let names = named(file["materials"].as_array().into_iter().flatten());
    let read = |hash: String| {
        let bytes = std::fs::read(refimage::blob_path(blob_dir, &hash)).ok()?;
        Some((hash, Value::from(STANDARD.encode(bytes))))
    };
    let files: serde_json::Map<String, Value> = names.into_iter().filter_map(read).collect();
    if files.is_empty() {
        return text;
    }
    file[FILES] = Value::Object(files);
    serde_json::to_string_pretty(&file).unwrap_or(text)
}

/// Puts the pictures a library file carries in the blob store. One that is no picture or not what its name says is
/// left out, so its node says it is missing.
pub fn take_files(text: &str, blob_dir: &Path) {
    let Ok(file) = serde_json::from_str::<Value>(text) else { return };
    for (hash, data) in file.get(FILES).and_then(Value::as_object).into_iter().flatten() {
        let Some(bytes) = data.as_str().and_then(|d| STANDARD.decode(d).ok()) else { continue };
        let whole = bytes.len() as u64 <= refimage::MAX_BYTES && refimage::sniff(&bytes).is_some();
        if whole && fundacad_format::container::hash_bytes(&bytes) == *hash {
            if let Err(e) = refimage::store_blob(blob_dir, &bytes) {
                log::warn!("picture {hash} of a material library was not kept: {e:?}");
            }
        }
    }
    look_again();
}

/// Has each picture found missing looked for once more, as its file may have come since.
fn look_again() {
    for s in book().slots.iter_mut().filter(|s| matches!(s.load, Load::Missing)) {
        s.load = Load::Asked;
    }
}

/// Held by a test that loads pictures, since the book is shared and another test's store has none of its files.
#[cfg(test)]
pub static TURN: Mutex<()> = Mutex::new(());

/// Gives two pictures each other's number, as another order of loading in a later session would.
#[cfg(test)]
pub fn swap_numbers(a: &str, b: &str) {
    let mut held = book();
    let at = [a, b].map(|h| held.slots.iter().position(|s| s.hash == h).unwrap());
    held.slots.swap(at[0], at[1]);
    held.packed.clear();
}

/// Loads what is asked for from `dir` on this thread, for tests and still pictures.
#[cfg(any(test, feature = "shot"))]
pub fn load_now(dir: &Path) {
    for (hash, how) in asked(true) {
        land(&hash, how, load(&refimage::blob_path(dir, &hash), how));
    }
}

impl Viewport {
    /// Starts decoding each picture a material asked for, off the UI thread.
    pub(super) fn picture_load(&mut self, cx: &mut Context<Self>) {
        #[cfg(test)]
        let Ok(_turn) = TURN.try_lock() else {
            return;
        };
        let Some(dir) = self.blob_dir().map(PathBuf::from) else { return };
        let again = self.pictures_from.as_ref() != Some(&dir);
        if again {
            self.pictures_from = Some(dir.clone());
        }
        for (hash, how) in asked(again) {
            let path = refimage::blob_path(&dir, &hash);
            cx.spawn(async move |this, cx| {
                let loaded = cx.background_spawn(async move { load(&path, how) }).await;
                land(&hash, how, loaded);
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
    }
}
