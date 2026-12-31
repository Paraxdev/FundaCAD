//! Each reference image as a textured quad, tested against the model's depth and blended over it. A texture is uploaded
//! once per picture and kept while an image shows it.

use std::collections::HashMap;
use std::sync::Arc;

use glam::Vec3;
use gpui_wgpu::wgpu;
use wgpu::util::DeviceExt;

use crate::refimage::{decode::Rgba, Picture, UVS};

/// One image to draw this frame. `pixels` is None until the picture is decoded, and nothing is drawn till then.
#[derive(Clone)]
pub struct RefQuad {
    pub picture: Picture,
    pub corners: [Vec3; 4],
    pub opacity: f32,
    /// The selection's outline colour, linear, on the selected image.
    pub highlight: Option<[f32; 4]>,
    pub pixels: Option<Arc<Rgba>>,
}

impl PartialEq for RefQuad {
    fn eq(&self, o: &Self) -> bool {
        self.picture == o.picture
            && self.corners == o.corners
            && self.opacity == o.opacity
            && self.highlight == o.highlight
            && self.pixels.is_some() == o.pixels.is_some()
    }
}

impl std::fmt::Debug for RefQuad {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RefQuad").field("picture", &self.picture).field("corners", &self.corners).finish()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct QuadVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub alpha: f32,
    /// The outline colour, with alpha 0 on an image not selected.
    pub highlight: [f32; 4],
}

/// The two triangles of a quad whose corners match `UVS`.
pub fn triangles(q: &RefQuad) -> [QuadVertex; 6] {
    let highlight = q.highlight.unwrap_or([0.0; 4]);
    [0, 1, 2, 0, 2, 3].map(|i| QuadVertex { position: q.corners[i].into(), uv: UVS[i], alpha: q.opacity, highlight })
}

pub struct RefGpu {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    textures: HashMap<Picture, wgpu::BindGroup>,
}

/// What `prepare` made for one frame.
pub struct Prepared {
    buffer: wgpu::Buffer,
    draws: Vec<Picture>,
}

impl RefGpu {
    pub fn new(device: &wgpu::Device) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("reference image"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("reference image"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        Self { layout, sampler, textures: HashMap::new() }
    }

    /// The pipeline drawing into the main pass at `samples` per pixel.
    pub fn pipeline(
        &self,
        device: &wgpu::Device,
        uniforms: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
        depth: wgpu::TextureFormat,
        samples: u32,
    ) -> wgpu::RenderPipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("reference images"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(include_str!("../refimage.wgsl"), include_str!("../srgb.wgsl")).into(),
            ),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("reference images"),
            bind_group_layouts: &[Some(uniforms), Some(&self.layout)],
            immediate_size: 0,
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("reference images"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<QuadVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32, 3 => Float32x4],
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        })
    }

    fn upload(&self, device: &wgpu::Device, queue: &wgpu::Queue, rgba: &Rgba) -> wgpu::BindGroup {
        let size = wgpu::Extent3d { width: rgba.width, height: rgba.height, depth_or_array_layers: 1 };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("reference image"),
            size,
            mip_level_count: 1 + rgba.mips.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        for (level, l) in std::iter::once(rgba).chain(&rgba.mips).enumerate() {
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &l.data,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(l.width * 4), rows_per_image: None },
                wgpu::Extent3d { width: l.width, height: l.height, depth_or_array_layers: 1 },
            );
        }
        let view = texture.create_view(&Default::default());
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("reference image"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }

    /// Uploads the pictures not seen before, drops the ones no image shows now, and builds the frame's quads.
    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, quads: &[RefQuad]) -> Option<Prepared> {
        self.textures.retain(|key, _| quads.iter().any(|q| &q.picture == key));
        let mut vertices = Vec::new();
        let mut draws = Vec::new();
        for q in quads {
            let Some(pixels) = &q.pixels else { continue };
            if !self.textures.contains_key(&q.picture) {
                let group = self.upload(device, queue, pixels);
                self.textures.insert(q.picture.clone(), group);
            }
            vertices.extend_from_slice(&triangles(q));
            draws.push(q.picture.clone());
        }
        if draws.is_empty() {
            return None;
        }
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("reference images"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        Some(Prepared { buffer, draws })
    }

    pub fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        uniforms: &wgpu::BindGroup,
        p: &Prepared,
    ) {
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, uniforms, &[]);
        pass.set_vertex_buffer(0, p.buffer.slice(..));
        for (i, key) in p.draws.iter().enumerate() {
            let Some(group) = self.textures.get(key) else { continue };
            pass.set_bind_group(1, group, &[]);
            let first = i as u32 * 6;
            pass.draw(first..first + 6, 0..1);
        }
    }
}
