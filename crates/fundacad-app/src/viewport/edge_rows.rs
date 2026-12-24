//! The edges of the bodies whose material wears, in one texture graph.wgsl's graph_wear reads in the Realtime view.
//! A texture and not a storage buffer, which OpenGL devices here have none of.

use std::collections::HashMap;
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
    /// The reaches the rows hold cells for, 0 for none yet.
    cells: [f32; 2],
}

pub struct EdgeRows {
    held: HashMap<String, Held>,
    asked: HashMap<String, Arc<Body>>,
    /// The cells a thread works out or gave, which change the speed and not the look.
    cells: HashMap<String, Wearing>,
    /// Tests have the cells at once.
    #[cfg(test)]
    pub cells_now: bool,
    bases: HashMap<String, u32>,
    view: wgpu::TextureView,
    /// Counts the textures, so a frame that blends over the last ones starts again.
    pub revision: u32,
    done: (Sender<Held>, Receiver<Held>),
}

fn read(source: Arc<Body>) -> Held {
    let rows = Arc::new(wear::field(&super::trace::feed::mesh_of(&source, &[])));
    Held { source, rows, cells: [0.0; 2] }
}

fn celled((source, cells): Wearing, rows: &Rows) -> Held {
    let mut rows = rows.to_vec();
    wear::cells::add(&mut rows, &super::trace::feed::mesh_of(&source, &[]), cells);
    Held { source, rows: Arc::new(rows), cells }
}

/// The rows one after the other and where each body's start.
fn packed<'a>(held: impl Iterator<Item = (&'a String, &'a Held)>) -> (Vec<[f32; 4]>, HashMap<String, u32>) {
    let mut all: Vec<_> = held.collect();
    all.sort_by_key(|(id, _)| *id);
    let (mut rows, mut bases) = (vec![], HashMap::new());
    for (id, h) in all {
        bases.insert(id.clone(), rows.len() as u32);
        rows.extend_from_slice(&h.rows);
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
        let (mut rows, bases) = packed(self.held.iter());
        self.bases = bases;
        let most = (device.limits().max_texture_dimension_2d * WIDE) as usize;
        if rows.len() > most {
            log::warn!("wear: {} edge rows are more than the {most} the device holds", rows.len());
            self.bases.clear();
            rows.clear();
        }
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
        self.cells.retain(|id, _| worn(id));
        let mut changed = self.held.len() != count;
        while let Ok(h) = self.done.1.try_recv() {
            if h.cells != [0.0; 2] {
                let asked = self.cells.get(&h.source.id);
                let old = self.held.get(&h.source.id).is_some_and(|o| Arc::ptr_eq(&o.source, &h.source));
                if old && asked.is_some_and(|(b, r)| Arc::ptr_eq(b, &h.source) && *r == h.cells) {
                    self.held.insert(h.source.id.clone(), h);
                    changed = true;
                }
            } else if self.asked.get(&h.source.id).is_some_and(|b| Arc::ptr_eq(b, &h.source)) {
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
            } else if !self.asked.get(&b.id).is_some_and(|a| Arc::ptr_eq(a, b)) {
                self.asked.insert(b.id.clone(), b.clone());
                let (b, tx) = (b.clone(), self.done.0.clone());
                std::thread::spawn(move || {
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
            let holds =
                |(o, r): &Wearing| Arc::ptr_eq(o, b) && (0..2).all(|k| r[k] >= want[k] && r[k] <= 4.0 * want[k]);
            if want == [0.0; 2] || self.cells.get(&b.id).is_some_and(holds) {
                continue;
            }
            let (one, rows) = ((b.clone(), want), h.rows.clone());
            self.cells.insert(b.id.clone(), one.clone());
            let tree = if h.cells == [0.0; 2] { rows } else { read(b.clone()).rows };
            if at_once {
                self.held.insert(b.id.clone(), celled(one, &tree));
                changed = true;
            } else {
                let tx = self.done.0.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(celled(one, &tree));
                });
            }
        }
        changed
    }
}
