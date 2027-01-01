//! A second renderer beside the view's, on a device of its own so nothing it does waits for the view or the other way
//! round. It draws the small pictures: a material in the studio scene its path traced picture has too, and an
//! environment as a few balls in its light.

#[cfg(test)]
#[path = "stage_tests.rs"]
mod tests;

use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use fundacad_tracer::Mesh;
use glam::Vec3;
use gpui::{size, DevicePixels};
use gpui_wgpu::wgpu;

use super::camera::{self, Camera};
use super::lights::{Flags, Kind, Light};
use super::look::{self, Look};
use super::material::{self, Finish};
use super::panorama::{self, PanoLook};
use super::refract::Refraction;
use super::renderer::{Overlay, Renderer};
use super::scene::{Body, Scene};
use super::stage_surround;
use super::studio_env;
use super::studio_look::{self, StudioLook};
use super::trace::rooms::{self, Room};
use super::trace::studio_ball;

/// The longest a room's or a panorama's light may take to bake.
const BAKE_LIMIT: Duration = Duration::from_secs(30);
const TICK: Duration = Duration::from_millis(5);

/// An environment to draw the picture of.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    Room(Room),
    /// An imported panorama by its hash, read from `file` when no document holds it.
    Pano {
        hash: String,
        file: Option<PathBuf>,
    },
}

/// The size of an environment's picture.
pub const PLACE_SIZE: (u32, u32) = (320, 160);
/// Bump on any change that alters an environment's picture, so cached ones are drawn again.
pub const PLACE_VERSION: u32 = 1;
/// How bright a room's picture is lit, and the least mean light it then has, as the flat one is all but dark.
const ROOM_GAIN: f32 = 1.2;
const ROOM_MEAN: f32 = 0.16;
/// A panorama's picture is lit so its mean light falls between these, a night sky would be black.
const PANO_MEAN: (f32, f32) = (0.35, 1.0);

/// The studio floor's squares, a body for each color as a body here has no colors along it.
const CELLS: [(&str, u32); 2] = [("floor-light", studio_ball::LIGHT_CELL), ("floor-dark", studio_ball::DARK_CELL)];

/// Pictures are drawn this many times larger and brought down, or a mirror's narrow slots break up into dashes.
const FINER: u32 = 3;

const PLACE_SET: &str = "place";
/// How many sets of bodies are kept, as cloth brings a size of its own with every width of its threads.
const SETS: usize = 8;

type Set = Vec<(Arc<Body>, Finish)>;

pub struct Stage {
    renderer: Renderer,
    scene: Scene,
    bodies: HashMap<String, Vec<Arc<Body>>>,
    set: String,
    fault: Arc<Mutex<Option<String>>>,
}

impl Stage {
    pub fn new() -> Result<Self, String> {
        let shared = gpui_wgpu::shared_context().ok_or("there is no graphics device yet")?;
        if shared.adapter.get_info().backend == wgpu::Backend::Gl {
            return Err("OpenGL has one device alone".into());
        }
        let (device, queue) = device_of(&shared.adapter, &shared.device)?;
        Ok(Self::on(device, queue, super::shadow::float_targets(&shared.adapter)))
    }

    fn on(device: wgpu::Device, queue: wgpu::Queue, float: bool) -> Self {
        let fault = Arc::new(Mutex::new(None::<String>));
        let note = |f: &Mutex<Option<String>>, why: String| {
            f.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert(why);
        };
        let f = fault.clone();
        device.set_device_lost_callback(move |reason, msg| note(&f, format!("device lost, {reason:?}: {msg}")));
        let f = fault.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| note(&f, e.to_string())));
        camera::set_fov(studio_ball::FOV);
        let gpu = (Arc::new(device), Arc::new(queue));
        let renderer = Renderer::on(gpu, float, wgpu::TextureFormat::Bgra8Unorm, 0, 0);
        Self { renderer, scene: Scene::default(), bodies: HashMap::new(), set: String::new(), fault }
    }

    /// Whether the device failed, after which nothing more comes of it.
    pub fn faulted(&self) -> bool {
        self.fault.lock().unwrap_or_else(|p| p.into_inner()).is_some()
    }

    /// `f` on the object of [`studio_ball`], RGBA.
    pub fn material(&mut self, f: &Finish, size: (u32, u32)) -> Result<Vec<u8>, String> {
        let shown = studio_ball::SUBJECT;
        let grow = studio_ball::stands_for(f.graph.used());
        let name = format!("{}-{grow}", shown.key);
        if self.bodies.len() >= SETS && !self.bodies.contains_key(&name) {
            self.bodies.clear();
        }
        let bodies = self.bodies.entry(name.clone()).or_insert_with(|| {
            // Graphs read the place in the body's own space, which is the world's here, so the room is moved instead.
            let floor = studio_ball::grown(studio_ball::sweep(), grow);
            let cells = CELLS.iter().map(|(id, color)| {
                let color = rooms::linear(*color);
                let part = triangles(&floor, |i| floor.colors.as_ref().is_some_and(|c| c[i] == color));
                body(id, &part, |p| turned_back(p, shown.turn) - Vec3::Z * shown.height * grow)
            });
            let ball = body(studio_ball::SUBJECT_ID, &studio_ball::grown(studio_ball::mesh(shown.key), grow), |p| p);
            [ball].into_iter().chain(cells).collect()
        });
        let floor = CELLS.map(|(_, c)| Finish { metallic: 0.0, roughness: 0.8, ..Finish::plain(c) });
        let glowing = Finish { emission_strength: f.emission_strength * studio_ball::EXPOSURE, ..f.clone() };
        let set: Set = bodies.iter().cloned().zip([glowing].into_iter().chain(floor)).collect();
        let id = panorama::id_of(shown.key);
        if panorama::held(id).is_none() {
            panorama::put_aside(id, stage_surround::around(shown));
        }
        let studio = StudioLook {
            room: Room::Studio,
            pano: Some(PanoLook { id, turn: 0.0, exposure: 0.0 }),
            turn: 0.0,
            behind: false,
            key: [0.0; 3],
            shadows: true,
            floor: false,
            placed: None,
            bloom: 0.0,
            refraction: Refraction::Full,
            rich: true,
        };
        let cam = Camera {
            target: Vec3::Z * (studio_ball::CENTRE[2] - shown.height) * grow,
            yaw: -std::f32::consts::FRAC_PI_2 - shown.turn,
            pitch: studio_ball::ELEVATION_DEG.to_radians(),
            distance: studio_ball::DISTANCE * grow,
        };
        let lights = lamps(shown, grow);
        let gain = studio_ball::ENV_INTENSITY * studio_ball::EXPOSURE;
        self.draw((&name, set), &cam, (studio, gain), lights, size)
    }

    /// The balls in the light of `place`, RGBA at [`PLACE_SIZE`].
    pub fn place(&mut self, place: &Place) -> Result<Vec<u8>, String> {
        let (room, pano, gain) = match place {
            Place::Room(r) => (*r, None, ROOM_GAIN.max(ROOM_MEAN / studio_look::room_mean(*r).max(1e-4))),
            Place::Pano { hash, file } => {
                let id = panorama::hold_aside(hash, file.as_deref()).ok_or("the panorama could not be read")?;
                let look = PanoLook { id, turn: 0.0, exposure: 0.0 };
                let mean = panorama::mean_light(look).unwrap_or(1.0).max(1e-4);
                (Room::Studio, Some(look), mean.clamp(PANO_MEAN.0, PANO_MEAN.1) / mean)
            }
        };
        let studio = StudioLook {
            room,
            pano,
            turn: 0.0,
            behind: true,
            // The environment's own light alone, a key light would look the same in each of them.
            key: [0.0; 3],
            shadows: false,
            floor: false,
            placed: None,
            bloom: 0.0,
            refraction: Refraction::Full,
            rich: true,
        };
        let bodies = self.bodies.entry(PLACE_SET.into()).or_insert_with(place_bodies);
        let set = bodies.iter().cloned().zip(place_finishes()).collect();
        let got = self.draw((PLACE_SET, set), &place_camera(), (studio, gain), vec![], PLACE_SIZE);
        if let Some(p) = pano {
            panorama::drop_aside(p.id);
        }
        got
    }

    fn draw(
        &mut self,
        (name, set): (&str, Set),
        cam: &Camera,
        (studio, gain): (StudioLook, f32),
        lights: Vec<Light>,
        (w, h): (u32, u32),
    ) -> Result<Vec<u8>, String> {
        self.bake(&studio)?;
        if self.set != name {
            self.scene.set(&set.iter().map(|b| b.0.clone()).collect::<Vec<_>>());
            self.set = name.into();
        }
        super::clip::set_content(&self.scene, None);
        let [r, g, b] = [16, 8, 0].map(|s| (studio_ball::BACKGROUND >> s & 0xff) as u8);
        self.renderer.set_background([r, g, b]);
        let overlay = Overlay {
            look: Look { studio: Some(studio), brightness: gain, ..Default::default() },
            materials: set.iter().map(|(_, f)| material::gpu(Some(f))).collect(),
            graphs: set.iter().map(|(_, f)| f.graph.clone()).collect(),
            body_numbers: set.iter().map(|(b, _)| fundacad_tracer::body_number(&b.id)).collect(),
            // Nothing stands before a convex subject, and a wide lamp's shadow map draws the seam of its faces across it.
            flags: set
                .iter()
                .map(|(b, _)| Flags { receive_shadow: b.id != studio_ball::SUBJECT_ID, ..Flags::default() })
                .collect(),
            lights,
            ..Default::default()
        };
        let px = size(DevicePixels((w * FINER) as i32), DevicePixels((h * FINER) as i32));
        let mut waited = None;
        loop {
            let got = self.renderer.picture(&self.scene, cam, &overlay, px);
            // Counted from here, the first picture also compiles the pipelines and a cold driver takes its time.
            let started = *waited.get_or_insert_with(Instant::now);
            let waits = self.renderer.uploading() || self.renderer.env_pending();
            let rgba = if waits { None } else { got.read() };
            if let Some(why) = self.fault.lock().unwrap_or_else(|p| p.into_inner()).clone() {
                return Err(why);
            }
            if !waits {
                return rgba.map(|p| reduced(&p, w, h)).ok_or_else(|| "the picture was not read back".into());
            }
            if started.elapsed() > BAKE_LIMIT {
                return Err("the picture never settled".into());
            }
            std::thread::sleep(TICK);
        }
    }

    /// Waits for the environment's light, asking for a panorama's again as the view may have asked for its own since.
    fn bake(&self, studio: &StudioLook) -> Result<(), String> {
        let started = Instant::now();
        loop {
            let ready = match studio.pano {
                Some(p) => {
                    studio_env::request_pano(p);
                    studio_env::pano_ready(p).is_some()
                }
                None => {
                    studio_env::request(studio.room);
                    studio_env::ready(studio.room).is_some()
                }
            };
            if ready {
                return Ok(());
            }
            if started.elapsed() > BAKE_LIMIT || (studio.pano.is_none() && studio_env::failed(studio.room)) {
                return Err("the environment's light was not baked".into());
            }
            std::thread::sleep(TICK);
        }
    }
}

fn device_of(adapter: &wgpu::Adapter, like: &wgpu::Device) -> Result<(wgpu::Device, wgpu::Queue), String> {
    let asked = adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("fundacad-stage"),
        required_features: like.features(),
        required_limits: like.limits(),
        memory_hints: wgpu::MemoryHints::MemoryUsage,
        ..Default::default()
    });
    answer(asked).map_err(|e| e.to_string())
}

fn answer<T>(asked: impl Future<Output = T>) -> T {
    let mut asked = std::pin::pin!(asked);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(got) = asked.as_mut().poll(&mut cx) {
            return got;
        }
        std::thread::sleep(TICK);
    }
}

fn turned_back(p: Vec3, by: f32) -> Vec3 {
    let (s, c) = by.sin_cos();
    Vec3::new(p.x * c + p.y * s, p.y * c - p.x * s, p.z)
}

/// The studio's lamps as the scene's lights, where they stand round a body in its own space, `grow` times the size.
fn lamps(shown: studio_ball::Subject, grow: f32) -> Vec<Light> {
    let own = |v: [f32; 3], drop: f32| {
        let p = turned_back(v.into(), shown.turn) - Vec3::Z * drop;
        p.to_array().map(f64::from)
    };
    let of = |l: fundacad_tracer::Lamp| Light {
        position: own(l.position, shown.height * grow),
        direction: own(l.direction, 0.0),
        size: l.size.map(f64::from),
        power: f64::from(l.power * studio_ball::EXPOSURE),
        color: look::srgb(l.color),
        ..Light::new(Kind::Area, "", "")
    };
    stage_surround::lamps().into_iter().map(|l| of(studio_ball::grown_lamp(l, grow))).collect()
}

/// A picture drawn [`FINER`] times `w` by `h`, at that size.
fn reduced(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
    let (w, h, k) = (w as usize, h as usize, FINER as usize);
    let mut out = Vec::with_capacity(w * h * 4);
    for i in 0..w * h * 4 {
        let (x, y, c) = (i / 4 % w, i / 4 / w, i % 4);
        let spots = (0..k * k).map(|s| ((y * k + s / k) * w * k + x * k + s % k) * 4 + c);
        out.push((spots.map(|at| u32::from(rgba[at])).sum::<u32>() / (k * k) as u32) as u8);
    }
    out
}

/// The triangles of `m` whose first vertex `keep` takes, unwelded.
fn triangles(m: &Mesh, keep: impl Fn(usize) -> bool) -> Mesh {
    let mut out = Mesh::default();
    for t in m.indices.chunks_exact(3).filter(|t| keep(t[0] as usize)) {
        for &i in t {
            out.indices.push(out.positions.len() as u32);
            out.positions.push(m.positions[i as usize]);
            out.normals.push(m.normals[i as usize]);
        }
    }
    out
}

/// `m` as a body of the scene with every point through `place`, which turns and moves alone.
fn body(id: &str, m: &Mesh, place: impl Fn(Vec3) -> Vec3) -> Arc<Body> {
    let origin = place(Vec3::ZERO);
    let normal = |n: &[f32; 3]| (place((*n).into()) - origin).to_array();
    Arc::new(Body {
        id: id.into(),
        positions: m.positions.iter().flat_map(|p| place((*p).into()).to_array()).collect(),
        normals: Some(m.normals.iter().flat_map(normal).collect()),
        indices: m.indices.clone(),
        face_ids: if m.faces.is_empty() { vec![0; m.indices.len() / 3] } else { m.faces.clone() },
        face_owners: vec![Some(id.into())],
        ..Default::default()
    })
}

/// The object of the material pictures as a mirror for what stands around, a satin ball for the light's direction and
/// softness, a coated one for color.
fn place_bodies() -> Vec<Arc<Body>> {
    let ball = |id: &str, r: f32, at: [f32; 3]| {
        body(id, &fundacad_tracer::selfcheck::sphere(r, 96, 48), |p| p + Vec3::from(at))
    };
    vec![
        body("table", &table(34.0, 2.0), |p| p),
        body(studio_ball::SUBJECT_ID, &studio_ball::mesh(studio_ball::SUBJECT.key), |p| p + Vec3::new(0.0, 2.0, 10.0)),
        ball("satin", 6.0, [-18.6, -4.5, 6.0]),
        ball("gloss", 6.0, [18.6, -4.5, 6.0]),
    ]
}

fn place_finishes() -> Vec<Finish> {
    let of = |rgb, metallic, roughness| Finish { metallic, roughness, ..Finish::plain(rgb) };
    let coral = Finish { coat_weight: 1.0, coat_roughness: 0.03, ..of(0xe0492f, 0.0, 0.35) };
    vec![of(0x9a9da2, 0.0, 0.6), of(0xf4f5f6, 1.0, 0.03), of(0xb4b8bd, 0.0, 0.5), coral]
}

fn place_camera() -> Camera {
    let (yaw, pitch) = (-std::f32::consts::FRAC_PI_2, 9.0f32.to_radians());
    Camera { target: Vec3::Z * 8.4, yaw, pitch, distance: 62.0 }
}

/// A round table top of radius `r` with its top at 0 and its rim rounded by half its `thick`ness.
fn table(r: f32, thick: f32) -> Mesh {
    const AROUND: u32 = 128;
    const RIM: u32 = 8;
    let half = thick * 0.5;
    let rim = (0..=RIM).map(|i| {
        let (s, c) = (std::f32::consts::PI * i as f32 / RIM as f32).sin_cos();
        ([r - half + half * s, half * c - half], [s, c])
    });
    let ring: Vec<_> =
        [([0.0, 0.0], [0.0, 1.0])].into_iter().chain(rim).chain([([0.0, -thick], [0.0, -1.0])]).collect();
    let mut m = Mesh::default();
    for i in 0..=AROUND {
        let (s, c) = (std::f32::consts::TAU * i as f32 / AROUND as f32).sin_cos();
        for ([r, z], [nr, nz]) in &ring {
            m.positions.push([r * c, r * s, *z]);
            m.normals.push([nr * c, nr * s, *nz]);
        }
    }
    let n = ring.len() as u32;
    for i in 0..AROUND {
        for j in 0..n - 1 {
            let (a, b) = (i * n + j, (i + 1) * n + j);
            if j > 0 {
                m.indices.extend([a, a + 1, b]);
            }
            if j < n - 2 {
                m.indices.extend([b, a + 1, b + 1]);
            }
        }
    }
    m
}
