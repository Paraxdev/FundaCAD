//! Refracting glass for the Realtime view, after FundaCAD 1's MeshPhysicalMaterial transmission and
//! glassThickness.ts: the opaque scene is copied out and halved down a mip chain for rough glass, and a pre pass
//! keeps each glass body's nearest back face, its normal, depth and body, so the glass bends light at both surfaces.

#[cfg(test)]
#[path = "refract_tests.rs"]
mod tests;

use gpui_wgpu::wgpu;

const BEHIND: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Octahedral normal, depth along the eye ray and body index.
const BACK: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const BACK_DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// glassThickness.ts FALLBACK_THICKNESS, for an open or flat mesh.
pub const FALLBACK_THICKNESS: f32 = 3.0;
/// The chain stops once a level is this small, blurrier than any roughness reads.
const SMALLEST: u32 = 8;

/// How the glass refracts, set by the rendering mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Refraction {
    /// Full resolution scene copy and the back face pre pass.
    #[default]
    Full,
    /// Half resolution copy and each body's mean thickness, as FundaCAD 1's Performance mode drops the pre pass.
    Cheap,
}

/// The levels a `width` by `height` copy halves into, the last no smaller than [`SMALLEST`].
pub fn levels(width: u32, height: u32) -> u32 {
    let side = width.min(height).max(1);
    (side / SMALLEST).max(1).ilog2() + 1
}

/// The copy's size for a view of `size` device pixels.
pub fn behind_size(size: (u32, u32), mode: Refraction) -> (u32, u32) {
    match mode {
        Refraction::Full => (size.0.max(1), size.1.max(1)),
        Refraction::Cheap => ((size.0 / 2).max(1), (size.1 / 2).max(1)),
    }
}

/// Twice the volume over the area of a triangle mesh, its mean thickness: exact for a plate, a third of the edge for a
/// cube. glassThickness.ts meanThickness, None for an open or flat mesh.
pub fn mean_thickness(positions: impl Iterator<Item = [f32; 3]>, indices: &[u32]) -> Option<f32> {
    let p: Vec<glam::Vec3> = positions.map(glam::Vec3::from).collect();
    let (mut six, mut twice) = (0.0f64, 0.0f64);
    for t in indices.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| p.get(i as usize).copied().unwrap_or_default());
        six += f64::from(a.dot(b.cross(c)));
        twice += f64::from((b - a).cross(c - a).length());
    }
    let t = if twice > 0.0 { (2.0 / 3.0) * six.abs() / twice } else { 0.0 };
    (t.is_finite() && t > 1e-6).then_some(t as f32)
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ChainParams {
    decode: [f32; 4],
}

struct Sized {
    key: ((u32, u32), Refraction),
    /// One view per level, drawn into and read by the next level down.
    levels: Vec<wgpu::TextureView>,
    down_groups: Vec<wgpu::BindGroup>,
    back: Option<(wgpu::TextureView, wgpu::TextureView)>,
    group: wgpu::BindGroup,
}

pub struct RefractGpu {
    layout: wgpu::BindGroupLayout,
    chain_layout: wgpu::BindGroupLayout,
    chain_params: wgpu::Buffer,
    sampler: wgpu::Sampler,
    first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    glass: wgpu::RenderPipeline,
    back: wgpu::RenderPipeline,
    no_back: wgpu::TextureView,
    sized: Option<Sized>,
    params: Option<[f32; 4]>,
}

fn tex_entry(binding: u32, filterable: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn sampler_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    }
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    (width, height): (u32, u32),
    mips: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

/// Each refracting fragment is the whole answer, not a blend, so the nearest front face has to win: a concave body's
/// farther faces drawn later would otherwise paint over the nearer ones.
pub(crate) fn glass_depth(format: wgpu::TextureFormat) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format,
        depth_write_enabled: Some(true),
        depth_compare: Some(wgpu::CompareFunction::LessEqual),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

/// The studio module's pieces the glass pipelines share.
pub struct Shared<'a> {
    pub module: &'a wgpu::ShaderModule,
    pub main: &'a wgpu::BindGroupLayout,
    pub body: &'a wgpu::BindGroupLayout,
    pub studio: &'a wgpu::BindGroupLayout,
    pub body_buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    pub format: wgpu::TextureFormat,
    pub depth: wgpu::TextureFormat,
    pub samples: u32,
}

impl RefractGpu {
    pub fn new(device: &wgpu::Device, s: Shared<'_>) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("refract"),
            entries: &[tex_entry(0, true), sampler_entry(1), tex_entry(2, false)],
        });
        let chain_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("refract chain"),
            entries: &[
                tex_entry(0, true),
                sampler_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let chain_params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("refract chain"),
            size: std::mem::size_of::<ChainParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let clamp = wgpu::AddressMode::ClampToEdge;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("refract"),
            address_mode_u: clamp,
            address_mode_v: clamp,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let chain_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("refract chain"),
            source: wgpu::ShaderSource::Wgsl(include_str!("refract.wgsl").into()),
        });
        let chain_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("refract chain"),
            bind_group_layouts: &[Some(&chain_layout)],
            immediate_size: 0,
        });
        let step = |label, fs| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&chain_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &chain_module,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &chain_module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: BEHIND,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let first = step("refract copy", "fs_first");
        let down = step("refract down", "fs_down");

        let glass_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("refract glass"),
            bind_group_layouts: &[Some(s.main), Some(s.body), Some(s.studio), Some(&layout)],
            immediate_size: 0,
        });
        let glass = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("studio glass refract"),
            layout: Some(&glass_layout),
            vertex: wgpu::VertexState {
                module: s.module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: s.body_buffers,
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(glass_depth(s.depth)),
            multisample: wgpu::MultisampleState { count: s.samples, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: s.module,
                entry_point: Some("fs_studio_glass"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: s.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let back_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("refract back"),
            bind_group_layouts: &[Some(s.main), Some(s.body)],
            immediate_size: 0,
        });
        let back = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("studio glass back faces"),
            layout: Some(&back_layout),
            vertex: wgpu::VertexState {
                module: s.module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: s.body_buffers,
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: BACK_DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: s.module,
                entry_point: Some("fs_glass_back"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: BACK,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let no_back = texture(device, "refract no back", (1, 1), 1, BACK, wgpu::TextureUsages::TEXTURE_BINDING)
            .create_view(&Default::default());
        Self {
            layout,
            chain_layout,
            chain_params,
            sampler,
            first,
            down,
            glass,
            back,
            no_back,
            sized: None,
            params: None,
        }
    }

    /// Drops the copy and the pre pass targets once no glass is drawn.
    pub fn release(&mut self) {
        self.sized = None;
    }

    /// Sizes the copy and the pre pass for a view of `size` device pixels.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        mode: Refraction,
        decode: bool,
        clear: wgpu::Color,
    ) {
        let params = [f32::from(u8::from(decode)), clear.r as f32, clear.g as f32, clear.b as f32];
        if self.params != Some(params) {
            queue.write_buffer(&self.chain_params, 0, bytemuck::bytes_of(&ChainParams { decode: params }));
            self.params = Some(params);
        }
        let key = (size, mode);
        if self.sized.as_ref().is_some_and(|s| s.key == key) {
            return;
        }
        let behind_size = behind_size(size, mode);
        let mips = levels(behind_size.0, behind_size.1);
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let behind = texture(device, "refract behind", behind_size, mips, BEHIND, usage);
        let levels: Vec<_> = (0..mips)
            .map(|level| {
                behind.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let down_groups = levels[..levels.len() - 1].iter().map(|src| self.chain_group(device, src)).collect();
        let back = (mode == Refraction::Full).then(|| {
            let color = texture(device, "refract back", size, 1, BACK, usage).create_view(&Default::default());
            let depth =
                texture(device, "refract back depth", size, 1, BACK_DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT)
                    .create_view(&Default::default());
            (color, depth)
        });
        let behind_view = behind.create_view(&Default::default());
        let back_view = back.as_ref().map_or(&self.no_back, |(c, _)| c);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("refract"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&behind_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(back_view) },
            ],
        });
        self.sized = Some(Sized { key, levels, down_groups, back, group });
    }

    fn chain_group(&self, device: &wgpu::Device, src: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("refract chain"),
            layout: &self.chain_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(src) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: self.chain_params.as_entire_binding() },
            ],
        })
    }

    /// Copies the resolved opaque scene and halves it down the chain.
    pub fn copy(&self, device: &wgpu::Device, encoder: &mut wgpu::CommandEncoder, scene: &wgpu::TextureView) {
        let Some(s) = &self.sized else { return };
        let first = self.chain_group(device, scene);
        for (i, target) in s.levels.iter().enumerate() {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("refract chain"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if i == 0 {
                pass.set_pipeline(&self.first);
                pass.set_bind_group(0, &first, &[]);
            } else {
                pass.set_pipeline(&self.down);
                pass.set_bind_group(0, &s.down_groups[i - 1], &[]);
            }
            pass.draw(0..3, 0..1);
        }
    }

    /// The back face pre pass with its pipeline set, None when the mode reads mean thickness instead.
    pub fn begin_back<'e>(&self, encoder: &'e mut wgpu::CommandEncoder) -> Option<wgpu::RenderPass<'e>> {
        let (color, depth) = self.sized.as_ref()?.back.as_ref()?;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("refract back faces"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.0, g: 0.0, b: -1.0, a: -1.0 }),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        pass.set_pipeline(&self.back);
        Some(pass)
    }

    /// The refracting glass pipeline, with the copy and the back faces bound at group 3.
    pub fn glass<'a>(&'a self, pass: &mut wgpu::RenderPass<'_>) -> Option<&'a wgpu::RenderPipeline> {
        let s = self.sized.as_ref()?;
        pass.set_bind_group(3, &s.group, &[]);
        Some(&self.glass)
    }
}
