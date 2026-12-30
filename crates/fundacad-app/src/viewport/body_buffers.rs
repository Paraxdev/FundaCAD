//! The buffers a body's mesh lies in. The bodies of a large document share them, so drawing one after the other binds
//! nothing anew, which is most of what a draw costs the CPU.

use gpui_wgpu::wgpu;

use super::scene::Vertex;
use super::wire::Segment;

/// Scenes of fewer bodies keep each in buffers of its own, freed with it.
const SHARED_FROM: usize = 128;
const VERTICES: usize = 1 << 16;
const INDICES: usize = 1 << 18;
const SEGMENTS: usize = 1 << 15;

/// One body's piece of a buffer.
pub struct Piece {
    pub buffer: wgpu::Buffer,
    /// Where the piece starts, in bytes and in elements.
    pub at: u64,
    pub first: u32,
    size: u64,
}

impl Piece {
    pub fn whole(buffer: wgpu::Buffer) -> Self {
        Self { size: buffer.size(), buffer, at: 0, first: 0 }
    }

    pub fn slice(&self) -> wgpu::BufferSlice<'_> {
        self.buffer.slice(self.at..self.at + self.size)
    }
}

pub struct Pieces {
    pub vertices: Piece,
    pub mask: Piece,
    pub selected: Piece,
    pub indices: Piece,
    pub edges: Piece,
}

/// Bytes a vertex takes in the mesh, the stretch mask and the selection, an index and a segment.
const STRIDES: [usize; 5] = [std::mem::size_of::<Vertex>(), 4, 8, 4, std::mem::size_of::<Segment>()];
const LABELS: [&str; 5] = ["body vertices", "body mask", "body selection", "body indices", "body edges"];

fn usage(kind: usize) -> wgpu::BufferUsages {
    let of = if kind == 3 { wgpu::BufferUsages::INDEX } else { wgpu::BufferUsages::VERTEX };
    of | wgpu::BufferUsages::COPY_DST
}

struct Room {
    buffers: [wgpu::Buffer; 5],
    /// Vertices, indices and segments taken.
    used: [usize; 3],
}

/// The buffers new bodies go into next. A body holds on to what it lies in, so buffers whose bodies are all gone go too.
#[derive(Default)]
pub struct Rooms {
    open: Option<Room>,
}

impl Rooms {
    pub fn place(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bodies: usize,
        (vertices, indices, segments): (&[Vertex], &[u32], &[Segment]),
    ) -> Pieces {
        let need = [vertices.len(), indices.len(), segments.len()];
        let most = [VERTICES, INDICES, SEGMENTS];
        let small = need[0] * need[1] > 0 && need.iter().zip(most).all(|(n, most)| n * 8 <= most);
        // GL without base vertices cannot draw from the middle of a buffer.
        if bodies < SHARED_FROM || !small || device.adapter_info().backend == wgpu::Backend::Gl {
            return own(device, (vertices, indices, segments));
        }
        let fits = |r: &Room| r.used.iter().zip(need).zip(most).all(|((used, n), most)| used + n <= most);
        if !self.open.as_ref().is_some_and(fits) {
            let sizes = [VERTICES, VERTICES, VERTICES, INDICES, SEGMENTS];
            let buffers = std::array::from_fn(|k| buffer(device, k, sizes[k]));
            self.open = Some(Room { buffers, used: [0; 3] });
        }
        let room = self.open.as_mut().expect("just opened");
        let [v, i, s] = room.used;
        for (k, first, bytes) in [
            (0, v, bytemuck::cast_slice::<_, u8>(vertices)),
            (3, i, bytemuck::cast_slice(indices)),
            (4, s, bytemuck::cast_slice(segments)),
        ] {
            queue.write_buffer(&room.buffers[k], (first * STRIDES[k]) as u64, bytes);
        }
        room.used = [v + need[0], i + need[1], s + need[2]];
        let part = |k: usize, first: usize, n: usize| Piece {
            buffer: room.buffers[k].clone(),
            at: (first * STRIDES[k]) as u64,
            first: first as u32,
            size: (n * STRIDES[k]) as u64,
        };
        Pieces {
            vertices: part(0, v, need[0]),
            mask: part(1, v, need[0]),
            selected: part(2, v, need[0]),
            indices: part(3, i, need[1]),
            edges: part(4, s, need[2]),
        }
    }
}

/// wgpu hands out new buffers zeroed, so the mask and the selection need no zeros from here.
fn buffer(device: &wgpu::Device, kind: usize, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(LABELS[kind]),
        size: (count * STRIDES[kind]) as u64,
        usage: usage(kind),
        mapped_at_creation: false,
    })
}

fn own(device: &wgpu::Device, (vertices, indices, segments): (&[Vertex], &[u32], &[Segment])) -> Pieces {
    let init = |kind: usize, contents: &[u8]| {
        let desc = wgpu::util::BufferInitDescriptor { label: Some(LABELS[kind]), contents, usage: usage(kind) };
        Piece::whole(wgpu::util::DeviceExt::create_buffer_init(device, &desc))
    };
    let none = [Segment::default()];
    let segments = if segments.is_empty() { &none[..] } else { segments };
    Pieces {
        vertices: init(0, bytemuck::cast_slice(vertices)),
        mask: Piece::whole(buffer(device, 1, vertices.len().max(1))),
        selected: Piece::whole(buffer(device, 2, vertices.len().max(1))),
        indices: init(3, bytemuck::cast_slice(indices)),
        edges: init(4, bytemuck::cast_slice(segments)),
    }
}
