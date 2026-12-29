//! graph.wgsl's interpreter run over data of one's own on a device apart from the tracer's, what the node previews and
//! the displacement share: the device, what it reports when it fails, and one dispatch with its answer read back.

use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The backends it looks on, the tracer's own. Note: never GL, whose WGL thread on Windows can deadlock a
/// Vulkan device the tracer is making on another thread.
pub fn backends() -> wgpu::Backends {
    crate::TracerOptions::default().backends
}

pub struct Runner {
    what: &'static str,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    fault: Arc<Mutex<Fault>>,
    pictures: Mutex<(u64, wgpu::TextureView)>,
}

/// What the device reported outside a call, kept so the next run answers with it instead of a panic.
#[derive(Default)]
struct Fault {
    lost: Option<String>,
    error: Option<String>,
}

/// Why a run gave nothing: the device is gone for good, or this one run failed and another may not.
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    Lost(String),
    /// The GPU did not answer in time, as while the path trace fills it, so the same run may work later.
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

    fn pop(mut self, what: &str) -> Result<(), String> {
        let mut first = None;
        while let Some(g) = self.0.pop() {
            if let Some(e) = futures_executor::block_on(g.pop()) {
                first.get_or_insert_with(|| format!("{what}: {e}"));
            }
        }
        first.map_or(Ok(()), Err)
    }
}

impl Runner {
    /// `source` on a device of its own, on a hardware adapter: the one the tracer runs on when `prefer` names it (as
    /// [`crate::Tracer::adapter`] labels it), else Vulkan first as the tracer picks, an error without one.
    pub fn new(prefer: Option<&str>, what: &'static str, source: &str) -> Result<Runner, String> {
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
        let adapter = adapters.into_iter().next().ok_or_else(|| format!("no GPU adapter for {what}"))?;
        let (device, queue) = futures_executor::block_on(
            adapter.request_device(&wgpu::DeviceDescriptor { label: Some(what), ..Default::default() }),
        )
        .map_err(|e| format!("no GPU device for {what}: {e}"))?;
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
            label: Some(what),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let entry = |binding: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(what),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, wgpu::BufferBindingType::Storage { read_only: true }),
                entry(2, wgpu::BufferBindingType::Storage { read_only: false }),
                crate::gpu::pictures_entry(3, wgpu::ShaderStages::COMPUTE),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(what),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(what),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let none = crate::pictures::upload(&device, &queue, &Default::default());
        scope.pop(what)?;
        Ok(Runner { what, device, queue, pipeline, layout, fault, pictures: Mutex::new((0, none)) })
    }

    /// The pictures later runs sample, uploaded when they are another set than the last.
    pub fn set_pictures(&self, atlas: &crate::pictures::Atlas) {
        let mut held = self.pictures.lock().unwrap_or_else(|p| p.into_inner());
        if held.0 != atlas.key {
            *held = (atlas.key, crate::pictures::upload(&self.device, &self.queue, atlas));
        }
    }

    fn lost(&self) -> Option<String> {
        self.fault.lock().unwrap_or_else(|p| p.into_inner()).lost.clone()
    }

    /// Runs the shader over `groups` with `params` and `rows`, and returns what it left of `data`.
    pub fn run(&self, params: [u32; 4], rows: &[[f32; 4]], data: &[u8], groups: [u32; 2]) -> Result<Vec<u8>, Failure> {
        if let Some(e) = self.lost() {
            return Err(Failure::Lost(e));
        }
        let scope = Scope::push(&self.device);
        let done = self.dispatch(params, rows, data, groups);
        let scoped = scope.pop(self.what);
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

    fn dispatch(&self, params: [u32; 4], rows: &[[f32; 4]], data: &[u8], groups: [u32; 2]) -> Result<Vec<u8>, Failure> {
        let failed = |e: &dyn std::fmt::Display| Failure::Failed(format!("{}: {e}", self.what));
        let buffer = |bytes: &[u8], usage| {
            use wgpu::util::DeviceExt;
            self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(self.what),
                contents: bytes,
                usage,
            })
        };
        let params: Vec<u8> = params.iter().flat_map(|v| v.to_le_bytes()).collect();
        let rows: Vec<u8> = rows.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        let uniform = buffer(&params, wgpu::BufferUsages::UNIFORM);
        let prog = buffer(&rows, wgpu::BufferUsages::STORAGE);
        let out = buffer(data, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        let size = data.len() as u64;
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(self.what),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pictures = self.pictures.lock().unwrap_or_else(|p| p.into_inner()).1.clone();
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(self.what),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: prog.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: out.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&pictures) },
            ],
        });
        let mut enc = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(self.what) });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(groups[0], groups[1], 1);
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
