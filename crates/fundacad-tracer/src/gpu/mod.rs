mod accel;
mod adapter;
mod bindings;
pub use bindings::pictures_entry;
mod envmap;
mod frame;
mod photons;
mod picture;
mod pipelines;
mod prof;
pub use prof::wanted as profiling;
mod upload;
pub use pipelines::KERNELS;
pub use upload::kernel_of;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use crate::bloom::{Bloom, Chain};
use crate::denoise::{self, Denoiser, Quality, Tuning};
use crate::scene::{BodyDesc, Commit, Mesh, Scene};

use accel::{make_tlas, GpuAccel};
pub use adapter::{adapter_label, choose, choose_cpu, Candidate, Refusal};
use envmap::EnvMap;
pub use picture::{encode_png, picture_refusal, Picture};
pub(crate) use pipelines::pipeline_at;
use pipelines::Pipelines;
use upload::Shading;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Path {
    RayQuery,
    Software,
}

#[derive(Debug, Clone, Copy)]
pub struct TracerOptions {
    pub backends: wgpu::Backends,
    /// Never take ray queries even when the adapter has them.
    pub software: bool,
    /// Never take ray queries where this says so of the adapter's `check_key` for them.
    pub avoid_rays: Option<fn(&str) -> bool>,
    /// Only the system's software adapter (WARP, llvmpipe), on the software path.
    pub cpu: bool,
    /// Only adapters with this in their name, for benches and tests.
    pub adapter: Option<&'static str>,
    /// Copies uploads through staging buffers even where the GPU shares the CPU's memory.
    pub staged: bool,
    /// Keeps the denoise in full floats even where the GPU has half ones.
    pub full: bool,
}

impl Default for TracerOptions {
    /// No GL: on Windows its WGL thread exits inside the NVIDIA driver under the
    /// loader lock and deadlocks a vkCreateDevice running on another thread.
    fn default() -> Self {
        TracerOptions {
            backends: wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL,
            software: false,
            avoid_rays: None,
            cpu: false,
            adapter: None,
            staged: false,
            full: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Camera {
    pub eye: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    /// Vertical field of view in degrees, unused with `ortho`.
    pub fov: f32,
    #[serde(default)]
    pub ortho: Option<Ortho>,
    /// Ignored with `ortho`.
    #[serde(default)]
    pub lens: Option<Lens>,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { eye: [4.0, -6.0, 3.0], target: [0.0; 3], up: [0.0, 0.0, 1.0], fov: 50.0, ortho: None, lens: None }
    }
}

/// Parallel rays, `half_height` world units from the view centre to the top.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ortho {
    pub half_height: f32,
    /// How far behind the view's own eye the rays start, which a graph's depth is measured from.
    #[serde(default)]
    pub back: f32,
}

/// A thin lens: sharp at `focus_distance` along the view direction, rays from
/// a disc of `aperture_radius`, both world units.
#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lens {
    pub focus_distance: f32,
    pub aperture_radius: f32,
}

/// A light at infinity, a disc of `angular_radius` degrees around `direction`.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LightDesc {
    /// Towards the light.
    pub direction: [f32; 3],
    /// Linear, the irradiance it gives a surface facing it.
    pub color: [f32; 3],
    /// Degrees, 0 for a delta light.
    pub angular_radius: f32,
}

pub const MAX_LIGHTS: usize = 4;

/// Windows resets a GPU that runs one dispatch past about 2 s, so a band that
/// has not finished by this is stuck behind another process or a lost device.
pub const WAIT_LIMIT: Duration = Duration::from_secs(10);
/// A software adapter's band, after `warm_up` compiled the kernels.
pub const CPU_WAIT_LIMIT: Duration = Duration::from_secs(120);
/// WARP compiles the trace kernel at its first dispatch on one core, about 85 s on a fast desktop.
pub const CPU_WARM_LIMIT: Duration = Duration::from_secs(30 * 60);

/// Up to MAX_LIGHTS lights, held inline so a Look stays Copy. A longer list
/// keeps its strongest; a dark light or one with no direction is left out,
/// since a light sample picks by power.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Lights {
    len: usize,
    list: [LightDesc; MAX_LIGHTS],
}

impl Lights {
    pub fn new(lights: &[LightDesc]) -> Lights {
        let lit = |l: &&LightDesc| crate::bloom::luma(l.color) > 0.0 && l.direction.iter().any(|x| *x != 0.0);
        let mut v: Vec<LightDesc> = lights.iter().filter(lit).copied().collect();
        v.sort_by(|a, b| crate::bloom::luma(b.color).total_cmp(&crate::bloom::luma(a.color)));
        let mut out = Lights::default();
        for l in v.into_iter().take(MAX_LIGHTS) {
            out.list[out.len] = l;
            out.len += 1;
        }
        out
    }

    pub fn as_slice(&self) -> &[LightDesc] {
        &self.list[..self.len]
    }
}

impl<'de> serde::Deserialize<'de> for Lights {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Lights::new(&Vec::<LightDesc>::deserialize(d)?))
    }
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Look {
    pub sky_top: [f32; 3],
    pub sky_bottom: [f32; 3],
    pub env_intensity: f32,
    /// Towards the light; a zero vector turns the sun off. A delta light,
    /// used only when `lights` is absent.
    pub sun_dir: [f32; 3],
    pub sun_color: [f32; 3],
    pub exposure: f32,
    pub bounces: u32,
    /// The luminance an indirect contribution is scaled down to, against fireflies.
    pub firefly: f32,
    /// The same for light reaching the camera straight from a light or after one bounce, 0 for none.
    pub firefly_direct: f32,
    /// Bounces of each kind a path may take, each still under `bounces`.
    pub diffuse_bounces: u32,
    pub glossy_bounces: u32,
    pub transmission_bounces: u32,
    /// The bounce from which a dim path may be ended at random.
    pub roulette_start: u32,
    pub lights: Option<Lights>,
    /// What camera rays that miss show, linear. Absent, they show the sky.
    pub background: Option<[f32; 3]>,
    /// Degrees a Z up environment map is turned, azimuth a showing what it held at a + env_turn.
    pub env_turn: f32,
    /// Camera misses show the environment map over the background.
    pub environment_behind: bool,
    pub ground: Option<Ground>,
    /// Scene lights, sampled beside the discs and the map.
    pub lamps: crate::lamps::Lamps,
    /// The lines on `Printed` materials: the height of a layer, of the build plate and the width of a line.
    pub print: [f32; 3],
    /// Which run of random numbers the paths take, at most MAX_SEED.
    pub seed: u32,
    /// Plain random numbers in place of the blue noise. The software adapter always takes them.
    pub random_pattern: bool,
}

/// How samples are spread over the picture, apart from their count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sampling {
    /// The relative error at which a tile slows down, 0 to take every sample everywhere.
    pub noise_limit: f32,
    /// The samples every tile takes before it is judged.
    pub fewest: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GroundMode {
    /// Camera rays show the background darkened by the light the scene
    /// blocks from the plane; bounce and shadow rays pass through it.
    Shadow,
    /// Also any mode a later page sends.
    #[default]
    #[serde(other)]
    None,
}

/// The rig's ground: a square of side `extent` around `centre` at height `z`,
/// seen from above only.
#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ground {
    pub mode: GroundMode,
    pub z: f32,
    pub centre: [f32; 2],
    pub extent: f32,
    /// Sent for a lit ground, unused by the shadow mode.
    pub albedo: f32,
}

impl Look {
    /// The lights traced: `lights`, or else the sun as one delta light.
    pub fn light_list(&self) -> Lights {
        if let Some(l) = self.lights {
            return l;
        }
        let on = self.sun_dir.iter().any(|x| *x != 0.0) && self.sun_color.iter().any(|x| *x > 0.0);
        let sun = [LightDesc { direction: self.sun_dir, color: self.sun_color, angular_radius: 0.0 }];
        Lights::new(if on { &sun } else { &[] })
    }
}

/// How the light at a surface is estimated. Tests compare them; the app
/// always traces with Mis and its firefly clamp.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Estimator {
    #[default]
    Default,
    /// Light samples only, bounce rays never see a light.
    Nee,
    /// Bounce rays only, no light samples.
    Bsdf,
    /// Both, weighted by the power heuristic, without the clamp.
    Mis,
}

/// The most bounces of any kind the settings offer.
pub const MAX_BOUNCES: u32 = 64;

impl Default for Look {
    fn default() -> Self {
        Look {
            sky_top: [0.5, 0.7, 1.0],
            sky_bottom: [1.0, 1.0, 1.0],
            env_intensity: 1.0,
            sun_dir: [0.0; 3],
            sun_color: [0.0; 3],
            exposure: 1.0,
            bounces: 6,
            firefly: 10.0,
            firefly_direct: 0.0,
            diffuse_bounces: MAX_BOUNCES,
            glossy_bounces: MAX_BOUNCES,
            transmission_bounces: MAX_BOUNCES,
            roulette_start: 3,
            lights: None,
            background: None,
            env_turn: 0.0,
            environment_behind: false,
            ground: None,
            lamps: Default::default(),
            print: [0.2, 0.0, 0.42],
            seed: 0,
            random_pattern: false,
        }
    }
}

/// The uniform holds twice the seed as a float, exact up to 2^24.
pub const MAX_SEED: u32 = 999_999;

/// The relative error of a tile's mean adaptive sampling slows a tile down at, for Standard and High.
pub const ADAPTIVE_TARGET: f32 = 0.01;
pub const ADAPTIVE_FINE: f32 = 0.005;
/// The relative luminance noise per sample at and above which a tile takes every sample.
pub const ADAPTIVE_FULL: f32 = 0.4;
/// How much of the per sample variance the blue noise sequence leaves in a pixel's mean, measured on the blotch lab.
/// Only a pixel that took every sample, has enough of them and smooth, low noise around it keeps that share.
pub const STRATIFIED: f32 = 0.5;
pub const STRATIFIED_FROM: u32 = 16;
/// The relative luminance noise per sample above which a pixel's spread is fireflies or caustics, not smooth noise.
pub const STRATIFIED_NOISE: f32 = 1.0;
/// Samples every tile takes before its error is trusted.
pub const ADAPTIVE_FROM: u32 = 8;
/// The side of an adaptive sampling tile, the trace kernel's workgroup.
pub const TILE: u32 = 8;

/// The tiles across and down a frame.
pub fn tiles(w: u32, h: u32) -> (u32, u32) {
    (w.div_ceil(TILE), h.div_ceil(TILE))
}

/// The AOV buffer: three vec4 per pixel, then a vec4 per tile for each sample parity, trace.wgsl tile_slot.
pub(crate) fn aov_bytes(w: u32, h: u32) -> u64 {
    let (tw, th) = tiles(w, h);
    w as u64 * h as u64 * 48 + tw as u64 * th as u64 * 32
}

pub(crate) fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    // Only ever f32, u32 and arrays of them, which have no padding.
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

/// MAPPABLE_PRIMARY_BUFFERS where the GPU has no memory of its own: `buffer` then writes the GPU's copy in place.
/// On a discrete GPU a mappable buffer sits behind the bus and slows every read down.
fn sharing(features: wgpu::Features, device_type: wgpu::DeviceType) -> wgpu::Features {
    match device_type {
        wgpu::DeviceType::IntegratedGpu => features & wgpu::Features::MAPPABLE_PRIMARY_BUFFERS,
        _ => wgpu::Features::empty(),
    }
}

pub(crate) fn buffer(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    data: &[u8],
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    let direct = !data.is_empty() && device.features().contains(wgpu::Features::MAPPABLE_PRIMARY_BUFFERS);
    let b = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (data.len() as u64).max(16).next_multiple_of(16),
        usage: if direct { usage | wgpu::BufferUsages::MAP_WRITE } else { usage },
        mapped_at_creation: direct,
    });
    if direct {
        // Only a buffer the device refused has no range, its error is already on the way to the tracer's fault.
        if let Ok(mut to) = b.get_mapped_range_mut(..data.len() as u64) {
            to.copy_from_slice(data);
        }
        b.unmap();
    } else {
        queue.write_buffer(&b, 0, data);
    }
    b
}

pub(crate) fn storage(device: &wgpu::Device, size: u64, extra: wgpu::BufferUsages) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: size.max(16),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | extra,
        mapped_at_creation: false,
    })
}

pub struct Tracer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    path: Path,
    adapter: String,
    driver: String,
    warm: bool,
    cpu: bool,
    scene: Scene<GpuAccel>,
    pipes: Pipelines,
    uniform: wgpu::Buffer,
    resolve_uniform: wgpu::Buffer,
    accum: wgpu::Buffer,
    aov: wgpu::Buffer,
    out: wgpu::Buffer,
    shading: Shading,
    insts: wgpu::Buffer,
    mats: wgpu::Buffer,
    env: EnvMap,
    blue: wgpu::TextureView,
    /// The material graphs' pictures and the atlas they came from.
    pictures: (u64, wgpu::TextureView),
    adaptive: bool,
    /// Set, it takes the place of `adaptive` and of what the quality implies.
    sampling: Option<Sampling>,
    keep_guides: bool,
    emitters: upload::Emitters,
    lamp_table: upload::LampTable,
    /// Goes up with each new lights buffer, so a bind group of the old one is made again.
    lights_made: u64,
    caustics: photons::Caustics,
    /// World box of the visible bodies, min and max.
    bounds: Option<[[f32; 3]; 2]>,
    instance_uploads: u64,
    n_inst: u32,
    bind: Option<(u64, wgpu::BindGroup)>,
    resolve_bind: Option<wgpu::BindGroup>,
    glow_uniform: wgpu::Buffer,
    chain: Option<Chain>,
    bloom: Option<Bloom>,
    /// The denoised colour over the exposure, as accum's layout, for a bloom.
    hdr: wgpu::Buffer,
    w: u32,
    h: u32,
    sample: u32,
    row0: u32,
    rows: u32,
    coarse_out: bool,
    /// The view is moving, so samples take fewer bounces and subsurface steps.
    moving: bool,
    /// The time of the last whole sample since the scene or the size changed. A cut sample says nothing, its top rows
    /// are often cheap sky.
    sample_cost: Option<Duration>,
    /// sample_cost of the other of moving and still, kept across a flip.
    other_cost: Option<Duration>,
    /// The time in bands of the sample under way.
    spent: Duration,
    cap: u32,
    camera: Camera,
    look: Look,
    estimator: Estimator,
    held: Option<Held>,
    quality: Quality,
    tuning: Tuning,
    job: Option<Job>,
    early_from: u32,
    early: Early,
    denoise_error: Option<String>,
    fault: Arc<Mutex<Fault>>,
    buffer_limit: u64,
    stalled: bool,
    prof: Option<prof::Prof>,
    funda: std::sync::OnceLock<Result<Arc<crate::funda::Gpu>, String>>,
}

/// The first loss and the first uncaptured error. Not behind the frames
/// State lock: wgpu runs both handlers inside the call that hit them, which
/// already holds that lock.
#[derive(Default)]
struct Fault {
    lost: Option<String>,
    error: Option<String>,
}

/// The last frame handed out, shown again while nothing can change it.
struct Held {
    key: FrameKey,
    pixels: Vec<u8>,
    denoised: bool,
    /// What `pixels` were resolved with.
    bloom: Option<Bloom>,
    denoise: Option<Denoised>,
}

/// The denoise result tone mapped as it is, and in linear for a bloom.
struct Denoised {
    plain: Vec<u8>,
    hdr: Vec<[f32; 4]>,
    by: Denoiser,
    /// Why Open Image Denoise gave way to the filter.
    note: Option<String>,
}

/// Generation, samples and size: what a frame was traced for.
type FrameKey = (u64, u32, (u32, u32));

/// A denoise running on its own thread; a result for an older key is dropped.
struct Job {
    key: FrameKey,
    rx: mpsc::Receiver<Result<Denoised, String>>,
}

/// The denoise shown while the samples still come: the newest result and the one under way.
#[derive(Default)]
struct Early {
    job: Option<mpsc::Receiver<Result<Denoised, String>>>,
    /// The samples the newest was started at.
    at: u32,
    shown: Option<(Denoised, Vec<u8>, Option<Bloom>)>,
}

/// Every adapter of `backends`, from one instance at a time. Note: two
/// threads making Vulkan instances at once on Windows sometimes get none
/// back, and the tracer then lands on DX12, whose FXC compiler refuses the
/// trace kernel. A missing Vulkan is asked for once more for the same reason,
/// since the app's own renderer makes instances outside this lock.
pub(crate) fn enumerate(backends: wgpu::Backends) -> Vec<wgpu::Adapter> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _held = LOCK.lock().unwrap_or_else(|p| p.into_inner());
    let once = || {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = backends;
        let instance = wgpu::Instance::new(desc);
        futures_executor::block_on(instance.enumerate_adapters(backends))
    };
    let vulkan = |a: &[wgpu::Adapter]| a.iter().any(|a| a.get_info().backend == wgpu::Backend::Vulkan);
    // Set once two tries in a row found no Vulkan, so a machine without it pays for the second instance once.
    static ABSENT: AtomicBool = AtomicBool::new(false);
    let adapters = once();
    if !backends.contains(wgpu::Backends::VULKAN) || ABSENT.load(Ordering::Relaxed) || vulkan(&adapters) {
        return adapters;
    }
    let again = once();
    if vulkan(&again) {
        again
    } else {
        ABSENT.store(true, Ordering::Relaxed);
        adapters
    }
}

/// The software adapter among `backends`, else the one wgpu falls back to. Note: WARP runs the kernels FXC
/// compiles wrong (every sample comes out white), so on Windows it gets DXC, and without dxcompiler.dll and
/// dxil.dll there is no software tracer.
fn software_adapter(backends: wgpu::Backends) -> Result<wgpu::Adapter, Refusal> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = backends;
    if cfg!(windows) {
        let dxc = dxc_path().ok_or_else(|| {
            Refusal::Device(
                "the software adapter needs the DirectX shader compiler, dxcompiler.dll and dxil.dll, which are missing"
                    .into(),
            )
        })?;
        desc.backends &= wgpu::Backends::DX12;
        desc.backend_options.dx12.shader_compiler =
            wgpu::Dx12Compiler::DynamicDxc { dxc_path: dxc.to_string_lossy().into_owned() };
    }
    let backends = desc.backends;
    let instance = wgpu::Instance::new(desc);
    let mut adapters = futures_executor::block_on(instance.enumerate_adapters(backends));
    let found: Vec<Candidate> = adapters.iter().map(Candidate::of).collect();
    if let Ok(i) = choose_cpu(&found) {
        return Ok(adapters.swap_remove(i));
    }
    let adapter = futures_executor::block_on(
        instance.request_adapter(&wgpu::RequestAdapterOptions { force_fallback_adapter: true, ..Default::default() }),
    )
    .map_err(|_| Refusal::NoAdapter)?;
    let c = Candidate::of(&adapter);
    choose_cpu(std::slice::from_ref(&c)).map(|_| adapter)
}

/// dxcompiler.dll beside the app, on PATH, or in the newest Windows SDK, with dxil.dll in the same folder: DXC
/// loads it to sign the shaders, and a folder without it fails only at the first pipeline.
fn dxc_path() -> Option<std::path::PathBuf> {
    const DLL: &str = "dxcompiler.dll";
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join(DLL)));
    let on_path: Vec<_> =
        std::env::var_os("PATH").map(|p| std::env::split_paths(&p).map(|d| d.join(DLL)).collect()).unwrap_or_default();
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    let kits = std::env::var_os("ProgramFiles(x86)")
        .map(|p| std::path::PathBuf::from(p).join("Windows Kits").join("10").join("bin"));
    let mut sdks: Vec<_> = kits
        .and_then(|k| std::fs::read_dir(k).ok())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("10.")))
        .collect();
    sdks.sort();
    let sdk = sdks.into_iter().rev().map(|d| d.join(arch).join(DLL));
    beside.into_iter().chain(on_path).chain(sdk).find(|p| p.is_file() && p.with_file_name("dxil.dll").is_file())
}

pub(crate) fn check_key(adapter: &str, driver: &str, path: Path, cpu: bool) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    for part in [
        adapter,
        driver,
        env!("CARGO_PKG_VERSION"),
        &pipelines::trace_source(path, cpu, pipelines::Extras { rich: true, wear: true, ..Default::default() }),
        include_str!("../resolve.wgsl"),
        include_str!("../resolve_bloom.wgsl"),
        &format!("{} {} {}", crate::selfcheck::W, crate::selfcheck::H, crate::selfcheck::CPU_SPP),
    ] {
        h.update((part.len() as u64).to_le_bytes());
        h.update(part.as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

impl Tracer {
    pub fn new(opts: TracerOptions) -> Result<Tracer, Refusal> {
        let adapter = if opts.cpu {
            software_adapter(opts.backends)?
        } else {
            let mut adapters = enumerate(opts.backends);
            adapters.retain(|a| opts.adapter.is_none_or(|n| a.get_info().name.contains(n)));
            let allow_cpu = std::env::var_os("FUNDACAD_TRACER_ALLOW_CPU").is_some();
            let found: Vec<Candidate> = adapters.iter().map(Candidate::of).collect();
            adapters.swap_remove(choose(&found, allow_cpu)?)
        };
        let cpu = adapter.get_info().device_type == wgpu::DeviceType::Cpu;
        let profiled = prof::wanted();
        let timestamps =
            if profiled { adapter.features() & wgpu::Features::TIMESTAMP_QUERY } else { wgpu::Features::empty() };
        let info = adapter.get_info();
        let label = adapter_label(&info.name, info.backend, info.device_type);
        let driver = format!("{} {}", info.driver, info.driver_info).trim().to_string();
        let hw = !opts.software
            && !cpu
            && adapter.features().contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY)
            && !opts.avoid_rays.is_some_and(|avoid| avoid(&check_key(&label, &driver, Path::RayQuery, cpu)));
        let shared = if opts.staged { wgpu::Features::empty() } else { sharing(adapter.features(), info.device_type) };
        let half = if opts.full { wgpu::Features::empty() } else { adapter.features() & wgpu::Features::SHADER_F16 };
        // Default limits leave every acceleration structure limit at 0 and
        // allow 8 storage buffers where the software path binds 13, so the
        // device takes the adapter's own.
        let (device, queue) = futures_executor::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("fundacad-tracer"),
            required_features: timestamps
                | shared
                | half
                | if hw { wgpu::Features::EXPERIMENTAL_RAY_QUERY } else { wgpu::Features::empty() },
            required_limits: adapter.limits(),
            experimental_features: if hw {
                unsafe { wgpu::ExperimentalFeatures::enabled() }
            } else {
                wgpu::ExperimentalFeatures::disabled()
            },
            ..Default::default()
        }))
        .map_err(|e| Refusal::Device(e.to_string()))?;
        let path = if hw { Path::RayQuery } else { Path::Software };
        let limits = device.limits();
        let buffer_limit = limits.max_buffer_size.min(limits.max_storage_buffer_binding_size as u64);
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

        let pipes = Pipelines::new(&device, path, cpu);
        let prof = profiled.then(|| prof::Prof::new(&device, &queue));

        let glow_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: frame::UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let resolve_uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Room for one element of the largest bound struct (Inst, 144 bytes):
        // frames run before the first scene lands.
        let empty = |d: &wgpu::Device| storage(d, 256, wgpu::BufferUsages::empty());
        let shading = Shading {
            pos: empty(&device),
            nrm: empty(&device),
            idx: empty(&device),
            slots: empty(&device),
            cols: empty(&device),
            nodes: empty(&device),
            order: empty(&device),
            offsets: HashMap::new(),
            worn: Default::default(),
            coords: Default::default(),
        };
        let mut accel = GpuAccel { device: device.clone(), queue: queue.clone(), hw, tlas: None };
        if hw {
            accel.tlas = Some(make_tlas(&device, &queue, &[]));
        }
        let env = EnvMap::new(&device, &queue, None);
        let blue = crate::blue::texture(&device, &queue);
        let pictures = (0, crate::pictures::upload(&device, &queue, &Default::default()));
        let caustics = photons::Caustics::new(&device, path, cpu);
        let mut t = Tracer {
            env,
            insts: empty(&device),
            mats: empty(&device),
            accum: empty(&device),
            aov: empty(&device),
            out: empty(&device),
            hdr: empty(&device),
            device,
            queue,
            path,
            adapter: label,
            warm: false,
            driver,
            cpu,
            scene: Scene::new(accel),
            pipes,
            uniform,
            resolve_uniform,
            shading,
            emitters: Default::default(),
            lamp_table: Default::default(),
            lights_made: 0,
            caustics,
            bounds: None,
            instance_uploads: 0,
            n_inst: 0,
            bind: None,
            resolve_bind: None,
            glow_uniform,
            chain: None,
            bloom: None,
            w: 0,
            h: 0,
            sample: 0,
            row0: 0,
            // A software adapter's first band is small, its later ones follow adapt_rows.
            rows: if cpu { 8 } else { 0 },
            coarse_out: false,
            moving: false,
            sample_cost: None,
            other_cost: None,
            spent: Duration::ZERO,
            cap: 256,
            camera: Camera::default(),
            look: Look::default(),
            estimator: Estimator::Default,
            held: None,
            quality: Quality::default(),
            tuning: Tuning::default(),
            job: None,
            early_from: 0,
            early: Early::default(),
            denoise_error: None,
            fault,
            buffer_limit,
            stalled: false,
            prof,
            funda: std::sync::OnceLock::new(),
            blue,
            pictures,
            adaptive: false,
            sampling: None,
            keep_guides: false,
        };
        t.resize(64, 64);
        Ok(t)
    }

    pub fn path(&self) -> Path {
        self.path
    }
    /// Runs on a software adapter.
    pub fn on_cpu(&self) -> bool {
        self.cpu
    }
    /// Why the GPU stopped: a lost device, else the first error wgpu raised.
    /// Once set, frames are black and no GPU work follows.
    pub fn fault(&self) -> Option<String> {
        let f = self.fault.lock().unwrap_or_else(|p| p.into_inner());
        f.lost.clone().or_else(|| f.error.clone())
    }
    /// How many times the instance rows and the emitter table were uploaded.
    #[doc(hidden)]
    /// Which trace kernels are built, at `kernel_of` the one a scene runs on. The rest are built when a scene first
    /// needs them, which holds `apply` up for seconds.
    pub fn kernels(&self) -> [bool; KERNELS] {
        self.pipes.ready()
    }

    /// The time building kernels took since the last call.
    pub fn take_build_time(&mut self) -> Duration {
        std::mem::take(&mut self.pipes.built)
    }

    pub fn instance_uploads(&self) -> u64 {
        self.instance_uploads
    }

    /// Fakes a GPU that never finishes: every later wait times out without asking it.
    #[doc(hidden)]
    pub fn stall_gpu_for_test(&mut self) {
        self.stalled = true;
    }

    #[doc(hidden)]
    pub fn lose_device_for_test(&self) {
        self.device.destroy();
    }
    pub fn adapter(&self) -> &str {
        &self.adapter
    }
    /// The driver's name and version as the adapter reports them, empty when it reports none.
    pub fn driver(&self) -> &str {
        &self.driver
    }
    /// Each kernel has run once, see `warm_up`.
    pub fn warm(&self) -> bool {
        self.warm
    }
    /// What a passed self check holds for: this adapter, its driver, this tracer and its kernels.
    pub fn check_key(&self) -> String {
        check_key(&self.adapter, &self.driver, self.path, self.cpu)
    }
    pub fn samples(&self) -> u32 {
        self.sample
    }
    pub fn generation(&self) -> u64 {
        self.scene.generation()
    }
    /// The sample cap is reached; the picture will not change until the scene,
    /// camera, look or cap does.
    pub fn done(&self) -> bool {
        self.sample >= self.cap
    }
    pub fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }

    pub fn resize(&mut self, w: u32, h: u32) {
        let (w, h) = (w.max(1), h.max(1));
        if (w, h) == (self.w, self.h) {
            return;
        }
        (self.w, self.h) = (w, h);
        let px = w as u64 * h as u64;
        self.accum = storage(&self.device, px * 16, wgpu::BufferUsages::COPY_SRC);
        self.aov = storage(&self.device, aov_bytes(w, h), wgpu::BufferUsages::COPY_SRC);
        self.out = storage(&self.device, px * 4, wgpu::BufferUsages::COPY_SRC);
        self.hdr = storage(&self.device, px * 16, wgpu::BufferUsages::empty());
        if self.rows == 0 {
            self.rows = h;
        }
        self.resolve_bind = None;
        self.reset_untimed();
    }

    /// The first dispatch traces about this many paths, so one dispatch never
    /// holds the GPU long enough to stall the UI or trip the driver's timeout.
    /// Only the band size changes, the accumulation and the held frame stay.
    pub fn set_frame_budget(&mut self, paths: u32) {
        self.rows = (paths / self.w).clamp(8, self.h.next_multiple_of(8)).next_multiple_of(8);
    }

    pub fn set_cap(&mut self, cap: u32) {
        let done = self.done();
        self.cap = cap.max(1);
        // The frame held was not denoised, as the samples were still coming when it was made.
        if !done && self.done() {
            self.held = None;
        }
    }

    pub fn set_camera(&mut self, c: Camera) {
        if c != self.camera {
            self.camera = c;
            self.reset();
        }
    }

    pub fn set_look(&mut self, l: Look) {
        if l != self.look {
            self.look = l;
            self.reset_untimed();
        }
    }

    pub fn moving(&self) -> bool {
        self.moving
    }

    /// Cheaper samples while the view moves: fewer bounces and a shorter subsurface walk. A change restarts the
    /// samples, so a still view never keeps the cheap ones.
    pub fn set_moving(&mut self, on: bool) {
        if on != self.moving {
            self.moving = on;
            std::mem::swap(&mut self.sample_cost, &mut self.other_cost);
            self.reset();
        }
    }

    /// The pictures the material graphs sample. A new set starts the picture over.
    pub fn set_pictures(&mut self, atlas: &crate::pictures::Atlas) {
        if self.pictures.0 != atlas.key {
            self.pictures = (atlas.key, crate::pictures::upload(&self.device, &self.queue, atlas));
            self.bind = None;
            self.scene.touch();
        }
    }

    #[doc(hidden)]
    pub fn set_estimator(&mut self, e: Estimator) {
        if e != self.estimator {
            self.estimator = e;
            self.reset_untimed();
        }
    }

    pub fn set_bodies(&mut self, bodies: Vec<BodyDesc>) -> Vec<String> {
        self.scene.set_bodies(bodies)
    }

    pub fn add_mesh(&mut self, key: &str, mut mesh: Mesh) {
        if mesh.faces.len() != mesh.tri_count() {
            mesh.faces = mesh.face_ids();
        }
        self.scene.add_mesh(key, mesh);
    }

    pub fn set_colors(&mut self, key: &str, colors: Option<Vec<[f32; 3]>>) -> bool {
        self.scene.set_colors(key, colors)
    }

    /// Builds what the changes since the last apply need and restarts the
    /// accumulation when anything changed.
    pub fn apply(&mut self) -> Commit {
        let started = Instant::now();
        let c = self.scene.commit();
        let wearing = c.instances && self.wearing() != self.shading.worn.keys().cloned().collect();
        if c.geometry || c.blas_built > 0 || wearing {
            self.upload_geometry();
        }
        if c.instances || c.geometry || c.blas_built > 0 || c.tlas_built {
            self.upload_instances();
        }
        if c.reset {
            self.reset_untimed();
        }
        if let Some(p) = self.prof.as_ref().filter(|_| c.geometry || c.instances || c.blas_built > 0 || c.tlas_built) {
            p.cpu(prof::Cpu::Apply, started.elapsed());
        }
        c
    }

    fn clear_accum(&self) {
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.clear_buffer(&self.accum, 0, None);
        enc.clear_buffer(&self.aov, self.w as u64 * self.h as u64 * 48, None);
        self.queue.submit([enc.finish()]);
    }

    fn reset(&mut self) {
        if let Some(p) = self.prof.as_mut() {
            p.reset();
        }
        self.sample = 0;
        self.row0 = 0;
        self.early = Early::default();
        self.coarse_out = false;
        self.spent = Duration::ZERO;
        self.clear_accum();
        self.bind = None;
    }

    /// A reset of something a sample's time depends on, unlike a camera, which keeps it through a zoom.
    fn reset_untimed(&mut self) {
        self.sample_cost = None;
        self.other_cost = None;
        self.reset();
    }

    /// Bloom on the linear frame before tone mapping. Never restarts the
    /// samples: the held frame is resolved again on the next frame.
    pub fn set_bloom(&mut self, b: Option<Bloom>) {
        self.bloom = b;
    }

    /// Brings the held frame to the current bloom, from the accumulation or
    /// the denoised colour, only when the bloom changed since it was resolved.
    fn rebloom_held(&mut self) {
        let Some(h) = self.held.take() else { return };
        let mut h = h;
        if h.bloom != self.bloom {
            h.pixels = match (&h.denoise, self.bloom) {
                (Some(d), None) => d.plain.clone(),
                (Some(d), Some(_)) => {
                    self.queue.write_buffer(&self.hdr, 0, bytes(&d.hdr));
                    self.resolve_from(true)
                }
                (None, _) => self.resolve(),
            };
            h.bloom = self.bloom;
        }
        self.held = Some(h);
    }

    /// Adaptive sampling beside the denoise quality: High always takes it, `on` adds it to Standard. The samples
    /// held stay, a held denoise of them goes.
    pub fn set_adaptive(&mut self, on: bool) {
        let was = self.adaptive();
        self.adaptive = on;
        if self.adaptive() != was {
            self.job = None;
            self.held = None;
        }
    }

    /// How the samples are spread, whatever the denoise quality is. The samples held stay.
    pub fn set_sampling(&mut self, s: Sampling) {
        if self.sampling == Some(s) {
            return;
        }
        let guided = self.guided();
        self.sampling = Some(s);
        self.job = None;
        self.held = None;
        if !guided && self.guided() {
            self.reset();
        }
    }

    /// Keeps the guides with the denoise off too, so turning it on needs no new samples.
    pub fn set_keep_guides(&mut self, on: bool) {
        let guided = self.guided();
        self.keep_guides = on;
        if !guided && self.guided() {
            self.reset();
        }
    }

    /// Whether each sample adds to the guides, a running mean that has to start with the first one.
    pub(super) fn guided(&self) -> bool {
        self.quality != Quality::Off || self.keep_guides || self.adaptive()
    }

    /// Denoises from `sample` on while the samples still come, again at each doubling, 0 to wait for the cap.
    pub fn set_early_denoise(&mut self, sample: u32) {
        if self.early_from != sample {
            self.early_from = sample;
            self.early = Early::default();
        }
    }

    pub fn adaptive(&self) -> bool {
        if let Some(s) = self.sampling {
            return s.noise_limit > 0.0;
        }
        self.quality != Quality::Off && (self.adaptive || self.quality == Quality::High)
    }

    /// The relative error a pixel's mean aims for, the samples before it is judged and the noise per sample that
    /// takes every sample, zeros when off. It needs the guides' mean squared luminance.
    pub(super) fn adaptive_target(&self, guides: bool) -> (f32, f32, f32) {
        if !guides || !self.adaptive() {
            return (0.0, 0.0, 0.0);
        }
        if let Some(s) = self.sampling {
            return (s.noise_limit, s.fewest.max(1) as f32, ADAPTIVE_FULL);
        }
        let target = if self.quality == Quality::High { ADAPTIVE_FINE } else { ADAPTIVE_TARGET };
        (target, ADAPTIVE_FROM as f32, ADAPTIVE_FULL)
    }

    /// The weights the cap is denoised with; a change drops a held result and
    /// denoises again, keeping the samples.
    pub fn set_denoise(&mut self, q: Quality) {
        if q == self.quality {
            return;
        }
        let guided = self.guided();
        self.quality = q;
        self.job = None;
        self.early = Early::default();
        if !guided {
            self.reset();
        }
        // Even a raw held frame goes: its denoise was just dropped, and the next frame at the cap starts a new one.
        self.held = None;
    }

    /// Which denoiser runs, with guides or not and how strongly; a change denoises the held samples again.
    pub fn set_denoise_tuning(&mut self, t: Tuning) {
        if t == self.tuning {
            return;
        }
        self.tuning = t;
        self.job = None;
        self.early = Early::default();
        self.held = None;
    }

    /// The frame handed out is the denoised one for the current scene.
    pub fn denoised(&self) -> bool {
        self.done() && self.held.as_ref().is_some_and(|h| h.denoised && h.key == self.key())
    }

    /// What cleaned the held frame at the cap.
    pub fn denoised_by(&self) -> Option<Denoiser> {
        self.held.as_ref().filter(|h| h.denoised && h.key == self.key()).and_then(|h| h.denoise.as_ref()).map(|d| d.by)
    }

    /// Why the last denoise gave no frame, or fell back to the filter.
    pub fn denoise_error(&self) -> Option<&str> {
        self.denoise_error.as_deref()
    }

    #[doc(hidden)]
    pub fn denoise_input_now(&self) -> denoise::Input {
        self.denoise_input()
    }

    fn denoise_input(&self) -> denoise::Input {
        let aov = self.read_aovs();
        let e2 = self.look.exposure * self.look.exposure;
        let color: Vec<f32> = self.read_hdr().into_iter().flatten().collect();
        let mut surface: Vec<[f32; 4]> =
            aov.chunks_exact(3).map(|p| [p[2][0], p[2][1], p[2][2].abs(), p[2][3] * e2]).collect();
        let lums: Vec<f32> = color.chunks_exact(3).map(|c| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).collect();
        let noise: Vec<f32> =
            surface.iter().zip(&lums).map(|(s, l)| (s[3] - l * l).abs().sqrt() / (l.max(0.0) + 0.02)).collect();
        let tile = self.read_tiles();
        let (w, h) = (self.w as usize, self.h as usize);
        let tw = tiles(self.w, self.h).0 as usize;
        let all = self.sample.max(1) as f32;
        for (i, s) in surface.iter_mut().enumerate() {
            let (x, y) = (i % w, i / w);
            let mean_var = tile[(y / TILE as usize) * tw + x / TILE as usize][1];
            // A tile that took every sample at chance 1 has a mean's variance of exactly 1 / all of one sample's.
            let full = mean_var <= 0.0 || mean_var * all <= 1.001;
            // The denoise reads one count for every pixel, so a thinned tile's spread is scaled to its mean's error.
            let scale = if full { 1.0 } else { mean_var * all };
            // The per sample spread overstates the error of a stratified mean, but only where the noise is smooth.
            let glass = s[0] >= 8_388_608.0 && s[0] as u32 & 1 == 1;
            // The software adapter's kernel has no blue noise, see trace_source.
            let smooth = full
                && !self.cpu
                && !self.look.random_pattern
                && !glass
                && self.sample >= STRATIFIED_FROM
                && (y.saturating_sub(1)..(y + 2).min(h))
                    .all(|v| (x.saturating_sub(1)..(x + 2).min(w)).all(|u| noise[v * w + u] < STRATIFIED_NOISE));
            let l = lums[i];
            s[3] = l * l + (s[3] - l * l).abs() * scale * if smooth { STRATIFIED } else { 1.0 };
        }
        denoise::Input {
            width: self.w as usize,
            height: self.h as usize,
            color,
            albedo: aov.chunks_exact(3).flat_map(|p| [p[0][0], p[0][1], p[0][2]]).collect(),
            normal: aov.chunks_exact(3).flat_map(|p| [p[1][0], p[1][1], p[1][2]]).collect(),
            depth: aov.chunks_exact(3).map(|p| if p[1][3] > 0.0 { p[0][3] / p[1][3] } else { 0.0 }).collect(),
            samples: self.sample,
            surface: Some(surface),
            gpu: self.funda_gpu(),
        }
    }

    /// The FundaCAD denoise's pipelines, built the first time a denoise may take them.
    fn funda_gpu(&self) -> Option<Arc<crate::funda::Gpu>> {
        let engine = self.tuning.engine;
        let wanted =
            engine == denoise::Engine::Funda || (engine != denoise::Engine::Filter && crate::oidn::api().is_none());
        if !wanted {
            return None;
        }
        self.funda.get_or_init(|| crate::funda::Gpu::new(&self.device, &self.queue)).as_ref().ok().cloned()
    }

    fn start_denoise(&mut self) {
        if self.quality == Quality::Off {
            return;
        }
        match self.spawn_denoise() {
            Ok(rx) => self.job = Some(Job { key: self.key(), rx }),
            Err(e) => self.denoise_error = Some(e),
        }
    }

    fn spawn_denoise(&self) -> Result<mpsc::Receiver<Result<Denoised, String>>, String> {
        let input = self.denoise_input();
        let (tx, rx) = mpsc::channel();
        let quality = self.quality;
        let tuning = self.tuning;
        let e = if self.look.exposure > 0.0 { self.look.exposure } else { 1.0 };
        let spawned = std::thread::Builder::new().name("denoise".into()).spawn(move || {
            let (c, by, note) = denoise::run(&input, quality, tuning);
            let rgb: Vec<[f32; 3]> = c.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect();
            let d = Denoised {
                plain: denoise::tone_map(&rgb),
                hdr: rgb.iter().map(|p| [p[0] / e, p[1] / e, p[2] / e, 1.0]).collect(),
                by,
                note,
            };
            let _ = tx.send(Ok(d));
        });
        spawned.map(|_| rx).map_err(|e| e.to_string())
    }

    /// The newest early denoise at the current bloom, None before the first. Starts the next one when it is due.
    fn early_frame(&mut self) -> Option<Vec<u8>> {
        if self.early_from == 0 || self.quality == Quality::Off || self.moving {
            return None;
        }
        match self.early.job.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(Ok(d))) => {
                self.early.job = None;
                if d.plain.len() == (self.w * self.h * 4) as usize {
                    self.early.shown = Some((d, Vec::new(), None));
                }
            }
            Some(Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected)) => self.early.job = None,
            Some(Err(mpsc::TryRecvError::Empty)) | None => {}
        }
        let due = self.early_from.max(self.early.at.saturating_mul(2));
        if self.early.job.is_none() && !self.done() && self.sample >= due {
            self.early.at = self.sample;
            self.early.job = self.spawn_denoise().ok();
        }
        let (d, mut pixels, bloom) = self.early.shown.take()?;
        if pixels.is_empty() || bloom != self.bloom {
            pixels = if self.bloom.is_some() {
                self.queue.write_buffer(&self.hdr, 0, bytes(&d.hdr));
                self.resolve_from(true)
            } else {
                d.plain.clone()
            };
        }
        let out = pixels.clone();
        self.early.shown = Some((d, pixels, self.bloom));
        Some(out)
    }

    /// Takes a finished denoise into the held frame without tracing, for a
    /// page that stopped asking for frames at the cap.
    pub fn poll_denoise(&mut self) {
        if self.done() && self.held.as_ref().is_some_and(|h| h.key == self.key()) {
            self.collect_denoise();
            self.rebloom_held();
        }
    }

    pub fn denoising(&self) -> bool {
        self.job.as_ref().is_some_and(|j| j.key == self.key())
    }

    fn collect_denoise(&mut self) {
        let Some(job) = &self.job else { return };
        if job.key != self.key() {
            self.job = None;
            return;
        }
        let got = match job.rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("the denoise thread ended".to_string()),
            Ok(r) => r,
        };
        self.job = None;
        match got {
            Ok(d) if d.plain.len() == (self.w * self.h * 4) as usize => {
                self.denoise_error = d.note.clone();
                if let Some(h) = &mut self.held {
                    h.pixels = d.plain.clone();
                    h.bloom = None;
                    h.denoise = Some(d);
                    h.denoised = true;
                }
            }
            Ok(d) => {
                self.denoise_error = Some(format!("a {} byte denoise for a {}x{} frame", d.plain.len(), self.w, self.h))
            }
            Err(e) => self.denoise_error = Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_key_changes_with_the_adapter_and_the_driver() {
        let k = check_key("WARP (Dx12, software)", "10.0.26100.9818", Path::Software, true);
        assert_eq!(k, check_key("WARP (Dx12, software)", "10.0.26100.9818", Path::Software, true));
        assert_eq!(k.len(), 64);
        assert_ne!(k, check_key("llvmpipe (Vulkan, software)", "10.0.26100.9818", Path::Software, true));
        assert_ne!(k, check_key("WARP (Dx12, software)", "10.0.26100.9819", Path::Software, true));
        assert_ne!(k, check_key("WARP (Dx12, software)", "10.0.26100.9818", Path::RayQuery, true));
    }

    #[test]
    fn a_poll_that_times_out_names_the_limit() {
        let e = super::frame::settle(Err(wgpu::PollError::Timeout), WAIT_LIMIT).unwrap_err();
        assert!(e.contains("did not finish a frame within 10 s"), "{e}");
        assert!(super::frame::settle(Ok(wgpu::PollStatus::QueueEmpty), WAIT_LIMIT).is_ok());
    }

    #[test]
    fn a_denoised_frame_blooms_as_the_accumulation_it_came_from() {
        let Ok(mut t) = Tracer::new(TracerOptions { software: true, ..Default::default() }) else {
            eprintln!("skipped: no adapter");
            return;
        };
        let lamp: Vec<BodyDesc> = serde_json::from_str(
            r#"[{"id":"body1","key":"lamp","matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],
                 "materials":[{"color":[0,0,0],"emissive":[1,0.6,0.2],"emissiveIntensity":5}]}]"#,
        )
        .unwrap();
        t.set_bodies(lamp);
        t.add_mesh(
            "lamp",
            Mesh {
                positions: vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
                normals: vec![[0.0, 0.0, 1.0]; 4],
                indices: vec![0, 1, 2, 0, 2, 3],
                ..Default::default()
            },
        );
        t.set_camera(Camera {
            eye: [0.0, 0.0, 12.0],
            target: [0.0; 3],
            up: [0.0, 1.0, 0.0],
            fov: 50.0,
            ..Default::default()
        });
        t.set_look(Look { exposure: 1.7, sky_top: [0.1; 3], sky_bottom: [0.05; 3], ..Look::default() });
        t.set_denoise(Quality::Off);
        t.set_cap(1);
        let plain = t.frame(48, 32, Duration::from_millis(50));
        assert!(t.done());
        // A denoise that changed nothing: its colour is the exposed accumulation.
        let e = t.look.exposure;
        let hdr = t.read_hdr().iter().map(|c| [c[0] / e, c[1] / e, c[2] / e, 1.0]).collect();
        let h = t.held.as_mut().unwrap();
        h.denoise = Some(Denoised { plain: plain.clone(), hdr, by: Denoiser::Filter, note: None });
        h.denoised = true;
        let b = Bloom { strength: 0.8, radius: 0.5, threshold: 0.8, side: 0 };
        t.set_bloom(Some(b));
        let from_hdr = t.frame(48, 32, Duration::ZERO);
        let from_accum = t.resolve();
        assert_ne!(from_hdr, plain);
        let worst = from_hdr.iter().zip(&from_accum).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(worst <= 1, "the denoised bloom is {worst} codes off the accumulation's");
        t.set_bloom(None);
        assert_eq!(t.frame(48, 32, Duration::ZERO), plain);
    }
}

#[cfg(test)]
#[path = "memory_tests.rs"]
mod memory_tests;
