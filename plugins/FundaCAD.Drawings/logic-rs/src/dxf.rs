//! The sheet as a DXF of release 12, which every program reads: millimetres of the page, a layer for each kind of
//! line.

use std::fmt::Write as _;

use crate::flat::P;
use crate::font::n;
use crate::page::{Anchor, Layer, Mark};

fn linetype(l: Layer) -> &'static str {
    match l {
        Layer::Hidden => "HIDDEN",
        Layer::Center => "CENTER",
        _ => "CONTINUOUS",
    }
}

/// Text in the plain ASCII of the format, other characters by their code.
fn plain(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            'Ø' => o.push_str("%%c"),
            '°' => o.push_str("%%d"),
            '±' => o.push_str("%%p"),
            ' '..='~' => o.push(c),
            c if c.is_control() => o.push(' '),
            c => {
                let mut b = [0; 2];
                for u in c.encode_utf16(&mut b) {
                    let _ = write!(o, "\\U+{u:04X}");
                }
            }
        }
    }
    o
}

struct Out {
    s: String,
    height: f64,
}

impl Out {
    fn put(&mut self, code: u16, v: impl std::fmt::Display) {
        let _ = write!(self.s, "{code}\r\n{v}\r\n");
    }

    fn entity(&mut self, kind: &str, l: Layer) {
        self.put(0, kind);
        self.put(8, l.name());
    }

    /// The point under group `code`, y up.
    fn point(&mut self, code: u16, p: P) {
        self.put(code, n(p[0]));
        self.put(code + 10, n(self.height - p[1]));
        self.put(code + 20, "0");
    }
}

pub fn write(size: P, marks: &[Mark]) -> Vec<u8> {
    let mut o = Out { s: String::new(), height: size[1] };
    o.put(0, "SECTION");
    o.put(2, "HEADER");
    o.put(9, "$ACADVER");
    o.put(1, "AC1009");
    o.put(9, "$INSUNITS");
    o.put(70, 4);
    o.put(9, "$EXTMIN");
    o.point(10, [0.0, size[1]]);
    o.put(9, "$EXTMAX");
    o.point(10, [size[0], 0.0]);
    o.put(0, "ENDSEC");

    o.put(0, "SECTION");
    o.put(2, "TABLES");
    o.put(0, "TABLE");
    o.put(2, "LTYPE");
    o.put(70, 3);
    for (name, dash) in [("CONTINUOUS", &[][..]), ("HIDDEN", Layer::Hidden.dash()), ("CENTER", Layer::Center.dash())] {
        o.put(0, "LTYPE");
        o.put(2, name);
        o.put(70, 0);
        o.put(3, name);
        o.put(72, 65);
        o.put(73, dash.len());
        o.put(40, n(dash.iter().sum()));
        for (i, d) in dash.iter().enumerate() {
            o.put(49, n(if i % 2 == 0 { *d } else { -d }));
        }
    }
    o.put(0, "ENDTAB");
    o.put(0, "TABLE");
    o.put(2, "LAYER");
    o.put(70, Layer::ALL.len());
    for l in Layer::ALL {
        o.put(0, "LAYER");
        o.put(2, l.name());
        o.put(70, 0);
        o.put(62, 7);
        o.put(6, linetype(l));
    }
    o.put(0, "ENDTAB");
    o.put(0, "ENDSEC");

    o.put(0, "SECTION");
    o.put(2, "ENTITIES");
    for m in marks {
        match m {
            Mark::Line { points, close: false, pen } if points.len() == 2 => {
                o.entity("LINE", pen.layer);
                o.point(10, points[0]);
                o.point(11, points[1]);
            }
            Mark::Line { points, close, pen } => {
                o.entity("POLYLINE", pen.layer);
                o.put(66, 1);
                o.point(10, [0.0, size[1]]);
                o.put(70, u8::from(*close));
                for p in points {
                    o.entity("VERTEX", pen.layer);
                    o.point(10, *p);
                }
                o.entity("SEQEND", pen.layer);
            }
            Mark::Arc { c, r, a0, sweep, pen } => {
                let whole = sweep.abs() > 360.0 - 1e-6;
                o.entity(if whole { "CIRCLE" } else { "ARC" }, pen.layer);
                o.point(10, *c);
                o.put(40, n(*r));
                if !whole {
                    // Turned over with the page, the arc runs the other way round.
                    let (a, b) = (-a0, -(a0 + sweep));
                    let (from, to) = if *sweep > 0.0 { (b, a) } else { (a, b) };
                    o.put(50, n(from.rem_euclid(360.0)));
                    o.put(51, n(to.rem_euclid(360.0)));
                }
            }
            Mark::Fill { points, layer } => {
                o.entity("SOLID", *layer);
                let last = points.len() - 1;
                for (i, code) in [10, 11, 12, 13].into_iter().enumerate() {
                    o.point(code, points[i.min(last)]);
                }
            }
            Mark::Text { text, at, size, turn, anchor, layer } => {
                o.entity("TEXT", *layer);
                o.point(10, *at);
                o.put(40, n(*size));
                o.put(1, plain(text));
                o.put(50, n(*turn));
                let side = match anchor {
                    Anchor::Start => 0,
                    Anchor::Middle => 1,
                    Anchor::End => 2,
                };
                if side > 0 {
                    o.put(72, side);
                    o.point(11, *at);
                }
            }
            Mark::Outline { .. } => {}
        }
    }
    o.put(0, "ENDSEC");
    o.put(0, "EOF");
    o.s.into_bytes()
}
