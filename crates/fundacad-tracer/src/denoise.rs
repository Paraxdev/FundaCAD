//! The denoise at the sample cap on a worker thread, tone mapped with resolve.wgsl's curve: Open Image Denoise when it
//! is installed, the edge aware a-trous filter otherwise.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    Off,
    #[default]
    Standard,
    High,
}

/// Khronos PBR Neutral, as resolve.wgsl.
fn neutral(c: [f32; 3]) -> [f32; 3] {
    let start = 0.8 - 0.04;
    let x = c[0].min(c[1]).min(c[2]);
    let off = if x < 0.08 { x - 6.25 * x * x } else { 0.04 };
    let c = c.map(|v| v - off);
    let peak = c[0].max(c[1]).max(c[2]);
    if peak < start {
        return c;
    }
    let d = 1.0 - start;
    let np = 1.0 - d * d / (peak + d - start);
    let g = 1.0 - 1.0 / (0.15 * (peak - np) + 1.0);
    c.map(|v| {
        let v = v * np / peak;
        v + (np - v) * g
    })
}

fn srgb(v: f32) -> f32 {
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// A fixed threshold per pixel, shared by RGB so neutral gradients stay gray.
/// Match resolve.wgsl, including the wraparound of its unsigned arithmetic.
fn dither(i: u32) -> f32 {
    let s = i.wrapping_mul(747796405).wrapping_add(2891336453);
    let w = ((s >> ((s >> 28) + 4)) ^ s).wrapping_mul(277803737);
    (((w >> 22) ^ w) & 255) as f32 / 256.0 - 127.5 / 256.0
}

/// Exposed linear color to sRGB RGBA8, the way resolve.wgsl packs it.
pub fn tone_map(hdr: &[[f32; 3]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(hdr.len() * 4);
    for (i, &c) in hdr.iter().enumerate() {
        let offset = dither(i as u32);
        let c = neutral(c);
        for v in c {
            out.push((srgb(v.clamp(0.0, 1.0)).clamp(0.0, 1.0) * 255.0 + offset).round() as u8);
        }
        out.push(255);
    }
    out
}

pub struct Input {
    pub width: usize,
    pub height: usize,
    pub color: Vec<f32>,
    pub albedo: Vec<f32>,
    pub normal: Vec<f32>,
    /// View depth, 0 where no surface was hit.
    pub depth: Vec<f32>,
    /// The samples behind `color`, which set the filter's luminance stop.
    pub samples: u32,
    /// Per pixel the first sample's surface id, the first other id a sample met, the share of samples on the
    /// first and the mean squared exposed luminance, as trace.wgsl write_guides keeps them.
    pub surface: Option<Vec<[f32; 4]>>,
    /// The tracer's device for the FundaCAD denoise.
    pub gpu: Option<std::sync::Arc<crate::funda::Gpu>>,
}

/// What cleans the picture at the cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Denoiser {
    Oidn,
    Filter,
    Funda,
}

/// What Auto cleans the picture with.
pub fn active() -> Denoiser {
    active_for(Engine::Auto)
}

/// What `engine` cleans the picture with on a tracer, before any failure falls back.
pub fn active_for(engine: Engine) -> Denoiser {
    match engine {
        Engine::Filter => Denoiser::Filter,
        Engine::Funda => Denoiser::Funda,
        Engine::Oidn | Engine::Auto if crate::oidn::api().is_some() => Denoiser::Oidn,
        Engine::Oidn | Engine::Auto => Denoiser::Funda,
    }
}

/// Which denoiser cleans the picture: Auto takes Open Image Denoise when it is loaded, else the FundaCAD denoise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Engine {
    #[default]
    Auto,
    Filter,
    Oidn,
    Funda,
}

/// What steers the denoise beside the color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Guides {
    None,
    /// The surfaces' own color, keeping texture.
    Color,
    /// And their direction, keeping edges and relief.
    #[default]
    ColorNormal,
}

/// How the denoise runs beside its quality.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    pub engine: Engine,
    pub guides: Guides,
    /// 0 keeps the raw samples, 1 the denoised picture, between them a mix.
    pub strength: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning { engine: Engine::Auto, guides: Guides::ColorNormal, strength: 1.0 }
    }
}

/// The chosen denoiser; Open Image Denoise gives way to the FundaCAD denoise when it is missing or fails, and that
/// to the filter when no device runs it.
pub fn run(input: &Input, quality: Quality, tuning: Tuning) -> (Vec<f32>, Denoiser, Option<String>) {
    let plain;
    let input = match tuning.guides {
        Guides::ColorNormal => input,
        Guides::Color => {
            plain = without_normals(input);
            &plain
        }
        Guides::None => {
            plain = unguided(input);
            &plain
        }
    };
    let (c, by, note) = clean(input, quality, tuning);
    (blend(&input.color, c, tuning.strength), by, note)
}

fn clean(input: &Input, quality: Quality, tuning: Tuning) -> (Vec<f32>, Denoiser, Option<String>) {
    let mut note = None;
    if tuning.engine == Engine::Filter {
        return (crate::atrous::filter(input, input.samples), Denoiser::Filter, None);
    }
    if tuning.engine != Engine::Funda {
        match crate::oidn::api() {
            Some(api) => match api.denoise(input, quality, tuning.guides) {
                Ok(c) => return (c, Denoiser::Oidn, None),
                Err(e) => note = Some(e),
            },
            None if tuning.engine == Engine::Oidn => note = Some("Open Image Denoise is not installed".into()),
            None => {}
        }
    }
    match input.gpu.as_ref().map(|g| g.denoise(input, quality, crate::funda::Options::default())) {
        Some(Ok(c)) => return (c, Denoiser::Funda, note),
        Some(Err(e)) => note = note.or(Some(e)),
        None if tuning.engine == Engine::Funda => note = Some("the FundaCAD denoise needs the tracer's device".into()),
        None => {}
    }
    (crate::atrous::filter(input, input.samples), Denoiser::Filter, note)
}

/// The input with one normal everywhere, the albedo and the surfaces kept.
fn without_normals(input: &Input) -> Input {
    Input {
        width: input.width,
        height: input.height,
        color: input.color.clone(),
        albedo: input.albedo.clone(),
        normal: [0.0, 0.0, 1.0].repeat(input.width * input.height),
        depth: input.depth.clone(),
        samples: input.samples,
        surface: input.surface.clone(),
        gpu: input.gpu.clone(),
    }
}

/// The input with flat guides: a white albedo and one normal, so only colour and depth steer the filter.
fn unguided(input: &Input) -> Input {
    let n = input.width * input.height;
    Input {
        width: input.width,
        height: input.height,
        color: input.color.clone(),
        albedo: vec![1.0; n * 3],
        normal: [0.0, 0.0, 1.0].repeat(n),
        depth: input.depth.clone(),
        samples: input.samples,
        // One surface everywhere, the noise measure kept.
        surface: input.surface.as_ref().map(|s| s.iter().map(|g| [1.0, 1.0, 1.0, g[3]]).collect()),
        gpu: input.gpu.clone(),
    }
}

/// `clean` mixed back towards `raw` by `strength`.
pub fn blend(raw: &[f32], mut clean: Vec<f32>, strength: f32) -> Vec<f32> {
    let k = strength.clamp(0.0, 1.0);
    if k >= 1.0 || raw.len() != clean.len() {
        return clean;
    }
    for (c, r) in clean.iter_mut().zip(raw) {
        *c = r + (*c - r) * k;
    }
    clean
}
