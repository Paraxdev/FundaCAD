//! The Render workspace's bloom, three's UnrealBloomPass as FundaCAD 1's composer runs it ahead of its OutputPass.
//! The frame is tone mapped as each body draws, so the glow's source is the lit bodies drawn again before the tone map
//! at the bloom's half size, through the high pass (studio.wgsl fs_studio_bright). Five mips of Gaussian blur follow
//! and their sum is added back under the tone map (bloom.wgsl fs_compose). Built the first time a frame blooms; the
//! targets go with the bloom when it turns off.

#[cfg(test)]
#[path = "bloom_tests.rs"]
mod tests;

use bytemuck::Zeroable;
use gpui_wgpu::wgpu;

use super::scene::Vertex;

pub const MIPS: usize = 5;
/// UnrealBloomPass kernelSizeArray, after three PR 31528.
pub const KERNELS: [u32; MIPS] = [6, 10, 14, 18, 22];
/// The most tap pairs a kernel has, what bloom.wgsl's arrays hold.
pub const MAX_PAIRS: usize = 12;
const SLOT: u64 = 256;
/// One blur slot per mip and direction, then the compose.
const SLOTS: u64 = 2 * MIPS as u64 + 1;
const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// bloom.wgsl's P.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Params {
    pub head: [f32; 4],
    pub offsets: [[f32; 4]; MAX_PAIRS / 4],
    pub weights: [[f32; 4]; MAX_PAIRS / 4],
}

/// UnrealBloomPass _getSeparableBlurMaterial: the centre weight and the paired taps merged into bilinear fetches, as
/// (offset in texels, weight).
pub fn kernel(radius: u32) -> (f32, Vec<(f32, f32)>) {
    let sigma = radius as f32 / 3.0;
    let c: Vec<f32> = (0..radius).map(|i| 0.39894 * (-0.5 * (i * i) as f32 / (sigma * sigma)).exp() / sigma).collect();
    let pairs = (1..radius)
        .step_by(2)
        .map(|i| {
            let (wa, wb) = (c[i as usize], c.get(i as usize + 1).copied().unwrap_or(0.0));
            let w = wa + wb;
            ((i as f32 * wa + (i + 1) as f32 * wb) / w, w)
        })
        .collect();
    (c[0], pairs)
}

/// The bright pass's size and each mip's after it for a view of `w` x `h` CSS pixels, halved with JavaScript's round
/// as UnrealBloomPass setSize does.
pub fn mip_sizes(w: u32, h: u32) -> [(u32, u32); MIPS] {
    let half = |v: u32| v.div_ceil(2).max(1);
    let mut m = (half(w), half(h));
    std::array::from_fn(|_| {
        let now = m;
        m = (half(m.0), half(m.1));
        now
    })
}

/// The blur params of mip `i` at `size`, along x or y.
pub fn blur_params(i: usize, size: (u32, u32), vertical: bool) -> Params {
    let (centre, pairs) = kernel(KERNELS[i]);
    let mut p = Params { head: [0.0, 0.0, centre, pairs.len() as f32], ..Params::zeroed() };
    if vertical {
        p.head[1] = 1.0 / size.1 as f32;
    } else {
        p.head[0] = 1.0 / size.0 as f32;
    }
    for (k, (o, w)) in pairs.into_iter().enumerate() {
        p.offsets[k / 4][k % 4] = o;
        p.weights[k / 4][k % 4] = w;
    }
    p
}

struct Targets {
    size: (u32, u32),
    css: (u32, u32),
    scene: wgpu::TextureView,
    bright: wgpu::TextureView,
    depth: wgpu::TextureView,
    /// Horizontal then vertical per mip.
    blur_targets: Vec<wgpu::TextureView>,
    blur_groups: Vec<wgpu::BindGroup>,
    compose_group: wgpu::BindGroup,
}

pub struct BloomGpu {
    format: wgpu::TextureFormat,
    bright: wgpu::RenderPipeline,
    blur: wgpu::RenderPipeline,
    compose: wgpu::RenderPipeline,
    blur_layout: wgpu::BindGroupLayout,
    compose_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    params: wgpu::Buffer,
    written: Option<[f32; 3]>,
    targets: Option<Targets>,
}

fn texture(device: &wgpu::Device, label: &str, size: (u32, u32), format: wgpu::TextureFormat) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

const POSITION: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Uint32];
const MASK: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![3 => Float32];
const SELECTED: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![4 => Float32x2];

impl BloomGpu {
    /// `main`, `body` and `studio` are the lit bodies' groups 0 to 2, `format` the view's.
    pub fn new(
        device: &wgpu::Device,
        main: &wgpu::BindGroupLayout,
        body: &wgpu::BindGroupLayout,
        studio: &wgpu::BindGroupLayout,
        format: wgpu::TextureFormat,
    ) -> Self {
        let lit = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom bright"),
            source: wgpu::ShaderSource::Wgsl(
                format!("{}\n{}", include_str!("shader.wgsl"), include_str!("studio.wgsl")).into(),
            ),
        });
        let bright_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom bright"),
            bind_group_layouts: &[Some(main), Some(body), Some(studio)],
            immediate_size: 0,
        });
        let buffer = |stride, attributes| {
            Some(wgpu::VertexBufferLayout { array_stride: stride, step_mode: wgpu::VertexStepMode::Vertex, attributes })
        };
        let buffers = [
            buffer(std::mem::size_of::<Vertex>() as u64, &POSITION[..]),
            buffer(4, &MASK[..]),
            buffer(8, &SELECTED[..]),
        ];
        let bright = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bloom bright"),
            layout: Some(&bright_layout),
            vertex: wgpu::VertexState {
                module: &lit,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &lit,
                entry_point: Some("fs_studio_bright"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom"),
            source: wgpu::ShaderSource::Wgsl(include_str!("bloom.wgsl").into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let float = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let head = [
            entry(
                0,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(std::mem::size_of::<Params>() as u64),
                },
            ),
            entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            entry(2, float),
        ];
        let blur_layout = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("bloom blur"), entries: &head });
        let mut all = head.to_vec();
        all.extend((0..MIPS as u32).map(|i| entry(3 + i, float)));
        let compose_layout = device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("bloom compose"), entries: &all });
        let pipeline = |label, layout: &wgpu::BindGroupLayout, fs, target| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pl),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: target,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let blur = pipeline("bloom blur", &blur_layout, "fs_blur", HDR);
        let compose = pipeline("bloom compose", &compose_layout, "fs_compose", format);
        let clamp = wgpu::AddressMode::ClampToEdge;
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("bloom"),
            address_mode_u: clamp,
            address_mode_v: clamp,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bloom"),
            size: SLOTS * SLOT,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            format,
            bright,
            blur,
            compose,
            blur_layout,
            compose_layout,
            sampler,
            params,
            written: None,
            targets: None,
        }
    }

    /// Frees the targets, for a frame with no bloom.
    pub fn release(&mut self) {
        self.targets = None;
    }

    /// Makes the targets for a view of `size` device pixels, `css` CSS pixels, and writes the blur params with them.
    /// Answers the texture the main pass resolves into in place of the view's.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        css: (u32, u32),
        strength: f32,
        radius: f32,
        encode_srgb: bool,
    ) -> &wgpu::TextureView {
        if self.targets.as_ref().is_none_or(|t| t.size != size || t.css != css) {
            self.targets = Some(self.targets_for(device, size, css));
            self.written = None;
        }
        let key = [strength, radius, f32::from(u8::from(encode_srgb))];
        if self.written != Some(key) {
            let mips = mip_sizes(css.0, css.1);
            let mut bytes = vec![0u8; (SLOTS * SLOT) as usize];
            let mut put = |slot: usize, p: Params| {
                let o = slot * SLOT as usize;
                bytes[o..o + std::mem::size_of::<Params>()].copy_from_slice(bytemuck::bytes_of(&p));
            };
            for (i, m) in mips.iter().enumerate() {
                put(2 * i, blur_params(i, *m, false));
                put(2 * i + 1, blur_params(i, *m, true));
            }
            put(2 * MIPS, Params { head: [strength, radius, key[2], 0.0], ..Params::zeroed() });
            queue.write_buffer(&self.params, 0, &bytes);
            self.written = Some(key);
        }
        &self.targets.as_ref().expect("made above").scene
    }

    fn targets_for(&self, device: &wgpu::Device, size: (u32, u32), css: (u32, u32)) -> Targets {
        let mips = mip_sizes(css.0, css.1);
        let bright = texture(device, "bloom bright", mips[0], HDR);
        let blur_targets: Vec<_> = mips
            .iter()
            .flat_map(|m| [texture(device, "bloom horizontal", *m, HDR), texture(device, "bloom vertical", *m, HDR)])
            .collect();
        let binding = |binding| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &self.params,
                offset: 0,
                size: wgpu::BufferSize::new(std::mem::size_of::<Params>() as u64),
            }),
        };
        let blur_groups = (0..2 * MIPS)
            .map(|k| {
                let src = if k == 0 { &bright } else { &blur_targets[k - 1] };
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("bloom blur"),
                    layout: &self.blur_layout,
                    entries: &[
                        binding(0),
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(src) },
                    ],
                })
            })
            .collect();
        let scene = texture(device, "bloom scene", size, self.format);
        let mut entries = vec![
            binding(0),
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&scene) },
        ];
        entries.extend((0..MIPS).map(|i| wgpu::BindGroupEntry {
            binding: 3 + i as u32,
            resource: wgpu::BindingResource::TextureView(&blur_targets[2 * i + 1]),
        }));
        let compose_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bloom compose"),
            layout: &self.compose_layout,
            entries: &entries,
        });
        Targets {
            size,
            css,
            depth: texture(device, "bloom depth", mips[0], DEPTH),
            bright,
            scene,
            blur_targets,
            blur_groups,
            compose_group,
        }
    }

    /// Draws the glow's source with `draw_bodies`, which gets the pass with the bright pipeline and the light bound
    /// and binds group 0 and each body's group 1 itself, blurs it and composes the scene with it into `out`.
    pub fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        out: &wgpu::TextureView,
        draw_bodies: impl FnOnce(&mut wgpu::RenderPass<'_>, &wgpu::RenderPipeline),
    ) {
        let Some(t) = &self.targets else { return };
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom bright"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &t.bright,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &t.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            draw_bodies(&mut pass, &self.bright);
        }
        let quad = |encoder: &mut wgpu::CommandEncoder, view, pipeline, group, slot: u64| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("bloom"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[(slot * SLOT) as u32]);
            pass.draw(0..3, 0..1);
        };
        for (k, group) in t.blur_groups.iter().enumerate() {
            quad(encoder, &t.blur_targets[k], &self.blur, group, k as u64);
        }
        quad(encoder, out, &self.compose, &t.compose_group, 2 * MIPS as u64);
    }
}

/// The view's CSS size, which FundaCAD 1 sizes its glow from, for `size` device pixels at `scale` per CSS pixel.
pub fn css_size(size: (u32, u32), scale: f32) -> (u32, u32) {
    let per_css = 1.0 / scale.max(1.0);
    (((size.0 as f32 * per_css) as u32).max(1), ((size.1 as f32 * per_css) as u32).max(1))
}
