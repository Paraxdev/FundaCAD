//! Path traced: FundaCAD 1's native tracer fed the viewport's scene on its own thread, its frames faded in over
//! the Realtime picture while the view rests, after FundaCAD 1's pathtrace host.

pub mod avail;
pub mod checked;
pub mod feed;
pub mod limits;
pub mod picture;
pub mod prefs;
pub mod prof;
pub mod progress;
pub mod rooms;
pub mod start;
pub mod state;
pub mod studio_ball;
pub mod studio_object;
pub mod trial;
pub mod ways;
pub mod worker;

#[cfg(test)]
mod avail_tests;
#[cfg(test)]
mod cameras_tests;
#[cfg(test)]
mod checked_tests;
#[cfg(test)]
mod feed_tests;
#[cfg(test)]
mod host_tests;
#[cfg(test)]
mod limits_tests;
#[cfg(test)]
mod picture_tests;
#[cfg(test)]
mod prefs_tests;
#[cfg(test)]
mod progress_tests;
#[cfg(test)]
mod rooms_tests;
#[cfg(test)]
mod start_tests;
#[cfg(test)]
mod state_tests;
#[cfg(test)]
mod studio_ball_tests;
#[cfg(test)]
mod ways_tests;

use super::camera::Camera as ViewCamera;
use super::scene::Scene;
use gpui::{px, size, Bounds, Corners, DevicePixels, Pixels, Size, Window};
use gpui_wgpu::wgpu;
use state::{Came, Inputs, Preparing, Shown, TraceState, STILL_MS};
use std::sync::Arc;
use std::time::Instant;
use worker::{worker, Cmd, Frame, Run};

/// How long a Denoise or Bloom change keeps asking for frames while its picture comes.
const AWAIT_MS: f64 = 3000.0;
/// Marks whose camera is kept for drawing the overlays over a frame traced from it, as FundaCAD 1's FrameCameras.
const KEEP_CAMERAS: usize = 64;
/// On the software adapter the picture is traced at half the size each way, a quarter of the samples per pass.
const CPU_SCALE: f32 = 0.5;

pub use prefs::TracePrefs;

/// What the viewport tells the host each frame.
pub struct View<'a> {
    pub pathtraced: bool,
    pub scene: &'a Scene,
    /// What stands beside the model in a picture, traced after its bodies.
    pub props: &'a super::props::Shown,
    pub camera: &'a ViewCamera,
    pub prefs: TracePrefs,
    pub brightness: f32,
    /// Toward the key light.
    pub key: [f32; 3],
    pub background: [u8; 3],
    /// The shadow catcher floor under the model.
    pub floor: bool,
    pub placed: Option<super::studio_look::Place>,
    /// The Printed look's layer height, 0 while it is off.
    pub printed: f32,
    pub sectioned: bool,
    pub xray: bool,
    pub wireframe: bool,
    pub sketch_open: bool,
    pub dragging: bool,
    /// Device pixels.
    pub size: Size<DevicePixels>,
    pub scale: f32,
    /// Each scene body's finish, in scene order.
    pub materials: Vec<Option<crate::viewport::material::Finish>>,
    /// Each scene body's dressed faces and their finishes, in scene order.
    pub faces: Vec<feed::Faces>,
    /// What is traced in place of the scene's bodies.
    pub reliefs: super::relief::Shown,
    pub nears: super::near::Shown,
    /// How far each scene body stands from its place, empty when all are where the model has them.
    pub apart: Arc<Vec<glam::Vec3>>,
    /// Each scene body's render flags, in scene order.
    pub flags: Vec<crate::viewport::lights::Flags>,
    pub lamps: fundacad_tracer::Lamps,
    pub limits: limits::Limits,
}

struct Slot {
    texture: wgpu::Texture,
    view_size: (u32, u32),
    index: u32,
    seq: u64,
    denoised: bool,
}

#[derive(Default)]
struct Sent {
    revision: Option<u64>,
    materials: Option<Vec<Option<crate::viewport::material::Finish>>>,
    faces: Option<Vec<feed::Faces>>,
    reliefs: Option<super::relief::Shown>,
    nears: Option<super::near::Shown>,
    apart: Arc<Vec<glam::Vec3>>,
    flags: Option<Vec<crate::viewport::lights::Flags>>,
    printed: bool,
    camera: Option<fundacad_tracer::Camera>,
    look: Option<fundacad_tracer::Look>,
    room: Option<feed::Lighting>,
    denoise: Option<worker::Denoising>,
    time_limit: Option<u32>,
    bloom: Option<Option<fundacad_tracer::Bloom>>,
    cap: Option<u32>,
    size: Option<(u32, u32)>,
}

pub struct Host {
    epoch: Instant,
    shown: Shown,
    seen_camera: Option<fundacad_tracer::Camera>,
    moved_at: f64,
    seen_revision: Option<u64>,
    seen_apart: Arc<Vec<glam::Vec3>>,
    edited_at: f64,
    sent: Sent,
    mark: u64,
    run: Option<Run>,
    armed: bool,
    /// When a change that keeps the mark was sent, and the newest frame then.
    awaiting: Option<(f64, Option<u64>)>,
    seen_faults: u32,
    dropped: bool,
    slots: [Option<Slot>; 2],
    front: usize,
    swapped_at: f64,
    context_generation: u64,
    texture_generation: u64,
    first_index: u32,
    /// The view camera each mark was sent with, oldest first.
    cameras: std::collections::VecDeque<(u64, ViewCamera)>,
    hold: bool,
    /// The kernel the bodies sent need, `fundacad_tracer::kernel_of`.
    kernel: usize,
    preparing: Preparing,
    /// The trace waits for its kernel, with the last picture held on screen.
    prepares: bool,
    came: Came,
    /// The frame `frame_camera` answered for, which the next paint shows.
    latched: Option<Arc<Frame>>,
    /// The state the last frame was in.
    state: TraceState,
    /// The current picture's samples, whether it is settled, and the samples it goes to.
    reached: (u32, bool, u32),
}

impl Host {
    /// `first_index` and the one after it are the external textures the frames paint from.
    pub fn new(first_index: u32) -> Self {
        Host {
            epoch: Instant::now(),
            shown: Shown::default(),
            seen_camera: None,
            moved_at: f64::NEG_INFINITY,
            seen_revision: None,
            seen_apart: Arc::default(),
            edited_at: f64::NEG_INFINITY,
            sent: Sent::default(),
            mark: 0,
            run: None,
            armed: false,
            awaiting: None,
            seen_faults: 0,
            dropped: false,
            slots: [None, None],
            front: 0,
            swapped_at: f64::NEG_INFINITY,
            context_generation: 0,
            texture_generation: 0,
            first_index,
            cameras: Default::default(),
            hold: false,
            kernel: 0,
            preparing: Preparing::default(),
            prepares: false,
            came: Came::default(),
            latched: None,
            state: TraceState::Off,
            reached: (0, false, 0),
        }
    }

    fn now(&self) -> f64 {
        self.epoch.elapsed().as_secs_f64() * 1e3
    }

    /// The traced picture's size in pixels for a view `size` device pixels big.
    fn trace_size(v: &View) -> (u32, u32) {
        let css_height = v.size.height.0 as f32 / v.scale.max(0.1);
        let k = state::render_scale(v.scale, css_height, v.limits.trace_scale, v.printed > 0.0);
        let k = if worker().status().cpu { k * CPU_SCALE } else { k };
        let w = (v.size.width.0.max(1) as f32 * k).round().max(1.0) as u32;
        let h = (v.size.height.0.max(1) as f32 * k).round().max(1.0) as u32;
        (w, h)
    }

    fn current(&self) -> Option<Arc<Frame>> {
        worker().frame().filter(|f| f.mark == self.mark)
    }

    fn send_run(&mut self, r: Run) {
        if self.run != Some(r) {
            worker().send(Cmd::Run(r));
            self.run = Some(r);
        }
    }

    fn disarm(&mut self) {
        if self.armed {
            avail::disarm();
            self.armed = false;
        }
    }

    fn stop(&mut self, now: f64, s: TraceState) {
        if self.run.is_some() {
            self.send_run(if s == TraceState::Off { Run::Off } else { Run::Pause });
        }
        self.disarm();
        self.shown.set(now, false, s == TraceState::Moving);
    }

    /// True once after Path traced dropped to Realtime on a fault or a refusal, as FundaCAD 1's dropTrace does.
    pub fn take_dropped(&mut self) -> bool {
        std::mem::take(&mut self.dropped)
    }

    /// A tracer still on its way keeps the choice, Realtime shows until it traces.
    fn watch_faults(&mut self, pathtraced: bool) {
        let now = avail::get();
        let faults = worker().status().faults;
        let refused = now != avail::Avail::Ready && !now.starting();
        if pathtraced && (faults > self.seen_faults || refused) {
            self.dropped = true;
        }
        self.seen_faults = faults;
    }

    /// Lets go of the bodies and the picture of a document that closed. A Save picture under way keeps its own.
    pub fn forget(&mut self) {
        if self.sent.revision.is_none() {
            return;
        }
        self.mark += 1;
        worker().send(Cmd::All(vec![Cmd::Bodies(Vec::new()), Cmd::Mark(self.mark)]));
        self.sent = Sent::default();
        self.seen_revision = None;
        self.awaiting = None;
        self.latched = None;
        self.cameras.clear();
    }

    /// Steps the trace by a frame; true while it has more to show.
    pub fn update(&mut self, v: &View) -> bool {
        let now = self.now();
        self.watch_faults(v.pathtraced);
        if !v.pathtraced && self.run != Some(Run::Trace) && !self.shown.on {
            self.state = TraceState::Off;
            self.seen_camera = None;
            return false;
        }
        let (w, h) = Self::trace_size(v);
        let mut camera = feed::camera_of(v.camera, w as f32 / h as f32);
        camera.lens = feed::lens_of(v.camera, w as f32 / h as f32, v.prefs.aperture, v.prefs.focus_blur);
        if self.seen_camera != Some(camera) {
            self.seen_camera = Some(camera);
            self.moved_at = now;
        }
        let revision = v.props.with(v.scene.revision);
        if self.seen_revision != Some(revision) || self.seen_apart != v.apart {
            self.seen_revision = Some(revision);
            self.seen_apart = v.apart.clone();
            self.edited_at = now;
        }
        let hold = !v.prefs.realtime_while_moving;
        self.hold = hold;
        let frame = self.current();
        let still_ms = now - self.moved_at;
        let cap = state::cap(v.limits.sample_cap);
        let inputs = Inputs {
            pathtraced: v.pathtraced && avail::get() == avail::Avail::Ready,
            visible: true,
            sectioned: v.sectioned,
            xray: v.xray,
            wireframe: v.wireframe,
            sketch_open: v.sketch_open,
            realtime_while_moving: v.prefs.realtime_while_moving,
            still_ms,
            dragging: v.dragging,
            editing: now - self.edited_at < STILL_MS,
            // A settled frame under the cap stopped at the time limit.
            samples: frame.as_ref().map_or(0, |f| if f.settled { cap } else { f.samples }),
            cap,
        };
        let s = state::trace_state(&inputs);
        self.state = s;
        self.reached = (frame.as_ref().map_or(0, |f| f.samples), frame.as_ref().is_some_and(|f| f.settled), cap);
        if !matches!(s, TraceState::Trace | TraceState::Done) {
            self.stop(now, s);
            return s == TraceState::Moving;
        }
        self.sync(v, camera, (w, h), now);
        let latest = worker().frame();
        let sampled = latest.as_ref().is_some_and(|f| f.samples > 0);
        // The worker drops its frame with its tracer, so no sampled frame means a tracer is about to start.
        if self.run != Some(Run::Trace) && !sampled && !self.armed {
            avail::arm();
            self.armed = true;
        }
        self.send_run(Run::Trace);
        if sampled {
            self.disarm();
        }
        let traced = latest.as_ref().is_some_and(|f| f.mark == self.mark && f.samples > 0);
        let prepares = self.preparing.step(self.mark, &worker().status().kernels, self.kernel, traced);
        let waited = std::mem::replace(&mut self.prepares, prepares);
        // A resized picture is blank, as in FundaCAD 1's syncCanvas.
        let held = latest.as_ref().filter(|f| (hold || prepares) && (f.width, f.height) == (w, h));
        // Tracing through a move shows each picture as it comes, and one held for a kernel gives way to the first.
        let fewer = hold || waited && self.shown.on;
        let ready = frame
            .as_ref()
            .is_some_and(|f| f.samples > 0 && self.came.ready(f.mark, now, fewer, f.samples, f.denoised || f.settled));
        let up = ready || (self.shown.on && held.is_some());
        self.shown.tracing(now, up, hold, still_ms);
        let fading = self.shown.opacity(now) < 1.0 || now - self.swapped_at < state::CROSSFADE_MS;
        let finished = frame.as_ref().is_some_and(|f| f.settled) && s == TraceState::Done;
        let front = self.slots[self.front].as_ref().map(|s| s.seq);
        let unpainted = self.shown.on && latest.as_ref().is_some_and(|f| Some(f.seq) != front);
        let seq = latest.as_ref().map(|f| f.seq);
        let awaiting = self.awaiting.is_some_and(|(at, was)| was == seq && now - at < AWAIT_MS);
        if !awaiting {
            self.awaiting = None;
        }
        fading || !finished || !self.shown.on || unpainted || awaiting || prepares
    }

    pub fn progress(&self) -> Option<progress::Progress> {
        let (samples, settled, total) = self.reached;
        // The worker starts on first use, which the status line of a view not path traced must not be.
        let denoising = picture_state_ready(self.state) && worker().status().denoising;
        progress::of(self.state, samples, settled, total, denoising, self.prepares)
    }

    fn sync(&mut self, v: &View, camera: fundacad_tracer::Camera, size: (u32, u32), now: f64) {
        let w = worker();
        let mut out = Vec::new();
        let mut changed = false;
        let printed = v.printed > 0.0;
        let revision = v.props.with(v.scene.revision);
        if self.sent.revision != Some(revision)
            || self.sent.materials.as_ref() != Some(&v.materials)
            || self.sent.faces.as_ref() != Some(&v.faces)
            || self.sent.reliefs.as_ref() != Some(&v.reliefs)
            || self.sent.nears.as_ref() != Some(&v.nears)
            || self.sent.apart != v.apart
            || self.sent.flags.as_ref() != Some(&v.flags)
            || self.sent.printed != printed
        {
            self.sent.printed = printed;
            self.sent.revision = Some(revision);
            self.sent.materials = Some(v.materials.clone());
            self.sent.faces = Some(v.faces.clone());
            self.sent.reliefs = Some(v.reliefs.clone());
            self.sent.nears = Some(v.nears.clone());
            self.sent.apart = v.apart.clone();
            self.sent.flags = Some(v.flags.clone());
            let finish = |i: usize| v.materials.get(i).cloned().flatten();
            let flags = |i: usize| v.flags.get(i).copied().unwrap_or_default();
            let faces = v.faces.iter().flatten().map(|(_, f)| f);
            let mut dressed: Vec<_> =
                v.materials.iter().flatten().chain(faces).map(|f| feed::page_material(Some(f))).collect();
            if printed {
                dressed.push(feed::page_material(None));
                feed::print(&mut dressed, true);
            }
            self.kernel = fundacad_tracer::kernel_of(dressed.iter());
            out.push(Cmd::Bodies(
                v.scene
                    .bodies
                    .iter()
                    .chain(v.props.bodies())
                    .enumerate()
                    .map(|(i, b)| worker::Dressed {
                        body: b.source.clone(),
                        raised: v.reliefs.of(i, b).cloned(),
                        near: v.nears.get(i).cloned(),
                        finish: finish(i),
                        flags: flags(i),
                        faces: v.faces.get(i).cloned().unwrap_or_default(),
                        at: v.apart.get(i).copied().unwrap_or_default(),
                        printed: printed && i < v.scene.bodies.len(),
                    })
                    .collect(),
            ));
            changed = true;
        }
        if self.sent.size != Some(size) {
            self.sent.size = Some(size);
            out.push(Cmd::Size(size.0, size.1));
            changed = true;
        }
        if self.sent.camera != Some(camera) {
            self.sent.camera = Some(camera);
            out.push(Cmd::Camera(camera));
            changed = true;
        }
        let background = feed::background_of(v.background);
        let around = v.reliefs.aabb(v.scene, &v.apart);
        let floor = v
            .props
            .around(around)
            .filter(|_| v.floor)
            .and_then(|(lo, hi)| super::studio_look::floor_at(lo, hi, v.placed));
        let mut look = feed::traced_look(
            feed::look_of(v.brightness, v.key, background, floor, v.lamps.clone(), feed::Env::of(&v.prefs)),
            &v.limits,
        );
        if printed {
            look.print = [v.printed, around.map_or(0.0, |(lo, _)| lo.z), super::look::PRINT_LINE_WIDTH];
        }
        if self.sent.look.as_ref() != Some(&look) {
            self.sent.look = Some(look.clone());
            out.push(Cmd::Look(look));
            changed = true;
        }
        let pano = v.prefs.pano.map(|p| p.unturned());
        // A panorama is kept at one size, only a room is drawn finer to be shown.
        let lighting = (v.prefs.room, pano, v.prefs.behind && pano.is_none());
        if self.sent.room != Some(lighting) {
            self.sent.room = Some(lighting);
            out.push(Cmd::Room(lighting));
            changed = true;
        }
        // Denoise and bloom keep the samples, so they keep the mark and the picture up.
        let mut kept = false;
        let denoise = worker::Denoising::of(&v.limits);
        if self.sent.denoise != Some(denoise) {
            self.sent.denoise = Some(denoise);
            out.push(Cmd::Denoise(denoise));
            kept = true;
        }
        if self.sent.time_limit != Some(v.limits.time_limit) {
            self.sent.time_limit = Some(v.limits.time_limit);
            out.push(Cmd::TimeLimit(v.limits.time_limit));
            kept = true;
        }
        let cap = state::cap(v.limits.sample_cap);
        if self.sent.cap != Some(cap) {
            self.sent.cap = Some(cap);
            out.push(Cmd::Cap(cap));
            kept = true;
        }
        // FundaCAD 1 sizes the bloom from its canvas, which is at most one pixel per CSS pixel.
        let per_css = 1.0 / v.scale.max(1.0);
        let (bw, bh) = ((v.size.width.0 as f32 * per_css) as u32, (v.size.height.0 as f32 * per_css) as u32);
        let bloomable = v
            .materials
            .iter()
            .flatten()
            .chain(v.faces.iter().flatten().map(|(_, f)| f))
            .any(crate::viewport::material::is_shiny);
        let bloom = feed::bloom_of(v.prefs.bloom, background, bw.max(1), bh.max(1), bloomable);
        if self.sent.bloom != Some(bloom) {
            self.sent.bloom = Some(bloom);
            out.push(Cmd::Bloom(bloom));
            kept = true;
        }
        if kept && !changed {
            self.awaiting = Some((now, w.frame().map(|f| f.seq)));
        }
        if changed && prof::on() {
            let what: Vec<&str> = out
                .iter()
                .map(|c| match c {
                    Cmd::Bodies(_) => "bodies",
                    Cmd::Size(..) => "size",
                    Cmd::Camera(_) => "camera",
                    Cmd::Look(_) => "look",
                    Cmd::Room(_) => "room",
                    _ => "",
                })
                .filter(|w| !w.is_empty())
                .collect();
            eprintln!("trace-host: restart {} by {}", self.mark + 1, what.join(" "));
        }
        if changed {
            self.mark += 1;
            out.push(Cmd::Mark(self.mark));
            self.cameras.push_back((self.mark, v.camera.clone()));
            trim_cameras(&mut self.cameras, KEEP_CAMERAS, w.frame().map(|f| f.mark));
        }
        // One send, so the worker never traces a new camera under the old mark.
        if !out.is_empty() {
            w.send(Cmd::All(out));
        }
    }

    /// Whether a traced Save picture can be taken now: Path traced runs and the tracer has the view, as FundaCAD 1's
    /// pictureSize. Paused for a section, x-ray, wireframe or a sketch, the tracer would leave them out.
    pub fn picture_ready(&self) -> bool {
        picture_state_ready(self.state) && self.sent.revision.is_some() && avail::get() == avail::Avail::Ready
    }

    /// Whether the traced picture is up or fading.
    pub fn shown(&self) -> bool {
        self.shown.on
    }

    /// With Realtime while moving off, the picture held on screen can be from an older camera than the live one, so
    /// the overlays are drawn from where it was traced, as FundaCAD 1's frameView. The frame asked about is the one
    /// the next `paint` shows.
    pub fn frame_camera(&mut self) -> Option<ViewCamera> {
        self.latched = None;
        if !self.shown.on || !self.hold {
            return None;
        }
        let frame = worker().frame()?;
        let camera = camera_of_mark(&self.cameras, frame.mark);
        self.latched = Some(frame);
        camera
    }

    /// Paints the traced picture over the Realtime one while it is up, returning the opacity it was painted at.
    pub fn paint(&mut self, bounds: Bounds<Pixels>, window: &mut Window) -> Option<f32> {
        let now = self.now();
        let opacity = self.shown.opacity(now);
        if !self.shown.on {
            return None;
        }
        let context = gpui_wgpu::shared_context()?;
        let generation = gpui_wgpu::shared_context_generation();
        if generation != self.context_generation {
            self.context_generation = generation;
            self.slots = [None, None];
        }
        let frame = self.latched.take().or_else(|| worker().frame());
        if let Some(f) = frame.filter(|f| self.slots[self.front].as_ref().is_none_or(|s| s.seq != f.seq)) {
            let into_back = f.denoised && self.slots[self.front].as_ref().is_some_and(|s| !s.denoised);
            if into_back {
                self.front = 1 - self.front;
                self.swapped_at = now;
            }
            self.upload(&context, self.front, &f);
        }
        let paint = |slot: &Slot, a: f32, window: &mut Window| {
            let size = size(DevicePixels(slot.view_size.0 as i32), DevicePixels(slot.view_size.1 as i32));
            window.with_element_opacity(Some(a), |window| {
                window.paint_external_texture(bounds, Corners::all(px(10.)), slot.index, size)
            });
        };
        let mix = state::crossfade(now - self.swapped_at);
        if mix < 1.0 {
            if let Some(back) = &self.slots[1 - self.front] {
                paint(back, opacity, window);
            }
        }
        let front = self.slots[self.front].as_ref()?;
        paint(front, opacity * if mix < 1.0 { mix } else { 1.0 }, window);
        Some(opacity)
    }

    fn upload(&mut self, context: &gpui_wgpu::WgpuContext, at: usize, f: &Frame) {
        let format = if context.color_texture_format().is_srgb() {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let extent = wgpu::Extent3d { width: f.width, height: f.height, depth_or_array_layers: 1 };
        if f.pixels.len() < (f.width * f.height * 4) as usize {
            return;
        }
        if self.slots[at].as_ref().is_none_or(|s| s.view_size != (f.width, f.height)) {
            let texture = context.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("traced frame"),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let index = self.first_index + at as u32;
            self.texture_generation += 1;
            gpui_wgpu::register_external_texture(
                index,
                texture.create_view(&Default::default()),
                self.texture_generation,
            );
            self.slots[at] = Some(Slot { texture, view_size: (f.width, f.height), index, seq: 0, denoised: false });
        }
        let copying = Instant::now();
        let slot = self.slots[at].as_mut().expect("made above");
        // A coarse picture carries a marker alpha; the fade sets the opacity.
        let opaque;
        let pixels = if f.pixels.get(3).is_some_and(|a| *a != 255) {
            opaque = f.pixels.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect::<Vec<u8>>();
            &opaque
        } else {
            &f.pixels
        };
        context.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &slot.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &pixels[..(f.width * f.height * 4) as usize],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(f.width * 4), rows_per_image: Some(f.height) },
            extent,
        );
        slot.seq = f.seq;
        slot.denoised = f.denoised;
        if prof::on() {
            prof::upload(copying.elapsed());
        }
    }
}

pub fn picture_state_ready(s: TraceState) -> bool {
    matches!(s, TraceState::Trace | TraceState::Done)
}

/// Keeps the camera of the frame on screen however long the next one takes, as FundaCAD 1's FrameCameras.
fn trim_cameras<C>(cameras: &mut std::collections::VecDeque<(u64, C)>, keep: usize, shown: Option<u64>) {
    let mut i = 0;
    while cameras.len() > keep && i < cameras.len() {
        if Some(cameras[i].0) == shown {
            i += 1;
        } else {
            cameras.remove(i);
        }
    }
}

fn camera_of_mark(cameras: &std::collections::VecDeque<(u64, ViewCamera)>, mark: u64) -> Option<ViewCamera> {
    cameras.iter().rev().find(|(m, _)| *m == mark).map(|(_, c)| c.clone())
}

/// The reason Path traced cannot be chosen, starting the probe on first ask.
pub fn block() -> Option<String> {
    worker();
    avail::block_text()
}

/// FundaCAD 1's DenoiserRow line: what cleans the finished picture, None until the probe answers.
pub fn denoiser_line() -> Option<String> {
    worker();
    if avail::get() != avail::Avail::Ready {
        return None;
    }
    Some(match worker().status().denoiser.unwrap_or_else(fundacad_tracer::denoise::active) {
        fundacad_tracer::Denoiser::Oidn => {
            crate::i18n::t_with("render.denoiser.oidn", &[("version", fundacad_tracer::oidn::VERSION.into())])
        }
        fundacad_tracer::Denoiser::Filter => crate::i18n::t("render.denoiser.filter"),
        fundacad_tracer::Denoiser::Funda => crate::i18n::t("render.denoiser.funda"),
    })
}
