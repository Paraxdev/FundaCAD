//! The render preferences the tracer backs, under FundaCAD 1's keys.

use super::rooms::Room;
use crate::settings;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Denoise {
    Off,
    #[default]
    Standard,
    High,
}

impl Denoise {
    pub const ALL: [Denoise; 3] = [Denoise::Off, Denoise::Standard, Denoise::High];

    pub fn quality(self) -> fundacad_tracer::Quality {
        match self {
            Denoise::Off => fundacad_tracer::Quality::Off,
            Denoise::Standard => fundacad_tracer::Quality::Standard,
            Denoise::High => fundacad_tracer::Quality::High,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Denoise::Off => "render.denoise.off",
            Denoise::Standard => "render.denoise.standard",
            Denoise::High => "render.denoise.high",
        }
    }
}

/// Where the tracer runs: Auto takes the GPU and falls back to the software adapter when the GPU is refused.
/// FundaCAD 1 stored "native" and "webgpu".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TracerPref {
    #[default]
    #[serde(alias = "webgpu")]
    Auto,
    #[serde(alias = "native")]
    Gpu,
    Cpu,
}

impl TracerPref {
    pub const ALL: [TracerPref; 3] = [TracerPref::Auto, TracerPref::Gpu, TracerPref::Cpu];

    pub fn id(self) -> &'static str {
        match self {
            TracerPref::Auto => "auto",
            TracerPref::Gpu => "gpu",
            TracerPref::Cpu => "cpu",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TracePrefs {
    pub room: Room,
    pub bloom: f32,
    pub denoise: Denoise,
    pub tracer: TracerPref,
    pub realtime_while_moving: bool,
}

impl Default for TracePrefs {
    fn default() -> Self {
        TracePrefs {
            room: Room::Studio,
            bloom: super::feed::DEFAULT_BLOOM,
            denoise: Denoise::Standard,
            tracer: TracerPref::Auto,
            realtime_while_moving: true,
        }
    }
}

const ENVIRONMENT_KEY: &str = "environment";
const BLOOM_KEY: &str = "bloom";
const DENOISE_KEY: &str = "denoise";
const TRACER_KEY: &str = "tracer";
const MOVING_KEY: &str = "realtimeWhileMoving";

impl TracePrefs {
    pub fn load() -> Self {
        let d = TracePrefs::default();
        TracePrefs {
            room: settings::read(ENVIRONMENT_KEY).unwrap_or(d.room),
            bloom: settings::read::<f64>(BLOOM_KEY).map_or(d.bloom, |b| (b as f32).clamp(0.0, 1.0)),
            denoise: settings::read(DENOISE_KEY).unwrap_or(d.denoise),
            tracer: settings::read(TRACER_KEY).unwrap_or(d.tracer),
            realtime_while_moving: settings::read(MOVING_KEY).unwrap_or(d.realtime_while_moving),
        }
    }

    pub fn save(&self) {
        settings::write(ENVIRONMENT_KEY, &self.room);
        settings::write(BLOOM_KEY, &self.bloom);
        settings::write(DENOISE_KEY, &self.denoise);
        settings::write(TRACER_KEY, &self.tracer);
        settings::write(MOVING_KEY, &self.realtime_while_moving);
    }
}
