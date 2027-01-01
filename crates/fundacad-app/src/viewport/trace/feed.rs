//! FundaCAD 2's scene, camera and look as the tracer takes them, after FundaCAD 1's nativeScene.ts.

use super::rooms::{self, linear};
use crate::viewport::camera::Camera as ViewCamera;
use crate::viewport::lights::Flags;
use crate::viewport::material::{sheen_color, Finish};
use crate::viewport::scene::Body;
use fundacad_tracer::{
    Bloom, BodyDesc, Camera, Group, Lens, LightDesc, Lights, Look, Mesh, Ortho, PageMaterial, Printed,
};

/// FundaCAD 1's render.ts BASE_COLOR and FINISH, the plain body's material.
pub const BODY_COLOR: u32 = 0x9aa7b4;
pub const METALNESS: f32 = 0.1;
pub const ROUGHNESS: f32 = 0.55;

pub const KEY_INTENSITY: f32 = 2.0;
pub const FILL_INTENSITY: f32 = 0.6;
pub const SUN_ANGULAR_RADIUS: f32 = 1.0;

fn unit(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-12);
    v.map(|x| x / n)
}

pub fn fill_direction() -> [f32; 3] {
    unit([-50.0, 40.0, 20.0])
}

pub type Faces = Vec<(u32, Finish)>;

/// A mesh is built once per key, so a body's etag is in it, and the faces dressed apart since they are its groups.
pub fn mesh_key(b: &Body, faces: &[(u32, Finish)]) -> String {
    let mut key = format!("{}@{}", b.id, b.etag);
    if !faces.is_empty() {
        let ids: Vec<String> = faces.iter().map(|(f, _)| f.to_string()).collect();
        key = format!("{key}#{}", ids.join(","));
    }
    key
}

/// The triangles of each dressed face drawn with its own material, slot 0 the body's and face `faces[k]` slot k + 1.
fn groups_of(b: &Body, faces: &[(u32, Finish)]) -> Vec<Group> {
    let tris = b.indices.len() / 3;
    let mut out: Vec<Group> = vec![];
    for t in 0..tris {
        let face = b.face_ids.get(t).copied().unwrap_or(t as u32);
        let slot = faces.iter().position(|(f, _)| *f == face).map_or(0, |k| k as u32 + 1);
        match out.last_mut() {
            Some(g) if g.slot == slot => g.count += 3,
            _ => out.push(Group { start: t as u32 * 3, count: 3, slot }),
        }
    }
    if out.is_empty() {
        out.push(Group { start: 0, count: 0, slot: 0 });
    }
    out
}

pub fn body_desc(b: &Body, finish: Option<&Finish>, flags: Flags, faces: &[(u32, Finish)]) -> BodyDesc {
    let mut matrix = [0.0; 16];
    for i in 0..4 {
        matrix[i * 5] = 1.0;
    }
    BodyDesc {
        id: b.id.clone(),
        key: mesh_key(b, faces),
        matrix,
        visible: true,
        materials: std::iter::once(page_material(finish))
            .chain(faces.iter().map(|(_, f)| page_material(Some(f))))
            .collect(),
        cast_shadow: flags.cast_shadow,
        receive_shadow: flags.receive_shadow,
        camera: flags.camera,
        holdout: flags.holdout,
        near: None,
    }
}

/// pathtrace/materials.ts traceMaterialFrom over the finish bodyFinish.ts gives the body's three material.
pub fn page_material(finish: Option<&Finish>) -> PageMaterial {
    let Some(f) = finish else {
        return PageMaterial {
            color: Some(linear(BODY_COLOR)),
            metalness: Some(METALNESS),
            roughness: Some(ROUGHNESS),
            ..Default::default()
        };
    };
    let f = &*f.averaged();
    let color = linear(f.base_color);
    let light = f.graph.1.mean(crate::viewport::shader_mean::GLOW);
    let glow = f.emission_strength > 0.0;
    let transmissive = f.transmission_weight > 0.0;
    let absorbs = transmissive && f.absorption_distance > 0.0;
    let subsurface = f.subsurface_weight > 0.0;
    let sheen = f.sheen_weight > 0.0;
    PageMaterial {
        color: Some(color),
        metalness: Some(f.metallic),
        roughness: Some(f.roughness),
        transmission: transmissive.then_some(f.transmission_weight),
        ior: Some(f.ior),
        dispersion: (transmissive && f.dispersion > 0.0).then_some(f.dispersion),
        attenuation_color: absorbs.then(|| linear(f.absorption_color)),
        attenuation_distance: absorbs.then_some(f.absorption_distance),
        clearcoat: (f.coat_weight > 0.0).then_some(f.coat_weight),
        clearcoat_roughness: (f.coat_weight > 0.0).then_some(f.coat_roughness),
        clearcoat_ior: (f.coat_weight > 0.0).then_some(f.coat_ior),
        clearcoat_color: (f.coat_weight > 0.0).then(|| linear(f.coat_color)),
        specular_intensity: (f.specular_weight < 1.0).then_some(f.specular_weight),
        specular_color: (f.specular_color != 0xffffff).then(|| linear(f.specular_color)),
        anisotropy: (f.anisotropy > 0.0).then_some(f.anisotropy),
        anisotropy_rotation: (f.anisotropy > 0.0).then_some(f.anisotropy_rotation.to_radians()),
        sheen: sheen.then_some(f.sheen_weight),
        sheen_color: sheen.then(|| sheen_color(f)),
        sheen_of_base: sheen && f.sheen_color.is_none(),
        sheen_roughness: sheen.then_some(f.sheen_roughness),
        diffuse_roughness: (f.diffuse_roughness > 0.0).then_some(f.diffuse_roughness),
        iridescence_thickness: (f.film_thickness > 0.0).then_some(f.film_thickness),
        iridescence_ior: (f.film_thickness > 0.0).then_some(f.film_ior),
        opacity: (f.alpha < 1.0).then_some(f.alpha),
        emissive: glow.then_some(light.unwrap_or(color)),
        emissive_intensity: glow.then_some(if light.is_some() { 1.0 } else { f.emission_strength }),
        subsurface: subsurface.then_some(f.subsurface_weight),
        subsurface_radius: subsurface.then_some(f.subsurface_radius),
        subsurface_scale: subsurface.then_some(f.subsurface_scale),
        subsurface_direction: subsurface.then_some(f.subsurface_direction),
        thin_walled: f.thin_walled,
        no_light: glow && !f.casts_light,
        graph: f.graph.used().to_vec(),
        ..Default::default()
    }
}

/// The Printed look on a body's materials: a picked one keeps its finish, else the body reads as PLA.
pub fn print(materials: &mut [PageMaterial], worn: bool) {
    for (i, m) in materials.iter_mut().enumerate() {
        m.printed = if i == 0 && !worn { Printed::Plastic } else { Printed::Lines };
    }
}

/// The body's triangles, split per triangle with its flat normal where the mesh sent none, as the viewport draws it.
pub fn mesh_of(b: &Body, faces: &[(u32, Finish)]) -> Mesh {
    let tris = b.indices.len() / 3;
    let group = match faces {
        [] => vec![Group { start: 0, count: tris as u32 * 3, slot: 0 }],
        _ => groups_of(b, faces),
    };
    let faces = b.face_ids.get(..tris).map_or_else(Vec::new, <[u32]>::to_vec);
    let at = |v: u32| {
        let i = v as usize * 3;
        [b.positions[i], b.positions[i + 1], b.positions[i + 2]]
    };
    let carried = b.uvs.as_ref().filter(|t| t.len() / 2 == b.positions.len() / 3);
    if let Some(n) = b.normals.as_ref().filter(|n| n.len() == b.positions.len()) {
        return Mesh {
            positions: b.positions.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect(),
            normals: n.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect(),
            indices: b.indices[..tris * 3].to_vec(),
            groups: group,
            colors: None,
            faces,
            relief: None,
            uvs: carried.map(|t| t.as_chunks().0.to_vec()),
        };
    }
    let mut positions = Vec::with_capacity(tris * 3);
    let mut normals = Vec::with_capacity(tris * 3);
    for tri in b.indices.chunks_exact(3) {
        let [a, p, q] = [at(tri[0]), at(tri[1]), at(tri[2])];
        let e1 = [p[0] - a[0], p[1] - a[1], p[2] - a[2]];
        let e2 = [q[0] - a[0], q[1] - a[1], q[2] - a[2]];
        let n = unit([e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]]);
        positions.extend([a, p, q]);
        normals.extend([n; 3]);
    }
    let indices = (0..positions.len() as u32).collect();
    let uvs =
        carried.map(|t| b.indices[..tris * 3].iter().map(|&v| [t[v as usize * 2], t[v as usize * 2 + 1]]).collect());
    Mesh { indices, positions, normals, groups: group, colors: None, faces, relief: None, uvs }
}

/// The view as the tracer frames it. An orthographic view starts its rays as far behind the eye as the viewport
/// draws, so content behind the eye is not cut off.
pub fn camera_of(cam: &ViewCamera, aspect: f32) -> Camera {
    let view = cam.view();
    let up = view.row(1).truncate();
    let fwd = -view.row(2).truncate();
    let mut eye = cam.eye();
    let ortho = cam.ortho_now().then(|| {
        let back = crate::viewport::clip::ortho_ray_back(cam, aspect);
        eye -= fwd * back;
        Ortho { half_height: cam.half_height(), back }
    });
    Camera {
        eye: eye.into(),
        target: (eye + fwd * cam.distance.max(1e-6)).into(),
        up: up.into(),
        fov: crate::viewport::camera::fov_y().to_degrees(),
        ortho,
        lens: None,
    }
}

/// pathtrace/camera.ts lensFor: a thin lens focused at the orbit target, sized so the traced blur matches the
/// Realtime bokeh's, None with no blur or on a straight-on view, which has no lens.
pub fn lens_of(cam: &ViewCamera, aspect: f32, f_stop: f32, focus_blur: f32) -> Option<Lens> {
    let focus = cam.distance;
    if cam.ortho_now() || focus_blur <= 0.0 || focus <= 0.0 || f_stop <= 0.0 {
        return None;
    }
    let half_width = (crate::viewport::camera::fov_y() / 2.0).tan() * aspect;
    let slope = 0.4 * (0.006 / f_stop) * 2.0 * focus * focus * half_width;
    let cap = 3.0 * 0.4 * 0.012 * focus_blur * 2.0 * focus * half_width;
    Some(Lens { focus_distance: focus, aperture_radius: slope.min(cap) })
}

const START: f32 = 0.8 - 0.04;
const DESATURATION: f32 = 0.15;

/// FundaCAD 1's composerColor.ts inverseNeutral: the linear colour the Neutral tone map shows as `y`.
pub fn inverse_neutral(y: [f32; 3]) -> [f32; 3] {
    let mut pre = y.map(|v| v.max(0.0));
    let new_peak = pre[0].max(pre[1]).max(pre[2]).min(0.999);
    if new_peak >= START {
        let d = 1.0 - START;
        let peak = d * d / (1.0 - new_peak) - d + START;
        let g = 1.0 - 1.0 / (DESATURATION * (peak - new_peak) + 1.0);
        pre = pre.map(|v| (((v.min(new_peak) - new_peak * g) / (1.0 - g)) * peak / new_peak).max(0.0));
    }
    let m = pre[0].min(pre[1]).min(pre[2]);
    let xm = if m < 0.04 { (m / 6.25).sqrt() } else { m + 0.04 };
    pre.map(|v| v + (xm - m))
}

/// The viewport background, sRGB, as the linear colour traced misses show.
pub fn background_of(srgb: [u8; 3]) -> [f32; 3] {
    inverse_neutral(linear(u32::from_be_bytes([0, srgb[0], srgb[1], srgb[2]])))
}

/// How the environment takes part: its turn in degrees, whether it shows behind the model, and whether it is an
/// imported panorama, which lights alone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Env {
    pub turn: f32,
    pub behind: bool,
    pub alone: bool,
}

impl Env {
    pub fn of(p: &super::TracePrefs) -> Self {
        let pano = p.pano.filter(|l| crate::viewport::panorama::held(l.id).is_some());
        Env { turn: pano.map_or(p.turn, |l| l.turn), behind: p.behind, alone: pano.is_some() }
    }
}

/// FundaCAD 1's light rig at `brightness`: the key light toward `key` and the fill, the hemisphere folded into the
/// environment.
pub fn look_of(
    brightness: f32,
    key: [f32; 3],
    background: [f32; 3],
    floor: Option<crate::viewport::studio_look::Floor>,
    lamps: fundacad_tracer::Lamps,
    env: Env,
) -> Look {
    let light =
        |direction, k: f32| LightDesc { direction, color: [k * brightness; 3], angular_radius: SUN_ANGULAR_RADIUS };
    let key = light(key, KEY_INTENSITY);
    Look {
        sky_top: background,
        sky_bottom: background,
        env_intensity: brightness,
        sun_dir: key.direction,
        sun_color: key.color,
        exposure: 1.0,
        // An imported panorama lights on its own, as in the Realtime view and FundaCAD 1's hdrAlone.
        lights: Some(if env.alone {
            Lights::new(&[])
        } else {
            Lights::new(&[key, light(fill_direction(), FILL_INTENSITY)])
        }),
        background: Some(background),
        env_turn: env.turn,
        environment_behind: env.behind,
        ground: floor.map(|f| fundacad_tracer::Ground {
            mode: fundacad_tracer::GroundMode::Shadow,
            z: f.z,
            centre: f.centre,
            extent: f.extent,
            albedo: 0.0,
        }),
        lamps,
        ..Look::default()
    }
}

/// `look` with the Experimental bounces and firefly clamps, as FundaCAD 1's traceLook.
pub fn traced_look(look: Look, limits: &super::limits::Limits) -> Look {
    Look {
        bounces: limits.bounces,
        firefly: limits.firefly,
        firefly_direct: limits.firefly_direct,
        diffuse_bounces: limits.diffuse_bounces,
        glossy_bounces: limits.glossy_bounces,
        transmission_bounces: limits.transmission_bounces,
        roulette_start: limits.roulette_start,
        seed: limits.seed,
        random_pattern: limits.random_pattern,
        ..look
    }
}

pub const DEFAULT_BLOOM: f32 = 0.4;

/// FundaCAD 1's tracePost.ts: the bloom at `amount`, None when it would show nothing. renderPrefs.ts bloomWanted
/// runs it under its threshold only while a body is `bloomable` (materials.ts isShiny), and never on the background.
pub fn bloom_of(amount: f32, background: [f32; 3], width: u32, height: u32, bloomable: bool) -> Option<Bloom> {
    let b = settings(amount, background, width, height)?;
    (bloomable || 2.0 - 1.2 * amount.clamp(0.0, 1.0) < 1.0).then_some(b)
}

/// scene.ts maskBloom: the realtime bloom reads only faces with Emission, so it runs whenever one is drawn.
pub fn realtime_bloom_of(amount: f32, background: [f32; 3], width: u32, height: u32, glows: bool) -> Option<Bloom> {
    settings(amount, background, width, height).filter(|_| glows)
}

/// renderPrefs.ts bloomSettings, its threshold held over the background as composerColor.ts thresholdAboveGround.
fn settings(amount: f32, background: [f32; 3], width: u32, height: u32) -> Option<Bloom> {
    let a = amount.clamp(0.0, 1.0);
    if a <= 0.0 {
        return None;
    }
    let luma = 0.2126729 * background[0] + 0.7151522 * background[1] + 0.072175 * background[2];
    Some(Bloom {
        strength: 0.7 * a * a,
        radius: 0.3 + 0.3 * a,
        threshold: (2.0 - 1.2 * a).max(luma + 0.05),
        side: (width.max(height) as f32 / 2.0).round().clamp(1.0, 1920.0) as u32,
    })
}

/// The largest finite half float, what a bright sun texel is held to so the tracer's tables stay finite.
pub const MAX_HALF: f32 = 65504.0;

/// The room, or the imported panorama that lights in its place, unturned, and whether it shows behind the model.
pub type Lighting = (rooms::Room, Option<crate::viewport::panorama::PanoLook>, bool);

pub fn environment_of((room, pano, show): Lighting) -> fundacad_tracer::Environment {
    use crate::viewport::panorama::{self, PanoLook};
    use fundacad_tracer::env::{self, Environment, Up};
    let held = pano.and_then(|p| Some((p, panorama::held(p.id)?)));
    let shown;
    let (p, look, key) = match &held {
        Some((look, h)) => (&h.full, *look, format!("pano|{:016x}|{}", look.id, look.exposure)),
        None if show => {
            shown = panorama::of_room(room);
            (&*shown, PanoLook { id: 0, turn: 0.0, exposure: 0.0 }, format!("{}|hemi|shown", room.id()))
        }
        None => return rooms::environment(room),
    };
    Environment::from_rgb(&key, p.width, p.height, Up::Z, |col, row| {
        let d = env::direction(Up::Z, (col as f32 + 0.5) / p.width as f32, (row as f32 + 0.5) / p.height as f32);
        panorama::radiance(p, look, d.into()).map(|c| c.min(MAX_HALF))
    })
}

/// Bands are whole rows, so a coarse grid that takes in the last row and column finds them.
const ALPHA_GRID: u32 = 8;

/// FundaCAD 1's everyPixelSampled: the tracer writes alpha 0 where no sample landed, so a frame holding any is
/// dropped rather than shown with black bands.
pub fn every_pixel_sampled(pixels: &[u8], width: u32, height: u32) -> bool {
    let at = |k: u32, n: u32| ((k * n.saturating_sub(1)) as f32 / (ALPHA_GRID - 1) as f32).round() as u32;
    (0..ALPHA_GRID).all(|j| {
        let row = at(j, height);
        (0..ALPHA_GRID).all(|i| pixels.get(((row * width + at(i, width)) * 4 + 3) as usize).is_some_and(|a| *a != 0))
    })
}
