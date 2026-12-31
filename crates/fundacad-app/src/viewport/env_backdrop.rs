//! The environment itself behind the model: the panorama at the size it is kept, or the built in room, looked up per
//! pixel by the eye ray and drawn before everything else in the Realtime view.

#[cfg(test)]
#[path = "env_backdrop_tests.rs"]
mod tests;

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError};

#[cfg(test)]
use glam::Vec3;

use gpui_wgpu::wgpu;

use super::camera::Camera;
use super::panorama::{self, Pano};
use super::studio_env::half;
use super::studio_look::StudioLook;
use super::trace::rooms::Room;

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Room(Room),
    Pano(u64),
}

pub fn source_of(look: &StudioLook) -> Source {
    match look.pano.filter(|p| panorama::held(p.id).is_some()) {
        Some(p) => Source::Pano(p.id),
        None => Source::Room(look.room),
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Uniforms {
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub fwd: [f32; 4],
    pub tune: [f32; 4],
}

/// The eye rays of `camera`. An orthographic view has one ray direction, so it looks through the perspective lens it
/// would switch to, as the tracer does.
pub fn uniforms(camera: &Camera, aspect: f32, look: &StudioLook, brightness: f32, encode: bool) -> Uniforms {
    let view = camera.view();
    let tan = (super::camera::fov_y() * 0.5).tan();
    let axis = |i: usize, k: f32| (view.row(i).truncate() * k).extend(0.0).into();
    let gain = match source_of(look) {
        Source::Pano(_) => look.pano.map_or(1.0, |p| p.gain()),
        Source::Room(_) => 1.0,
    };
    Uniforms {
        right: axis(0, tan * aspect),
        up: axis(1, tan),
        fwd: axis(2, -1.0),
        tune: [gain * brightness, look.env_turn() / 360.0, f32::from(encode), 0.0],
    }
}

struct Texels {
    width: u32,
    height: u32,
    rgba: Vec<u16>,
}

fn texels(source: Source, most: u32) -> Option<Texels> {
    let of = |p: &Pano| Texels {
        width: p.width,
        height: p.height,
        rgba: p.rgb.iter().flat_map(|c| [half(c[0]), half(c[1]), half(c[2]), half(1.0)]).collect(),
    };
    Some(match source {
        Source::Room(r) => of(&panorama::of_room(r)),
        Source::Pano(id) => {
            let held = panorama::held(id)?;
            if held.full.width.max(held.full.height) > most {
                of(&panorama::fit(&held.full, most))
            } else {
                of(&held.full)
            }
        }
    })
}

pub struct EnvBackdrop {
    module: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    pipelines: HashMap<u32, wgpu::RenderPipeline>,
    uniforms: wgpu::Buffer,
    sampler: wgpu::Sampler,
    held: Option<(Source, wgpu::BindGroup)>,
    loading: Option<(Source, Receiver<Option<Texels>>)>,
    /// A source whose pixels could not be had, not asked for again.
    failed: Option<Source>,
}

impl EnvBackdrop {
    pub fn new(device: &wgpu::Device) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("environment backdrop"),
            source: wgpu::ShaderSource::Wgsl(source().into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("environment backdrop"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(2, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("environment backdrop"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("environment backdrop"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        EnvBackdrop {
            module,
            layout,
            pipelines: HashMap::new(),
            uniforms,
            sampler,
            held: None,
            loading: None,
            failed: None,
        }
    }

    /// True while the wanted picture is still being read, so the caller draws again to pick it up.
    pub fn pending(&self) -> bool {
        self.loading.is_some()
    }

    /// Readies the pass for a target of `format`, `depth` and `samples`, returning whether the picture changed.
    /// `wait` reads it here and now, for a saved picture, which has no later frame.
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        want: Source,
        u: &Uniforms,
        (format, depth, samples): (wgpu::TextureFormat, wgpu::TextureFormat, u32),
        wait: bool,
    ) -> bool {
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(u));
        let (module, layout) = (&self.module, &self.layout);
        self.pipelines.entry(samples).or_insert_with(|| pipeline(device, module, layout, format, depth, samples));
        if self.held.as_ref().is_some_and(|(s, _)| *s == want) || self.failed == Some(want) {
            self.loading = None;
            return false;
        }
        let most = device.limits().max_texture_dimension_2d;
        let got = if wait {
            Some(texels(want, most))
        } else {
            if self.loading.as_ref().is_none_or(|(s, _)| *s != want) {
                let (tx, rx) = std::sync::mpsc::channel();
                let run = move || drop(tx.send(texels(want, most)));
                if let Err(e) = std::thread::Builder::new().name("environment backdrop".into()).spawn(run) {
                    log::warn!("environment backdrop: no thread, {e}");
                    self.failed = Some(want);
                    return false;
                }
                self.loading = Some((want, rx));
            }
            match self.loading.as_ref().map(|(_, rx)| rx.try_recv()) {
                Some(Ok(t)) => Some(t),
                Some(Err(TryRecvError::Disconnected)) => Some(None),
                _ => None,
            }
        };
        let Some(got) = got else { return false };
        self.loading = None;
        let Some(t) = got else {
            self.failed = Some(want);
            return false;
        };
        self.held = Some((want, self.upload(device, queue, &t)));
        true
    }

    fn upload(&self, device: &wgpu::Device, queue: &wgpu::Queue, t: &Texels) -> wgpu::BindGroup {
        let size = wgpu::Extent3d { width: t.width, height: t.height, depth_or_array_layers: 1 };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("environment backdrop"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            texture.as_image_copy(),
            bytemuck::cast_slice(&t.rgba),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(t.width * 8), rows_per_image: Some(t.height) },
            size,
        );
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("environment backdrop"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.uniforms.as_entire_binding() },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())),
                },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        })
    }

    pub fn record(&self, pass: &mut wgpu::RenderPass<'_>, samples: u32) {
        let (Some((_, group)), Some(pipeline)) = (&self.held, self.pipelines.get(&samples)) else { return };
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// The pass's shader with shader.wgsl's own tone map, so the backdrop and the model go through one curve.
pub fn source() -> String {
    let main = include_str!("shader.wgsl");
    let from = main.find("fn neutral(").expect("the tone map");
    let to = main[from..].find("\n}").expect("its end") + from + 2;
    format!("{}\n{}\n{}\n", include_str!("env_backdrop.wgsl"), include_str!("srgb.wgsl"), &main[from..to])
}

fn pipeline(
    device: &wgpu::Device,
    module: &wgpu::ShaderModule,
    layout: &wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    depth: wgpu::TextureFormat,
    samples: u32,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("environment backdrop"),
        bind_group_layouts: &[Some(layout)],
        ..Default::default()
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("environment backdrop"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_backdrop"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_backdrop"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The direction the pass looks along at `ndc`, the shader's CPU twin.
#[cfg(test)]
pub fn ray(u: &Uniforms, ndc: [f32; 2]) -> Vec3 {
    let v = |a: [f32; 4]| Vec3::new(a[0], a[1], a[2]);
    (v(u.fwd) + v(u.right) * ndc[0] + v(u.up) * ndc[1]).normalize()
}
