//! The colour sums behind the colour picker: sRGB `0xrrggbb` to hue, saturation and value and back, and hex text.

#[cfg(test)]
#[path = "colour_tests.rs"]
mod tests;

/// `[hue in degrees 0..360, saturation 0..1, value 0..1]`.
pub type Hsv = [f32; 3];

pub fn rgb_to_hsv(c: u32) -> Hsv {
    let [r, g, b] = [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff].map(|v| v as f32 / 255.0);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let h = if d == 0.0 {
        0.0
    } else if max == r {
        60.0 * ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        60.0 * ((b - r) / d + 2.0)
    } else {
        60.0 * ((r - g) / d + 4.0)
    };
    let s = if max == 0.0 { 0.0 } else { d / max };
    [h, s, max]
}

pub fn hsv_to_rgb([h, s, v]: Hsv) -> u32 {
    let h = if h.is_finite() { h.rem_euclid(360.0) } else { 0.0 };
    let (s, v) = (s.clamp(0.0, 1.0), v.clamp(0.0, 1.0));
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0).rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let [r, g, b] = [r, g, b].map(|ch| ((ch + m) * 255.0).round().clamp(0.0, 255.0) as u32);
    (r << 16) | (g << 8) | b
}

/// `c` as hue, saturation and value, keeping `held`'s hue where `c` has none (a grey) and its saturation too where
/// `c` is black, so dragging into a corner of the square does not lose the hue.
pub fn rehue(c: u32, held: Hsv) -> Hsv {
    let [h, s, v] = rgb_to_hsv(c);
    if v == 0.0 {
        [held[0], held[1], 0.0]
    } else if s == 0.0 {
        [held[0], 0.0, v]
    } else {
        [h, s, v]
    }
}

/// `#rgb`, `rgb`, `#rrggbb` and `rrggbb` in any case, around spaces.
pub fn parse_hex(text: &str) -> Option<u32> {
    let t = text.trim();
    let t = t.strip_prefix('#').unwrap_or(t);
    if !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(t, 16).ok();
    match t.len() {
        3 => v.map(|v| {
            let (r, g, b) = ((v >> 8) & 0xf, (v >> 4) & 0xf, v & 0xf);
            (r * 17) << 16 | (g * 17) << 8 | b * 17
        }),
        6 => v,
        _ => None,
    }
}

/// Lower case `#rrggbb`, as FC1's `<input type="color">` gives it.
pub fn to_hex(c: u32) -> String {
    format!("#{:06x}", c & 0xff_ffff)
}
