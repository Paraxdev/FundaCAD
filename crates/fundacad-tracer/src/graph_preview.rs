//! A material graph program evaluated over a flat square on the GPU, the small picture the node editor shows above a
//! node: the same graph.wgsl interpreter the studio view and the tracer run, so the picture matches what they draw.

use std::time::Duration;

#[cfg(test)]
#[path = "graph_preview_tests.rs"]
mod tests;

/// The vec4s of a program the preview takes, as the app's shader_program.rs lays them out.
pub const PROGRAM_LEN: usize = 48;

const WORKGROUP: u32 = 8;

const MAIN: &str = r#"
struct Params { side: u32, span: f32, pad0: u32, pad1: u32 }
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> program: array<vec4f, 48>;
@group(0) @binding(2) var<storage, read_write> pixels: array<u32>;

fn graph_op(i: u32) -> vec4f {
  return program[min(i, 47u)];
}

fn to_srgb(c: f32) -> f32 {
  let x = clamp(c, 0.0, 1.0);
  return select(1.055 * pow(x, 1.0 / 2.4) - 0.055, 12.92 * x, x <= 0.0031308);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3u) {
  if (id.x >= params.side || id.y >= params.side) {
    return;
  }
  let uv = (vec2f(id.xy) + 0.5) / f32(params.side);
  // Row 0 is the top of the picture, so y grows up the plane as it does on a part's face.
  let p = vec3f((uv.x - 0.5) * params.span, (0.5 - uv.y) * params.span, 0.0);
  let up = vec3f(0.0, 0.0, 1.0);
  let o = graph_run(p, up, up);
  let c = vec3f(to_srgb(o.base.r), to_srgb(o.base.g), to_srgb(o.base.b));
  let b = vec3u(round(c * 255.0));
  pixels[id.y * params.side + id.x] = b.x | (b.y << 8u) | (b.z << 16u) | (255u << 24u);
}
"#;

/// The preview shader: the interpreter and the entry point that runs it over the square.
pub fn shader_source() -> String {
    format!("{}\n{}", crate::GRAPH_WGSL, MAIN)
}

pub struct GraphPreview {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
}

impl GraphPreview {
    /// A device of its own on a hardware adapter, Vulkan first as the tracer picks, an error without one.
    pub fn new() -> Result<GraphPreview, String> {
        let mut adapters: Vec<wgpu::Adapter> = crate::gpu::enumerate(wgpu::Backends::all())
            .into_iter()
            .filter(|a| a.get_info().device_type != wgpu::DeviceType::Cpu)
            .collect();
        adapters.sort_by_key(|a| a.get_info().backend != wgpu::Backend::Vulkan);
        let adapter = adapters.into_iter().next().ok_or("no GPU adapter for node previews")?;
        let (device, queue) = futures_executor::block_on(
            adapter.request_device(&wgpu::DeviceDescriptor { label: Some("node previews"), ..Default::default() }),
        )
        .map_err(|e| format!("no GPU device for node previews: {e}"))?;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("node preview"),
            source: wgpu::ShaderSource::Wgsl(shader_source().into()),
        });
        let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("node preview"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(2, wgpu::BufferBindingType::Storage { read_only: false }),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("node preview"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("node preview"),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        Ok(GraphPreview { device, queue, pipeline, layout })
    }

    /// The program over a `span` mm square as `side` x `side` RGBA bytes in sRGB, the top row first.
    pub fn render(&self, program: &[[f32; 4]], side: u32, span: f32) -> Result<Vec<u8>, String> {
        let mut ops = [[0.0f32; 4]; PROGRAM_LEN];
        for (o, p) in ops.iter_mut().zip(program) {
            *o = *p;
        }
        let params: [u32; 4] = [side, span.to_bits(), 0, 0];
        let buffer = |label, bytes: &[u8], usage| {
            use wgpu::util::DeviceExt;
            self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: bytes,
                usage,
            })
        };
        let params: Vec<u8> = params.iter().flat_map(|v| v.to_le_bytes()).collect();
        let ops: Vec<u8> = ops.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let uniform = buffer("node preview params", &params, wgpu::BufferUsages::UNIFORM);
        let prog = buffer("node preview program", &ops, wgpu::BufferUsages::STORAGE);
        let size = (side * side * 4) as u64;
        let out = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("node preview pixels"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("node preview read"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("node preview"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: prog.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: out.as_entire_binding() },
            ],
        });
        let mut enc =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("node preview") });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            let groups = side.div_ceil(WORKGROUP);
            pass.dispatch_workgroups(groups, groups, 1);
        }
        enc.copy_buffer_to_buffer(&out, 0, &staging, 0, size);
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(Duration::from_secs(5)) })
            .map_err(|e| format!("node preview: {e}"))?;
        rx.recv_timeout(Duration::from_secs(5))
            .map_err(|e| format!("node preview: {e}"))?
            .map_err(|e| format!("node preview: {e}"))?;
        let bytes = staging.slice(..).get_mapped_range().map_err(|e| format!("node preview: {e}"))?.to_vec();
        staging.unmap();
        Ok(bytes)
    }
}
