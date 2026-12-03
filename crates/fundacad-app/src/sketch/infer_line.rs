//! FundaCAD 1's inferLine: whether a fresh line was meant horizontal or vertical. With grid snap on the lattice is
//! intent, ends sharing y or x are exact and a deliberate one cell offset gets nothing, else the 3 degree guess runs.

use glam::DVec2;

pub const INFER_TOL_DEG: f64 = 3.0;

/// Tolerance relative to `step`, the lattice is 0.01 mm at one zoom and 50 mm at another.
pub fn on_lattice(v: f64, step: f64) -> bool {
    if !(step > 0.0) || !step.is_finite() || !v.is_finite() {
        return false;
    }
    let k = v / step;
    (k - k.round()).abs() <= 1e-6
}

/// `step` is the snap lattice, 0 with grid snap off. `tol_deg` 0 turns the guess off but keeps the exact rules.
pub fn infer_line_direction(a: DVec2, b: DVec2, step: f64, tol_deg: f64) -> Option<&'static str> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    if step > 0.0 && [a.x, a.y, b.x, b.y].iter().all(|v| on_lattice(*v, step)) {
        // Exhaustive: two lattice points that share neither coordinate are a deliberate diagonal.
        return if a.y == b.y && a.x != b.x {
            Some("horizontal")
        } else if a.x == b.x && a.y != b.y {
            Some("vertical")
        } else {
            None
        };
    }
    let ang = (b.y - a.y).atan2(b.x - a.x).to_degrees();
    let norm = ((ang % 180.0) + 180.0) % 180.0;
    if norm.min(180.0 - norm) <= tol_deg {
        Some("horizontal")
    } else if (norm - 90.0).abs() <= tol_deg {
        Some("vertical")
    } else {
        None
    }
}
