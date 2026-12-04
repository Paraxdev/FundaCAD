//! FundaCAD 1's power tiers (scene.ts applyPowerTier, realtimePipeline.ts stagesFor, potato.ts): what the
//! Performance and Potato rendering modes switch off in the viewport. Captures and thumbnails keep full quality.

#[cfg(test)]
#[path = "power_tests.rs"]
mod tests;

use super::look::{Look, Shading};
use crate::prefs::render_mode::RenderMode;

/// scene.ts pixel ratio caps: min(dpr, 2), low min(dpr, 1), potato.ts POTATO_PIXEL_RATIO.
pub const NORMAL_RATIO: f32 = 2.0;
pub const LOW_RATIO: f32 = 1.0;
pub const POTATO_RATIO: f32 = 0.5;

/// realtimePipeline.ts 1px lines: half a device pixel either side.
pub const THIN_HALF_WIDTH: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Power {
    pub ratio_cap: f32,
    pub shadows: bool,
    pub floor: bool,
    pub bloom_moving: bool,
    /// The Render workspace's room light, lamps, shadows, floor and bloom at all.
    pub studio: bool,
    pub matcap: bool,
    pub thin_edges: bool,
    pub thin_edges_moving: bool,
    /// The viewport blur behind the glass panels, ui/glassBlur.ts.
    pub frost: bool,
    pub camera_flights: bool,
    /// potato.ts draws through a target without MSAA.
    pub msaa: bool,
}

pub fn of(mode: RenderMode) -> Power {
    match mode {
        RenderMode::Normal => Power {
            ratio_cap: NORMAL_RATIO,
            shadows: true,
            floor: true,
            bloom_moving: true,
            studio: true,
            matcap: true,
            thin_edges: false,
            thin_edges_moving: false,
            frost: true,
            camera_flights: true,
            msaa: true,
        },
        RenderMode::Performance => Power {
            ratio_cap: LOW_RATIO,
            shadows: false,
            floor: false,
            bloom_moving: false,
            thin_edges_moving: true,
            ..of(RenderMode::Normal)
        },
        RenderMode::Potato => Power {
            ratio_cap: POTATO_RATIO,
            shadows: false,
            floor: false,
            bloom_moving: false,
            studio: false,
            matcap: false,
            thin_edges: true,
            thin_edges_moving: true,
            frost: false,
            camera_flights: false,
            msaa: false,
        },
    }
}

/// motion.ts cameraFlightsOn: a flight lands at once with reduced motion or in Potato.
pub fn flights_snap(reduce: bool, mode: RenderMode) -> bool {
    reduce || !of(mode).camera_flights
}

impl Power {
    /// Device pixels per window pixel the viewport renders at, below the window's scale only above the cap.
    pub fn ratio(self, scale: f32) -> f32 {
        scale.min(self.ratio_cap)
    }

    pub fn look(self, look: Look, moving: bool) -> Look {
        let shading = match look.shading {
            Shading::Matcap { .. } if !self.matcap => Shading::Lit,
            s => s,
        };
        let studio = look.studio.filter(|_| self.studio).map(|mut s| {
            s.shadows &= self.shadows;
            s.floor &= self.floor;
            if moving && !self.bloom_moving {
                s.bloom = 0.0;
            }
            s
        });
        // potato.ts PotatoDraw replaces every material, the Printed layers included.
        let printed = if self.studio { look.printed } else { 0.0 };
        Look { shading, studio, printed, ..look }
    }

    pub fn thin_edges(self, moving: bool) -> bool {
        self.thin_edges || (moving && self.thin_edges_moving)
    }
}

pub fn snap(cx: &gpui::App) -> bool {
    flights_snap(cx.reduce_motion(), crate::prefs::render_mode::current())
}
