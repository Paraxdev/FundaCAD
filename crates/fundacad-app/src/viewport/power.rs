//! FundaCAD 1's power tiers (scene.ts applyPowerTier, realtimePipeline.ts stagesFor, potato.ts): what the
//! Performance and Potato rendering modes switch off in the viewport. Captures and thumbnails keep full quality.

#[cfg(test)]
#[path = "power_tests.rs"]
mod tests;

use std::time::Instant;

use super::look::{Look, Shading};
use crate::prefs::render_mode::RenderMode;

/// scene.ts pixel ratio caps: min(dpr, 2), low min(dpr, 1), potato.ts POTATO_PIXEL_RATIO.
pub const NORMAL_RATIO: f32 = 2.0;
pub const LOW_RATIO: f32 = 1.0;
pub const POTATO_RATIO: f32 = 0.5;

/// realtimePipeline.ts 1px lines: half a device pixel either side.
pub const THIN_HALF_WIDTH: f32 = 0.5;
/// Seconds what motion lowers takes to fade back once the view stops, rather than popping back.
pub const RETURN_S: f32 = 0.15;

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
    /// Glass reads its back faces and a full resolution copy of the scene; else the cheaper refraction.
    pub full_refraction: bool,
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
            full_refraction: true,
        },
        RenderMode::Performance => Power {
            ratio_cap: LOW_RATIO,
            shadows: false,
            floor: false,
            bloom_moving: false,
            thin_edges_moving: true,
            full_refraction: false,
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
            full_refraction: false,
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

    #[cfg(test)]
    pub fn look(self, look: Look, moving: bool) -> Look {
        self.look_lowered(look, if moving { 1.0 } else { 0.0 })
    }

    /// `look` with what motion lowers lowered by `w`, 1 while moving, easing to 0 after.
    pub fn look_lowered(self, look: Look, w: f32) -> Look {
        let shading = match look.shading {
            Shading::Matcap { .. } if !self.matcap => Shading::Lit,
            s => s,
        };
        let studio = look.studio.filter(|_| self.studio).map(|mut s| {
            s.shadows &= self.shadows;
            s.floor &= self.floor;
            if !self.full_refraction {
                s.refraction = super::refract::Refraction::Cheap;
            }
            if !self.bloom_moving {
                s.bloom *= 1.0 - w.clamp(0.0, 1.0);
            }
            s
        });
        // potato.ts PotatoDraw replaces every material, the Printed layers included.
        let printed = if self.studio { look.printed } else { 0.0 };
        Look { shading, studio, printed, ..look }
    }

    #[cfg(test)]
    pub fn thin_edges(self, moving: bool) -> bool {
        self.thin_weight(if moving { 1.0 } else { 0.0 }) > 0.0
    }

    /// How far toward thin lines the edges are drawn, 0 full width to 1 thin.
    pub fn thin_weight(self, w: f32) -> f32 {
        if self.thin_edges {
            1.0
        } else if self.thin_edges_moving {
            w.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }

    /// Whether motion lowers anything, so its return is worth fading.
    pub fn lowers_moving(self) -> bool {
        !self.bloom_moving || (self.thin_edges_moving && !self.thin_edges)
    }
}

/// How lowered a frame still is after the view stopped: 1 while moving, back to 0 over RETURN_S.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lowered {
    left: f32,
    last: Option<Instant>,
}

impl Lowered {
    /// Advances one frame, true while the frame is still coming back.
    pub fn step(&mut self, moving: bool, fade: bool, now: Instant) -> bool {
        if moving {
            self.left = 1.0;
            self.last = Some(now);
            return false;
        }
        let dt = self.last.map_or(1.0 / 60.0, |l| now.saturating_duration_since(l).as_secs_f32()).min(0.05);
        self.left = if fade { (self.left - dt / RETURN_S).max(0.0) } else { 0.0 };
        self.last = (self.left > 0.0).then_some(now);
        self.left > 0.0
    }

    pub fn weight(&self) -> f32 {
        super::motion::ease(self.left)
    }
}

pub fn snap(cx: &gpui::App) -> bool {
    flights_snap(cx.reduce_motion(), crate::prefs::render_mode::current())
}
