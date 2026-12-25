//! The look of the bodies that wear, worked out once a pixel ahead of the scene (wear_map.wgsl): their shape as one
//! sample a pixel sees it, then each draw's material graph with its wear over that. The lit bodies read it back.

#[cfg(test)]
#[path = "wear_map_tests.rs"]
mod tests;

use glam::{Mat4, Vec2, Vec3};
use gpui_wgpu::wgpu;

const PLACE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const FACING: wgpu::TextureFormat = wgpu::TextureFormat::Rg32Uint;
const LOOK: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Uint;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Whose view a map holds.
#[derive(Clone, Copy)]
pub enum Eye {
    Camera,
    /// The camera seen in the catcher floor, reflect.rs's mirror.
    Floor,
}

/// x, y, width and height in device pixels.
pub type Rect = [u32; 4];

/// What tells one draw's pixels from another's, exact in an f32 and never 0. It changes with the edges' `revision`.
pub fn number(revision: u32, slot: usize) -> f32 {
    ((revision % 1024) << 13 | (slot as u32 % 8191 + 1)) as f32
}

/// The pixels a box may show in, None for none. A box that reaches behind the eye may show anywhere.
pub fn rect(view_proj: Mat4, (lo, hi): (Vec3, Vec3), (w, h): (u32, u32)) -> Option<Rect> {
    let size = Vec2::new(w as f32, h as f32);
    let (mut from, mut to) = (Vec2::INFINITY, Vec2::NEG_INFINITY);
    for i in 0..8 {
        let at = Vec3::new([lo.x, hi.x][i & 1], [lo.y, hi.y][i >> 1 & 1], [lo.z, hi.z][i >> 2]);
        let c = view_proj * at.extend(1.0);
        if c.w <= 1e-6 {
            return Some([0, 0, w, h]);
        }
        let p = (Vec2::new(c.x, -c.y) / c.w * 0.5 + Vec2::splat(0.5)) * size;
        (from, to) = (from.min(p), to.max(p));
    }
    // A pixel for the frame's jitter and one for the pixels around that a sliver reads.
    let from = (from.floor() - 2.0).clamp(Vec2::ZERO, size);
    let to = (to.ceil() + 2.0).clamp(Vec2::ZERO, size);
    let wide = to - from;
    (wide.x > 0.0 && wide.y > 0.0).then_some([from.x as u32, from.y as u32, wide.x as u32, wide.y as u32])
}

struct Sized {
    size: (u32, u32),
    shape: [wgpu::TextureView; 3],
    look: wgpu::TextureView,
    shape_group: wgpu::BindGroup,
    look_group: wgpu::BindGroup,
}

struct Pipelines {
    /// By [`Eye`].
    shape: [wgpu::RenderPipeline; 2],
    look: wgpu::RenderPipeline,
    /// By [`Eye`].
    bodies: [wgpu::RenderPipeline; 2],
    shape_layout: wgpu::BindGroupLayout,
    look_layout: wgpu::BindGroupLayout,
}

pub struct WearMap {
    pipelines: Option<Pipelines>,
    /// By [`Eye`].
    sized: [Option<Sized>; 2],
    /// Tests compare the scene with and without the map.
    #[cfg(test)]
    pub off: bool,
}

fn layout(device: &wgpu::Device, entries: &[(u32, wgpu::TextureSampleType)]) -> wgpu::BindGroupLayout {
    let entries: Vec<_> = entries
        .iter()
        .map(|&(binding, sample_type)| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        })
        .collect();
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("wear map"), entries: &entries })
}

impl Pipelines {
    fn new(device: &wgpu::Device, s: super::refract::Shared<'_>) -> Self {
        let shape_layout = layout(
            device,
            &[(40, wgpu::TextureSampleType::Float { filterable: false }), (41, wgpu::TextureSampleType::Uint)],
        );
        let look_layout = layout(device, &[(42, wgpu::TextureSampleType::Uint)]);
        let pipeline = |label,
                        (vs, buffers): (_, &[Option<wgpu::VertexBufferLayout<'_>>]),
                        fs,
                        groups: &[Option<&wgpu::BindGroupLayout>],
                        depth: Option<(wgpu::TextureFormat, wgpu::CompareFunction)>,
                        samples,
                        formats: &[wgpu::TextureFormat]| {
            let targets: Vec<_> = formats
                .iter()
                .map(|&format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL }))
                .collect();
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
                    buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: depth.map(|(format, compare)| wgpu::DepthStencilState {
                    format,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: s.module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let (main, body, studio) = (Some(s.main), Some(s.body), Some(s.studio));
        use wgpu::CompareFunction::{Less, LessEqual};
        let shape = |fs, groups: &[_]| {
            pipeline("wear shape", ("vs", s.body_buffers), fs, groups, Some((DEPTH, Less)), 1, &[PLACE, FACING])
        };
        let bodies = |fs, depth, samples| {
            let groups = [main, body, studio, Some(&look_layout)];
            pipeline("studio worn bodies", ("vs", s.body_buffers), fs, &groups, Some(depth), samples, &[s.format])
        };
        Pipelines {
            shape: [shape("fs_wear_shape", &[main, body]), shape("fs_mirror_shape", &[main, body, studio])],
            look: pipeline(
                "wear look",
                ("vs_wear_look", &[]),
                "fs_wear_look",
                &[main, body, studio, Some(&shape_layout)],
                None,
                1,
                &[LOOK],
            ),
            bodies: [
                bodies("fs_studio_worn", (s.depth, LessEqual), s.samples),
                bodies("fs_mirror_worn", (super::reflect::MIRROR_DEPTH, Less), 1),
            ],
            shape_layout,
            look_layout,
        }
    }
}

impl WearMap {
    /// Where a pipeline does not build on this device the bodies work their wear out themselves.
    pub fn new(device: &wgpu::Device, shared: super::refract::Shared<'_>) -> Self {
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let pipelines = Pipelines::new(device, shared);
        let error = super::ao::popped(internal).or(super::ao::popped(validation));
        if let Some(error) = &error {
            log::warn!("the wear map is off, its pipelines did not build: {error}");
        }
        WearMap {
            pipelines: error.is_none().then_some(pipelines),
            sized: [None, None],
            #[cfg(test)]
            off: false,
        }
    }

    pub fn ready(&self) -> bool {
        #[cfg(test)]
        if self.off {
            return false;
        }
        self.pipelines.is_some()
    }

    /// Sizes the map of `eye`, or frees it with None.
    pub fn resize(&mut self, device: &wgpu::Device, eye: Eye, size: Option<(u32, u32)>) {
        let sized = &mut self.sized[eye as usize];
        let (Some(p), Some(size)) = (&self.pipelines, size) else {
            *sized = None;
            return;
        };
        if sized.as_ref().is_some_and(|s| s.size == size) {
            return;
        }
        let texture = |label, format| {
            let sampled = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: sampled,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let shape = [texture("wear place", PLACE), texture("wear facing", FACING), texture("wear depth", DEPTH)];
        let look = texture("wear look", LOOK);
        let group = |layout, views: &[(u32, &wgpu::TextureView)]| {
            let entries: Vec<_> = views
                .iter()
                .map(|&(binding, v)| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) })
                .collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("wear map"), layout, entries: &entries })
        };
        let shape_group = group(&p.shape_layout, &[(40, &shape[0]), (41, &shape[1])]);
        let look_group = group(&p.look_layout, &[(42, &look)]);
        *sized = Some(Sized { size, shape, look, shape_group, look_group });
    }

    /// `shapes` draws the wearing bodies, `looks` covers each draw's pixels with its uniforms bound at group 1.
    pub fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        eye: Eye,
        shapes: impl FnOnce(&mut wgpu::RenderPass<'_>),
        looks: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) {
        let (Some(p), Some(s)) = (&self.pipelines, &self.sized[eye as usize]) else { return };
        let cleared = |view| {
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
                label: Some("wear shape"),
                color_attachments: &[cleared(&s.shape[0]), cleared(&s.shape[1])],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &s.shape[2],
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&p.shape[eye as usize]);
            shapes(&mut pass);
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("wear look"),
            color_attachments: &[cleared(&s.look)],
            ..Default::default()
        });
        pass.set_pipeline(&p.look);
        pass.set_bind_group(3, &s.shape_group, &[]);
        looks(&mut pass);
    }

    /// The lit bodies' pipeline for a draw the map holds, with the map bound at group 3 beside the light at group 2.
    pub fn bodies<'a>(&'a self, pass: &mut wgpu::RenderPass<'_>, eye: Eye) -> Option<&'a wgpu::RenderPipeline> {
        let (p, s) = (self.pipelines.as_ref()?, self.sized[eye as usize].as_ref()?);
        pass.set_bind_group(3, &s.look_group, &[]);
        Some(&p.bodies[eye as usize])
    }
}
