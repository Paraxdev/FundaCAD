//! Which color pairs of an uploaded palette fall short of WCAG contrast, FundaCAD 1's describeFailures over the pairs
//! made of the file's own tokens.

use super::{Palette, Rgb};
use crate::i18n::tr;

#[cfg(test)]
#[path = "shortfall_tests.rs"]
mod tests;

const TEXT: f32 = 4.5;
const LINE: f32 = 3.;
/// How many pairs the message names.
const NAMED: usize = 3;

#[derive(Debug, PartialEq)]
pub struct Short {
    pub fg: &'static str,
    pub on: &'static str,
    pub ratio: f32,
    pub min: f32,
}

/// Every pair under its minimum, worst first.
pub fn of(p: &Palette) -> Vec<Short> {
    let surfaces = [("--panel", p.panel), ("--panel-2", p.panel_2), ("--raised", p.raised), ("--raised-2", p.raised_2)];
    let view = ("--viewport-bg", p.viewport_bg);
    let mut pairs: Vec<((&'static str, Rgb), (&'static str, Rgb), f32)> = Vec::new();
    for fg in [("--text", p.text), ("--text-dim", p.text_dim), ("--text-mute", p.text_mute)] {
        pairs.extend(surfaces.map(|on| (fg, on, TEXT)));
    }
    pairs.push((("--on-accent", p.on_accent), ("--accent", p.accent), TEXT));
    for fg in [("--ok", p.ok), ("--warn", p.warn), ("--error", p.error)] {
        pairs.extend([surfaces[0], surfaces[1]].map(|on| (fg, on, TEXT)));
    }
    pairs.extend(surfaces.map(|on| (("--accent", p.accent), on, LINE)));
    pairs.extend([surfaces[0], surfaces[2]].map(|on| (("--line-strong", p.line_strong), on, LINE)));
    if let Some(edge) = p.control_edge {
        pairs.extend([surfaces[0], surfaces[1]].map(|on| (("--control-edge", edge), on, LINE)));
    }
    let drawn = [
        ("--pick-line", p.pick_line),
        ("--axis-x", p.axis_x),
        ("--axis-y", p.axis_y),
        ("--axis-z", p.axis_z),
        ("--sketch-free", p.sketch_free),
        ("--sketch-defined", p.sketch_defined),
        ("--sketch-construction", p.sketch_construction),
        ("--sketch-projected", p.sketch_projected),
        ("--sketch-projected-stale", p.sketch_projected_stale),
        ("--sketch-loose-open", p.sketch_loose_open),
        ("--sketch-loose-untied", p.sketch_loose_untied),
        ("--sketch-aid", p.sketch_aid),
        ("--sketch-snap", p.sketch_snap),
        ("--sketch-preview", p.sketch_preview),
    ];
    pairs.extend(drawn.map(|fg| (fg, view, LINE)));
    let mut out: Vec<Short> = pairs
        .into_iter()
        .map(|((fg, c), (on, under), min)| {
            let under = under.over(p.bg.opaque());
            Short { fg, on, ratio: (c.over(under).contrast(under) * 100.).round() / 100., min }
        })
        .filter(|s| s.ratio < s.min)
        .collect();
    out.sort_by(|a, b| (a.ratio / a.min).total_cmp(&(b.ratio / b.min)));
    out
}

/// One sentence naming the worst pairs, None when every pair passes.
pub fn describe(short: &[Short]) -> Option<String> {
    if short.is_empty() {
        return None;
    }
    let mut pairs: Vec<String> = short
        .iter()
        .take(NAMED)
        .map(|s| tr!("prefs.theme.pair", fg = s.fg, on = s.on, ratio = f64::from(s.ratio), min = f64::from(s.min)))
        .collect();
    if short.len() > NAMED {
        pairs.push(tr!("prefs.theme.morePairs", n = short.len() - NAMED));
    }
    Some(tr!("prefs.theme.lowContrast", n = short.len(), pairs = pairs.join("; ")))
}
