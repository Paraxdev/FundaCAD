//! The page's traced material (materials.ts traceMaterialFrom, the P3 mapping) packed for the GPU. A baked procedural
//! slot arrives white from the mirror, its roughness offset applied and its colour in the vertex colours.

use crate::lobes::COAT_IOR;
use serde::Deserialize;

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PageMaterial {
    pub color: Option<[f32; 3]>,
    pub emissive: Option<[f32; 3]>,
    pub emissive_intensity: Option<f32>,
    pub metalness: Option<f32>,
    pub roughness: Option<f32>,
    pub transmission: Option<f32>,
    pub ior: Option<f32>,
    pub attenuation_color: Option<[f32; 3]>,
    pub attenuation_distance: Option<f32>,
    pub dispersion: Option<f32>,
    pub specular_color: Option<[f32; 3]>,
    pub specular_intensity: Option<f32>,
    pub sheen: Option<f32>,
    pub sheen_color: Option<[f32; 3]>,
    /// The sheen's color is half way from the color under it to white wherever a graph or a picture changes that one.
    pub sheen_of_base: bool,
    pub sheen_roughness: Option<f32>,
    pub clearcoat: Option<f32>,
    pub clearcoat_roughness: Option<f32>,
    pub clearcoat_ior: Option<f32>,
    /// What the coat's color leaves of light that goes straight in and out of it.
    pub clearcoat_color: Option<[f32; 3]>,
    /// How far the highlight is stretched, 0 for round, and the turn of the stretch in radians.
    pub anisotropy: Option<f32>,
    pub anisotropy_rotation: Option<f32>,
    pub diffuse_roughness: Option<f32>,
    /// A thin film on the surface under the coat, in nm, and its index of refraction.
    pub iridescence_thickness: Option<f32>,
    pub iridescence_ior: Option<f32>,
    pub opacity: Option<f32>,
    /// The Principled subsurface weight, its radius per channel and the scale the radius is multiplied by, in world units.
    pub subsurface: Option<f32>,
    pub subsurface_radius: Option<[f32; 3]>,
    pub subsurface_scale: Option<f32>,
    /// Which way light goes on where it scatters inside, 1 forward and -1 back.
    pub subsurface_direction: Option<f32>,
    /// A sheet with no inside: light passes straight through, tinted by the colour, and is not refracted or absorbed.
    pub thin_walled: bool,
    pub vertex_colors: bool,
    /// Glows to the camera and is left out of the light table.
    pub no_light: bool,
    #[serde(skip)]
    pub printed: Printed,
    /// The material graph's program for graph.wgsl, empty for none.
    #[serde(skip)]
    pub graph: Vec<[f32; 4]>,
}

/// Whether the surface shows the lines of a print, laid as `Look::print` says.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Printed {
    #[default]
    No,
    Lines,
    /// The lines and the finish of the plastic in place of the material's.
    Plastic,
}

pub const FILM_IOR: f32 = 1.33;

pub const FLAG_SOLID: u32 = 1;
pub const FLAG_VERTEX_COLORS: u32 = 2;
/// An emitter left out of the light table, the page's userData.noLight.
pub const FLAG_NO_LIGHT: u32 = 4;
pub const FLAG_THIN: u32 = 8;
/// Glass whose clearness or roughness a node graph varies.
pub const FLAG_DRIVEN_GLASS: u32 = 16;
pub const FLAG_SHEEN_OF_BASE: u32 = 32;
pub const FLAG_PRINTED: u32 = 64;
pub const FLAG_PLASTIC: u32 = 128;

/// How far scattering may lean one way: past it a walk takes too many steps.
pub const MAX_LEAN: f32 = 0.9;
/// The first of the graph's slots for the inputs of `GpuMaterial::lobed`.
pub const LOBE_SLOT: u32 = 10;

/// Twelve vec4s, 192 bytes, the layout the shader's `Mat` struct reads.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuMaterial {
    /// rgb, opacity
    pub base: [f32; 4],
    /// rgb already times intensity, w = flags as bits
    pub emission: [f32; 4],
    /// metalness, roughness, transmission, ior
    pub pbr: [f32; 4],
    /// rgb, distance (f32::INFINITY when it does not absorb)
    pub attenuation: [f32; 4],
    /// clearcoat, clearcoat roughness, dispersion, specular intensity
    pub coat: [f32; 4],
    /// specular colour rgb, sheen
    pub specular: [f32; 4],
    /// sheen colour rgb, sheen roughness
    pub sheen: [f32; 4],
    /// subsurface weight, then its radius per channel already times the scale
    pub subsurface: [f32; 4],
    /// a thin film's thickness in nm, 0 for none, its index of refraction, the subsurface scale, then 1 when the graph
    /// drives the emission
    pub film: [f32; 4],
    /// the graph program's first row in the material buffer as bits, 1 when it has one
    pub graph: [f32; 4],
    /// anisotropy, its turn, the diffuse roughness, the subsurface direction
    pub lobes: [f32; 4],
    /// the coat's color rgb, its index of refraction
    pub dye: [f32; 4],
}

/// The inputs a material's graph feeds of those that make glass or roughen it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Fed {
    pub glass: bool,
    pub metal: bool,
    pub rough: bool,
    pub coat: bool,
}

impl GpuMaterial {
    pub fn flags(&self) -> u32 {
        self.emission[3].to_bits()
    }
    /// It needs the kernel that samples the lights at rough glass and knows thin films.
    pub fn rich(&self) -> bool {
        self.rich_with(Fed::default())
    }
    /// As `rich`, with a graph that feeds `fed` over the numbers.
    pub(crate) fn rich_with(&self, fed: Fed) -> bool {
        let rough = |r: f32| r * r >= 1e-3;
        let glass = fed.glass || self.pbr[2] > 0.0 && (self.pbr[0] < 1.0 || fed.metal);
        let coat = self.coat[0] > 0.0 || fed.coat;
        self.film[0] > 0.0 || glass && (fed.rough || rough(self.pbr[1]) || (coat && rough(self.coat[1])))
    }
    /// It needs the kernel that knows the lobes of lobes.wgsl.
    pub fn lobed(&self) -> bool {
        let sheen = self.specular[3] > 0.0 && self.sheen[..3].iter().any(|c| *c > 0.0);
        let coat = self.coat[0] > 0.0 && (self.dye != PLAIN_DYE);
        let leans = self.subsurface[0] > 0.0 && self.lobes[3].abs() > 1e-3;
        sheen || coat || leans || self.lobes[0] > 0.0 || self.lobes[2] > 0.0
    }
    pub fn emits(&self) -> bool {
        self.emission[..3].iter().any(|c| *c > 0.0)
    }
    /// The luminance its triangles enter the light table with, 0 for none.
    pub fn light_power(&self) -> f32 {
        if self.flags() & FLAG_NO_LIGHT != 0 {
            return 0.0;
        }
        (0.2126 * self.emission[0] + 0.7152 * self.emission[1] + 0.0722 * self.emission[2]).max(0.0)
    }
    /// The shader's albedo: the base colour times the interpolated vertex
    /// colour when the body carries paint or a bake.
    pub fn albedo(&self, vertex: Option<[f32; 3]>) -> [f32; 3] {
        let v = match vertex {
            Some(v) if self.flags() & FLAG_VERTEX_COLORS != 0 => v,
            _ => [1.0; 3],
        };
        [self.base[0] * v[0], self.base[1] * v[1], self.base[2] * v[2]]
    }
}

const PLAIN_DYE: [f32; 4] = [1.0, 1.0, 1.0, COAT_IOR];

pub fn pack_material(m: &PageMaterial) -> GpuMaterial {
    let color = m.color.unwrap_or([1.0; 3]);
    let k = m.emissive_intensity.unwrap_or(1.0);
    let e = m.emissive.unwrap_or([0.0; 3]).map(|c| c * k);
    let transmission = m.transmission.unwrap_or(0.0);
    let mut flags = 0;
    if m.thin_walled {
        flags |= FLAG_THIN;
    } else if transmission > 0.0 {
        flags |= FLAG_SOLID;
    }
    if m.vertex_colors {
        flags |= FLAG_VERTEX_COLORS;
    }
    if m.no_light {
        flags |= FLAG_NO_LIGHT;
    }
    if m.sheen_of_base {
        flags |= FLAG_SHEEN_OF_BASE;
    }
    flags |= match m.printed {
        Printed::No => 0,
        Printed::Lines => FLAG_PRINTED,
        Printed::Plastic => FLAG_PRINTED | FLAG_PLASTIC,
    };
    let dist = match m.attenuation_distance {
        Some(d) if d > 0.0 => d,
        _ => f32::INFINITY,
    };
    let att = m.attenuation_color.unwrap_or([1.0; 3]);
    let spec = m.specular_color.unwrap_or([1.0; 3]);
    let sheen = m.sheen_color.unwrap_or([0.0; 3]);
    GpuMaterial {
        base: [color[0], color[1], color[2], m.opacity.unwrap_or(1.0)],
        emission: [e[0], e[1], e[2], f32::from_bits(flags)],
        pbr: [m.metalness.unwrap_or(0.0), m.roughness.unwrap_or(0.5), transmission, m.ior.unwrap_or(1.5)],
        attenuation: [att[0], att[1], att[2], dist],
        coat: [
            m.clearcoat.unwrap_or(0.0),
            m.clearcoat_roughness.unwrap_or(0.0),
            m.dispersion.unwrap_or(0.0),
            m.specular_intensity.unwrap_or(1.0),
        ],
        specular: [spec[0], spec[1], spec[2], m.sheen.unwrap_or(0.0)],
        sheen: [sheen[0], sheen[1], sheen[2], m.sheen_roughness.unwrap_or(1.0)],
        subsurface: subsurface_row(m),
        film: {
            let [nm, ior] = match m.iridescence_thickness {
                Some(nm) if nm > 0.0 => [nm, m.iridescence_ior.unwrap_or(FILM_IOR).max(1.0)],
                _ => [0.0; 2],
            };
            [nm, ior, m.subsurface_scale.unwrap_or(1.0).max(0.0), 0.0]
        },
        graph: [0.0; 4],
        lobes: [
            m.anisotropy.unwrap_or(0.0).clamp(0.0, 1.0),
            m.anisotropy_rotation.unwrap_or(0.0),
            m.diffuse_roughness.unwrap_or(0.0).clamp(0.0, 1.0),
            m.subsurface_direction.unwrap_or(0.0).clamp(-MAX_LEAN, MAX_LEAN),
        ],
        dye: {
            let [r, g, b] = m.clearcoat_color.unwrap_or([1.0; 3]).map(|c| c.clamp(0.0, 1.0));
            [r, g, b, m.clearcoat_ior.unwrap_or(COAT_IOR).clamp(1.0, 3.0)]
        },
    }
}

fn subsurface_row(m: &PageMaterial) -> [f32; 4] {
    let w = m.subsurface.unwrap_or(0.0).clamp(0.0, 1.0);
    let k = m.subsurface_scale.unwrap_or(1.0).max(0.0);
    let r = m.subsurface_radius.unwrap_or([1.0, 0.2, 0.1]).map(|c| (c * k).max(1e-4));
    if w <= 0.0 {
        return [0.0; 4];
    }
    [w, r[0], r[1], r[2]]
}

/// A three.js geometry group: `start` and `count` count indices.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
pub struct Group {
    pub start: u32,
    pub count: u32,
    pub slot: u32,
}

/// The material slot of every triangle; one not inside a group takes slot 0
/// like three draws it with the first material.
pub fn tri_slots(groups: &[Group], tri_count: usize) -> Vec<u32> {
    let mut out = vec![0; tri_count];
    for g in groups {
        let lo = (g.start / 3) as usize;
        let hi = ((g.start + g.count) / 3) as usize;
        for s in out.iter_mut().take(hi.min(tri_count)).skip(lo) {
            *s = g.slot;
        }
    }
    out
}
