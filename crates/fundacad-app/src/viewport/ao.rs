//! Horizon based ambient occlusion for the Realtime look: the solid bodies' world position and normal at one sample,
//! then a fullscreen horizon search (ao.wgsl) whose result is blended into a history while the view holds still, each
//! frame turning the search slices, so a few slices a frame converge to a clean occlusion. studio.wgsl reads the
//! history as `ao_map`.

#[cfg(test)]
#[path = "ao_tests.rs"]
mod tests;

use glam::{Mat4, Vec2, Vec3};
use gpui_wgpu::wgpu;
use std::f32::consts::PI;

use super::batch::Target;

/// Frames blended before the view counts as converged and stops asking for more.
pub const FRAMES: u32 = 32;
/// Search slices and steps per side a frame.
pub const SLICES: u32 = 3;
pub const STEPS: u32 = 8;
/// The search radius as a share of the model's bounding diagonal, and its cap as a share of the buffer height.
pub const RADIUS: f32 = 0.15;
pub const MAX_RADIUS_SHARE: f32 = 0.18;
/// The longest side of the occlusion buffers, a larger frame reads them stretched.
pub const MAX_SIDE: u32 = 2048;

const POSITION: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
const NORMAL: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const OCCLUSION: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// FUNDACAD_REALTIME_AO=0 turns the occlusion off, for a weak GPU or to compare against.
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FUNDACAD_REALTIME_AO").map_or(true, |v| v != "0"))
}

/// The occlusion buffers' size for a frame of `size` device pixels.
pub fn buffer_size((w, h): (u32, u32)) -> (u32, u32) {
    let (w, h) = (w.max(1), h.max(1));
    let long = w.max(h);
    if long <= MAX_SIDE {
        return (w, h);
    }
    let shrink = |x: u32| ((u64::from(x) * u64::from(MAX_SIDE) + u64::from(long) / 2) / u64::from(long)).max(1) as u32;
    (shrink(w), shrink(h))
}

/// The scene's shape as the prepass sees it: how many bodies are uploaded, then each body's slots and whether each is
/// glass, which the prepass leaves out.
pub fn shape(bodies: usize, draws: &[Vec<(usize, std::ops::Range<u32>, bool)>]) -> Vec<u32> {
    let mut out = vec![bodies as u32];
    for d in draws {
        out.push(d.len() as u32);
        out.extend(d.iter().map(|(slot, _, glass)| (*slot as u32) << 1 | u32::from(*glass)));
    }
    out
}

/// A 1x1 fully open occlusion, bound while there is no history.
pub fn open_view(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
    let open = texture(device, "studio ao open", (1, 1), OCCLUSION, usage);
    queue.write_texture(
        open.as_image_copy(),
        bytemuck::bytes_of(&0x3c00u16),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(2), rows_per_image: Some(1) },
        wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
    );
    open.create_view(&Default::default())
}

/// What the history was blended from; any change starts it again.
#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub view_proj: [u32; 16],
    pub size: (u32, u32),
    pub scene_revision: u64,
    pub extra: Vec<u32>,
}

impl Key {
    pub fn new(view_proj: Mat4, size: (u32, u32), scene_revision: u64, extra: Vec<u32>) -> Self {
        Self { view_proj: view_proj.to_cols_array().map(f32::to_bits), size, scene_revision, extra }
    }
}

/// The running blend: frame n of a still view weighs 1 / (n + 1), so the history is the mean of every frame so far.
#[derive(Default)]
pub struct Accum {
    key: Option<Key>,
    frames: u32,
    /// Carries the frame index on across a change of key, so a moving view turns the slices every frame for the
    /// temporal filter (taa.rs) to average.
    pub spin: bool,
    turned: u32,
}

impl Accum {
    /// The weight of this frame's occlusion and its index, or None once the history converged for this key.
    pub fn step(&mut self, key: Key) -> Option<(f32, u32)> {
        if self.key.as_ref() != Some(&key) {
            self.turned = if self.spin { (self.turned + self.frames.max(1)) % 1024 } else { 0 };
            self.key = Some(key);
            self.frames = 0;
        }
        if self.frames >= FRAMES {
            return None;
        }
        let n = self.frames;
        self.frames += 1;
        Some((1.0 / (n + 1) as f32, n + self.turned))
    }

    pub fn converging(&self) -> bool {
        self.key.is_some() && self.frames < FRAMES
    }

    pub fn reset(&mut self) {
        self.key = None;
        self.frames = 0;
        self.turned = 0;
    }
}

/// The camera as the search needs it, all in world space.
#[derive(Clone, Copy)]
pub struct View {
    pub view_proj: Mat4,
    pub eye: Vec3,
    /// Toward the eye, used for every pixel when `ortho`.
    pub axis: Vec3,
    pub ortho: bool,
    pub right: Vec3,
    pub up: Vec3,
    pub radius: f32,
    pub size: Vec2,
}

impl View {
    fn to_px(&self, p: Vec3) -> Vec2 {
        let c = self.view_proj * p.extend(1.0);
        (Vec2::new(c.x, c.y) / c.w * Vec2::new(0.5, -0.5) + Vec2::splat(0.5)) * self.size
    }
}

/// Jimenez's interleaved gradient noise.
pub fn noise(px: Vec2) -> f32 {
    (52.982_918 * (px.dot(Vec2::new(0.067_110_56, 0.005_837_15))).fract()).fract()
}

/// The CPU twin of ao.wgsl's `visibility`, for tests: 1 open, toward 0 enclosed. `at` gives a pixel's world position
/// and normal, None for the background.
pub fn visibility(view: &View, px: Vec2, frame: u32, at: impl Fn(i32, i32) -> Option<(Vec3, Vec3)>) -> f32 {
    let Some((p, n)) = at(px.x.floor() as i32, px.y.floor() as i32) else { return 1.0 };
    let v = if view.ortho { view.axis } else { (view.eye - p).normalize() };
    let r_px = (view.to_px(p + view.right * view.radius) - view.to_px(p)).length().min(view.size.y * MAX_RADIUS_SHARE);
    if r_px < 1.0 {
        return 1.0;
    }
    let turn = (noise(px) + frame as f32 * 0.618_034).fract();
    let jitter = (noise(Vec2::new(px.y, px.x) + Vec2::splat(17.0)) + frame as f32 * 0.754_877_7).fract();
    let (mut seen, mut open) = (0.0, 0.0);
    for s in 0..SLICES {
        let phi = (s as f32 + turn) * PI / SLICES as f32;
        let omega = Vec2::new(phi.cos(), -phi.sin());
        let dir = view.right * phi.cos() + view.up * phi.sin();
        let axis = dir.cross(v).normalize();
        let ortho = v.cross(axis);
        let pn = n - axis * n.dot(axis);
        let pl = pn.length();
        if pl < 1e-4 {
            continue;
        }
        let cos_n = (pn.dot(v) / pl).clamp(-1.0, 1.0);
        let ang_n = ortho.dot(pn).signum() * cos_n.acos();
        let low = [(ang_n + PI / 2.0).cos(), (ang_n - PI / 2.0).cos()];
        let mut hc = low;
        for k in 0..STEPS {
            let t = (k as f32 + jitter) / STEPS as f32;
            let off = omega * (t * t * r_px).max(k as f32 + 1.0);
            for (side, sign) in [(0, 1.0), (1, -1.0)] {
                let q = px + off * sign;
                let Some((q, _)) = at(q.x.floor() as i32, q.y.floor() as i32) else { continue };
                let d = q - p;
                let d = d - axis * d.dot(axis);
                let dist = d.length();
                if dist < 1e-6 {
                    continue;
                }
                let fall = (1.0 - dist * dist / (view.radius * view.radius)).clamp(0.0, 1.0);
                let c = low[side] + (d.dot(v) / dist - low[side]) * fall;
                hc[side] = hc[side].max(c);
            }
        }
        let arc = |h: f32| (cos_n + 2.0 * h * ang_n.sin() - (2.0 * h - ang_n).cos()) / 4.0;
        let clampn = |h: f32| ang_n + (h - ang_n).clamp(-PI / 2.0, PI / 2.0);
        let (h0, h1) = (clampn(-hc[1].clamp(-1.0, 1.0).acos()), clampn(hc[0].clamp(-1.0, 1.0).acos()));
        seen += pl * (arc(h0) + arc(h1));
        open += pl * (arc(ang_n - PI / 2.0) + arc(ang_n + PI / 2.0));
    }
    if open <= 0.0 {
        1.0
    } else {
        (seen / open).clamp(0.0, 1.0)
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    /// w: 1 for an orthographic view.
    axis: [f32; 4],
    /// w: the world radius.
    right: [f32; 4],
    /// w: this frame's weight.
    up: [f32; 4],
    /// Frame index, slices, steps and the screen radius cap.
    frame: [f32; 4],
}

struct Buffers {
    size: (u32, u32),
    position: wgpu::TextureView,
    normal: wgpu::TextureView,
    depth: wgpu::TextureView,
    fresh: wgpu::Texture,
    fresh_view: wgpu::TextureView,
    history: wgpu::Texture,
    history_view: wgpu::TextureView,
    group: wgpu::BindGroup,
}

pub struct AoGpu {
    prepass: wgpu::RenderPipeline,
    /// The material pictures a bump or a roughness reads, group 2 of the prepass. The studio's own group 2 holds this
    /// pass's result, so it cannot be bound here.
    pictures: wgpu::BindGroup,
    pictures_layout: wgpu::BindGroupLayout,
    search: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    buffers: Option<Buffers>,
    pub accum: Accum,
    /// The live view's buffers and history while a picture uses buffers of its own.
    kept: Option<(Option<Buffers>, Accum)>,
}

/// Where the studio's shader module and its body vertex layout come from.
pub struct Shared<'a> {
    pub module: &'a wgpu::ShaderModule,
    pub main: &'a wgpu::BindGroupLayout,
    pub body: &'a wgpu::BindGroupLayout,
    pub body_buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    pub pictures: &'a wgpu::TextureView,
}

fn pictures_group(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, view: &wgpu::TextureView) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("studio ao pictures"),
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 19, resource: wgpu::BindingResource::TextureView(view) }],
    })
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    (w, h): (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

/// A popped error scope's error, which native wgpu reports at once.
pub(crate) fn popped(scope: wgpu::ErrorScopeGuard) -> Option<wgpu::Error> {
    let mut pop = std::pin::pin!(scope.pop());
    match std::future::Future::poll(pop.as_mut(), &mut std::task::Context::from_waker(std::task::Waker::noop())) {
        std::task::Poll::Ready(error) => error,
        std::task::Poll::Pending => None,
    }
}

impl AoGpu {
    /// None, with a log line, when a pipeline does not build on this device, so the studio draws without occlusion
    /// rather than losing every frame that would use it.
    pub fn new(device: &wgpu::Device, shared: Shared<'_>) -> Option<Self> {
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let pictures_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("studio ao pictures"),
            entries: &[fundacad_tracer::pictures_entry(19, wgpu::ShaderStages::FRAGMENT)],
        });
        let prepass_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("studio ao prepass"),
            bind_group_layouts: &[Some(shared.main), Some(shared.body), Some(&pictures_layout)],
            immediate_size: 0,
        });
        let target = |format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL });
        super::turns::next();
        let prepass = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("studio ao prepass"),
            layout: Some(&prepass_layout),
            vertex: wgpu::VertexState {
                module: shared.module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: shared.body_buffers,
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
                module: shared.module,
                entry_point: Some("fs_ao_prepass"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &[("REFLECT_ROUGH", if super::reflect::enabled() { 1.0 } else { 0.0 })],
                    ..Default::default()
                },
                targets: &[target(POSITION), target(NORMAL)],
            }),
            multiview_mask: None,
            cache: None,
        });
        let unfiltered = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("studio ao"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                unfiltered(1),
                unfiltered(2),
                unfiltered(3),
            ],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("studio ao"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ao.wgsl").into()),
        });
        let search_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("studio ao"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        super::turns::next();
        let search = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("studio ao"),
            layout: Some(&search_layout),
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
                entry_point: Some("fs_ao"),
                compilation_options: Default::default(),
                targets: &[target(OCCLUSION)],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("studio ao"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if let Some(error) = popped(internal).or(popped(validation)) {
            log::warn!("realtime ambient occlusion is off, its pipelines did not build: {error}");
            return None;
        }
        let pictures = pictures_group(device, &pictures_layout, shared.pictures);
        Some(Self {
            prepass,
            pictures,
            pictures_layout,
            search,
            layout,
            uniforms,
            buffers: None,
            accum: Accum::default(),
            kept: None,
        })
    }

    pub fn set_pictures(&mut self, device: &wgpu::Device, view: &wgpu::TextureView) {
        self.pictures = pictures_group(device, &self.pictures_layout, view);
    }

    /// Sizes the buffers to the frame, true when the history's view changed and the studio has to bind it again.
    pub fn resize(&mut self, device: &wgpu::Device, size: (u32, u32)) -> bool {
        let size = (size.0.max(1), size.1.max(1));
        if self.buffers.as_ref().is_some_and(|b| b.size == size) {
            return false;
        }
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let view = |t: &wgpu::Texture| t.create_view(&Default::default());
        let position =
            view(&texture(device, "studio ao position", size, POSITION, drawn | wgpu::TextureUsages::COPY_SRC));
        let normal = view(&texture(device, "studio ao normal", size, NORMAL, drawn));
        let depth = view(&texture(device, "studio ao depth", size, DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT));
        let fresh = texture(device, "studio ao fresh", size, OCCLUSION, drawn | wgpu::TextureUsages::COPY_SRC);
        let history = texture(
            device,
            "studio ao history",
            size,
            OCCLUSION,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        let (fresh_view, history_view) = (view(&fresh), view(&history));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("studio ao"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&position) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&normal) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&history_view) },
            ],
        });
        self.buffers = Some(Buffers { size, position, normal, depth, fresh, fresh_view, history, history_view, group });
        self.accum.reset();
        true
    }

    /// The prepass's world position and normal with roughness, which reflect.rs marches over.
    pub fn prepass(&self) -> Option<(&wgpu::TextureView, &wgpu::TextureView)> {
        self.buffers.as_ref().map(|b| (&b.position, &b.normal))
    }

    /// The occlusion studio.wgsl reads, None before there is a history.
    pub fn view(&self) -> Option<&wgpu::TextureView> {
        self.buffers.as_ref().map(|b| &b.history_view)
    }

    /// Sets the live buffers and history aside, so a picture of another size neither frees nor restarts them.
    pub fn begin_picture(&mut self) {
        if self.kept.is_none() {
            self.kept = Some((self.buffers.take(), std::mem::take(&mut self.accum)));
        }
    }

    /// Frees the picture's buffers and brings the live ones back.
    pub fn end_picture(&mut self) {
        if let Some((buffers, accum)) = self.kept.take() {
            self.buffers = buffers;
            self.accum = accum;
        }
    }

    /// Records the prepass, `draw` drawing the solid bodies with the pipeline and group 2 it is given, then the search blended into
    /// the history at `weight`.
    pub fn encode(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &View,
        (weight, frame): (f32, u32),
        draw: impl Fn(&mut wgpu::RenderPass<'_>, &wgpu::RenderPipeline, &wgpu::BindGroup, Target<'_>),
    ) {
        let Some(b) = &self.buffers else { return };
        let u = Uniforms {
            view_proj: view.view_proj.to_cols_array_2d(),
            eye: view.eye.extend(0.0).into(),
            axis: view.axis.extend(if view.ortho { 1.0 } else { 0.0 }).into(),
            right: view.right.extend(view.radius).into(),
            up: view.up.extend(weight).into(),
            frame: [frame as f32, SLICES as f32, STEPS as f32, b.size.1 as f32 * MAX_RADIUS_SHARE],
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&u));
        let clear = |view| {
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
                label: Some("studio ao prepass"),
                color_attachments: &[clear(&b.position), clear(&b.normal)],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &b.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            let target = Target { colour: &[Some(POSITION), Some(NORMAL)], depth: DEPTH, samples: 1 };
            draw(&mut pass, &self.prepass, &self.pictures, target);
        }
        super::pass_time::mark(encoder, "prepass");
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("studio ao"),
                color_attachments: &[clear(&b.fresh_view)],
                ..Default::default()
            });
            pass.set_pipeline(&self.search);
            pass.set_bind_group(0, &b.group, &[]);
            pass.draw(0..3, 0..1);
        }
        let (w, h) = b.size;
        encoder.copy_texture_to_texture(
            b.fresh.as_image_copy(),
            b.history.as_image_copy(),
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        super::pass_time::mark(encoder, "occlusion");
    }
}
