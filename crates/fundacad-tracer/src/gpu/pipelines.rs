use super::bindings::{self, Kind};
use super::Path;

pub(super) struct Pipelines {
    trace: wgpu::ComputePipeline,
    /// Built when the first material asks for it, `GpuMaterial::rich`.
    rich: Option<wgpu::ComputePipeline>,
    use_rich: bool,
    path: Path,
    cpu: bool,
    pub photons: wgpu::ComputePipeline,
    pub trace_bgl: wgpu::BindGroupLayout,
    pub resolve: wgpu::ComputePipeline,
    pub resolve_bgl: wgpu::BindGroupLayout,
    pub glow: wgpu::ComputePipeline,
    pub glow_bgl: wgpu::BindGroupLayout,
}

/// The trace kernel for a path: its `trace` function, then the shared body.
/// The software walk sizes its stack by the depth the BVH build allows.
/// Note: WARP draws every sample black once the blue noise sampler is in the kernel (driver 10.0.26100.9818), while
/// the same sampler alone runs right on it, so a software adapter samples with the hash only.
pub(super) fn trace_source(path: Path, cpu: bool, rich: bool) -> String {
    let walk = match path {
        Path::RayQuery => include_str!("../rq.wgsl").to_string(),
        Path::Software => format!("const STACK: u32 = {}u;\n{}", crate::bvh::STACK, include_str!("../sw.wgsl")),
    };
    let mut body = TRACE.to_string();
    if cpu {
        body = body.replace(BLUE_DIMS, "const BLUE_DIMS = 0u;");
    }
    if !rich {
        body = body.replace(RICH, "const RICH = false;");
    }
    format!(
        "{walk}\nconst PHOTON_BUCKETS: u32 = {}u;\nconst PHOTON_SLOTS: u32 = {}u;\nconst PHOTON_REGIONS: u32 = {}u;\n{}\n{}\n{}\n{}",
        crate::caustics::BUCKETS,
        crate::caustics::SLOTS,
        crate::caustics::REGIONS,
        body,
        include_str!("../photon.wgsl"),
        crate::GRAPH_WGSL,
        crate::FILM_WGSL
    )
}

const TRACE: &str = include_str!("../trace.wgsl");
const BLUE_DIMS: &str = "const BLUE_DIMS = 12u;";
const RICH: &str = "const RICH = true;";

impl Pipelines {
    pub(super) fn new(device: &wgpu::Device, path: Path, cpu: bool) -> Pipelines {
        let (uni, ro, rw) = (Kind::Uniform, Kind::Storage { write: false }, Kind::Storage { write: true });
        let e = bindings::entry;
        let trace_bgl = bindings::trace_layout(device, path);
        // A software adapter compiles for a minute, once at the warm up, so it has the full kernel for every scene.
        let src = trace_source(path, cpu, cpu);
        let trace = pipeline(device, &trace_bgl, &src, "tracer-trace");
        let photons = pipeline_at(device, &trace_bgl, &src, "tracer-photons", "photons");
        let resolve_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[e(0, uni), e(1, ro), e(2, rw)],
        });
        let resolve = pipeline(device, &resolve_bgl, include_str!("../resolve.wgsl"), "tracer-resolve");
        let glow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[e(0, uni), e(1, ro), e(2, rw), e(3, ro), e(4, uni)],
        });
        let glow_src = format!("{}\n{}", include_str!("../resolve.wgsl"), include_str!("../resolve_bloom.wgsl"));
        let glow = pipeline_at(device, &glow_bgl, &glow_src, "tracer-resolve-bloom", "main_bloom");
        Pipelines {
            trace,
            rich: None,
            use_rich: false,
            path,
            cpu,
            photons,
            trace_bgl,
            resolve,
            resolve_bgl,
            glow,
            glow_bgl,
        }
    }

    pub(super) fn trace(&self) -> &wgpu::ComputePipeline {
        self.rich.as_ref().filter(|_| self.use_rich).unwrap_or(&self.trace)
    }

    /// Picks the kernel for a scene, `rich` when a material of it needs the whole one.
    pub(super) fn set_rich(&mut self, device: &wgpu::Device, rich: bool) {
        self.use_rich = rich && !self.cpu;
        if self.use_rich && self.rich.is_none() {
            let src = trace_source(self.path, false, true);
            self.rich = Some(pipeline(device, &self.trace_bgl, &src, "tracer-trace-rich"));
        }
    }
}

fn pipeline(device: &wgpu::Device, bgl: &wgpu::BindGroupLayout, src: &str, label: &str) -> wgpu::ComputePipeline {
    pipeline_at(device, bgl, src, label, "main")
}

pub(crate) fn pipeline_at(
    device: &wgpu::Device,
    bgl: &wgpu::BindGroupLayout,
    src: &str,
    label: &str,
    entry: &str,
) -> wgpu::ComputePipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(src.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(bgl)],
        immediate_size: 0,
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        module: &module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

#[cfg(test)]
#[test]
fn a_software_adapter_kernel_leaves_the_blue_noise_out() {
    assert!(TRACE.contains(BLUE_DIMS));
    assert!(trace_source(Path::Software, false, false).contains(BLUE_DIMS));
    assert!(trace_source(Path::Software, true, true).contains("const BLUE_DIMS = 0u;"));
    assert!(!trace_source(Path::Software, true, true).contains(BLUE_DIMS));
}

#[cfg(test)]
#[test]
fn the_plain_kernel_leaves_the_rough_glass_samples_out() {
    assert!(trace_source(Path::Software, false, true).contains(RICH));
    assert!(trace_source(Path::Software, false, false).contains("const RICH = false;"));
    assert!(!trace_source(Path::Software, false, false).contains(RICH));
}

#[cfg(test)]
#[path = "hlsl_tests.rs"]
mod hlsl_tests;
