//! The Realtime view's temporal filter while the view moves. The still frame history (jitter.rs) used to start over
//! on every change, so orbiting showed one frame's grain. A frame that differs from the last only by the camera or a
//! Move drag now reprojects the history through the last view and the occlusion prepass's world positions, clips it
//! to this frame's 3x3 neighbourhood in YCoCg and blends this frame in at `ALPHA`. Where the last view saw another
//! surface at the reprojected pixel (a disocclusion, or a body a Move drag carries) the history is dropped. Once the
//! view holds still the 1/(n+1) blend takes over from frame `WARM`, so the filtered history is kept.

#[cfg(test)]
#[path = "taa_tests.rs"]
mod tests;

use glam::{Mat4, Vec2, Vec3};
use gpui_wgpu::wgpu;

/// This frame's share of the history while the view moves.
pub const ALPHA: f32 = 0.1;
/// How many standard deviations of the neighbourhood the history may stray from its mean.
pub const GAMMA: f32 = 1.25;
/// The still frame the 1/(n+1) blend starts at after moving frames, so the history weighs as that many frames: the
/// converged still carries the filtered history at WARM / jitter::FRAMES, 4/32.
pub const WARM: u32 = 4;
/// The jitter offsets a moving view cycles through.
const CYCLE: u32 = 8;
/// The shaders' noise indices a moving view cycles through, kept small for f32 precision.
const NOISE: u32 = 1021;

const POSITION: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;

/// FUNDACAD_REALTIME_TAA=0 starts the history over on every change, as before.
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FUNDACAD_REALTIME_TAA").map_or(true, |v| v != "0"))
}

/// Moving frame `seq`'s jitter offset in pixels.
pub fn offset(seq: u32) -> Vec2 {
    super::jitter::offset(1 + seq % CYCLE)
}

/// Moving frame `seq`'s noise index, never 0, since the reflections march a plain mirror ray at 0.
pub fn noise(seq: u32) -> u32 {
    1 + seq % NOISE
}

pub fn ycocg(c: Vec3) -> Vec3 {
    Vec3::new(0.25 * c.x + 0.5 * c.y + 0.25 * c.z, 0.5 * c.x - 0.5 * c.z, -0.25 * c.x + 0.5 * c.y - 0.25 * c.z)
}

pub fn rgb(c: Vec3) -> Vec3 {
    Vec3::new(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z)
}

/// The box a history value may take, in YCoCg: the neighbourhood's min and max narrowed to `gamma` deviations.
pub fn neighbourhood(taps: &[Vec3; 9], gamma: f32) -> (Vec3, Vec3) {
    let (mut m1, mut m2, mut lo, mut hi) = (Vec3::ZERO, Vec3::ZERO, Vec3::splat(1e9), Vec3::splat(-1e9));
    for c in taps.iter().map(|&t| ycocg(t)) {
        m1 += c;
        m2 += c * c;
        lo = lo.min(c);
        hi = hi.max(c);
    }
    let mean = m1 / 9.0;
    let sigma = (m2 / 9.0 - mean * mean).max(Vec3::ZERO).powf(0.5);
    (lo.max(mean - sigma * gamma), hi.min(mean + sigma * gamma))
}

/// `h` moved toward the box's centre until inside it.
pub fn clip_box(h: Vec3, lo: Vec3, hi: Vec3) -> Vec3 {
    let c = (lo + hi) * 0.5;
    let e = (hi - lo) * 0.5 + Vec3::splat(1e-5);
    let v = h - c;
    let m = (v / e).abs().max_element();
    if m > 1.0 {
        c + v / m
    } else {
        h
    }
}

pub fn catmull_rom(x: f32) -> f32 {
    let a = x.abs();
    if a <= 1.0 {
        (1.5 * a - 2.5) * a * a + 1.0
    } else if a < 2.0 {
        ((-0.5 * a + 2.5) * a - 4.0) * a + 2.0
    } else {
        0.0
    }
}

/// Where `world` showed in the view `prev`, as 0 to 1 across the frame with y down, None behind it or outside.
pub fn reproject(prev: Mat4, world: Vec3) -> Option<Vec2> {
    let c = prev * world.extend(1.0);
    if c.w <= 1e-6 {
        return None;
    }
    let uv = Vec2::new(c.x, c.y) / c.w * Vec2::new(0.5, -0.5) + Vec2::splat(0.5);
    (uv.cmpge(Vec2::ZERO).all() && uv.cmple(Vec2::ONE).all()).then_some(uv)
}

/// What a pixel with no body shows at `uv`: the floor `[z, centre x, centre y, half side]` where the ray meets it,
/// else the far plane.
pub fn backdrop(inv: Mat4, uv: Vec2, floor: Option<[f32; 4]>) -> Vec3 {
    let ndc = Vec2::new(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let near = inv.project_point3(ndc.extend(0.0));
    let far = inv.project_point3(ndc.extend(1.0));
    let d = far - near;
    if let Some([z, cx, cy, half]) = floor.filter(|_| d.z.abs() > 1e-12) {
        let s = (z - near.z) / d.z;
        let p = near + d * s;
        if s > 0.0 && s < 1.0 && (p.x - cx).abs() <= half && (p.y - cy).abs() <= half {
            return p;
        }
    }
    far
}

/// Whether `before`, what the last view saw where `here` reprojects, is the same surface within `pixel`.
pub fn same_surface(here: Vec3, n: Vec3, v: Vec3, before: Vec3, pixel: f32) -> bool {
    let d = before - here;
    d.dot(n).abs() <= 2.0 * pixel && d.length() <= 3.0 * pixel / n.dot(v).abs().max(0.2)
}

/// A pixel's world size per unit of clip w in a frame `height` pixels high: the projection's y scale is the length
/// of the view_proj's second row, the view's rows being unit vectors.
pub fn pixel_scale(view_proj: Mat4, height: f32) -> f32 {
    2.0 / (view_proj.row(1).truncate().length() * height.max(1.0)).max(1e-12)
}

/// The resolve's colour, the CPU twin of taa.wgsl's end: the history clipped to the neighbourhood and blended, or
/// this frame alone where the history was rejected.
pub fn resolve(now: Vec3, taps: &[Vec3; 9], history: Option<Vec3>) -> Vec3 {
    let Some(h) = history else { return now };
    let (lo, hi) = neighbourhood(taps, GAMMA);
    rgb(clip_box(ycocg(h), lo, hi)).lerp(now, ALPHA)
}

/// The camera and floor a resolve reprojects through.
#[derive(Clone, Copy)]
pub struct View {
    pub view_proj: Mat4,
    /// The view the history was blended from.
    pub prev_view_proj: Mat4,
    pub eye: Vec3,
    pub axis: Vec3,
    pub ortho: bool,
    /// [z, centre x, centre y, half side].
    pub floor: Option<[f32; 4]>,
    pub size: (u32, u32),
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    prev: [[f32; 4]; 4],
    inv: [[f32; 4]; 4],
    floor: [f32; 4],
    size: [f32; 4],
    params: [f32; 4],
    eye: [f32; 4],
    axis: [f32; 4],
}

struct Kept {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

fn copy_target(device: &wgpu::Device, label: &str, (w, h): (u32, u32), format: wgpu::TextureFormat) -> Kept {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    Kept { texture, view }
}

fn same_size(c: &Option<Kept>, (w, h): (u32, u32)) -> bool {
    c.as_ref().is_some_and(|c| c.texture.width() == w.max(1) && c.texture.height() == h.max(1))
}

pub struct TaaGpu {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    /// The history as the last frame left it, which the resolve reads while writing the new one.
    colour: Option<Kept>,
    /// The prepass's world positions as the history's view saw them.
    position: Option<Kept>,
}

impl TaaGpu {
    /// None, with a log line, when the pipeline does not build on this device, so moving frames start the history
    /// over as before.
    pub fn new(device: &wgpu::Device) -> Option<Self> {
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("realtime taa"),
            source: wgpu::ShaderSource::Wgsl(concat!(include_str!("taa.wgsl"), include_str!("hdr.wgsl")).into()),
        });
        let texture = |binding| wgpu::BindGroupLayoutEntry {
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
            label: Some("realtime taa"),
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
                texture(1),
                texture(2),
                texture(3),
                texture(4),
                texture(5),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("realtime taa"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("realtime taa"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: super::jitter::HISTORY,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("realtime taa"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if let Some(error) = super::ao::popped(internal).or(super::ao::popped(validation)) {
            log::warn!("realtime moving frames start over, the temporal filter did not build: {error}");
            return None;
        }
        Some(Self { pipeline, layout, uniforms, colour: None, position: None })
    }

    /// Sizes the copies to a frame of `size` with a prepass of `prepass` pixels.
    pub fn resize(&mut self, device: &wgpu::Device, size: (u32, u32), prepass: (u32, u32)) {
        if !same_size(&self.colour, size) {
            self.colour = Some(copy_target(device, "realtime taa history", size, super::jitter::HISTORY));
        }
        if !same_size(&self.position, prepass) {
            self.position = Some(copy_target(device, "realtime taa position", prepass, POSITION));
        }
    }

    /// Keeps the prepass's positions, recorded ahead of the prepass this frame draws over them.
    pub fn keep_prepass(&self, encoder: &mut wgpu::CommandEncoder, position: &wgpu::TextureView) {
        let Some(kept) = &self.position else { return };
        let source = position.texture();
        if source.size() != kept.texture.size() {
            return;
        }
        encoder.copy_texture_to_texture(source.as_image_copy(), kept.texture.as_image_copy(), source.size());
    }

    /// Resolves this frame's `scene` into `history`, read through the prepass's `position` and `normal`.
    #[allow(clippy::too_many_arguments)]
    pub fn resolve(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        view: &View,
        scene: &wgpu::TextureView,
        history: &wgpu::TextureView,
        (position, normal): (&wgpu::TextureView, &wgpu::TextureView),
    ) {
        let (Some(colour), Some(kept)) = (&self.colour, &self.position) else { return };
        let target = history.texture();
        if target.size() != colour.texture.size() {
            return;
        }
        encoder.copy_texture_to_texture(target.as_image_copy(), colour.texture.as_image_copy(), target.size());
        let (w, h) = (view.size.0.max(1) as f32, view.size.1.max(1) as f32);
        let prepass = position.texture().size();
        let u = Uniforms {
            view_proj: view.view_proj.to_cols_array_2d(),
            prev: view.prev_view_proj.to_cols_array_2d(),
            inv: view.view_proj.inverse().to_cols_array_2d(),
            floor: view.floor.unwrap_or([0.0; 4]),
            size: [w, h, prepass.width as f32, prepass.height as f32],
            params: [
                ALPHA,
                GAMMA,
                pixel_scale(view.view_proj, prepass.height as f32),
                pixel_scale(view.prev_view_proj, prepass.height as f32),
            ],
            eye: view.eye.extend(0.0).into(),
            axis: view.axis.extend(if view.ortho { 1.0 } else { 0.0 }).into(),
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&u));
        let entry =
            |binding, view| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(view) };
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realtime taa"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniforms.as_entire_binding() },
                entry(1, scene),
                entry(2, &colour.view),
                entry(3, position),
                entry(4, normal),
                entry(5, &kept.view),
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("realtime taa"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: history,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// The renderer's side of it: the pipeline once built, whether it failed, the moving frame count and the view the
/// occlusion prepass was last drawn from.
#[derive(Default)]
pub struct State {
    pub gpu: Option<TaaGpu>,
    pub failed: bool,
    pub seq: u32,
    pub prepass_view: Option<Mat4>,
}

impl State {
    /// Whether moving frames are filtered at all on this device.
    pub fn on(&self) -> bool {
        enabled() && !self.failed
    }

    /// Builds the pipeline the first time, false when it is off or did not build.
    pub fn ready(&mut self, device: &wgpu::Device) -> bool {
        if !self.on() {
            return false;
        }
        if self.gpu.is_none() {
            self.gpu = TaaGpu::new(device);
            self.failed = self.gpu.is_none();
        }
        self.gpu.is_some()
    }
}
