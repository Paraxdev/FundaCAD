//! FundaCAD 1's stress overlay: the analysed body's surface coloured by von Mises stress in its place, the body hidden
//! meanwhile, drawn bent by `scale` times its displacement and swung between still and bent while it plays.

pub mod gpu;
pub mod pick;
pub mod probe;
pub mod rim;
#[cfg(test)]
#[path = "stress_overlay_tests.rs"]
mod tests;

use std::sync::Arc;
use std::time::Instant;

use gpui::Context;

use super::Viewport;

/// Blue, cyan, green, yellow, red, in sRGB, evenly spaced: the usual FEA ramp, low stress cold and the peak hot.
pub const STOPS: [[f32; 3]; 5] = [[0., 0., 1.], [0., 1., 1.], [0., 1., 0.], [1., 1., 0.], [1., 0., 0.]];

pub const SWING_PERIOD_MS: f64 = 1600.;
/// The full pose, the still shape's, so Play from still never jumps.
const REST_PHASE: f64 = SWING_PERIOD_MS / 2.;

/// sRGB 0..1 for a value 0..1 along the ramp, clamped, NaN reading as 0.
pub fn stress_color(t: f64) -> [f32; 3] {
    let c = if t.is_finite() { t.clamp(0., 1.) as f32 } else { 0. };
    let x = c * (STOPS.len() - 1) as f32;
    let i = (x.floor() as usize).min(STOPS.len() - 2);
    let f = x - i as f32;
    let (a, b) = (STOPS[i], STOPS[i + 1]);
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * f)
}

/// One sRGB triple per value over [min, max]. A flat field is all blue rather than a division by zero.
pub fn stress_colors(values: &[f64], min: f64, max: f64) -> Vec<[f32; 3]> {
    let span = max - min;
    values.iter().map(|&v| stress_color(if span > 0. { (v - min) / span } else { 0. })).collect()
}

fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Round to `digits` significant figures.
pub fn round_sig(v: f64, digits: usize) -> f64 {
    if !v.is_finite() || v == 0. {
        return if v.is_finite() { 0. } else { v };
    }
    format!("{v:.*e}", digits.saturating_sub(1)).parse::<f64>().unwrap_or(v) + 0.
}

/// The scale that draws the largest deflection at `share` of the body's bounding box diagonal, to two significant
/// figures. 1, true scale, when nothing moved or there is nothing to measure.
pub fn auto_deform_scale(positions: &[f64], displacement: &[f64], share: f64) -> f64 {
    let n = positions.len().min(displacement.len()) / 3;
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut max_d: f64 = 0.;
    for i in 0..n {
        for k in 0..3 {
            lo[k] = lo[k].min(positions[i * 3 + k]);
            hi[k] = hi[k].max(positions[i * 3 + k]);
        }
        let d = &displacement[i * 3..i * 3 + 3];
        max_d = max_d.max((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt());
    }
    let size = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
    if max_d <= 0. || !size.is_finite() || size <= 0. {
        return 1.;
    }
    round_sig(share * size / max_d, 2)
}

/// The slider's top: four times the automatic scale and never below true scale, so True size always lands on it.
pub fn deform_slider_max(auto: f64) -> f64 {
    (4. * auto).max(1.)
}

pub fn deform_label(scale: f64) -> String {
    format!("{}x", if scale == 0. { 0. } else { round_sig(scale, 2) })
}

/// The swing: 0 to `scale` and back, eased at both ends, at `scale` half way through a period.
pub fn swing_scale(time_ms: f64, scale: f64) -> f64 {
    scale * (1. - (2. * std::f64::consts::PI * time_ms / SWING_PERIOD_MS).cos()) / 2.
}

/// The scene's triangles and the stress surface's, which the scene leaves its body out for.
pub fn drawn_triangles(scene: usize, stress: Option<&StressMesh>) -> usize {
    scene + stress.map_or(0, |m| m.indices.len() / 3)
}

/// The overlay's surface: the engine's mesh with a linear colour per vertex and its displacement, zero when none.
pub struct StressMesh {
    pub positions: Vec<[f32; 3]>,
    pub displacement: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    /// MPa per vertex, the engine's von Mises, which a probe reads.
    pub values: Vec<f64>,
    /// Whether the reply carried a displacement, so a probe can say how far a point moved.
    pub moves: bool,
}

impl StressMesh {
    /// None unless there is a value per vertex, a whole triangle and every index is in range.
    pub fn new(
        positions: &[f64],
        indices: &[u32],
        values: &[f64],
        displacement: &[f64],
        range: (f64, f64),
    ) -> Option<Self> {
        let n = positions.len() / 3;
        if n == 0 || indices.len() < 3 || values.len() != n || indices.iter().any(|&i| i as usize >= n) {
            return None;
        }
        let triple = |v: &[f64], i: usize| [v[i * 3] as f32, v[i * 3 + 1] as f32, v[i * 3 + 2] as f32];
        let moves = displacement.len() == positions.len();
        Some(Self {
            positions: (0..n).map(|i| triple(positions, i)).collect(),
            displacement: (0..n).map(|i| if moves { triple(displacement, i) } else { [0.; 3] }).collect(),
            colors: stress_colors(values, range.0, range.1).into_iter().map(|c| c.map(linear)).collect(),
            indices: indices[..indices.len() / 3 * 3].to_vec(),
            values: values.to_vec(),
            moves,
        })
    }
}

/// What the renderer draws this frame.
#[derive(Clone)]
pub struct StressDraw {
    pub mesh: Arc<StressMesh>,
    pub scale: f32,
}

impl PartialEq for StressDraw {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.mesh, &o.mesh) && self.scale == o.scale
    }
}

impl std::fmt::Debug for StressDraw {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StressDraw").field("vertices", &self.mesh.positions.len()).field("scale", &self.scale).finish()
    }
}

struct Shown {
    body: String,
    mesh: Arc<StressMesh>,
    scale: f64,
    /// Where the swing is, in ms of a period, and since when it has played from there.
    phase: f64,
    playing: Option<(Instant, f64)>,
}

impl Shown {
    fn phase_now(&self) -> f64 {
        match self.playing {
            Some((t0, from)) => from + t0.elapsed().as_secs_f64() * 1000.,
            None => self.phase,
        }
    }

    fn pose(&self) -> f64 {
        let phase = self.phase_now();
        if phase == REST_PHASE {
            self.scale
        } else {
            swing_scale(phase, self.scale)
        }
    }
}

#[derive(Default)]
pub struct StressView {
    shown: Option<Shown>,
    pub(super) probe: probe::Probing,
    pub(super) rims: rim::Rims,
}

impl StressView {
    pub fn playing(&self) -> bool {
        self.shown.as_ref().is_some_and(|s| s.playing.is_some())
    }
}

impl Viewport {
    /// Puts `mesh` in place of body `body` at `scale` times its displacement, or with None takes it off.
    pub fn set_stress(&mut self, shown: Option<(String, Arc<StressMesh>)>, scale: f64, cx: &mut Context<Self>) {
        let was = self.stress.shown.as_ref().map(|s| s.body.clone());
        self.stress.shown = shown.map(|(body, mesh)| Shown { body, mesh, scale, phase: REST_PHASE, playing: None });
        if was != self.stress.shown.as_ref().map(|s| s.body.clone()) {
            self.show_built();
        }
        cx.notify();
    }

    pub fn has_stress(&self) -> bool {
        self.stress.shown.is_some()
    }

    /// The triangles drawn, the stress surface standing in for the body it hides.
    pub(super) fn drawn_triangles(&self) -> usize {
        drawn_triangles(self.scene.triangles(), self.stress.shown.as_ref().map(|s| s.mesh.as_ref()))
    }

    /// A swing playing keeps on at the new scale, a still or held shape is drawn at its full pose.
    pub fn set_stress_scale(&mut self, scale: f64, cx: &mut Context<Self>) {
        if let Some(s) = &mut self.stress.shown {
            s.scale = scale.max(0.);
            if s.playing.is_none() {
                s.phase = REST_PHASE;
            }
            cx.notify();
        }
    }

    /// Plays the swing from the pose on screen, or holds it there.
    pub fn set_stress_playing(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(s) = &mut self.stress.shown else { return };
        if on == s.playing.is_some() {
            return;
        }
        if on {
            s.playing = Some((Instant::now(), s.phase));
        } else {
            s.phase = s.phase_now();
            s.playing = None;
        }
        cx.notify();
    }

    pub(super) fn stress_body(&self) -> Option<&str> {
        self.stress.shown.as_ref().map(|s| s.body.as_str())
    }

    pub(super) fn stress_aabb(&self) -> Option<(glam::Vec3, glam::Vec3)> {
        let s = self.stress.shown.as_ref()?;
        super::scene::span(s.mesh.positions.iter().map(|&p| glam::Vec3::from(p)))
    }

    /// The surface on screen and the scale it is bent by this frame.
    pub(super) fn stress_shown(&self) -> Option<(&Arc<StressMesh>, f32)> {
        self.stress.shown.as_ref().map(|s| (&s.mesh, s.pose() as f32))
    }

    pub(super) fn stress_draw(&self) -> Option<StressDraw> {
        self.stress.shown.as_ref().map(|s| StressDraw { mesh: s.mesh.clone(), scale: s.pose() as f32 })
    }
}
