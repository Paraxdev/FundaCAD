//! Refracting glass for the Realtime view: the opaque scene is copied out and halved down a mip chain for rough
//! glass, and the glass bodies' surfaces are peeled into layers near to far, which glass_walk.wgsl bends each eye ray
//! through as the tracer does. Performance mode keeps FundaCAD 1's single bend over the mean thickness.

#[cfg(test)]
#[path = "refract_tests.rs"]
mod tests;

use glam::Vec3;
use gpui_wgpu::wgpu;

const BEHIND: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Two array layers of four depths, one of the solids' depth and two of skins where a glass body needs them.
const LAYERS: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Uint;
/// Normal and medium of each depth.
const NORMALS: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Uint;
const PEEL_DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The surfaces kept under a pixel, a cup in front of a cup.
pub const PEELS: u32 = 8;
/// A mesh past this many triangles is peeled half as deep, every peel draws it again.
const DENSE: u32 = 1_000_000;
/// glass_walk.wgsl's media, a scene with more glass draws shares the last.
pub const MEDIA: usize = 128;
/// glassThickness.ts FALLBACK_THICKNESS, for an open or flat mesh.
pub const FALLBACK_THICKNESS: f32 = 3.0;
/// The chain stops once a level is this small, blurrier than any roughness reads.
const SMALLEST: u32 = 8;

/// How the glass refracts, set by the rendering mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Refraction {
    /// Full resolution scene copy and the walk through the glass's layers.
    #[default]
    Full,
    /// Half resolution copy and each body's mean thickness, as FundaCAD 1's Performance mode has it.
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

/// How many surfaces under a pixel are kept for glass of `triangles`.
fn peels_for(triangles: u32) -> u32 {
    if triangles > DENSE {
        PEELS / 2
    } else {
        PEELS
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ChainParams {
    decode: [f32; 4],
}

/// glass_walk.wgsl Medium.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Medium {
    pub paint: [f32; 4],
    pub absorb: [f32; 4],
    pub finish: [f32; 4],
}

/// glass_walk.wgsl Walk.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Walk {
    pub lo: [f32; 4],
    pub hi: [f32; 4],
    pub solid_lo: [f32; 4],
    pub solid_hi: [f32; 4],
    pub plane: [f32; 4],
    pub media: [Medium; MEDIA],
    /// How many media are set, the shader does not read it.
    count: [u32; 4],
}

fn grown(lo: &mut [f32; 4], hi: &mut [f32; 4], (a, b): (Vec3, Vec3)) {
    for k in 0..3 {
        lo[k] = lo[k].min(a[k]);
        hi[k] = hi[k].max(b[k]);
    }
}

impl Walk {
    pub fn new() -> Self {
        let (lo, hi) = ([f32::MAX, f32::MAX, f32::MAX, 0.0], [f32::MIN, f32::MIN, f32::MIN, 0.0]);
        let media = [Medium { paint: [0.0; 4], absorb: [0.0; 4], finish: [0.0; 4] }; MEDIA];
        Self { lo, hi, solid_lo: lo, solid_hi: hi, plane: [0.0; 4], media, count: [0; 4] }
    }

    /// Adds a glass draw from its uniform's paint, optics, absorb and finish rows. A half opaque body that lets no
    /// light into itself is a pane that bends nothing, with its color in absorb and its opacity in finish.y.
    pub fn glass(&mut self, bounds: (Vec3, Vec3), [paint, optics, absorb, finish]: [[f32; 4]; 4]) {
        grown(&mut self.lo, &mut self.hi, bounds);
        let k = self.count[0] as usize;
        if k < MEDIA {
            self.media[k] = if optics[0] > 0.0 {
                let paint = [paint[0], paint[1], paint[2], optics[1].max(1.0)];
                Medium { paint, absorb, finish: [finish[1], 0.0, 0.0, 0.0] }
            } else {
                let (through, color) = (1.0 - optics[3], [paint[0], paint[1], paint[2], 0.0]);
                Medium { paint: [through, through, through, 1.0], absorb: color, finish: [0.0, optics[3], 0.0, 0.0] }
            };
            self.count[0] += 1;
        }
    }

    /// Has each surface keep a color, a roughness and a normal of its own.
    pub fn skins(&mut self) {
        self.hi[3] = 1.0;
    }

    pub fn has_skins(&self) -> bool {
        self.hi[3] > 0.5
    }

    pub fn solid(&mut self, bounds: (Vec3, Vec3)) {
        grown(&mut self.solid_lo, &mut self.solid_hi, bounds);
        self.lo[3] = 1.0;
    }

    /// Lays the layers' depth along `forward` over the glass box, a hair clear of it at both ends.
    pub fn look(&mut self, forward: Vec3) {
        if self.lo[0] > self.hi[0] {
            return;
        }
        let (lo, hi) = (Vec3::from_slice(&self.lo), Vec3::from_slice(&self.hi));
        let half = ((hi - lo) * 0.5).dot(forward.abs()).max(1e-4) * 1.002;
        let start = ((lo + hi) * 0.5).dot(forward) - half;
        self.plane = (forward / (2.0 * half)).extend(-start / (2.0 * half)).into();
    }
}

struct Peel {
    /// Depths and normals of peels 0 to 3 and 4 to 7.
    targets: [[wgpu::TextureView; 2]; 2],
    /// The nearest surface's, then those of the next two.
    skins: Option<[wgpu::TextureView; 2]>,
    solids: wgpu::TextureView,
    solid_depth: wgpu::TextureView,
    depths: [wgpu::TextureView; 2],
    /// Each reads the other peel's depth.
    groups: [wgpu::BindGroup; 2],
    first: wgpu::BindGroup,
    /// The walk's picture and what it reads.
    walked: wgpu::TextureView,
    ray: wgpu::BindGroup,
}

struct Sized {
    key: ((u32, u32), Refraction, bool),
    /// One view per level, drawn into and read by the next level down.
    levels: Vec<wgpu::TextureView>,
    down_groups: Vec<wgpu::BindGroup>,
    peel: Option<Peel>,
    group: wgpu::BindGroup,
}

pub struct RefractGpu {
    layout: wgpu::BindGroupLayout,
    ray_layout: wgpu::BindGroupLayout,
    ray: wgpu::RenderPipeline,
    chain_layout: wgpu::BindGroupLayout,
    chain_params: wgpu::Buffer,
    sampler: wgpu::Sampler,
    first: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    /// The walk, then the single bend.
    glass: [wgpu::RenderPipeline; 2],
    /// One per color channel, each writing its peel alone.
    peels: [wgpu::RenderPipeline; 4],
    /// The first three peels where surfaces keep skins.
    skins: [wgpu::RenderPipeline; 3],
    solids: wgpu::RenderPipeline,
    peel_layout: wgpu::BindGroupLayout,
    walk: wgpu::Buffer,
    no_walk: wgpu::TextureView,
    no_peel: wgpu::TextureView,
    peel_cmp: wgpu::Sampler,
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

fn uint_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Uint,
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        },
        count: None,
    }
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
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
    layered(device, label, (width, height, 1), mips, format, usage)
}

fn layered(
    device: &wgpu::Device,
    label: &str,
    (width, height, depth_or_array_layers): (u32, u32, u32),
    mips: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn view_at(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) }
}

/// glass_walk.wgsl NO_LAYER in every channel.
const NOTHING: wgpu::Color = wgpu::Color { r: 65535.0, g: 65535.0, b: 65535.0, a: 65535.0 };

fn fresh_depth(view: &wgpu::TextureView) -> wgpu::RenderPassDepthStencilAttachment<'_> {
    wgpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
        stencil_ops: None,
    }
}

fn whole_array(t: &wgpu::Texture) -> wgpu::TextureView {
    let dimension = Some(wgpu::TextureViewDimension::D2Array);
    t.create_view(&wgpu::TextureViewDescriptor { dimension, ..Default::default() })
}

fn array_layer(t: &wgpu::Texture, layer: u32) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2),
        base_array_layer: layer,
        array_layer_count: Some(1),
        ..Default::default()
    })
}

fn stored<'a>(
    view: &'a wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> Option<wgpu::RenderPassColorAttachment<'a>> {
    let ops = wgpu::Operations { load, store: wgpu::StoreOp::Store };
    Some(wgpu::RenderPassColorAttachment { view, depth_slice: None, resolve_target: None, ops })
}

/// Glass writes no depth, so edges, sketches and datums drawn after it stay visible through it. fs_glass_walk keeps
/// the nearest face by the first layer instead.
pub(crate) fn glass_depth(format: wgpu::TextureFormat) -> wgpu::DepthStencilState {
    wgpu::DepthStencilState {
        format,
        depth_write_enabled: Some(false),
        depth_compare: Some(wgpu::CompareFunction::LessEqual),
        stencil: Default::default(),
        bias: Default::default(),
    }
}

/// The studio module's pieces the glass and wear pipelines share.
#[derive(Clone, Copy)]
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
            entries: &[tex_entry(0, true), sampler_entry(1), uniform_entry(4), tex_entry(5, false)],
        });
        let ray_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass ray"),
            entries: &[tex_entry(0, true), sampler_entry(1), uint_entry(2), uint_entry(3), uniform_entry(4)],
        });
        let chain_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("refract chain"),
            entries: &[tex_entry(0, true), sampler_entry(1), uniform_entry(2)],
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
            source: wgpu::ShaderSource::Wgsl(concat!(include_str!("refract.wgsl"), include_str!("srgb.wgsl")).into()),
        });
        let chain_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("refract chain"),
            bind_group_layouts: &[Some(&chain_layout)],
            immediate_size: 0,
        });
        let step = |label, fs| {
            super::turns::next();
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
        let glass = |label, fs| {
            super::turns::next();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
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
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: s.format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let glass = [glass("studio glass walk", "fs_glass_walk"), glass("studio glass bend", "fs_studio_glass")];

        let peel_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("glass peel"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 30,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                uniform_entry(31),
                wgpu::BindGroupLayoutEntry {
                    binding: 32,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let layer = |label, vs, fs, groups: &[Option<&wgpu::BindGroupLayout>], targets: &[_]| {
            super::turns::next();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some(label),
                    bind_group_layouts: groups,
                    immediate_size: 0,
                })),
                vertex: wgpu::VertexState {
                    module: s.module,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: s.body_buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: PEEL_DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: s.module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let target = |format, write_mask| Some(wgpu::ColorTargetState { format, blend: None, write_mask });
        use wgpu::ColorWrites as W;
        let peels = [W::RED, W::GREEN, W::BLUE, W::ALPHA].map(|c| {
            let groups = [Some(s.main), Some(s.body), None, Some(&peel_layout)];
            layer("glass layer", "vs_glass_layer", "fs_glass_layer", &groups, &[target(LAYERS, c), target(NORMALS, c)])
        });
        let skins =
            [(W::RED, W::ALL), (W::GREEN, W::RED | W::GREEN), (W::BLUE, W::BLUE | W::ALPHA)].map(|(c, skin)| {
                let groups = [Some(s.main), Some(s.body), Some(s.studio), Some(&peel_layout)];
                let targets = [target(LAYERS, c), target(NORMALS, c), target(LAYERS, skin)];
                layer("glass skin", "vs_glass_layer", "fs_glass_skin", &groups, &targets)
            });
        let solids =
            layer("glass solids", "vs", "fs_glass_solid", &[Some(s.main), Some(s.body)], &[target(LAYERS, W::ALL)]);
        super::turns::next();
        let ray = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glass ray"),
            layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("glass ray"),
                bind_group_layouts: &[Some(s.main), None, Some(s.studio), Some(&ray_layout)],
                immediate_size: 0,
            })),
            vertex: wgpu::VertexState {
                module: s.module,
                entry_point: Some("vs_glass_ray"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: s.module,
                entry_point: Some("fs_glass_ray"),
                compilation_options: Default::default(),
                targets: &[target(BEHIND, W::ALL)],
            }),
            multiview_mask: None,
            cache: None,
        });
        let walk = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass walk"),
            size: std::mem::size_of::<Walk>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampled = wgpu::TextureUsages::TEXTURE_BINDING;
        let no_walk = texture(device, "glass no walk", (1, 1), 1, BEHIND, sampled).create_view(&Default::default());
        let peel_cmp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("glass peel"),
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        // wgpu zeroes it, in front of every surface, so the first peel takes the nearest.
        let no_peel = texture(device, "glass no peel", (1, 1), 1, PEEL_DEPTH, sampled).create_view(&Default::default());
        Self {
            layout,
            ray_layout,
            ray,
            chain_layout,
            chain_params,
            sampler,
            first,
            down,
            glass,
            peels,
            skins,
            solids,
            peel_layout,
            walk,
            no_walk,
            no_peel,
            peel_cmp,
            sized: None,
            params: None,
        }
    }

    /// Drops the copy and the layers once no glass is drawn.
    pub fn release(&mut self) {
        self.sized = None;
    }

    /// Sizes the copy and the layers for a view of `size` device pixels, `skins` as [`Walk::has_skins`].
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: (u32, u32),
        mode: Refraction,
        skins: bool,
        decode: bool,
        clear: wgpu::Color,
    ) {
        let params = [f32::from(u8::from(decode)), clear.r as f32, clear.g as f32, clear.b as f32];
        if self.params != Some(params) {
            queue.write_buffer(&self.chain_params, 0, bytemuck::bytes_of(&ChainParams { decode: params }));
            self.params = Some(params);
        }
        let key = (size, mode, skins);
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
        let behind_view = behind.create_view(&Default::default());
        let peel = (mode == Refraction::Full).then(|| {
            let (w, h) = size;
            let depths = layered(device, "glass layers", (w, h, if skins { 5 } else { 3 }), 1, LAYERS, usage);
            let normals = layered(device, "glass layer normals", (w, h, 2), 1, NORMALS, usage);
            let ray = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glass ray"),
                layout: &self.ray_layout,
                entries: &[
                    view_at(0, &behind_view),
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    view_at(2, &whole_array(&depths)),
                    view_at(3, &whole_array(&normals)),
                    wgpu::BindGroupEntry { binding: 4, resource: self.walk.as_entire_binding() },
                ],
            });
            let depth =
                || texture(device, "glass peel depth", size, 1, PEEL_DEPTH, usage).create_view(&Default::default());
            let own = [depth(), depth()];
            Peel {
                targets: [0, 1].map(|k| [array_layer(&depths, k), array_layer(&normals, k)]),
                skins: skins.then(|| [3, 4].map(|k| array_layer(&depths, k))),
                solids: array_layer(&depths, 2),
                solid_depth: depth(),
                groups: [self.peel_group(device, &own[1]), self.peel_group(device, &own[0])],
                first: self.peel_group(device, &self.no_peel),
                depths: own,
                walked: texture(device, "glass walked", size, 1, BEHIND, usage).create_view(&Default::default()),
                ray,
            }
        });
        let walked = peel.as_ref().map_or(&self.no_walk, |p| &p.walked);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("refract"),
            layout: &self.layout,
            entries: &[
                view_at(0, &behind_view),
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 4, resource: self.walk.as_entire_binding() },
                view_at(5, walked),
            ],
        });
        self.sized = Some(Sized { key, levels, down_groups, peel, group });
    }

    /// Sets what the walk crosses this frame.
    pub fn set_walk(&self, queue: &wgpu::Queue, walk: &Walk) {
        queue.write_buffer(&self.walk, 0, bytemuck::bytes_of(walk));
    }

    fn peel_group(&self, device: &wgpu::Device, prev: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("glass peel"),
            layout: &self.peel_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 30, resource: wgpu::BindingResource::TextureView(prev) },
                wgpu::BindGroupEntry { binding: 31, resource: self.walk.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 32, resource: wgpu::BindingResource::Sampler(&self.peel_cmp) },
            ],
        })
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

    /// The pass that keeps the solid bodies' depth for the walk, its pipeline set. None when the mode has no walk.
    pub fn begin_solids<'e>(&self, encoder: &'e mut wgpu::CommandEncoder) -> Option<wgpu::RenderPass<'e>> {
        let p = self.sized.as_ref()?.peel.as_ref()?;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("glass solids"),
            color_attachments: &[stored(&p.solids, wgpu::LoadOp::Clear(NOTHING))],
            depth_stencil_attachment: Some(fresh_depth(&p.solid_depth)),
            ..Default::default()
        });
        pass.set_pipeline(&self.solids);
        Some(pass)
    }

    /// Peels the glass near to far, `draw` drawing every glass body of `triangles` in all once a layer and `bind` setting
    /// the frame's group 2.
    pub fn peel(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        triangles: u32,
        bind: impl Fn(&mut wgpu::RenderPass<'_>),
        draw: impl Fn(&mut wgpu::RenderPass<'_>),
    ) {
        let Some(p) = self.sized.as_ref().and_then(|s| s.peel.as_ref()) else { return };
        for k in 0..PEELS as usize {
            let [depths, normals] = &p.targets[k / 4];
            let load = if k % 4 == 0 { wgpu::LoadOp::Clear(NOTHING) } else { wgpu::LoadOp::Load };
            let skin =
                p.skins.as_ref().filter(|_| k < 3).map(|s| {
                    stored(&s[k.min(1)], if k < 2 { wgpu::LoadOp::Clear(NOTHING) } else { wgpu::LoadOp::Load })
                });
            let targets = [stored(depths, load), stored(normals, load), skin.clone().flatten()];
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glass layer"),
                color_attachments: if skin.is_some() { &targets } else { &targets[..2] },
                depth_stencil_attachment: Some(fresh_depth(&p.depths[k % 2])),
                ..Default::default()
            });
            if k >= peels_for(triangles) as usize {
                // The clear alone empties the deeper layers.
                break;
            }
            if skin.is_some() {
                pass.set_pipeline(&self.skins[k]);
                bind(&mut pass);
            } else {
                pass.set_pipeline(&self.peels[k % 4]);
            }
            pass.set_bind_group(3, if k == 0 { &p.first } else { &p.groups[k % 2] }, &[]);
            draw(&mut pass);
        }
    }

    /// Walks every pixel's eye ray through the layers. `bind` sets the frame's groups 0 and 2.
    pub fn walk(&self, encoder: &mut wgpu::CommandEncoder, bind: impl Fn(&mut wgpu::RenderPass<'_>)) {
        let Some(p) = self.sized.as_ref().and_then(|s| s.peel.as_ref()) else { return };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("glass ray"),
            color_attachments: &[stored(&p.walked, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT))],
            ..Default::default()
        });
        pass.set_pipeline(&self.ray);
        bind(&mut pass);
        pass.set_bind_group(3, &p.ray, &[]);
        pass.draw(0..3, 0..1);
    }

    /// The refracting glass pipeline, and the copy and the walk for group 3.
    pub fn glass(&self) -> Option<(&wgpu::RenderPipeline, &wgpu::BindGroup)> {
        let s = self.sized.as_ref()?;
        Some((&self.glass[usize::from(s.peel.is_none())], &s.group))
    }
}
