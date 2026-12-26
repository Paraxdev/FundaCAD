//! The Realtime view's still frame accumulation: while the view holds still each frame draws the scene moved by a
//! subpixel offset and blends it into a history at 1/(n+1), so edges and soft light settle as in a traced picture.
//! The overlays draw over the history afterwards and never enter it.

#[cfg(test)]
#[path = "jitter_tests.rs"]
mod tests;

use glam::{Mat4, Vec2, Vec3};
use gpui_wgpu::wgpu;

/// Frames blended before the view counts as settled, as many as the occlusion takes.
pub const FRAMES: u32 = super::ao::FRAMES;
pub const HISTORY: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// FUNDACAD_REALTIME_ACCUM=0 turns it off, for measuring.
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FUNDACAD_REALTIME_ACCUM").map_or(true, |v| v != "0"))
}

fn halton(mut i: u32, base: u32) -> f32 {
    let (mut f, mut r) = (1.0, 0.0);
    while i > 0 {
        f /= base as f32;
        r += f * (i % base) as f32;
        i /= base;
    }
    r
}

/// Frame n's offset in pixels, within half a pixel each way and none at n = 0, so the first frame is the plain one.
pub fn offset(n: u32) -> Vec2 {
    if n == 0 {
        return Vec2::ZERO;
    }
    Vec2::new(halton(n, 2) - 0.5, halton(n, 3) - 0.5)
}

/// `view_proj` moved by `offset` pixels in a frame of `size` device pixels, y down as the pixels go.
pub fn jittered(view_proj: Mat4, offset: Vec2, size: (u32, u32)) -> Mat4 {
    let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
    Mat4::from_translation(Vec3::new(offset.x * 2.0 / w, -offset.y * 2.0 / h, 0.0)) * view_proj
}

/// Counts the frames blended into the history since what the frame shows last changed.
#[derive(Default)]
pub struct Counter {
    live: bool,
    frames: u32,
}

impl Counter {
    /// The index of a frame drawn from the `same` view and scene as the last, None once every frame is blended.
    pub fn step(&mut self, same: bool) -> Option<u32> {
        if !same || !self.live {
            self.live = true;
            self.frames = 0;
        }
        if self.frames >= FRAMES {
            return None;
        }
        self.frames += 1;
        Some(self.frames - 1)
    }

    /// After a moving frame the temporal filter (taa.rs) resolved, so a still view goes on from `from` and keeps
    /// the history at that many frames' weight.
    pub fn warm(&mut self, from: u32) {
        self.live = true;
        self.frames = from.min(FRAMES);
    }

    pub fn converging(&self) -> bool {
        self.live && self.frames < FRAMES
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// The blend of a frame into the history and the history's copy back under the overlays.
pub struct AccumGpu {
    layout: wgpu::BindGroupLayout,
    blend: wgpu::RenderPipeline,
    blit: wgpu::RenderPipeline,
}

impl AccumGpu {
    /// `format`, `depth` and `samples` are the main pass's, which the copy back draws into.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat, depth: wgpu::TextureFormat, samples: u32) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("realtime accumulation"),
            source: wgpu::ShaderSource::Wgsl(include_str!("jitter.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("realtime accumulation"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("realtime accumulation"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |label, format, blend, depth_stencil, samples| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil,
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let mix = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Constant,
            dst_factor: wgpu::BlendFactor::OneMinusConstant,
            operation: wgpu::BlendOperation::Add,
        };
        let blend = pipeline("realtime blend", HISTORY, Some(wgpu::BlendState { color: mix, alpha: mix }), None, 1);
        let blit = pipeline(
            "realtime history",
            format,
            None,
            Some(wgpu::DepthStencilState {
                format: depth,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            samples,
        );
        Self { layout, blend, blit }
    }

    pub fn history(device: &wgpu::Device, size: (u32, u32)) -> wgpu::TextureView {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("realtime history"),
                size: wgpu::Extent3d { width: size.0.max(1), height: size.1.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: HISTORY,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
            .create_view(&Default::default())
    }

    fn group(&self, device: &wgpu::Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realtime accumulation"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) }],
        })
    }

    /// Blends frame `n` from `scene` into `history`.
    pub fn blend(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        scene: &wgpu::TextureView,
        history: &wgpu::TextureView,
        n: u32,
    ) {
        let group = self.group(device, scene);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("realtime blend"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: history,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        let w = 1.0 / (n as f64 + 1.0);
        pass.set_blend_constant(wgpu::Color { r: w, g: w, b: w, a: w });
        pass.set_pipeline(&self.blend);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Draws `history` over the whole pass, leaving its depth to the overlays.
    pub fn draw_history(&self, device: &wgpu::Device, pass: &mut wgpu::RenderPass<'_>, history: &wgpu::TextureView) {
        let group = self.group(device, history);
        pass.set_pipeline(&self.blit);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    }
}
