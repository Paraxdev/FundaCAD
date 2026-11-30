//! The Render workspace and the render prefs of FundaCAD 1 that the realtime view can draw: the environment
//! brightness, kept under FundaCAD 1's key, and the edge lines. FundaCAD 1 keeps those only for a saved picture and
//! never stores them, so `renderEdges` is FundaCAD 2's own key and the switch hides the live view's outlines.

#[cfg(test)]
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
}

/// renderPrefs.ts MIN_BRIGHTNESS, MAX_BRIGHTNESS and the slider's step.
pub const MIN_BRIGHTNESS: f32 = 0.4;
pub const MAX_BRIGHTNESS: f32 = 2.0;
pub const BRIGHTNESS_STEP: f32 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Studio {
    /// How strongly the environment lights the model, 1 as built.
    pub brightness: f32,
    /// Whether the edge outlines draw in the Render workspace, off as FundaCAD 1's picture has them.
    pub edges: bool,
}

impl Default for Studio {
    fn default() -> Self {
        Self { brightness: 1.0, edges: false }
    }
}

const BRIGHTNESS_KEY: &str = "brightness";
const EDGES_KEY: &str = "renderEdges";

/// A stored brightness held to the range, the default when it is not a number.
pub fn as_brightness(v: Option<f64>) -> f32 {
    v.filter(|v| v.is_finite()).map_or(1.0, |v| (v as f32).clamp(MIN_BRIGHTNESS, MAX_BRIGHTNESS))
}

impl Studio {
    pub fn load() -> Self {
        Self {
            brightness: as_brightness(settings::read(BRIGHTNESS_KEY)),
            edges: settings::read(EDGES_KEY).unwrap_or(false),
        }
    }

    pub fn save(&self) {
        settings::write(BRIGHTNESS_KEY, &self.brightness);
        settings::write(EDGES_KEY, &self.edges);
    }
}
