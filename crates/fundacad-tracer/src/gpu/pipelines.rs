use super::bindings::{self, Kind};
use super::Path;

/// What the materials of a scene need the trace kernel to draw, each holding all of the one before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Draws {
    #[default]
    Plain,
    Pictures,
    Vectors,
    Patterns,
}

pub(super) struct Pipelines {
    trace: wgpu::ComputePipeline,
    /// The kernels that draw material pictures, and vector nodes too, each built once a scene needs it.
    pictured: Option<wgpu::ComputePipeline>,
    vectored: Option<wgpu::ComputePipeline>,
    patterned: Option<wgpu::ComputePipeline>,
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
pub(super) fn trace_source(path: Path, cpu: bool, draws: Draws) -> String {
    let walk = match path {
        Path::RayQuery => include_str!("../rq.wgsl").to_string(),
        Path::Software => format!("const STACK: u32 = {}u;\n{}", crate::bvh::STACK, include_str!("../sw.wgsl")),
    };
    format!(
        "{walk}\nconst PHOTON_BUCKETS: u32 = {}u;\nconst PHOTON_SLOTS: u32 = {}u;\nconst PHOTON_REGIONS: u32 = {}u;\n{}\n{}\n{}",
        crate::caustics::BUCKETS,
        crate::caustics::SLOTS,
        crate::caustics::REGIONS,
        if cpu { TRACE.replace(BLUE_DIMS, "const BLUE_DIMS = 0u;") } else { TRACE.to_string() },
        include_str!("../photon.wgsl"),
        match draws {
            Draws::Plain => crate::GRAPH_PLAIN_WGSL.to_string(),
            Draws::Pictures => format!("{}\n{FOOT}", crate::GRAPH_PICTURE_WGSL),
            Draws::Vectors => format!("{}\n{FOOT}", crate::GRAPH_VECTOR_WGSL),
            Draws::Patterns => format!("{}\n{FOOT}", crate::GRAPH_WGSL),
        }
    )
}

const FOOT: &str = include_str!("../picture_foot.wgsl");
const TRACE: &str = include_str!("../trace.wgsl");
const BLUE_DIMS: &str = "const BLUE_DIMS = 12u;";

impl Pipelines {
    pub(super) fn new(device: &wgpu::Device, path: Path, cpu: bool) -> Pipelines {
        let (uni, ro, rw) = (Kind::Uniform, Kind::Storage { write: false }, Kind::Storage { write: true });
        let e = bindings::entry;
        let trace_bgl = bindings::trace_layout(device, path);
        let src = trace_source(path, cpu, Draws::Plain);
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
            pictured: None,
            vectored: None,
            patterned: None,
            photons,
            trace_bgl,
            resolve,
            resolve_bgl,
            glow,
            glow_bgl,
        }
    }

    pub(super) fn need(&mut self, draws: Draws, device: &wgpu::Device, path: Path, cpu: bool) {
        let (slot, label) = match draws {
            Draws::Plain => return,
            Draws::Pictures => (&mut self.pictured, "tracer-trace-pictures"),
            Draws::Vectors => (&mut self.vectored, "tracer-trace-vectors"),
            Draws::Patterns => (&mut self.patterned, "tracer-trace-patterns"),
        };
        slot.get_or_insert_with(|| pipeline(device, &self.trace_bgl, &trace_source(path, cpu, draws), label));
    }

    pub(super) fn trace(&self, draws: Draws) -> &wgpu::ComputePipeline {
        let built = match draws {
            Draws::Plain => None,
            Draws::Pictures => self.pictured.as_ref(),
            Draws::Vectors => self.vectored.as_ref(),
            Draws::Patterns => self.patterned.as_ref(),
        };
        built.unwrap_or(&self.trace)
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
    assert!(trace_source(Path::Software, false, Draws::Plain).contains(BLUE_DIMS));
    assert!(trace_source(Path::Software, true, Draws::Plain).contains("const BLUE_DIMS = 0u;"));
    assert!(!trace_source(Path::Software, true, Draws::Plain).contains(BLUE_DIMS));
}

#[cfg(test)]
#[path = "hlsl_tests.rs"]
mod hlsl_tests;
