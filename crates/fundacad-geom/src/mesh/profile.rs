//! Viewport tolerances. OCCT's relative deflection sizes the mesh per feature, so a 1 mm fillet meshes
//! finer than its face. The numbers were measured, re-measure before changing one.

use std::sync::atomic::{AtomicU64, Ordering};

/// The wire default tolerance, what the size scaling is relative to.
pub const DEFAULT_TOLERANCE: f64 = 0.1;

/// Relative linear deflection at the wire default.
pub const DEFAULT_RELATIVE_DEFLECTION: f64 = 0.002;

/// Angular deflection at shipping quality, radians. At 0.18 a 4 mm fillet on a
/// 20 mm cube still read as facets up close.
pub const VIEWPORT_ANG_TOL: f64 = 0.1;

/// The angle of a draft, see [`ViewportProfile::draft`].
pub const DRAFT_ANG_TOL: f64 = 0.35;

/// The deflection a draft allows inside a face over that along its edges. At 2 a 30 node limb lost visible bulges.
const DRAFT_INTERIOR: f64 = 1.5;

/// A body whose spline faces hold this many knot spans is drafted first. OCCT refines such a face by inserting points
/// one by one, and its time grows far faster than the face.
pub const DRAFT_SPANS: usize = 8;

/// Triangle budget of one displaced face in the viewport, for mesh passes.
pub const VIEWPORT_DENSITY_CAP: usize = 80_000;

/// `(bodies at or above, linear scale, angular)`: a large document is meshed
/// coarser so its reply fits the frame cap. From 200 bodies the angle eases to
/// 0.18, so the fine 0.1 does not grow a mid sized document's reply up to 1200.
pub const VIEWPORT_SIZE_TIERS: [(usize, f64, f64); 3] = [(2200, 4.0, 0.35), (1200, 2.0, 0.26), (200, 1.0, 0.18)];

/// `(faces at or above, linear scale, angular)`: where one body of that many
/// faces starts meshing, a guess that spares the 89,776 face Aventador STEP a
/// 379 MiB full quality pass. `fit` corrects it from the real payload.
pub const VIEWPORT_FACE_TIERS: [(usize, f64, f64); 2] = [(50_000, 8.0, 0.5), (20_000, 4.0, 0.35)];

/// `(linear scale, angular, the most one step finer grows the payload)`,
/// coarsest last. On three slices of the Aventador STEP scale 4 to full grew
/// up to 6x, 8 to 4 up to 1.6x and 16 to 8 up to 1.3x (`probe_mesh.log`).
pub const VIEWPORT_FIT_RUNGS: [(f64, f64, f64); 3] = [(4.0, 0.35, 8.0), (8.0, 0.5, 2.0), (16.0, 0.6, 1.5)];

/// Wire bytes one body may take, the frame cap less room for its header.
pub const SINGLE_BODY_BUDGET: usize = fundacad_protocol::MAX_FRAME / 8 * 7;

/// Meshes one body of `faces` faces with `mesh(profile, clean)`, which answers
/// the payload and its wire size. It starts on the face tier, steps coarser
/// while the payload is past `budget` and finer while the step surely fits,
/// never finer than `reply`. When no rung fits it keeps the coarsest, so the
/// frame cap still names the body.
pub fn fit<T>(
    reply: ViewportProfile,
    faces: usize,
    budget: usize,
    stopped: &dyn Fn() -> bool,
    mut mesh: impl FnMut(ViewportProfile, bool) -> (T, usize),
) -> T {
    let mut rungs = vec![(reply, 1.0)];
    for &(size_scale, angular, grows) in &VIEWPORT_FIT_RUNGS {
        if size_scale > reply.size_scale {
            rungs.push((ViewportProfile { size_scale, angular: angular.max(reply.angular) }, grows));
        }
    }
    let guess = reply.for_faces(faces);
    let start = rungs.iter().position(|r| r.0 == guess).unwrap_or(0);
    let mut at = start;
    let mut made = mesh(rungs[at].0, false);
    while made.1 > budget && at + 1 < rungs.len() && !stopped() {
        at += 1;
        drop(made);
        made = mesh(rungs[at].0, true);
    }
    let climb = at == start;
    while climb && at > 0 && made.1 as f64 * rungs[at].1 <= budget as f64 && !stopped() {
        let finer = mesh(rungs[at - 1].0, true);
        if finer.1 > budget {
            break;
        }
        made = finer;
        at -= 1;
    }
    made.0
}

/// How one reply's bodies are meshed, the same for every body in it but one
/// past a face tier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewportProfile {
    /// Multiplies the linear deflection; 1.0 is shipping quality.
    pub size_scale: f64,
    pub angular: f64,
}

impl Default for ViewportProfile {
    fn default() -> Self {
        viewport_profile(0)
    }
}

impl ViewportProfile {
    /// True surface normals and the seam weld ride only the full quality
    /// payload; the coarse tiers exist to fit the frame cap.
    pub fn display_normals(&self) -> bool {
        self.size_scale == 1.0
    }

    /// The profile a body with heavy spline faces is shown at first, `None` when it would be no coarser.
    pub fn draft(self) -> Option<ViewportProfile> {
        (self.angular < DRAFT_ANG_TOL).then_some(ViewportProfile { angular: DRAFT_ANG_TOL, ..self })
    }

    pub fn interior(&self) -> f64 {
        if self.size_scale == 1.0 && self.angular == DRAFT_ANG_TOL {
            DRAFT_INTERIOR
        } else {
            1.0
        }
    }

    /// The profile of one body of `faces` faces, never finer than the reply's.
    pub fn for_faces(self, faces: usize) -> ViewportProfile {
        match VIEWPORT_FACE_TIERS.iter().find(|t| faces >= t.0) {
            Some(&(_, size_scale, angular)) if size_scale > self.size_scale => {
                ViewportProfile { size_scale, angular: angular.max(self.angular) }
            }
            _ => self,
        }
    }
}

static PINNED_ANGLE: AtomicU64 = AtomicU64::new(0);

/// Replaces VIEWPORT_ANG_TOL for this process, for golden-check: the Python
/// answers it compares against were meshed at 0.18.
pub fn pin_viewport_angle(angular: f64) {
    PINNED_ANGLE.store(angular.to_bits(), Ordering::Relaxed);
}

pub fn viewport_profile(n_bodies: usize) -> ViewportProfile {
    let pinned = f64::from_bits(PINNED_ANGLE.load(Ordering::Relaxed));
    viewport_profile_at(n_bodies, if pinned > 0.0 { pinned } else { VIEWPORT_ANG_TOL })
}

/// The tier of `n_bodies` bodies, with `fine` the angle below the first tier.
/// A tier never meshes finer than `fine`.
pub fn viewport_profile_at(n_bodies: usize, fine: f64) -> ViewportProfile {
    for (threshold, scale, angular) in VIEWPORT_SIZE_TIERS {
        if n_bodies >= threshold {
            return ViewportProfile { size_scale: scale, angular: angular.max(fine) };
        }
    }
    ViewportProfile { size_scale: 1.0, angular: fine }
}

/// Relative mode sizes per feature itself, so there is no bounding box term.
pub fn effective_tolerance(requested: f64, size_scale: f64) -> f64 {
    let scale = (requested / DEFAULT_TOLERANCE) * size_scale;
    DEFAULT_RELATIVE_DEFLECTION * scale
}
