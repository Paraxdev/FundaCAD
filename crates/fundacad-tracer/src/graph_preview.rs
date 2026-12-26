//! A material graph program evaluated over a flat square on the GPU, the small picture the node editor shows above a
//! node: the same graph.wgsl interpreter the studio view and the tracer run, so the picture matches what they draw.

use std::sync::{Arc, Mutex};
use std::time::Duration;

#[cfg(test)]
#[path = "graph_preview_tests.rs"]
mod tests;

/// The vec4s of a program the preview takes, as the app's shader_program.rs lays them out.

const WORKGROUP: u32 = 8;

/// The ops that sample a pattern, their k.x the feature scale in mm, as graph.wgsl reads them.
const PATTERNS: [f32; 10] = [2.0, 3.0, 4.0, 5.0, 6.0, 12.0, 13.0, 61.0, 62.0, 63.0];

/// The side in mm a program's preview covers: `least`, widened so the largest pattern in it shows ten features.
pub fn span(program: &[[f32; 4]], least: f32) -> f32 {
    let count = program.first().map_or(0, |h| h[0].max(0.0) as usize);
    (0..count)
        .filter_map(|i| Some((program.get(1 + 2 * i)?, program.get(2 + 2 * i)?)))
        .filter_map(|(h, k)| match h[0] {
            PICTURE => Some(k[0] * 1.1),
            TILES => Some(k[0] * 4.0),
            GROWN => Some(k[0] * if k[3] > 3.5 { 2.5 } else { 10.0 }),
            FADE => Some(k[1]),
            op => PATTERNS.contains(&op).then_some(k[0] * 10.0),
        })
        .chain(crate::wear::reach(program).map(|r| r * 2.0))
        .fold(least, f32::max)
}

/// The Picture op, its k.x the picture's width in mm. The square shows it once.
const PICTURE: f32 = 14.0;
/// The tiles, wood and marble, and the gradient by position, whose length is in k.y.
const TILES: f32 = 60.0;
const GROWN: f32 = 65.0;
const FADE: f32 = 66.0;

const MAIN: &str = r#"
struct Params { side: u32, span: f32, pad0: u32, pad1: u32 }
@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> program: array<vec4f>;
@group(0) @binding(2) var<storage, read_write> pixels: array<u32>;
@group(0) @binding(3) var graph_pictures: texture_2d_array<f32>;

const TILT = 0.6;
fn middle() -> vec3f {
  return vec3f(0.0, 0.0, 0.37 * params.span + 1.3);
}
// The square stands in for a body around its middle, with a number of its own.
fn graph_op(i: u32) -> vec4f {
  let row = program[min(i, arrayLength(&program) - 1u)];
  if (i == 0u) {
    return vec4f(row.x, middle());
  }
  return select(row, vec4f(vec3f(0.5 * params.span), 0.5), i > 2u * u32(program[0].x));
}

fn graph_edge(i: u32) -> vec4f {
  return vec4f(0.0);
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
  let s = vec2f(uv.x - 0.5, 0.5 - uv.y) * params.span;
  // A plane tilted off z = 0 and lifted off it, so a 2D noise (flat along z) and a 3D one differ, and the eye close
  // over its middle, so the view angle and a Fresnel's rise change across it.
  let along = vec3f(0.0, cos(TILT), sin(TILT));
  let n = vec3f(0.0, -sin(TILT), cos(TILT));
  let mid = middle();
  let p = mid + vec3f(s.x, 0.0, 0.0) + along * s.y;
  let v = normalize(mid + n * (0.3 * params.span) - p);
  // Slanted edges a quarter tile apart, outer and inner in turn: they stay in sight where a tile crops the square.
  let apart = 0.5 * params.span;
  let u = s.x - 0.3 * s.y;
  let outer = (floor(u / apart) + 0.5) * apart;
  let inner = round(u / apart) * apart;
  let run = vec3f(0.3 * params.span, 0.0, 0.0) + along * params.span;
  g_outer_a = vec4f(mid + vec3f(outer, 0.0, 0.0) - run, 0.0);
  g_outer_b = mid + vec3f(outer, 0.0, 0.0) + run;
  g_inner_a = vec4f(mid + vec3f(inner, 0.0, 0.0) - run, 0.0);
  g_inner_b = mid + vec3f(inner, 0.0, 0.0) + run;
  g_flat = true;
  g_foot = params.span / f32(params.side);
  let o = graph_run(p, n, v);
  // A picture's transparent parts show a pale checker.
  let square = (id.x / 8u + id.y / 8u) & 1u;
  let rgb = mix(vec3f(select(0.5, 0.65, square == 0u)), o.base.rgb, o.base.w);
  let c = vec3f(to_srgb(rgb.r), to_srgb(rgb.g), to_srgb(rgb.b));
  let b = vec3u(round(c * 255.0));
  pixels[id.y * params.side + id.x] = b.x | (b.y << 8u) | (b.z << 16u) | (255u << 24u);
}
"#;

/// The preview shader: the interpreter and the entry point that runs it over the square.
pub fn shader_source() -> String {
    format!("{}\n{}", crate::GRAPH_WGSL, MAIN)
}

/// The backends the preview looks on, the tracer's own. Note: never GL, whose WGL thread on Windows can deadlock a
/// Vulkan device the tracer is making on another thread.
pub fn backends() -> wgpu::Backends {
    crate::TracerOptions::default().backends
}

pub struct GraphPreview {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    fault: Arc<Mutex<Fault>>,
    pictures: Mutex<(u64, wgpu::TextureView)>,
}

/// What the device reported outside a call, kept so the next render answers with it instead of a panic.
#[derive(Default)]
struct Fault {
    lost: Option<String>,
    error: Option<String>,
}

/// Why a render gave no picture: the device is gone for good, or this one render failed and another may not.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    Lost(String),
    /// The GPU did not answer in time, as while the path trace fills it, so the same render may work later.
    Busy,
    Failed(String),
}

/// Catches what the device reports while the work inside runs. The scopes are per thread, as is the work.
struct Scope(Vec<wgpu::ErrorScopeGuard>);

impl Scope {
    fn push(d: &wgpu::Device) -> Scope {
        Scope(
            [wgpu::ErrorFilter::Validation, wgpu::ErrorFilter::OutOfMemory, wgpu::ErrorFilter::Internal]
                .map(|f| d.push_error_scope(f))
                .into(),
        )
    }

    fn pop(mut self) -> Result<(), String> {
        let mut first = None;
        while let Some(g) = self.0.pop() {
            if let Some(e) = futures_executor::block_on(g.pop()) {
                first.get_or_insert_with(|| format!("node previews: {e}"));
            }
        }
        first.map_or(Ok(()), Err)
    }
}

fn failed(e: &dyn std::fmt::Display) -> Failure {
    Failure::Failed(format!("node preview: {e}"))
}

impl GraphPreview {
    /// A device of its own on a hardware adapter: the one the tracer runs on when `prefer` names it (as
    /// [`crate::Tracer::adapter`] labels it), else Vulkan first as the tracer picks, an error without one.
    pub fn new(prefer: Option<&str>) -> Result<GraphPreview, String> {
        let mut adapters: Vec<wgpu::Adapter> = crate::gpu::enumerate(backends())
            .into_iter()
            .filter(|a| a.get_info().device_type != wgpu::DeviceType::Cpu)
            .collect();
        adapters.sort_by_key(|a| {
            let i = a.get_info();
            (
                prefer != Some(crate::gpu::adapter_label(&i.name, i.backend, i.device_type).as_str()),
                i.backend != wgpu::Backend::Vulkan,
            )
        });
        let adapter = adapters.into_iter().next().ok_or("no GPU adapter for node previews")?;
        let (device, queue) = futures_executor::block_on(
            adapter.request_device(&wgpu::DeviceDescriptor { label: Some("node previews"), ..Default::default() }),
        )
        .map_err(|e| format!("no GPU device for node previews: {e}"))?;
        // Note: without these wgpu panics on an error nothing catches, as a shader the driver will not compile.
        let fault = Arc::new(Mutex::new(Fault::default()));
        let f = fault.clone();
        device.set_device_lost_callback(move |reason, msg| {
            let mut f = f.lock().unwrap_or_else(|p| p.into_inner());
            f.lost.get_or_insert_with(|| format!("the graphics device was lost ({reason:?}: {msg})"));
        });
        let f = fault.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            let mut f = f.lock().unwrap_or_else(|p| p.into_inner());
            f.error.get_or_insert_with(|| e.to_string());
        }));
        let scope = Scope::push(&device);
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
                crate::gpu::pictures_entry(3, wgpu::ShaderStages::COMPUTE),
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
        let none = crate::pictures::upload(&device, &queue, &Default::default());
        scope.pop()?;
        Ok(GraphPreview { device, queue, pipeline, layout, fault, pictures: Mutex::new((0, none)) })
    }

    /// The pictures later renders sample, uploaded when they are another set than the last.
    pub fn set_pictures(&self, atlas: &crate::pictures::Atlas) {
        let mut held = self.pictures.lock().unwrap_or_else(|p| p.into_inner());
        if held.0 != atlas.key {
            *held = (atlas.key, crate::pictures::upload(&self.device, &self.queue, atlas));
        }
    }

    fn lost(&self) -> Option<String> {
        self.fault.lock().unwrap_or_else(|p| p.into_inner()).lost.clone()
    }

    /// The program over a `span` mm square as `side` x `side` RGBA bytes in sRGB, the top row first.
    pub fn render(&self, program: &[[f32; 4]], side: u32, span: f32) -> Result<Vec<u8>, Failure> {
        if let Some(e) = self.lost() {
            return Err(Failure::Lost(e));
        }
        let scope = Scope::push(&self.device);
        let done = self.run(program, side, span);
        let scoped = scope.pop();
        let error = self.fault.lock().unwrap_or_else(|p| p.into_inner()).error.take();
        if let Some(e) = self.lost() {
            return Err(Failure::Lost(e));
        }
        scoped.map_err(Failure::Failed)?;
        if let Some(e) = error {
            return Err(Failure::Failed(e));
        }
        done
    }

    fn run(&self, program: &[[f32; 4]], side: u32, span: f32) -> Result<Vec<u8>, Failure> {
        // One row more than the program, which is the half box a Picture reads.
        let mut ops = program.to_vec();
        ops.resize(program.len().max(1) + 1, [0.0; 4]);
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
        let pictures = self.pictures.lock().unwrap_or_else(|p| p.into_inner()).1.clone();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("node preview"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: prog.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: out.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&pictures) },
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
            .map_err(|e| match e {
                wgpu::PollError::Timeout => Failure::Busy,
                e => failed(&e),
            })?;
        rx.recv_timeout(Duration::from_secs(5)).map_err(|_| Failure::Busy)?.map_err(|e| failed(&e))?;
        let bytes = staging.slice(..).get_mapped_range().map_err(|e| failed(&e))?.to_vec();
        staging.unmap();
        Ok(bytes)
    }
}
