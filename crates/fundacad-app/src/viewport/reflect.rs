//! Realtime reflections: a screen space march over the occlusion prepass (ao.rs) that reads what a ray meets from the
//! still frame history (jitter.rs), one GGX sampled ray a pixel each still frame so the history converges to a glossy
//! reflection, the prefiltered room standing in where a ray misses. The catcher floor reflects a mirrored draw of the
//! model. studio.wgsl reads the march as `ssr_map` and the mirror as `mirror_map`.

#[cfg(test)]
#[path = "reflect_tests.rs"]
mod tests;

use glam::{Mat4, Vec2, Vec3};
use gpui_wgpu::wgpu;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};

use super::batch::Target;

/// Steps along a ray, then halvings round the step that met a surface.
pub const STEPS: u32 = 24;
pub const REFINE: u32 = 5;
/// Roughness up to which a ray counts fully, and from which the room alone reflects.
pub const ROUGH_FULL: f32 = 0.25;
pub const ROUGH_NONE: f32 = 0.5;
/// A moving view marches the mirror direction alone, so only finishes sharper than this reflect then.
pub const MOVING_ROUGH: f32 = 0.2;
/// The longest ray and how far behind a surface a ray still meets it, as shares of the model's diagonal.
pub const REACH: f32 = 1.0;
pub const THICKNESS: f32 = 0.015;
/// How far off the surface it met a ray may be, as a share of the thickness, before it only passed behind it.
pub const OFF: f32 = 0.02;
/// The share of the screen at each edge over which a hit fades to the room.
pub const EDGE: f32 = 0.06;
/// The brightest tone mapped peak [`unneutral`] undoes: a clipped highlight would come back near 58 times the light,
/// this caps it near 3.4.
pub const TOP: f32 = 0.98;

const SSR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
pub(super) const MIRROR_DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// FUNDACAD_REALTIME_REFLECTIONS=0 turns the march and the floor's mirror off.
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FUNDACAD_REALTIME_REFLECTIONS").map_or(true, |v| v != "0"))
}

/// The floor's mirror draws at half the frame, its glossy taps blur it anyway.
pub fn mirror_size((w, h): (u32, u32)) -> (u32, u32) {
    (w.div_ceil(2).max(1), h.div_ceil(2).max(1))
}

/// The reflection in the plane z = `z`.
pub fn mirror(z: f32) -> Mat4 {
    Mat4::from_translation(Vec3::new(0.0, 0.0, 2.0 * z)) * Mat4::from_scale(Vec3::new(1.0, 1.0, -1.0))
}

/// shader.wgsl's `neutral`, for tests.
pub fn neutral(c: Vec3) -> Vec3 {
    let start = 0.8 - 0.04;
    let x = c.min_element();
    let offset = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
    let c = c - Vec3::splat(offset);
    let peak = c.max_element();
    if peak < start {
        return c;
    }
    let d = 1.0 - start;
    let new_peak = 1.0 - d * d / (peak + d - start);
    let c = c * (new_peak / peak);
    let g = 1.0 - 1.0 / (0.15 * (peak - new_peak) + 1.0);
    c + (Vec3::splat(new_peak) - c) * g
}

/// The CPU twin of hdr.wgsl's `unneutral`: the light a tone mapped colour came from, its desaturation left in.
pub fn unneutral(o: Vec3) -> Vec3 {
    let (start, d) = (0.76, 0.24);
    let mut c = o;
    let peak = c.max_element();
    if peak >= start {
        let np = peak.min(TOP);
        c *= (d * d / (1.0 - np) - d + start) / peak;
    }
    let x = c.min_element();
    let offset = if x < 0.04 {
        let x = x.max(0.0);
        (x / 6.25).sqrt() - x
    } else {
        0.04
    };
    c + Vec3::splat(offset)
}

/// The CPU twin of reflect.wgsl's `lobe`: a direction off `n` with a GGX distributed half vector for `xi` in the unit
/// square, None below the surface.
pub fn lobe(n: Vec3, v: Vec3, rough: f32, xi: Vec2) -> Option<Vec3> {
    let a = rough * rough;
    let cos_t = ((1.0 - xi.x) / (1.0 + (a * a - 1.0) * xi.x)).max(0.0).sqrt();
    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
    let phi = 2.0 * PI * xi.y;
    let up = if n.z.abs() < 0.999 { Vec3::Z } else { Vec3::X };
    let t = up.cross(n).normalize();
    let b = n.cross(t);
    let h = t * (sin_t * phi.cos()) + b * (sin_t * phi.sin()) + n * cos_t;
    let l = h * (2.0 * v.dot(h)) - v;
    (l.dot(n) > 0.0).then_some(l)
}

pub fn edge_fade(uv: Vec2) -> f32 {
    let e = uv.x.min(1.0 - uv.x).min(uv.y.min(1.0 - uv.y));
    smoothstep(0.0, EDGE, e)
}

fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The camera and the ray's limits as the march needs them, in world space.
#[derive(Clone, Copy)]
pub struct View {
    pub view_proj: Mat4,
    pub eye: Vec3,
    /// Toward the eye, the depth axis when `ortho`.
    pub axis: Vec3,
    pub ortho: bool,
    pub size: Vec2,
    pub reach: f32,
    pub thickness: f32,
}

impl View {
    fn depth(&self, p: Vec3) -> f32 {
        if self.ortho {
            (self.eye - p).dot(self.axis)
        } else {
            (p - self.eye).length()
        }
    }

    fn px(&self, c: glam::Vec4) -> Vec2 {
        (Vec2::new(c.x, c.y) / c.w * Vec2::new(0.5, -0.5) + Vec2::splat(0.5)) * self.size
    }
}

/// What a ray met: a pixel and how far to trust it, 0 on a miss. Up to `clear` mm it was seen to meet nothing, and from
/// `blocked` on, when above 0, something whose light the frame does not show is in its way.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Met {
    pub px: Vec2,
    pub trust: f32,
    pub clear: f32,
    pub blocked: f32,
}

/// `Met::clear` of a ray that met nothing along all its length, past every scene and within a half float.
pub const FAR: f32 = 6e4;

/// The CPU twin of reflect.wgsl's `march` from `p` along `dir`. `at` gives a pixel's world position and normal, None for the background.
pub fn march(
    view: &View,
    p: Vec3,
    n: Vec3,
    dir: Vec3,
    jitter: f32,
    at: impl Fn(i32, i32) -> Option<(Vec3, Vec3)>,
) -> Met {
    let p0 = p + n * view.thickness * 0.1;
    let mut len = view.reach;
    let c0 = view.view_proj * p0.extend(1.0);
    let mut c1 = view.view_proj * (p0 + dir * len).extend(1.0);
    let near = c0.w * 0.01;
    if !view.ortho && c1.w < near {
        len *= (c0.w - near) / (c0.w - c1.w);
        c1 = view.view_proj * (p0 + dir * len).extend(1.0);
    }
    let s0 = view.px(c0);
    let d = view.px(c1) - s0;
    let mut t_end: f32 = 1.0;
    for (s, dd, side) in [(s0.x, d.x, view.size.x), (s0.y, d.y, view.size.y)] {
        if dd > 0.0 {
            t_end = t_end.min((side - s) / dd);
        } else if dd < 0.0 {
            t_end = t_end.min(-s / dd);
        }
    }
    let t_end = t_end.clamp(0.0, 1.0);
    let span = d.length();
    if span * t_end < 1.0 {
        return Met::default();
    }
    let (iw0, iw1) = (1.0 / c0.w, 1.0 / c1.w);
    let (q0, q1) = (p0 * iw0, (p0 + dir * len) * iw1);
    let point = |t: f32| (q0 + (q1 - q0) * t) / (iw0 + (iw1 - iw0) * t);
    let depth_at = |t: f32| view.depth(point(t));
    let dist_at = |t: f32| point(t).distance(p0).min(FAR);
    let sample = |t: f32| {
        let q = s0 + d * t;
        at(q.x.floor() as i32, q.y.floor() as i32)
    };
    let (mut prev, mut prev_depth, mut hit, mut clear) = (0.0, depth_at(0.0), None, None);
    for i in 0..STEPS {
        let t = (t_end * (i as f32 + 1.0 - jitter) / STEPS as f32).max(1.0 / span);
        let depth = depth_at(t);
        let diff = sample(t).map_or(-1.0, |(q, _)| depth - view.depth(q));
        if diff > 0.0 && diff < view.thickness + (depth - prev_depth).abs() {
            hit = Some(t);
            break;
        }
        if diff <= 0.0 {
            prev = t;
        } else if clear.is_none() {
            clear = Some(dist_at(prev));
        }
        prev_depth = depth;
    }
    let Some(hit) = hit else {
        let whole = t_end >= 1.0 && len >= view.reach;
        return Met { clear: clear.unwrap_or(if whole { FAR } else { dist_at(t_end) }), ..Met::default() };
    };
    let (mut lo, mut hi) = (prev, hit);
    for _ in 0..REFINE {
        let m = (lo + hi) * 0.5;
        if sample(m).is_some_and(|(q, _)| depth_at(m) > view.depth(q)) {
            hi = m;
        } else {
            lo = m;
        }
    }
    let px = s0 + d * hi;
    let met = dist_at(hi);
    let clear = clear.unwrap_or(met);
    let Some((q, nh)) = sample(hi) else { return Met { px, clear, ..Met::default() } };
    let slack = point(hi).distance(point(lo)).max(0.5 * met / (span * hi).max(1.0));
    let off = (q - point(hi)).dot(nh).abs() - slack;
    let conf = edge_fade(px / view.size)
        * (1.0 - smoothstep(0.75, 1.0, hi))
        * smoothstep(0.0, 0.25, nh.dot(-dir))
        * (1.0 - smoothstep(view.thickness * OFF, view.thickness * OFF * 2.0, off));
    Met { px, trust: conf, clear, blocked: met }
}

/// reflect.wgsl's uniform.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    /// The view the history was blended from.
    prev_view_proj: [[f32; 4]; 4],
    /// w: 1 for an orthographic view.
    eye: [f32; 4],
    /// w: the longest ray.
    axis: [f32; 4],
    /// The frame index, OFF, the light's gain and 1 when the history holds sRGB encoded values.
    params: [f32; 4],
    /// ROUGH_FULL, ROUGH_NONE, MOVING_ROUGH.
    rough: [f32; 4],
    /// STEPS, REFINE, EDGE and the thickness.
    march: [f32; 4],
}

/// What a frame's march reads.
pub struct Trace<'a> {
    pub view: View,
    pub prev_view_proj: Mat4,
    pub frame: u32,
    pub gain: f32,
    pub decode: bool,
    pub position: &'a wgpu::TextureView,
    pub normal: &'a wgpu::TextureView,
    pub history: &'a wgpu::TextureView,
}

/// Where the studio's module and layouts come from.
pub struct Shared<'a> {
    pub module: &'a wgpu::ShaderModule,
    pub main: &'a wgpu::BindGroupLayout,
    pub body: &'a wgpu::BindGroupLayout,
    pub studio: &'a wgpu::BindGroupLayout,
    pub body_buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
    pub format: wgpu::TextureFormat,
}

struct Mirror {
    size: (u32, u32),
    colour: wgpu::TextureView,
    depth: wgpu::TextureView,
}

pub struct ReflectGpu {
    trace: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    mirror: wgpu::RenderPipeline,
    main: wgpu::BindGroupLayout,
    /// The mirrored camera's group 0, sized on its first write.
    mirror_main: Option<(wgpu::Buffer, wgpu::BindGroup)>,
    format: wgpu::TextureFormat,
    ssr: Option<((u32, u32), wgpu::TextureView)>,
    mirror_target: Option<Mirror>,
    /// Whether the buffers hold anything since they were last cleared.
    ssr_live: AtomicBool,
    mirror_live: AtomicBool,
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    (w, h): (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

/// A 1x1 transparent texture, bound while a buffer is missing.
pub fn none_view(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("realtime no reflection"),
        size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: SSR,
        usage,
        view_formats: &[],
    });
    queue.write_texture(
        t.as_image_copy(),
        &[0u8; 8],
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8), rows_per_image: Some(1) },
        wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
    );
    t.create_view(&Default::default())
}

fn clear_pass(encoder: &mut wgpu::CommandEncoder, label: &str, view: &wgpu::TextureView) {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
        })],
        ..Default::default()
    });
}

impl ReflectGpu {
    /// None, with a log line, when a pipeline does not build on this device, so the studio draws without
    /// reflections rather than losing its frames.
    pub fn new(device: &wgpu::Device, shared: Shared<'_>) -> Option<Self> {
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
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
            label: Some("realtime reflections"),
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
            label: Some("realtime reflections"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(include_str!("reflect.wgsl"), include_str!("srgb.wgsl"), include_str!("hdr.wgsl")).into(),
            ),
        });
        let trace_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("realtime reflections"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        super::turns::next();
        let trace = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("realtime reflections"),
            layout: Some(&trace_layout),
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
                entry_point: Some("fs_reflect"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: SSR,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let mirror_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("realtime floor mirror"),
            bind_group_layouts: &[Some(shared.main), Some(shared.body), Some(shared.studio)],
            immediate_size: 0,
        });
        super::turns::next();
        let mirror = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("realtime floor mirror"),
            layout: Some(&mirror_layout),
            vertex: wgpu::VertexState {
                module: shared.module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: shared.body_buffers,
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: MIRROR_DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: shared.module,
                entry_point: Some("fs_mirror"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: shared.format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("realtime reflections"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if let Some(e) = super::ao::popped(internal).or(super::ao::popped(validation)) {
            log::warn!("realtime reflections are off, their pipelines did not build: {e}");
            return None;
        }
        Some(Self {
            trace,
            layout,
            uniforms,
            mirror,
            main: shared.main.clone(),
            mirror_main: None,
            format: shared.format,
            ssr: None,
            mirror_target: None,
            ssr_live: AtomicBool::new(false),
            mirror_live: AtomicBool::new(false),
        })
    }

    /// Sizes the march's buffer and the mirror to the frame, each left as it is for None. True when a view the
    /// studio binds changed.
    pub fn resize(&mut self, device: &wgpu::Device, ssr: Option<(u32, u32)>, mirror: Option<(u32, u32)>) -> bool {
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let mut changed = false;
        if let Some(size) = ssr.filter(|s| self.ssr.as_ref().is_none_or(|(had, _)| had != s)) {
            self.ssr = Some((size, texture(device, "realtime reflections", size, SSR, drawn)));
            self.ssr_live.store(true, Ordering::Relaxed);
            changed = true;
        }
        if let Some(size) = mirror.filter(|s| self.mirror_target.as_ref().is_none_or(|m| m.size != *s)) {
            self.mirror_target = Some(Mirror {
                size,
                colour: texture(device, "realtime floor mirror", size, self.format, drawn),
                depth: texture(device, "realtime floor mirror depth", size, MIRROR_DEPTH, drawn),
            });
            self.mirror_live.store(true, Ordering::Relaxed);
            changed = true;
        }
        changed
    }

    pub fn ssr_view(&self) -> Option<&wgpu::TextureView> {
        self.ssr.as_ref().map(|(_, v)| v)
    }

    pub fn mirror_view(&self) -> Option<&wgpu::TextureView> {
        self.mirror_target.as_ref().map(|m| &m.colour)
    }

    /// Marches this frame's rays into the buffer studio.wgsl reads.
    pub fn trace(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, t: &Trace<'_>) {
        let Some((_, target)) = &self.ssr else { return };
        let v = &t.view;
        let u = Uniforms {
            view_proj: v.view_proj.to_cols_array_2d(),
            prev_view_proj: t.prev_view_proj.to_cols_array_2d(),
            eye: v.eye.extend(f32::from(u8::from(v.ortho))).into(),
            axis: v.axis.extend(v.reach).into(),
            params: [t.frame as f32, OFF, t.gain, f32::from(u8::from(t.decode))],
            rough: [ROUGH_FULL, ROUGH_NONE, MOVING_ROUGH, 0.0],
            march: [STEPS as f32, REFINE as f32, EDGE, v.thickness],
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&u));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realtime reflections"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(t.position) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(t.normal) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(t.history) },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("realtime reflections"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.trace);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        self.ssr_live.store(true, Ordering::Relaxed);
    }

    /// Makes the mirrored camera's uniform for a group 0 of `len` bytes.
    pub fn mirror_camera(&mut self, device: &wgpu::Device, len: usize) {
        if self.mirror_main.as_ref().is_some_and(|(b, _)| b.size() == len as u64) {
            return;
        }
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("realtime floor mirror"),
            size: len as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realtime floor mirror"),
            layout: &self.main,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
        });
        self.mirror_main = Some((buffer, group));
    }

    /// Draws the model seen through the floor with `main` as its camera's uniforms and `studio` as its light,
    /// `draw` drawing the solid bodies with the pipeline and the groups 0 and 2 it is given.
    pub fn mirror(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        main: &[u8],
        studio: &wgpu::BindGroup,
        ahead: impl FnOnce(&mut wgpu::CommandEncoder, &wgpu::BindGroup),
        draw: impl Fn(&mut wgpu::RenderPass<'_>, &wgpu::RenderPipeline, [(u32, &wgpu::BindGroup); 2], Target<'_>),
    ) {
        let (Some(m), Some((buffer, group))) = (&self.mirror_target, &self.mirror_main) else { return };
        if buffer.size() != main.len() as u64 {
            return;
        }
        queue.write_buffer(buffer, 0, main);
        ahead(encoder, group);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("realtime floor mirror"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &m.colour,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &m.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        let target = Target { colour: &[Some(self.format)], depth: MIRROR_DEPTH, samples: 1 };
        draw(&mut pass, &self.mirror, [(0, group), (2, studio)], target);
        self.mirror_live.store(true, Ordering::Relaxed);
    }

    /// Clears what an earlier frame left, so a frame without a march or a mirror reads none.
    pub fn clear(&self, encoder: &mut wgpu::CommandEncoder, ssr: bool, mirror: bool) {
        if let Some((_, view)) = self.ssr.as_ref().filter(|_| ssr && self.ssr_live.swap(false, Ordering::Relaxed)) {
            clear_pass(encoder, "realtime reflections clear", view);
        }
        if let Some(m) =
            self.mirror_target.as_ref().filter(|_| mirror && self.mirror_live.swap(false, Ordering::Relaxed))
        {
            clear_pass(encoder, "realtime floor mirror clear", &m.colour);
        }
    }
}
