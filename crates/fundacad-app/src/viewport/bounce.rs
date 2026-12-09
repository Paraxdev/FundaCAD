//! Realtime indirect diffuse. Near the surface the occlusion's horizon search (ao.rs) gathers the light of what it
//! meets from the still frame history (jitter.rs), so each still frame adds one estimate and the history converges.
//! Farther off, and behind what the screen shows, a coarse grid of L1 SH probes around the model holds the light the
//! model sends each probe and how much of the room it hides. Each probe is six small cube faces drawn with the
//! studio's own shading, so materials, shadows and lamps match the frame, then projected to SH. The probes bake a
//! few a frame into a second volume, which is swapped in once it is whole. studio.wgsl reads the gather as
//! `bounce_map`, the probes as `probe_map` and where they stand as `probe_grid`.

#[cfg(test)]
#[path = "bounce_tests.rs"]
mod tests;

use glam::{Mat4, Vec2, Vec3, Vec4};
use gpui_wgpu::wgpu;
use std::cell::{Cell, RefCell};
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};

use super::ao::View;

/// The SH basis' constants for bands 0 and 1.
pub const Y0: f32 = 0.282_095;
pub const Y1: f32 = 0.488_603;
/// A cube face's side in texels.
pub const RES: u32 = 16;
/// Probes along the grid's longest side, and at least along each side.
pub const MAX_AXIS: u32 = 6;
pub const MIN_AXIS: u32 = 2;
pub const MAX_PROBES: u32 = MAX_AXIS * MAX_AXIS * MAX_AXIS;
/// The room beyond the model, as a share of its diagonal, the grid reaches on each side.
pub const MARGIN: f32 = 0.12;
/// The share of a probe's view that may be back faces before it counts as inside a body.
pub const BACK_LIMIT: f32 = 0.25;
/// Probes baked in one batch, and the triangles a frame's batch may draw across its cube faces.
pub const MAX_BATCH: u32 = 8;
pub const FRAME_TRIANGLES: u64 = 4_000_000;
/// How far along its normal a surface looks the probes up, as a share of the grid's smallest step.
pub const NORMAL_BIAS: f32 = 0.3;

const SCREEN: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const CAPTURE: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const CAPTURE_DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const PROBES: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// FUNDACAD_REALTIME_BOUNCE=0 turns the gather and the probes off.
pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FUNDACAD_REALTIME_BOUNCE").map_or(true, |v| v != "0"))
}

/// The L1 SH basis in direction `d`, ordered 00, 1-1 (y), 10 (z), 11 (x).
pub fn basis(d: Vec3) -> Vec4 {
    Vec4::new(Y0, Y1 * d.y, Y1 * d.z, Y1 * d.x)
}

/// The cosine weighted mean of the light the coefficients `c` hold over the hemisphere round `n`, irradiance over pi,
/// so a diffuse albedo times it is what the surface sends on.
pub fn irradiance(c: Vec4, n: Vec3) -> f32 {
    Y0 * c.x + 2.0 / 3.0 * Y1 * (c.y * n.y + c.z * n.z + c.w * n.x)
}

/// Cube face `f`'s forward and up, as its camera looks.
pub fn face_axes(f: usize) -> (Vec3, Vec3) {
    [
        (Vec3::X, Vec3::Z),
        (-Vec3::X, Vec3::Z),
        (Vec3::Y, Vec3::Z),
        (-Vec3::Y, Vec3::Z),
        (Vec3::Z, Vec3::Y),
        (-Vec3::Z, Vec3::Y),
    ][f]
}

/// The direction through face `f` at `s`, its texel's position from -1 to 1 with y up, as probes.wgsl `face_dir`.
pub fn face_dir(f: usize, s: Vec2) -> Vec3 {
    let (forward, up) = face_axes(f);
    let right = forward.cross(up);
    let up = right.cross(forward);
    (forward + right * s.x + up * s.y).normalize()
}

/// The camera of face `f` from `eye`.
pub fn face_view_proj(eye: Vec3, f: usize, near: f32, far: f32) -> Mat4 {
    let (forward, up) = face_axes(f);
    Mat4::perspective_rh(PI / 2.0, 1.0, near, far) * Mat4::look_at_rh(eye, eye + forward, up)
}

/// The texel at `x`, `y` of a face of `res`, from -1 to 1 with y up.
pub fn texel(x: u32, y: u32, res: u32) -> Vec2 {
    Vec2::new((x as f32 + 0.5) / res as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / res as f32 * 2.0)
}

/// The solid angle of a cube texel at `s` on a face of `res`.
pub fn texel_angle(s: Vec2, res: u32) -> f32 {
    let side = 2.0 / res as f32;
    side * side / (1.0 + s.length_squared()).powf(1.5)
}

/// What a cube texel of a capture saw. `Lit` is a front face whose second part comes from the room light, scaled by
/// the share of the room the probe sees, so a pocket does not bounce the light of a room it hides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen {
    Room,
    Front(Vec3),
    Lit(Vec3, Vec3),
    Back(Vec3),
}

/// One probe's light as L1 SH per channel, its visibility of the room, and whether it stands outside every body.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Probe {
    pub r: Vec4,
    pub g: Vec4,
    pub b: Vec4,
    pub vis: Vec4,
    pub valid: bool,
}

/// The CPU twin of probes.wgsl `fs_project`: the cube a probe captured, `seen(face, x, y)`, as SH.
pub fn project(res: u32, seen: impl Fn(usize, u32, u32) -> Seen) -> Probe {
    let mut p = Probe::default();
    let (mut back, mut total, mut open_sum) = (0.0, 0.0, 0.0);
    let mut room = [Vec4::ZERO; 3];
    for f in 0..6 {
        for y in 0..res {
            for x in 0..res {
                let s = texel(x, y, res);
                let w = texel_angle(s, res);
                let y4 = basis(face_dir(f, s)) * w;
                let (light, lit, open) = match seen(f, x, y) {
                    Seen::Room => (Vec3::ZERO, Vec3::ZERO, 1.0),
                    Seen::Front(c) => (c, Vec3::ZERO, 0.0),
                    Seen::Lit(c, r) => (c, r, 0.0),
                    Seen::Back(c) => {
                        back += w;
                        (c, Vec3::ZERO, 0.0)
                    }
                };
                let (light, lit) = (light.max(Vec3::ZERO), lit.max(Vec3::ZERO));
                p.r += y4 * light.x;
                p.g += y4 * light.y;
                p.b += y4 * light.z;
                room[0] += y4 * lit.x;
                room[1] += y4 * lit.y;
                room[2] += y4 * lit.z;
                p.vis += y4 * open;
                open_sum += w * open;
                total += w;
            }
        }
    }
    let open = open_sum / total;
    p.r += room[0] * open;
    p.g += room[1] * open;
    p.b += room[2] * open;
    p.valid = back / total <= BACK_LIMIT;
    p
}

/// Where the probes stand: `dims` of them from `lo`, `step` apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub lo: Vec3,
    pub step: Vec3,
    pub dims: [u32; 3],
}

impl Grid {
    /// The grid round a model's bounds, its cells as near cubes as the counts allow.
    pub fn around(lo: Vec3, hi: Vec3) -> Self {
        let margin = (hi - lo).length().max(1e-3) * MARGIN;
        let (lo, hi) = (lo - Vec3::splat(margin), hi + Vec3::splat(margin));
        let size = hi - lo;
        let cell = size.max_element() / (MAX_AXIS - 1) as f32;
        let count = |s: f32| ((s / cell).ceil() as u32 + 1).clamp(MIN_AXIS, MAX_AXIS);
        let dims = [count(size.x), count(size.y), count(size.z)];
        let step = size / Vec3::new(dims[0] as f32 - 1.0, dims[1] as f32 - 1.0, dims[2] as f32 - 1.0);
        Self { lo, step, dims }
    }

    pub fn count(&self) -> u32 {
        self.dims.iter().product()
    }

    pub fn position(&self, i: u32) -> Vec3 {
        let [nx, ny, _] = self.dims;
        let c = Vec3::new((i % nx) as f32, (i / nx % ny) as f32, (i / (nx * ny)) as f32);
        self.lo + c * self.step
    }

    /// The camera's near and far planes for a probe's cube.
    pub fn depth_range(&self) -> (f32, f32) {
        let span = (self.step
            * Vec3::new(self.dims[0] as f32 - 1.0, self.dims[1] as f32 - 1.0, self.dims[2] as f32 - 1.0))
        .length();
        (span * 1e-4, span * 4.0)
    }

    /// studio.wgsl `probe_grid`.
    fn uniform(&self) -> GridUniform {
        let [x, y, z] = self.dims.map(|d| d as f32);
        GridUniform {
            lo: self.lo.extend(1.0).into(),
            step: self.step.extend(self.step.min_element() * NORMAL_BIAS).into(),
            dims: [x, y, z, 0.0],
        }
    }
}

/// The CPU twin of studio.wgsl `volume_light`: the probes' light round `n` at `p`, irradiance over pi, and the room's
/// visibility in w, (0, 0, 0, 1) when no probe stands outside the bodies.
pub fn sample(grid: &Grid, probes: &[Probe], p: Vec3, n: Vec3) -> Vec4 {
    let bias = grid.step.min_element() * NORMAL_BIAS;
    let at = (p + n * bias - grid.lo) / grid.step;
    let dims = [grid.dims[0] as i32, grid.dims[1] as i32, grid.dims[2] as i32];
    let base = [0, 1, 2].map(|k| (at[k].floor() as i32).clamp(0, dims[k] - 2));
    let f = Vec3::new(at.x - base[0] as f32, at.y - base[1] as f32, at.z - base[2] as f32).clamp(Vec3::ZERO, Vec3::ONE);
    let (mut sum, mut weights) = (Vec4::ZERO, 0.0);
    for k in 0..8 {
        let o = [k & 1, (k >> 1) & 1, (k >> 2) & 1];
        let c = [base[0] + o[0], base[1] + o[1], base[2] + o[2]];
        let i = (c[0] + dims[0] * (c[1] + dims[1] * c[2])) as usize;
        let probe = &probes[i];
        if !probe.valid {
            continue;
        }
        let tri = (0..3).map(|a| if o[a] == 1 { f[a] } else { 1.0 - f[a] }).product::<f32>();
        let to = grid.lo + Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) * grid.step - p;
        let facing = if to.length() > 1e-6 { (to.normalize().dot(n) + 1.0) * 0.5 } else { 1.0 };
        // A floor on the trilinear weight, so probes outside a body still light a cell whose near corners are inside.
        let w = tri.max(1e-3) * (facing * facing + 0.05);
        let light =
            Vec4::new(irradiance(probe.r, n), irradiance(probe.g, n), irradiance(probe.b, n), irradiance(probe.vis, n));
        sum += light * w;
        weights += w;
    }
    if weights <= 1e-5 {
        return Vec4::W;
    }
    let s = sum / weights;
    Vec4::new(s.x.max(0.0), s.y.max(0.0), s.z.max(0.0), s.w.clamp(0.0, 1.0))
}

/// The CPU twin of studio.wgsl `ambient`: the diffuse light round a surface, pre gain. The room comes through the
/// closer of the occlusion and the probes' visibility, the gather lights the part the occlusion hid and the probes'
/// light fills the part they hide beyond it, so the three shares add up to the whole hemisphere.
pub fn ambient(room: Vec3, ao: f32, screen: Vec3, far: Vec4) -> Vec3 {
    let vis = far.w.clamp(0.0, 1.0);
    let open = ao.min(vis);
    let rest = ((ao - open) / (1.0 - vis).max(1e-3)).clamp(0.0, 1.0);
    room * open + screen + far.truncate() * rest
}

/// The probes a frame bakes so its batch draws about [`FRAME_TRIANGLES`].
pub fn batch(triangles: u64) -> u32 {
    (FRAME_TRIANGLES / (6 * triangles.max(1))).clamp(1, u64::from(MAX_BATCH)) as u32
}

fn arc(h: f32, cos_n: f32, ang_n: f32) -> f32 {
    (cos_n + 2.0 * h * ang_n.sin() - (2.0 * h - ang_n).cos()) / 4.0
}

/// The CPU twin of bounce.wgsl `gather`: the light the surfaces near pixel `px` send it, irradiance over pi, and its
/// visibility, as ao.rs's `visibility` finds it. `at` gives a pixel's world position and normal, None for the
/// background, and `light` what the history holds for a world point, None off its screen.
pub fn gather(
    view: &View,
    px: Vec2,
    frame: u32,
    at: impl Fn(i32, i32) -> Option<(Vec3, Vec3)>,
    light: impl Fn(Vec3) -> Option<Vec3>,
) -> (Vec3, f32) {
    let Some((p, n)) = at(px.x.floor() as i32, px.y.floor() as i32) else { return (Vec3::ZERO, 1.0) };
    let v = if view.ortho { view.axis } else { (view.eye - p).normalize() };
    let to_px = |q: Vec3| {
        let c = view.view_proj * q.extend(1.0);
        (Vec2::new(c.x, c.y) / c.w * Vec2::new(0.5, -0.5) + Vec2::splat(0.5)) * view.size
    };
    let r_px = (to_px(p + view.right * view.radius) - to_px(p)).length().min(view.size.y * super::ao::MAX_RADIUS_SHARE);
    if r_px < 1.0 {
        return (Vec3::ZERO, 1.0);
    }
    let (slices, steps) = (super::ao::SLICES, super::ao::STEPS);
    let turn = (super::ao::noise(px) + frame as f32 * 0.618_034).fract();
    let jitter = (super::ao::noise(Vec2::new(px.y, px.x) + Vec2::splat(17.0)) + frame as f32 * 0.754_877_7).fract();
    let (mut seen, mut open, mut sum) = (0.0, 0.0, Vec3::ZERO);
    for s in 0..slices {
        let phi = (s as f32 + turn) * PI / slices as f32;
        let omega = Vec2::new(phi.cos(), -phi.sin());
        let dir = view.right * phi.cos() + view.up * phi.sin();
        let axis = dir.cross(v).normalize();
        let ortho = v.cross(axis);
        let pn = n - axis * n.dot(axis);
        let pl = pn.length();
        if pl < 1e-4 {
            continue;
        }
        let cos_n = (pn.dot(v) / pl).clamp(-1.0, 1.0);
        let ang_n = ortho.dot(pn).signum() * cos_n.acos();
        let low = [(ang_n + PI / 2.0).cos(), (ang_n - PI / 2.0).cos()];
        let angle = |c: f32, sign: f32| ang_n + (sign * c.clamp(-1.0, 1.0).acos() - ang_n).clamp(-PI / 2.0, PI / 2.0);
        let mut hc = low;
        for k in 0..steps {
            let t = (k as f32 + jitter) / steps as f32;
            let off = omega * (t * t * r_px).max(k as f32 + 1.0);
            for (side, sign) in [(0, 1.0), (1, -1.0)] {
                let q = px + off * sign;
                let Some((q, _)) = at(q.x.floor() as i32, q.y.floor() as i32) else { continue };
                let d = q - p;
                let d = d - axis * d.dot(axis);
                let dist = d.length();
                if dist < 1e-6 {
                    continue;
                }
                let fall = (1.0 - dist * dist / (view.radius * view.radius)).clamp(0.0, 1.0);
                let c = low[side] + (d.dot(v) / dist - low[side]) * fall;
                if c <= hc[side] {
                    continue;
                }
                let w = pl * (arc(angle(hc[side], sign), cos_n, ang_n) - arc(angle(c, sign), cos_n, ang_n));
                sum += light(q).unwrap_or(Vec3::ZERO) * w.max(0.0);
                hc[side] = c;
            }
        }
        seen += pl * (arc(angle(hc[1], -1.0), cos_n, ang_n) + arc(angle(hc[0], 1.0), cos_n, ang_n));
        open += pl * (arc(ang_n - PI / 2.0, cos_n, ang_n) + arc(ang_n + PI / 2.0, cos_n, ang_n));
    }
    if open <= 0.0 {
        return (Vec3::ZERO, 1.0);
    }
    (sum / open, (seen / open).clamp(0.0, 1.0))
}

/// bounce.wgsl's uniform.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GatherUniforms {
    view_proj: [[f32; 4]; 4],
    prev_view_proj: [[f32; 4]; 4],
    eye: [f32; 4],
    /// w: 1 for an orthographic view.
    axis: [f32; 4],
    /// w: the world radius.
    right: [f32; 4],
    /// w: the light's gain.
    up: [f32; 4],
    /// Frame index, slices, steps and the screen radius cap.
    frame: [f32; 4],
    /// x: 1 when the history holds sRGB encoded values.
    params: [f32; 4],
}

/// probes.wgsl's uniform.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ProjectUniforms {
    /// The batch's first probe, the face side and the back face limit.
    info: [f32; 4],
}

/// studio.wgsl `ProbeGrid`, all zero while no volume is shown.
#[repr(C)]
#[derive(Clone, Copy, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GridUniform {
    /// w: 1 when the probes are shown.
    lo: [f32; 4],
    /// w: the normal bias.
    step: [f32; 4],
    dims: [f32; 4],
}

/// What a frame's gather reads.
pub struct Trace<'a> {
    pub view: View,
    pub prev_view_proj: Mat4,
    pub frame: u32,
    pub gain: f32,
    pub decode: bool,
    pub position: &'a wgpu::TextureView,
    pub normal: &'a wgpu::TextureView,
    pub history: &'a wgpu::TextureView,
}

/// Where the studio's module and layouts come from.
pub struct Shared<'a> {
    pub module: &'a wgpu::ShaderModule,
    pub main: &'a wgpu::BindGroupLayout,
    pub body: &'a wgpu::BindGroupLayout,
    pub studio: &'a wgpu::BindGroupLayout,
    pub body_buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
}

struct Bake {
    key: u64,
    grid: Grid,
    next: u32,
}

/// Which scene's volume is shown and which one bakes, batch by batch.
#[derive(Default)]
pub struct Baker {
    shown: Option<u64>,
    baking: Option<Bake>,
}

impl Baker {
    pub fn baking(&self) -> bool {
        self.baking.is_some()
    }

    pub fn shown(&self) -> Option<u64> {
        self.shown
    }

    /// The next batch to bake for the scene `key` with probes on `grid`: the grid, the first probe and how many, of at
    /// most `size`. None when the volume shown is that scene's.
    pub fn next_batch(&mut self, key: u64, grid: Grid, size: u32) -> Option<(Grid, u32, u32)> {
        if self.shown == Some(key) {
            self.baking = None;
            return None;
        }
        if self.baking.as_ref().is_none_or(|b| b.key != key || b.grid != grid) {
            self.baking = Some(Bake { key, grid, next: 0 });
        }
        let b = self.baking.as_mut().expect("just set");
        let n = size.clamp(1, MAX_BATCH).min(grid.count() - b.next);
        let first = b.next;
        b.next += n;
        Some((b.grid, first, n))
    }

    /// The grid of the volume whose last batch is drawn, shown from now on.
    pub fn finish(&mut self) -> Option<Grid> {
        let b = self.baking.take_if(|b| b.next >= b.grid.count())?;
        self.shown = Some(b.key);
        Some(b.grid)
    }

    /// Forgets the volume shown and any bake, true when one was shown.
    pub fn forget(&mut self) -> bool {
        self.baking = None;
        self.shown.take().is_some()
    }
}

/// Holds a bake back until the scene's key has stayed the same for `SETTLE` frames, so a Move, Stretch or section
/// drag does not restart it every frame.
#[derive(Default)]
pub struct Settle {
    key: Option<u64>,
    held: u32,
}

pub const SETTLE: u32 = 3;

impl Settle {
    /// True once `key` has held for `SETTLE` frames before this one.
    pub fn step(&mut self, key: u64) -> bool {
        if self.key == Some(key) {
            self.held = self.held.saturating_add(1);
        } else {
            *self = Self { key: Some(key), held: 0 };
        }
        self.held >= SETTLE
    }

    /// True while a key waits to settle, so the caller draws again.
    pub fn waiting(&self) -> bool {
        self.key.is_some() && self.held < SETTLE
    }
}

pub struct BounceGpu {
    gather: wgpu::RenderPipeline,
    gather_layout: wgpu::BindGroupLayout,
    gather_uniforms: wgpu::Buffer,
    screen: Option<((u32, u32), wgpu::TextureView)>,
    screen_live: AtomicBool,
    capture: wgpu::RenderPipeline,
    project: wgpu::RenderPipeline,
    project_group: wgpu::BindGroup,
    project_uniforms: wgpu::Buffer,
    atlas: wgpu::TextureView,
    atlas_room: wgpu::TextureView,
    atlas_depth: wgpu::TextureView,
    main: wgpu::BindGroupLayout,
    /// Each face's camera in a batch, sized on the first write.
    cameras: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    volumes: [(wgpu::Texture, wgpu::TextureView); 2],
    /// The volume studio.wgsl reads, the other one baking.
    front: Cell<usize>,
    baker: RefCell<Baker>,
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    (w, h): (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn buffer(device: &wgpu::Device, label: &str, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn full_screen(
    device: &wgpu::Device,
    label: &str,
    module: &wgpu::ShaderModule,
    layout: &wgpu::BindGroupLayout,
    fs: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_full"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The grid uniform studio.wgsl reads, zero so no volume shows until one is baked.
pub fn grid_buffer(device: &wgpu::Device) -> wgpu::Buffer {
    buffer(device, "realtime probe grid", std::mem::size_of::<GridUniform>())
}

impl BounceGpu {
    /// None, with a log line, when a pipeline does not build on this device, so the studio draws without bounce
    /// light rather than losing its frames.
    pub fn new(device: &wgpu::Device, shared: Shared<'_>) -> Option<Self> {
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
        let gather_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("realtime bounce"),
            entries: &[uniform_entry(0), texture_entry(1), texture_entry(2), texture_entry(3)],
        });
        let gather_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("realtime bounce"),
            source: wgpu::ShaderSource::Wgsl(concat!(include_str!("bounce.wgsl"), include_str!("hdr.wgsl")).into()),
        });
        let gather = full_screen(device, "realtime bounce", &gather_module, &gather_layout, "fs_gather", SCREEN);
        let project_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("realtime probes"),
            entries: &[uniform_entry(0), texture_entry(1), texture_entry(2)],
        });
        let project_module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("realtime probes"),
            source: wgpu::ShaderSource::Wgsl(concat!(include_str!("probes.wgsl"), include_str!("hdr.wgsl")).into()),
        });
        let project = full_screen(device, "realtime probes", &project_module, &project_layout, "fs_project", PROBES);
        let capture_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("realtime probe capture"),
            bind_group_layouts: &[Some(shared.main), Some(shared.body), Some(shared.studio)],
            immediate_size: 0,
        });
        let capture = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("realtime probe capture"),
            layout: Some(&capture_layout),
            vertex: wgpu::VertexState {
                module: shared.module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: shared.body_buffers,
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: CAPTURE_DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: shared.module,
                entry_point: Some("fs_bounce_capture"),
                compilation_options: wgpu::PipelineCompilationOptions {
                    constants: &[("BOUNCE_CAPTURE", 1.0)],
                    ..Default::default()
                },
                targets: &[
                    Some(wgpu::ColorTargetState { format: CAPTURE, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                    Some(wgpu::ColorTargetState { format: CAPTURE, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                ],
            }),
            multiview_mask: None,
            cache: None,
        });
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let atlas_size = (6 * RES, MAX_BATCH * RES);
        let atlas = texture(device, "realtime probe capture", atlas_size, CAPTURE, drawn);
        let atlas_room = texture(device, "realtime probe room light", atlas_size, CAPTURE, drawn);
        let atlas_depth = texture(device, "realtime probe depth", atlas_size, CAPTURE_DEPTH, drawn);
        let volumes = [0, 1].map(|_| {
            let t = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("realtime probes"),
                size: wgpu::Extent3d { width: MAX_PROBES, height: 4, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: PROBES,
                usage: drawn | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = t.create_view(&Default::default());
            (t, view)
        });
        let project_uniforms = buffer(device, "realtime probes", std::mem::size_of::<ProjectUniforms>());
        let project_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realtime probes"),
            layout: &project_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: project_uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&atlas) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&atlas_room) },
            ],
        });
        let gather_uniforms = buffer(device, "realtime bounce", std::mem::size_of::<GatherUniforms>());
        if let Some(e) = super::ao::popped(internal).or(super::ao::popped(validation)) {
            log::warn!("realtime bounce light is off, its pipelines did not build: {e}");
            return None;
        }
        Some(Self {
            gather,
            gather_layout,
            gather_uniforms,
            screen: None,
            screen_live: AtomicBool::new(false),
            capture,
            project,
            project_group,
            project_uniforms,
            atlas,
            atlas_room,
            atlas_depth,
            main: shared.main.clone(),
            cameras: Vec::new(),
            volumes,
            front: Cell::new(0),
            baker: RefCell::new(Baker::default()),
        })
    }

    /// Sizes the gather's buffer, left as it is for None, and the cube cameras to a group 0 of `main` bytes. True
    /// when a view the studio binds changed.
    pub fn resize(&mut self, device: &wgpu::Device, screen: Option<(u32, u32)>, main: usize) -> bool {
        if self.cameras.first().is_none_or(|(b, _)| b.size() != main as u64) {
            self.cameras = (0..6 * MAX_BATCH)
                .map(|_| {
                    let b = buffer(device, "realtime probe camera", main);
                    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                        label: Some("realtime probe camera"),
                        layout: &self.main,
                        entries: &[wgpu::BindGroupEntry { binding: 0, resource: b.as_entire_binding() }],
                    });
                    (b, group)
                })
                .collect();
        }
        let Some(size) = screen.filter(|s| self.screen.as_ref().is_none_or(|(had, _)| had != s)) else { return false };
        let drawn = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        self.screen = Some((size, texture(device, "realtime bounce", size, SCREEN, drawn)));
        self.screen_live.store(true, Ordering::Relaxed);
        true
    }

    pub fn screen_view(&self) -> Option<&wgpu::TextureView> {
        self.screen.as_ref().map(|(_, v)| v)
    }

    /// The volume studio.wgsl reads, None before one is whole.
    pub fn volume_view(&self) -> Option<&wgpu::TextureView> {
        self.baker.borrow().shown().map(|_| &self.volumes[self.front.get()].1)
    }

    #[cfg(test)]
    pub fn volume_texture(&self) -> Option<&wgpu::Texture> {
        self.baker.borrow().shown().map(|_| &self.volumes[self.front.get()].0)
    }

    /// True while a volume for the scene as it stands still bakes.
    pub fn baking(&self) -> bool {
        self.baker.borrow().baking()
    }

    /// Gathers this frame's bounce into the buffer studio.wgsl reads.
    pub fn trace(&self, device: &wgpu::Device, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, t: &Trace<'_>) {
        let Some((size, target)) = &self.screen else { return };
        let v = &t.view;
        let u = GatherUniforms {
            view_proj: v.view_proj.to_cols_array_2d(),
            prev_view_proj: t.prev_view_proj.to_cols_array_2d(),
            eye: v.eye.extend(0.0).into(),
            axis: v.axis.extend(f32::from(u8::from(v.ortho))).into(),
            right: v.right.extend(v.radius).into(),
            up: v.up.extend(t.gain).into(),
            frame: [
                t.frame as f32,
                super::ao::SLICES as f32,
                super::ao::STEPS as f32,
                size.1 as f32 * super::ao::MAX_RADIUS_SHARE,
            ],
            params: [f32::from(u8::from(t.decode)), 0.0, 0.0, 0.0],
        };
        queue.write_buffer(&self.gather_uniforms, 0, bytemuck::bytes_of(&u));
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("realtime bounce"),
            layout: &self.gather_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.gather_uniforms.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(t.position) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(t.normal) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(t.history) },
            ],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("realtime bounce"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.gather);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
        self.screen_live.store(true, Ordering::Relaxed);
    }

    /// Clears what an earlier frame's gather left, so a frame without one reads none.
    pub fn clear(&self, encoder: &mut wgpu::CommandEncoder) {
        if let Some((_, view)) = self.screen.as_ref().filter(|_| self.screen_live.swap(false, Ordering::Relaxed)) {
            encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("realtime bounce clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
        }
    }

    /// `Baker::next_batch`.
    pub fn next_batch(&self, key: u64, grid: Grid, size: u32) -> Option<(Grid, u32, u32)> {
        self.baker.borrow_mut().next_batch(key, grid, size)
    }

    /// Draws a batch's cube faces, `cameras` holding each face's group 0 bytes probe by probe, `studio` the light
    /// they draw with and `draw` the solid bodies with group 1 bound per draw, then projects them into the baking
    /// volume's columns from `first`.
    #[allow(clippy::too_many_arguments)]
    pub fn capture(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        first: u32,
        cameras: &[Vec<u8>],
        studio: &wgpu::BindGroup,
        draw: impl Fn(&mut wgpu::RenderPass<'_>),
    ) {
        let n = (cameras.len() / 6).min(MAX_BATCH as usize) as u32;
        if n == 0 || self.cameras.len() < cameras.len() {
            return;
        }
        for (bytes, (buffer, _)) in cameras.iter().zip(&self.cameras) {
            if buffer.size() == bytes.len() as u64 {
                queue.write_buffer(buffer, 0, bytes);
            }
        }
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("realtime probe capture"),
                color_attachments: &[&self.atlas, &self.atlas_room].map(|view| {
                    Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })
                }),
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.atlas_depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.capture);
            pass.set_bind_group(2, studio, &[]);
            for slot in 0..n {
                for face in 0..6 {
                    let (x, y) = ((face * RES) as f32, (slot * RES) as f32);
                    pass.set_viewport(x, y, RES as f32, RES as f32, 0.0, 1.0);
                    pass.set_scissor_rect(face * RES, slot * RES, RES, RES);
                    pass.set_bind_group(0, &self.cameras[(slot * 6 + face) as usize].1, &[]);
                    draw(&mut pass);
                }
            }
        }
        let u = ProjectUniforms { info: [first as f32, RES as f32, BACK_LIMIT, 0.0] };
        queue.write_buffer(&self.project_uniforms, 0, bytemuck::bytes_of(&u));
        let back = &self.volumes[1 - self.front.get()].1;
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("realtime probes"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: back,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.project);
        pass.set_bind_group(0, &self.project_group, &[]);
        pass.set_viewport(first as f32, 0.0, n as f32, 4.0, 0.0, 1.0);
        pass.set_scissor_rect(first, 0, n, 4);
        pass.draw(0..3, 0..1);
    }

    /// Swaps the baked volume in once its last batch is drawn, writing where its probes stand into `grid`. True when
    /// it did, so the studio binds it and the still frames start again.
    pub fn finish(&self, queue: &wgpu::Queue, grid: &wgpu::Buffer) -> bool {
        let Some(done) = self.baker.borrow_mut().finish() else { return false };
        queue.write_buffer(grid, 0, bytemuck::bytes_of(&done.uniform()));
        self.front.set(1 - self.front.get());
        true
    }

    /// Forgets the volume shown, so studio.wgsl stops reading it, with `grid` written off.
    pub fn drop_volume(&self, queue: &wgpu::Queue, grid: &wgpu::Buffer) -> bool {
        if !self.baker.borrow_mut().forget() {
            return false;
        }
        queue.write_buffer(grid, 0, bytemuck::bytes_of(&GridUniform::default()));
        true
    }
}
