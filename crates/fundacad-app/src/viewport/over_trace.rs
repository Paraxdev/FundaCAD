//! The overlays drawn again on their own over a clear background, for painting over the traced picture as FundaCAD
//! 1's OverlayDraw does.

use gpui::{DevicePixels, Size};
use gpui_wgpu::wgpu;

pub struct OverTrace {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    targets: Option<Targets>,
    generation: u64,
    index: u32,
}

pub struct Targets {
    pub size: Size<DevicePixels>,
    /// Multisampled, premultiplied by the blending.
    pub layer: wgpu::TextureView,
    out: wgpu::TextureView,
    group: wgpu::BindGroup,
}

impl OverTrace {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("over trace"),
            source: wgpu::ShaderSource::Wgsl(include_str!("over_trace.wgsl").into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("over trace"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: true,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("over trace"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("over trace"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        OverTrace { pipeline, layout, targets: None, generation: 0, index: 0 }
    }

    /// The targets at `size`, registered with GPUI at `index` when made.
    pub fn targets(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        size: Size<DevicePixels>,
        index: u32,
    ) -> &Targets {
        if self.targets.as_ref().is_none_or(|t| t.size != size) {
            let extent = wgpu::Extent3d {
                width: size.width.0.max(1) as u32,
                height: size.height.0.max(1) as u32,
                depth_or_array_layers: 1,
            };
            let make = |label, sample_count| {
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some(label),
                        size: extent,
                        mip_level_count: 1,
                        sample_count,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            };
            let layer = make("over trace layer", samples);
            let out = make("over trace", 1);
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("over trace"),
                layout: &self.layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&layer) }],
            });
            self.generation += 1;
            self.index = index;
            gpui_wgpu::register_external_texture(index, out.clone(), self.generation);
            self.targets = Some(Targets { size, layer, out, group });
        }
        self.targets.as_ref().expect("made above")
    }

    /// Frees the targets while nothing is traced.
    pub fn release(&mut self) {
        if self.targets.take().is_some() {
            gpui_wgpu::unregister_external_texture(self.index);
        }
    }

    /// Resolves the layer into the texture GPUI paints.
    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        let Some(t) = &self.targets else { return };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("over trace resolve"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &t.out,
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
        pass.set_bind_group(0, &t.group, &[]);
        pass.draw(0..3, 0..1);
    }
}
