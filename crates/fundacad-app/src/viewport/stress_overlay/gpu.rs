//! The stress overlay's surface, uploaded once per mesh and bent in the vertex shader, so a swing costs one uniform
//! write a frame.

use std::sync::Arc;

use gpui_wgpu::wgpu;
use wgpu::util::DeviceExt;

use super::{StressDraw, StressMesh};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct StressVertex {
    position: [f32; 3],
    displacement: [f32; 3],
    color: [f32; 3],
}

struct Uploaded {
    mesh: Arc<StressMesh>,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

pub struct StressGpu {
    pipeline: wgpu::RenderPipeline,
    /// Blended over what is behind it with no depth written, while the bodies show see-through.
    see_through: wgpu::RenderPipeline,
    opacity: f32,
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
            size: 16,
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
        let make = |write: bool, blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("stress"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<StressVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x3],
                    })],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: depth,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipeline = make(true, None);
        let see_through = make(false, Some(wgpu::BlendState::ALPHA_BLENDING));
        Self { pipeline, see_through, opacity: 1., scale, group, uploaded: None }
    }

    /// Uploads a mesh not seen before and writes the frame's scale and `opacity`. False when there is nothing to draw.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        draw: Option<&StressDraw>,
        opacity: f32,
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
                vertices: buffer("stress vertices", bytemuck::cast_slice(&vertices), wgpu::BufferUsages::VERTEX),
                indices: buffer("stress indices", bytemuck::cast_slice(&m.indices), wgpu::BufferUsages::INDEX),
                count: m.indices.len() as u32,
            });
        }
        self.opacity = opacity;
        queue.write_buffer(&self.scale, 0, bytemuck::cast_slice::<f32, u8>(&[draw.scale, opacity, 0., 0.]));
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
    }
}
