//! The FundaCAD denoise on the tracer's own device, so the software adapter runs it too: funda.wgsl over the guides
//! only the tracer writes, a surface id per body and face and the share of each pixel's samples on it, so edges come
//! out as clean as the faces beside them.

use std::sync::Arc;

use crate::denoise::{Input, Quality};
use crate::gpu::pipeline_at;

/// funda.wgsl P, padded to a uniform's dynamic offset alignment.
const SLOT: u64 = 256;
const MAX_PASSES: usize = 8;
/// Rows per dispatch, each its own submit, so a slow device never runs one long enough for the OS to reset it.
const BAND: usize = 256;
const SIGMA: f32 = 4.0;
const FIREFLY: f32 = 6.0;

/// How the passes keep a pixel, before funda.wgsl. The half floats hold the spread, a variance runs out of their range.
const FULL: &str = "
alias Px = vec4f;
fn px(v: vec4f) -> Px { return v; }
fn src_at(i: u32) -> vec4f { return src[i]; }
";
const HALF: &str = "enable f16;
alias Px = vec4<f16>;
fn px(v: vec4f) -> Px { return Px(vec4f(clamp(v.rgb, vec3f(0.0), vec3f(65504.0)), min(sqrt(max(v.w, 0.0)), 65504.0))); }
fn src_at(i: u32) -> vec4f { let v = vec4f(src[i]); return vec4f(v.rgb, v.w * v.w); }
";

pub(crate) fn source(half: bool) -> String {
    format!("{}{}", if half { HALF } else { FULL }, include_str!("funda.wgsl"))
}

pub struct Gpu {
    half: bool,
    device: wgpu::Device,
    queue: wgpu::Queue,
    bgl: wgpu::BindGroupLayout,
    prep: wgpu::ComputePipeline,
    firefly: wgpu::ComputePipeline,
    atrous: wgpu::ComputePipeline,
    compose: wgpu::ComputePipeline,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// Glass is filtered with its own surface only, by colour noise; set to leave it as traced.
    pub glass_raw: bool,
    /// How many standard deviations of a pixel's noise two pixels may differ by and still be mixed.
    pub sigma: f32,
    /// How many standard deviations over its neighbours a pixel is held down at, 0 for no firefly clamp.
    pub firefly: f32,
    /// The normal stop's power on glass, whose facets the refraction follows.
    pub glass_normal: f32,
}

impl Default for Options {
    fn default() -> Self {
        Options { glass_raw: false, sigma: SIGMA, firefly: FIREFLY, glass_normal: 64.0 }
    }
}

impl Gpu {
    /// The pipelines, or why the device refused them; its errors stay here and never reach the tracer's fault.
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<Arc<Gpu>, String> {
        let scope = Scope::push(device);
        let buf = |binding, ty, dynamic| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: dynamic, min_binding_size: None },
            count: None,
        };
        let ro = wgpu::BufferBindingType::Storage { read_only: true };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tracer-funda"),
            entries: &[
                buf(0, wgpu::BufferBindingType::Uniform, true),
                buf(1, ro, false),
                buf(2, ro, false),
                buf(3, ro, false),
                buf(4, ro, false),
                buf(5, ro, false),
                buf(6, wgpu::BufferBindingType::Storage { read_only: false }, false),
            ],
        });
        let half = device.features().contains(wgpu::Features::SHADER_F16);
        let src = source(half);
        let pipe = |entry: &str| pipeline_at(device, &bgl, &src, &format!("tracer-funda-{entry}"), entry);
        let gpu = Gpu {
            half,
            prep: pipe("prep"),
            firefly: pipe("firefly"),
            atrous: pipe("atrous"),
            compose: pipe("compose"),
            device: device.clone(),
            queue: queue.clone(),
            bgl,
        };
        scope.pop().map(|()| Arc::new(gpu))
    }

    /// The denoised exposed colour, rgb per pixel, or why the device gave none.
    pub fn denoise(&self, input: &Input, quality: Quality, opts: Options) -> Result<Vec<f32>, String> {
        let scope = Scope::push(&self.device);
        let out = self.run(input, quality, opts);
        let checked = scope.pop();
        let out = out?;
        checked.map(|()| out)
    }

    fn run(&self, input: &Input, quality: Quality, opts: Options) -> Result<Vec<f32>, String> {
        let (w, h) = (input.width, input.height);
        let n = w * h;
        let Some(surface) = input.surface.as_ref().filter(|s| s.len() == n) else {
            return Err("the tracer wrote no surface guides".into());
        };
        if input.color.len() != n * 3
            || input.albedo.len() != n * 3
            || input.normal.len() != n * 3
            || input.depth.len() != n
        {
            return Err("the denoise guides do not match the picture".into());
        }
        let d = &self.device;
        let mut col = Vec::with_capacity(n * 4);
        let mut g0 = Vec::with_capacity(n * 4);
        let mut g1 = Vec::with_capacity(n * 4);
        let mut g1_half: Vec<u16> = Vec::new();
        let mut g2 = Vec::with_capacity(n * 4);
        for i in 0..n {
            let s = surface[i];
            col.extend([input.color[i * 3], input.color[i * 3 + 1], input.color[i * 3 + 2], s[3]]);
            g0.extend([input.albedo[i * 3], input.albedo[i * 3 + 1], input.albedo[i * 3 + 2], input.depth[i]]);
            let nrm = [input.normal[i * 3], input.normal[i * 3 + 1], input.normal[i * 3 + 2], 0.0];
            if self.half {
                g1_half.extend(nrm.map(to_half));
            } else {
                g1.extend(nrm);
            }
            g2.extend([s[0], s[1], s[2], 0.0]);
        }
        let usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        let up = |data: &[u8]| crate::gpu::buffer(d, &self.queue, data, usage);
        let (col, g0, g1, g2) = {
            use crate::gpu::bytes;
            let g1 = if self.half { up(bytes(&g1_half)) } else { up(bytes(&g1)) };
            (up(bytes(&col)), up(bytes(&g0)), g1, up(bytes(&g2)))
        };
        let size = (n * if self.half { 8 } else { 16 }) as u64;
        let ping = |label| {
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let bufs = [ping("tracer-funda-a"), ping("tracer-funda-b")];
        // Few samples leave too little in a small window to average, so the reach grows by a step.
        let few = input.samples < 32;
        let steps: &[u32] = match (quality, few) {
            (Quality::Off, _) => &[],
            (Quality::Standard, false) => &[1, 2, 4, 8],
            (Quality::Standard, true) | (Quality::High, false) => &[1, 2, 4, 8, 16],
            (Quality::High, true) => &[1, 2, 4, 8, 16, 32],
        };
        // A slot of P per pass and band: the a-trous steps first, prep, firefly and compose share the last pass.
        let bands = h.div_ceil(BAND);
        let mut params = vec![0u8; SLOT as usize * MAX_PASSES * bands];
        let mut slot = |k: usize, step: u32| {
            for band in 0..bands {
                let words: [u32; 12] = [
                    w as u32,
                    h as u32,
                    step,
                    input.samples,
                    opts.sigma.to_bits(),
                    opts.glass_raw as u32,
                    opts.firefly.to_bits(),
                    opts.glass_normal.to_bits(),
                    (band * BAND) as u32,
                    0,
                    0,
                    0,
                ];
                let at = (k * bands + band) * SLOT as usize;
                params[at..at + 48].copy_from_slice(crate::gpu::bytes(&words));
            }
        };
        for (k, s) in steps.iter().enumerate() {
            slot(k, *s);
        }
        slot(MAX_PASSES - 1, 1);
        let ubuf = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tracer-funda-params"),
            size: params.len() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&ubuf, 0, &params);
        let bind = |src: &wgpu::Buffer, dst: &wgpu::Buffer| {
            d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &ubuf,
                            offset: 0,
                            size: wgpu::BufferSize::new(48),
                        }),
                    },
                    entry(1, &col),
                    entry(2, &g0),
                    entry(3, &g1),
                    entry(4, &g2),
                    entry(5, src),
                    entry(6, dst),
                ],
            })
        };
        // prep reads no src; it binds b only to fill the slot.
        let a_to_b = bind(&bufs[0], &bufs[1]);
        let b_to_a = bind(&bufs[1], &bufs[0]);
        let run = |pipe: &wgpu::ComputePipeline, bg: &wgpu::BindGroup, k: usize| {
            for band in 0..bands {
                let rows = BAND.min(h - band * BAND) as u32;
                let mut enc = d.create_command_encoder(&Default::default());
                {
                    let mut pass = enc.begin_compute_pass(&Default::default());
                    pass.set_pipeline(pipe);
                    pass.set_bind_group(0, bg, &[((k * bands + band) as u64 * SLOT) as u32]);
                    pass.dispatch_workgroups((w as u32).div_ceil(8), rows.div_ceil(8), 1);
                }
                self.queue.submit([enc.finish()]);
            }
        };
        let mut in_b = true;
        {
            // prep writes a, firefly a to b, then the passes alternate, compose last into the other one.
            run(&self.prep, &b_to_a, MAX_PASSES - 1);
            run(&self.firefly, &a_to_b, MAX_PASSES - 1);
            for k in 0..steps.len() {
                run(&self.atrous, if in_b { &b_to_a } else { &a_to_b }, k);
                in_b = !in_b;
            }
            run(&self.compose, if in_b { &b_to_a } else { &a_to_b }, MAX_PASSES - 1);
            in_b = !in_b;
        }
        {
            let last = &bufs[in_b as usize];
            let staging = d.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tracer-funda-read"),
                size,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let mut enc = d.create_command_encoder(&Default::default());
            enc.copy_buffer_to_buffer(last, 0, &staging, 0, size);
            self.queue.submit([enc.finish()]);
            let (tx, rx) = std::sync::mpsc::channel();
            staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r.is_ok());
            });
            let limit = std::time::Duration::from_secs(60);
            d.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(limit) })
                .map_err(|e| format!("the denoise did not finish on the device: {e}"))?;
            if !rx.recv_timeout(limit).unwrap_or(false) {
                return Err("the denoise result could not be read back".into());
            }
            let raw = staging.slice(..).get_mapped_range().map_err(|e| e.to_string())?.to_vec();
            staging.unmap();
            let mut out = Vec::with_capacity(n * 3);
            if self.half {
                for px in raw.chunks_exact(8) {
                    let f = |k: usize| from_half(u16::from_le_bytes([px[k * 2], px[k * 2 + 1]]));
                    out.extend([f(0), f(1), f(2)]);
                }
                return Ok(out);
            }
            for px in raw.chunks_exact(16) {
                let f = |k: usize| f32::from_le_bytes(px[k * 4..k * 4 + 4].try_into().unwrap());
                out.extend([f(0), f(1), f(2)]);
            }
            Ok(out)
        }
    }
}

/// The nearest half of a value a normal's axis can take, up to 1 either way.
fn to_half(v: f32) -> u16 {
    let sign = if v < 0.0 { 0x8000 } else { 0 };
    let a = v.abs().min(1.0);
    if a < 1.0 / 16384.0 {
        return sign | (a * 16_777_216.0).round() as u16;
    }
    let bits = a.to_bits() + 0x1000;
    sign | ((bits >> 13) - (112 << 10)) as u16
}

fn from_half(h: u16) -> f32 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let (e, m) = ((h >> 10 & 31) as u32, (h & 1023) as u32);
    sign * match e {
        0 => m as f32 / 16_777_216.0,
        31 => f32::INFINITY,
        _ => f32::from_bits((e + 112) << 23 | m << 13),
    }
}

/// Catches what the device reports while the denoise works, so a failure falls back instead of stopping the tracer.
/// The scopes are per thread, as is all the work they watch here.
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
                first.get_or_insert_with(|| format!("the FundaCAD denoise failed on the device: {e}"));
            }
        }
        first.map_or(Ok(()), Err)
    }
}

fn entry(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }
}

#[cfg(test)]
#[path = "funda_tests.rs"]
mod tests;
