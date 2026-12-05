//! FundaCAD 1's Experimental limits (experimentalPrefs.ts) that the FundaCAD 2 tracer has a counterpart for, kept as
//! one object under `experimental` in settings.json holding only the fields changed from their defaults.

use crate::settings;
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
}

pub const DEFAULT: Limits = Limits { sample_cap: super::state::CAP, bounces: 6, firefly: 10.0, trace_scale: 0.0 };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    SampleCap,
    Bounces,
    Firefly,
    TraceScale,
}

impl Limit {
    pub const ALL: [Limit; 4] = [Limit::SampleCap, Limit::Bounces, Limit::Firefly, Limit::TraceScale];

    /// FundaCAD 1's field name, also the i18n key's.
    pub fn id(self) -> &'static str {
        match self {
            Limit::SampleCap => "sampleCap",
            Limit::Bounces => "bounces",
            Limit::Firefly => "firefly",
            Limit::TraceScale => "traceScale",
        }
    }

    /// FundaCAD 1's EXPERIMENTAL_RANGE, the trace scale stopping at 1 as FundaCAD 1's renderScaleFor did.
    pub fn range(self) -> (f64, f64) {
        match self {
            Limit::SampleCap => (1.0, 65536.0),
            Limit::Bounces => (1.0, 64.0),
            Limit::Firefly => (0.0, 1000.0),
            Limit::TraceScale => (0.0, 1.0),
        }
    }

    fn whole(self) -> bool {
        matches!(self, Limit::SampleCap | Limit::Bounces)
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
        }
    }

    fn put(self, l: &mut Limits, v: f64) {
        match self {
            Limit::SampleCap => l.sample_cap = v as u32,
            Limit::Bounces => l.bounces = v as u32,
            Limit::Firefly => l.firefly = v as f32,
            Limit::TraceScale => l.trace_scale = v as f32,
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
            return self.narrow(0.0);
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

/// What was typed into `k`'s field, stored when it reads as a value other than the current one. Returns the value
/// written.
pub fn commit(k: Limit, typed: &str) -> Option<f64> {
    let now = k.get(&current());
    k.parse(typed).filter(|v| *v != now).and_then(|v| set(k, v))
}

/// Clears the limits this build has a card for, leaving any other stored field alone.
pub fn reset() {
    let mut o = stored();
    if Limit::ALL.iter().fold(false, |any, k| o.remove(k.id()).is_some() || any) {
        settings::write(KEY, &Value::Object(o));
    }
}

pub fn changed() -> bool {
    current() != DEFAULT
}
