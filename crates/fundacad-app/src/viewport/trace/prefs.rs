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
    /// Depth of field, 0 for none to 1.
    pub focus_blur: f32,
    /// The f-stop the depth of field is drawn at, one of APERTURE_STOPS.
    pub aperture: f32,
    /// The open document's imported panorama once decoded, which lights in place of the room. Never saved.
    pub pano: Option<crate::viewport::panorama::PanoLook>,
    /// Degrees a built in room is turned, a panorama keeps its own in the document.
    pub turn: f32,
    /// The environment shows behind the model. Written by the backdrop choice, prefs::set_background.
    pub behind: bool,
}

/// renderPrefs.ts APERTURE_STOPS.
pub const APERTURE_STOPS: [f32; 9] = [1.4, 2.0, 2.8, 4.0, 5.6, 8.0, 11.0, 16.0, 22.0];
pub const DEFAULT_APERTURE: f32 = 4.0;
pub const FOCUS_BLUR_STEP: f32 = 0.02;

/// A stored f-stop, the nearest of APERTURE_STOPS.
pub fn aperture_of(stored: f64) -> f32 {
    let f = stored as f32;
    APERTURE_STOPS.into_iter().min_by(|a, b| (a - f).abs().total_cmp(&(b - f).abs())).unwrap_or(DEFAULT_APERTURE)
}

impl Default for TracePrefs {
    fn default() -> Self {
        TracePrefs {
            room: Room::Studio,
            bloom: super::feed::DEFAULT_BLOOM,
            denoise: Denoise::Standard,
            tracer: TracerPref::Auto,
            realtime_while_moving: true,
            focus_blur: 0.0,
            aperture: DEFAULT_APERTURE,
            pano: None,
            turn: 0.0,
            behind: false,
        }
    }
}

const ENVIRONMENT_KEY: &str = "environment";
const TURN_KEY: &str = "envRotation";
const BLOOM_KEY: &str = "bloom";
const DENOISE_KEY: &str = "denoise";
const TRACER_KEY: &str = "tracer";
const MOVING_KEY: &str = "realtimeWhileMoving";
const FOCUS_BLUR_KEY: &str = "focusBlur";
const APERTURE_KEY: &str = "aperture";

impl TracePrefs {
    pub fn load() -> Self {
        let d = TracePrefs::default();
        TracePrefs {
            room: settings::read(ENVIRONMENT_KEY).unwrap_or(d.room),
            bloom: settings::read::<f64>(BLOOM_KEY).map_or(d.bloom, |b| (b as f32).clamp(0.0, 1.0)),
            denoise: settings::read(DENOISE_KEY).unwrap_or(d.denoise),
            tracer: settings::read(TRACER_KEY).unwrap_or(d.tracer),
            realtime_while_moving: settings::read(MOVING_KEY).unwrap_or(d.realtime_while_moving),
            focus_blur: settings::read::<f64>(FOCUS_BLUR_KEY).map_or(d.focus_blur, |b| (b as f32).clamp(0.0, 1.0)),
            aperture: settings::read::<f64>(APERTURE_KEY).filter(|f| f.is_finite()).map_or(d.aperture, aperture_of),
            pano: None,
            turn: settings::read::<f64>(TURN_KEY)
                .filter(|t| t.is_finite())
                .map_or(d.turn, |t| crate::viewport::panorama::turn_of(t as f32)),
            behind: crate::prefs::background() == crate::prefs::Background::Environment,
        }
    }

    pub fn save(&self) {
        settings::write(ENVIRONMENT_KEY, &self.room);
        settings::write(TURN_KEY, &self.turn);
        settings::write(BLOOM_KEY, &self.bloom);
        settings::write(DENOISE_KEY, &self.denoise);
        settings::write(TRACER_KEY, &self.tracer);
        settings::write(MOVING_KEY, &self.realtime_while_moving);
        settings::write(FOCUS_BLUR_KEY, &self.focus_blur);
        settings::write(APERTURE_KEY, &self.aperture);
    }
}
