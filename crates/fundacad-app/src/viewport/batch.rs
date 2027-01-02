//! The draws of many bodies kept as render bundles. Recording a draw costs the CPU a check of all it binds, which for
//! thousands of bodies in half a dozen passes is most of a frame, and a view that only turns repeats the same draws.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;

use gpui_wgpu::wgpu;

use super::body_buffers::Piece;

/// Fewer draws than this are recorded straight into the pass.
const FROM: usize = 128;
const IDLE: u32 = 8;

#[derive(Clone)]
pub enum Mesh<'a> {
    Solid { vertices: [&'a Piece; 3], indices: &'a Piece, range: Range<u32> },
    Lines { segments: &'a Piece, count: u32 },
}

/// One draw with the body's uniforms at group 1.
pub struct Item<'a> {
    pub pipeline: &'a wgpu::RenderPipeline,
    pub offset: u32,
    pub mesh: Mesh<'a>,
}

/// What the pass draws into.
#[derive(Clone, Copy)]
pub struct Target<'a> {
    pub colour: &'a [Option<wgpu::TextureFormat>],
    pub depth: wgpu::TextureFormat,
    pub samples: u32,
}

struct Kept {
    key: u64,
    /// None until the same draws came twice, so a list that changes every frame is never bundled.
    bundle: Option<wgpu::RenderBundle>,
    /// Frames since it was drawn last.
    idle: u32,
}

/// The same calls on a pass and on a bundle, which share no trait that lets a pass outlive what it is given.
macro_rules! record {
    ($to:expr, $groups:expr, $body:expr, $items:expr) => {{
        for (at, group) in $groups {
            $to.set_bind_group(*at, *group, &[]);
        }
        let mut last = None;
        // A body's buffers are shared or its own together, so one tells of all.
        let mut bound: Option<&wgpu::Buffer> = None;
        for item in $items {
            if last != Some(item.pipeline) {
                $to.set_pipeline(item.pipeline);
                last = Some(item.pipeline);
            }
            $to.set_bind_group(1, $body, &[item.offset]);
            match &item.mesh {
                Mesh::Solid { vertices, indices, range } => {
                    if bound != Some(&indices.buffer) {
                        for (k, part) in vertices.iter().enumerate() {
                            $to.set_vertex_buffer(k as u32, part.buffer.slice(..));
                        }
                        $to.set_index_buffer(indices.buffer.slice(..), wgpu::IndexFormat::Uint32);
                        bound = Some(&indices.buffer);
                    }
                    let range = range.start + indices.first..range.end + indices.first;
                    $to.draw_indexed(range, vertices[0].first as i32, 0..1);
                }
                Mesh::Lines { segments, count } => {
                    if bound != Some(&segments.buffer) {
                        $to.set_vertex_buffer(0, segments.buffer.slice(..));
                        bound = Some(&segments.buffer);
                    }
                    $to.draw(0..6, segments.first..segments.first + count);
                }
            }
        }
    }};
}

#[derive(Default)]
pub struct Batches {
    #[cfg(test)]
    pub draws: std::cell::Cell<usize>,
    kept: RefCell<HashMap<&'static str, Kept>>,
    /// Counts the changes of the bodies' buffers, which the draws are told apart by.
    epoch: u64,
}

impl Batches {
    /// The bodies' buffers changed, so nothing kept may be drawn, nor hold on to the old ones.
    pub fn renew(&mut self) {
        self.epoch += 1;
        self.kept.get_mut().clear();
    }

    #[cfg(test)]
    pub fn bundles(&self) -> usize {
        self.kept.borrow().values().filter(|k| k.bundle.is_some()).count()
    }

    /// Starts a frame. A pass no longer drawn soon lets go of what its bundle binds.
    pub fn begin_frame(&mut self) {
        #[cfg(test)]
        self.draws.set(0);
        self.kept.get_mut().retain(|_, k| {
            k.idle += 1;
            k.idle < IDLE
        });
    }

    /// Draws `items` with `body` at group 1 and `groups` beside it. The pass is left with none of its state promised.
    pub fn draw(
        &self,
        device: &wgpu::Device,
        pass: &mut wgpu::RenderPass<'_>,
        name: &'static str,
        target: Target<'_>,
        groups: &[(u32, &wgpu::BindGroup)],
        body: &wgpu::BindGroup,
        items: &[Item<'_>],
    ) {
        #[cfg(test)]
        self.draws.set(self.draws.get() + items.len());
        if items.len() < FROM {
            return record!(pass, groups, body, items);
        }
        let key = self.key(target, groups, body, items);
        let mut kept = self.kept.borrow_mut();
        let known = match kept.get_mut(name) {
            Some(k) if k.key == key => {
                k.idle = 0;
                k
            }
            _ => {
                kept.insert(name, Kept { key, bundle: None, idle: 0 });
                return record!(pass, groups, body, items);
            }
        };
        let bundle = known.bundle.get_or_insert_with(|| {
            let mut e = device.create_render_bundle_encoder(&wgpu::RenderBundleEncoderDescriptor {
                label: Some(name),
                color_formats: target.colour,
                depth_stencil: Some(wgpu::RenderBundleDepthStencil {
                    format: target.depth,
                    depth_read_only: false,
                    stencil_read_only: false,
                }),
                sample_count: target.samples,
                multiview: None,
            });
            record!(e, groups, body, items);
            e.finish(&wgpu::RenderBundleDescriptor { label: Some(name) })
        });
        pass.execute_bundles([&*bundle]);
    }

    fn key(
        &self,
        target: Target<'_>,
        groups: &[(u32, &wgpu::BindGroup)],
        body: &wgpu::BindGroup,
        items: &[Item<'_>],
    ) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        (self.epoch, target.colour, target.depth, target.samples, groups, body, items.len()).hash(&mut h);
        // Thousands of items a pass, so they fold into one number ahead of the slower hasher.
        let mut fold = 0u64;
        let mut add = |v: u64| fold = (fold.rotate_left(5) ^ v).wrapping_mul(0x517c_c1b7_2722_0a95);
        let mut last = None;
        for item in items {
            if last != Some(item.pipeline) {
                item.pipeline.hash(&mut h);
                last = Some(item.pipeline);
                add(1);
            }
            add(u64::from(item.offset));
            match &item.mesh {
                Mesh::Solid { range, .. } => add(u64::from(range.start) << 32 | u64::from(range.end)),
                Mesh::Lines { count, .. } => add(!u64::from(*count)),
            }
        }
        h.write_u64(fold);
        h.finish()
    }
}
