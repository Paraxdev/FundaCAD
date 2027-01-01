use super::bindings::{self, Kind};
use super::Path;
use std::time::{Duration, Instant};

/// What the materials of a scene need the graph interpreter to draw, each holding all of the one before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Draws {
    #[default]
    Plain,
    /// A Picture node, an input the plain kernel does not drive or many values at once.
    Pictures,
    Vectors,
    Patterns,
}

/// What a scene's materials need beyond the plain trace kernel, which is faster without.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Extras {
    /// Rough glass and thin films, `GpuMaterial::rich`.
    pub rich: bool,
    pub draws: Draws,
    /// Worn edges or dirty corners.
    pub wear: bool,
    /// Sheen and the rest of lobes.wgsl, `GpuMaterial::lobed`.
    pub lobes: bool,
    /// The lines of a print, print.wgsl.
    pub printed: bool,
}

/// How many trace kernels there are, one per `Extras`.
pub const KERNELS: usize = 64;

impl Extras {
    pub(super) fn index(self) -> usize {
        self.rich as usize
            | (self.wear as usize) << 1
            | (self.draws as usize) << 2
            | (self.lobes as usize) << 4
            | (self.printed as usize) << 5
    }

    fn at(index: usize) -> Extras {
        let draws = [Draws::Plain, Draws::Pictures, Draws::Vectors, Draws::Patterns][index >> 2 & 3];
        let on = |bit: usize| index & bit != 0;
        Extras { rich: on(1), wear: on(2), draws, lobes: on(16), printed: on(32) }
    }
}

#[cfg(test)]
const RICH_ONLY: Extras = Extras { rich: true, draws: Draws::Plain, wear: false, lobes: false, printed: false };

pub(super) struct Pipelines {
    trace: wgpu::ComputePipeline,
    /// The trace kernel with more in it, each built when the first scene needs it.
    fuller: Vec<(Extras, wgpu::ComputePipeline)>,
    extras: Extras,
    pub built: Duration,
    path: Path,
    cpu: bool,
    photons: wgpu::ComputePipeline,
    /// The photon passes that run the graphs of the glass, by what those need, and the one the scene uses.
    photon_graphs: Vec<(Extras, wgpu::ComputePipeline)>,
    photon_extras: Option<Extras>,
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
pub(super) fn trace_source(path: Path, cpu: bool, extras: Extras) -> String {
    let walk = match path {
        Path::RayQuery => include_str!("../rq.wgsl").to_string(),
        Path::Software => format!("const STACK: u32 = {}u;\n{}", crate::bvh::STACK, include_str!("../sw.wgsl")),
    };
    let mut body = TRACE.to_string();
    if cpu {
        body = body.replace(BLUE_DIMS, "const BLUE_DIMS = 0u;");
    }
    if !extras.rich {
        body = body.replace(RICH, "const RICH = false;");
    }
    if !extras.lobes {
        body = body.replace(LOBES, "const LOBES = false;");
    }
    if !extras.printed {
        body = body.replace(PRINTED, "const PRINTED = false;");
    }
    format!(
        "{walk}\nconst PHOTON_BUCKETS: u32 = {}u;\nconst PHOTON_SLOTS: u32 = {}u;\nconst PHOTON_REGIONS: u32 = {}u;\n{}\n{}\n{}\n{}\n{}\n{}",
        crate::caustics::BUCKETS,
        crate::caustics::SLOTS,
        crate::caustics::REGIONS,
        body,
        include_str!("../photon.wgsl"),
        match extras.draws {
            Draws::Plain => edges(crate::GRAPH_PLAIN_WGSL.to_string(), extras.wear),
            Draws::Pictures => edges(format!("{}\n{FOOT}", crate::GRAPH_PICTURE_WGSL), extras.wear),
            Draws::Vectors => edges(format!("{}\n{FOOT}", crate::GRAPH_VECTOR_WGSL), extras.wear),
            Draws::Patterns => edges(format!("{}\n{FOOT}\n{CAMERA}", crate::GRAPH_WGSL), extras.wear),
        },
        crate::FILM_WGSL,
        crate::LOBES_WGSL,
        crate::PRINT_WGSL
    )
}

const FOOT: &str = include_str!("../picture_foot.wgsl");
const CAMERA: &str = include_str!("../camera_foot.wgsl");

fn edges(graph: String, on: bool) -> String {
    if on {
        graph
    } else {
        graph.replace(EDGES_ON, EDGES_OFF)
    }
}

const TRACE: &str = include_str!("../trace.wgsl");
const BLUE_DIMS: &str = "const BLUE_DIMS = 12u;";
const EDGES_ON: &str = "const G_EDGES: bool = true;";
const EDGES_OFF: &str = "const G_EDGES: bool = false;";
const RICH: &str = "const RICH = true;";
const LOBES: &str = "const LOBES = true;";
const PRINTED: &str = "const PRINTED = true;";
const PHOTON_GRAPHS: &str = "const PHOTON_GRAPHS = true;";

impl Pipelines {
    pub(super) fn new(device: &wgpu::Device, path: Path, cpu: bool) -> Pipelines {
        let (uni, ro, rw) = (Kind::Uniform, Kind::Storage { write: false }, Kind::Storage { write: true });
        let e = bindings::entry;
        let trace_bgl = bindings::trace_layout(device, path);
        // A software adapter compiles for a minute, once at the warm up, so its first kernel has the rough glass too.
        let extras = Extras { rich: cpu, ..Extras::default() };
        let src = trace_source(path, cpu, extras);
        let trace = pipeline(device, &trace_bgl, &src, "tracer-trace");
        let plain = src.replace(PHOTON_GRAPHS, "const PHOTON_GRAPHS = false;");
        let photons = pipeline_at(device, &trace_bgl, &plain, "tracer-photons", "photons");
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
        let (fuller, built) = (vec![], Duration::ZERO);
        Pipelines {
            trace,
            fuller,
            extras,
            built,
            path,
            cpu,
            photons,
            photon_graphs: vec![],
            photon_extras: None,
            trace_bgl,
            resolve,
            resolve_bgl,
            glow,
            glow_bgl,
        }
    }

    pub(super) fn trace(&self) -> &wgpu::ComputePipeline {
        self.fuller.iter().find(|(e, _)| *e == self.extras).map_or(&self.trace, |(_, p)| p)
    }

    pub(super) fn photons(&self) -> &wgpu::ComputePipeline {
        let own = self.photon_graphs.iter().find(|(e, _)| Some(*e) == self.photon_extras);
        own.map_or(&self.photons, |(_, p)| p)
    }

    #[cfg(test)]
    pub(super) fn extras(&self) -> Extras {
        self.extras
    }

    fn run_as(&self, wanted: Extras) -> Extras {
        Extras { rich: wanted.rich || self.cpu, ..wanted }
    }

    fn has(&self, extras: Extras) -> bool {
        extras == self.run_as(Extras::default()) || self.fuller.iter().any(|(e, _)| *e == extras)
    }

    /// Which kernels are built, by `Extras::index`.
    pub(super) fn ready(&self) -> [bool; KERNELS] {
        std::array::from_fn(|i| self.has(self.run_as(Extras::at(i))))
    }

    /// Picks the kernel for a scene and builds it the first time.
    pub(super) fn set_extras(&mut self, device: &wgpu::Device, wanted: Extras) {
        self.extras = self.run_as(wanted);
        if !self.has(self.extras) {
            let started = Instant::now();
            let src = trace_source(self.path, self.cpu, self.extras);
            self.fuller.push((self.extras, pipeline(device, &self.trace_bgl, &src, "tracer-trace-fuller")));
            self.built += started.elapsed();
        }
    }

    /// Picks the photon pass, `glass` being what the glass with a graph needs, none without such glass.
    pub(super) fn set_photon_graphs(&mut self, device: &wgpu::Device, glass: Option<Extras>) {
        self.photon_extras = glass.map(|e| Extras { rich: self.cpu, lobes: false, printed: false, ..e });
        let Some(extras) = self.photon_extras.filter(|e| !self.photon_graphs.iter().any(|(b, _)| b == e)) else {
            return;
        };
        let started = Instant::now();
        let src = trace_source(self.path, self.cpu, extras);
        let built = pipeline_at(device, &self.trace_bgl, &src, "tracer-photon-graphs", "photons");
        self.photon_graphs.push((extras, built));
        self.built += started.elapsed();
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
    assert!(trace_source(Path::Software, false, Extras::default()).contains(BLUE_DIMS));
    assert!(trace_source(Path::Software, true, RICH_ONLY).contains("const BLUE_DIMS = 0u;"));
    assert!(!trace_source(Path::Software, true, RICH_ONLY).contains(BLUE_DIMS));
}

#[cfg(test)]
#[test]
fn the_plain_kernel_leaves_the_rough_glass_samples_out() {
    assert!(trace_source(Path::Software, false, RICH_ONLY).contains(RICH));
    assert!(trace_source(Path::Software, false, Extras::default()).contains("const RICH = false;"));
    assert!(!trace_source(Path::Software, false, Extras::default()).contains(RICH));
}

#[cfg(test)]
#[test]
fn only_a_scene_with_the_further_lobes_has_their_code() {
    let of = |lobes| trace_source(Path::RayQuery, false, Extras { lobes, ..Extras::default() });
    assert!(of(true).contains(LOBES));
    assert!(of(false).contains("const LOBES = false;") && !of(false).contains(LOBES));
}

#[cfg(test)]
#[test]
fn only_the_wearing_kernel_holds_the_edge_code() {
    for draws in [Draws::Plain, Draws::Pictures, Draws::Vectors, Draws::Patterns] {
        let of = |wear| trace_source(Path::RayQuery, false, Extras { draws, wear, ..Extras::default() });
        let (off, on) = (of(false), of(true));
        assert!(off.contains(EDGES_OFF) && !off.contains(EDGES_ON));
        assert!(on.contains(EDGES_ON) && !on.contains(EDGES_OFF));
    }
}

#[cfg(test)]
#[test]
fn every_kernel_has_a_place_of_its_own() {
    for i in 0..KERNELS {
        assert_eq!(Extras::at(i).index(), i);
    }
    let all = Extras { rich: true, draws: Draws::Patterns, wear: true, lobes: true, printed: true };
    assert_eq!(Extras::at(KERNELS - 1), all);
}

#[cfg(test)]
#[path = "hlsl_tests.rs"]
mod hlsl_tests;
