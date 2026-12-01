//! FundaCAD 1's stress overlay: the analysed body's surface coloured by von Mises stress in its place, the body hidden
//! meanwhile, drawn bent by `scale` times its displacement and swung between still and bent while it plays.

pub mod arrow_drag;
pub mod arrows;
pub mod gpu;
pub mod pick;
pub mod pins;
pub mod probe;
pub mod refine;
pub mod rim;
#[cfg(test)]
#[path = "stress_overlay_tests.rs"]
mod tests;

use std::sync::Arc;
use std::time::Instant;

use gpui::{Context, DispatchPhase, Entity, Hitbox, MouseButton, MouseMoveEvent, MouseUpEvent, Window};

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

/// How opaque the overlay draws under `look`: as the bodies do, solid or see-through. Wireframe hides the bodies'
/// faces, but the colours are the whole point of the overlay, so it keeps them at the see-through opacity.
pub fn opacity(look: super::look::Look) -> f32 {
    match look.faces {
        super::look::Faces::Solid => 1.,
        super::look::Faces::SeeThrough(a) => a,
        super::look::Faces::Hidden => super::look::XRAY_OPACITY,
    }
}

/// Round to `digits` significant figures as JS `toPrecision` does, a tie of the double's exact value away from zero.
pub fn round_sig(v: f64, digits: usize) -> f64 {
    if !v.is_finite() || v == 0. {
        return if v.is_finite() { 0. } else { v };
    }
    let digits = digits.clamp(1, 30);
    // 800 places hold every digit of a double exactly, so the formatter's own rounding never acts.
    let exact = format!("{:.800e}", v.abs());
    let Some((mantissa, exp)) = exact.split_once('e') else { return v };
    let ds: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).collect();
    let kept: u128 = std::str::from_utf8(&ds[..digits]).ok().and_then(|k| k.parse().ok()).unwrap_or(0);
    let n = kept + u128::from(ds[digits] >= b'5');
    let exp = exp.parse::<i32>().unwrap_or(0) - (digits as i32 - 1);
    format!("{n}e{exp}").parse::<f64>().map_or(v, |r| r.copysign(v)) + 0.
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

/// The engine's surface, which readings come from.
pub struct EngineSurface {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    /// MPa per vertex, the engine's von Mises.
    pub values: Vec<f64>,
    /// Zero when the reply carried none.
    pub displacement: Vec<[f32; 3]>,
}

/// The scene's triangles and the stress surface's, which the scene leaves its body out for.
pub fn drawn_triangles(scene: usize, stress: Option<&StressMesh>) -> usize {
    scene + stress.map_or(0, |m| m.indices.len() / 3)
}

/// The overlay's surface: the engine's mesh subdivided for drawing, with a linear colour per vertex and its
/// displacement, zero when none.
pub struct StressMesh {
    pub positions: Vec<[f32; 3]>,
    pub displacement: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    /// The engine triangle each drawn one lies in, and the (u, v) of its corners there.
    pub parent: Vec<u32>,
    pub local: Vec<[f32; 6]>,
    pub engine: EngineSurface,
    /// Whether the reply carried a displacement, so a probe can say how far a point moved.
    pub moves: bool,
}

impl StressMesh {
    /// The engine's surface as it is. None unless there is a value per vertex, a whole triangle and every index is in
    /// range.
    #[cfg(test)]
    pub fn new(
        positions: &[f64],
        indices: &[u32],
        values: &[f64],
        displacement: &[f64],
        range: (f64, f64),
    ) -> Option<Self> {
        Self::with_level(positions, indices, &[], values, displacement, range, 0)
    }

    /// Drawn finer than the engine's mesh, as many levels as [`refine::DRAWN_BUDGET`] allows, so the part bends and
    /// colours smoothly. `face_ids` is the B-rep face of each engine triangle, which keeps the edges between faces
    /// sharp.
    pub fn refined(
        positions: &[f64],
        indices: &[u32],
        face_ids: &[u32],
        values: &[f64],
        displacement: &[f64],
        range: (f64, f64),
    ) -> Option<Self> {
        let level = refine::refine_level(indices.len() / 3, refine::DRAWN_BUDGET);
        Self::with_level(positions, indices, face_ids, values, displacement, range, level)
    }

    pub fn with_level(
        positions: &[f64],
        indices: &[u32],
        face_ids: &[u32],
        values: &[f64],
        displacement: &[f64],
        range: (f64, f64),
        level: u8,
    ) -> Option<Self> {
        let n = positions.len() / 3;
        if n == 0 || indices.len() < 3 || values.len() != n || indices.iter().any(|&i| i as usize >= n) {
            return None;
        }
        let triples = |v: &[f64]| v.chunks_exact(3).map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]).collect();
        let moves = displacement.len() == positions.len();
        let indices = &indices[..indices.len() / 3 * 3];
        let engine = EngineSurface {
            positions: triples(&positions[..n * 3]),
            indices: indices.to_vec(),
            values: values.to_vec(),
            displacement: if moves { triples(displacement) } else { vec![[0.; 3]; n] },
        };
        let d = refine::refine_surface(
            &refine::Engine {
                positions,
                indices,
                face_ids,
                values,
                displacement: if moves { displacement } else { &[] },
            },
            level,
        );
        let drawn = d.positions.len() / 3;
        Some(Self {
            positions: triples(&d.positions),
            displacement: d.displacement.as_deref().map_or_else(|| vec![[0.; 3]; drawn], triples),
            colors: stress_colors(&d.values, range.0, range.1).into_iter().map(|c| c.map(linear)).collect(),
            indices: d.indices,
            parent: d.parent,
            local: d.local.iter().map(|l| l.map(|x| x as f32)).collect(),
            engine,
            moves,
        })
    }
}

/// What the renderer draws this frame.
#[derive(Clone)]
pub struct StressDraw {
    pub mesh: Arc<StressMesh>,
    pub scale: f32,
    /// The cap's colour, linear: the analysed body's [`super::paint::body_paint`], None for the bodies' grey.
    pub paint: Option<[f32; 3]>,
}

impl PartialEq for StressDraw {
    fn eq(&self, o: &Self) -> bool {
        Arc::ptr_eq(&self.mesh, &o.mesh) && self.scale == o.scale && self.paint == o.paint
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
    arrows: Vec<arrows::LoadArrow>,
    pins: Vec<pins::PinAxis>,
    pub(super) rims: rim::Rims,
    drags: arrow_drag::ArrowDrags,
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
        self.stress.shown.as_ref().map(|s| StressDraw {
            mesh: s.mesh.clone(),
            scale: s.pose() as f32,
            paint: super::paint::linear(super::paint::body_paint(self.doc(), &s.body)),
        })
    }
}

/// A rim or arrow drag keeps on while the pointer is off the view, over a panel or out of the window, as FundaCAD 1's
/// pointer capture, and ends on a release there. On the view its own handlers have it.
pub(super) fn capture_drag(view: Entity<Viewport>, hitbox: Hitbox, window: &mut Window) {
    let moved = (view.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        let (view, hitbox) = &moved;
        if phase == DispatchPhase::Capture && !hitbox.is_hovered(window) {
            view.update(cx, |v, cx| {
                v.rim_drag_to(e, false, cx);
                v.arrow_drag_to(e, false, cx);
            });
        }
    });
    window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
        if phase == DispatchPhase::Capture && e.button == MouseButton::Left && !hitbox.is_hovered(window) {
            view.update(cx, |v, cx| {
                v.rim_release(cx);
                v.arrow_release(cx);
            });
        }
    });
}

impl Viewport {
    pub(super) fn stress_drag_held(&self) -> bool {
        self.stress_rim_dragging() || self.stress_arrow_dragging()
    }
}
