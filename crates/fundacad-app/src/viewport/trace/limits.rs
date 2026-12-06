//! FundaCAD 1's Experimental limits (experimentalPrefs.ts) that the FundaCAD 2 tracer has a counterpart for, kept as
//! one object under `experimental` in settings.json holding only the fields changed from their defaults.

use crate::settings;
use fundacad_tracer::{Engine, Tuning};
use serde_json::{Map, Value};

pub const KEY: &str = "experimental";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// Samples per pixel where Path traced stops.
    pub sample_cap: u32,
    /// How many times a path bounces.
    pub bounces: u32,
    /// The luminance an indirect contribution is clamped to, 0 for no clamp.
    pub firefly: f32,
    /// The viewport trace against the view's device pixels, 0 for the automatic choice.
    pub trace_scale: f32,
    /// Bounces of each kind, each still under `bounces`.
    pub diffuse_bounces: u32,
    pub glossy_bounces: u32,
    pub transmission_bounces: u32,
    /// The luminance light straight from a light or after one bounce is clamped to, 0 for no clamp.
    pub firefly_direct: f32,
    /// The bounce from which dim paths may end at random.
    pub roulette_start: u32,
    /// How much of the denoised picture replaces the raw samples, 0 to 1.
    pub denoise_strength: f32,
    pub denoiser: Engine,
    /// Albedo and normal guide the denoise.
    pub denoise_guides: bool,
}

const MAX_BOUNCES: u32 = fundacad_tracer::MAX_BOUNCES;

pub const DEFAULT: Limits = Limits {
    sample_cap: super::state::CAP,
    bounces: 6,
    firefly: 10.0,
    trace_scale: 0.0,
    diffuse_bounces: MAX_BOUNCES,
    glossy_bounces: MAX_BOUNCES,
    transmission_bounces: MAX_BOUNCES,
    firefly_direct: 0.0,
    roulette_start: 3,
    denoise_strength: 1.0,
    denoiser: Engine::Auto,
    denoise_guides: true,
};

pub const DENOISER_KEY: &str = "denoiser";
pub const GUIDES_KEY: &str = "denoiseGuides";

impl Limits {
    pub fn tuning(&self) -> Tuning {
        Tuning { engine: self.denoiser, guides: self.denoise_guides, strength: self.denoise_strength }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    SampleCap,
    Bounces,
    Firefly,
    TraceScale,
    DiffuseBounces,
    GlossyBounces,
    TransmissionBounces,
    FireflyDirect,
    RouletteStart,
    DenoiseStrength,
}

impl Limit {
    pub const ALL: [Limit; 10] = [
        Limit::SampleCap,
        Limit::Bounces,
        Limit::Firefly,
        Limit::TraceScale,
        Limit::DiffuseBounces,
        Limit::GlossyBounces,
        Limit::TransmissionBounces,
        Limit::FireflyDirect,
        Limit::RouletteStart,
        Limit::DenoiseStrength,
    ];

    /// FundaCAD 1's field name, also the i18n key's.
    pub fn id(self) -> &'static str {
        match self {
            Limit::SampleCap => "sampleCap",
            Limit::Bounces => "bounces",
            Limit::Firefly => "firefly",
            Limit::TraceScale => "traceScale",
            Limit::DiffuseBounces => "diffuseBounces",
            Limit::GlossyBounces => "glossyBounces",
            Limit::TransmissionBounces => "transmissionBounces",
            Limit::FireflyDirect => "fireflyDirect",
            Limit::RouletteStart => "rouletteStart",
            Limit::DenoiseStrength => "denoiseStrength",
        }
    }

    /// FundaCAD 1's EXPERIMENTAL_RANGE, the trace scale stopping at 1 as FundaCAD 1's renderScaleFor did.
    pub fn range(self) -> (f64, f64) {
        match self {
            Limit::SampleCap => (1.0, 65536.0),
            Limit::Bounces => (1.0, 64.0),
            Limit::Firefly => (0.0, 1000.0),
            Limit::TraceScale => (0.0, 1.0),
            Limit::DiffuseBounces | Limit::GlossyBounces | Limit::TransmissionBounces => (0.0, MAX_BOUNCES as f64),
            Limit::FireflyDirect => (0.0, 1000.0),
            Limit::RouletteStart => (1.0, MAX_BOUNCES as f64),
            Limit::DenoiseStrength => (0.0, 1.0),
        }
    }

    fn whole(self) -> bool {
        matches!(
            self,
            Limit::SampleCap
                | Limit::Bounces
                | Limit::DiffuseBounces
                | Limit::GlossyBounces
                | Limit::TransmissionBounces
                | Limit::RouletteStart
        )
    }

    /// `v` clamped to the range, rounded for a count, None when it is not a finite number.
    pub fn narrow(self, v: f64) -> Option<f64> {
        if !v.is_finite() {
            return None;
        }
        let (lo, hi) = self.range();
        let v = v.clamp(lo, hi);
        Some(if self.whole() { v.round() } else { v })
    }

    pub fn get(self, l: &Limits) -> f64 {
        match self {
            Limit::SampleCap => l.sample_cap as f64,
            Limit::Bounces => l.bounces as f64,
            Limit::Firefly => l.firefly as f64,
            Limit::TraceScale => l.trace_scale as f64,
            Limit::DiffuseBounces => l.diffuse_bounces as f64,
            Limit::GlossyBounces => l.glossy_bounces as f64,
            Limit::TransmissionBounces => l.transmission_bounces as f64,
            Limit::FireflyDirect => l.firefly_direct as f64,
            Limit::RouletteStart => l.roulette_start as f64,
            Limit::DenoiseStrength => l.denoise_strength as f64,
        }
    }

    fn put(self, l: &mut Limits, v: f64) {
        match self {
            Limit::SampleCap => l.sample_cap = v as u32,
            Limit::Bounces => l.bounces = v as u32,
            Limit::Firefly => l.firefly = v as f32,
            Limit::TraceScale => l.trace_scale = v as f32,
            Limit::DiffuseBounces => l.diffuse_bounces = v as u32,
            Limit::GlossyBounces => l.glossy_bounces = v as u32,
            Limit::TransmissionBounces => l.transmission_bounces = v as u32,
            Limit::FireflyDirect => l.firefly_direct = v as f32,
            Limit::RouletteStart => l.roulette_start = v as u32,
            Limit::DenoiseStrength => l.denoise_strength = v as f32,
        }
    }

    /// The value as the field shows it, empty for an automatic trace scale.
    pub fn text(self, l: &Limits) -> String {
        let v = self.get(l);
        if self == Limit::TraceScale && v == 0.0 {
            return String::new();
        }
        // Every value is held as an f32 or a small count, so f32's shortest form never shows float noise.
        format!("{}", v as f32)
    }

    /// What was typed, read as FundaCAD 1's field did: empty is 0, which for the trace scale is Auto. A lone comma
    /// with one or two digits after it is a decimal comma, any other comma is too ambiguous to read.
    pub fn parse(self, s: &str) -> Option<f64> {
        let s = s.trim();
        let s = match s.split_once(',') {
            None => s.to_string(),
            Some((a, b)) if !s.contains('.') && !b.contains(',') && (1..3).contains(&b.len()) => format!("{a}.{b}"),
            Some(_) => return None,
        };
        if s.is_empty() {
            return Some(self.get(&DEFAULT));
        }
        s.parse::<f64>().ok().and_then(|v| self.narrow(v))
    }
}

/// Untrusted JSON narrowed field by field, a missing or garbage field left at its default.
pub fn from_value(v: Option<&Value>) -> Limits {
    let mut out = DEFAULT;
    let Some(Value::Object(o)) = v else { return out };
    for k in Limit::ALL {
        if let Some(n) = o.get(k.id()).and_then(Value::as_f64).and_then(|n| k.narrow(n)) {
            k.put(&mut out, n);
        }
    }
    if let Some(e) = o.get(DENOISER_KEY).and_then(|v| serde_json::from_value::<Engine>(v.clone()).ok()) {
        out.denoiser = e;
    }
    if let Some(g) = o.get(GUIDES_KEY).and_then(Value::as_bool) {
        out.denoise_guides = g;
    }
    out
}

/// The stored limits. Safe mode's store holds none, so it runs on the defaults as FundaCAD 1's did.
pub fn current() -> Limits {
    from_value(settings::read::<Value>(KEY).as_ref())
}

fn stored() -> Map<String, Value> {
    match settings::read::<Value>(KEY) {
        Some(Value::Object(o)) => o,
        _ => Map::new(),
    }
}

/// Stores `v` for `k`, narrowed, returning the value kept. Only a field changed from its default is kept, as
/// FundaCAD 1 stored them, and fields this build has no card for, such as FundaCAD 1's envWidth, stay as they were.
pub fn set(k: Limit, v: f64) -> Option<f64> {
    let v = k.narrow(v)?;
    let mut o = stored();
    if v == k.get(&DEFAULT) {
        o.remove(k.id());
    } else {
        let n = if k.whole() { serde_json::json!(v as u64) } else { serde_json::json!(v) };
        o.insert(k.id().to_string(), n);
    }
    settings::write(KEY, &Value::Object(o));
    Some(v)
}

/// Stores the denoiser, only when it is not the default.
pub fn set_denoiser(e: Engine) {
    let mut o = stored();
    if e == DEFAULT.denoiser {
        o.remove(DENOISER_KEY);
    } else {
        o.insert(DENOISER_KEY.to_string(), serde_json::json!(e));
    }
    settings::write(KEY, &Value::Object(o));
}

/// Stores whether the denoise takes the albedo and normal guides, only when it is not the default.
pub fn set_guides(on: bool) {
    let mut o = stored();
    if on == DEFAULT.denoise_guides {
        o.remove(GUIDES_KEY);
    } else {
        o.insert(GUIDES_KEY.to_string(), Value::Bool(on));
    }
    settings::write(KEY, &Value::Object(o));
}

/// What was typed into `k`'s field, stored when it reads as a value other than the current one. Returns the value
/// written.
pub fn commit(k: Limit, typed: &str) -> Option<f64> {
    let now = k.get(&current());
    k.parse(typed).filter(|v| *v != now).and_then(|v| set(k, v))
}

/// Clears the limits this build has a card for, leaving any other stored field alone.
pub fn reset() {
    let mut o = stored();
    let keys = Limit::ALL.iter().map(|k| k.id()).chain([DENOISER_KEY, GUIDES_KEY]);
    if keys.fold(false, |any, k| o.remove(k).is_some() || any) {
        settings::write(KEY, &Value::Object(o));
    }
}

pub fn changed() -> bool {
    current() != DEFAULT
}
