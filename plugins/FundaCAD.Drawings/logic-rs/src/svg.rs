//! The sheet as an SVG with its lettering embedded.

use std::fmt::Write as _;

use crate::flat::P;
use crate::font::n;
use crate::page::{width, Anchor, Mark, Pen, CAPITAL};

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let v = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            s.push(if k > c.len() { '=' } else { char::from(T[(v >> (18 - 6 * k)) as usize & 63]) });
        }
    }
    s
}

fn escaped(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            // XML 1.0 has no way to write the other control characters.
            c if c.is_control() => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

fn path(m: &Mark) -> Option<(Pen, String)> {
    let mut s = String::new();
    match m {
        Mark::Line { points, close, pen } => {
            for (i, p) in points.iter().enumerate() {
                let _ = write!(s, "{}{} {}", if i == 0 { "M" } else { "L" }, n(p[0]), n(p[1]));
            }
            if *close {
                s.push('Z');
            }
            Some((*pen, s))
        }
        Mark::Arc { c, r, a0, sweep, pen } => {
            let on = |a: f64| [c[0] + r * a.to_radians().cos(), c[1] + r * a.to_radians().sin()];
            // One arc command cannot go all the way round.
            let parts = if sweep.abs() > 180.0 { 2 } else { 1 };
            let from = on(*a0);
            let _ = write!(s, "M{} {}", n(from[0]), n(from[1]));
            for i in 1..=parts {
                let to = on(a0 + sweep * f64::from(i) / f64::from(parts));
                let _ = write!(s, "A{r} {r} 0 0 {} {} {}", u8::from(*sweep > 0.0), n(to[0]), n(to[1]), r = n(*r));
            }
            Some((*pen, s))
        }
        _ => None,
    }
}

pub fn write(size: P, marks: &[Mark], font: &[u8], title: &str) -> Vec<u8> {
    let mut o = String::new();
    let (w, h) = (n(size[0]), n(size[1]));
    let _ = write!(
        o,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n<title>{}</title>\n<style>@font-face{{font-family:\"Drawing\";src:url(data:font/ttf;base64,{}) format(\"truetype\")}}text{{font-family:\"Drawing\",monospace;white-space:pre}}</style>\n<rect width=\"{w}\" height=\"{h}\" fill=\"#fff\"/>\n",
        escaped(title),
        base64(font)
    );
    let mut open: Option<(Pen, String)> = None;
    let flush = |o: &mut String, open: &mut Option<(Pen, String)>| {
        let Some((pen, d)) = open.take() else { return };
        let dash = pen.layer.dash();
        let _ = write!(o, "<path d=\"{d}\" fill=\"none\" stroke=\"#000\" stroke-width=\"{}\"", n(pen.width));
        if dash.is_empty() {
            o.push_str(" stroke-linecap=\"round\" stroke-linejoin=\"round\"");
        } else {
            let _ = write!(o, " stroke-dasharray=\"{}\"", dash.iter().map(|d| n(*d)).collect::<Vec<_>>().join(" "));
        }
        o.push_str("/>\n");
    };
    for m in marks {
        if let Some((pen, d)) = path(m) {
            match &mut open {
                Some((p, all)) if *p == pen => all.push_str(&d),
                _ => {
                    flush(&mut o, &mut open);
                    open = Some((pen, d));
                }
            }
            continue;
        }
        flush(&mut o, &mut open);
        match m {
            Mark::Fill { points, .. } => {
                let p: Vec<String> = points.iter().map(|p| format!("{},{}", n(p[0]), n(p[1]))).collect();
                let _ = writeln!(o, "<polygon points=\"{}\"/>", p.join(" "));
            }
            Mark::Text { text, at, size, turn, anchor, .. } => {
                let (x, y) = (n(at[0]), n(at[1]));
                let anchor = match anchor {
                    Anchor::Start => "start",
                    Anchor::Middle => "middle",
                    Anchor::End => "end",
                };
                let _ =
                    write!(o, "<text x=\"{x}\" y=\"{y}\" font-size=\"{}\" text-anchor=\"{anchor}\"", n(size / CAPITAL));
                if turn.abs() > 1e-6 {
                    let _ = write!(o, " transform=\"rotate({} {x} {y})\"", n(-turn));
                }
                let _ = writeln!(o, " textLength=\"{}\">{}</text>", n(width(text, *size)), escaped(text));
            }
            _ => {}
        }
    }
    flush(&mut o, &mut open);
    o.push_str("</svg>\n");
    o.into_bytes()
}
