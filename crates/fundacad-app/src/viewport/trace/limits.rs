//! The path tracer's values, one set for the view and one for a saved picture, each an object in settings.json holding
//! only the fields changed from their defaults. Until a side is first stored it reads what older versions kept for
//! both, FundaCAD 1's `experimental` limits and `denoise`.

use super::prefs::Denoise;
use crate::settings;
use fundacad_tracer::{Engine, Guides, Sampling, Tuning};
use serde_json::{json, Map, Value};

const OLD_KEY: &str = "experimental";
const OLD_DENOISE_KEY: &str = "denoise";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    View,
    Picture,
}

impl Side {
    pub fn key(self) -> &'static str {
        match self {
            Side::View => "tracerView",
            Side::Picture => "tracerPicture",
        }
    }

    pub fn defaults(self) -> Limits {
        match self {
            Side::View => DEFAULT,
            Side::Picture => Limits { denoise: Denoise::High, noise_on: true, ..DEFAULT },
        }
    }

    pub fn other(self) -> Side {
        match self {
            Side::View => Side::Picture,
            Side::Picture => Side::View,
        }
    }
}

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
    pub guides: Guides,
    pub denoise: Denoise,
    /// Whether tiles slow down once their relative error is under `noise_limit`, after `fewest` samples.
    pub noise_on: bool,
    pub noise_limit: f32,
    pub fewest: u32,
    /// Seconds after which it stops with the samples it has, 0 for none.
    pub time_limit: u32,
    /// The view's: the sample the denoise starts at while more still come, 0 to wait for the last one.
    pub denoise_start: u32,
    pub seed: u32,
    /// The picture's: each one takes a seed of its own.
    pub new_seed: bool,
    /// Plain random numbers in place of the blue noise.
    pub random_pattern: bool,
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
    guides: Guides::ColorNormal,
    denoise: Denoise::Standard,
    noise_on: false,
    noise_limit: 0.005,
    fewest: 8,
    time_limit: 0,
    denoise_start: 0,
    seed: 0,
    new_seed: false,
    random_pattern: false,
};

impl Limits {
    pub fn tuning(&self) -> Tuning {
        Tuning { engine: self.denoiser, guides: self.guides, strength: self.denoise_strength }
    }

    pub fn sampling(&self) -> Sampling {
        Sampling { noise_limit: if self.noise_on { self.noise_limit } else { 0.0 }, fewest: self.fewest }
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
    Noise,
    FewestSamples,
    Time,
    DenoiseStart,
    Seed,
}

impl Limit {
    pub const ALL: [Limit; 15] = [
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
        Limit::Noise,
        Limit::FewestSamples,
        Limit::Time,
        Limit::DenoiseStart,
        Limit::Seed,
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
            Limit::Noise => "noiseLimit",
            Limit::FewestSamples => "fewestSamples",
            Limit::Time => "timeLimit",
            Limit::DenoiseStart => "denoiseStart",
            Limit::Seed => "seed",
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
            Limit::Noise => (0.0001, 1.0),
            Limit::FewestSamples => (1.0, 65536.0),
            Limit::Time => (0.0, 86400.0),
            Limit::DenoiseStart => (0.0, 65536.0),
            Limit::Seed => (0.0, fundacad_tracer::MAX_SEED as f64),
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
                | Limit::FewestSamples
                | Limit::Time
                | Limit::DenoiseStart
                | Limit::Seed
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
            Limit::Noise => l.noise_limit as f64,
            Limit::FewestSamples => l.fewest as f64,
            Limit::Time => l.time_limit as f64,
            Limit::DenoiseStart => l.denoise_start as f64,
            Limit::Seed => l.seed as f64,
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
            Limit::Noise => l.noise_limit = v as f32,
            Limit::FewestSamples => l.fewest = v as u32,
            Limit::Time => l.time_limit = v as u32,
            Limit::DenoiseStart => l.denoise_start = v as u32,
            Limit::Seed => l.seed = v as u32,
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

    /// What was typed. Empty reads as the field's default. A lone comma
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

fn read<T: serde::de::DeserializeOwned>(o: &Map<String, Value>, key: &str, into: &mut T) {
    if let Some(v) = o.get(key).and_then(|v| serde_json::from_value(v.clone()).ok()) {
        *into = v;
    }
}

/// Untrusted JSON narrowed field by field over `base`, a missing or garbage field left as it is there.
pub fn from_value(v: Option<&Value>, base: Limits) -> Limits {
    let mut out = base;
    let Some(Value::Object(o)) = v else { return out };
    for k in Limit::ALL {
        if let Some(n) = o.get(k.id()).and_then(Value::as_f64).and_then(|n| k.narrow(n)) {
            k.put(&mut out, n);
        }
    }
    read(o, "denoiser", &mut out.denoiser);
    // Older versions stored whether both guides were on.
    match o.get("denoiseGuides") {
        Some(Value::Bool(on)) => out.guides = if *on { Guides::ColorNormal } else { Guides::None },
        _ => read(o, "denoiseGuides", &mut out.guides),
    }
    read(o, "denoise", &mut out.denoise);
    read(o, "noiseOn", &mut out.noise_on);
    read(o, "newSeed", &mut out.new_seed);
    read(o, "randomPattern", &mut out.random_pattern);
    out
}

/// Every field of `l` by its key in settings.json.
fn fields(l: &Limits) -> Vec<(&'static str, Value)> {
    let number = |k: Limit| {
        let v = k.get(l);
        (k.id(), if k.whole() { json!(v as u64) } else { json!(v) })
    };
    let mut out: Vec<_> = Limit::ALL.into_iter().map(number).collect();
    out.extend([
        ("denoiser", json!(l.denoiser)),
        ("denoiseGuides", json!(l.guides)),
        ("denoise", json!(l.denoise)),
        ("noiseOn", json!(l.noise_on)),
        ("newSeed", json!(l.new_seed)),
        ("randomPattern", json!(l.random_pattern)),
    ]);
    out
}

/// What older versions kept for both sides. A stored Standard says nothing of the picture, as they wrote it with every
/// other render preference and cleaned a picture at High whatever it was.
fn carried_over(side: Side) -> Limits {
    let mut l = from_value(settings::read::<Value>(OLD_KEY).as_ref(), side.defaults());
    match settings::read::<Denoise>(OLD_DENOISE_KEY) {
        Some(Denoise::Off) => l.denoise = Denoise::Off,
        // High always took the noise limit.
        Some(Denoise::High) => (l.denoise, l.noise_on) = (Denoise::High, true),
        Some(Denoise::Standard) | None => {}
    }
    l
}

/// The stored values of `side`. Safe mode's store holds none, so it runs on the defaults as FundaCAD 1's did.
pub fn current(side: Side) -> Limits {
    match settings::read::<Value>(side.key()) {
        Some(v) => from_value(Some(&v), side.defaults()),
        None => carried_over(side),
    }
}

/// Stores the fields of `l` changed from their defaults. Fields this build does not know stay as they were.
pub fn store(side: Side, l: &Limits) {
    let mut o = match settings::read::<Value>(side.key()) {
        Some(Value::Object(o)) => o,
        _ => Map::new(),
    };
    for ((key, v), (_, default)) in fields(l).into_iter().zip(fields(&side.defaults())) {
        if v == default {
            o.remove(key);
        } else {
            o.insert(key.to_string(), v);
        }
    }
    settings::write(side.key(), &Value::Object(o));
}

pub fn edit(side: Side, f: impl FnOnce(&mut Limits)) {
    let was = current(side);
    let mut l = was;
    f(&mut l);
    if l != was {
        store(side, &l);
    }
}

/// Stores `v` for `k`, narrowed, returning the value kept.
pub fn set(side: Side, k: Limit, v: f64) -> Option<f64> {
    let v = k.narrow(v)?;
    edit(side, |l| k.put(l, v));
    Some(v)
}

/// What was typed into `k`'s field, stored when it reads as a value other than the current one. Returns the value
/// written.
pub fn commit(side: Side, k: Limit, typed: &str) -> Option<f64> {
    let now = k.get(&current(side));
    k.parse(typed).filter(|v| *v != now).and_then(|v| set(side, k, v))
}

pub fn reset(side: Side) {
    store(side, &side.defaults());
}

/// `to` with the other side's values, but for the ones only `to` has.
pub fn copied(to: Side) -> Limits {
    let own = current(to);
    let (trace_scale, denoise_start, new_seed) = (own.trace_scale, own.denoise_start, own.new_seed);
    Limits { trace_scale, denoise_start, new_seed, ..current(to.other()) }
}

pub fn copy_to(to: Side) {
    let l = copied(to);
    edit(to, |own| *own = l);
}

pub fn changed(side: Side) -> bool {
    current(side) != side.defaults()
}
