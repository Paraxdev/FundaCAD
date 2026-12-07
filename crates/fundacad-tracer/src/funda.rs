//! The FundaCAD denoise on the tracer's own device, so the software adapter runs it too: funda.wgsl over the guides
//! only the tracer writes, a surface id per body and face and the share of each pixel's samples on it, so edges come
//! out as clean as the faces beside them.

use std::sync::Arc;

use crate::denoise::{Input, Quality};
use crate::gpu::pipeline_at;

/// funda.wgsl P, padded to a uniform's dynamic offset alignment.
const SLOT: u64 = 256;
const MAX_PASSES: usize = 8;
const SIGMA: f32 = 4.0;
const FIREFLY: f32 = 6.0;

pub struct Gpu {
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
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Arc<Gpu> {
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
        let src = include_str!("funda.wgsl");
        let pipe = |entry: &str| pipeline_at(device, &bgl, src, &format!("tracer-funda-{entry}"), entry);
        Arc::new(Gpu {
            prep: pipe("prep"),
            firefly: pipe("firefly"),
            atrous: pipe("atrous"),
            compose: pipe("compose"),
            device: device.clone(),
            queue: queue.clone(),
            bgl,
        })
    }

    /// The denoised exposed colour, rgb per pixel, or why the device gave none.
    pub fn denoise(&self, input: &Input, quality: Quality, opts: Options) -> Result<Vec<f32>, String> {
        let (w, h) = (input.width, input.height);
        let n = w * h;
        let Some(surface) = input.surface.as_ref().filter(|s| s.len() == n) else {
            return Err("the tracer wrote no surface guides".into());
        };
        if input.color.len() != n * 3 || input.albedo.len() != n * 3 || input.normal.len() != n * 3 {
            return Err("the denoise guides do not match the picture".into());
        }
        let d = &self.device;
        let mut col = Vec::with_capacity(n * 4);
        let mut g0 = Vec::with_capacity(n * 4);
        let mut g1 = Vec::with_capacity(n * 4);
        let mut g2 = Vec::with_capacity(n * 4);
        for i in 0..n {
            let s = surface[i];
            col.extend([input.color[i * 3], input.color[i * 3 + 1], input.color[i * 3 + 2], s[3]]);
            g0.extend([input.albedo[i * 3], input.albedo[i * 3 + 1], input.albedo[i * 3 + 2], input.depth[i]]);
            g1.extend([input.normal[i * 3], input.normal[i * 3 + 1], input.normal[i * 3 + 2], 0.0]);
            g2.extend([s[0], s[1], s[2], 0.0]);
        }
        let usage = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        let up = |data: &[f32]| {
            let b = d.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tracer-funda-in"),
                size: (data.len() * 4) as u64,
                usage,
                mapped_at_creation: false,
            });
            self.queue.write_buffer(&b, 0, crate::gpu::bytes(data));
            b
        };
        let (col, g0, g1, g2) = (up(&col), up(&g0), up(&g1), up(&g2));
        let size = (n * 16) as u64;
        let ping = |label| {
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let bufs = [ping("tracer-funda-a"), ping("tracer-funda-b")];
        let steps: &[u32] = match quality {
            Quality::Off => &[],
            Quality::Standard => &[1, 2, 4, 8],
            Quality::High => &[1, 2, 4, 8, 16],
        };
        // prep, firefly, the passes, compose: each pass a slot of P.
        let mut params = vec![0u8; SLOT as usize * MAX_PASSES];
        let mut slot = |k: usize, step: u32| {
            let words: [u32; 8] = [
                w as u32,
                h as u32,
                step,
                input.samples,
                opts.sigma.to_bits(),
                opts.glass_raw as u32,
                opts.firefly.to_bits(),
                opts.glass_normal.to_bits(),
            ];
            let at = k * SLOT as usize;
            params[at..at + 32].copy_from_slice(crate::gpu::bytes(&words));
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
                            size: wgpu::BufferSize::new(32),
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
        let groups = ((w as u32).div_ceil(8), (h as u32).div_ceil(8), 1);
        let mut enc = d.create_command_encoder(&Default::default());
        let mut in_b = true;
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            let mut run = |pipe: &wgpu::ComputePipeline, bg: &wgpu::BindGroup, k: usize| {
                pass.set_pipeline(pipe);
                pass.set_bind_group(0, bg, &[(k as u64 * SLOT) as u32]);
                pass.dispatch_workgroups(groups.0, groups.1, groups.2);
            };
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
            for px in raw.chunks_exact(16) {
                let f = |k: usize| f32::from_le_bytes(px[k * 4..k * 4 + 4].try_into().unwrap());
                out.extend([f(0), f(1), f(2)]);
            }
            Ok(out)
        }
    }
}

fn entry(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }
}
