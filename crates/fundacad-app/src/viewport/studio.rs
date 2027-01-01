//! The Render workspace and the render prefs of FundaCAD 1 that the realtime view can draw: the environment
//! brightness, kept under FundaCAD 1's key. The Camera tab's edge lines only change FundaCAD 1's saved picture, so
//! the live outlines follow the Overlays switch in both workspaces.

#[cfg(test)]
#[path = "studio_tests.rs"]
mod tests;

use crate::settings;

/// FundaCAD 1's ui/workspace.ts. Not saved, it describes the sitting, so a window always opens in Model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Workspace {
    #[default]
    Model,
    Render,
}

impl Workspace {
    pub fn id(self) -> &'static str {
        match self {
            Workspace::Model => "model",
            Workspace::Render => "render",
        }
    }

    pub fn other(self) -> Self {
        match self {
            Workspace::Model => Workspace::Render,
            Workspace::Render => Workspace::Model,
        }
    }
}

/// renderPrefs.ts MAX_BRIGHTNESS and the slider's step; the minimum goes below FundaCAD 1's 0.4 so scene lights can
/// light the model alone.
pub const MIN_BRIGHTNESS: f32 = 0.0;
pub const MAX_BRIGHTNESS: f32 = 2.0;
pub const BRIGHTNESS_STEP: f32 = 0.05;

/// renderPrefs.ts Ground: what the model stands on in Render, nothing or a shadow catcher.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ground {
    #[default]
    None,
    Shadow,
}

impl Ground {
    pub const ALL: [Ground; 2] = [Ground::None, Ground::Shadow];

    pub fn id(self) -> &'static str {
        match self {
            Ground::None => "none",
            Ground::Shadow => "shadow",
        }
    }
}

/// keyLight.ts DEFAULT_KEY, keyAngles([40, -60, 80]): over the viewer's right shoulder.
pub const DEFAULT_KEY_AZIMUTH: f32 = -56.309933;
pub const DEFAULT_KEY_ELEVATION: f32 = 47.969_67;

/// keyLight.ts keyDirection: the unit vector from the model toward the light, Z up.
pub fn key_direction(azimuth: f32, elevation: f32) -> [f32; 3] {
    let (a, e) = (azimuth.to_radians(), elevation.to_radians());
    [e.cos() * a.cos(), e.cos() * a.sin(), e.sin()]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Studio {
    /// How strongly the environment lights the model, 1 as built.
    pub brightness: f32,
    /// Real cast shadows from the key light, off as FundaCAD 1 ships.
    pub shadows: bool,
    /// renderPrefs.ts groundRender.
    pub ground: Ground,
    /// Where the open document has its shadow catcher, None under the model.
    pub placed: Option<super::studio_look::Place>,
    pub key_azimuth: f32,
    pub key_elevation: f32,
    /// The Printed look: the bodies drawn as an FDM print, layer lines and all, in the lit views. Display only.
    pub printed: bool,
    /// The Printed look's layer height in millimetres.
    pub layer_height: f32,
}

impl Default for Studio {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            shadows: false,
            ground: Ground::None,
            placed: None,
            key_azimuth: DEFAULT_KEY_AZIMUTH,
            key_elevation: DEFAULT_KEY_ELEVATION,
            printed: false,
            layer_height: DEFAULT_LAYER_HEIGHT,
        }
    }
}

const BRIGHTNESS_KEY: &str = "brightness";
const SHADOWS_KEY: &str = "shadows";
const GROUND_KEY: &str = "groundRender";
const AZIMUTH_KEY: &str = "keyAzimuth";
const ELEVATION_KEY: &str = "keyElevation";
const PRINTED_KEY: &str = "printedLook";
const LAYER_HEIGHT_KEY: &str = "printedLayerHeight";

/// The Printed look's layer height slider, in millimetres.
pub const MIN_LAYER_HEIGHT: f32 = 0.05;
pub const MAX_LAYER_HEIGHT: f32 = 0.6;
pub const LAYER_HEIGHT_STEP: f32 = 0.05;
pub const DEFAULT_LAYER_HEIGHT: f32 = 0.2;

/// A stored layer height held to the slider's range, the default when it is not a number.
pub fn as_layer_height(v: Option<f64>) -> f32 {
    v.filter(|v| v.is_finite()).map_or(DEFAULT_LAYER_HEIGHT, |v| (v as f32).clamp(MIN_LAYER_HEIGHT, MAX_LAYER_HEIGHT))
}

/// A stored brightness held to the range, the default when it is not a number.
pub fn as_brightness(v: Option<f64>) -> f32 {
    v.filter(|v| v.is_finite()).map_or(1.0, |v| (v as f32).clamp(MIN_BRIGHTNESS, MAX_BRIGHTNESS))
}

/// Stored key angles, the default pair when either is not a number.
pub fn as_key(azimuth: Option<f64>, elevation: Option<f64>) -> (f32, f32) {
    match (azimuth.filter(|v| v.is_finite()), elevation.filter(|v| v.is_finite())) {
        (Some(a), Some(e)) => (a as f32, (e as f32).clamp(-90.0, 90.0)),
        _ => (DEFAULT_KEY_AZIMUTH, DEFAULT_KEY_ELEVATION),
    }
}

impl Studio {
    pub fn load() -> Self {
        let (key_azimuth, key_elevation) = as_key(settings::read(AZIMUTH_KEY), settings::read(ELEVATION_KEY));
        Self {
            brightness: as_brightness(settings::read(BRIGHTNESS_KEY)),
            shadows: settings::read(SHADOWS_KEY).unwrap_or(false),
            ground: settings::read(GROUND_KEY).unwrap_or_default(),
            placed: None,
            key_azimuth,
            key_elevation,
            printed: settings::read(PRINTED_KEY).unwrap_or(false),
            layer_height: as_layer_height(settings::read(LAYER_HEIGHT_KEY)),
        }
    }

    pub fn save(&self) {
        settings::write(BRIGHTNESS_KEY, &self.brightness);
        settings::write(SHADOWS_KEY, &self.shadows);
        settings::write(GROUND_KEY, &self.ground);
        settings::write(AZIMUTH_KEY, &self.key_azimuth);
        settings::write(ELEVATION_KEY, &self.key_elevation);
        settings::write(PRINTED_KEY, &self.printed);
        settings::write(LAYER_HEIGHT_KEY, &self.layer_height);
    }

    pub fn key(&self) -> [f32; 3] {
        key_direction(self.key_azimuth, self.key_elevation)
    }

    pub fn key_is_default(&self) -> bool {
        (self.key_azimuth - DEFAULT_KEY_AZIMUTH).abs() < 1e-3
            && (self.key_elevation - DEFAULT_KEY_ELEVATION).abs() < 1e-3
    }
}
