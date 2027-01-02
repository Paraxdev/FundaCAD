use std::sync::Arc;

#[cfg(test)]
#[path = "renderer_tests.rs"]
mod tests;

use glam::{Mat4, Vec3};
use gpui::{DevicePixels, Size};
use gpui_wgpu::{wgpu, WgpuContext};
use wgpu::util::DeviceExt;

use super::batch::{self, Batches, Mesh};
use super::blur::{Blur, Chain, Panel};
use super::body_buffers::{Piece, Rooms};
use super::camera::Camera;
use super::highlight;
use super::look::{self, Look};
use super::refract::FALLBACK_THICKNESS;
use super::scene::{Body, Scene, Vertex};
use super::wear_map::Eye;

const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    view_proj: [[f32; 4]; 4],
    /// w: clip::depth_bias.
    eye: [f32; 4],
    encode_srgb: [f32; 4],
    /// xyz and w: the points p with xyz.p <= w are drawn. Off when xyz is zero.
    clip: [f32; 4],
    /// xyz: the build direction, w: the overhang threshold in degrees. Off when xyz is zero. Below zero w is the draft
    /// analysis: xyz its pull and -1 - w its smallest angle.
    shade: [f32; 4],
    /// x: the hatch pitch, y: the stripe width, both in device pixels.
    hatch: [f32; 4],
    /// The camera's up in world space, which the matcap frame turns about.
    view_up: [f32; 4],
    /// Look::uniform.
    look: [f32; 4],
    /// The colour of the line list being drawn, linear.
    edge: [f32; 4],
    /// ground::Grid::uniform, then its minor and major line colours, linear.
    grid: [[f32; 4]; 2],
    grid_minor: [f32; 4],
    grid_major: [f32; 4],
    /// The colour of the tangent edges in the line list, linear.
    edge_faint: [f32; 4],
    /// wire::uniform.
    line: [f32; 4],
    /// Look::light, w the still frame the accumulation blends, which turns the soft shadow taps.
    light: [f32; 4],
    /// highlight::HOVER and SELECT, linear, the hover's w: highlight::FACE_OVER_GLOW.
    hover_colour: [f32; 4],
    select_colour: [f32; 4],
    /// rgb: the glow's accent, linear, w: highlight::GLOW_POWER.
    glow: [f32; 4],
    /// xyz: toward the eye, which orthographic shading takes for every pixel, w: 1 when orthographic.
    view_axis: [f32; 4],
    /// Look::print.
    print: [f32; 4],
}

/// shader.wgsl print_on.
fn print_on(u: &Uniforms) -> bool {
    u.print[0] > 0.0 && u.shade[..3] == [0.0; 3]
}

/// What the occlusion prepass reads to write each packed slot's roughness: shader.wgsl worn's switches, the finish,
/// the holdout flag and the material graph. Hover and selection stay out, so they do not restart the occlusion.
fn rough_key(bytes: &[u8], stride: usize, u: &Uniforms) -> [u32; 2] {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    u.shade.map(f32::to_bits).hash(&mut h);
    u.light[2].to_bits().hash(&mut h);
    for slot in bytes.chunks_exact(stride.max(1)) {
        let b: BodyUniforms = bytemuck::pod_read_unaligned(&slot[..std::mem::size_of::<BodyUniforms>()]);
        [b.paint[3], b.finish[1], b.selected[3]].map(f32::to_bits).hash(&mut h);
        b.graph.iter().chain(&b.wear).map(|v| v.to_bits()).for_each(|v| v.hash(&mut h));
    }
    let h = h.finish();
    [h as u32, (h >> 32) as u32]
}

/// What the probes' capture draws with: the light, the look's switches and each packed slot's material, place and
/// holdout flag. The hover, the selection and the glow stay out, so they do not bake the volume again.
fn bounce_key(bytes: &[u8], stride: usize, u: &Uniforms, extra: &[u32]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    extra.hash(&mut h);
    [u.shade, u.clip, u.light, u.print].as_flattened().iter().map(|v| v.to_bits()).for_each(|v| v.hash(&mut h));
    for slot in bytes.chunks_exact(stride.max(1)) {
        let b: BodyUniforms = bytemuck::pod_read_unaligned(&slot[..std::mem::size_of::<BodyUniforms>()]);
        let parts = [
            b.offset,
            b.cap,
            b.paint,
            b.finish,
            b.optics,
            b.scatter,
            b.absorb,
            b.film,
            b.sheen,
            b.gloss,
            b.dye,
            b.lobes,
            [0.0, 0.0, b.selected[2], b.selected[3]],
        ];
        parts.as_flattened().iter().chain(b.place.as_flattened()).for_each(|v| v.to_bits().hash(&mut h));
        b.graph.iter().chain(&b.wear).for_each(|v| v.to_bits().hash(&mut h));
    }
    h.finish()
}

/// The uniforms of a probe's cube face seen from `eye` through `view_proj`.
fn probe_camera(u: &Uniforms, view_proj: Mat4, eye: Vec3) -> Uniforms {
    Uniforms {
        view_proj: view_proj.to_cols_array_2d(),
        eye: [eye.x, eye.y, eye.z, u.eye[3]],
        view_axis: [0.0; 4],
        ..*u
    }
}

/// The uniforms of the camera seen in the floor at height `z`.
fn mirrored(u: &Uniforms, z: f32) -> Uniforms {
    let m = super::reflect::mirror(z);
    let flip = |v: [f32; 4]| [v[0], v[1], -v[2], v[3]];
    let eye = m.transform_point3(Vec3::new(u.eye[0], u.eye[1], u.eye[2]));
    Uniforms {
        view_proj: (Mat4::from_cols_array_2d(&u.view_proj) * m).to_cols_array_2d(),
        eye: [eye.x, eye.y, eye.z, u.eye[3]],
        view_up: flip(u.view_up),
        view_axis: flip(u.view_axis),
        ..*u
    }
}

/// A frame's reflections: the march's view when the history and prepass are there to march, and the catcher floor's
/// height when it mirrors the model, with the mirror's size.
struct Reflections {
    march: Option<super::reflect::View>,
    mirror: Option<(f32, (u32, u32))>,
    gain: f32,
}

/// The camera as the occlusion's search and the bounce gather see it, for a model of `bounds`.
fn ao_view(
    camera: &Camera,
    projection: Mat4,
    view_proj: Mat4,
    device_size: (u32, u32),
    bounds: Option<(Vec3, Vec3)>,
) -> super::ao::View {
    let cam = camera.view().inverse();
    let axis = view_axis(camera, projection);
    let (w, h) = super::ao::buffer_size(device_size);
    super::ao::View {
        view_proj,
        eye: camera.eye(),
        axis: Vec3::new(axis[0], axis[1], axis[2]),
        ortho: axis[3] > 0.5,
        right: cam.x_axis.truncate(),
        up: cam.y_axis.truncate(),
        radius: bounds.map_or(1.0, |(lo, hi)| (hi - lo).length().max(1e-3)) * super::ao::RADIUS,
        size: glam::Vec2::new(w as f32, h as f32),
    }
}

pub(crate) fn view_axis(camera: &Camera, projection: Mat4) -> [f32; 4] {
    camera.view().row(2).truncate().extend(f32::from(projection.w_axis.w == 1.0)).into()
}

/// The cap quad on the plane `clip` over the box `min` to `max`, as its middle and half side.
pub(crate) fn cap_quad(clip: [f32; 4], min: Vec3, max: Vec3) -> [f32; 4] {
    let n = Vec3::new(clip[0], clip[1], clip[2]);
    if n.length_squared() == 0.0 || min.cmpgt(max).any() {
        return [0.0; 4];
    }
    let centre = (min + max) * 0.5;
    let on = centre - n * (n.dot(centre) - clip[3]) / n.length_squared();
    let half = (max - min).length() * 0.525 + 0.5 + (on - centre).length();
    [on.x, on.y, on.z, half]
}

/// Whether the plane `clip` runs through the box `min` to `max` or touches it.
pub(crate) fn straddles(clip: [f32; 4], min: Vec3, max: Vec3) -> bool {
    let n = Vec3::new(clip[0], clip[1], clip[2]);
    if n.length_squared() == 0.0 || min.cmpgt(max).any() {
        return false;
    }
    let reach = n.abs().dot((max - min) * 0.5);
    (n.dot((min + max) * 0.5) - clip[3]).abs() <= reach + 1e-4 * n.length() * clip[3].abs().max(1.0)
}

/// A body's box widened by the stretch that moves some of its vertices by `offset`.
pub(crate) fn stretched(bounds: (Vec3, Vec3), offset: Vec3) -> (Vec3, Vec3) {
    (bounds.0.min(bounds.0 + offset), bounds.1.max(bounds.1 + offset))
}

/// A body's box once `m` carries it.
pub(crate) fn placed(bounds: (Vec3, Vec3), m: Mat4) -> (Vec3, Vec3) {
    let (lo, hi) = bounds;
    if lo.cmpgt(hi).any() {
        return bounds;
    }
    let corners =
        (0..8).map(|i| m.transform_point3(Vec3::select(glam::BVec3::new(i & 1 != 0, i & 2 != 0, i & 4 != 0), hi, lo)));
    corners.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(p), b.max(p)))
}

/// The cap of one body, off when the plane misses it.
pub(crate) fn body_cap(clip: Option<[f32; 4]>, bounds: (Vec3, Vec3)) -> [f32; 4] {
    match clip {
        Some(clip) if straddles(clip, bounds.0, bounds.1) => cap_quad(clip, bounds.0, bounds.1),
        _ => [0.0; 4],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Draw {
    Shaded,
    GlassTint,
    GlassLight,
}

/// Which part of the frame a pass records: all of it, or, around the copy refracting glass reads, the solid bodies
/// and what lies under them, then the glass and everything after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stage {
    All,
    Solid,
    Glass,
}

/// Which layers a pass records: all of them, the scene the Realtime history blends, or the overlays drawn over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    All,
    Scene,
    Overlays,
}

impl Stage {
    fn name(self) -> &'static str {
        match self {
            Stage::All => "scene",
            Stage::Solid => "solids",
            Stage::Glass => "glass",
        }
    }

    /// The glass's light pass is folded into the refracting one.
    pub(crate) fn draws(self, draw: Draw) -> bool {
        match self {
            Stage::All => true,
            Stage::Solid => draw == Draw::Shaded,
            Stage::Glass => draw == Draw::GlassTint,
        }
    }
}

/// The bodies in `order` with `solid` faces, then each with see through faces in `behind_first` with its tint pass
/// before its light pass.
pub(crate) fn draw_list(
    order: &[usize],
    behind_first: &[usize],
    solid: impl Fn(usize) -> bool,
    clear: impl Fn(usize) -> bool,
) -> Vec<(usize, Draw)> {
    let opaque = order.iter().filter(|&&i| solid(i)).map(|&i| (i, Draw::Shaded));
    let glass = behind_first.iter().filter(|&&i| clear(i)).flat_map(|&i| [(i, Draw::GlassTint), (i, Draw::GlassLight)]);
    opaque.chain(glass).collect()
}

/// How long the studio's pipelines wait for the tracer to have its device.
const HOLD_LIMIT: std::time::Duration = std::time::Duration::from_secs(10);

/// Whether the plain look is all there is on `device`. Note: OpenGL drivers on Windows take up to 40 s for a single
/// studio pipeline on each start, and the window stands still meanwhile.
pub fn studio_off(device: &wgpu::Device) -> bool {
    cfg!(windows) && device.adapter_info().backend == wgpu::Backend::Gl
}

/// Turns the solid bodies round. The studio's test lets an equal depth through, so of two faces in one place the body
/// drawn last shows, which stays the one that comes first in the order.
fn last_wins(list: &mut [(usize, Draw)]) {
    let solid = list.iter().take_while(|(_, d)| *d == Draw::Shaded).count();
    list[..solid].reverse();
}

/// three.js's transparent list order: the body whose box middle lies deepest in the view first, its z after the
/// projection, as each x-ray body is its own transparent object there.
pub(crate) fn back_to_front(view_proj: Mat4, boxes: &[(Vec3, Vec3)]) -> Vec<usize> {
    let z: Vec<f32> = boxes.iter().map(|(lo, hi)| view_proj.project_point3((*lo + *hi) * 0.5).z).collect();
    let mut order: Vec<usize> = (0..boxes.len()).collect();
    order.sort_by(|a, b| z[*b].total_cmp(&z[*a]));
    order
}

/// FundaCAD 1's hatch, a 9 px pitch and 2 px stripes at the given scale.
pub(crate) fn hatch(scale: f32) -> [f32; 4] {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    [9.0 * scale, 2.0 * scale, 0.0, 0.0]
}

/// The module of the pipelines that light the bodies without a room.
pub(crate) fn viewport_source() -> String {
    [include_str!("shader.wgsl"), fundacad_tracer::PRINT_WGSL, include_str!("srgb.wgsl")].join("\n")
}

#[cfg(test)]
pub(crate) fn studio_source() -> String {
    studio_source_with(super::area_lights::shader_on())
}

/// The studio pipelines' module: the shared declarations, the studio passes and the material graph interpreter.
pub(crate) fn studio_source_with(area_lights: bool) -> String {
    let area = if area_lights { include_str!("area_lights.wgsl") } else { include_str!("area_lights_off.wgsl") };
    let walk = include_str!("glass_walk.wgsl");
    let parts = [
        include_str!("shader.wgsl"),
        fundacad_tracer::PRINT_WGSL,
        include_str!("studio.wgsl"),
        include_str!("wear_map.wgsl"),
        walk,
        area,
        include_str!("hdr.wgsl"),
        include_str!("srgb.wgsl"),
        fundacad_tracer::GRAPH_WGSL,
        fundacad_tracer::FILM_WGSL,
        fundacad_tracer::LOBES_WGSL,
    ];
    parts.join("\n")
}

/// The rows of graph programs a frame may hold in a uniform buffer, all that WebGL2's limits let one bind.
const UNIFORM_ROWS: usize = 1024;

/// False on OpenGL 3.3 and GLES 3.0 devices, which gpui opens with WebGL2's limits.
fn has_storage(device: &wgpu::Device) -> bool {
    device.limits().max_storage_buffers_per_shader_stage > 0
}

/// [`studio_source_with`] reading the graph programs as [`body_layout`] binds them on `device`.
pub(super) fn studio_source_on(device: &wgpu::Device, area_lights: bool) -> String {
    let source = studio_source_with(area_lights);
    if has_storage(device) {
        return source;
    }
    let rows = format!("var<uniform> graph_rows: array<vec4<f32>, {UNIFORM_ROWS}>;");
    source.replace("var<storage, read> graph_rows: array<vec4<f32>>;", &rows)
}

/// What `place` puts into `rows`, or no graph when that would be more than `most` of them.
fn placed_within(
    rows: &mut Vec<[f32; 4]>,
    most: usize,
    place: impl FnOnce(&mut Vec<[f32; 4]>) -> [f32; 4],
) -> [f32; 4] {
    let first = rows.len();
    let graph = place(rows);
    if rows.len() <= most {
        return graph;
    }
    rows.truncate(first);
    [0.0; 4]
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct BodyUniforms {
    /// xyz: how far the masked vertices move, w: the body's index, for its analysis hue.
    offset: [f32; 4],
    /// x: the hovered face, -1 for none or -2 for the whole body, y: 1 when that face can be pushed, z and w: the same
    /// for the face it fades out of.
    hover: [i32; 4],
    /// x: how far the hover has faded in, y: how much is left of the one fading out, z: how far the selection has
    /// gone from what was selected before to what is now.
    fade: [f32; 4],
    /// xyz: the middle of this body's section cap on the plane, w: half its side. Off when w is zero.
    cap: [f32; 4],
    /// x and y: whether the whole body was selected before and is now, 1 or 0.
    selected: [f32; 4],
    /// x and y: the glow's fill and rim, faded by the body's screen coverage. No glow when both are zero. z: 1 when
    /// the mesh is closed, [`super::scene::closed`], and its glass is no sheet.
    glow: [f32; 4],
    /// The body's material, [`super::material::gpu`].
    paint: [f32; 4],
    finish: [f32; 4],
    optics: [f32; 4],
    scatter: [f32; 4],
    absorb: [f32; 4],
    film: [f32; 4],
    sheen: [f32; 4],
    gloss: [f32; 4],
    dye: [f32; 4],
    lobes: [f32; 4],
    /// The rows of the affine that carries the body during a Move drag, identity otherwise.
    place: [[f32; 4]; 3],
    /// The material graph's steps and first row in the shared rows, see [`super::shader_program::Program::place`].
    graph: [f32; 4],
    /// x: where the body's edges start in [`super::edge_rows`], y and z: how far the program looks for outer and inner
    /// ones, 0 without them, w: [`super::wear_map::number`].
    wear: [f32; 4],
    /// x: the body's lowest point along the draft pull, y: 1 for a prop, which the Printed look leaves smooth.
    draft: [f32; 4],
}

fn pack_body_uniform(bytes: &mut [u8], stride: usize, index: usize, uniform: &BodyUniforms) {
    let at = stride * index;
    let body = bytemuck::bytes_of(uniform);
    bytes[at..at + body.len()].copy_from_slice(body);
}

/// What one frame shows beyond the scene.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    /// What stands beside the scene in a picture. The lists by scene index below go on with them after its bodies.
    pub props: super::props::Shown,
    /// What is drawn in place of the scene's bodies.
    pub reliefs: super::relief::Shown,
    /// How far the scene's bodies are from each other, for the graphs that ask.
    pub nears: super::near::Shown,
    /// The hovered face and the one it left, by body, face, whether it can be pushed and how strongly it shows.
    pub hover: [Option<(usize, u32, bool, f32)>; 2],
    /// The body whose masked vertices move, and by how much.
    pub stretch: Option<(usize, Vec3)>,
    /// The bodies a Move drag carries, by scene index, and the matrix that carries them.
    pub moved: Option<(Vec<bool>, Mat4)>,
    /// How far each body stands from its place while the parts are shown apart, by scene index.
    pub apart: Arc<Vec<Vec3>>,
    /// Bumped whenever the mask changes.
    pub mask_revision: u64,
    /// Bumped whenever what is selected changes.
    pub selection_revision: u64,
    pub selection_fade: f32,
    pub clip: Option<[f32; 4]>,
    /// How strongly the half `clip` takes away still shows, 0 for not at all.
    pub ghost: f32,
    /// Draws what `clip` cuts through and nothing else of the bodies.
    pub caps_only: bool,
    /// Lines around each body's cut face.
    pub cut_outlines: bool,
    pub shade: Option<[f32; 4]>,
    /// The lowest point of each body along the draft pull, by scene index.
    pub draft_lows: std::sync::Arc<Vec<f32>>,
    pub datums: Vec<DatumVertex>,
    /// How many of the first datum vertices are plane squares.
    pub datum_planes: usize,
    pub datums_on_top: bool,
    pub look: Look,
    /// The idle edge outlines.
    pub edges: bool,
    /// A tool is asking for edges, so they draw wider and in the pickable colour.
    pub edges_pickable: bool,
    /// The edges draw one device pixel wide, the low power tiers' lines.
    /// 0 full width edges to 1 thin ones.
    pub thin_edges: f32,
    /// Drawn at one sample per pixel, Potato's frame without MSAA.
    pub aliased: bool,
    pub grid: Option<super::ground::Grid>,
    /// The open sketch's grid, added onto what is under it and tested against the model's depth.
    pub sketch_grid: Vec<DatumVertex>,
    /// The origin triad's ghost, drawn over the model, and its solid part, tested against it.
    pub triad: [Vec<DatumVertex>; 2],
    /// The shown sketches' fills and curves, tested against the model's depth unless `sketches_on_top`.
    pub sketches: Vec<DatumVertex>,
    pub sketches_on_top: bool,
    pub ref_images: Vec<super::refimages::gpu::RefQuad>,
    pub stress: Option<super::stress_overlay::StressDraw>,
    /// The body glow's accent, sRGB.
    pub accent: u32,
    /// The color of what is picked, sRGB, None for `highlight::SELECT` and the accent's glow.
    pub select: Option<u32>,
    /// Each body's material rows by scene index, [`super::material::gpu`].
    pub materials: Vec<super::material::Rows>,
    /// Per body, the faces that wear a material of their own and its rows, over the body's.
    pub face_materials: Vec<Vec<(u32, super::material::Rows)>>,
    /// Each body's material graph program by scene index, then per dressed face as `face_materials` lists them.
    pub graphs: Vec<super::shader_program::Program>,
    /// Each body's own number for its graphs, see `fundacad_tracer::body_number`.
    pub body_numbers: Vec<f32>,
    pub face_graphs: Vec<Vec<super::shader_program::Program>>,
    /// Each body's render flags by scene index, as the Realtime look draws them.
    pub flags: Vec<super::lights::Flags>,
    /// The scene's lights, which the Realtime look adds to its studio light.
    pub lights: Vec<super::lights::Light>,
}

impl Overlay {
    /// What a rendered picture shows: the scene alone, none of the editing overlays over it, the edges if asked.
    pub fn for_render(&self, edges: bool, references: bool) -> Overlay {
        Overlay {
            hover: Default::default(),
            stretch: None,
            moved: None,
            ghost: 0.0,
            datums: Vec::new(),
            datum_planes: 0,
            edges,
            edges_pickable: false,
            grid: None,
            sketch_grid: Vec::new(),
            triad: Default::default(),
            sketches: Vec::new(),
            ref_images: if references { self.ref_images.clone() } else { Vec::new() },
            ..self.clone()
        }
    }

    fn apart(&self, i: usize) -> Vec3 {
        self.apart.get(i).copied().unwrap_or_default()
    }

    /// What carries body `i` from where the model has it to where it is drawn.
    fn carry(&self, i: usize) -> Option<Mat4> {
        let moved = self.moved.as_ref().filter(|(m, _)| m.get(i) == Some(&true)).map(|(_, m)| *m);
        let apart = self.apart(i);
        match apart == Vec3::ZERO {
            true => moved,
            false => Some(Mat4::from_translation(apart) * moved.unwrap_or(Mat4::IDENTITY)),
        }
    }

    /// The material rows drawn with `slot` of body `i`, its own slot or one of its dressed faces'.
    fn row(&self, i: usize, slot: usize, slots: &[(u32, usize)]) -> Option<&super::material::Rows> {
        if slot == i {
            return self.materials.get(i);
        }
        let at = slots.iter().position(|(_, s)| *s == slot)?;
        self.face_materials.get(i)?.get(at).map(|(_, rows)| rows)
    }

    /// Whether body `i` is left out of the main pass, as the Realtime look has it when not visible to the camera.
    fn unseen(&self, i: usize) -> bool {
        self.flags.get(i).is_some_and(|f| !f.camera)
    }
}

/// One key for what the shadow bakes draw, from each caster range's body, first index, length, glass and place.
pub(crate) fn caster_key(ranges: impl IntoIterator<Item = (usize, u32, u32, bool, [u32; 3])>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    ranges.into_iter().for_each(|r| r.hash(&mut h));
    h.finish()
}

/// A corner of a datum triangle, in world space with a linear colour.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct DatumVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
}

/// The overlays over the trace sit this far after the main texture index, past the trace's two frames.
pub const OVER_TRACE: u32 = 3;

pub(crate) const UPLOAD_BUDGET: std::time::Duration = std::time::Duration::from_millis(8);

/// Whether a frame that uploaded `uploaded` bodies in `spent` takes one more; the first always goes, however big.
pub(crate) fn upload_more(uploaded: usize, spent: std::time::Duration, budget: std::time::Duration) -> bool {
    uploaded == 0 || spent < budget
}

/// Rewrites body `i`'s per vertex selection, skipped while it stays all zeros: rewriting all 7.1M vertices of a large
/// import on every rebuild cost tens of ms a frame.
fn write_selected(
    queue: &wgpu::Queue,
    selection: &super::motion::selection::Blend,
    i: usize,
    gpu: &mut GpuBody,
    body: &super::scene::SceneBody,
) {
    gpu.whole = selection.whole(i);
    let touched = selection.touches(i);
    if !touched && !gpu.lit {
        return;
    }
    let mut pairs: Vec<[f32; 2]> =
        if touched { body.vertices.iter().map(|v| selection.pair(i, v.face)).collect() } else { Vec::new() };
    pairs.resize(gpu.vertex_count, [0.0; 2]);
    queue.write_buffer(&gpu.selected.buffer, gpu.selected.at, bytemuck::cast_slice(&pairs));
    gpu.lit = touched;
}

/// What one frame's draws read, made once and recorded into each pass.
struct Prepared {
    datums: Option<wgpu::Buffer>,
    sketch_grid: Option<wgpu::Buffer>,
    triad: [Option<wgpu::Buffer>; 2],
    sketches: Option<wgpu::Buffer>,
    pictures: Option<super::refimages::gpu::Prepared>,
    stress: bool,
    grid_first: bool,
    planes_first: bool,
    planes: u32,
    /// The bodies as the solid faces are drawn, and as the see through ones are, the farthest first.
    order: Vec<usize>,
    behind_first: Vec<usize>,
    capped: Vec<bool>,
    /// By body, the lines around its cut face.
    cut_lines: Vec<(usize, super::cut_lines::Drawn)>,
    glowing: Vec<bool>,
    /// Per body, its draws by uniform slot and whether that slot's material is see through.
    draws: Vec<Vec<(usize, std::ops::Range<u32>, bool)>>,
    /// The solid draws that wear, by body and uniform slot, and the body's box as it stands.
    wearing: Vec<(usize, usize, (Vec3, Vec3))>,
    /// The camera and the frame's size in device pixels.
    view: (Mat4, (u32, u32)),
}

/// Stands for every face of the body in a hover's face slot.
pub const WHOLE: u32 = u32::MAX;

/// A selected body by scene index, with the faces of it selected, None for the whole body.
pub type Selected = (usize, Option<Vec<u32>>);

struct Targets {
    size: Size<DevicePixels>,
    samples: u32,
    /// None at one sample, which draws straight into `resolve`.
    msaa: Option<wgpu::TextureView>,
    depth: wgpu::TextureView,
    resolve: wgpu::TextureView,
    blur: Chain,
    /// The Realtime frames blended while the view holds still, made when first drawn.
    history: Option<wgpu::TextureView>,
    /// The view the history was last blended from, which reflections read it through.
    history_view: std::cell::Cell<Option<Mat4>>,
}

struct GpuBody {
    source: Arc<Body>,
    /// The engine's body and its box, `source` and `bounds` unless a Displacement moved it.
    origin: Arc<Body>,
    own: (Vec3, Vec3),
    vertices: Piece,
    mask: Piece,
    /// Per vertex, how selected it showed when the fade began and how selected it is now.
    selected: Piece,
    /// What `selected` holds as now.
    whole: [f32; 2],
    /// Whether `selected` holds anything but zeros.
    lit: bool,
    bounds: (Vec3, Vec3),
    vertex_count: usize,
    indices: Piece,
    index_count: u32,
    /// The index ranges each face's triangles fill, in index order.
    runs: Vec<(u32, std::ops::Range<u32>)>,
    /// The body's edges as wire::Segment instances.
    edges: Piece,
    edge_count: u32,
    closed: bool,
    /// The mesh's mean thickness, what refracting glass falls back to without its back face.
    thickness: f32,
}

/// What the last frame was drawn from, to skip frames where nothing changed.
#[derive(PartialEq)]
struct Drawn {
    camera: Camera,
    size: Size<DevicePixels>,
    scene_revision: u64,
    uploaded: usize,
    overlay: Overlay,
    background: [u8; 3],
    frost: Vec<Panel>,
    scale: f32,
    tangent: look::Tangent,
    traced: bool,
}

/// Whether `next` differs from `last` only in what the temporal filter follows, the camera and a Move drag, or in the
/// overlays drawn over the history. The grid counts as scene where it draws into the history.
fn moved_only(last: &mut Drawn, next: &mut Drawn, grid_in_scene: bool) -> bool {
    // Each side's followed fields are taken out, both left at their defaults for the compare, then put back.
    #[derive(Default)]
    struct Taken {
        camera: Camera,
        moved: Option<(Vec<bool>, Mat4)>,
        datums: Vec<DatumVertex>,
        datum_planes: usize,
        datums_on_top: bool,
        edges: bool,
        edges_pickable: bool,
        thin_edges: f32,
        grid: Option<super::ground::Grid>,
        sketch_grid: Vec<DatumVertex>,
        triad: [Vec<DatumVertex>; 2],
        sketches: Vec<DatumVertex>,
        sketches_on_top: bool,
        ref_images: Vec<super::refimages::gpu::RefQuad>,
        stress: Option<super::stress_overlay::StressDraw>,
    }
    fn swap(d: &mut Drawn, t: &mut Taken, grid: bool) {
        std::mem::swap(&mut d.camera, &mut t.camera);
        let o = &mut d.overlay;
        std::mem::swap(&mut o.moved, &mut t.moved);
        std::mem::swap(&mut o.datums, &mut t.datums);
        std::mem::swap(&mut o.datum_planes, &mut t.datum_planes);
        std::mem::swap(&mut o.datums_on_top, &mut t.datums_on_top);
        std::mem::swap(&mut o.edges, &mut t.edges);
        std::mem::swap(&mut o.edges_pickable, &mut t.edges_pickable);
        std::mem::swap(&mut o.thin_edges, &mut t.thin_edges);
        if grid {
            std::mem::swap(&mut o.grid, &mut t.grid);
        }
        std::mem::swap(&mut o.sketch_grid, &mut t.sketch_grid);
        std::mem::swap(&mut o.triad, &mut t.triad);
        std::mem::swap(&mut o.sketches, &mut t.sketches);
        std::mem::swap(&mut o.sketches_on_top, &mut t.sketches_on_top);
        std::mem::swap(&mut o.ref_images, &mut t.ref_images);
        std::mem::swap(&mut o.stress, &mut t.stress);
    }
    let (mut a, mut b) = (Taken::default(), Taken::default());
    swap(last, &mut a, !grid_in_scene);
    swap(next, &mut b, !grid_in_scene);
    let same = last == next;
    swap(last, &mut a, !grid_in_scene);
    swap(next, &mut b, !grid_in_scene);
    same
}

/// The main pass's pipelines for one sample count.
struct Pipelines {
    body: wgpu::RenderPipeline,
    /// The bodies blended over what is behind them with no depth written, for x-ray and wireframe.
    see_through: wgpu::RenderPipeline,
    glow: wgpu::RenderPipeline,
    /// Bodies filling depth, pushed back, and tinting their highlighted faces, for the overlays over the trace.
    mark: wgpu::RenderPipeline,
    /// The solid bodies and section caps with no colour target, for the plain depth the overlays over the history read.
    depth: [wgpu::RenderPipeline; 3],
    line: wgpu::RenderPipeline,
    grid: wgpu::RenderPipeline,
    count: wgpu::RenderPipeline,
    cap: wgpu::RenderPipeline,
    ghost: wgpu::RenderPipeline,
    /// Datums tested against the model's depth, and over it.
    datums: [wgpu::RenderPipeline; 2],
    sketch: wgpu::RenderPipeline,
    /// Datum triangles added onto the colour under them, tested against the model's depth.
    additive: wgpu::RenderPipeline,
    ref_images: wgpu::RenderPipeline,
    stress: super::stress_overlay::gpu::StressPipes,
}

impl Pipelines {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        body_layout: &wgpu::BindGroupLayout,
        ref_images: &super::refimages::gpu::RefGpu,
        stress: &super::stress_overlay::gpu::StressGpu,
        format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("viewport"),
            source: wgpu::ShaderSource::Wgsl(viewport_source().into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("viewport"),
            bind_group_layouts: &[Some(layout), Some(body_layout)],
            immediate_size: 0,
        });
        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &Vertex::ATTRIBUTES,
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: 4,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![3 => Float32],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: 8,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![4 => Float32x2],
            }),
        ];
        let make = |label, vs, fs, buffers: &[Option<wgpu::VertexBufferLayout>], depth, write_mask, blend| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(depth),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format, blend, write_mask })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let depth = |write, compare, stencil| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil,
            bias: Default::default(),
        };
        let parity = |compare, op| {
            let face = wgpu::StencilFaceState {
                compare,
                fail_op: wgpu::StencilOperation::Keep,
                depth_fail_op: op,
                pass_op: op,
            };
            wgpu::StencilState { front: face, back: face, read_mask: 1, write_mask: 1 }
        };
        let pipeline = make(
            "viewport",
            "vs",
            "fs",
            &buffers,
            depth(true, wgpu::CompareFunction::Less, Default::default()),
            wgpu::ColorWrites::ALL,
            None,
        );
        let see_through_pipeline = make(
            "viewport see through",
            "vs",
            "fs",
            &buffers,
            depth(false, wgpu::CompareFunction::Less, Default::default()),
            wgpu::ColorWrites::ALL,
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );
        let glow_pipeline = make(
            "viewport glow",
            "vs",
            "fs_glow",
            &buffers,
            depth(false, wgpu::CompareFunction::LessEqual, Default::default()),
            wgpu::ColorWrites::ALL,
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );
        let mark_pipeline = make(
            "viewport mark",
            "vs",
            "fs_mark",
            &buffers,
            wgpu::DepthStencilState {
                bias: wgpu::DepthBiasState { constant: 1, slope_scale: 1.0, clamp: 0.0 },
                ..depth(true, wgpu::CompareFunction::Less, Default::default())
            },
            wgpu::ColorWrites::ALL,
            Some(wgpu::BlendState::ALPHA_BLENDING),
        );
        // Each clipped triangle over a sample flips its low bit, so the bit ends set where the plane runs inside the
        // body, however many shells it has.
        let count_pipeline = make(
            "viewport section count",
            "vs",
            "fs_count",
            &buffers,
            depth(
                false,
                wgpu::CompareFunction::Always,
                parity(wgpu::CompareFunction::Always, wgpu::StencilOperation::Invert),
            ),
            wgpu::ColorWrites::empty(),
            None,
        );
        // The cap clears the bit it reads, so the next body counts from zero.
        let cap_pipeline = make(
            "viewport section cap",
            "vs_cap",
            "fs_cap",
            &[],
            depth(
                true,
                wgpu::CompareFunction::Less,
                parity(wgpu::CompareFunction::Equal, wgpu::StencilOperation::Zero),
            ),
            wgpu::ColorWrites::ALL,
            None,
        );
        let ghosted = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Constant,
            dst_factor: wgpu::BlendFactor::OneMinusConstant,
            operation: wgpu::BlendOperation::Add,
        };
        let ghost_pipeline = make(
            "viewport section ghost",
            "vs",
            "fs_ghost",
            &buffers,
            depth(false, wgpu::CompareFunction::Less, Default::default()),
            wgpu::ColorWrites::ALL,
            Some(wgpu::BlendState { color: ghosted, alpha: ghosted }),
        );
        let bare = |label, vs, fs: Option<&str>, buffers: &[Option<wgpu::VertexBufferLayout>], depth| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(depth),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: fs.map(|fs| wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let depth_pipelines = [
            bare(
                "viewport depth",
                "vs",
                Some("fs_depth"),
                &buffers,
                depth(true, wgpu::CompareFunction::Less, Default::default()),
            ),
            bare(
                "viewport depth section count",
                "vs",
                Some("fs_count"),
                &buffers,
                depth(
                    false,
                    wgpu::CompareFunction::Always,
                    parity(wgpu::CompareFunction::Always, wgpu::StencilOperation::Invert),
                ),
            ),
            bare(
                "viewport depth section cap",
                "vs_cap",
                None,
                &[],
                depth(
                    true,
                    wgpu::CompareFunction::Less,
                    parity(wgpu::CompareFunction::Equal, wgpu::StencilOperation::Zero),
                ),
            ),
        ];
        let datum_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("viewport datums"),
            bind_group_layouts: &[Some(layout)],
            immediate_size: 0,
        });
        let datum_pipeline = |compare, blend, bias| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("viewport datums"),
                layout: Some(&datum_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_datum"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<DatumVertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4],
                    })],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: Some(wgpu::DepthStencilState { bias, ..depth(false, compare, Default::default()) }),
                multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_datum"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let datum_pipelines = [wgpu::CompareFunction::Less, wgpu::CompareFunction::Always]
            .map(|compare| datum_pipeline(compare, wgpu::BlendState::ALPHA_BLENDING, Default::default()));
        // FC1's FILL_OFFSET, polygonOffset factor and units -2, so a sketch lying on a face shows on it.
        let sketch_pipeline = datum_pipeline(
            wgpu::CompareFunction::LessEqual,
            wgpu::BlendState::ALPHA_BLENDING,
            wgpu::DepthBiasState { constant: -2, slope_scale: -2.0, clamp: 0.0 },
        );
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let additive_pipeline = datum_pipeline(
            wgpu::CompareFunction::Less,
            wgpu::BlendState { color: add, alpha: add },
            Default::default(),
        );
        let line_pipeline = super::wire::pipeline(
            device,
            &pipeline_layout,
            &shader,
            format,
            depth(false, wgpu::CompareFunction::LessEqual, Default::default()),
            samples,
        );
        let grid_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("viewport grid"),
            layout: Some(&datum_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_grid"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth(false, wgpu::CompareFunction::LessEqual, Default::default())),
            multisample: wgpu::MultisampleState { count: samples, ..Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_grid"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            body: pipeline,
            see_through: see_through_pipeline,
            glow: glow_pipeline,
            mark: mark_pipeline,
            depth: depth_pipelines,
            line: line_pipeline,
            grid: grid_pipeline,
            count: count_pipeline,
            cap: cap_pipeline,
            ghost: ghost_pipeline,
            datums: datum_pipelines,
            sketch: sketch_pipeline,
            additive: additive_pipeline,
            ref_images: ref_images.pipeline(device, layout, format, DEPTH, samples),
            stress: stress.pipes(device, layout, format, DEPTH, samples),
        }
    }
}

/// Draws the scene into a texture on GPUI's device, which GPUI then composites like any element.
pub struct Renderer {
    device: Arc<wgpu::Device>,
    queue: Arc<wgpu::Queue>,
    format: wgpu::TextureFormat,
    /// The pipelines at `SAMPLES`, and at one sample once a frame drew without MSAA.
    full: Pipelines,
    single: Option<Pipelines>,
    /// The sample count of the frame being drawn.
    samples: u32,
    ref_images: super::refimages::gpu::RefGpu,
    stress: super::stress_overlay::gpu::StressGpu,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    body_layout: wgpu::BindGroupLayout,
    body_stride: u64,
    body_uniforms: Option<(wgpu::Buffer, wgpu::BindGroup, usize)>,
    /// The programs of every body's material graph, one after the other.
    graph_rows: wgpu::Buffer,
    body_uniform_bytes: Vec<u8>,
    pub(super) edge_rows: super::edge_rows::EdgeRows,
    bodies: Vec<GpuBody>,
    #[cfg(test)]
    body_time: std::time::Duration,
    batches: Batches,
    rooms: Rooms,
    scene_revision: u64,
    /// How many of `bodies` at most are the model's, the props come after them.
    model_bodies: usize,
    reliefs: super::relief::Shown,
    relief_revision: u64,
    /// Uploaded bodies the scene no longer leads with while a budgeted upload is part way.
    spare: Vec<GpuBody>,
    /// The scene holds bodies the budget left for a later frame.
    behind: bool,
    /// The time, bodies and bytes this scene's upload took so far, across the frames a budgeted upload spans.
    upload_tally: (std::time::Duration, usize, usize),
    /// Indices uploaded since the last selection write.
    fresh: Vec<usize>,
    masked: Option<(usize, u64)>,
    selected_revision: u64,
    /// Set by a rebuild, the new buffers need the selection written again.
    selected_stale: bool,
    selection: super::motion::selection::Blend,
    targets: Option<Targets>,
    texture_generation: u64,
    drawn: Option<Drawn>,
    context_generation: u64,
    texture_index: u32,
    background: [u8; 3],
    blur: Blur,
    frost: Vec<Panel>,
    scale: f32,
    traced: bool,
    over_trace: Option<super::over_trace::OverTrace>,
    layout: wgpu::BindGroupLayout,
    pub(super) studio: Option<super::shadow::StudioGpu>,
    emitters: Boxes,
    cut_lines: super::cut_lines::CutLines,
    env_pending: bool,
    env_backdrop: Option<super::env_backdrop::EnvBackdrop>,
    bloom: Option<super::bloom::BloomGpu>,
    /// Drawing a picture, which has no later frames to converge over.
    still: bool,
    /// The adapter draws and blends Rgba16Float.
    float_targets: bool,
    accum: Option<super::jitter::AccumGpu>,
    jitter: super::jitter::Counter,
    /// Counts the studio's light changes, which the probes' bake key holds.
    bounce_epoch: u64,
    bounce_settle: super::bounce::Settle,
    taa: super::taa::State,
    building:
        Option<(std::sync::mpsc::Receiver<(super::shadow::StudioGpu, super::taa::State)>, Option<super::turns::Turns>)>,
    /// The frame drawn last is a stand-in until the studio is built.
    waiting: bool,
    studio_off: bool,
}

/// The bindings of one body, group 1 of the plain and the studio pipelines.
pub(super) fn body_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let rows = match has_storage(device) {
        true => wgpu::BufferBindingType::Storage { read_only: true },
        false => wgpu::BufferBindingType::Uniform,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("viewport body"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: None,
                },
                count: None,
            },
            super::edge_rows::EdgeRows::entry(),
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: rows, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
        ],
    })
}

impl Renderer {
    pub fn new(context: &WgpuContext, context_generation: u64, texture_index: u32) -> Self {
        let gpu = (context.device.clone(), context.queue.clone());
        let float = super::shadow::float_targets(&context.adapter);
        super::panorama::set_card_side(context.device.limits().max_texture_dimension_2d);
        Self::on(gpu, float, context.color_texture_format(), context_generation, texture_index)
    }

    /// A renderer on a bare device, `float` being [`super::shadow::float_targets`] of its adapter.
    pub(crate) fn on(
        (device, queue): (Arc<wgpu::Device>, Arc<wgpu::Queue>),
        float: bool,
        format: wgpu::TextureFormat,
        context_generation: u64,
        texture_index: u32,
    ) -> Self {
        let studio_off = studio_off(&device);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("viewport uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniform_entry = |dynamic: bool| wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: dynamic,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("viewport"),
            entries: &[uniform_entry(false)],
        });
        let body_layout = body_layout(&device);
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("viewport"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }],
        });
        let edge_rows = super::edge_rows::EdgeRows::new(&device);
        let ref_images = super::refimages::gpu::RefGpu::new(&device);
        let stress = super::stress_overlay::gpu::StressGpu::new(&device);
        let full = Pipelines::new(&device, &layout, &body_layout, &ref_images, &stress, format, SAMPLES);
        let blur = Blur::new(&device, queue.clone(), format);
        let align = device.limits().min_uniform_buffer_offset_alignment as u64;
        let body_stride = (std::mem::size_of::<BodyUniforms>() as u64).div_ceil(align) * align;
        let graph_rows = graph_rows(&device, 1);
        Self {
            device,
            queue,
            format,
            full,
            single: None,
            samples: SAMPLES,
            ref_images,
            stress,
            uniforms,
            bind_group,
            body_layout,
            body_stride,
            body_uniforms: None,
            graph_rows,
            body_uniform_bytes: Vec::new(),
            edge_rows,
            bodies: Vec::new(),
            #[cfg(test)]
            body_time: Default::default(),
            batches: Default::default(),
            rooms: Default::default(),
            scene_revision: u64::MAX,
            model_bodies: 0,
            reliefs: Default::default(),
            relief_revision: 0,
            spare: Vec::new(),
            behind: false,
            upload_tally: Default::default(),
            fresh: Vec::new(),
            masked: None,
            selected_revision: u64::MAX,
            selected_stale: true,
            selection: Default::default(),
            targets: None,
            texture_generation: 0,
            drawn: None,
            context_generation,
            texture_index,
            background: [23, 26, 31],
            blur,
            frost: Vec::new(),
            scale: 1.0,
            traced: false,
            over_trace: None,
            layout,
            studio: None,
            emitters: (0, Vec::new()),
            cut_lines: Default::default(),
            env_pending: false,
            env_backdrop: None,
            bloom: None,
            still: false,
            float_targets: float,
            accum: None,
            jitter: Default::default(),
            bounce_epoch: 0,
            bounce_settle: Default::default(),
            taa: Default::default(),
            building: None,
            waiting: false,
            studio_off,
        }
    }

    /// Builds the studio's pipelines on a thread of their own, which takes many seconds the first time a driver sees
    /// them, once `hold` says no more. A frame that needs them before draws the plain look.
    pub fn build_aside(&mut self, hold: impl Fn() -> bool + Send + 'static) {
        if self.studio_off || self.studio.is_some() || self.building.is_some() {
            return;
        }
        let (device, queue) = (self.device.clone(), self.queue.clone());
        let (layout, body) = (self.layout.clone(), self.body_layout.clone());
        let targets = self.studio_targets();
        let (tx, rx) = std::sync::mpsc::channel();
        let (turns, gate) = (self.device.adapter_info().backend == wgpu::Backend::Gl).then(super::turns::pair).unzip();
        let made = std::thread::Builder::new().name("studio pipelines".into()).spawn(move || {
            let asked = std::time::Instant::now();
            while hold() && asked.elapsed() < HOLD_LIMIT {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            let began = std::time::Instant::now();
            let built = super::turns::build(gate, || {
                let mut taa = super::taa::State::default();
                if targets.float {
                    taa.ready(&device);
                }
                (super::shadow::StudioGpu::new(&device, &queue, &layout, &body, targets), taa)
            });
            log::info!("realtime pipelines built in {:.0} ms", began.elapsed().as_secs_f64() * 1e3);
            let _ = tx.send(built);
        });
        self.building = made.is_ok().then_some((rx, turns));
    }

    /// Takes over what `build_aside` made, false while it still builds. A picture waits for it.
    pub fn studio_built(&mut self) -> bool {
        use std::sync::mpsc::TryRecvError;
        let still = self.still;
        let Some((rx, turns)) = &mut self.building else { return !self.studio_off };
        if let Some(turns) = turns {
            while turns.give(still) {
                if !still {
                    return false;
                }
            }
        }
        let made =
            if still || turns.is_some() { rx.recv().map_err(|_| TryRecvError::Disconnected) } else { rx.try_recv() };
        match made {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {}
            Ok((studio, taa)) => (self.studio, self.taa) = (Some(studio), taa),
        }
        self.building = None;
        true
    }

    /// The live view draws the plain look until the driver has built Realtime.
    pub fn preparing(&self) -> bool {
        self.waiting && self.building.is_some()
    }

    fn studio_targets(&self) -> super::shadow::Targets {
        super::shadow::Targets { format: self.format, depth: DEPTH, samples: SAMPLES, float: self.float_targets }
    }

    pub fn context_generation(&self) -> u64 {
        self.context_generation
    }

    #[cfg(test)]
    pub fn frame_cost(&self) -> (usize, std::time::Duration) {
        (self.batches.draws.get(), self.body_time)
    }

    #[cfg(test)]
    pub fn bundles(&self) -> usize {
        self.batches.bundles()
    }

    /// Uploads new bodies in scene order until `UPLOAD_BUDGET` is spent, the rest on later frames, so a large import
    /// never stalls one frame (a 7.1M triangle upload took 2.7 s in one frame).
    fn sync(&mut self, scene: &Scene, props: &super::props::Shown, reliefs: &super::relief::Shown) {
        let raised = self.reliefs != *reliefs;
        let revision = props.with(scene.revision);
        self.model_bodies = scene.bodies.len();
        if self.scene_revision == revision && !raised && !self.behind {
            return;
        }
        if raised {
            self.reliefs = reliefs.clone();
            self.relief_revision += 1;
        }
        let began = std::time::Instant::now();
        self.batches.renew();
        if self.scene_revision != revision {
            self.upload_tally = Default::default();
        }
        if let Some(gpu) = self.masked.take().and_then(|(b, _)| self.bodies.get(b)) {
            self.queue.write_buffer(&gpu.mask.buffer, gpu.mask.at, bytemuck::cast_slice(&vec![0f32; gpu.vertex_count]));
        }
        let mut old: Vec<Option<GpuBody>> =
            std::mem::take(&mut self.bodies).into_iter().chain(std::mem::take(&mut self.spare)).map(Some).collect();
        let before: Vec<*const Body> = old.iter().flatten().map(|g| Arc::as_ptr(&g.source)).collect();
        let mut uploaded = 0;
        let mut whole = true;
        for (i, own) in scene.bodies.iter().chain(props.bodies()).enumerate() {
            let body = reliefs.drawn(i, own);
            let kept = old.iter_mut().find(|o| o.as_ref().is_some_and(|o| Arc::ptr_eq(&o.source, &body.source)));
            let gpu = match kept.and_then(Option::take) {
                Some(gpu) => gpu,
                None if upload_more(uploaded, began.elapsed(), UPLOAD_BUDGET) => {
                    uploaded += 1;
                    let one = std::time::Instant::now();
                    let mut gpu = self.upload(body, &scene.led(i, body), scene.bodies.len() + props.list.len());
                    if one.elapsed().as_millis() >= super::SLOW_MS {
                        log::info!(
                            "slow body upload {:.0} ms: {} vertices, {} triangles, {} edges",
                            one.elapsed().as_secs_f64() * 1000.0,
                            body.vertices.len(),
                            body.indices.len() / 3,
                            gpu.edge_count
                        );
                    }
                    let nowhere = (Vec3::INFINITY, Vec3::NEG_INFINITY);
                    gpu.bounds = body.extent().unwrap_or(nowhere);
                    (gpu.origin, gpu.own) = (own.source.clone(), own.extent().unwrap_or(nowhere));
                    self.upload_tally.1 += 1;
                    self.upload_tally.2 += std::mem::size_of_val(&body.vertices[..])
                        + std::mem::size_of_val(&body.indices[..])
                        + std::mem::size_of_val(&body.segments[..]);
                    self.fresh.push(self.bodies.len());
                    gpu
                }
                None => {
                    whole = false;
                    break;
                }
            };
            self.bodies.push(gpu);
        }
        if self.behind && whole {
            log::info!("gpu upload caught up at {} bodies", self.bodies.len());
        }
        self.behind = !whole;
        if !whole {
            self.spare = old.into_iter().flatten().collect();
        }
        let moved = self
            .bodies
            .iter()
            .enumerate()
            .any(|(i, g)| !self.fresh.contains(&i) && before.get(i).is_none_or(|&p| p != Arc::as_ptr(&g.source)));
        if moved {
            self.selected_stale = true;
        }
        self.scene_revision = revision;
        self.ensure_body_slots(self.bodies.len());
        self.upload_tally.0 += began.elapsed();
        if whole && super::build_log::on() {
            let (spent, bodies, bytes) = self.upload_tally;
            super::build_log::uploaded(scene.revision, spent, bodies, bytes);
        }
        if began.elapsed().as_millis() >= super::SLOW_MS {
            log::info!(
                "gpu upload of {} bodies took {:.0} ms",
                self.bodies.len(),
                began.elapsed().as_secs_f64() * 1000.0
            );
        }
    }

    fn body_group(&self, bodies: &wgpu::Buffer) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("viewport bodies"),
            layout: &self.body_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: bodies,
                        offset: 0,
                        size: wgpu::BufferSize::new(std::mem::size_of::<BodyUniforms>() as u64),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(self.edge_rows.view()),
                },
                wgpu::BindGroupEntry { binding: 2, resource: self.graph_rows.as_entire_binding() },
            ],
        })
    }

    /// Uploads the frame's graph programs, into a larger buffer when they outgrew it.
    fn put_graph_rows(&mut self, rows: &[[f32; 4]]) {
        if rows.is_empty() {
            return;
        }
        let bytes: &[u8] = bytemuck::cast_slice(rows);
        if self.graph_rows.size() < bytes.len() as u64 {
            self.graph_rows = graph_rows(&self.device, rows.len().next_power_of_two());
            if let Some((buffer, _, n)) = self.body_uniforms.take() {
                let group = self.body_group(&buffer);
                self.body_uniforms = Some((buffer, group, n));
            }
        }
        self.queue.write_buffer(&self.graph_rows, 0, bytes);
    }

    fn ensure_body_slots(&mut self, slots: usize) {
        if self.body_uniforms.as_ref().is_none_or(|(_, _, n)| *n < slots) {
            let n = slots.max(1).next_power_of_two();
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("viewport bodies"),
                size: self.body_stride * n as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = self.body_group(&buffer);
            self.body_uniforms = Some((buffer, group, n));
        }
    }

    fn upload(&mut self, body: &super::scene::SceneBody, led: &[super::scene::Vertex], bodies: usize) -> GpuBody {
        let mesh = (led, &body.indices[..], &body.segments[..]);
        let parts = self.rooms.place(&self.device, &self.queue, bodies, mesh);
        GpuBody {
            source: body.source.clone(),
            origin: body.source.clone(),
            own: (Vec3::INFINITY, Vec3::NEG_INFINITY),
            vertices: parts.vertices,
            mask: parts.mask,
            selected: parts.selected,
            whole: [0.0; 2],
            lit: false,
            bounds: (Vec3::INFINITY, Vec3::NEG_INFINITY),
            vertex_count: body.vertices.len().max(1),
            indices: parts.indices,
            index_count: body.indices.len() as u32,
            runs: face_runs(&body.vertices, &body.indices),
            edges: parts.edges,
            edge_count: body.segments.len() as u32,
            closed: body.closed,
            thickness: super::refract::mean_thickness(body.vertices.iter().map(|v| v.position), &body.indices)
                .unwrap_or(FALLBACK_THICKNESS),
        }
    }

    /// Uploads the stretch mask of one body, clearing the one before.
    fn set_mask(&mut self, body: usize, mask: &[f32], revision: u64) {
        if self.masked == Some((body, revision)) {
            return;
        }
        if let Some(gpu) = self.masked.and_then(|(b, _)| self.bodies.get(b)) {
            self.queue.write_buffer(&gpu.mask.buffer, gpu.mask.at, bytemuck::cast_slice(&vec![0f32; gpu.vertex_count]));
        }
        if let Some(gpu) = self.bodies.get(body).filter(|g| g.vertex_count == mask.len()) {
            self.queue.write_buffer(&gpu.mask.buffer, gpu.mask.at, bytemuck::cast_slice(mask));
            self.masked = Some((body, revision));
        }
    }

    fn set_selected(&mut self, scene: &Scene, props: &super::props::Shown, selected: &[Selected], revision: u64) {
        let body_at = |i| super::props::body_at(scene, props, i);
        let changed = self.selected_revision != revision;
        if !changed && !self.selected_stale {
            for i in std::mem::take(&mut self.fresh) {
                let (Some(gpu), Some(body)) = (self.bodies.get_mut(i), body_at(i)) else { continue };
                let body = self.reliefs.drawn(i, body);
                write_selected(&self.queue, &self.selection, i, gpu, body);
            }
            return;
        }
        self.fresh.clear();
        if changed {
            let shown = self.drawn.as_ref().map_or(1.0, |d| d.overlay.selection_fade);
            // A rebuild that is not mid fade shows the selection at once, its face ids may have moved.
            self.selection.retarget(selected, shown, self.selected_stale && shown >= 1.0);
        } else if self.selection.to != super::motion::selection::Levels::of(selected) {
            // A rebuild can move a picked body to another scene index, or resolve a tool's armed picks, with no new
            // selection revision.
            self.selection.retarget(selected, 1.0, true);
        }
        self.selected_revision = revision;
        self.selected_stale = false;
        for (i, gpu) in self.bodies.iter_mut().enumerate() {
            let Some(body) = body_at(i) else { continue };
            let body = self.reliefs.drawn(i, body);
            write_selected(&self.queue, &self.selection, i, gpu, body);
        }
    }

    fn ensure_targets(&mut self, size: Size<DevicePixels>) {
        if self.targets.as_ref().is_some_and(|t| t.size == size && t.samples == self.samples) {
            return;
        }
        let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        if cfg!(test) {
            usage |= wgpu::TextureUsages::COPY_SRC;
        }
        let resolve = self.texture("viewport resolve", size, usage).create_view(&Default::default());
        let targets = self.targets_around(size, resolve, self.samples);
        self.texture_generation += 1;
        gpui_wgpu::register_external_texture(self.texture_index, targets.resolve.clone(), self.texture_generation);
        self.targets = Some(targets);
    }

    fn texture(&self, label: &str, size: Size<DevicePixels>, usage: wgpu::TextureUsages) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: extent(size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage,
            view_formats: &[],
        })
    }

    fn targets_around(&self, size: Size<DevicePixels>, resolve: wgpu::TextureView, samples: u32) -> Targets {
        let make = |label, format| {
            self.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: extent(size),
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        Targets {
            size,
            blur: self.blur.chain(&self.device, self.format, size, &resolve),
            samples,
            msaa: (samples > 1).then(|| make("viewport msaa", self.format)),
            depth: make("viewport depth", DEPTH),
            resolve,
            history: None,
            history_view: std::cell::Cell::new(None),
        }
    }

    /// Draws the scene into a texture of its own at `size` and queues its copy out, leaving the live frame and the
    /// texture GPUI paints as they were. `Picture::read` waits for the copy, off the UI thread.
    /// The longest side a picture's texture and the most bytes its readback buffer can have on this GPU.
    pub fn picture_limits(&self) -> (u32, u64) {
        let l = self.device.limits();
        (l.max_texture_dimension_2d, l.max_buffer_size)
    }

    pub fn picture(&mut self, scene: &Scene, camera: &Camera, overlay: &Overlay, size: Size<DevicePixels>) -> Picture {
        self.picture_middle(scene, camera, overlay, size, size)
    }

    /// The middle `part` of the picture drawn at `size`.
    pub fn picture_middle(
        &mut self,
        scene: &Scene,
        camera: &Camera,
        overlay: &Overlay,
        size: Size<DevicePixels>,
        part: Size<DevicePixels>,
    ) -> Picture {
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC;
        let texture = self.texture("picture", size, usage);
        let own = self.targets_around(size, texture.create_view(&Default::default()), SAMPLES);
        let kept = self.targets.replace(own);
        let frost = std::mem::take(&mut self.frost);
        let scale = std::mem::replace(&mut self.scale, 1.0);
        let traced = std::mem::replace(&mut self.traced, false);
        self.still = true;
        if overlay.look.studio.is_some() {
            self.studio_built();
        }
        // The bodies' selection buffers hold the live fade's `from` levels, which show at a fade of 0, so the picture
        // writes them from no selection and the live frame writes them back after.
        let selection = std::mem::take(&mut self.selection);
        self.selected_stale = true;
        let overlay = Overlay { selection_revision: self.selected_revision, ..overlay.clone() };
        self.drawn = None;
        if let Some(studio) = self.studio.as_mut() {
            studio.ao_picture(&self.device, true);
        }
        self.render(scene, camera, &overlay, None, &[], size);
        if let Some(studio) = self.studio.as_mut() {
            studio.ao_picture(&self.device, false);
        }
        self.still = false;
        self.targets = kept;
        self.frost = frost;
        self.scale = scale;
        self.traced = traced;
        self.selection = selection;
        self.drawn = None;
        self.selected_stale = true;
        self.read_out(&texture, part)
    }

    /// The live frame as it stands.
    #[cfg(test)]
    pub(crate) fn shown(&self) -> Picture {
        let shown = self.targets.as_ref().expect("a frame was drawn").resolve.texture();
        let whole = shown.size();
        self.read_out(shown, gpui::size(DevicePixels(whole.width as i32), DevicePixels(whole.height as i32)))
    }

    fn read_out(&self, texture: &wgpu::Texture, part: Size<DevicePixels>) -> Picture {
        let whole = texture.size();
        let side = |part: DevicePixels, whole: u32| (part.0.max(1) as u32).min(whole);
        let (width, height) = (side(part.width, whole.width), side(part.height, whole.height));
        let extent = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let origin = wgpu::Origin3d { x: (whole.width - width) / 2, y: (whole.height - height) / 2, z: 0 };
        let row = super::thumbnail::padded_row(extent.width);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("picture readback"),
            size: u64::from(row) * u64::from(extent.height),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(extent.height),
                },
            },
            extent,
        );
        let submission = self.queue.submit(Some(encoder.finish()));
        Picture {
            device: self.device.clone(),
            buffer,
            submission,
            width: extent.width,
            height: extent.height,
            row,
            bgra: matches!(self.format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb),
            white: None,
        }
    }

    /// Draws a frame if anything changed since the last one and returns the texture index to paint.
    /// The submit lands on the shared queue before GPUI's own, so GPUI samples the finished frame.
    /// The colour behind the model, as sRGB bytes.
    pub fn set_background(&mut self, rgb: [u8; 3]) {
        self.background = rgb;
    }

    /// Whether a traced picture is up, so the overlays are drawn on their own as well for painting over it.
    pub fn set_traced(&mut self, on: bool) {
        self.traced = on;
        if let Some(over) = self.over_trace.as_mut().filter(|_| !on) {
            over.release();
        }
    }

    /// The panels floating over the view in device pixels from its origin, and the scale they were measured at.
    pub fn set_frost(&mut self, panels: Vec<Panel>, scale: f32) {
        self.frost = panels;
        self.scale = scale;
    }

    fn clear(&self) -> wgpu::Color {
        let srgb = self.format.is_srgb();
        let c = |b: u8| {
            let v = b as f64 / 255.0;
            match srgb {
                false => v,
                true if v <= 0.04045 => v / 12.92,
                true => ((v + 0.055) / 1.055).powf(2.4),
            }
        };
        let [r, g, b] = self.background;
        wgpu::Color { r: c(r), g: c(g), b: c(b), a: 1.0 }
    }

    /// scene.ts targetGridZ: the grid sits on the model's floor, or on the XY plane with no model.
    fn floor(&self, overlay: &Overlay) -> f32 {
        self.model_box(overlay).map(|(lo, _)| lo.z).filter(|z| z.is_finite()).unwrap_or(0.0)
    }

    fn model_bounds(&self, overlay: &Overlay) -> Option<(Vec3, Vec3)> {
        overlay.props.around(self.model_box(overlay))
    }

    fn model_box(&self, overlay: &Overlay) -> Option<(Vec3, Vec3)> {
        let drawn = self.bodies.iter().take(self.model_bodies).enumerate().filter(|(_, b)| b.vertex_count > 0);
        let boxes = drawn.map(|(i, b)| (b.bounds.0 + overlay.apart(i), b.bounds.1 + overlay.apart(i)));
        boxes.reduce(|(lo, hi), (l, h)| (lo.min(l), hi.max(h)))
    }

    pub fn render(
        &mut self,
        scene: &Scene,
        camera: &Camera,
        overlay: &Overlay,
        mask: Option<&[f32]>,
        selected: &[Selected],
        size: Size<DevicePixels>,
    ) -> u32 {
        let unlit = overlay.look.studio.is_some() && !self.studio_built();
        // A picture made in between leaves the live view waiting.
        if !self.still {
            self.waiting = unlit && !self.studio_off;
        }
        let plain = unlit.then(|| Overlay { look: look::Look { studio: None, ..overlay.look }, ..overlay.clone() });
        let overlay = plain.as_ref().unwrap_or(overlay);
        self.set_samples(overlay.aliased && !self.traced);
        self.ensure_targets(size);
        self.sync(scene, &overlay.props, &overlay.reliefs);
        let revision = overlay.props.with(scene.revision).wrapping_add(self.relief_revision << 40);
        self.set_selected(scene, &overlay.props, selected, overlay.selection_revision);
        if let (Some((body, _)), Some(mask)) = (overlay.stretch, mask) {
            self.set_mask(body, mask, overlay.mask_revision);
        }
        let mut drawn = Drawn {
            camera: camera.clone(),
            size,
            scene_revision: scene.revision,
            uploaded: self.bodies.len(),
            overlay: overlay.clone(),
            background: self.background,
            frost: self.frost.clone(),
            scale: self.scale,
            tangent: look::Tangent::now(),
            traced: self.traced,
        };
        let same = self.drawn.as_ref() == Some(&drawn);
        if same && !self.converging() && !self.env_pending {
            return self.texture_index;
        }
        self.batches.begin_frame();
        let aspect = size.width.0.max(1) as f32 / size.height.0.max(1) as f32;
        let projection = camera.projection(aspect);
        let view_proj = projection * camera.view();
        let edge = if overlay.edges_pickable {
            look::EDGE_PICKABLE
        } else if overlay.look.wire() {
            look::EDGE_WIRE
        } else {
            look::EDGE_IDLE
        };
        let uniforms = Uniforms {
            view_proj: view_proj.to_cols_array_2d(),
            eye: camera.eye().extend(super::clip::depth_bias(camera, aspect, projection.w_axis.w == 1.0)).into(),
            encode_srgb: [if self.format.is_srgb() { 0.0 } else { 1.0 }; 4],
            clip: overlay.clip.unwrap_or_default(),
            shade: overlay.shade.unwrap_or_default(),
            hatch: hatch(self.scale),
            view_up: camera.view().inverse().y_axis.truncate().extend(0.0).into(),
            look: overlay.look.uniform(),
            edge: look::linear(edge, 1.0),
            edge_faint: drawn.tangent.colour(edge),
            grid: overlay.grid.map_or([[0.0; 4]; 2], |g| g.uniform(self.floor(overlay))),
            grid_minor: overlay.grid.map_or([0.0; 4], |g| g.minor),
            grid_major: overlay.grid.map_or([0.0; 4], |g| g.major),
            line: match super::wire::uniform(
                self.scale,
                overlay.edges_pickable,
                size.width.0 as u32,
                size.height.0 as u32,
            ) {
                [half, ramp, w, h] if overlay.thin_edges > 0.0 => {
                    [half + (super::power::THIN_HALF_WIDTH - half) * overlay.thin_edges.min(1.0), ramp, w, h]
                }
                line => line,
            },
            light: overlay.look.light(),
            hover_colour: look::linear(highlight::HOVER, highlight::FACE_OVER_GLOW),
            select_colour: look::linear(overlay.select.unwrap_or(highlight::SELECT), 1.0),
            glow: {
                let [r, g, b, _] = look::linear(overlay.select.unwrap_or(overlay.accent), 1.0);
                [r, g, b, highlight::GLOW_POWER]
            },
            view_axis: view_axis(camera, projection),
            print: overlay.look.print(self.floor(overlay)),
        };
        self.queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
        let glow = overlay.look.studio.filter(|_| !self.traced).and_then(|l| {
            let device = (size.width.0.max(1) as u32, size.height.0.max(1) as u32);
            let (w, h) = super::bloom::css_size(device, self.scale);
            let [r, g, b] = self.background;
            let [r, g, b, _] = look::linear(u32::from_be_bytes([0, r, g, b]), 1.0);
            let glows =
                overlay.materials.iter().zip(&self.bodies).any(|(m, b)| b.index_count > 0 && super::material::glows(m))
                    || overlay
                        .face_materials
                        .iter()
                        .zip(&self.bodies)
                        .any(|(faces, b)| b.index_count > 0 && faces.iter().any(|(_, m)| super::material::glows(m)));
            super::trace::feed::realtime_bloom_of(l.bloom, [r, g, b], w, h, glows).map(|b| (b, device, (w, h)))
        });
        self.env_pending = false;
        let mut studio_changed = false;
        if let Some(look) = overlay.look.studio {
            let bounds = self.model_bounds(overlay);
            let worn = &face_slots(self.bodies.len(), &overlay.face_materials);
            let tagged: Vec<_> = self
                .bodies
                .iter()
                .enumerate()
                .filter(|(i, _)| !overlay.caps_only && overlay.flags.get(*i).is_none_or(|f| f.cast_shadow))
                .flat_map(|(i, b)| {
                    face_draws(i, b.index_count, &b.runs, &worn[i]).into_iter().map(move |(slot, r)| {
                        (
                            i,
                            super::shadow::Caster {
                                vertices: &b.vertices,
                                indices: &b.indices,
                                first: r.start,
                                count: r.end - r.start,
                                glass: overlay.row(i, slot, &worn[i]).is_some_and(super::material::see_through),
                                at: overlay.apart(i),
                            },
                        )
                    })
                })
                .collect();
            let key = caster_key(
                tagged.iter().map(|(i, c)| (*i, c.first, c.count, c.glass, c.at.to_array().map(f32::to_bits))),
            );
            let casters: Vec<_> = tagged.into_iter().map(|(_, c)| c).collect();
            let targets = self.studio_targets();
            if self.studio.is_none() && self.float_targets {
                // Built with the studio, so the first orbit does not wait on its compile.
                self.taa.ready(&self.device);
            }
            let studio = self.studio.get_or_insert_with(|| {
                super::shadow::StudioGpu::new(&self.device, &self.queue, &self.layout, &self.body_layout, targets)
            });
            let threshold = glow.map_or(f32::MAX, |(b, ..)| b.threshold);
            let [r, g, b] = self.background;
            let programs = overlay.graphs.iter().chain(overlay.face_graphs.iter().flatten());
            let atlas = super::pictures::atlas(programs.map(|p| p.used()));
            let repictured = studio.set_pictures(&self.device, &self.queue, &atlas);
            let emitters = if studio.area_lit() {
                self.emitters = emitters_of(&self.bodies, overlay, revision, std::mem::take(&mut self.emitters));
                let stretch = overlay.stretch.map(|(b, _)| b);
                super::area_lights::placed(&self.emitters.1, stretch, |i| overlay.carry(i))
            } else {
                Vec::new()
            };
            let extras = super::shadow::Scene {
                lights: &overlay.lights,
                background: look::linear(u32::from_be_bytes([0, r, g, b]), 1.0),
                casters: key,
                emitters: &emitters,
            };
            studio_changed =
                studio.prepare(&self.device, &self.queue, look, bounds, revision, &casters, threshold, &extras);
            studio_changed |= repictured;
            self.env_pending = studio.env_pending();
        }
        if let Some(l) = overlay.look.studio.filter(|l| l.behind) {
            use super::env_backdrop::{source_of, uniforms, EnvBackdrop};
            let pass = self.env_backdrop.get_or_insert_with(|| EnvBackdrop::new(&self.device));
            let u = uniforms(camera, aspect, &l, overlay.look.gain(), !self.format.is_srgb());
            let target = (self.format, DEPTH, self.samples);
            studio_changed |= pass.prepare(&self.device, &self.queue, source_of(&l), &u, target, self.still);
            self.env_pending |= pass.pending();
        } else {
            self.env_backdrop = None;
        }
        let bloom_scene = match (glow, &self.studio) {
            (Some((b, device, css)), Some(studio)) => {
                let bloom = self.bloom.get_or_insert_with(|| {
                    super::bloom::BloomGpu::new(
                        &self.device,
                        &self.layout,
                        &self.body_layout,
                        studio.layout(),
                        self.format,
                    )
                });
                let encode = !self.format.is_srgb();
                Some(bloom.prepare(&self.device, &self.queue, device, css, b.strength, b.radius, encode).clone())
            }
            _ => {
                if let Some(bloom) = &mut self.bloom {
                    bloom.release();
                }
                None
            }
        };
        #[cfg(test)]
        let began = std::time::Instant::now();
        let mut capped = vec![false; self.bodies.len()];
        let mut glowing = vec![false; self.bodies.len()];
        let face_slots = face_slots(self.bodies.len(), &overlay.face_materials);
        let slots = face_slots.iter().flatten().map(|(_, s)| s + 1).max().unwrap_or(0);
        let studio = overlay.look.studio.is_some();
        let reaches = |i: usize| {
            let faces = overlay.face_graphs.get(i).into_iter().flatten();
            let of = |p: &super::shader_program::Program| fundacad_tracer::wear::reach(p.used());
            let all = overlay.graphs.get(i).into_iter().chain(faces).map(of);
            all.fold([0.0f32; 2], |m, r| [m[0].max(r[0]), m[1].max(r[1])])
        };
        let wearing: Vec<_> = (0..self.bodies.len())
            .filter(|_| studio)
            .map(|i| (self.bodies[i].origin.clone(), reaches(i)))
            .filter(|(_, r)| *r != [0.0; 2])
            .collect();
        if self.edge_rows.prepare(&self.device, &self.queue, &wearing, self.still) {
            self.body_uniforms = None;
        }
        self.ensure_body_slots(slots.max(self.bodies.len()));
        let mut rows: Vec<[f32; 4]> = Vec::new();
        let most_rows = if has_storage(&self.device) { usize::MAX } else { UNIFORM_ROWS };
        if let Some((buffer, _, _)) = &self.body_uniforms {
            let stride = self.body_stride as usize;
            self.body_uniform_bytes.resize(stride * slots.max(self.bodies.len()), 0);
            for (i, gpu) in self.bodies.iter().enumerate() {
                let (mut hover, mut fade) = ([-1, 0, -1, 0], [0.0, 0.0, overlay.selection_fade, 0.0]);
                fade[3] = f32::from(u8::from(!Arc::ptr_eq(&gpu.source, &gpu.origin)));
                for (slot, h) in overlay.hover.iter().enumerate() {
                    if let Some((_, face, pushable, a)) = h.filter(|h| h.0 == i) {
                        let face = if face == WHOLE { -2 } else { face as i32 };
                        (hover[slot * 2], hover[slot * 2 + 1], fade[slot]) = (face, pushable as i32, a);
                    }
                }
                let moved = match overlay.stretch {
                    Some((b, offset)) if b == i => offset,
                    _ => Vec3::ZERO,
                };
                let carry = overlay.carry(i);
                let bounds = carry.map_or(gpu.bounds, |m| placed(gpu.bounds, m));
                let place = carry.unwrap_or(Mat4::IDENTITY).transpose().to_cols_array_2d();
                let place = [place[0], place[1], place[2]];
                let cap = body_cap(overlay.clip, stretched(bounds, moved));
                capped[i] = cap[3] > 0.0;
                let flags = overlay.flags.get(i).copied().unwrap_or_default();
                let selected = [
                    gpu.whole[0],
                    gpu.whole[1],
                    f32::from(u8::from(!flags.receive_shadow)),
                    f32::from(u8::from(flags.holdout)),
                ];
                let whole = gpu.whole[0] + (gpu.whole[1] - gpu.whole[0]) * overlay.selection_fade;
                let hovered = overlay.hover.iter().flatten().filter(|h| h.0 == i && h.1 == WHOLE).map(|h| h.3);
                let lit = highlight::intensity(whole, hovered.fold(0.0, f32::max));
                let dim = if lit.rim > 0.0 || lit.fill > 0.0 {
                    let (lo, hi) = stretched(bounds, moved);
                    highlight::glow_fade(highlight::screen_coverage(lo, hi, view_proj))
                } else {
                    0.0
                };
                glowing[i] = dim > 0.0 && gpu.index_count > 0 && !overlay.caps_only;
                let material = overlay.materials.get(i).copied().unwrap_or(super::material::NO_ROWS);
                let solid = |rows| f32::from(u8::from(gpu.closed && !super::material::thin(rows)));
                let glow = [lit.fill * dim, lit.rim * dim, solid(&material), gpu.thickness];
                let [paint, finish, optics, scatter, absorb, film, sheen, gloss, dye, lobes] = material;
                let offset = moved.extend(i as f32).into();
                let edge_base = self.edge_rows.base(&gpu.origin).filter(|_| studio);
                let edge_revision = self.edge_rows.revision;
                let wear = |p: &super::shader_program::Program, slot: usize| match edge_base
                    .map(|b| (b, fundacad_tracer::wear::reach(p.used())))
                {
                    Some((b, [outer, inner])) if outer + inner > 0.0 => {
                        // The wear map keeps only the look, so a graph that drives more, or shows a picture by the
                        // body's own coordinates, runs in the scene itself.
                        let number =
                            if p.drives() || p.carried() { 0.0 } else { super::wear_map::number(edge_revision, slot) };
                        [b as f32, outer, inner, number]
                    }
                    _ => [0.0; 4],
                };
                // A wearing body's graph is read in the body's own place, studio.wgsl's graph_at.
                let carried = carry.map_or(gpu.own, |m| placed(gpu.own, m));
                let picture_box = |w: [f32; 4]| stretched(if w[1] + w[2] > 0.0 { gpu.own } else { carried }, moved);
                let near = |w: [f32; 4]| {
                    let by = carry.filter(|_| w[1] + w[2] == 0.0).map_or(Vec3::ZERO, |m| {
                        let middle = (gpu.own.0 + gpu.own.1) * 0.5;
                        m.transform_point3(middle) - middle
                    });
                    // The grid lies along the axes, so a body on its turn shows without it until it is let go.
                    let turned = carry.is_some_and(|m| m.x_axis.y.abs() + m.x_axis.z.abs() + m.y_axis.z.abs() > 1e-4);
                    overlay.nears.get(i).filter(|_| !turned || w[1] + w[2] > 0.0).map(|g| (&**g, by))
                };
                let graph = overlay.graphs.get(i);
                let worn_edges = graph.map_or([0.0; 4], |g| wear(g, i));
                let number = overlay.body_numbers.get(i).copied().unwrap_or(0.0);
                let pull = Vec3::from_slice(&uniforms.shade[..3]);
                let lifted = carry.map_or(0.0, |m| m.w_axis.truncate().dot(pull));
                let u = BodyUniforms {
                    offset,
                    hover,
                    fade,
                    cap,
                    selected,
                    glow,
                    paint,
                    finish,
                    optics,
                    scatter,
                    absorb,
                    film,
                    sheen,
                    gloss,
                    dye,
                    lobes,
                    place,
                    graph: graph.map_or([0.0; 4], |g| {
                        placed_within(&mut rows, most_rows, |rows| {
                            g.place(picture_box(worn_edges), number, near(worn_edges), rows)
                        })
                    }),
                    wear: worn_edges,
                    draft: [
                        overlay.draft_lows.get(i).map_or(0.0, |low| low + lifted),
                        f32::from(u8::from(i >= self.model_bodies)),
                        0.0,
                        0.0,
                    ],
                };
                pack_body_uniform(&mut self.body_uniform_bytes, stride, i, &u);
                let worn = overlay.face_materials.get(i).into_iter().flatten();
                let graphs = overlay.face_graphs.get(i).map_or(&[][..], Vec::as_slice);
                for (k, ((_, material), (_, slot))) in worn.zip(&face_slots[i]).enumerate() {
                    let [paint, finish, optics, scatter, absorb, film, sheen, gloss, dye, lobes] = *material;
                    let graph = graphs.get(k);
                    let worn_edges = graph.map_or([0.0; 4], |g| wear(g, *slot));
                    let u = BodyUniforms {
                        graph: graph.map_or([0.0; 4], |g| {
                            placed_within(&mut rows, most_rows, |rows| {
                                g.place(picture_box(worn_edges), number, near(worn_edges), rows)
                            })
                        }),
                        wear: worn_edges,
                        glow: [glow[0], glow[1], solid(material), glow[3]],
                        paint,
                        finish,
                        optics,
                        scatter,
                        absorb,
                        film,
                        sheen,
                        gloss,
                        dye,
                        lobes,
                        ..u
                    };
                    pack_body_uniform(&mut self.body_uniform_bytes, stride, *slot, &u);
                }
            }
            if !self.body_uniform_bytes.is_empty() {
                self.queue.write_buffer(buffer, 0, &self.body_uniform_bytes);
            }
        }
        self.put_graph_rows(&rows);
        #[cfg(test)]
        {
            self.body_time = began.elapsed();
        }

        let triangles = |v: &[DatumVertex]| {
            (!v.is_empty()).then(|| {
                self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("viewport datums"),
                    contents: bytemuck::cast_slice(v),
                    usage: wgpu::BufferUsages::VERTEX,
                })
            })
        };
        let pictures = self.ref_images.prepare(&self.device, &self.queue, &overlay.ref_images);
        let stress = self.stress.prepare(
            &self.device,
            &self.queue,
            overlay.stress.as_ref(),
            super::stress_overlay::opacity(overlay.look),
            overlay.clip,
        );
        let datums = triangles(&overlay.datums);
        let sketch_grid = triangles(&overlay.sketch_grid);
        let triad = overlay.triad.each_ref().map(|v| triangles(v));
        let sketches = triangles(&overlay.sketches);
        // scene.ts draws the grid in the transparent list ahead of see through bodies and behind solid ones' depth.
        let grid_first = overlay.look.blended();
        let planes_first = overlay.look.blended();
        let planes = overlay.datum_planes.min(overlay.datums.len()) as u32;
        let apart = |(i, b): (usize, &GpuBody)| (b.bounds.0 + overlay.apart(i), b.bounds.1 + overlay.apart(i));
        let behind_first = back_to_front(view_proj, &self.bodies.iter().enumerate().map(apart).collect::<Vec<_>>());
        let order = if overlay.look.blended() { behind_first.clone() } else { (0..self.bodies.len()).collect() };
        let draws: Vec<Vec<_>> = self
            .bodies
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if overlay.caps_only {
                    return Vec::new();
                }
                face_draws(i, b.index_count, &b.runs, &face_slots[i])
                    .into_iter()
                    .map(|(slot, r)| {
                        let glass = overlay.row(i, slot, &face_slots[i]).is_some_and(super::material::see_through);
                        (slot, r, glass)
                    })
                    .collect()
            })
            .collect();
        let wearing = self.wearing(overlay, &draws);
        let cut_lines = self.cut_lines(overlay, &capped);
        let frame = Prepared {
            datums,
            sketch_grid,
            triad,
            sketches,
            pictures,
            stress,
            grid_first,
            planes_first,
            planes,
            order,
            behind_first,
            capped,
            cut_lines,
            glowing,
            draws,
            wearing,
            view: (view_proj, (size.width.0.max(1) as u32, size.height.0.max(1) as u32)),
        };
        let refraction = overlay
            .look
            .studio
            .filter(|_| !self.traced && self.studio().is_some())
            .filter(|_| {
                frame.draws.iter().enumerate().any(|(i, d)| {
                    self.bodies[i].index_count > 0 && !overlay.unseen(i) && d.iter().any(|(_, _, glass)| *glass)
                })
            })
            .map(|l| l.refraction);
        let backdrop = self.clear();
        let walk = self.glass_walk(overlay, &frame, camera);
        if let (Some(mode), Some(studio)) = (refraction, self.studio.as_mut()) {
            let device = (size.width.0.max(1) as u32, size.height.0.max(1) as u32);
            let decode = !self.format.is_srgb();
            studio.refract_mut().prepare(&self.device, &self.queue, device, mode, walk.has_skins(), decode, backdrop);
            if mode == super::refract::Refraction::Full {
                studio.refract().set_walk(&self.queue, &walk);
            }
        } else if let Some(studio) = self.studio.as_mut() {
            studio.refract_mut().release();
        }
        let device_size = (size.width.0.max(1) as u32, size.height.0.max(1) as u32);
        let rich = overlay.look.rich() && !self.traced;
        if let Some(studio) = self.studio.as_mut() {
            studio.show_ao(&self.device, rich);
        }
        let scene_extra = if rich {
            let mut extra: Vec<u32> = overlay.clip.into_iter().flatten().map(f32::to_bits).collect();
            if let Some((body, offset)) = overlay.stretch {
                extra.extend([body as u32, offset.x.to_bits(), offset.y.to_bits(), offset.z.to_bits()]);
            }
            if let Some((bodies, m)) = &overlay.moved {
                extra.extend(bodies.iter().map(|&b| u32::from(b)));
                extra.extend(m.to_cols_array().map(f32::to_bits));
            }
            extra.extend(overlay.apart.iter().flat_map(|a| a.to_array()).map(f32::to_bits));
            extra.push(u32::from(overlay.caps_only));
            extra.extend((0..self.bodies.len()).filter(|&i| overlay.unseen(i)).map(|i| i as u32));
            // The revision is recorded while uploads still trail it, so the uploaded bodies count as well.
            extra.extend(super::ao::shape(self.bodies.len(), &frame.draws));
            extra
        } else {
            Vec::new()
        };
        let spin = self.taa.on() && !self.still;
        let ao_step = match (rich, self.studio.as_mut()) {
            (true, Some(studio)) if studio.ao().is_some() => {
                studio.ao_resize(&self.device, device_size);
                let mut extra = scene_extra.clone();
                if super::reflect::enabled() {
                    extra.extend(rough_key(&self.body_uniform_bytes, self.body_stride as usize, &uniforms));
                }
                let key = super::ao::Key::new(view_proj, device_size, revision, extra);
                let accum = &mut studio.ao_mut().expect("checked above").accum;
                accum.spin = spin;
                // A picture is one frame, so it blends every frame of the history at once.
                let more = if self.still { super::ao::FRAMES } else { 1 };
                (0..more).map_while(|_| accum.step(key.clone())).collect()
            }
            (_, Some(studio)) => {
                if let Some(ao) = studio.ao_mut() {
                    ao.accum.reset();
                }
                Vec::new()
            }
            _ => Vec::new(),
        };
        let bounce_on = rich
            && !print_on(&uniforms)
            && self.studio().is_some_and(|s| s.bounce().is_some())
            && self.bodies.iter().any(|b| b.index_count > 0);
        if let (true, Some((lo, hi))) = (bounce_on, self.model_bounds(overlay)) {
            if studio_changed {
                self.bounce_epoch += 1;
            }
            let grid = super::bounce::Grid::around(lo, hi);
            let mut extra = scene_extra.clone();
            extra.extend([revision as u32, (revision >> 32) as u32, self.bounce_epoch as u32]);
            extra.extend([grid.lo, grid.step].iter().flat_map(|v| v.to_array()).map(f32::to_bits));
            let key = bounce_key(&self.body_uniform_bytes, self.body_stride as usize, &uniforms, &extra);
            let triangles: u64 = (self.bodies.iter().enumerate())
                .filter(|(i, b)| b.index_count > 0 && !overlay.unseen(*i))
                .map(|(_, b)| u64::from(b.index_count / 3))
                .sum();
            let size = super::bounce::batch(triangles);
            if let Some(studio) = self.studio.as_mut() {
                studio.bounce_resize(&self.device, None, std::mem::size_of::<Uniforms>());
            }
            // A picture has no later frames to wait through.
            let settled = self.bounce_settle.step(key) || self.still;
            let studio = self.studio.as_ref().expect("checked above");
            let swapped = settled
                && loop {
                    let mut own = self.device.create_command_encoder(&Default::default());
                    let swapped = studio.bounce_bake(
                        &self.queue,
                        &mut own,
                        (key, grid, size),
                        |vp, eye| bytemuck::bytes_of(&probe_camera(&uniforms, vp, eye)).to_vec(),
                        |pass| self.record_solid(pass, overlay, &frame),
                    );
                    self.queue.submit(Some(own.finish()));
                    // A picture has no later frames, so it bakes the whole volume now.
                    if swapped || !self.still || !studio.bounce().is_some_and(|b| b.baking()) {
                        break swapped;
                    }
                };
            if swapped {
                self.studio.as_mut().expect("checked above").rebind(&self.device);
                studio_changed = true;
            }
        } else if let Some(studio) = self.studio.as_mut() {
            self.bounce_settle = Default::default();
            studio_changed |= studio.bounce_off(&self.device, &self.queue);
        } else {
            self.bounce_settle = Default::default();
        }
        let accumulate = rich
            && self.studio().is_some()
            && self.float_targets
            && super::jitter::enabled()
            && self.bodies.iter().any(|b| b.index_count > 0);
        let frame_n = if accumulate {
            self.jitter.step(same && !studio_changed)
        } else {
            self.jitter.reset();
            None
        };
        if accumulate {
            let targets = self.targets.as_mut().expect("targets were just ensured");
            if targets.history.is_none() {
                targets.history = Some(super::jitter::AccumGpu::history(&self.device, device_size));
                targets.history_view.set(None);
            }
            if self.accum.is_none() {
                self.accum = Some(super::jitter::AccumGpu::new(&self.device, self.format, DEPTH, SAMPLES));
            }
        } else if !overlay.look.rich() {
            self.targets.as_mut().expect("targets were just ensured").history = None;
        }
        let prepass_size = self.studio().and_then(|s| s.ao()).and_then(|a| a.prepass()).map(|(p, _)| {
            let s = p.texture().size();
            (s.width, s.height)
        });
        let history_view = self.targets.as_ref().and_then(|t| t.history.as_ref().and(t.history_view.get()));
        let grid_in_scene = refraction.is_some() || frame.grid_first;
        let motion = !same && self.drawn.as_mut().is_some_and(|last| moved_only(last, &mut drawn, grid_in_scene));
        // A moving frame resolves through the last view where only the camera or a Move drag changed and the prepass
        // the history's view drew is still there to tell what it saw.
        let taa_frame = match (frame_n, history_view, prepass_size) {
            (Some(0), Some(prev), Some(prepass))
                if motion
                    && !studio_changed
                    && accumulate
                    && !self.still
                    && !ao_step.is_empty()
                    && self.taa.prepass_view == Some(prev)
                    && self.taa.ready(&self.device) =>
            {
                self.taa.gpu.as_mut().expect("ready").resize(&self.device, device_size, prepass);
                let axis = view_axis(camera, projection);
                let bounds = self.model_bounds(overlay);
                let floor = overlay.look.studio.filter(|l| l.floor).zip(bounds);
                Some(super::taa::View {
                    view_proj,
                    prev_view_proj: prev,
                    eye: camera.eye(),
                    axis: Vec3::new(axis[0], axis[1], axis[2]),
                    ortho: axis[3] > 0.5,
                    floor: floor
                        .and_then(|(l, (lo, hi))| super::studio_look::floor_drawn(lo, hi, l.placed))
                        .map(|f| [f.z, f.centre[0], f.centre[1], f.extent * 0.5]),
                    size: device_size,
                })
            }
            _ => None,
        };
        let reflect_on = rich
            && !print_on(&uniforms)
            && self.studio().is_some_and(|s| s.reflect().is_some())
            && self.bodies.iter().any(|b| b.index_count > 0);
        let floor = overlay.look.studio.filter(|l| l.floor && reflect_on).zip(self.model_bounds(overlay));
        let reflections = Reflections {
            march: (reflect_on
                && accumulate
                && self.studio().and_then(|s| s.ao()).is_some_and(|a| a.prepass().is_some()))
            .then(|| {
                let axis = view_axis(camera, projection);
                let diagonal = self.model_bounds(overlay).map_or(1.0, |(lo, hi)| (hi - lo).length().max(1e-3));
                let (w, h) = super::ao::buffer_size(device_size);
                super::reflect::View {
                    view_proj,
                    eye: camera.eye(),
                    axis: Vec3::new(axis[0], axis[1], axis[2]),
                    ortho: axis[3] > 0.5,
                    size: glam::Vec2::new(w as f32, h as f32),
                    reach: diagonal * super::reflect::REACH,
                    thickness: diagonal * super::reflect::THICKNESS,
                }
            }),
            mirror: floor
                .and_then(|(l, (lo, hi))| super::studio_look::floor_drawn(lo, hi, l.placed))
                .map(|f| (f.z, super::reflect::mirror_size(device_size))),
            gain: uniforms.light[0],
        };
        let gather =
            (bounce_on && accumulate && self.studio().and_then(|s| s.ao()).is_some_and(|a| a.prepass().is_some()))
                .then(|| ao_view(camera, projection, view_proj, device_size, self.model_bounds(overlay)));
        if let Some(studio) = self.studio.as_mut().filter(|_| bounce_on) {
            studio.bounce_resize(
                &self.device,
                gather.map(|_| super::ao::buffer_size(device_size)),
                std::mem::size_of::<Uniforms>(),
            );
        }
        if let Some(studio) = self.studio.as_mut().filter(|_| reflect_on) {
            studio.reflect_resize(
                &self.device,
                reflections.march.map(|_| super::ao::buffer_size(device_size)),
                reflections.mirror.map(|(_, size)| size),
                std::mem::size_of::<Uniforms>(),
            );
        }
        if let Some(studio) = self.studio.as_mut() {
            let wears = !frame.wearing.is_empty();
            let mirror = reflections.mirror.filter(|_| wears).map(|(_, size)| size);
            studio.wear_map_mut().resize(&self.device, Eye::Camera, wears.then_some(device_size));
            studio.wear_map_mut().resize(&self.device, Eye::Floor, mirror);
        }
        let targets = self.targets.as_ref().expect("targets were just ensured");
        let scene_target = bloom_scene.as_ref().unwrap_or(&targets.resolve);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        if let (Some(_), Some(taa), Some((position, _))) =
            (&taa_frame, &self.taa.gpu, self.studio().and_then(|s| s.ao()).and_then(|a| a.prepass()))
        {
            taa.keep_prepass(&mut encoder, position);
        }
        super::pass_time::mark(&mut encoder, "bakes and prepass copy");
        let prepassed =
            !ao_step.is_empty() && self.studio.as_ref().and_then(|s| s.ao()).is_some() && self.body_uniforms.is_some();
        if let (false, Some(ao), Some(_)) =
            (ao_step.is_empty(), self.studio.as_ref().and_then(|s| s.ao()), &self.body_uniforms)
        {
            let view = ao_view(camera, projection, view_proj, device_size, self.model_bounds(overlay));
            let draw = |pass: &mut wgpu::RenderPass<'_>,
                        pipeline: &wgpu::RenderPipeline,
                        pictures: &wgpu::BindGroup,
                        target: batch::Target<'_>| {
                let Some((_, group, _)) = &self.body_uniforms else { return };
                let items = self.solid_items(overlay, &frame, |_| pipeline);
                let groups = [(0, &self.bind_group), (2, pictures)];
                self.batches.draw(&self.device, pass, "prepass", target, &groups, group, &items);
            };
            let (last, earlier) = ao_step.split_last().expect("not empty");
            // Each blend writes its own uniforms, so all but the last go in submits of their own.
            for step in earlier {
                let mut own = self.device.create_command_encoder(&Default::default());
                ao.encode(&self.queue, &mut own, &view, *step, &draw);
                self.queue.submit(Some(own.finish()));
            }
            ao.encode(&self.queue, &mut encoder, &view, *last, &draw);
        }
        if prepassed && !self.still {
            self.taa.prepass_view = Some(view_proj);
        }
        let refracts = refraction.is_some();
        match (targets.history.as_ref().filter(|_| accumulate), self.accum.as_ref()) {
            (Some(history), Some(accum)) => {
                // A picture has no later frames, so it blends every one now.
                let last = if self.still { super::jitter::FRAMES } else { frame_n.map_or(0, |n| n + 1) };
                let depth = self.overlays_read_depth(overlay, &frame, refracts);
                // Only a lone plain frame leaves the depth the overlays read, a jittered one's is shifted.
                let plain = depth && frame_n == Some(0) && last == 1 && taa_frame.is_none();
                let mut drew = None;
                let mut seen = targets.history_view.get();
                for n in frame_n.into_iter().flat_map(|n| n..last) {
                    // Each frame writes its own uniforms, so a frame before goes in a submit of its own.
                    if std::mem::replace(&mut drew, Some(n)).is_some() {
                        let done =
                            std::mem::replace(&mut encoder, self.device.create_command_encoder(&Default::default()));
                        self.queue.submit(Some(done.finish()));
                    }
                    // A moving frame turns the noise of every stage on, so the filter averages it as a still view does.
                    let (offset, index) = match taa_frame {
                        Some(_) => (super::taa::offset(self.taa.seq), super::taa::noise(self.taa.seq)),
                        None => (super::jitter::offset(n), n),
                    };
                    let moved = super::jitter::jittered(view_proj, offset, device_size);
                    let [gain, zebra, colours, _] = uniforms.light;
                    let light = [gain, zebra, colours, index as f32];
                    let jittered = Uniforms { view_proj: moved.to_cols_array_2d(), light, ..uniforms };
                    self.queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&jittered));
                    let read = seen.map(|v| (history, v));
                    self.reflections(&mut encoder, overlay, &frame, &reflections, &jittered, index, read);
                    self.bounce(&mut encoder, gather.zip(read), reflections.gain, index);
                    self.draw_scene(&mut encoder, overlay, &frame, refracts, scene_target, Part::Scene, plain);
                    let prepass = self.studio().and_then(|s| s.ao()).and_then(|a| a.prepass());
                    match (&taa_frame, &self.taa.gpu, prepass) {
                        (Some(view), Some(taa), Some(prepass)) => {
                            taa.resolve(&self.device, &self.queue, &mut encoder, view, scene_target, history, prepass)
                        }
                        _ => accum.blend(&self.device, &mut encoder, scene_target, history, n),
                    }
                    super::pass_time::mark(&mut encoder, "history");
                    seen = Some(view_proj);
                }
                targets.history_view.set(seen);
                if taa_frame.is_some() {
                    self.jitter.warm(super::taa::WARM);
                    self.taa.seq = self.taa.seq.wrapping_add(1);
                }
                if drew.is_some() {
                    let done = std::mem::replace(&mut encoder, self.device.create_command_encoder(&Default::default()));
                    self.queue.submit(Some(done.finish()));
                    self.queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
                }
                if depth && !plain {
                    self.draw_depth(&mut encoder, overlay, &frame);
                    super::pass_time::mark(&mut encoder, "overlay depth");
                }
                self.draw_overlays(&mut encoder, overlay, &frame, refracts, scene_target, accum, history);
                super::pass_time::mark(&mut encoder, "overlays");
            }
            _ => {
                self.reflections(&mut encoder, overlay, &frame, &reflections, &uniforms, 0, None);
                self.bounce(&mut encoder, None, reflections.gain, 0);
                self.draw_scene(&mut encoder, overlay, &frame, refracts, scene_target, Part::All, false);
            }
        }
        if let (Some(bloom), Some(studio), true) = (&self.bloom, &self.studio, bloom_scene.is_some()) {
            bloom.encode(&mut encoder, &targets.resolve, |pass, pipeline| {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &self.bind_group, &[]);
                studio.bind(pass);
                let Some((_, group, _)) = &self.body_uniforms else { return };
                for (i, body) in frame.order.iter().map(|&i| (i, &self.bodies[i])).filter(|(_, b)| b.index_count > 0) {
                    pass.set_vertex_buffer(0, body.vertices.slice());
                    pass.set_vertex_buffer(1, body.mask.slice());
                    pass.set_vertex_buffer(2, body.selected.slice());
                    pass.set_index_buffer(body.indices.slice(), wgpu::IndexFormat::Uint32);
                    for (slot, range, _) in &frame.draws[i] {
                        pass.set_bind_group(1, group, &[(self.body_stride * *slot as u64) as u32]);
                        pass.draw_indexed(range.clone(), 0, 0..1);
                    }
                }
            });
        }
        super::pass_time::mark(&mut encoder, "bloom");
        if self.traced {
            self.over_trace(&mut encoder, overlay, &frame, size);
        }
        let targets = self.targets.as_ref().expect("targets were just ensured");
        self.blur.run(&mut encoder, &targets.blur, &targets.resolve, size, &self.frost, self.scale);
        super::pass_time::mark(&mut encoder, "panel blur");
        self.queue.submit(Some(encoder.finish()));
        self.drawn = Some(drawn);
        self.texture_index
    }

    /// The scene's passes, stopping round the copy refracting glass reads.
    fn draw_scene(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        overlay: &Overlay,
        frame: &Prepared,
        refracts: bool,
        scene_target: &wgpu::TextureView,
        part: Part,
        keep_depth: bool,
    ) {
        let targets = self.targets.as_ref().expect("targets were just ensured");
        let clear = self.clear();
        // Refracting glass reads the solid scene, so the pass stops after the solid bodies, copies them out and goes on.
        let stages: &[Stage] = if refracts { &[Stage::Solid, Stage::Glass] } else { &[Stage::All] };
        // The lit shader is the dearest there is, so the depth goes first and it runs only for what is seen.
        let filled = overlay.look.studio.is_some()
            && self.studio().is_some()
            && overlay.clip.is_none()
            && frame.draws.iter().flatten().any(|(_, _, glass)| !glass);
        if filled {
            self.draw_depth(encoder, overlay, frame);
            super::pass_time::mark(encoder, "depth fill");
        }
        if !frame.wearing.is_empty() {
            self.draw_wear_map(encoder, frame, (Eye::Camera, &self.bind_group), frame.view.0, frame.view.1);
            super::pass_time::mark(encoder, "wear");
        }
        for (k, stage) in stages.iter().enumerate() {
            if *stage == Stage::Glass {
                let refract = self.studio.as_ref().expect("refraction needs the studio").refract();
                refract.copy(&self.device, encoder, scene_target);
                if let Some(mut pass) = refract.begin_solids(encoder) {
                    pass.set_bind_group(0, &self.bind_group, &[]);
                    self.record_solid(&mut pass, overlay, frame);
                }
                let triangles = self.glass_draws(overlay, frame).map(|(_, _, r)| r.len() as u32 / 3).sum();
                let studio = self.studio.as_ref().expect("refraction needs the studio");
                refract.peel(
                    encoder,
                    triangles,
                    |pass| studio.bind(pass),
                    |pass| self.record_glass(pass, overlay, frame),
                );
                super::pass_time::mark(encoder, "glass copy and layers");
                refract.walk(encoder, |pass| {
                    pass.set_bind_group(0, &self.bind_group, &[]);
                    self.studio.as_ref().expect("refraction needs the studio").bind(pass);
                });
                super::pass_time::mark(encoder, "glass walk");
            }
            let load = if k == 0 { wgpu::LoadOp::Clear(clear) } else { wgpu::LoadOp::Load };
            let last = k + 1 == stages.len();
            let store = if last { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store };
            let kept = if last && keep_depth { wgpu::StoreOp::Store } else { store };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("viewport"),
                color_attachments: &[Some(match &targets.msaa {
                    Some(msaa) => wgpu::RenderPassColorAttachment {
                        view: msaa,
                        depth_slice: None,
                        resolve_target: Some(scene_target),
                        ops: wgpu::Operations { load, store },
                    },
                    None => wgpu::RenderPassColorAttachment {
                        view: scene_target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: if k == 0 && !filled { wgpu::LoadOp::Clear(1.0) } else { wgpu::LoadOp::Load },
                        store: kept,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: if k == 0 && !filled { wgpu::LoadOp::Clear(0) } else { wgpu::LoadOp::Load },
                        store: kept,
                    }),
                }),
                ..Default::default()
            });
            self.record(&mut pass, overlay, frame, false, *stage, part);
            drop(pass);
            super::pass_time::mark(encoder, if *stage == Stage::Glass { "glass" } else { "scene" });
        }
    }

    /// The blended history under the overlays, which test against the last scene frame's depth.
    fn draw_overlays(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        overlay: &Overlay,
        frame: &Prepared,
        refracts: bool,
        scene_target: &wgpu::TextureView,
        accum: &super::jitter::AccumGpu,
        history: &wgpu::TextureView,
    ) {
        let targets = self.targets.as_ref().expect("targets were just ensured");
        let load = wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Discard };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("viewport overlays"),
            color_attachments: &[Some(match &targets.msaa {
                Some(msaa) => wgpu::RenderPassColorAttachment {
                    view: msaa,
                    depth_slice: None,
                    resolve_target: Some(scene_target),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(self.clear()), store: wgpu::StoreOp::Discard },
                },
                None => wgpu::RenderPassColorAttachment {
                    view: scene_target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(self.clear()), store: wgpu::StoreOp::Store },
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(load),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Discard }),
            }),
            ..Default::default()
        });
        accum.draw_history(&self.device, &mut pass, history);
        // Under refracting glass the grid went into the history, so it stays out of the overlays.
        let stage = if refracts { Stage::Glass } else { Stage::All };
        self.record(&mut pass, overlay, frame, false, stage, Part::Overlays);
    }

    /// The section caps, each body's clipped triangles counted into the stencil and the cap drawn where it is odd.
    fn draw_caps(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        f: &Prepared,
        group: &wgpu::BindGroup,
        (count, cap): (&wgpu::RenderPipeline, &wgpu::RenderPipeline),
    ) {
        if !f.capped.contains(&true) {
            return;
        }
        pass.set_stencil_reference(1);
        for (i, body) in self.bodies.iter().enumerate().filter(|(i, b)| f.capped[*i] && b.index_count > 0) {
            pass.set_pipeline(count);
            pass.set_bind_group(1, group, &[(self.body_stride * i as u64) as u32]);
            pass.set_vertex_buffer(0, body.vertices.slice());
            pass.set_vertex_buffer(1, body.mask.slice());
            pass.set_vertex_buffer(2, body.selected.slice());
            pass.set_index_buffer(body.indices.slice(), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..body.index_count, 0, 0..1);
            pass.set_pipeline(cap);
            pass.draw(0..6, 0..1);
        }
    }

    fn cut_lines(&mut self, overlay: &Overlay, capped: &[bool]) -> Vec<(usize, super::cut_lines::Drawn)> {
        let Some(clip) = overlay.clip.filter(|_| overlay.cut_outlines) else {
            self.cut_lines = Default::default();
            return Vec::new();
        };
        let stretched = overlay.stretch.filter(|(_, o)| *o != Vec3::ZERO).map(|(b, _)| b);
        let bodies = self.bodies.iter().enumerate().filter(|(i, b)| capped[*i] && b.index_count > 0);
        let cut = bodies.filter(|(i, _)| stretched != Some(*i)).map(|(i, b)| {
            let carry = overlay.carry(i);
            (i, &b.source, carry.map_or(clip, |m| super::cut_lines::carried_back(clip, m)))
        });
        self.cut_lines.of(&self.device, cut)
    }

    /// The half a section cuts away, see through and with no depth of its own.
    fn draw_ghosts(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        overlay: &Overlay,
        group: &wgpu::BindGroup,
        pipeline: &wgpu::RenderPipeline,
    ) {
        if overlay.clip.is_none() || overlay.ghost <= 0.0 {
            return;
        }
        let a = f64::from(overlay.ghost);
        pass.set_pipeline(pipeline);
        pass.set_blend_constant(wgpu::Color { r: a, g: a, b: a, a });
        for (i, body) in self.bodies.iter().enumerate().filter(|(i, b)| b.index_count > 0 && !overlay.unseen(*i)) {
            pass.set_bind_group(1, group, &[(self.body_stride * i as u64) as u32]);
            pass.set_vertex_buffer(0, body.vertices.slice());
            pass.set_vertex_buffer(1, body.mask.slice());
            pass.set_vertex_buffer(2, body.selected.slice());
            pass.set_index_buffer(body.indices.slice(), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..body.index_count, 0, 0..1);
        }
    }

    /// The plain view's depth and stencil alone, as the scene leaves them, for the overlays over the history.
    fn draw_depth(&self, encoder: &mut wgpu::CommandEncoder, overlay: &Overlay, f: &Prepared) {
        let targets = self.targets.as_ref().expect("targets were just ensured");
        let Some((_, group, _)) = &self.body_uniforms else { return };
        let p = self.pipes();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("viewport overlay depth"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Store }),
            }),
            ..Default::default()
        });
        let items = self.solid_items(overlay, f, |_| &p.depth[0]);
        let target = batch::Target { colour: &[], depth: DEPTH, samples: self.samples };
        self.batches.draw(&self.device, &mut pass, "depth", target, &[(0, &self.bind_group)], group, &items);
        pass.set_bind_group(0, &self.bind_group, &[]);
        self.draw_caps(&mut pass, f, group, (&p.depth[1], &p.depth[2]));
    }

    /// The solid draws whose look the wear map holds this frame. A section cut discards, which the map does not.
    fn wearing(
        &self,
        overlay: &Overlay,
        draws: &[Vec<(usize, std::ops::Range<u32>, bool)>],
    ) -> Vec<(usize, usize, (Vec3, Vec3))> {
        let on = overlay.look.studio.is_some() && !self.traced && self.studio().is_some_and(|s| s.wear_map().ready());
        if !on || overlay.clip.is_some() {
            return Vec::new();
        }
        let at = |slot: usize| self.body_stride as usize * slot + std::mem::offset_of!(BodyUniforms, wear);
        let wears = |slot: usize| {
            let w: [f32; 4] = bytemuck::pod_read_unaligned(&self.body_uniform_bytes[at(slot)..at(slot) + 16]);
            w[1] + w[2] > 0.0 && w[3] > 0.0
        };
        let mut out = Vec::new();
        for (i, body) in self.bodies.iter().enumerate().filter(|(i, b)| b.index_count > 0 && !overlay.unseen(*i)) {
            let carry = overlay.carry(i);
            let bounds = carry.map_or(body.bounds, |m| placed(body.bounds, m));
            let bounds = stretched(bounds, overlay.stretch.filter(|(b, _)| *b == i).map_or(Vec3::ZERO, |(_, o)| o));
            let solid = draws[i].iter().filter(|(slot, _, glass)| !glass && wears(*slot));
            out.extend(solid.map(|(slot, _, _)| (i, *slot, bounds)));
        }
        out
    }

    /// The wear map of `eye`, whose camera is `view_proj` with `main` as its group 0, over `size` pixels.
    fn draw_wear_map(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        f: &Prepared,
        (eye, main): (Eye, &wgpu::BindGroup),
        view_proj: Mat4,
        size: (u32, u32),
    ) {
        let (Some(studio), Some((_, group, _))) = (self.studio(), &self.body_uniforms) else { return };
        let bind = |pass: &mut wgpu::RenderPass<'_>, slot: usize| {
            pass.set_bind_group(1, group, &[(self.body_stride * slot as u64) as u32]);
        };
        studio.wear_map().encode(
            encoder,
            eye,
            |pass| {
                pass.set_bind_group(0, main, &[]);
                studio.bind(pass);
                for &(i, slot, _) in &f.wearing {
                    let body = &self.bodies[i];
                    pass.set_vertex_buffer(0, body.vertices.slice());
                    pass.set_vertex_buffer(1, body.mask.slice());
                    pass.set_vertex_buffer(2, body.selected.slice());
                    pass.set_index_buffer(body.indices.slice(), wgpu::IndexFormat::Uint32);
                    bind(pass, slot);
                    for (_, range, _) in f.draws[i].iter().filter(|d| d.0 == slot) {
                        pass.draw_indexed(range.clone(), 0, 0..1);
                    }
                }
            },
            |pass| {
                pass.set_bind_group(0, main, &[]);
                studio.bind(pass);
                for &(_, slot, bounds) in &f.wearing {
                    let Some([x, y, w, h]) = super::wear_map::rect(view_proj, bounds, size) else { continue };
                    bind(pass, slot);
                    pass.set_scissor_rect(x, y, w, h);
                    pass.draw(0..3, 0..1);
                }
            },
        );
    }

    /// Whether an overlay drawn over the history tests against the scene's depth.
    fn overlays_read_depth(&self, overlay: &Overlay, f: &Prepared, refracts: bool) -> bool {
        let lines = (overlay.look.wire() || overlay.edges) && self.bodies.iter().any(|b| b.edge_count > 0);
        f.stress
            || (overlay.grid.is_some() && !f.grid_first && !refracts)
            || f.pictures.is_some()
            || f.sketch_grid.is_some()
            || lines
            || !f.cut_lines.is_empty()
            || (f.sketches.is_some() && !overlay.sketches_on_top)
            || (f.datums.is_some() && !overlay.datums.is_empty() && !overlay.datums_on_top)
            || f.triad[1].is_some()
    }

    /// The overlays over a trace share the trace layer's MSAA, so a traced frame keeps it.
    fn set_samples(&mut self, aliased: bool) {
        self.samples = if aliased { 1 } else { SAMPLES };
        if aliased && self.single.is_none() {
            self.single = Some(Pipelines::new(
                &self.device,
                &self.layout,
                &self.body_layout,
                &self.ref_images,
                &self.stress,
                self.format,
                1,
            ));
        }
    }

    fn pipes(&self) -> &Pipelines {
        match &self.single {
            Some(single) if self.samples == 1 => single,
            _ => &self.full,
        }
    }

    /// The studio pipelines are built at `SAMPLES` alone: Potato, the one tier without MSAA, has no studio.
    fn studio(&self) -> Option<&super::shadow::StudioGpu> {
        self.studio.as_ref().filter(|_| self.samples == SAMPLES)
    }

    /// The solid bodies in the pipeline bound, or in the floor's mirror with its pipeline `floor`.
    fn record_solid(&self, pass: &mut wgpu::RenderPass<'_>, overlay: &Overlay, f: &Prepared) {
        let Some((_, group, _)) = &self.body_uniforms else { return };
        for (i, body) in self.bodies.iter().enumerate() {
            if body.index_count == 0 || overlay.unseen(i) {
                continue;
            }
            pass.set_vertex_buffer(0, body.vertices.slice());
            pass.set_vertex_buffer(1, body.mask.slice());
            pass.set_vertex_buffer(2, body.selected.slice());
            pass.set_index_buffer(body.indices.slice(), wgpu::IndexFormat::Uint32);
            for (slot, range, _) in f.draws[i].iter().filter(|(_, _, glass)| !glass) {
                pass.set_bind_group(1, group, &[(self.body_stride * *slot as u64) as u32]);
                pass.draw_indexed(range.clone(), 0, 0..1);
            }
        }
    }

    fn item<'a>(
        &'a self,
        body: &'a GpuBody,
        slot: usize,
        range: std::ops::Range<u32>,
        pipeline: &'a wgpu::RenderPipeline,
    ) -> batch::Item<'a> {
        let vertices = [&body.vertices, &body.mask, &body.selected];
        let mesh = Mesh::Solid { vertices, indices: &body.indices, range };
        batch::Item { pipeline, offset: (self.body_stride * slot as u64) as u32, mesh }
    }

    /// The draws of [`Self::record_solid`], `pipeline` told the uniform slot.
    fn solid_items<'a>(
        &'a self,
        overlay: &Overlay,
        f: &Prepared,
        pipeline: impl Fn(usize) -> &'a wgpu::RenderPipeline,
    ) -> Vec<batch::Item<'a>> {
        let shown = self.bodies.iter().enumerate().filter(|(i, b)| b.index_count > 0 && !overlay.unseen(*i));
        let solid = shown.flat_map(|(i, b)| f.draws[i].iter().filter(|d| !d.2).map(move |d| (b, d)));
        solid.map(|(b, (slot, range, _))| self.item(b, *slot, range.clone(), pipeline(*slot))).collect()
    }

    /// A frame's reflections ahead of its scene: the march into the buffer the bodies read, given the history and
    /// the view it was blended from, and the floor's mirror, or else a clear of what an earlier frame left.
    #[allow(clippy::too_many_arguments)]
    fn reflections(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        overlay: &Overlay,
        f: &Prepared,
        plan: &Reflections,
        scene: &Uniforms,
        frame: u32,
        history: Option<(&wgpu::TextureView, Mat4)>,
    ) {
        let Some(studio) = self.studio() else { return };
        let Some(r) = studio.reflect() else { return };
        match (plan.march, history, studio.ao().and_then(|a| a.prepass())) {
            (Some(view), Some((history, prev_view_proj)), Some((position, normal))) => {
                let decode = !self.format.is_srgb();
                let trace = super::reflect::Trace {
                    view,
                    prev_view_proj,
                    frame,
                    gain: plan.gain,
                    decode,
                    position,
                    normal,
                    history,
                };
                r.trace(&self.device, &self.queue, encoder, &trace);
            }
            _ => r.clear(encoder, true, false),
        }
        super::pass_time::mark(encoder, "reflections");
        match plan.mirror {
            Some((z, mirror_size)) => {
                let main = mirrored(scene, z);
                let ahead = |encoder: &mut wgpu::CommandEncoder, group: &wgpu::BindGroup| {
                    if !f.wearing.is_empty() {
                        let view_proj = Mat4::from_cols_array_2d(&main.view_proj);
                        self.draw_wear_map(encoder, f, (Eye::Floor, group), view_proj, mirror_size);
                    }
                };
                studio.mirror(&self.queue, encoder, bytemuck::bytes_of(&main), ahead, |pass, plain, groups, target| {
                    let Some((_, group, _)) = &self.body_uniforms else { return };
                    let worn = (!f.wearing.is_empty()).then(|| studio.wear_map().bodies(Eye::Floor)).flatten();
                    let wears = |slot: usize| worn.filter(|_| f.wearing.iter().any(|w| w.1 == slot));
                    let items = self.solid_items(overlay, f, |slot| wears(slot).map_or(plain, |w| w.0));
                    let groups: Vec<_> = groups.into_iter().chain(worn.map(|w| (3, w.1))).collect();
                    self.batches.draw(&self.device, pass, "floor mirror", target, &groups, group, &items);
                });
            }
            None => r.clear(encoder, false, true),
        }
        super::pass_time::mark(encoder, "floor mirror");
    }

    /// A frame's bounce gather ahead of its scene, given the view and the history with the view it was blended from,
    /// or else a clear of what an earlier frame left.
    fn bounce(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        plan: Option<(super::ao::View, (&wgpu::TextureView, Mat4))>,
        gain: f32,
        frame: u32,
    ) {
        let Some(b) = self.studio().and_then(|s| s.bounce()) else { return };
        match (plan, self.studio().and_then(|s| s.ao()).and_then(|a| a.prepass())) {
            (Some((view, (history, prev_view_proj))), Some((position, normal))) => {
                let trace = super::bounce::Trace {
                    view,
                    prev_view_proj,
                    frame,
                    gain,
                    decode: !self.format.is_srgb(),
                    position,
                    normal,
                    history,
                };
                b.trace(&self.device, &self.queue, encoder, &trace);
            }
            _ => b.clear(encoder),
        }
        super::pass_time::mark(encoder, "bounce");
    }

    /// Every glass draw with its body and the uniform slot it reads, in the order the walk's media hold.
    fn glass_draws<'a>(
        &'a self,
        overlay: &'a Overlay,
        f: &'a Prepared,
    ) -> impl Iterator<Item = (usize, usize, std::ops::Range<u32>)> + 'a {
        let bodies = self.bodies.iter().enumerate().filter(|(i, b)| b.index_count > 0 && !overlay.unseen(*i));
        bodies.flat_map(|(i, _)| {
            f.draws[i].iter().filter(|(_, _, glass)| *glass).map(move |(slot, r, _)| (i, *slot, r.clone()))
        })
    }

    /// The uniforms in a packed slot.
    fn packed(&self, slot: usize) -> BodyUniforms {
        let at = self.body_stride as usize * slot;
        bytemuck::pod_read_unaligned(&self.body_uniform_bytes[at..at + std::mem::size_of::<BodyUniforms>()])
    }

    /// The glass bodies for the layers the walk crosses, each draw's instance its medium.
    fn record_glass(&self, pass: &mut wgpu::RenderPass<'_>, overlay: &Overlay, f: &Prepared) {
        let Some((_, group, _)) = &self.body_uniforms else { return };
        pass.set_bind_group(0, &self.bind_group, &[]);
        for (k, (i, slot, range)) in self.glass_draws(overlay, f).enumerate() {
            let body = &self.bodies[i];
            // A sheet has no inside to cross, it keeps the one bend.
            if self.packed(slot).glow[2] < 0.5 {
                continue;
            }
            pass.set_vertex_buffer(0, body.vertices.slice());
            pass.set_vertex_buffer(1, body.mask.slice());
            pass.set_vertex_buffer(2, body.selected.slice());
            pass.set_index_buffer(body.indices.slice(), wgpu::IndexFormat::Uint32);
            pass.set_bind_group(1, group, &[(self.body_stride * slot as u64) as u32]);
            let k = k as u32;
            pass.draw_indexed(range, 0, k..k + 1);
        }
    }

    /// The boxes the walk stays in and what each glass draw is made of.
    fn glass_walk(&self, overlay: &Overlay, f: &Prepared, camera: &Camera) -> super::refract::Walk {
        let bounds = |i: usize| {
            let carry = overlay.carry(i);
            let b = carry.map_or(self.bodies[i].bounds, |m| placed(self.bodies[i].bounds, m));
            stretched(b, overlay.stretch.filter(|(b, _)| *b == i).map_or(Vec3::ZERO, |(_, o)| o))
        };
        let mut walk = super::refract::Walk::new();
        let analysis = overlay.look.light()[2] > 0.5 || overlay.shade.is_some();
        let varied = analysis || overlay.look.print(self.floor(overlay))[0] > 0.0;
        for (i, slot, _) in self.glass_draws(overlay, f) {
            let u = self.packed(slot);
            walk.glass(bounds(i), [u.paint, u.optics, u.absorb, u.finish]);
            if varied || u.graph[0] > 0.0 {
                walk.skins();
            }
        }
        for i in 0..self.bodies.len() {
            if self.bodies[i].index_count > 0 && !overlay.unseen(i) && f.draws[i].iter().any(|(_, _, glass)| !glass) {
                walk.solid(bounds(i));
            }
        }
        walk.look((camera.target - camera.eye()).normalize_or_zero());
        walk
    }

    /// Records the frame's draws. Over the trace the bodies only fill depth, pushed back as FundaCAD 1's depthOnly
    /// material is, and tint their highlighted faces, all but a stretched one, which the trace does not show yet.
    fn record(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        overlay: &Overlay,
        f: &Prepared,
        over_trace: bool,
        stage: Stage,
        part: Part,
    ) {
        if !over_trace && stage != Stage::Glass && part != Part::Overlays {
            if let Some(b) = self.env_backdrop.as_ref().filter(|_| overlay.look.studio.is_some_and(|l| l.behind)) {
                b.record(pass, self.samples);
            }
            // The catcher shades only the backdrop, so it goes under all that is drawn and hides no body beneath it.
            let floor = overlay.look.studio.is_some_and(|l| l.floor) && self.bodies.iter().any(|b| b.index_count > 0);
            if let (Some(s), Some((_, group, _))) = (self.studio().filter(|_| floor), &self.body_uniforms) {
                pass.set_bind_group(0, &self.bind_group, &[]);
                pass.set_bind_group(1, group, &[0]);
                s.draw_floor(pass);
            }
        }
        let p = self.pipes();
        // The layer has no traced bodies under it to blend with, so it keeps to the solid look's order.
        // Over the scene copy the grid goes under the glass, which then covers it like a solid instead of bending it.
        let grid_first = (f.grid_first && !over_trace) || stage == Stage::Glass;
        let planes_first = f.planes_first && !over_trace && stage != Stage::Glass;
        if overlay.grid.is_some() && grid_first && part != Part::Overlays {
            pass.set_pipeline(&p.grid);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..6, 0..1);
        }
        let datum_pipeline = &p.datums[usize::from(overlay.datums_on_top)];
        if let Some(buffer) = f.datums.as_ref().filter(|_| planes_first && f.planes > 0 && part == Part::All) {
            pass.set_pipeline(datum_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..f.planes, 0..1);
        }
        if let Some((_, group, _)) = self.body_uniforms.as_ref().filter(|_| part != Part::Overlays) {
            let studio = self.studio().filter(|_| overlay.look.studio.is_some() && !over_trace);
            let shaded = match studio {
                Some(s) => s.bodies(),
                None if overlay.look.blended() => &p.see_through,
                None => &p.body,
            };
            let stretched = overlay.stretch.map(|(b, _)| b);
            let parts = |i: usize, glass: bool| {
                f.draws[i]
                    .iter()
                    .filter(move |(_, _, g)| (studio.is_some() && *g) == glass)
                    .map(|(slot, r, _)| (*slot, r.clone()))
            };
            let refract = studio.filter(|_| stage == Stage::Glass).and_then(|s| s.refract().glass());
            let mut list = draw_list(
                &f.order,
                &f.behind_first,
                |i| parts(i, false).next().is_some(),
                |i| parts(i, true).next().is_some(),
            );
            if studio.is_some() {
                last_wins(&mut list);
            }
            let worn = studio
                .filter(|_| !f.wearing.is_empty() && list.iter().any(|(_, d)| *d == Draw::Shaded))
                .and_then(|s| s.wear_map().bodies(Eye::Camera));
            let mut items = Vec::new();
            for (i, draw) in list {
                let body = &self.bodies[i];
                if body.index_count == 0 || (studio.is_some() && overlay.unseen(i)) || !stage.draws(draw) {
                    continue;
                }
                let pipeline = match (studio, draw, refract) {
                    (Some(_), Draw::GlassTint, Some((r, _))) => r,
                    (Some(s), Draw::GlassTint, None) => s.glass_tint(),
                    (Some(s), Draw::GlassLight, _) => s.glass_light(),
                    _ => shaded,
                };
                let pipeline = if over_trace && stretched != Some(i) { &p.mark } else { pipeline };
                let worn = worn.filter(|_| draw == Draw::Shaded);
                items.extend(parts(i, draw != Draw::Shaded).map(|(slot, range)| {
                    let worn = worn.filter(|_| f.wearing.iter().any(|w| w.0 == i && w.1 == slot));
                    self.item(body, slot, range, worn.map_or(pipeline, |w| w.0))
                }));
            }
            let mut groups = vec![(0, &self.bind_group)];
            groups.extend(studio.map(|s| (2, s.light())));
            // The glass stage draws no worn body, so one group 3 serves the whole list.
            groups.extend(refract.or(worn).map(|(_, g)| (3, g)));
            let target = batch::Target { colour: &[Some(self.format)], depth: DEPTH, samples: self.samples };
            self.batches.draw(&self.device, pass, stage.name(), target, &groups, group, &items);
            pass.set_bind_group(0, &self.bind_group, &[]);
            // The copy refracting glass reads holds the scene alone, the grid and every other overlay draw after it.
            if stage == Stage::Solid {
                return;
            }
            if f.glowing.contains(&true) {
                pass.set_pipeline(&p.glow);
                for &i in f.order.iter().filter(|&&i| f.glowing[i] && !(studio.is_some() && overlay.unseen(i))) {
                    let body = &self.bodies[i];
                    pass.set_bind_group(1, group, &[(self.body_stride * i as u64) as u32]);
                    pass.set_vertex_buffer(0, body.vertices.slice());
                    pass.set_vertex_buffer(1, body.mask.slice());
                    pass.set_vertex_buffer(2, body.selected.slice());
                    pass.set_index_buffer(body.indices.slice(), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..body.index_count, 0, 0..1);
                }
            }
            if !over_trace {
                self.draw_caps(pass, f, group, (&p.count, &p.cap));
                self.draw_ghosts(pass, overlay, group, &p.ghost);
            }
        }
        if part == Part::Scene {
            return;
        }
        if f.stress && !over_trace {
            self.stress.draw(pass, &p.stress, &self.bind_group);
        }
        if overlay.grid.is_some() && !grid_first {
            pass.set_pipeline(&p.grid);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..6, 0..1);
        }
        // After the grid, as quads.ts renderOrder -1 over the grid's -2, so an image on XY covers the grid.
        if let Some(pictures) = &f.pictures {
            self.ref_images.draw(pass, &p.ref_images, &self.bind_group, pictures);
        }
        if let Some(buffer) = f.sketch_grid.as_ref().filter(|_| !over_trace) {
            pass.set_pipeline(&p.additive);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..overlay.sketch_grid.len() as u32, 0..1);
        }
        if (overlay.look.wire() || overlay.edges) && !overlay.caps_only {
            let hide_unseen = self.studio().is_some() && overlay.look.studio.is_some() && !over_trace;
            let Some((_, group, _)) = &self.body_uniforms else { return };
            // A stretched body's lines are the old mesh's, they would stay behind the moving cap.
            let stretched = overlay.stretch.filter(|(_, o)| *o != Vec3::ZERO && !overlay.look.wire()).map(|(b, _)| b);
            let shown = |(i, b): &(usize, &GpuBody)| {
                b.edge_count > 0 && !(hide_unseen && overlay.unseen(*i)) && stretched != Some(*i)
            };
            let lines = self.bodies.iter().enumerate().filter(shown).map(|(i, b)| batch::Item {
                pipeline: &p.line,
                offset: (self.body_stride * i as u64) as u32,
                mesh: Mesh::Lines { segments: &b.edges, count: b.edge_count },
            });
            let target = batch::Target { colour: &[Some(self.format)], depth: DEPTH, samples: self.samples };
            let groups = [(0, &self.bind_group)];
            self.batches.draw(&self.device, pass, "edges", target, &groups, group, &lines.collect::<Vec<_>>());
        }
        if let Some((_, group, _)) = self.body_uniforms.as_ref().filter(|_| !f.cut_lines.is_empty() && !over_trace) {
            pass.set_pipeline(&p.line);
            pass.set_bind_group(0, &self.bind_group, &[]);
            for (i, lines) in &f.cut_lines {
                pass.set_bind_group(1, group, &[(self.body_stride * *i as u64) as u32]);
                pass.set_vertex_buffer(0, lines.segments.slice(..));
                pass.draw(0..6, 0..lines.count);
            }
        }
        if let Some(buffer) = &f.sketches {
            let on_top = &p.datums[1];
            pass.set_pipeline(if overlay.sketches_on_top { on_top } else { &p.sketch });
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..overlay.sketches.len() as u32, 0..1);
        }
        let skip = if planes_first && part == Part::All { f.planes } else { 0 };
        if let Some(buffer) = f.datums.as_ref().filter(|_| overlay.datums.len() as u32 > skip) {
            pass.set_pipeline(datum_pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(skip..overlay.datums.len() as u32, 0..1);
        }
        for (i, buffer) in f.triad.iter().enumerate() {
            let Some(buffer) = buffer else { continue };
            pass.set_pipeline(&p.datums[1 - i]);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..overlay.triad[i].len() as u32, 0..1);
        }
    }

    fn over_trace(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        overlay: &Overlay,
        f: &Prepared,
        size: Size<DevicePixels>,
    ) {
        let over = self.over_trace.get_or_insert_with(|| super::over_trace::OverTrace::new(&self.device, self.format));
        let layer =
            over.targets(&self.device, self.format, SAMPLES, size, self.texture_index + OVER_TRACE).layer.clone();
        let targets = self.targets.as_ref().expect("targets were just ensured");
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("viewport over trace"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &layer,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
                }),
                ..Default::default()
            });
            self.record(&mut pass, overlay, f, true, Stage::All, Part::All);
        }
        if let Some(over) = &self.over_trace {
            over.resolve(encoder);
        }
    }

    /// The last frame drew the Realtime room without its env map, which lands on a later frame.
    /// Bodies wait for a later frame's upload budget, or their edges for the thread that reads them.
    pub fn uploading(&self) -> bool {
        self.behind || self.edge_rows.pending()
    }

    pub fn env_pending(&self) -> bool {
        self.env_pending || self.waiting
    }

    /// The Realtime occlusion or history still blends frames of a view that holds still, so the caller draws again.
    pub fn converging(&self) -> bool {
        self.jitter.converging()
            || self.bounce_settle.waiting()
            || self
                .studio
                .as_ref()
                .is_some_and(|s| s.ao().is_some_and(|a| a.accum.converging()) || s.bounce().is_some_and(|b| b.baking()))
    }

    /// The texture index of the overlays drawn for painting over the trace, while there is a trace.
    pub fn over_trace_index(&self) -> Option<u32> {
        self.traced.then_some(self.texture_index + OVER_TRACE)
    }
}

fn extent(size: Size<DevicePixels>) -> wgpu::Extent3d {
    wgpu::Extent3d { width: size.width.0.max(1) as u32, height: size.height.0.max(1) as u32, depth_or_array_layers: 1 }
}

/// A picture queued on the GPU, read back on any thread.
pub struct Picture {
    device: Arc<wgpu::Device>,
    buffer: wgpu::Buffer,
    pub width: u32,
    pub height: u32,
    row: u32,
    bgra: bool,
    submission: wgpu::SubmissionIndex,
    /// The same picture over white where this one is over black, for one with nothing behind it.
    white: Option<Box<Picture>>,
}

impl Picture {
    pub(super) fn over_white(mut self, white: Picture) -> Self {
        self.white = Some(Box::new(white));
        self
    }

    /// Waits for the GPU and returns the picture as RGBA rows, None when the device failed.
    pub fn read(self) -> Option<Vec<u8>> {
        self.read_by(None)
    }

    /// `read`, None too when the GPU has not drawn it within `limit`.
    pub fn read_within(self, limit: std::time::Duration) -> Option<Vec<u8>> {
        self.read_by(Some(std::time::Instant::now() + limit))
    }

    fn read_by(self, end: Option<std::time::Instant>) -> Option<Vec<u8>> {
        let slice = self.buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let timeout = end.map(|t| t.saturating_duration_since(std::time::Instant::now()));
        self.device.poll(wgpu::PollType::Wait { submission_index: Some(self.submission), timeout }).ok()?;
        // Another thread that polls may have taken the answer along and hand it over only now.
        let mapped = match end {
            Some(end) => rx.recv_timeout(end.saturating_duration_since(std::time::Instant::now())).ok(),
            None => rx.recv().ok(),
        };
        mapped?.ok()?;
        let rgba =
            super::thumbnail::unpad(&slice.get_mapped_range().ok()?, self.row, self.width, self.height, self.bgra);
        self.buffer.unmap();
        match self.white {
            Some(white) => Some(super::thumbnail::see_through(&rgba, &white.read_by(end)?)),
            None => Some(rgba),
        }
    }
}

/// Runs of whole triangles that belong to one face, as index ranges.
fn face_runs(vertices: &[super::scene::Vertex], indices: &[u32]) -> Vec<(u32, std::ops::Range<u32>)> {
    let mut out: Vec<(u32, std::ops::Range<u32>)> = Vec::new();
    for (t, tri) in indices.chunks_exact(3).enumerate() {
        let Some(face) = vertices.get(tri[0] as usize).map(|v| v.face) else { continue };
        let at = (t * 3) as u32;
        match out.last_mut() {
            Some((f, r)) if *f == face && r.end == at => r.end = at + 3,
            _ => out.push((face, at..at + 3)),
        }
    }
    out
}

type Boxes = (u64, Vec<(usize, Vec<super::area_lights::Emitter>)>);

pub(super) fn graph_rows(device: &wgpu::Device, rows: usize) -> wgpu::Buffer {
    let (rows, of) = match has_storage(device) {
        true => (rows, wgpu::BufferUsages::STORAGE),
        false => (UNIFORM_ROWS, wgpu::BufferUsages::UNIFORM),
    };
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("viewport graph programs"),
        size: 16 * rows as u64,
        usage: of | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// The glowing bodies' boxes by body, built again only when the scene or what glows on it changed.
fn emitters_of(bodies: &[GpuBody], overlay: &Overlay, revision: u64, kept: Boxes) -> Boxes {
    use std::hash::{Hash, Hasher};
    let bits = |g: Vec3| g.to_array().map(f32::to_bits);
    let faces_of = |i: usize| {
        let graph = move |k: usize| overlay.face_graphs.get(i).and_then(|g| g.get(k));
        let faces = overlay.face_materials.get(i).into_iter().flatten().enumerate();
        faces.map(move |(k, (f, rows))| (*f, super::material::radiance(rows, graph(k))))
    };
    let lit = |i: usize| {
        let body = overlay.materials.get(i).and_then(|rows| super::material::radiance(rows, overlay.graphs.get(i)));
        (body.is_some() || faces_of(i).any(|(_, glow)| glow.is_some())).then_some(body)
    };
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    revision.hash(&mut hasher);
    let mut any = false;
    for i in (0..bodies.len()).filter(|i| bodies[*i].index_count > 0) {
        let Some(body) = lit(i) else { continue };
        any = true;
        (i, body.map(bits)).hash(&mut hasher);
        for (f, glow) in faces_of(i) {
            (f, glow.map(bits)).hash(&mut hasher);
        }
    }
    if !any {
        return (0, Vec::new());
    }
    let key = hasher.finish() | 1;
    if kept.0 == key {
        return kept;
    }
    let boxes = (0..bodies.len())
        .filter(|i| bodies[*i].index_count > 0)
        .filter_map(|i| {
            let body = lit(i)?;
            let faces: std::collections::HashMap<u32, Option<Vec3>> = faces_of(i).collect();
            let s = &*bodies[i].source;
            let tris = super::area_lights::glowing(&s.positions, &s.indices, &s.face_ids, |f| {
                faces.get(&f).copied().unwrap_or(body)
            });
            let boxes = super::area_lights::proxy(&tris);
            (!boxes.is_empty()).then_some((i, boxes))
        })
        .collect();
    (key, boxes)
}

/// The uniform slot of each face that wears its own material, placed after the bodies' own slots.
fn face_slots(bodies: usize, worn: &[Vec<(u32, super::material::Rows)>]) -> Vec<Vec<(u32, usize)>> {
    let mut next = bodies;
    (0..bodies)
        .map(|i| {
            let faces = worn.get(i).map_or(&[][..], Vec::as_slice);
            faces
                .iter()
                .map(|(face, _)| {
                    next += 1;
                    (*face, next - 1)
                })
                .collect()
        })
        .collect()
}

/// What to draw of body `body` and with which slot: the whole body in one draw when no face wears its own material,
/// else run by run, merged while the slot stays the same.
fn face_draws(
    body: usize,
    index_count: u32,
    runs: &[(u32, std::ops::Range<u32>)],
    slots: &[(u32, usize)],
) -> Vec<(usize, std::ops::Range<u32>)> {
    if slots.is_empty() {
        return vec![(body, 0..index_count)];
    }
    let mut out: Vec<(usize, std::ops::Range<u32>)> = Vec::new();
    for (face, range) in runs {
        let slot = slots.iter().find(|(f, _)| f == face).map_or(body, |(_, s)| *s);
        match out.last_mut() {
            Some((s, r)) if *s == slot && r.end == range.start => r.end = range.end,
            _ => out.push((slot, range.clone())),
        }
    }
    out
}
