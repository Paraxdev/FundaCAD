//! The GPU side of the Render workspace's studio light (studio_look.rs): the lit body pipeline, the key light's
//! shadow map, the contact bake and the shadow catcher floor. Built the first time Render lights a frame, and the
//! bakes run again only when the model, the key or the switches change.

use glam::Vec3;
use gpui_wgpu::wgpu;
use wgpu::util::DeviceExt;

use super::area_lights::{self, AreaUniforms, Emitter};
use super::body_buffers::Piece;
use super::lamp_shadows::{self, LampShadowUniforms};
use super::lights::Light;
use super::panorama::PanoLook;
use super::scene::Vertex;
use super::studio_env;
use super::studio_lamps;
use super::studio_look::{self, StudioLook, StudioUniforms, CONTACT_MAP, KEY_MAP, SKY_MAP};
use super::trace::rooms::Room;

const KEEP: wgpu::BlendComponent = wgpu::BlendComponent {
    src_factor: wgpu::BlendFactor::Zero,
    dst_factor: wgpu::BlendFactor::One,
    operation: wgpu::BlendOperation::Add,
};

/// One alpha blend cannot tint per channel, so glass multiplies what lies behind by the share it lets through
/// and then adds its lit surface, without a dual source blend feature.
pub(crate) const GLASS_TINT: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::Src,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: KEEP,
};

pub(crate) const GLASS_LIGHT: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: KEEP,
};

const MAP_DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The contact and sky maps hold shares from 0 to 1, so eight bits stand in where half floats cannot be drawn and
/// max blended.
fn map_format(float: bool) -> wgpu::TextureFormat {
    if float {
        wgpu::TextureFormat::Rgba16Float
    } else {
        wgpu::TextureFormat::Rgba8Unorm
    }
}

/// True when the adapter draws, blends and filters Rgba16Float, which GL and downlevel adapters may not.
pub fn float_targets(adapter: &wgpu::Adapter) -> bool {
    let f = adapter.get_texture_format_features(wgpu::TextureFormat::Rgba16Float);
    f.allowed_usages.contains(wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING)
        && f.flags.contains(wgpu::TextureFormatFeatureFlags::FILTERABLE | wgpu::TextureFormatFeatureFlags::BLENDABLE)
}

const MAX: wgpu::BlendComponent = wgpu::BlendComponent {
    src_factor: wgpu::BlendFactor::One,
    dst_factor: wgpu::BlendFactor::One,
    operation: wgpu::BlendOperation::Max,
};

/// A body the bakes draw.
pub struct Caster<'a> {
    pub vertices: &'a Piece,
    pub indices: &'a Piece,
    pub first: u32,
    pub count: u32,
    /// Glass lets most of the key through and none of it goes into the floor's contact and sky.
    pub glass: bool,
    /// How far it stands from where its vertices are.
    pub at: Vec3,
}

/// The main pass's attachments, which the body and floor pipelines draw into.
pub struct Targets {
    pub format: wgpu::TextureFormat,
    pub depth: wgpu::TextureFormat,
    pub samples: u32,
    /// [`float_targets`] for the adapter.
    pub float: bool,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Bake {
    view_proj: [[f32; 4]; 4],
    floor: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SkyBake {
    contact_view_proj: [[f32; 4]; 4],
    inverse: [[f32; 4]; 4],
    floor: [f32; 4],
}

/// What the frame adds to the room's light: the lights, the background and which bodies cast.
pub struct Scene<'a> {
    pub lights: &'a [Light],
    pub background: [f32; 4],
    /// [`caster_key`](super::renderer::caster_key) of the casters, so a face turning glass or solid bakes again.
    pub casters: u64,
    pub emitters: &'a [Emitter],
}

#[derive(Clone, Copy, PartialEq)]
struct Baked {
    scene_revision: u64,
    key: [u32; 3],
    shadows: bool,
    floor: bool,
    placed: Option<studio_look::Place>,
    casters: u64,
}

pub struct StudioGpu {
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    key_bake: (wgpu::Buffer, wgpu::BindGroup),
    contact_bake: (wgpu::Buffer, wgpu::BindGroup),
    key_pipeline: wgpu::RenderPipeline,
    contact_pipeline: [wgpu::RenderPipeline; 2],
    sky_bake: (wgpu::Buffer, wgpu::BindGroup),
    sky_pipeline: wgpu::RenderPipeline,
    body: wgpu::RenderPipeline,
    glass_tint: wgpu::RenderPipeline,
    glass_light: wgpu::RenderPipeline,
    floor: wgpu::RenderPipeline,
    refract: super::refract::RefractGpu,
    wear_map: super::wear_map::WearMap,
    /// None when FUNDACAD_REALTIME_AO=0, so a GPU that cannot draw its float buffers never builds them.
    ao: Option<super::ao::AoGpu>,
    ao_open: wgpu::TextureView,
    ao_shown: bool,
    no_map: wgpu::TextureView,
    /// The 2048 key map, made only once shadows are first asked for.
    key_map: Option<wgpu::TextureView>,
    /// The glass casters' depth from the key, made with the key map.
    glass_map: Option<wgpu::TextureView>,
    contact: wgpu::TextureView,
    /// The share of the sky the model hides from each floor point, baked from the contact map's heights.
    sky: wgpu::TextureView,
    compare: wgpu::Sampler,
    linear: wgpu::Sampler,
    env: wgpu::Texture,
    env_view: wgpu::TextureView,
    env_smp: wgpu::Sampler,
    env_room: Option<EnvKey>,
    env_waiting: bool,
    bind_group: wgpu::BindGroup,
    written: Option<StudioUniforms>,
    baked: Option<Baked>,
    bake_layout: wgpu::BindGroupLayout,
    lamp_uniforms: wgpu::Buffer,
    lamp_none: wgpu::TextureView,
    lamp_maps: Option<LampMaps>,
    /// A bake uniform per layer, as all the layers draw in one submit.
    lamp_bakes: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    lamp_written: Option<LampShadowUniforms>,
    lamp_baked: Option<lamp_shadows::Baked>,
    /// None when FUNDACAD_REALTIME_REFLECTIONS=0 or its pipelines did not build.
    reflect: Option<super::reflect::ReflectGpu>,
    reflect_none: wgpu::TextureView,
    /// The light the floor's mirror and the probes' capture draw with: no occlusion, march, gather or mirror of the
    /// main view.
    mirror_group: wgpu::BindGroup,
    area_uniforms: wgpu::Buffer,
    ltc: wgpu::TextureView,
    /// The material graphs' pictures and the atlas they came from.
    pictures: (u64, wgpu::TextureView),
    /// The shader and the tables built with the area lights.
    area_lit: bool,
    area_written: Option<AreaUniforms>,
    area_lamps: Option<(Vec<Light>, area_lights::LampRows)>,
    /// None when FUNDACAD_REALTIME_BOUNCE=0 or its pipelines did not build.
    bounce: Option<super::bounce::BounceGpu>,
    probe_grid: wgpu::Buffer,
}

struct LampMaps {
    array: wgpu::TextureView,
    layers: Vec<wgpu::TextureView>,
}

impl LampMaps {
    fn new(device: &wgpu::Device, count: u32) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("realtime lamp maps"),
            size: wgpu::Extent3d { width: lamp_shadows::MAP, height: lamp_shadows::MAP, depth_or_array_layers: count },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: MAP_DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let array = texture.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });
        let layers = (0..count)
            .map(|i| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: i,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        Self { array, layers }
    }
}

/// Each caster's [`Caster::at`] as the instance [`draw_casters`] draws it with, one spare as a buffer may not be empty.
fn places(device: &wgpu::Device, casters: &[Caster<'_>]) -> wgpu::Buffer {
    let rows: Vec<[f32; 3]> = casters.iter().map(|c| c.at.to_array()).chain([[0.0; 3]]).collect();
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("studio caster places"),
        contents: bytemuck::cast_slice(&rows),
        usage: wgpu::BufferUsages::VERTEX,
    })
}

fn draw_casters(pass: &mut wgpu::RenderPass<'_>, casters: &[Caster<'_>], places: &wgpu::Buffer, glass: bool) {
    pass.set_vertex_buffer(1, places.slice(..));
    for (k, c) in (0u32..).zip(casters).filter(|(_, c)| c.count > 0 && c.glass == glass) {
        pass.set_vertex_buffer(0, c.vertices.slice());
        pass.set_index_buffer(c.indices.slice(), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(c.first..c.first + c.count, 0, k..k + 1);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EnvStep {
    Keep,
    Upload,
    Wait,
}

/// The room, or the imported panorama's look that lights in its place.
pub(crate) type EnvKey = (Room, Option<PanoLook>);

/// True while the map uploaded may stand in for the one wanted: the same panorama, turned or exposed anew, bakes.
pub(crate) fn env_stands_in(uploaded: Option<EnvKey>, want: EnvKey) -> bool {
    match (uploaded, want) {
        (Some(u), w) if u == w => true,
        (Some((_, Some(u))), (_, Some(w))) => u.id == w.id,
        _ => false,
    }
}

pub(crate) fn env_step<T: PartialEq>(uploaded: Option<T>, want: T, ready: bool) -> EnvStep {
    match (uploaded == Some(want), ready) {
        (true, _) => EnvStep::Keep,
        (false, true) => EnvStep::Upload,
        (false, false) => EnvStep::Wait,
    }
}

fn square(
    device: &wgpu::Device,
    label: &str,
    side: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// The LTC tables as a two layer array, or a blank one and false when they did not build.
fn ltc_tables(device: &wgpu::Device, queue: &wgpu::Queue, on: bool) -> (wgpu::TextureView, bool) {
    let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let side = if on { area_lights::LTC_SIZE } else { 1 };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("realtime ltc"),
        size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 2 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    if on {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            area_lights::LTC,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(side * 8), rows_per_image: Some(side) },
            wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 2 },
        );
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    if let Some(error) = super::ao::popped(internal).or(super::ao::popped(validation)) {
        log::warn!("realtime area lights are off, their tables did not build: {error}");
        return if on { ltc_tables(device, queue, false) } else { (view, false) };
    }
    (view, on)
}

fn entry(binding: u32, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty, count: None }
}

fn uniform_buffer(device: &wgpu::Device, label: &str, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl StudioGpu {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        main: &wgpu::BindGroupLayout,
        body: &wgpu::BindGroupLayout,
        targets: Targets,
    ) -> Self {
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("studio"),
            entries: &[
                entry(0, uniform),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
                entry(
                    9,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    3,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(4, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(
                    5,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(6, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(
                    7,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    8,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(10, uniform),
                entry(
                    11,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
                entry(
                    12,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    13,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(14, uniform),
                entry(
                    15,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                ),
                entry(
                    16,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    17,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(18, uniform),
                fundacad_tracer::pictures_entry(19, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let maps = map_format(targets.float);
        let bake_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("studio bake"),
            entries: &[entry(0, uniform)],
        });
        let bake = |label| {
            let buffer = uniform_buffer(device, label, std::mem::size_of::<Bake>());
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: &bake_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
            });
            (buffer, group)
        };
        let key_bake = bake("studio key bake");
        let contact_bake = bake("studio contact bake");

        let bake_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("studio bake"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shadow.wgsl").into()),
        });
        let bake_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("studio bake"),
            bind_group_layouts: &[Some(&bake_layout)],
            immediate_size: 0,
        });
        let positions = [
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: 12,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![1 => Float32x3],
            }),
        ];
        super::turns::next();
        let key_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("studio key bake"),
            layout: Some(&bake_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &bake_module,
                entry_point: Some("vs_bake"),
                compilation_options: Default::default(),
                buffers: &positions,
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: MAP_DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 0, slope_scale: 1.5, clamp: 0.0 },
            }),
            multisample: Default::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });
        let contact = |write_mask| {
            super::turns::next();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("studio contact bake"),
                layout: Some(&bake_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &bake_module,
                    entry_point: Some("vs_bake"),
                    compilation_options: Default::default(),
                    buffers: &positions,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &bake_module,
                    entry_point: Some("fs_contact"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: maps,
                        blend: Some(wgpu::BlendState { color: MAX, alpha: MAX }),
                        write_mask,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        // The catcher takes glass for solid as the tracer's does, but its contact, the red channel, is a solid body's.
        let contact_pipeline =
            [contact(wgpu::ColorWrites::ALL), contact(wgpu::ColorWrites::ALL - wgpu::ColorWrites::RED)];
        let sky_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("studio sky bake"),
            entries: &[
                entry(1, uniform),
                entry(
                    2,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(3, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        super::turns::next();
        let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("studio sky bake"),
            layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("studio sky bake"),
                bind_group_layouts: &[Some(&sky_layout)],
                immediate_size: 0,
            })),
            vertex: wgpu::VertexState {
                module: &bake_module,
                entry_point: Some("vs_sky"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &bake_module,
                entry_point: Some("fs_sky"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: maps,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let area_on = area_lights::shader_on();
        let scopes = area_on.then(|| {
            (
                device.push_error_scope(wgpu::ErrorFilter::Validation),
                device.push_error_scope(wgpu::ErrorFilter::Internal),
            )
        });
        let studio_module = |area| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("studio"),
                source: wgpu::ShaderSource::Wgsl(super::renderer::studio_source_on(device, area).into()),
            })
        };
        let mut module = studio_module(area_on);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("studio"),
            bind_group_layouts: &[Some(main), Some(body), Some(&layout)],
            immediate_size: 0,
        });
        let body_buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &Vertex::ATTRIBUTES,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: 4,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![3 => Float32],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: 8,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![4 => Float32x2],
            }),
        ];
        let lit = |module: &wgpu::ShaderModule,
                   label,
                   vs,
                   fs,
                   buffers: &[Option<wgpu::VertexBufferLayout>],
                   write,
                   bias,
                   blend| {
            super::turns::next();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: targets.depth,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias,
                }),
                multisample: wgpu::MultisampleState { count: targets.samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: targets.format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let bodies = |module: &wgpu::ShaderModule| {
            lit(module, "studio bodies", "vs", "fs_studio", &body_buffers, true, Default::default(), None)
        };
        let mut body_pipeline = bodies(&module);
        // The lit bodies build first: should the area lights not build on this device, the whole studio is built
        // without them, as AoGpu::new gives up its occlusion.
        let mut area_lit = area_on;
        if let Some((validation, internal)) = scopes {
            if let Some(error) = super::ao::popped(internal).or(super::ao::popped(validation)) {
                log::warn!("realtime area lights are off, the studio did not build with them: {error}");
                area_lights::fail();
                area_lit = false;
                module = studio_module(false);
                body_pipeline = bodies(&module);
            }
        }
        let glass =
            |label, fs, blend| lit(&module, label, "vs", fs, &body_buffers, false, Default::default(), Some(blend));
        let glass_tint = glass("studio glass tint", "fs_studio_glass_tint", GLASS_TINT);
        let glass_light = glass("studio glass light", "fs_studio_glass_light", GLASS_LIGHT);
        let floor = lit(
            &module,
            "studio floor",
            "vs_floor",
            "fs_floor",
            &[],
            false,
            Default::default(),
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );

        let shared = super::refract::Shared {
            module: &module,
            main,
            body,
            studio: &layout,
            body_buffers: &body_buffers,
            format: targets.format,
            depth: targets.depth,
            samples: targets.samples,
        };
        let refract = super::refract::RefractGpu::new(device, shared);
        let wear_map = super::wear_map::WearMap::new(device, shared);

        let sampled = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let no_map = square(device, "studio no key map", 1, MAP_DEPTH, wgpu::TextureUsages::TEXTURE_BINDING);
        let contact = square(device, "studio contact", CONTACT_MAP, maps, sampled);
        let sky = square(device, "studio floor sky", SKY_MAP, maps, sampled);
        let clamp = wgpu::AddressMode::ClampToEdge;
        let compare = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("studio key"),
            address_mode_u: clamp,
            address_mode_v: clamp,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("studio contact"),
            address_mode_u: clamp,
            address_mode_v: clamp,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let env = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("studio env"),
            size: wgpu::Extent3d { width: studio_env::SIZE.0, height: studio_env::SIZE.1, depth_or_array_layers: 1 },
            mip_level_count: studio_env::MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let env_view = env.create_view(&Default::default());
        let env_smp = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("studio env"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: clamp,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let uniforms = uniform_buffer(device, "studio", std::mem::size_of::<StudioUniforms>());
        let sky_bake = {
            let buffer = uniform_buffer(device, "studio sky bake", std::mem::size_of::<SkyBake>());
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("studio sky bake"),
                layout: &sky_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 1, resource: buffer.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&contact) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&linear) },
                ],
            });
            (buffer, group)
        };
        let reflect = super::reflect::enabled()
            .then(|| {
                super::reflect::ReflectGpu::new(
                    device,
                    super::reflect::Shared {
                        module: &module,
                        main,
                        body,
                        studio: &layout,
                        body_buffers: &body_buffers,
                        format: targets.format,
                    },
                )
            })
            .flatten();
        let reflect_none = super::reflect::none_view(device, queue);
        let bounce = super::bounce::enabled()
            .then(|| {
                super::bounce::BounceGpu::new(
                    device,
                    super::bounce::Shared { module: &module, main, body, studio: &layout, body_buffers: &body_buffers },
                )
            })
            .flatten();
        let probe_grid = super::bounce::grid_buffer(device);
        queue.write_buffer(&probe_grid, 0, bytemuck::bytes_of(&super::bounce::GridUniform::default()));
        let pictures = (0, fundacad_tracer::pictures::upload(device, queue, &Default::default()));
        let ao = super::ao::enabled()
            .then(|| {
                super::ao::AoGpu::new(
                    device,
                    super::ao::Shared {
                        module: &module,
                        main,
                        body,
                        body_buffers: &body_buffers,
                        pictures: &pictures.1,
                    },
                )
            })
            .flatten();
        let ao_open = super::ao::open_view(device, queue);
        let lamp_uniforms = uniform_buffer(device, "realtime lamp shadows", std::mem::size_of::<LampShadowUniforms>());
        queue.write_buffer(&lamp_uniforms, 0, bytemuck::bytes_of(&lamp_shadows::uniforms(&[], 0.0)));
        let lamp_none = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("realtime no lamp map"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: MAP_DEPTH,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
        let area_uniforms = uniform_buffer(device, "realtime area lights", std::mem::size_of::<AreaUniforms>());
        queue.write_buffer(&area_uniforms, 0, bytemuck::bytes_of(&AreaUniforms::default()));
        let (ltc, tables) = ltc_tables(device, queue, area_lit);
        let area_lit = area_lit && tables;
        let group = |ao, reflections| {
            Self::group(
                device,
                &layout,
                &uniforms,
                (&no_map, &no_map),
                &compare,
                (&contact, &sky),
                &linear,
                (&env_view, &env_smp),
                (ao, reflections),
                (&lamp_uniforms, &lamp_none),
                (&area_uniforms, &ltc),
                (&reflect_none, &reflect_none, &probe_grid),
                &pictures.1,
            )
        };
        let bind_group = group(ao.as_ref().and_then(|a| a.view()).unwrap_or(&ao_open), (&reflect_none, &reflect_none));
        let mirror_group = group(&ao_open, (&reflect_none, &reflect_none));
        Self {
            layout,
            uniforms,
            key_bake,
            contact_bake,
            key_pipeline,
            contact_pipeline,
            sky_bake,
            sky_pipeline,
            body: body_pipeline,
            glass_tint,
            glass_light,
            floor,
            refract,
            wear_map,
            ao,
            ao_open,
            ao_shown: true,
            no_map,
            key_map: None,
            glass_map: None,
            contact,
            sky,
            compare,
            linear,
            env,
            env_view,
            env_smp,
            env_room: None,
            env_waiting: false,
            bind_group,
            written: None,
            baked: None,
            bake_layout,
            lamp_uniforms,
            lamp_none,
            lamp_maps: None,
            lamp_bakes: Vec::new(),
            lamp_written: None,
            lamp_baked: None,
            reflect,
            reflect_none,
            mirror_group,
            area_uniforms,
            ltc,
            pictures,
            area_lit,
            area_written: None,
            area_lamps: None,
            bounce,
            probe_grid,
        }
    }

    fn group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniforms: &wgpu::Buffer,
        (key, glass): (&wgpu::TextureView, &wgpu::TextureView),
        compare: &wgpu::Sampler,
        (contact, sky): (&wgpu::TextureView, &wgpu::TextureView),
        linear: &wgpu::Sampler,
        (env, env_smp): (&wgpu::TextureView, &wgpu::Sampler),
        (ao, (ssr, mirror)): (&wgpu::TextureView, (&wgpu::TextureView, &wgpu::TextureView)),
        (lamp_uniforms, lamp_maps): (&wgpu::Buffer, &wgpu::TextureView),
        (area_uniforms, ltc): (&wgpu::Buffer, &wgpu::TextureView),
        (bounce, probes, grid): (&wgpu::TextureView, &wgpu::TextureView, &wgpu::Buffer),
        pictures: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("studio"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(key) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(compare) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(contact) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(linear) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(env) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(env_smp) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(ao) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(sky) },
                wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(glass) },
                wgpu::BindGroupEntry { binding: 10, resource: lamp_uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(lamp_maps) },
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(ssr) },
                wgpu::BindGroupEntry { binding: 13, resource: wgpu::BindingResource::TextureView(mirror) },
                wgpu::BindGroupEntry { binding: 14, resource: area_uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 15, resource: wgpu::BindingResource::TextureView(ltc) },
                wgpu::BindGroupEntry { binding: 16, resource: wgpu::BindingResource::TextureView(bounce) },
                wgpu::BindGroupEntry { binding: 17, resource: wgpu::BindingResource::TextureView(probes) },
                wgpu::BindGroupEntry { binding: 18, resource: grid.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 19, resource: wgpu::BindingResource::TextureView(pictures) },
            ],
        })
    }

    /// Writes the light and bakes the maps again when what they show changed, ahead of the frame on the same queue.
    /// True when any of it changed.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        look: StudioLook,
        bounds: Option<(Vec3, Vec3)>,
        scene_revision: u64,
        casters: &[Caster<'_>],
        bloom_threshold: f32,
        scene: &Scene<'_>,
    ) -> bool {
        let mut changed = false;
        if (look.shadows || look.floor) && self.key_map.is_none() {
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            self.key_map = Some(square(device, "studio key map", KEY_MAP, MAP_DEPTH, usage));
            self.glass_map = Some(square(device, "studio glass key map", KEY_MAP, MAP_DEPTH, usage));
            self.regroup(device);
            self.baked = None;
        }
        let want: EnvKey =
            (look.room, look.pano.map(PanoLook::unturned).filter(|p| super::panorama::held(p.id).is_some()));
        let pano = want.1.and_then(studio_env::pano_ready);
        let levels = match want.1 {
            Some(_) => pano.as_deref().map(Vec::as_slice),
            None => studio_env::ready(look.room),
        };
        let step = env_step(self.env_room, want, levels.is_some());
        match (step, levels) {
            (EnvStep::Upload, Some(levels)) => {
                self.write_env(queue, want, levels);
                changed = true;
            }
            (EnvStep::Wait, _) => match want.1 {
                Some(p) => studio_env::request_pano(p),
                None => studio_env::request(look.room),
            },
            _ => {}
        }
        self.env_waiting = step == EnvStep::Wait && (want.1.is_some() || !studio_env::failed(look.room));
        let mut u = studio_look::uniforms(look, bounds);
        u.catcher[2] = bloom_threshold;
        let [r, g, b, _] = scene.background;
        u.back = [r, g, b, (super::camera::fov_y() * 0.5).tan()];
        (u.lamp_count[0], u.lamps) = studio_lamps::pack(scene.lights);
        u.lamp_count[1] = if env_stands_in(self.env_room, want) { 1.0 } else { 0.0 };
        if self.written != Some(u) {
            queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&u));
            self.written = Some(u);
            changed = true;
        }
        changed |= self.prepare_lamps(device, queue, look, bounds, scene_revision, casters, scene);
        if self.area_lamps.as_ref().is_none_or(|(l, _)| l.as_slice() != scene.lights) {
            self.area_lamps = Some((scene.lights.to_vec(), area_lights::lamp_rows(scene.lights)));
        }
        let lamps = self.area_lamps.as_ref().map_or([[0.0; 4]; studio_lamps::MAX * 3], |(_, r)| *r);
        let area = area_lights::uniforms(self.area_lit, &lamps, scene.emitters);
        if self.area_written != Some(area) {
            queue.write_buffer(&self.area_uniforms, 0, bytemuck::bytes_of(&area));
            self.area_written = Some(area);
            changed = true;
        }
        let baked = Baked {
            scene_revision,
            key: look.key.map(f32::to_bits),
            shadows: look.shadows,
            floor: look.floor,
            placed: look.placed,
            casters: scene.casters,
        };
        if self.baked == Some(baked) {
            return changed;
        }
        self.baked = Some(baked);
        let mut encoder = device.create_command_encoder(&Default::default());
        let places = places(device, casters);
        let draw_some = |pass: &mut wgpu::RenderPass<'_>, glass: bool| draw_casters(pass, casters, &places, glass);
        let draw = |pass: &mut wgpu::RenderPass<'_>| draw_some(pass, false);
        let depth = |view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
            stencil_ops: None,
        };
        if let Some(map) = self.key_map.as_ref().filter(|_| look.shadows || look.floor) {
            let b = Bake { view_proj: u.key_view_proj, floor: [0.0; 4] };
            queue.write_buffer(&self.key_bake.0, 0, bytemuck::bytes_of(&b));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("studio key bake"),
                color_attachments: &[],
                depth_stencil_attachment: Some(depth(map)),
                ..Default::default()
            });
            pass.set_pipeline(&self.key_pipeline);
            pass.set_bind_group(0, &self.key_bake.1, &[]);
            draw(&mut pass);
        }
        if let Some(map) = self.glass_map.as_ref().filter(|_| look.shadows || look.floor) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("studio glass key bake"),
                color_attachments: &[],
                depth_stencil_attachment: Some(depth(map)),
                ..Default::default()
            });
            pass.set_pipeline(&self.key_pipeline);
            pass.set_bind_group(0, &self.key_bake.1, &[]);
            draw_some(&mut pass, true);
        }
        if look.floor {
            let scale = bounds
                .and_then(|(lo, hi)| studio_look::floor_drawn(lo, hi, look.placed))
                .map_or(1.0, studio_look::height_scale);
            let b = Bake { view_proj: u.contact_view_proj, floor: [u.floor[2], u.params[3], scale, 0.0] };
            queue.write_buffer(&self.contact_bake.0, 0, bytemuck::bytes_of(&b));
            let target = |view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })
            };
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("studio contact bake"),
                    color_attachments: &[target(&self.contact)],
                    ..Default::default()
                });
                pass.set_pipeline(&self.contact_pipeline[0]);
                pass.set_bind_group(0, &self.contact_bake.1, &[]);
                draw(&mut pass);
                pass.set_pipeline(&self.contact_pipeline[1]);
                draw_some(&mut pass, true);
            }
            let contact = glam::Mat4::from_cols_array_2d(&u.contact_view_proj);
            let sky = SkyBake {
                contact_view_proj: u.contact_view_proj,
                inverse: contact.inverse().to_cols_array_2d(),
                floor: [u.floor[2], u.catcher[3], scale, SKY_MAP as f32],
            };
            queue.write_buffer(&self.sky_bake.0, 0, bytemuck::bytes_of(&sky));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("studio sky bake"),
                color_attachments: &[target(&self.sky)],
                ..Default::default()
            });
            pass.set_pipeline(&self.sky_pipeline);
            pass.set_bind_group(0, &self.sky_bake.1, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit(Some(encoder.finish()));
        true
    }

    /// Glass stays out of the lamp maps.
    fn prepare_lamps(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        look: StudioLook,
        bounds: Option<(Vec3, Vec3)>,
        scene_revision: u64,
        casters: &[Caster<'_>],
        scene: &Scene<'_>,
    ) -> bool {
        let on = lamp_shadows::enabled() && (look.shadows || look.floor);
        let floor = bounds.filter(|_| look.floor).and_then(|(lo, hi)| studio_look::floor_drawn(lo, hi, look.placed));
        let plan = if on { lamp_shadows::plan(scene.lights, bounds, floor) } else { Vec::new() };
        let count = lamp_shadows::layers(&plan);
        let mut changed = false;
        if count == 0 && self.lamp_maps.is_some() {
            self.lamp_maps = None;
            self.lamp_baked = None;
            self.regroup(device);
        } else if count > self.lamp_maps.as_ref().map_or(0, |m| m.layers.len()) {
            self.lamp_maps = Some(LampMaps::new(device, count as u32));
            self.lamp_baked = None;
            self.regroup(device);
        }
        let mode = if look.shadows { 2.0 } else { 1.0 };
        let u = lamp_shadows::uniforms(&plan, mode);
        if self.lamp_written != Some(u) {
            queue.write_buffer(&self.lamp_uniforms, 0, bytemuck::bytes_of(&u));
            self.lamp_written = Some(u);
            changed = true;
        }
        let Some(maps) = self.lamp_maps.as_ref() else { return changed };
        let baked = lamp_shadows::baked(&plan, scene_revision, scene.casters);
        if self.lamp_baked.as_ref() == Some(&baked) {
            return changed;
        }
        while self.lamp_bakes.len() < count {
            let buffer = uniform_buffer(device, "realtime lamp bake", std::mem::size_of::<Bake>());
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("realtime lamp bake"),
                layout: &self.bake_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
            });
            self.lamp_bakes.push((buffer, group));
        }
        let mut encoder = device.create_command_encoder(&Default::default());
        let places = places(device, casters);
        let views = plan.iter().flat_map(|s| s.views.iter());
        for ((view, target), (buffer, group)) in views.zip(&maps.layers).zip(&self.lamp_bakes) {
            let b = Bake { view_proj: view.to_cols_array_2d(), floor: [0.0; 4] };
            queue.write_buffer(buffer, 0, bytemuck::bytes_of(&b));
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("realtime lamp bake"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: target,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.key_pipeline);
            pass.set_bind_group(0, group, &[]);
            draw_casters(&mut pass, casters, &places, false);
        }
        queue.submit(Some(encoder.finish()));
        self.lamp_baked = Some(baked);
        true
    }

    /// The pictures the material graphs sample. True when they are another set than the last.
    pub fn set_pictures(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        atlas: &fundacad_tracer::pictures::Atlas,
    ) -> bool {
        if self.pictures.0 == atlas.key {
            return false;
        }
        self.pictures = (atlas.key, fundacad_tracer::pictures::upload(device, queue, atlas));
        if let Some(ao) = &mut self.ao {
            ao.set_pictures(device, &self.pictures.1);
        }
        self.regroup(device);
        true
    }

    fn regroup(&mut self, device: &wgpu::Device) {
        let none = &self.reflect_none;
        let b = self.bounce.as_ref();
        let probes = b.and_then(|b| b.volume_view()).unwrap_or(none);
        let group = |ao, reflections, screen| {
            Self::group(
                device,
                &self.layout,
                &self.uniforms,
                (self.key_map.as_ref().unwrap_or(&self.no_map), self.glass_map.as_ref().unwrap_or(&self.no_map)),
                &self.compare,
                (&self.contact, &self.sky),
                &self.linear,
                (&self.env_view, &self.env_smp),
                (ao, reflections),
                (&self.lamp_uniforms, self.lamp_maps.as_ref().map_or(&self.lamp_none, |m| &m.array)),
                (&self.area_uniforms, &self.ltc),
                (screen, probes, &self.probe_grid),
                &self.pictures.1,
            )
        };
        let r = self.reflect.as_ref();
        let reflections =
            (r.and_then(|r| r.ssr_view()).unwrap_or(none), r.and_then(|r| r.mirror_view()).unwrap_or(none));
        let screen = b.and_then(|b| b.screen_view()).unwrap_or(none);
        let ao = self.ao.as_ref().filter(|_| self.ao_shown).and_then(|a| a.view()).unwrap_or(&self.ao_open);
        self.bind_group = group(ao, reflections, screen);
        self.mirror_group = group(&self.ao_open, (none, none), none);
    }

    pub fn bounce(&self) -> Option<&super::bounce::BounceGpu> {
        self.bounce.as_ref()
    }

    /// Sizes the gather's buffer, kept as it is for None, and the probes' cameras to a group 0 of `main` bytes.
    pub fn bounce_resize(&mut self, device: &wgpu::Device, screen: Option<(u32, u32)>, main: usize) {
        if self.bounce.as_mut().is_some_and(|b| b.resize(device, screen, main)) {
            self.regroup(device);
        }
    }

    /// Bakes the next batch of probes for the scene `key` on `grid`, `camera` making each face's group 0 bytes from
    /// its view_proj and eye. True when the volume is whole and swapped in, so the caller rebinds.
    pub fn bounce_bake(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        (key, grid, size): (u64, super::bounce::Grid, u32),
        camera: impl Fn(glam::Mat4, glam::Vec3) -> Vec<u8>,
        draw: impl Fn(&mut wgpu::RenderPass<'_>),
    ) -> bool {
        let Some(b) = self.bounce.as_ref() else { return false };
        let Some((grid, first, n)) = b.next_batch(key, grid, size) else { return false };
        let (near, far) = grid.depth_range();
        let cameras: Vec<Vec<u8>> = (first..first + n)
            .flat_map(|i| {
                let eye = grid.position(i);
                (0..6).map(move |f| (super::bounce::face_view_proj(eye, f, near, far), eye))
            })
            .map(|(vp, eye)| camera(vp, eye))
            .collect();
        b.capture(queue, encoder, first, &cameras, &self.mirror_group, draw);
        b.finish(queue, &self.probe_grid)
    }

    /// Binds the views again after the probes' volume swapped.
    pub fn rebind(&mut self, device: &wgpu::Device) {
        self.regroup(device);
    }

    /// Stops showing the probes, so the look that turned them off draws without them.
    pub fn bounce_off(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) -> bool {
        if self.bounce.as_ref().is_some_and(|b| b.drop_volume(queue, &self.probe_grid)) {
            self.regroup(device);
            return true;
        }
        false
    }

    pub fn reflect(&self) -> Option<&super::reflect::ReflectGpu> {
        self.reflect.as_ref()
    }

    /// Sizes the march's buffer and the floor's mirror, each kept as it is for None, and the mirror's camera to a
    /// group 0 of `main` bytes.
    pub fn reflect_resize(
        &mut self,
        device: &wgpu::Device,
        ssr: Option<(u32, u32)>,
        mirror: Option<(u32, u32)>,
        main: usize,
    ) {
        let Some(r) = self.reflect.as_mut() else { return };
        if mirror.is_some() {
            r.mirror_camera(device, main);
        }
        if r.resize(device, ssr, mirror) {
            self.regroup(device);
        }
    }

    /// The floor's mirror, drawn with `main` as the mirrored camera's group 0 bytes. `ahead` encodes what it reads, that
    /// group 0 given, `draw` is as [`super::reflect::ReflectGpu::mirror`] takes it.
    pub fn mirror(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        main: &[u8],
        ahead: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::BindGroup),
        draw: impl Fn(
            &mut wgpu::RenderPass<'_>,
            &wgpu::RenderPipeline,
            [(u32, &wgpu::BindGroup); 2],
            super::batch::Target<'_>,
        ),
    ) {
        if let Some(r) = &self.reflect {
            r.mirror(queue, encoder, main, &self.mirror_group, ahead, draw);
        }
    }

    pub fn area_lit(&self) -> bool {
        self.area_lit
    }

    /// Whether the bodies read the occlusion, whose last frame would stay on them while nothing draws it anew.
    pub fn show_ao(&mut self, device: &wgpu::Device, on: bool) {
        if std::mem::replace(&mut self.ao_shown, on) != on {
            self.regroup(device);
        }
    }

    /// Sizes the occlusion buffers to a frame of `size` device pixels.
    pub fn ao_resize(&mut self, device: &wgpu::Device, size: (u32, u32)) {
        if self.ao.as_mut().is_some_and(|a| a.resize(device, super::ao::buffer_size(size))) {
            self.regroup(device);
        }
    }

    pub fn ao(&self) -> Option<&super::ao::AoGpu> {
        self.ao.as_ref()
    }

    pub fn ao_mut(&mut self) -> Option<&mut super::ao::AoGpu> {
        self.ao.as_mut()
    }

    /// Gives a picture occlusion buffers of its own, or with `false` frees them and binds the live ones again.
    pub fn ao_picture(&mut self, device: &wgpu::Device, on: bool) {
        let Some(ao) = self.ao.as_mut() else { return };
        if on {
            ao.begin_picture();
        } else {
            ao.end_picture();
        }
        self.regroup(device);
    }

    /// True while the room's map bakes, so the caller draws again to pick it up.
    pub fn env_pending(&self) -> bool {
        self.env_waiting
    }

    fn write_env(&mut self, queue: &wgpu::Queue, key: EnvKey, levels: &[Vec<u16>]) {
        for (level, texels) in levels.iter().enumerate() {
            let (width, height) = studio_env::level_size(level as u32);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.env,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                bytemuck::cast_slice(texels),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 8), rows_per_image: Some(height) },
                wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            );
        }
        self.env_room = Some(key);
    }

    /// A see through body's first pass, which reads [`Self::light`].
    pub fn glass_tint(&self) -> &wgpu::RenderPipeline {
        &self.glass_tint
    }

    pub fn glass_light(&self) -> &wgpu::RenderPipeline {
        &self.glass_light
    }

    pub fn wear_map(&self) -> &super::wear_map::WearMap {
        &self.wear_map
    }

    pub fn wear_map_mut(&mut self) -> &mut super::wear_map::WearMap {
        &mut self.wear_map
    }

    pub fn refract(&self) -> &super::refract::RefractGpu {
        &self.refract
    }

    pub fn refract_mut(&mut self) -> &mut super::refract::RefractGpu {
        &mut self.refract
    }

    /// The lit bodies' pipeline, which reads [`Self::light`].
    pub fn bodies(&self) -> &wgpu::RenderPipeline {
        &self.body
    }

    /// The light the bodies and see through ones read at group 2.
    pub fn light(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }

    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// The light at group 2, for the bloom's own draw of the bodies.
    pub fn bind(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_bind_group(2, &self.bind_group, &[]);
    }

    /// The catcher, drawn before the bodies with group 0 and a body group 1 bound.
    pub fn draw_floor(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.floor);
        pass.set_bind_group(2, &self.bind_group, &[]);
        pass.draw(0..6, 0..1);
    }
}
