//! World space line lists drawn in the model's depth as screen space quads, FundaCAD 1's LineSegments2 with its
//! LineMaterial: the idle edge outlines and the wireframe, one colour per draw from the `edge` uniform, tangent edges
//! in `edge_faint`.

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;

use fundacad_client::Body;
use gpui_wgpu::wgpu;

use super::edges::polylines;

/// edgeLines.ts EDGE_IDLE_WIDTH, in CSS pixels as LineMaterial's resolution is.
pub const WIDTH: f32 = 1.6;

/// viewport.ts emphasizeEdges, every edge widened while a tool asks for edges.
pub const PICKABLE_WIDTH: f32 = 2.8;

/// One segment of an edge, drawn as one instance of six vertices.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Segment {
    pub a: [f32; 3],
    pub b: [f32; 3],
    /// 1 for an edge whose faces meet tangentially, drawn faint (renderPrefs.ts tangentEdges "faint"), 2 for the
    /// outline of a cut face.
    pub faint: f32,
}

/// Every edge of the body as segments.
pub fn segments(body: &Body) -> Vec<Segment> {
    let smooth: std::collections::HashSet<u32> = body.edges.smooth.iter().copied().collect();
    let mut out = Vec::new();
    for (i, line) in polylines(body).iter().enumerate() {
        let faint = f32::from(u8::from(smooth.contains(&(i as u32))));
        for w in line.windows(2) {
            out.push(Segment { a: w[0].into(), b: w[1].into(), faint });
        }
    }
    out
}

/// The shader's `line`: x half the width and y the antialiasing ramp, both in device pixels, z and w the target size.
pub fn uniform(scale: f32, pickable: bool, width: u32, height: u32) -> [f32; 4] {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    let line = if pickable { PICKABLE_WIDTH } else { WIDTH };
    [line * scale * 0.5, 1.0, width.max(1) as f32, height.max(1) as f32]
}

pub(super) fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    depth: wgpu::DepthStencilState,
    samples: u32,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("viewport lines"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_wide"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Segment>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32],
            })],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(depth),
        multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_wide"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}
