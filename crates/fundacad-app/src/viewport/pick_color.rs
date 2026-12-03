//! pickColors.ts pickColor: the theme accent kept in hue, its chroma lifted and its lightness moved off the colour under
//! it until the pick, laid over that colour at its opacity, clears a contrast floor.

#[cfg(test)]
#[path = "pick_color_tests.rs"]
mod tests;

/// highlight.ts DEFAULT_BODY, the body colour an edge pick is measured against.
pub const DEFAULT_BODY: u32 = 0x9aa7b4;
/// MIN_CONTRAST.select, the WCAG ratio a selected edge clears, painted opaque (PICK_ALPHA.edge.select is 1).
const SELECT_FLOOR: f64 = 3.0;
const NEUTRAL_CHROMA: f64 = 0.02;
const MIN_CHROMA: f64 = 0.12;

fn channels(hex: u32) -> [f64; 3] {
    [(hex >> 16) & 255, (hex >> 8) & 255, hex & 255].map(|c| f64::from(c) / 255.0)
}

fn to_hex(c: [f64; 3]) -> u32 {
    c.iter().fold(0, |h, v| (h << 8) | (v.clamp(0.0, 1.0) * 255.0).round() as u32)
}

fn to_linear(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(v: f64) -> f64 {
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

fn luminance(hex: u32) -> f64 {
    let [r, g, b] = channels(hex).map(to_linear);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub fn contrast_ratio(a: u32, b: u32) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// [L 0..1, C, h degrees]
fn oklch(hex: u32) -> [f64; 3] {
    let [r, g, b] = channels(hex).map(to_linear);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let big_l = 0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s;
    let h = bb.atan2(a).to_degrees();
    [big_l, a.hypot(bb), if h < 0.0 { h + 360.0 } else { h }]
}

fn linear_from_oklch(big_l: f64, c: f64, h: f64) -> [f64; 3] {
    let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
    let l = (big_l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m = (big_l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s = (big_l - 0.0894841775 * a - 1.291485548 * b).powi(3);
    [
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
    ]
}

/// Chroma is given up, never lightness or hue, to land inside sRGB.
fn from_oklch(big_l: f64, c: f64, h: f64) -> u32 {
    let inside = |c: f64| linear_from_oklch(big_l, c, h).iter().all(|v| (-1e-4..=1.0 + 1e-4).contains(v));
    let mut c = c;
    if !inside(c) {
        let (mut lo, mut hi) = (0.0, c);
        for _ in 0..18 {
            let mid = (lo + hi) / 2.0;
            if inside(mid) {
                lo = mid
            } else {
                hi = mid
            }
        }
        c = lo;
    }
    to_hex(linear_from_oklch(big_l, c, h).map(|v| to_srgb(v.clamp(0.0, 1.0))))
}

/// highlight.ts edgeSelectColor: a selected edge in `accent` over the default body and the viewport `ground`.
pub fn edge_select(accent: u32, ground: u32) -> u32 {
    let unders = [DEFAULT_BODY, ground];
    let seen = |c: u32| unders.iter().map(|u| contrast_ratio(c, *u)).fold(f64::INFINITY, f64::min);
    let [la, ca, h] = oklch(accent);
    let c = if ca < NEUTRAL_CHROMA { ca } else { ca.max(MIN_CHROMA) };
    if c == ca && seen(accent) >= SELECT_FLOOR {
        return accent;
    }
    let mut best = from_oklch(la, c, h);
    let mut best_seen = seen(best);
    if best_seen >= SELECT_FLOOR {
        return best;
    }
    // The smallest lightness step that clears the floor, the darker and the lighter side in turn.
    for i in 1..=100 {
        let step = f64::from(i) * 0.01;
        for l in [la - step, la + step] {
            if !(0.0..=1.0).contains(&l) {
                continue;
            }
            let cand = from_oklch(l, c, h);
            let s = seen(cand);
            if s >= SELECT_FLOOR {
                return cand;
            }
            if s > best_seen {
                (best, best_seen) = (cand, s);
            }
        }
    }
    best
}
