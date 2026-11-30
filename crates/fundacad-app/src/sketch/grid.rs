//! The sketch grid, FundaCAD 1's planeGrid: a lattice on the plane around the view centre, a minor cell near 64
//! pixels, every fifth line brighter, running past every viewport edge and never fading.

use glam::DVec2;

/// planeGrid.ts GRID_CELL_PX, the size a minor cell aims for on screen, the ground grid's too.
pub const CELL_PX: f64 = 64.0;
pub const MAJOR_EVERY: i64 = 5;
/// Reach from the view centre as a multiple of the viewport diagonal.
pub const COVER: f64 = 1.5;
/// Lines per axis past which the inputs must be wrong.
const MAX_LINES: i64 = 512;
/// A snap lattice finer than this is smaller than a cursor can aim at.
pub const MIN_SNAP_STEP: f64 = 0.01;
/// Lift off the plane in pixels, a sketch on a face is coplanar with it and would z-fight.
pub const LIFT_PX: f64 = 0.75;

pub const MINOR: u32 = 0x2c333a;
pub const MAJOR: u32 = 0x44505c;

/// units.ts niceStep: `rough` rounded to 1, 2 or 5 times a power of ten.
pub fn nice_step(rough: f64) -> f64 {
    if !(rough > 0.0 && rough.is_finite()) {
        return 1.0;
    }
    let pow = 10f64.powf(rough.log10().floor());
    let base = rough / pow;
    let nice = if base < 1.5 {
        1.0
    } else if base < 3.5 {
        2.0
    } else if base < 7.5 {
        5.0
    } else {
        10.0
    };
    nice * pow
}

/// Minor line spacing in mm for `mm_per_px`.
pub fn step(mm_per_px: f64) -> f64 {
    nice_step(mm_per_px * CELL_PX)
}

/// The lattice the cursor snaps to is the drawn one.
pub fn snap_step(mm_per_px: f64) -> f64 {
    let s = step(mm_per_px);
    if s.is_finite() && s > 0.0 {
        s.max(MIN_SNAP_STEP)
    } else {
        MIN_SNAP_STEP
    }
}

/// The lift along the plane normal in mm for `mm_per_px`.
pub fn lift(mm_per_px: f64) -> f64 {
    let l = mm_per_px * LIFT_PX;
    if l > 0.0 && l.is_finite() {
        l
    } else {
        0.0
    }
}

/// How far the lattice runs from the view centre in mm.
pub fn reach(mm_per_px: f64, diagonal_px: f64) -> f64 {
    let r = mm_per_px * diagonal_px * COVER;
    if r > 0.0 && r.is_finite() {
        r
    } else {
        0.0
    }
}

#[derive(Debug, Default, PartialEq)]
pub struct Lines {
    pub minor: Vec<(DVec2, DVec2)>,
    pub major: Vec<(DVec2, DVec2)>,
}

/// Lines at whole multiples of `step`, so the majors stay pinned to the sketch origin, each with both ends outside
/// the square `reach` around `c`.
pub fn lines(c: DVec2, step: f64, reach: f64) -> Lines {
    let mut out = Lines::default();
    if !(step > 0.0 && reach > 0.0 && step.is_finite() && reach.is_finite() && c.is_finite()) {
        return out;
    }
    let (i0, i1) = (((c.x - reach) / step).floor() as i64, ((c.x + reach) / step).ceil() as i64);
    let (j0, j1) = (((c.y - reach) / step).floor() as i64, ((c.y + reach) / step).ceil() as i64);
    if i1 - i0 + 1 > MAX_LINES || j1 - j0 + 1 > MAX_LINES {
        return out;
    }
    let (x0, x1, y0, y1) = (i0 as f64 * step, i1 as f64 * step, j0 as f64 * step, j1 as f64 * step);
    let mut put = |k: i64, seg| if k.rem_euclid(MAJOR_EVERY) == 0 { out.major.push(seg) } else { out.minor.push(seg) };
    for i in i0..=i1 {
        let x = i as f64 * step;
        put(i, (DVec2::new(x, y0), DVec2::new(x, y1)));
    }
    for j in j0..=j1 {
        let y = j as f64 * step;
        put(j, (DVec2::new(x0, y), DVec2::new(x1, y)));
    }
    out
}
