//! The edges of the bodies whose material wears, in one texture graph.wgsl's graph_wear reads in the Realtime view.
//! A texture and not a storage buffer, which OpenGL devices here have none of.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use gpui_wgpu::wgpu;

use fundacad_tracer::wear;

use super::scene::Body;

#[cfg(test)]
#[path = "edge_rows_tests.rs"]
mod tests;

/// Rows of the texture per line, studio.wgsl's graph_edge.
const WIDE: u32 = 2048;
/// Triangles a frame may read edges from itself, a few ms; a larger body is read on a thread.
const AT_ONCE: usize = 20_000;

type Rows = Arc<Vec<[f32; 4]>>;
/// A body and how far its materials look for outer and inner edges.
pub type Wearing = (Arc<Body>, [f32; 2]);

struct Held {
    source: Arc<Body>,
    rows: Rows,
    /// How many of the rows are the trees, the cells follow them.
    tree: usize,
    /// The reaches the rows hold cells for, 0 for none yet.
    cells: [f32; 2],
}

impl Held {
    /// The trees without the cells.
    fn bare(&self) -> Vec<[f32; 4]> {
        let mut rows = self.rows[..self.tree].to_vec();
        rows[1..3].fill([0.0; 4]);
        rows
    }
}

/// What a thread works out of a body, the cells for the reaches `cells` or the edges at 0. It stops when this goes.
struct Asked {
    source: Arc<Body>,
    cells: [f32; 2],
    stop: Arc<AtomicBool>,
}

impl Drop for Asked {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub struct EdgeRows {
    held: HashMap<String, Held>,
    asked: HashMap<String, Asked>,
    /// They change the speed and not the look.
    cells: HashMap<String, Asked>,
    /// Tests have the cells at once.
    #[cfg(test)]
    pub cells_now: bool,
    bases: HashMap<String, u32>,
    view: wgpu::TextureView,
    /// Counts the textures, so a frame that blends over the last ones starts again.
    pub revision: u32,
    done: (Sender<Held>, Receiver<Held>),
}

#[cfg(test)]
thread_local!(static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

fn read(source: Arc<Body>) -> Held {
    #[cfg(test)]
    READS.set(READS.get() + 1);
    let rows = Arc::new(wear::field(&super::trace::feed::mesh_of(&source, &[])));
    Held { source, tree: rows.len(), rows, cells: [0.0; 2] }
}

/// `held` with cells for the reaches `cells`, None when stopped.
fn celled(held: &Held, cells: [f32; 2], stop: &AtomicBool) -> Option<Held> {
    let mut rows = held.bare();
    wear::cells::add(&mut rows, &super::trace::feed::mesh_of(&held.source, &[]), cells, stop);
    let done = !stop.load(Ordering::Relaxed);
    done.then(|| Held { source: held.source.clone(), rows: Arc::new(rows), tree: held.tree, cells })
}

/// The rows one after the other and where each body's start. Past `most` rows the cells stay out, and with the trees
/// alone still past it there are none.
fn packed<'a>(
    held: impl Iterator<Item = (&'a String, &'a Held)>,
    most: usize,
) -> (Vec<[f32; 4]>, HashMap<String, u32>) {
    let mut all: Vec<_> = held.collect();
    all.sort_by_key(|(id, _)| *id);
    let (mut rows, mut bases) = (vec![], HashMap::new());
    let trees = all.iter().map(|(_, h)| h.tree).sum::<usize>();
    if trees > most {
        log::warn!("wear: {trees} edge rows are more than the {most} the device holds");
        return (rows, bases);
    }
    let whole = all.iter().map(|(_, h)| h.rows.len()).sum::<usize>() <= most;
    for (id, h) in all {
        bases.insert(id.clone(), rows.len() as u32);
        if whole {
            rows.extend_from_slice(&h.rows);
        } else {
            rows.extend(h.bare());
        }
    }
    (rows, bases)
}

fn texture(device: &wgpu::Device, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("viewport body edges"),
        size: wgpu::Extent3d { width: WIDE, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

impl EdgeRows {
    pub fn new(device: &wgpu::Device) -> Self {
        EdgeRows {
            held: HashMap::new(),
            asked: HashMap::new(),
            cells: HashMap::new(),
            #[cfg(test)]
            cells_now: false,
            bases: HashMap::new(),
            view: texture(device, 1).create_view(&Default::default()),
            revision: 0,
            done: channel(),
        }
    }

    pub fn entry() -> wgpu::BindGroupLayoutEntry {
        wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }
    }

    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// Where `body`'s rows start, None until they are read. While a rebuilt body is read again its old edges stay.
    pub fn base(&self, body: &Body) -> Option<u32> {
        self.bases.get(&body.id).copied()
    }

    /// A thread still reads a body's edges.
    pub fn pending(&self) -> bool {
        !self.asked.is_empty()
    }

    /// Holds the edges of `wearing` and no other body, all of them read before it returns when `now`. True when the
    /// texture is another one.
    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, wearing: &[Wearing], now: bool) -> bool {
        if !self.gather(wearing, now) {
            return false;
        }
        let most = (device.limits().max_texture_dimension_2d * WIDE) as usize;
        let (mut rows, bases) = packed(self.held.iter(), most);
        self.bases = bases;
        let height = (rows.len() as u32).div_ceil(WIDE).max(1);
        rows.resize((WIDE * height) as usize, [0.0; 4]);
        let t = texture(device, height);
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(WIDE * 16), rows_per_image: None };
        queue.write_texture(t.as_image_copy(), bytemuck::cast_slice(&rows), layout, t.size());
        self.view = t.create_view(&Default::default());
        self.revision += 1;
        true
    }

    fn gather(&mut self, wearing: &[Wearing], now: bool) -> bool {
        let count = self.held.len();
        let worn = |id: &String| wearing.iter().any(|(b, _)| b.id == *id);
        self.held.retain(|id, _| worn(id));
        self.asked.retain(|id, _| worn(id));
        self.cells.retain(|_, a| wearing.iter().any(|(b, _)| Arc::ptr_eq(b, &a.source)));
        let mut changed = self.held.len() != count;
        while let Ok(h) = self.done.1.try_recv() {
            if h.cells != [0.0; 2] {
                let asked = self.cells.get(&h.source.id);
                if asked.is_some_and(|a| Arc::ptr_eq(&a.source, &h.source) && a.cells == h.cells) {
                    self.cells.remove(&h.source.id);
                    self.held.insert(h.source.id.clone(), h);
                    changed = true;
                }
            } else if self.asked.get(&h.source.id).is_some_and(|a| Arc::ptr_eq(&a.source, &h.source)) {
                self.asked.remove(&h.source.id);
                self.held.insert(h.source.id.clone(), h);
                changed = true;
            }
        }
        for (b, _) in wearing {
            if self.held.get(&b.id).is_some_and(|h| Arc::ptr_eq(&h.source, b)) {
                continue;
            }
            if now || b.indices.len() / 3 <= AT_ONCE {
                self.asked.remove(&b.id);
                self.held.insert(b.id.clone(), read(b.clone()));
                changed = true;
            } else if !self.asked.get(&b.id).is_some_and(|a| Arc::ptr_eq(&a.source, b)) {
                let stop = Arc::new(AtomicBool::new(false));
                self.asked.insert(b.id.clone(), Asked { source: b.clone(), cells: [0.0; 2], stop: stop.clone() });
                let (b, tx) = (b.clone(), self.done.0.clone());
                std::thread::spawn(move || {
                    let Some(_turn) = wear::cells::turn(&stop) else { return };
                    let _ = tx.send(read(b));
                });
            }
        }
        changed | self.ask_cells(wearing, now)
    }

    /// Has the cells of each body read by now worked out beside the frame. One picture is drawn without them.
    fn ask_cells(&mut self, wearing: &[Wearing], now: bool) -> bool {
        #[cfg(test)]
        let at_once = self.cells_now;
        #[cfg(not(test))]
        let at_once = false;
        if now && !at_once {
            return false;
        }
        let mut changed = false;
        for (b, reach) in wearing {
            let Some(h) = self.held.get(&b.id).filter(|h| Arc::ptr_eq(&h.source, b)) else { continue };
            let want = wear::cells::wanted(*reach);
            let holds = |r: [f32; 2]| (0..2).all(|k| r[k] >= want[k] && r[k] <= 4.0 * want[k]);
            if want == [0.0; 2] || holds(h.cells) {
                self.cells.remove(&b.id);
                continue;
            }
            if self.cells.get(&b.id).is_some_and(|a| Arc::ptr_eq(&a.source, b) && holds(a.cells)) {
                continue;
            }
            let from = Held { source: b.clone(), rows: h.rows.clone(), ..*h };
            let stop = Arc::new(AtomicBool::new(false));
            if at_once {
                self.held.extend(celled(&from, want, &stop).map(|h| (b.id.clone(), h)));
                changed = true;
            } else {
                self.cells.insert(b.id.clone(), Asked { source: b.clone(), cells: want, stop: stop.clone() });
                let tx = self.done.0.clone();
                std::thread::spawn(move || {
                    if let Some(h) = celled(&from, want, &stop) {
                        let _ = tx.send(h);
                    }
                });
            }
        }
        changed
    }
}
