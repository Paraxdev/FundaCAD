//! The sheet as a one page PDF at its true size, lines as lines and text as text.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use miniz_oxide::deflate::compress_to_vec_zlib;

use crate::flat::P;
use crate::font::{n, Font};
use crate::page::{wide, width, Anchor, Mark, Pen, CAPITAL};

const POINTS: f64 = 72.0 / 25.4;

/// A reader's own face for the characters the bundled one lacks: name, character map, and its character collection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Asian(&'static str, &'static str, &'static str, u8);

const JAPANESE: Asian = Asian("HeiseiKakuGo-W5", "UniJIS-UTF16-H", "Japan1", 4);
const CHINESE: Asian = Asian("STSong-Light", "UniGB-UTF16-H", "GB1", 4);
const KOREAN: Asian = Asian("HYGoThic-Medium", "UniKS-UTF16-H", "Korea1", 1);

fn asian(text: &str, locale: &str) -> Asian {
    let has = |r: std::ops::RangeInclusive<u32>| text.chars().any(|c| r.contains(&(c as u32)));
    if has(0xAC00..=0xD7A3) {
        KOREAN
    } else if has(0x3040..=0x30FF) || locale.starts_with("ja") {
        JAPANESE
    } else {
        CHINESE
    }
}

struct Doc {
    out: Vec<u8>,
    at: Vec<usize>,
}

impl Doc {
    fn object(&mut self, id: usize, body: &[u8]) {
        if self.at.len() < id {
            self.at.resize(id, 0);
        }
        self.at[id - 1] = self.out.len();
        self.out.extend(format!("{id} 0 obj\n").bytes());
        self.out.extend(body);
        self.out.extend(b"\nendobj\n");
    }

    fn stream(&mut self, id: usize, more: &str, data: &[u8]) {
        let z = compress_to_vec_zlib(data, 6);
        let mut body = format!("<< /Length {} /Filter /FlateDecode{more} >>\nstream\n", z.len()).into_bytes();
        body.extend(z);
        body.extend(b"\nendstream");
        self.object(id, &body);
    }
}

fn hex(s: &str) -> String {
    s.encode_utf16().fold(String::new(), |mut o, u| {
        let _ = write!(o, "{u:04X}");
        o
    })
}

fn arc(o: &mut String, c: P, r: f64, a0: f64, sweep: f64) {
    let parts = (sweep.abs() / 90.0).ceil().max(1.0) as usize;
    let step = (sweep / parts as f64).to_radians();
    let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
    let mut a = a0.to_radians();
    let on = |a: f64| [c[0] + r * a.cos(), c[1] + r * a.sin()];
    let p = on(a);
    let _ = writeln!(o, "{} {} m", n(p[0]), n(p[1]));
    for _ in 0..parts {
        let (p, q) = (on(a), on(a + step));
        let c1 = [p[0] - k * a.sin(), p[1] + k * a.cos()];
        let c2 = [q[0] + k * (a + step).sin(), q[1] - k * (a + step).cos()];
        let v = [c1, c2, q].map(|p| format!("{} {}", n(p[0]), n(p[1]))).join(" ");
        let _ = writeln!(o, "{v} c");
        a += step;
    }
}

struct Lettering<'a> {
    font: &'a Font<'a>,
    locale: &'a str,
    /// The glyphs written and the characters they stand for.
    used: BTreeMap<u16, char>,
    asian: Vec<Asian>,
}

impl Lettering<'_> {
    fn set(&mut self, o: &mut String, text: &str, at: P, size: f64, turn: f64, anchor: Anchor) {
        let (s, c) = turn.to_radians().sin_cos();
        let back = match anchor {
            Anchor::Start => 0.0,
            Anchor::Middle => width(text, size) / 2.0,
            Anchor::End => width(text, size),
        };
        let mut pen = [at[0] - back * c, at[1] + back * s];
        let em = size / CAPITAL;
        let theirs = asian(text, self.locale);
        let chars: Vec<char> = text.chars().collect();
        for run in chars.chunk_by(|a, b| wide(*a) == wide(*b)) {
            let (name, codes) = if wide(run[0]) {
                let i = self.asian.iter().position(|a| *a == theirs).unwrap_or_else(|| {
                    self.asian.push(theirs);
                    self.asian.len() - 1
                });
                (format!("A{i}"), hex(&run.iter().collect::<String>()))
            } else {
                let mut codes = String::new();
                for c in run {
                    let g = self.font.glyph(*c).unwrap_or(0);
                    self.used.entry(g).or_insert(*c);
                    let _ = write!(codes, "{g:04X}");
                }
                ("F0".to_owned(), codes)
            };
            let m = [c, -s, -s, -c].map(|v| format!("{v:.5}")).join(" ");
            let _ = writeln!(o, "BT /{name} {} Tf {m} {} {} Tm <{codes}> Tj ET", n(em), n(pen[0]), n(pen[1]));
            let w = width(&run.iter().collect::<String>(), size);
            pen = [pen[0] + w * c, pen[1] - w * s];
        }
    }
}

fn content(size: P, marks: &[Mark], letters: &mut Lettering) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "{k:.6} 0 0 -{k:.6} 0 {:.4} cm 1 j", size[1] * POINTS, k = POINTS);
    let mut pen: Option<Pen> = None;
    for m in marks {
        if let Mark::Line { pen: p, .. } | Mark::Arc { pen: p, .. } = m {
            if pen != Some(*p) {
                let dash = p.layer.dash();
                let d: Vec<String> = dash.iter().map(|d| n(*d)).collect();
                let _ = writeln!(o, "{} w [{}] 0 d {} J", n(p.width), d.join(" "), u8::from(dash.is_empty()));
                pen = Some(*p);
            }
        }
        let trace = |o: &mut String, points: &[P]| {
            for (i, p) in points.iter().enumerate() {
                let _ = writeln!(o, "{} {} {}", n(p[0]), n(p[1]), if i == 0 { "m" } else { "l" });
            }
        };
        match m {
            Mark::Line { points, close, .. } => {
                trace(&mut o, points);
                o.push_str(if *close { "s\n" } else { "S\n" });
            }
            Mark::Arc { c, r, a0, sweep, .. } => {
                arc(&mut o, *c, *r, *a0, *sweep);
                o.push_str(if sweep.abs() > 360.0 - 1e-6 { "s\n" } else { "S\n" });
            }
            Mark::Fill { points, .. } => {
                trace(&mut o, points);
                o.push_str("f\n");
            }
            Mark::Text { text, at, size, turn, anchor, .. } => {
                letters.set(&mut o, text, *at, *size, *turn, *anchor);
            }
            Mark::Outline { .. } => {}
        }
    }
    o
}

fn to_unicode(used: &BTreeMap<u16, char>) -> String {
    let mut o = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let all: Vec<(&u16, &char)> = used.iter().collect();
    for part in all.chunks(100) {
        let _ = writeln!(o, "{} beginbfchar", part.len());
        for (g, c) in part {
            let _ = writeln!(o, "<{g:04X}> <{}>", hex(&c.to_string()));
        }
        o.push_str("endbfchar\n");
    }
    o.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    o
}

pub fn write(size: P, marks: &[Mark], font: &Font, title: &str, locale: &str) -> Vec<u8> {
    let mut letters = Lettering { font, locale, used: BTreeMap::new(), asian: Vec::new() };
    let content = content(size, marks, &mut letters);
    let mut d = Doc { out: b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n".to_vec(), at: Vec::new() };
    let face = &font.face;
    let em = f64::from(face.units_per_em());
    let part = |v: i16| (f64::from(v) * 1000.0 / em).round() as i32;

    let mut fonts = String::from("/F0 5 0 R");
    for i in 0..letters.asian.len() {
        let _ = write!(fonts, " /A{i} {} 0 R", 11 + i * 3);
    }
    d.object(1, b"<< /Type /Catalog /Pages 2 0 R >>");
    d.object(2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Contents 4 0 R /Resources << /Font << {fonts} >> >> >>",
        n(size[0] * POINTS),
        n(size[1] * POINTS)
    );
    d.object(3, page.as_bytes());
    d.stream(4, "", content.as_bytes());
    let name = "JetBrainsMono-Regular";
    d.object(5, format!("<< /Type /Font /Subtype /Type0 /BaseFont /{name} /Encoding /Identity-H /DescendantFonts [6 0 R] /ToUnicode 9 0 R >>").as_bytes());
    d.object(6, format!("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{name} /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor 7 0 R /DW 600 /CIDToGIDMap /Identity >>").as_bytes());
    let b = face.global_bounding_box();
    d.object(7, format!(
        "<< /Type /FontDescriptor /FontName /{name} /Flags 5 /FontBBox [{} {} {} {}] /ItalicAngle 0 /Ascent {} /Descent {} /CapHeight 730 /StemV 80 /FontFile2 8 0 R >>",
        part(b.x_min), part(b.y_min), part(b.x_max), part(b.y_max), part(face.ascender()), part(face.descender())
    ).as_bytes());
    d.stream(8, &format!(" /Length1 {}", font.bytes.len()), font.bytes);
    d.stream(9, "", to_unicode(&letters.used).as_bytes());
    d.object(10, format!("<< /Title <FEFF{}> /Producer (FundaCAD) >>", hex(title)).as_bytes());
    for (i, Asian(face, map, collection, supplement)) in letters.asian.iter().enumerate() {
        let id = 11 + i * 3;
        d.object(
            id,
            format!(
                "<< /Type /Font /Subtype /Type0 /BaseFont /{face}-{map} /Encoding /{map} /DescendantFonts [{} 0 R] >>",
                id + 1
            )
            .as_bytes(),
        );
        d.object(id + 1, format!("<< /Type /Font /Subtype /CIDFontType0 /BaseFont /{face} /CIDSystemInfo << /Registry (Adobe) /Ordering ({collection}) /Supplement {supplement} >> /FontDescriptor {} 0 R /DW 1000 >>", id + 2).as_bytes());
        d.object(id + 2, format!("<< /Type /FontDescriptor /FontName /{face} /Flags 4 /FontBBox [0 -200 1000 900] /ItalicAngle 0 /Ascent 860 /Descent -140 /CapHeight 730 /StemV 80 >>").as_bytes());
    }
    let table = d.out.len();
    let mut end = format!("xref\n0 {}\n0000000000 65535 f \n", d.at.len() + 1);
    for a in &d.at {
        let _ = write!(end, "{a:010} 00000 n \n");
    }
    let _ =
        write!(end, "trailer\n<< /Size {} /Root 1 0 R /Info 10 0 R >>\nstartxref\n{table}\n%%EOF\n", d.at.len() + 1);
    d.out.extend(end.bytes());
    d.out
}
