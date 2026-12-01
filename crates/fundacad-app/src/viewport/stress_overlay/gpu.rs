//! The stress overlay's surface, uploaded once per mesh and bent in the vertex shader, so a swing costs one uniform
//! write a frame.

use std::sync::Arc;

use gpui_wgpu::wgpu;
use wgpu::util::DeviceExt;

use fundacad_client::Body;
use glam::Vec3;
use serde_json::Value;

use super::{StressDraw, StressMesh};
use crate::viewport::look::linear;
use crate::viewport::renderer::body_cap;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct StressVertex {
    position: [f32; 3],
    displacement: [f32; 3],
    color: [f32; 3],
}

struct Uploaded {
    mesh: Arc<StressMesh>,
    /// The box of the positions and the box of the displacements, which bound the bent surface at any scale.
    spans: [(Vec3, Vec3); 2],
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

pub struct StressGpu {
    pipeline: wgpu::RenderPipeline,
    /// Blended over what is behind it with no depth written, while the bodies show see-through.
    see_through: wgpu::RenderPipeline,
    count: wgpu::RenderPipeline,
    cap_pipeline: wgpu::RenderPipeline,
    opacity: f32,
    cap: [f32; 4],
    scale: wgpu::Buffer,
    group: wgpu::BindGroup,
    uploaded: Option<Uploaded>,
}

impl StressGpu {
    pub fn new(
        device: &wgpu::Device,
        uniforms: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        depth: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("stress"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../stress.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("stress"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let scale = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stress scale"),
            size: 48,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("stress"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: scale.as_entire_binding() }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("stress"),
            bind_group_layouts: &[Some(uniforms), Some(&layout)],
            immediate_size: 0,
        });
        let depth_state = |write, compare, stencil| wgpu::DepthStencilState {
            format: depth,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil,
            bias: Default::default(),
        };
        // renderer.rs's parity count and cap, the cap clearing the bit it reads.
        let parity = |compare, op| {
            let face = wgpu::StencilFaceState {
                compare,
                fail_op: wgpu::StencilOperation::Keep,
                depth_fail_op: op,
                pass_op: op,
            };
            wgpu::StencilState { front: face, back: face, read_mask: 1, write_mask: 1 }
        };
        let vertex_layout = [Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<StressVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3],
        })];
        let make = |vs: &str,
                    fs: &str,
                    buffers: &[Option<wgpu::VertexBufferLayout>],
                    depth_stencil: wgpu::DepthStencilState,
                    write_mask: wgpu::ColorWrites,
                    blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("stress"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(depth_stencil),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let less = wgpu::CompareFunction::Less;
        let all = wgpu::ColorWrites::ALL;
        let pipeline = make("vs", "fs", &vertex_layout, depth_state(true, less, Default::default()), all, None);
        let see_through = make(
            "vs",
            "fs",
            &vertex_layout,
            depth_state(false, less, Default::default()),
            all,
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );
        let count = make(
            "vs",
            "fs_count",
            &vertex_layout,
            depth_state(
                false,
                wgpu::CompareFunction::Always,
                parity(wgpu::CompareFunction::Always, wgpu::StencilOperation::Invert),
            ),
            wgpu::ColorWrites::empty(),
            None,
        );
        let cap_pipeline = make(
            "vs_cap",
            "fs_cap",
            &[],
            depth_state(true, less, parity(wgpu::CompareFunction::Equal, wgpu::StencilOperation::Zero)),
            all,
            None,
        );
        Self { pipeline, see_through, count, cap_pipeline, opacity: 1., cap: [0.; 4], scale, group, uploaded: None }
    }

    /// Uploads a mesh not seen before and writes the frame's scale, `opacity` and the cap on the section plane `clip`.
    /// False when there is nothing to draw.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        draw: Option<&StressDraw>,
        opacity: f32,
        clip: Option<[f32; 4]>,
    ) -> bool {
        let Some(draw) = draw else {
            self.uploaded = None;
            return false;
        };
        if !self.uploaded.as_ref().is_some_and(|u| Arc::ptr_eq(&u.mesh, &draw.mesh)) {
            let m = &draw.mesh;
            let vertices: Vec<StressVertex> = (0..m.positions.len())
                .map(|i| StressVertex { position: m.positions[i], displacement: m.displacement[i], color: m.colors[i] })
                .collect();
            let buffer = |label, contents: &[u8], usage| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage })
            };
            self.uploaded = Some(Uploaded {
                mesh: m.clone(),
                spans: [span(&m.positions), span(&m.displacement)],
                vertices: buffer("stress vertices", bytemuck::cast_slice(&vertices), wgpu::BufferUsages::VERTEX),
                indices: buffer("stress indices", bytemuck::cast_slice(&m.indices), wgpu::BufferUsages::INDEX),
                count: m.indices.len() as u32,
            });
        }
        self.opacity = opacity;
        let [(lo, hi), (dlo, dhi)] = self.uploaded.as_ref().map_or([(Vec3::ZERO, Vec3::ZERO); 2], |u| u.spans);
        self.cap = body_cap(clip, bent_box((lo, hi), (dlo, dhi), draw.scale));
        let [x, y, z, w] = self.cap;
        let [r, g, b] = draw.paint;
        let data = [draw.scale, opacity, 0., 0., x, y, z, w, r, g, b, 0.];
        queue.write_buffer(&self.scale, 0, bytemuck::cast_slice::<f32, u8>(&data));
        true
    }

    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, uniforms: &wgpu::BindGroup) {
        let Some(u) = &self.uploaded else { return };
        pass.set_pipeline(if self.opacity < 1. { &self.see_through } else { &self.pipeline });
        pass.set_bind_group(0, uniforms, &[]);
        pass.set_bind_group(1, &self.group, &[]);
        pass.set_vertex_buffer(0, u.vertices.slice(..));
        pass.set_index_buffer(u.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..u.count, 0, 0..1);
        if self.cap[3] > 0. {
            pass.set_stencil_reference(1);
            pass.set_pipeline(&self.count);
            pass.draw_indexed(0..u.count, 0, 0..1);
            pass.set_pipeline(&self.cap_pipeline);
            pass.draw(0..6, 0..1);
        }
    }
}

/// The bodies' grey when unpainted, as shader.wgsl `tone` has it with no shading on.
const UNPAINTED: [f32; 3] = [0.62, 0.66, 0.72];

/// The paint a body's section cap takes, as FundaCAD 1 caps a body in its paint: its `partColor` when it has one, else
/// the bodies' grey, never the overhang shading's colours.
pub fn cap_paint(body: Option<&Body>) -> [f32; 3] {
    let hex = body.and_then(|b| b.fields.get("partColor")).and_then(Value::as_str).map(|h| h.trim_start_matches('#'));
    let Some(v) = hex.filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok()) else {
        return UNPAINTED;
    };
    let [r, g, b, _] = linear(v, 1.);
    [r, g, b]
}

fn span(points: &[[f32; 3]]) -> (Vec3, Vec3) {
    points.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(lo, hi), p| {
        let p = Vec3::from_array(*p);
        (lo.min(p), hi.max(p))
    })
}

/// A box holding the surface bent `scale` times its displacements, from the boxes of its positions and displacements.
pub fn bent_box((lo, hi): (Vec3, Vec3), (dlo, dhi): (Vec3, Vec3), scale: f32) -> (Vec3, Vec3) {
    let (a, b) = (dlo * scale, dhi * scale);
    (lo + a.min(b), hi + a.max(b))
}

#[cfg(test)]
#[path = "gpu_tests.rs"]
mod tests;
