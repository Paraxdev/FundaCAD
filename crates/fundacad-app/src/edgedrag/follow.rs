//! How a dragged value follows the pointer: every pixel counts, the number is kept to what a pixel can tell apart, and
//! a target near by pulls it in and lets go again without a jump.

#[cfg(test)]
#[path = "follow_tests.rs"]
mod tests;

/// The screen pixels a target pulls from. Within half of them the value rests on it, further out it catches up.
pub const REACH_PX: f64 = 4.0;
/// Round values are targets only this far apart, so most of a drag runs free between them.
const ROUND_GAP_PX: f64 = 32.0;
const FINEST: f64 = 1e-3;

fn known(per_px: f64) -> Option<f64> {
    let p = per_px.abs();
    (p > 0.0 && p.is_finite()).then_some(p)
}

/// The largest power of ten no larger than a pixel, a tenth of it when `fine`.
pub fn quantum(per_px: f64, fine: bool) -> f64 {
    let Some(p) = known(per_px) else { return FINEST };
    let q = 10f64.powi((p * 1.001).log10().floor() as i32);
    (if fine { q / 10.0 } else { q }).max(FINEST)
}

/// The 1, 2, 5 step the round targets stand at.
pub fn round_gap(per_px: f64) -> f64 {
    let Some(p) = known(per_px) else { return f64::INFINITY };
    let want = p * ROUND_GAP_PX;
    let decade = 10f64.powf(want.log10().floor());
    [1.0, 2.0, 5.0, 10.0].iter().map(|m| m * decade).find(|s| *s >= want * 0.999).unwrap_or(decade * 10.0)
}

/// `v` on the grid of `q`, free of the float noise of n * 0.1.
pub fn rounded(v: f64, q: f64) -> f64 {
    ((v / q).round() * q * 1e6).round() / 1e6 + 0.0
}

/// The multiples of `gap` on both sides of `v`.
pub fn beside(v: f64, gap: f64) -> [f64; 2] {
    if !(gap > 0.0 && gap.is_finite() && v.is_finite()) {
        return [f64::NAN; 2];
    }
    let low = (v / gap).floor();
    [low, low + 1.0].map(|n| (n * gap * 1e6).round() / 1e6 + 0.0)
}

/// `raw` pulled to the nearest of `targets`, each with its rank, and whether it rests on one. A target too near one of
/// a better rank does not count. Between two that stand close each pulls half way, so the value never jumps.
pub fn pull(raw: f64, targets: &[(f64, u8)], reach: f64) -> (f64, Option<u8>) {
    let counts = |&(t, rank): &(f64, u8)| {
        t.is_finite() && !targets.iter().any(|(o, r)| *r < rank && (o - t).abs() < reach * 2.0)
    };
    let kept: Vec<(f64, u8)> = targets.iter().copied().filter(counts).collect();
    let Some(&(t, rank)) = kept.iter().min_by(|a, b| (a.0 - raw).abs().total_cmp(&(b.0 - raw).abs())) else {
        return (raw, None);
    };
    let gap = kept.iter().map(|(o, _)| (o - t).abs()).filter(|d| *d > 0.0).fold(f64::INFINITY, f64::min);
    let (off, reach) = (raw - t, reach.min(gap / 2.0));
    if off.abs() <= reach / 2.0 {
        (t, Some(rank))
    } else if off.abs() < reach {
        (t + off.signum() * (off.abs() * 2.0 - reach), None)
    } else {
        (raw, None)
    }
}

/// `raw` as a plain value drag shows and stores it: pulled to round values and to the `start` it was taken at, unless
/// `fine`, which steps a tenth as far and is pulled to nothing.
pub fn follow(raw: f64, start: f64, per_px: f64, fine: bool) -> f64 {
    if !raw.is_finite() || (raw - start).abs() < 1e-9 {
        return start;
    }
    let q = quantum(per_px, fine);
    if fine || known(per_px).is_none() {
        return rounded(raw, q);
    }
    let [a, b] = beside(raw, round_gap(per_px));
    match pull(raw, &[(start, 0), (a, 1), (b, 1)], per_px.abs() * REACH_PX) {
        (v, Some(_)) => v,
        (v, None) => rounded(v, q),
    }
}
