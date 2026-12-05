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
        let s = format!("{:.3}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }

    /// What was typed, read as FundaCAD 1's field did: empty is 0, which for the trace scale is Auto.
    pub fn parse(self, s: &str) -> Option<f64> {
        let s = s.trim().replace(',', ".");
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

/// Only the fields changed from their defaults, as FundaCAD 1 stored them.
pub fn to_value(l: &Limits) -> Value {
    let mut o = Map::new();
    for k in Limit::ALL {
        let v = k.get(l);
        if v != k.get(&DEFAULT) {
            o.insert(k.id().to_string(), serde_json::json!(v));
        }
    }
    Value::Object(o)
}

/// The stored limits. Safe mode's store holds none, so it runs on the defaults as FundaCAD 1's did.
pub fn current() -> Limits {
    from_value(settings::read::<Value>(KEY).as_ref())
}

/// Stores `v` for `k`, narrowed, returning the value kept.
pub fn set(k: Limit, v: f64) -> Option<f64> {
    let v = k.narrow(v)?;
    let mut l = current();
    k.put(&mut l, v);
    settings::write(KEY, &to_value(&l));
    Some(v)
}

pub fn reset() {
    settings::write(KEY, &to_value(&DEFAULT));
}

pub fn changed() -> bool {
    current() != DEFAULT
}
